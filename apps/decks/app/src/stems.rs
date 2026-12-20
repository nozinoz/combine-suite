//! HV-081: stem separation with Meta's HT-Demucs v4 (CAC) on ONNX Runtime.
//!
//! Private use only (the user's OK, 9 Nov 2026): the weights' licence is unclear, so the models
//! and onnxruntime.dll live in the data folder's `models` and never ship (tools/stems/README.md,
//! tools/release.ps1 refuses them). Without them Harvesta runs as before; stems are unavailable.
//!
//! The network runs as exported by tools/stems/export_htdemucs.py: the STFT and the inverse STFT
//! are done here, the way demucs/spec.py and HTDemucs._spec / _ispec do them (checked against
//! Demucs itself in tools/stems/check_onnx.py). A track goes through it as Demucs' `apply_model`
//! does: normalised as a whole, cut into 7.8 s segments that overlap by a quarter, each segment
//! padded with its neighbours' audio to the model's length, and the outputs blended with
//! triangular weights.

use std::path::{Path, PathBuf};
#[cfg(feature = "stems")]
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;

use combine_engine::stems::{DeBleedPreset, StemAlgorithm};
#[cfg(feature = "stems")]
use ort::session::Session;
#[cfg(feature = "stems")]
use ort::value::Tensor;
#[cfg(feature = "stems")]
use rustfft::num_complex::Complex;
#[cfg(feature = "stems")]
use rustfft::{Fft, FftPlanner};

/// The models' rate, transform size and hop.
pub const RATE: u32 = 44100;
#[cfg(feature = "stems")]
const NFFT: usize = 4096;
#[cfg(feature = "stems")]
const HOP: usize = 1024;
/// Stems in the models' order (Traktor 4 shows them Drums, Bass, Other, Vocals too).
pub const STEMS: [&str; 4] = ["drums", "bass", "other", "vocals"];
/// How much neighbouring model windows overlap. 0.10 since 16 Nov 2026 (HV-098, adopted on the user's
/// A/B: faster, the stems sounding the same); it was 0.25. Back to the old value: set this to 0.25,
/// or HARVESTA_STEMS_OVERLAP=0.25 for a run. Only new separations use it; stems already in the store
/// are not made again.
const OVERLAP: f64 = 0.10;

/// HV-084 bench branch only: a setting from the environment (HARVESTA_BENCH_<name>).
fn bench<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(format!("HARVESTA_BENCH_{name}")).ok().and_then(|v| v.trim().parse().ok())
}

/// HV-142 item 3: with HARVESTA_BENCH_TIMING=1 the separation child prints `timing <label> <ms since it
/// started>` at the steps of a job (runtime loaded, model loaded, song decoded, first segment ...), so
/// the warm-start cost can be measured from outside. Off otherwise (a plain env check, nothing else).
fn tmark(label: &str) {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t0 = T0.get_or_init(std::time::Instant::now);
    if std::env::var_os("HARVESTA_BENCH_TIMING").is_some() {
        println!("timing {label} {:.0}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}

/// Bench detail line (same switch as `tmark`): `timing <text>`.
fn tnote(text: &str) {
    if std::env::var_os("HARVESTA_BENCH_TIMING").is_some() {
        println!("timing {text}");
    }
}

/// HV-142 item 3: where OpenVINO keeps its compiled model, so the next separation loads the compiled
/// blob instead of compiling the model again (measured on the mini PC: the model load 2.4 s -> 1.6 s, the
/// same stems to 160 dB, no memory held while idle; about 210 MB on disk). `<data folder>\cache\openvino`;
/// `HARVESTA_OV_CACHE=off` turns it off, any other value is the folder to use (bench).
pub fn ov_cache_dir() -> Option<PathBuf> {
    ov_cache_from(std::env::var("HARVESTA_OV_CACHE").ok().as_deref(), &crate::library::data_dir())
}

fn ov_cache_from(setting: Option<&str>, data: &Path) -> Option<PathBuf> {
    match setting.map(str::trim) {
        Some(v) if matches!(v.to_ascii_lowercase().as_str(), "off" | "0" | "no") => None,
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => Some(data.join("cache").join("openvino")),
    }
}

/// Bench: OpenVINO's performance hint (HARVESTA_OV_HINT=LATENCY|THROUGHPUT); None is its default.
fn ov_hint() -> Option<&'static str> {
    match std::env::var("HARVESTA_OV_HINT").ok().as_deref().map(str::trim) {
        Some("LATENCY") => Some("LATENCY"),
        Some("THROUGHPUT") => Some("THROUGHPUT"),
        _ => None,
    }
}

fn overlap() -> f64 {
    let env = |name: &str| std::env::var(name).ok().and_then(|v| v.trim().parse::<f64>().ok());
    env("HARVESTA_STEMS_OVERLAP").or_else(|| bench::<f64>("OVERLAP")).map_or(OVERLAP, |o| o.clamp(0.0, 0.9))
}
/// How often a paused separation looks whether it may go on.
const PAUSE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// The models found in a folder: HT-Demucs, and the fine-tuned vocal model when it is there.
#[cfg(feature = "stems")]
pub struct Separator {
    session: Session,
    dsp: Dsp,
}

/// The transforms around the network, for one model segment.
#[cfg(feature = "stems")]
struct Dsp {
    /// Samples per model segment (7.8 s).
    segment: usize,
    fft: Arc<dyn Fft<f64>>,
    ifft: Arc<dyn Fft<f64>>,
}

/// Which ONNX Runtime separates (HV-084): OpenVINO's (from `models\openvino`, private like the
/// models) or the plain one (`models`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    OpenVino,
    Cpu,
}
impl Runtime {
    pub fn name(self) -> &'static str {
        match self {
            Runtime::OpenVino => "openvino",
            Runtime::Cpu => "cpu",
        }
    }
}

/// The runtimes to try, in order, with their folders: OpenVINO's first when `models\openvino`
/// holds one, then the plain one. `forced` "cpu" (bench) skips OpenVINO.
pub fn runtime_order(models: &Path, forced: Option<&str>) -> Vec<(Runtime, std::path::PathBuf)> {
    let ov = models.join("openvino");
    let mut v = Vec::new();
    if forced != Some("cpu") && ov.join("onnxruntime.dll").exists() {
        v.push((Runtime::OpenVino, ov));
    }
    v.push((Runtime::Cpu, models.to_path_buf()));
    v
}

#[cfg(feature = "stems")]
impl Separator {
    /// One model of `dir` (`htdemucs.onnx`, or `htdemucs_ft-3.onnx` for the vocals), with
    /// onnxruntime.dll from the same folder. `threads`: ONNX Runtime's threads (the decks' own
    /// work keeps the rest).
    pub fn open(dir: &Path, model: &str, threads: usize) -> Result<Separator, String> {
        static ENV: std::sync::OnceLock<Result<(ort::environment::Environment, Runtime), String>> = std::sync::OnceLock::new();
        let (env, runtime) = ENV
            .get_or_init(|| {
                // HV-084 (adopted on the user's OK, 11 Nov 2026): OpenVINO's ONNX Runtime from
                // `models\openvino` first (about 60 % faster on the CPU, the same stems), the plain
                // one from `models` when it is missing or does not load
                let mut why = Vec::new();
                for (rt, folder) in runtime_order(dir, bench::<String>("EP").as_deref()) {
                    // the runtime's own folder is searched for the DLLs it needs: OpenVINO's
                    // libraries, and the Visual C++ runtime copies (HV-086: Windows' own can be
                    // too old, 14.29 on the Yoga, and ONNX Runtime then crashes in MSVCP140)
                    crate::sys::dll_directory(&folder);
                    match ort::init_from(folder.join("onnxruntime.dll")).map_err(|e| e.to_string()).and_then(|b| b.with_name("harvesta-stems").build().map_err(|e| e.to_string())) {
                        Ok(env) => {
                            eprintln!("stems runtime {}", rt.name());
                            // HV-084: the parent logs it (stems_runtime): which runtime really loaded
                            println!("runtime {}", rt.name());
                            tmark("runtime_loaded");
                            return Ok((env, rt));
                        }
                        Err(e) => why.push(format!("{}: {e}", rt.name())),
                    }
                }
                Err(format!("ONNX Runtime: {}", why.join("; ")))
            })
            .as_ref()
            .map_err(|e| e.clone())?;
        // ONNX Runtime's memory arena keeps every buffer it ever needed: with it a 2:21 song
        // peaked at 8.4 GB, without it at 2.9 GB, for 13 % more time (9 Nov 2026, mini PC).
        // Tests: HARVESTA_ORT_MEM="arena,pattern" (0/1 each) for the measurements
        #[cfg(test)]
        let (arena, pattern) = {
            let v: Vec<bool> = std::env::var("HARVESTA_ORT_MEM").unwrap_or_else(|_| "0,1".into()).split(',').map(|x| x == "1").collect();
            (v.first().copied().unwrap_or(false), v.get(1).copied().unwrap_or(true))
        };
        #[cfg(not(test))]
        let (arena, pattern) = (false, true);
        let session = |openvino: Option<&str>, cache: Option<&Path>| -> Result<Session, String> {
            let b = Session::builder(env).map_err(|e| e.to_string())?;
            let b = b.with_intra_threads(threads.max(1)).map_err(|e| e.to_string())?;
            // bench: inter-op threads (parallel execution of independent nodes) and thread spinning
            let b = match bench::<usize>("INTER").filter(|&n| n > 1) {
                Some(n) => b.with_parallel_execution(true).map_err(|e| e.to_string())?.with_inter_threads(n).map_err(|e| e.to_string())?,
                None => b,
            };
            // HV-084 (speed trial 11 Nov, adopted on the user's OK): the waiting threads sleep
            // rather than spin: identical stems, about 7 % faster, and the decks keep the time
            let b = b.with_intra_op_spinning(bench::<u8>("SPIN") == Some(1)).map_err(|e| e.to_string())?;
            let b = b.with_memory_pattern(pattern).map_err(|e| e.to_string())?;
            let cpu = ort::ep::CPU::default().with_arena_allocator(arena).build();
            let eps = match openvino {
                // the CPU after OpenVINO, for anything it cannot run
                Some(device) => {
                    let mut ov = ort::ep::OpenVINO::default().with_device_type(device).with_num_threads(threads.max(1));
                    // bench only (HV-084, 16 Nov): HARVESTA_OV_STREAMS=n and HARVESTA_OV_HINT=LATENCY|THROUGHPUT;
                    // without them OpenVINO's own defaults, as before
                    // HV-142 item 3: the compiled model is kept (see `ov_cache_dir`)
                    if let Some(d) = cache {
                        ov = ov.with_cache_dir(d.to_string_lossy());
                    }
                    if let Some(n) = std::env::var("HARVESTA_OV_STREAMS").ok().and_then(|v| v.trim().parse::<u8>().ok()).filter(|&n| n > 0) {
                        ov = ov.with_num_streams(n);
                    }
                    if let Some(h) = ov_hint() {
                        // the hint goes in as the provider's device-properties JSON (its load_config takes the text)
                        use ort::ep::ArbitrarilyConfigurableExecutionProvider;
                        ov = ov.with_arbitrary_config("load_config", format!("{{\"CPU\":{{\"PERFORMANCE_HINT\":\"{h}\"}}}}"));
                    }
                    vec![ov.build().error_on_failure(), cpu]
                }
                None => vec![cpu],
            };
            let mut b = b.with_execution_providers(eps).map_err(|e| e.to_string())?;
            b.commit_from_file(dir.join(model)).map_err(|e| format!("{model}: {e}"))
        };
        // what this separation runs with, for the parent's log (stems_settings)
        println!("settings threads {} overlap {:.2} hint {} streams {}", threads.max(1), overlap(), ov_hint().unwrap_or("default"), std::env::var("HARVESTA_OV_STREAMS").ok().filter(|v| v.trim().parse::<u8>().is_ok_and(|n| n > 0)).unwrap_or_else(|| "default".into()));
        let session = match runtime {
            // OpenVINO's runtime holds the plain CPU one too: if OpenVINO itself will not start,
            // the same runtime separates on the CPU ("ov-gpu": Intel graphics only, bench)
            Runtime::OpenVino => {
                let device = if bench::<String>("EP").as_deref() == Some("ov-gpu") { "GPU" } else { "CPU" };
                // the compiled-model cache is only used when it was built from these very files and this
                // processor (ov_cache.rs); a half-built or mismatched one is cleared and built again
                let plan = ov_cache_dir().map(|root| crate::ov_cache::plan(&root, &crate::ov_cache::key(&dir.join(model), &dir.join("openvino"), &crate::ov_cache::cpu_text())));
                let folder: Option<PathBuf> = match &plan {
                    Some(crate::ov_cache::Plan::Use(d)) | Some(crate::ov_cache::Plan::Build(d)) => Some(d.clone()),
                    _ => None,
                };
                let first = session(Some(device), folder.as_deref());
                if let Some(crate::ov_cache::Plan::Build(d)) = &plan {
                    crate::ov_cache::finish(d, first.is_ok());
                }
                first
                    .or_else(|e| match &folder {
                        // a cache that was refused must never stop stems: clear it and compile the model again
                        Some(d) => {
                            eprintln!("stems: the compiled-model cache was refused ({e}); cleared and compiled again");
                            println!("runtime openvino compiled-model cache cleared ({})", e.lines().next().unwrap_or(""));
                            let _ = std::fs::remove_dir_all(d);
                            session(Some(device), None)
                        }
                        None => Err(e),
                    })
                    .or_else(|e| {
                        eprintln!("stems runtime openvino did not start ({e}); the CPU instead");
                        println!("runtime openvino did not start ({}); plain CPU provider instead", e.lines().next().unwrap_or(""));
                        session(None, None)
                    })?
            }
            Runtime::Cpu => session(None, None)?,
        };
        tmark("model_loaded");
        let mut planner = FftPlanner::new();
        Ok(Separator { session, dsp: Dsp { segment: (RATE as f64 * 7.8) as usize, fft: planner.plan_fft_forward(NFFT), ifft: planner.plan_fft_inverse(NFFT) } })
    }

    /// One segment (`mix` = [2][segment] planar) through the model(s): the four stems, planar.
    fn run_segment(&mut self, mix: &[f32]) -> Result<Vec<[Vec<f64>; 2]>, String> {
        let mag = self.dsp.spec(mix);
        run_model(&mut self.session, mix, &mag, &self.dsp)
    }
}

#[cfg(feature = "stems")]
impl Net for Separator {
    fn segment(&self) -> usize {
        self.dsp.segment
    }
    fn run(&mut self, mix: &[f32]) -> Result<Vec<[Vec<f64>; 2]>, String> {
        self.run_segment(mix)
    }
}

#[cfg(feature = "stems")]
impl Dsp {
    /// HTDemucs._spec then _magnitude: [2][L] -> CAC [4][2048][T] flattened.
    fn spec(&self, mix: &[f32]) -> Vec<f32> {
        let seg = self.segment;
        let le = seg.div_ceil(HOP);
        let pad = HOP / 2 * 3;
        let w = window();
        let mut out = vec![0.0f32; 4 * (NFFT / 2) * le];
        let scale = 1.0 / (NFFT as f64).sqrt();
        let mut buf = vec![Complex::new(0.0, 0.0); NFFT];
        for c in 0..2 {
            let x = &mix[c * seg..(c + 1) * seg];
            // reflect pad (pad, pad + le*HOP - L), then centre pad NFFT/2 by reflection
            let a = reflect_pad(&x.iter().map(|&v| v as f64).collect::<Vec<_>>(), pad, pad + le * HOP - seg);
            let a = reflect_pad(&a, NFFT / 2, NFFT / 2);
            // frames 2 .. 2+le of the transform
            for t in 0..le {
                let s = (t + 2) * HOP;
                for (i, b) in buf.iter_mut().enumerate() {
                    *b = Complex::new(a[s + i] * w[i], 0.0);
                }
                self.fft.process(&mut buf);
                for f in 0..NFFT / 2 {
                    let z = buf[f] * scale;
                    out[((2 * c) * (NFFT / 2) + f) * le + t] = z.re as f32;
                    out[((2 * c + 1) * (NFFT / 2) + f) * le + t] = z.im as f32;
                }
            }
        }
        out
    }

    /// HTDemucs._mask (CAC) then _ispec for one stem's [4][2048][T]: planar [2][length].
    fn ispec(&self, m: &[f32], frames: usize, length: usize) -> [Vec<f64>; 2] {
        let pad = HOP / 2 * 3;
        let le = HOP * length.div_ceil(HOP) + 2 * pad;
        let w = window();
        let n = frames + 4;
        let full = NFFT + HOP * (n - 1);
        let mut norm = vec![0.0f64; full];
        for i in 0..n {
            for j in 0..NFFT {
                norm[i * HOP + j] += w[j] * w[j];
            }
        }
        let scale = (NFFT as f64).sqrt() / NFFT as f64;
        let mut res: [Vec<f64>; 2] = Default::default();
        let mut buf = vec![Complex::new(0.0, 0.0); NFFT];
        for c in 0..2 {
            let mut acc = vec![0.0f64; full];
            for i in 0..n {
                // frames 0, 1 and the last two are the zero padding of _ispec
                if i < 2 || i >= frames + 2 {
                    continue;
                }
                let t = i - 2;
                buf.iter_mut().for_each(|b| *b = Complex::new(0.0, 0.0));
                for f in 0..NFFT / 2 {
                    let re = m[((2 * c) * (NFFT / 2) + f) * frames + t] as f64;
                    let im = m[((2 * c + 1) * (NFFT / 2) + f) * frames + t] as f64;
                    buf[f] = Complex::new(re, im);
                    if f > 0 {
                        buf[NFFT - f] = Complex::new(re, -im);
                    }
                }
                // bin NFFT/2 is the zero row _ispec adds
                self.ifft.process(&mut buf);
                for j in 0..NFFT {
                    acc[i * HOP + j] += buf[j].re * scale * w[j];
                }
            }
            res[c] = (0..length).map(|k| {
                let p = NFFT / 2 + pad + k;
                if norm[p] > 1e-11 { acc[p] / norm[p] } else { 0.0 }
            }).collect();
            let _ = le;
        }
        res
    }
}

#[cfg(feature = "stems")]
fn run_model(s: &mut Session, mix: &[f32], mag: &[f32], dsp: &Dsp) -> Result<Vec<[Vec<f64>; 2]>, String> {
    let seg = dsp.segment;
    let frames = mag.len() / (4 * (NFFT / 2));
    let mix_t = Tensor::from_array(([1usize, 2, seg], mix.to_vec())).map_err(|e| e.to_string())?;
    let mag_t = Tensor::from_array(([1usize, 4, NFFT / 2, frames], mag.to_vec())).map_err(|e| e.to_string())?;
    let outs = s.run(ort::inputs!["mix" => mix_t, "mag" => mag_t]).map_err(|e| e.to_string())?;
    let (_, spec) = outs["spec"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    let (_, wave) = outs["wave"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    let per = 4 * (NFFT / 2) * frames;
    Ok((0..STEMS.len())
        .map(|k| {
            let mut x = dsp.ispec(&spec[k * per..(k + 1) * per], frames, seg);
            for c in 0..2 {
                for (i, v) in x[c].iter_mut().enumerate() {
                    *v += wave[(k * 2 + c) * seg + i] as f64;
                }
            }
            x
        })
        .collect())
}

/// torch.hann_window(NFFT): periodic.
#[cfg(feature = "stems")]
fn window() -> Vec<f64> {
    (0..NFFT).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / NFFT as f64).cos()).collect()
}

/// numpy/torch "reflect" padding (the edge sample not repeated).
#[cfg(feature = "stems")]
fn reflect_pad(x: &[f64], left: usize, right: usize) -> Vec<f64> {
    let n = x.len() as isize;
    let at = |i: isize| -> f64 {
        let mut i = i;
        // reflect until inside (pads here are shorter than the signal)
        while i < 0 || i >= n {
            if i < 0 {
                i = -i;
            }
            if i >= n {
                i = 2 * (n - 1) - i;
            }
        }
        x[i as usize]
    };
    (-(left as isize)..n + right as isize).map(at).collect()
}

/// The separation network for one model segment: [2][segment] planar in, the four stems
/// ([2][segment] planar each, in `STEMS` order) out. `Separator` is the real one; the tests use
/// fakes.
pub trait Net {
    fn segment(&self) -> usize;
    fn run(&mut self, mix: &[f32]) -> Result<Vec<[Vec<f64>; 2]>, String>;
}

/// Preferred stem separation runtime backend (Preferences > Analyze Options > Stem Separation).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StemsBackend {
    /// Automatically choose Photon when ready, falling back cleanly to ONNX HT-Demucs.
    #[default]
    Auto,
    /// Prefer BorisFX / iZotope Photon (`--separate-photon`), falling back to ONNX if absent.
    Photon,
    /// Always use local ONNX Runtime HT-Demucs (`--separate`).
    HtDemucsOnnx,
}

impl StemsBackend {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Photon, Self::HtDemucsOnnx];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Photon => "photon",
            Self::HtDemucsOnnx => "htdemucs_onnx",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "photon" => Some(Self::Photon),
            "htdemucs_onnx" | "onnx" | "htdemucs" => Some(Self::HtDemucsOnnx),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Photon when ready)",
            Self::Photon => "Photon",
            Self::HtDemucsOnnx => "HT-Demucs (ONNX)",
        }
    }
}

/// Selectable 4-stem music separation algorithms in DECKS preferences.
pub const SELECTABLE_ALGORITHMS: [StemAlgorithm; 3] = [
    StemAlgorithm::Music4Stems,
    StemAlgorithm::Music4Ultra,
    StemAlgorithm::HtDemucs4,
];

/// Canonical settings key for a [`StemAlgorithm`].
pub const fn algorithm_key(algo: StemAlgorithm) -> &'static str {
    match algo {
        StemAlgorithm::Music4Stems => "music4stems",
        StemAlgorithm::Music4Ultra => "music4ultra",
        StemAlgorithm::HtDemucs4 => "htdemucs4",
        _ => match algo.photon_id() {
            Some(id) => id,
            None => "htdemucs4",
        },
    }
}

/// Parse a [`StemAlgorithm`] from settings key or Photon catalog identifier.
pub fn parse_algorithm(s: &str) -> Option<StemAlgorithm> {
    match s.trim().to_ascii_lowercase().as_str() {
        "music4stems" | "music4" | "stem1" => Some(StemAlgorithm::Music4Stems),
        "music4ultra" | "music4hq" | "stem5" => Some(StemAlgorithm::Music4Ultra),
        "htdemucs4" | "htdemucs" => Some(StemAlgorithm::HtDemucs4),
        other => StemAlgorithm::from_id(other),
    }
}

/// Canonical settings key for a [`DeBleedPreset`].
pub const fn debleed_key(preset: DeBleedPreset) -> &'static str {
    match preset {
        DeBleedPreset::Off => "off",
        DeBleedPreset::VocalFocus => "vocal_focus",
        DeBleedPreset::Balanced4Stem => "balanced_4stem",
        DeBleedPreset::InstrumentalClean => "instrumental_clean",
    }
}

/// Parse a [`DeBleedPreset`] from a settings key or label.
pub fn parse_debleed(s: &str) -> Option<DeBleedPreset> {
    match s.trim().to_ascii_lowercase().as_str() {
        "off" | "bypass" | "0" => Some(DeBleedPreset::Off),
        "vocal_focus" | "vocalfocus" | "vocal focus" => Some(DeBleedPreset::VocalFocus),
        "balanced_4stem" | "balanced4stem" | "balanced" | "balanced 4-stem" => Some(DeBleedPreset::Balanced4Stem),
        "instrumental_clean" | "instrumentalclean" | "instrumental" | "instrumental clean" => Some(DeBleedPreset::InstrumentalClean),
        _ => None,
    }
}

/// Which models make the stems (Preferences, the user picks by ear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// HT-Demucs alone (the default).
    Standard,
    /// HT-Demucs, with the vocals from htdemucs_ft's vocal model, as Traktor 4 pairs them.
    VocalModel,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Standard => "standard",
            Mode::VocalModel => "vocal-model",
        }
    }
}

/// Separate interleaved stereo at `RATE` into the four stems, interleaved stereo, the same
/// length, as Demucs' `apply_model` does (see the module notes). "Other" is then made the mix
/// less the other three, so the four stems add up to the mix exactly in both modes (with the
/// vocal model the fine-tuned vocals do not complement HT-Demucs' other stems by themselves).
/// A segment that fails is logged and run once more; a second failure ends the separation
/// with the message. `cancel` stops it between segments. Before each segment `may_run` is
/// asked: while it says no (a deck is playing, Reqs' rule of 9 Nov 2026) the separation waits,
/// and `paused` hears when it waits and when it goes on.
pub fn separate<N: Net>(net: &mut N, data: &[f32], progress: impl FnMut(f32), cancel: &AtomicBool, may_run: &dyn Fn() -> bool, paused: &mut dyn FnMut(bool)) -> Result<[Vec<f32>; 4], String> {
    separate_with(net, data, progress, cancel, may_run, paused, &mut |done| done.iter().position(|d| !d), &mut |_| {})
}

/// One model window as it comes out of the network (HV-084 phase D's live stems): its index, the
/// first frame it covers (`from`, may be before the song), the song frames it owns in the live
/// split (`own`: the middle of its overlap, so the windows' parts tile the song), and the stems as
/// the network gave them (planar [2][segment] per stem, `STEMS` order), `scale` times which is the
/// song's level (the network works on the normalised song).
#[cfg_attr(not(feature = "stems"), allow(dead_code))]
pub struct Window<'a> {
    pub k: usize,
    pub from: isize,
    pub own: (usize, usize),
    pub stems: &'a [[Vec<f64>; 2]],
    pub scale: f64,
}

/// The model windows of a song of `n` frames (segments of `seg`, overlapping by `overlap()`):
/// each one's first frame and the frames it owns in the live split, from the middle of its overlap
/// with the one before to the middle of its overlap with the one after (they tile the song).
pub fn windows(n: usize, seg: usize) -> Vec<(usize, (usize, usize))> {
    let stride = ((1.0 - overlap()) * seg as f64) as usize;
    let starts: Vec<usize> = (0..n).step_by(stride.max(1)).collect();
    let own_from = |k: usize| if k == 0 { 0 } else { (starts[k] + (starts[k - 1] + seg).min(n)) / 2 };
    (0..starts.len()).map(|k| (starts[k], (own_from(k), if k + 1 < starts.len() { own_from(k + 1) } else { n }))).collect()
}

/// `separate`, with the windows taken in the order `next` picks (it sees which are done; None
/// ends the loop, which must then have done them all) and each window shown to `hook` as soon as
/// it is made. The weighted blend does not depend on the order, so the stems come out the same.
#[allow(clippy::too_many_arguments)]
pub fn separate_with<N: Net>(net: &mut N, data: &[f32], progress: impl FnMut(f32), cancel: &AtomicBool, may_run: &dyn Fn() -> bool, paused: &mut dyn FnMut(bool), next: &mut dyn FnMut(&[bool]) -> Option<usize>, hook: &mut dyn FnMut(&Window)) -> Result<[Vec<f32>; 4], String> {
    separate_inner(net, data, progress, cancel, may_run, paused, next, hook, true)
}

/// `separate` for a caller that does not use "other" (the store makes its own from the song, and the vocal model's
/// pass keeps only its vocals): the model's other stem is not built, so its buffer (the length of the song again) is
/// never held; the other three stems are exactly those of `separate`, and the returned "other" is empty.
pub fn separate_lean<N: Net>(net: &mut N, data: &[f32], progress: impl FnMut(f32), cancel: &AtomicBool, may_run: &dyn Fn() -> bool, paused: &mut dyn FnMut(bool)) -> Result<[Vec<f32>; 4], String> {
    separate_inner(net, data, progress, cancel, may_run, paused, &mut |done| done.iter().position(|d| !d), &mut |_| {}, false)
}

#[allow(clippy::too_many_arguments)]
fn separate_inner<N: Net>(net: &mut N, data: &[f32], mut progress: impl FnMut(f32), cancel: &AtomicBool, may_run: &dyn Fn() -> bool, paused: &mut dyn FnMut(bool), next: &mut dyn FnMut(&[bool]) -> Option<usize>, hook: &mut dyn FnMut(&Window), want_other: bool) -> Result<[Vec<f32>; 4], String> {
    let n = data.len() / 2;
    // Demucs' separate: the whole track normalised by its mono mean and deviation (read off the
    // song as it goes: a 6-minute song is 16 M frames, and every copy of it costs 128 MB)
    let mono = |i: usize| (data[2 * i] as f64 + data[2 * i + 1] as f64) / 2.0;
    let mean = (0..n).map(mono).sum::<f64>() / n.max(1) as f64;
    let std = ((0..n).map(|i| (mono(i) - mean).powi(2)).sum::<f64>() / (n.max(2) - 1) as f64).sqrt().max(1e-8);

    let seg = net.segment();
    // triangular weights (transition_power 1), as apply_model
    let weight: Vec<f64> = (1..=seg / 2).chain((1..=seg - seg / 2).rev()).map(|v| v as f64).collect();
    let wmax = weight.iter().cloned().fold(0.0, f64::max);
    let weight: Vec<f64> = weight.iter().map(|w| w / wmax).collect();
    // the stems as they build up, interleaved like the song, and the weights' sum per frame
    let mut out: [Vec<f32>; 4] = std::array::from_fn(|s| if s == 2 && !want_other { Vec::new() } else { vec![0.0f32; 2 * n] });
    let mut total = vec![0.0f32; n];
    let plan = windows(n, seg);
    let starts: Vec<usize> = plan.iter().map(|w| w.0).collect();
    let mut done = vec![false; starts.len()];
    let mut count = 0;
    while let Some(k) = next(&done) {
        if k >= starts.len() || done[k] {
            return Err(format!("window {k} picked twice or out of range"));
        }
        let start = starts[k];
        if cancel.load(Relaxed) {
            return Err("cancelled".into());
        }
        if !may_run() {
            paused(true);
            while !may_run() {
                if cancel.load(Relaxed) {
                    return Err("cancelled".into());
                }
                std::thread::sleep(PAUSE_POLL);
            }
            paused(false);
        }
        let len = seg.min(n - start);
        // the chunk padded to the model's length with the audio around it (zeros past the ends)
        let delta = seg - len;
        let from = start as isize - (delta / 2) as isize;
        let mix: Vec<f32> = (0..2).flat_map(|c| (0..seg as isize).map(move |i| (c, from + i))).map(|(c, i)| if i >= 0 && (i as usize) < n { ((data[2 * i as usize + c] as f64 - mean) / std) as f32 } else { 0.0 }).collect();
        let stems = match net.run(&mix) {
            Ok(s) => s,
            Err(e) => {
                crate::health::event("stems", &format!("segment {} of {}: {e}; trying it once more", k + 1, starts.len()));
                net.run(&mix).map_err(|e| format!("segment {} of {} failed twice: {e}", k + 1, starts.len()))?
            }
        };
        // centre trim back to the chunk, then add with the weights
        let off = delta / 2;
        for s in (0..4).filter(|&s| s != 2 || want_other) {
            for c in 0..2 {
                for i in 0..len {
                    out[s][2 * (start + i) + c] += (stems[s][c][off + i] * weight[i]) as f32;
                }
            }
        }
        for i in 0..len {
            total[start + i] += weight[i] as f32;
        }
        hook(&Window { k, from, own: plan[k].1, stems: &stems, scale: std });
        done[k] = true;
        count += 1;
        progress(count as f32 / starts.len() as f32);
    }
    if count < starts.len() {
        return Err(format!("{} of {} windows were left out", starts.len() - count, starts.len()));
    }
    for s in [0, 1, 3] {
        for (i, v) in out[s].iter_mut().enumerate() {
            *v = (*v as f64 / (total[i / 2] as f64).max(1e-12) * std) as f32;
        }
    }
    let [drums, bass, mut other, vocals] = out;
    if want_other {
        for (i, v) in other.iter_mut().enumerate() {
            *v = data[i] - drums[i] - bass[i] - vocals[i];
        }
    }
    Ok([drums, bass, other, vocals])
}

/// Resample interleaved stereo from `from` Hz to `to` Hz: windowed sinc, 32 taps a side
/// (Blackman), low-passed just under the lower Nyquist. For the models' 44.1 kHz and back.
pub fn resample(data: &[f32], from: u32, to: u32) -> Vec<f32> {
    resample_checked(data, from, to, &mut || true).unwrap_or_default()
}

/// `resample`, asking `go` every second of output whether to carry on (false: stop, None back).
/// The separation child's stop and pause reach it here too, not only between model segments.
pub fn resample_checked(data: &[f32], from: u32, to: u32, go: &mut dyn FnMut() -> bool) -> Option<Vec<f32>> {
    if from == to {
        return Some(data.to_vec());
    }
    let n_in = data.len() / 2;
    let n_out = ((n_in as u64 * to as u64) / from as u64) as usize;
    let step = from as f64 / to as f64;
    let cut = (to as f64 / from as f64).min(1.0) * 0.97;
    let kern = kernel_for(cut);
    let mut out = vec![0.0f32; n_out * 2];
    let fill = |chunk: &mut [f32], o0: usize| {
        for (j, f) in chunk.chunks_exact_mut(2).enumerate() {
            let (l, r) = resample_point(&|k| (k < n_in).then(|| (data[2 * k], data[2 * k + 1])), (o0 + j) as f64 * step, &kern);
            f[0] = l;
            f[1] = r;
        }
    };
    // a second of output per piece; `threads` pieces side by side, `go` asked before each wave (so a stop or a
    // pause is heard within `threads` seconds of output, a few hundredths of a second of work)
    let (piece, threads) = (to as usize, resample_threads());
    let mut done = 0;
    while done < n_out {
        if !go() {
            return None;
        }
        let end = (done + threads * piece).min(n_out);
        let wave = &mut out[2 * done..2 * end];
        if threads == 1 {
            fill(wave, done);
        } else {
            std::thread::scope(|sc| {
                for (i, chunk) in wave.chunks_mut(2 * piece).enumerate() {
                    let fill = &fill;
                    sc.spawn(move || fill(chunk, done + i * piece));
                }
            });
        }
        done = end;
    }
    Some(out)
}

static RESAMPLE_THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// How many threads one resample may use (1 in the app: its threads belong to the decks). The separation
/// child sets it to its own core budget (below-normal priority, half the cores while decks play).
pub fn set_resample_threads(n: usize) {
    RESAMPLE_THREADS.store(n.clamp(1, 8), std::sync::atomic::Ordering::Relaxed);
}

fn resample_threads() -> usize {
    RESAMPLE_THREADS.load(std::sync::atomic::Ordering::Relaxed)
}

const TAPS: isize = 32;
/// Table steps per input sample for the resampler's kernel (linear interpolation between them: the table's
/// error is about 1e-6 of full scale, 120 dB down).
const KPH: usize = 1024;

/// The kernel's weight at distance `d` input frames (`cut`: the low-pass edge as a fraction of the input's
/// Nyquist): a Blackman-windowed sinc over `TAPS` frames each way.
fn weight_exact(d: f64, cut: f64) -> f64 {
    let arg = std::f64::consts::PI * d * cut;
    let sinc = if arg.abs() < 1e-12 { 1.0 } else { arg.sin() / arg };
    let wpos = (d / TAPS as f64 + 1.0) / 2.0;
    let win = if (0.0..=1.0).contains(&wpos) { 0.42 - 0.5 * (2.0 * std::f64::consts::PI * wpos).cos() + 0.08 * (4.0 * std::f64::consts::PI * wpos).cos() } else { 0.0 };
    sinc * win
}

/// The kernel as a table (HV-142 follow-up, 17 Nov 2026): the sinc and the window were evaluated with a sin()
/// and two cos() for every tap of every output sample (11 s for 40 s of audio at 48 kHz); a table read and one
/// interpolation give the same weights to 1e-6.
pub struct Kernel {
    w: Vec<f32>,
}

impl Kernel {
    fn new(cut: f64) -> Kernel {
        let n = 2 * TAPS as usize * KPH;
        Kernel { w: (0..=n + 1).map(|i| weight_exact(-(TAPS as f64) + i as f64 / KPH as f64, cut) as f32).collect() }
    }
    #[inline]
    fn at(&self, d: f64) -> f64 {
        let t = (d + TAPS as f64) * KPH as f64;
        let i = t as usize;
        let a = t - i as f64;
        self.w[i] as f64 * (1.0 - a) + self.w[i + 1] as f64 * a
    }
}

/// The kernel for a low-pass edge, made once and kept (a few ratios are ever used).
fn kernel_for(cut: f64) -> std::sync::Arc<Kernel> {
    use std::sync::{Arc, Mutex};
    static KERNELS: Mutex<Vec<(u64, Arc<Kernel>)>> = Mutex::new(Vec::new());
    let key = cut.to_bits();
    let mut g = KERNELS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = g.iter().find(|(c, _)| *c == key) {
        return k.clone();
    }
    let k = Arc::new(Kernel::new(cut));
    g.push((key, k.clone()));
    k
}

/// One output frame of `resample` at input position `x` (`at(k)`: input frame k, None past the end).
#[inline]
fn resample_point<F: Fn(usize) -> Option<(f32, f32)>>(at: &F, x: f64, kern: &Kernel) -> (f32, f32) {
    let base = x.floor() as isize;
    let (mut l, mut r, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
    for k in base - TAPS + 1..=base + TAPS {
        let Some((a, b)) = (k >= 0).then(|| at(k as usize)).flatten() else { continue };
        let w = kern.at(x - k as f64);
        l += a as f64 * w;
        r += b as f64 * w;
        wsum += w;
    }
    // the taps normalised to unity gain (also at the ends of the song)
    let g = if wsum.abs() > 1e-9 { 1.0 / wsum } else { 0.0 };
    ((l * g) as f32, (r * g) as f32)
}

/// Output frames `o0..o1` of `resample(whole, from, to)` worked out from a stretch of `whole`:
/// `part` (interleaved stereo) is whole's frames `first..` (the frames before `first` and past
/// `part` count as past the song's ends, so keep 32 frames of room around what is asked for;
/// `n_in` is the whole song's length, for its true ends). The same samples as the whole song's
/// resample where the room is there (HV-084 live stems at the song's rate).
#[cfg_attr(not(feature = "stems"), allow(dead_code))]
pub fn resample_part(part: &[f32], first: isize, n_in: usize, from: u32, to: u32, o0: usize, o1: usize) -> Vec<f32> {
    let step = from as f64 / to as f64;
    let cut = (to as f64 / from as f64).min(1.0) * 0.97;
    let have = part.len() / 2;
    let kern = kernel_for(cut);
    let at = |k: usize| -> Option<(f32, f32)> {
        let j = k as isize - first;
        (k < n_in && j >= 0 && (j as usize) < have).then(|| (part[2 * j as usize], part[2 * j as usize + 1]))
    };
    (o0..o1).flat_map(|o| {
        if from == to {
            let v = at(o).unwrap_or((0.0, 0.0));
            return [v.0, v.1];
        }
        let (l, r) = resample_point(&at, o as f64 * step, &kern);
        [l, r]
    }).collect()
}

/// The stems' store: the data folder's `Stems`, one folder per song and mode.
pub fn cache_dir() -> PathBuf {
    store_override().unwrap_or_else(default_cache_dir)
}

/// The stems' store when the user has not chosen a folder (HV-194): the data folder's `Stems`.
pub fn default_cache_dir() -> PathBuf {
    crate::library::data_dir().join("Stems")
}

static STORE_OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

fn store_override() -> Option<PathBuf> {
    STORE_OVERRIDE.lock().ok().and_then(|g| g.clone())
}

/// HV-194 Preferences > Analyze Options > Stem Files Location: `Some(folder)` keeps new stems there
/// (stems already made stay where they are); `None` is the default folder.
pub fn set_store_override(dir: Option<PathBuf>) {
    if let Ok(mut g) = STORE_OVERRIDE.lock() {
        *g = dir;
    }
}

/// The models and export this store's stems came from: a new export makes them stale.
const MODEL_VERSION: &str = "htdemucs-onnx-1";

/// The song's content key (portable stems): a 64-bit FNV-1a over its bytes, 8 at a time, and its
/// length. The same song in another folder, on another drive or another computer has the same
/// key; any change to the file gives another. Remembered per path, size and modified time, so a
/// song is read through once per run.
pub fn content_key(file: &Path) -> Option<String> {
    use std::sync::Mutex;
    type Memo = std::collections::HashMap<(PathBuf, u64, std::time::SystemTime), String>;
    static MEMO: Mutex<Option<Memo>> = Mutex::new(None);
    let m = std::fs::metadata(file).ok()?;
    let id = (file.to_path_buf(), m.len(), m.modified().ok()?);
    if let Some(k) = MEMO.lock().ok()?.as_ref().and_then(|h| h.get(&id).cloned()) {
        return Some(k);
    }
    let bytes = std::fs::read(file).ok()?;
    let k = key_of(&bytes);
    MEMO.lock().ok()?.get_or_insert_with(Default::default).insert(id, k.clone());
    Some(k)
}

fn key_of(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        h ^= u64::from_le_bytes(w.try_into().unwrap_or_default());
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for &b in words.remainder() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}{:012x}", bytes.len() as u64 & 0xffff_ffff_ffff)
}

/// What a cache entry was made from: the song's content key, then (for people and for the stale
/// check) its file name, size and the path it had here, the mode and the models.
fn stamp(file: &Path, mode: Mode) -> Option<String> {
    let key = content_key(file)?;
    let size = std::fs::metadata(file).ok()?.len();
    let name = file.file_name()?.to_string_lossy().to_string();
    Some(format!("key={key}\nname={name}\nsize={size}\npath={}\nmode={}\nmodels={MODEL_VERSION}\n", file.display(), mode.name()))
}

fn field<'a>(meta: &'a str, k: &str) -> Option<&'a str> {
    meta.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('=')))
}

fn entry_of(store: &Path, key: &str, mode: Mode) -> PathBuf {
    store.join(format!("{key}-{}", mode.name()))
}

/// The songs with finished stems in `store` for `mode`, by file name (lower case) and by the
/// path they were made from: the browser's stems mark. `cached` checks the song's content
/// before its stems load.
pub fn ready(store: &Path, mode: Mode) -> std::collections::HashSet<String> {
    let Ok(rd) = std::fs::read_dir(store) else { return Default::default() };
    rd.flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(&format!("-{}", mode.name())))
        .filter_map(|e| std::fs::read_to_string(e.path().join("stems.txt")).ok())
        .flat_map(|t| [field(&t, "name").map(str::to_lowercase), field(&t, "path").map(str::to_string)])
        .flatten()
        .collect()
}

/// "Remove Stems": the stems of `file` in `store` (every mode made) are deleted. They are
/// Harvesta's own data, made again by Generate Stems; the song is never touched. Returns how many
/// entries went.
pub fn remove(store: &Path, file: &Path) -> usize {
    let Some(key) = content_key(file) else { return 0 };
    let mut n = 0;
    for mode in [Mode::Standard, Mode::VocalModel] {
        let dir = entry_of(store, &key, mode);
        // only a whole entry of this song (named by its key and mode), nothing else in the store
        if whole(&dir).is_some_and(|(k, m)| k == key && m == mode) && std::fs::remove_dir_all(&dir).is_ok() {
            n += 1;
        }
    }
    n
}

/// The stems of `file` in `store` when they are there and were made from a song with this very
/// content (wherever it was), in this mode, by these models.
pub fn cached(store: &Path, file: &Path, mode: Mode) -> Option<PathBuf> {
    let key = content_key(file)?;
    let dir = entry_of(store, &key, mode);
    let meta = std::fs::read_to_string(dir.join("stems.txt")).ok()?;
    let valid_models = field(&meta, "models").is_some_and(|m| m == MODEL_VERSION || m.starts_with("photon-"));
    (field(&meta, "key") == Some(key.as_str()) && field(&meta, "mode") == Some(mode.name()) && valid_models).then_some(dir)
}

/// Write DECKS-compatible `stems.txt` metadata inside a Photon-separated store entry
/// so `cached`, `ready`, `whole`, `remove`, `export`, `import`, and `read_cache_packed` all
/// recognise it alongside `stems.json`, preserving variable-stem fields (`sr`, `model_sr`, `stems`).
pub(crate) fn write_photon_stems_meta(dir: &Path, file: &Path, mode: Mode, algorithm: StemAlgorithm, frames: usize) -> Result<(), String> {
    let existing = std::fs::read_to_string(dir.join("stems.txt")).unwrap_or_default();
    let sr = field(&existing, "sr").map(str::to_string);
    let model_sr = field(&existing, "model_sr").map(str::to_string);
    let stems_list = field(&existing, "stems").map(str::to_string);
    let format = field(&existing, "format").unwrap_or("flac16").to_string();
    write_photon_stems_meta_fields(
        dir,
        file,
        mode,
        algorithm,
        frames,
        sr.as_deref(),
        model_sr.as_deref(),
        stems_list.as_deref(),
        &format,
    )
}

#[cfg(any(feature = "stems", test))]
pub(crate) fn finalize_photon_stem_store(
    dir: &Path,
    file: &Path,
    mode: Mode,
    algorithm: StemAlgorithm,
    manifest: &combine_io::stems_runtime::StemStoreManifest,
) -> Result<(), String> {
    let sr = manifest.sample_rate.to_string();
    let model_sr = manifest.model_sample_rate.to_string();
    let stems_list = manifest.stems.join(",");
    write_photon_stems_meta_fields(
        dir,
        file,
        mode,
        algorithm,
        manifest.frames,
        Some(&sr),
        Some(&model_sr),
        Some(&stems_list),
        &manifest.format,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_photon_stems_meta_fields(
    dir: &Path,
    file: &Path,
    mode: Mode,
    algorithm: StemAlgorithm,
    frames: usize,
    sr: Option<&str>,
    model_sr: Option<&str>,
    stems_list: Option<&str>,
    format: &str,
) -> Result<(), String> {
    let key = content_key(file).ok_or("the song file cannot be read")?;
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    let name = file.file_name().ok_or("no file name")?.to_string_lossy().to_string();
    let algo_id = algorithm.photon_id().unwrap_or("stem1");
    let mut txt = format!(
        "key={key}\nname={name}\nsize={size}\npath={}\nmode={}\nmodels=photon-{algo_id}\nengine=photon\nalgorithm={algo_id}\n",
        file.display(),
        mode.name(),
    );
    if let Some(sr) = sr.filter(|s| !s.is_empty()) {
        txt.push_str(&format!("sr={sr}\n"));
    }
    if let Some(msr) = model_sr.filter(|s| !s.is_empty()) {
        txt.push_str(&format!("model_sr={msr}\n"));
    }
    txt.push_str(&format!("frames={frames}\n"));
    if let Some(stems) = stems_list.filter(|s| !s.is_empty()) {
        txt.push_str(&format!("stems={stems}\n"));
    }
    txt.push_str(&format!("format={format}\n"));
    crate::safe_write::write_atomic(&dir.join("stems.txt"), txt.as_bytes(), false).map_err(|e| e.to_string())
}

/// Stems in `store` were made from `file` at this path, but the song has changed since: they are
/// stale (and are not used).
pub fn stale(store: &Path, file: &Path, mode: Mode) -> bool {
    if cached(store, file, mode).is_some() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(store) else { return false };
    let here = file.display().to_string();
    rd.flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(&format!("-{}", mode.name())))
        .filter_map(|e| std::fs::read_to_string(e.path().join("stems.txt")).ok())
        .any(|t| field(&t, "path") == Some(here.as_str()))
}

/// An entry folder is whole: its four stems (or variable stems listed in `stems.txt`, or compact masks)
/// and a `stems.txt` naming its key, mode and length, with the folder named after them.
fn whole(dir: &Path) -> Option<(String, Mode)> {
    let meta = std::fs::read_to_string(dir.join("stems.txt")).ok()?;
    let key = field(&meta, "key")?.to_string();
    let mode = Mode::parse(field(&meta, "mode")?)?;
    field(&meta, "frames")?.parse::<usize>().ok()?;
    let named = dir.file_name()?.to_string_lossy() == format!("{key}-{}", mode.name());
    let files = entry_files(&meta).iter().all(|n| std::fs::metadata(dir.join(n)).is_ok_and(|m| m.len() > 0));
    (named && files).then_some((key, mode))
}

/// HV-084 phase C: the files an entry holds, by its `stems.txt` (`format=masks`: compact;
/// `stems=...`: variable named `.flac` stems; default: the 4 canonical `STEMS`).
fn entry_files(meta: &str) -> Vec<String> {
    if field(meta, "format") == Some("masks") {
        return vec![MASKS_FILE.to_string()];
    }
    if let Some(list) = field(meta, "stems") {
        let parsed: Vec<String> = list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("{s}.flac"))
            .collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }
    STEMS.iter().map(|n| format!("{n}.flac")).collect()
}

const MASKS_FILE: &str = "masks.bin";

/// HV-171 (F): what the app wants of a separation child travels in the child's ARGUMENTS, never in the environment
/// (a release build ignores HARVESTA_* variables, so a flag in one would silently do nothing in a shipped Harvesta).
/// After the positional arguments: `--share-half` (a song the user asked for is made while decks may play: the child
/// takes half the cores, as the live stems do), `--compact` (compact stems are made, HV-084 phase C), `--upgrade` (a
/// compact entry in the store does not end the job: it is made again as 16-bit FLAC, HV-173).
pub const ARG_SHARE_HALF: &str = "--share-half";
pub const ARG_COMPACT: &str = "--compact";
pub const ARG_UPGRADE: &str = "--upgrade";
/// HV-222 "Eco stems (fewer threads)": the child uses at most `ECO_THREADS` threads (less heat, a longer wait).
pub const ARG_ECO: &str = "--eco";
pub const ECO_THREADS: usize = 4;

/// What the app asked of this child, from its arguments.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChildFlags {
    pub share_half: bool,
    pub compact: bool,
    pub upgrade: bool,
    pub eco: bool,
}

/// The flags in the arguments after the positional ones; an unknown argument is an error (a typo must not be a silent
/// no-op).
pub fn parse_child_flags(rest: &[String]) -> Result<ChildFlags, String> {
    let mut f = ChildFlags::default();
    for a in rest {
        match a.as_str() {
            ARG_SHARE_HALF => f.share_half = true,
            ARG_COMPACT => f.compact = true,
            ARG_UPGRADE => f.upgrade = true,
            ARG_ECO => f.eco = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(f)
}

/// The model's thread count: `cores` (one per physical core), at most `ECO_THREADS` with Eco, then half
/// (rounded up) while decks may play.
pub fn separation_threads(cores: usize, flags: ChildFlags) -> usize {
    let t = if flags.eco { cores.min(ECO_THREADS) } else { cores };
    if flags.share_half { t.div_ceil(2) } else { t }.max(1)
}

static FLAG_COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FLAG_UPGRADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The child records its flags once, at its start (the store step and `prepare` read them).
fn set_child_flags(f: ChildFlags) {
    FLAG_COMPACT.store(f.compact, Relaxed);
    FLAG_UPGRADE.store(f.upgrade, Relaxed);
}

/// HV-094 (rulings of 16 Nov 2026): while three or more Stem Decks play with key lock, a song the user
/// asked for is made on one thread. The child's ONNX session has its threads fixed when it opens, so
/// it paces itself instead: told `slow`, it sleeps as long as each segment took (about half the
/// processor time, as one thread of two); told `full`, it runs flat out. Consulted before each
/// segment (the `may_run` check), and while paused.
pub struct Pacer {
    slow: std::sync::Arc<std::sync::atomic::AtomicBool>,
    t0: std::time::Instant,
    last: std::sync::atomic::AtomicU64,
}

impl Pacer {
    pub fn new(slow: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Pacer {
        Pacer { slow, t0: std::time::Instant::now(), last: std::sync::atomic::AtomicU64::new(0) }
    }

    /// Returns `ok` after sleeping, when slow, for the time since the last call (at most 4 s).
    pub fn gate(&self, ok: bool) -> bool {
        let now = || self.t0.elapsed().as_millis() as u64 + 1;
        if self.slow.load(Relaxed) {
            let prev = self.last.load(Relaxed);
            if prev > 0 {
                std::thread::sleep(std::time::Duration::from_millis(now().saturating_sub(prev).min(4000)));
            }
        }
        self.last.store(now(), Relaxed);
        ok
    }
}

/// HV-178: while a deck plays, the store step (the last half minute of a job: resampling the stems and writing four
/// FLACs) runs only on the processors the audio callback does not use, so it cannot take a processor from the audio, the
/// screen or the sampler (measured on the Yoga, 18 Nov 2026: with the store on all processors a deck's audio had 10 late
/// callbacks and 2 gaps and the screen fell to 38 fps; pinned to the two processors the audio does not use: 0 late, 0
/// gaps, 58 fps, the job 15 % longer). The app tells the child over its input: `deck on <hex mask>` (the processors to
/// keep to, worked out by the app then), `deck on` (a deck plays, no mask known: nothing to pin to) or `deck off`. There
/// is no setting in the environment: with no message the child runs unpinned.
static STORE_PIN_WANT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static STORE_PIN_HAVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What a line from the app says about the decks: the mask to pin to (0: none, run on every processor); None when it
/// is not a `deck` line.
pub fn parse_deck_line(line: &str) -> Option<u64> {
    let rest = line.trim().strip_prefix("deck ")?;
    if rest == "off" {
        return Some(0);
    }
    let on = rest.strip_prefix("on")?.trim();
    if on.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(on.trim_start_matches("0x"), 16).ok().filter(|&m| m != 0).or(Some(0))
}

/// What to do with the process's affinity given the mask wanted and the mask in force (0: every processor).
#[derive(Debug, PartialEq)]
pub enum PinAction {
    Pin(u64),
    Unpin,
    Nothing,
}

pub fn pin_action(want: u64, have: u64) -> PinAction {
    match (want, have) {
        (0, 0) => PinAction::Nothing,
        (0, _) => PinAction::Unpin,
        (w, h) if w == h => PinAction::Nothing,
        (w, _) => PinAction::Pin(w),
    }
}

/// The store's watcher (HV-178, after the Yoga run of 18 Nov 2026 where a deck stopped 11-22 s into a 46-51 s store
/// and the affinity was never given back): the store's long parts (the FLAC encodes and writes) have no steps of their
/// own to check at, so a thread of its own looks at the app's latest word every 200 ms for as long as the store runs
/// and pins or releases the process as it says. The steps in `store_stems` stay (they act at once at the start).
pub struct PinWatch {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    /// the store's own watch: says at the end of the job a failure still in force
    reports: bool,
}

impl PinWatch {
    /// Calls `step` now and then (every 200 ms) until dropped.
    pub fn start_with(step: fn()) -> PinWatch {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s = stop.clone();
        let handle = std::thread::Builder::new()
            .name("store pin watch".into())
            .spawn(move || {
                while !s.load(Relaxed) {
                    step();
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            })
            .ok();
        PinWatch { stop, handle, reports: false }
    }

    pub fn start() -> PinWatch {
        let mut w = PinWatch::start_with(store_pin_step);
        w.reports = true;
        w
    }
}

impl Drop for PinWatch {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        // a pin or a release that was still failing when the job ended is said once as such
        if let Some(line) = self.reports.then(take_failure).flatten() {
            println!("{line} (still failing when the job ended)");
        }
    }
}

/// The pin or release failure now in force: its kind, and the line said for it.
static FAILING: std::sync::Mutex<Option<(&'static str, String)>> = std::sync::Mutex::new(None);

/// A failed pin or release is logged when it STARTS (or changes kind), never again at each 200 ms retry.
fn fail_on_change(kind: &'static str, line: String) {
    if let Ok(mut f) = FAILING.lock() {
        if f.as_ref().map(|(k, _)| *k) != Some(kind) {
            println!("{line}");
        }
        *f = Some((kind, line));
    }
}

/// A pin or release that worked: no failure is in force any more.
fn failure_over() {
    if let Ok(mut f) = FAILING.lock() {
        *f = None;
    }
}

/// The failure still in force (the last line said for it), if any; cleared.
fn take_failure() -> Option<String> {
    FAILING.lock().ok().and_then(|mut f| f.take()).map(|(_, l)| l)
}

/// Says a line to the app once (the same failure is not repeated at every 200 ms check).
fn say_once(line: &str) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    if let Ok(mut l) = LAST.lock() {
        if *l != line {
            println!("{line}");
            *l = line.to_string();
        }
    }
}

/// At each step of the store: pins the child (after its model has finished) to the processors the app named while a
/// deck plays, and lets it go again when the decks stop; says so in the health log (`stems_settings`).
fn store_pin_step() {
    let have = STORE_PIN_HAVE.load(Relaxed);
    match pin_action(STORE_PIN_WANT.load(Relaxed), have) {
        PinAction::Nothing => {}
        PinAction::Pin(m) => {
            let r = crate::sys::pin_process(m as usize);
            // a log line says only what was READ BACK ("verified" only when every thread is where it was asked); a pin
            // that did not hold is said so, and tried again at the next step
            if r.pin_held() {
                STORE_PIN_HAVE.store(m, Relaxed);
                failure_over();
                if crate::build_info::test_build() {
                    let rec = crate::sys::narrow_record();
                    println!("settings store DIAGNOSTIC (test build only) own thread masks recorded at the pin: {}", crate::sys::narrow_now(&rec));
                }
                println!("settings store threads {} {} (a deck plays)", resample_threads(), r.words());
            } else {
                fail_on_change("pin", format!("settings store pin failed: {}", r.words()));
            }
        }
        PinAction::Unpin => {
            let rec = if crate::build_info::test_build() { crate::sys::narrow_record() } else { Vec::new() };
            let r = crate::sys::unpin_process();
            if r.release_safe() {
                // the safety bar: the process mask is back and no thread is left at the pinned mask; the line says exactly
                // what else was found (threads not at their recorded mask, threads not readable)
                STORE_PIN_HAVE.store(0, Relaxed);
                failure_over();
                println!("settings store threads {} {} (the decks stopped)", resample_threads(), r.words());
                // a second read 2 s later, so a later change is visible
                let (expected, pinned) = (r.expected, r.pinned);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    println!("settings store 2 s after the release: {}", crate::sys::look_after_release(expected, pinned).words());
                });
                if crate::build_info::test_build() {
                    // evidence for the threads that had their own narrower mask (OpenVINO's pair on the Yoga): right after the
                    // release, and again 1 s and 3 s later, in case something else puts them back
                    println!("settings store DIAGNOSTIC (test build only) own thread masks right after the release: {}", crate::sys::narrow_now(&rec));
                    std::thread::spawn(move || {
                        for (after, secs) in [(1u64, 1u64), (3, 2)] {
                            std::thread::sleep(std::time::Duration::from_secs(secs));
                            println!("settings store DIAGNOSTIC (test build only) own thread masks {after} s after the release: {}", crate::sys::narrow_now(&rec));
                        }
                    });
                }
            } else {
                // the pin stays recorded as in force, so the next step tries again
                fail_on_change("release", format!("settings store release failed: {}", r.words()));
            }
        }
    }
}

#[cfg(feature = "stems")]
fn compact() -> bool {
    FLAG_COMPACT.load(Relaxed)
}

/// Copies an entry folder to `dest/<its name>`: into `<name>.part-<pid>` first, renamed into
/// place only when every file is there (a stopped copy leaves no entry that looks finished).
fn copy_entry(src: &Path, dest: &Path) -> Result<PathBuf, String> {
    let name = src.file_name().ok_or("no folder name")?.to_string_lossy().to_string();
    let to = dest.join(&name);
    let part = dest.join(format!("{name}.part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let copied = (|| -> Result<(), String> {
        // stems.txt last, as when the stems were made
        let meta = std::fs::read_to_string(src.join("stems.txt")).map_err(|e| format!("stems.txt: {e}"))?;
        let mut files = entry_files(&meta);
        if src.join("stems.json").is_file() {
            files.push("stems.json".to_string());
        }
        files.push("stems.txt".to_string());
        for n in files {
            std::fs::copy(src.join(&n), part.join(&n)).map_err(|e| format!("{n}: {e}"))?;
        }
        Ok(())
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&to);
    std::fs::rename(&part, &to).map_err(|e| {
        let _ = std::fs::remove_dir_all(&part);
        e.to_string()
    })?;
    Ok(to)
}

/// What an export or import did, for the status line and the log.
#[derive(Default, Debug)]
pub struct Moved {
    pub copied: usize,
    /// Songs without stems in the store (export), or entries left out with the reason (import).
    pub skipped: Vec<String>,
}

/// "Export stems...": the stems of `files` (every mode made) from `store` into `dest`, one
/// folder per song and mode, as in the store. Nothing is written next to the songs.
pub fn export(store: &Path, files: &[PathBuf], dest: &Path) -> Result<Moved, String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut out = Moved::default();
    for f in files {
        let mut any = false;
        for mode in [Mode::Standard, Mode::VocalModel] {
            if let Some(dir) = cached(store, f, mode) {
                copy_entry(&dir, dest)?;
                out.copied += 1;
                any = true;
            }
        }
        if !any {
            out.skipped.push(format!("{}: no stems", f.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    Ok(out)
}

/// "Import stems...": entries from `src` (an export) into `store`. Each must be whole; when the
/// collection has a song of the same file name and size (`songs`), its content must match the
/// entry's key, or the entry is skipped and reported (another version of the song).
pub fn import(src: &Path, store: &Path, songs: &[PathBuf]) -> Result<Moved, String> {
    std::fs::create_dir_all(store).map_err(|e| e.to_string())?;
    let mut out = Moved::default();
    let rd = std::fs::read_dir(src).map_err(|e| e.to_string())?;
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.to_string_lossy().contains(".part-")).collect();
    dirs.sort();
    for dir in dirs {
        let label = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
        let Some((key, _)) = whole(&dir) else {
            out.skipped.push(format!("{label}: not a whole stems folder"));
            continue;
        };
        let meta = std::fs::read_to_string(dir.join("stems.txt")).unwrap_or_default();
        let name = field(&meta, "name").unwrap_or("").to_lowercase();
        let size = field(&meta, "size").and_then(|v| v.parse::<u64>().ok());
        let alike: Vec<&PathBuf> = songs
            .iter()
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name) && std::fs::metadata(p).ok().map(|m| m.len()) == size)
            .collect();
        if !alike.is_empty() && !alike.iter().any(|p| content_key(p).as_deref() == Some(key.as_str())) {
            out.skipped.push(format!("{label} ({name}): the song here differs from the one the stems were made from"));
            continue;
        }
        copy_entry(&dir, store)?;
        out.copied += 1;
    }
    Ok(out)
}

/// Write the four stems (interleaved stereo at `sr`) as 16-bit FLAC, `<stem>.flac`, with
/// `stems.txt` last: into a folder of its own first, renamed into place only when everything is
/// written, so a failed or stopped write never leaves an entry that looks finished.
#[cfg(feature = "stems")]
pub fn write_cache(store: &Path, file: &Path, mode: Mode, sr: u32, stems: &[Vec<f32>; 4]) -> Result<PathBuf, String> {
    let meta = stamp(file, mode).ok_or("the song file cannot be read")?;
    let dir = entry_of(store, &content_key(file).ok_or("the song file cannot be read")?, mode);
    let part = store.join(format!("{}.part-{}", dir.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let written = (|| -> Result<(), String> {
        let len = stems[0].len();
        if stems.iter().any(|s| s.len() != len) {
            return Err("the stems differ in length".into());
        }
        // the four encodes run side by side inside the same core budget as the separation (a wave of
        // `resample_threads()` at a time; 1 = one after another, as before)
        let width = resample_threads().min(4);
        for wave in STEMS.iter().zip(stems).collect::<Vec<_>>().chunks(width) {
            let done: Vec<(&str, Result<Vec<u8>, String>, f64)> = std::thread::scope(|sc| {
                let jobs: Vec<_> = wave
                    .iter()
                    .map(|(name, s)| {
                        let (name, s) = (**name, *s);
                        sc.spawn(move || {
                            let t0 = std::time::Instant::now();
                            let r = flac(s, sr);
                            (name, r, t0.elapsed().as_secs_f64() * 1000.0)
                        })
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().unwrap_or(("", Err("flac thread".into()), 0.0))).collect()
            });
            for (name, r, enc) in done {
                let t0 = std::time::Instant::now();
                std::fs::write(part.join(format!("{name}.flac")), r?).map_err(|e| e.to_string())?;
                tnote(&format!("store_flac stem={name} encode_ms={enc:.0} write_ms={:.0} width={width}", t0.elapsed().as_secs_f64() * 1000.0));
            }
        }
        std::fs::write(part.join("stems.txt"), format!("{meta}frames={}
", len / 2)).map_err(|e| e.to_string())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    finish_entry(&part, &dir, upgrading())?;
    Ok(dir)
}

/// HV-173: `part` (a finished audio entry in the making) takes the place of `dir`. With `check` (an upgrade) every
/// stem must first decode to the whole length; if not, `part` is deleted and the old entry is left as it was.
fn finish_entry(part: &Path, dir: &Path, check: bool) -> Result<(), String> {
    if check {
        if let Err(e) = read_cache_packed(part) {
            let _ = std::fs::remove_dir_all(part);
            return Err(format!("the upgraded stems did not check out ({e}); the old ones are kept"));
        }
    }
    install(part, dir)
}

/// HV-173: the finished entry `part` takes the place of `dir` (an older entry of the same song, or none) without
/// ever leaving the song with nothing: the old entry is renamed aside, the new one renamed in, and only then is the
/// old one deleted; if the second rename fails the old one is put back. A stop between the two renames is mended by
/// `recover_interrupted`. (Leftover `.part-` folders are not touched here: they may belong to a child still working.)
fn install(part: &Path, dir: &Path) -> Result<(), String> {
    let old = dir.with_file_name(format!("{}.old-{}", dir.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let _ = std::fs::remove_dir_all(&old);
    let had = dir.exists();
    if had {
        if let Err(e) = std::fs::rename(dir, &old) {
            let _ = std::fs::remove_dir_all(part);
            return Err(format!("the old stems could not be set aside: {e}"));
        }
    }
    match std::fs::rename(part, dir) {
        Ok(()) => {
            if had {
                let _ = std::fs::remove_dir_all(&old);
            }
            Ok(())
        }
        Err(e) => {
            if had {
                let _ = std::fs::rename(&old, dir);
            }
            let _ = std::fs::remove_dir_all(part);
            Err(e.to_string())
        }
    }
}

/// HV-173: mend what a stop in the middle of `install` left: an entry set aside (`<name>.old-<pid>`) whose own folder
/// is missing is put back (the song keeps its stems); one whose folder is there is the leftover of a finished swap and
/// is deleted. Returns how many were mended.
pub fn recover_interrupted(store: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(store) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(i) = name.find(".old-") {
            let home = store.join(&name[..i]);
            if home.exists() {
                n += std::fs::remove_dir_all(e.path()).is_ok() as usize;
            } else {
                n += std::fs::rename(e.path(), &home).is_ok() as usize;
            }
        }
    }
    n
}

/// HV-173: the song is being made again at a higher level (`--upgrade`); a compact entry already in the store does not
/// end the job.
fn upgrading() -> bool {
    FLAG_UPGRADE.load(Relaxed)
}

/// HV-173: a compact entry in the store, with what is needed to make it again at 16-bit FLAC.
#[derive(Clone, Debug, PartialEq)]
pub struct CompactEntry {
    /// the song's file as it was when the stems were made (it may have moved: then it is not offered)
    pub file: PathBuf,
    pub mode: Mode,
    pub frames: usize,
}

/// HV-173: the compact entries of `store` whose song is still where it was (with the size it had): the ones an
/// upgrade can redo. Reads `stems.txt` files only; no song is opened.
pub fn compact_entries(store: &Path) -> Vec<CompactEntry> {
    let Ok(rd) = std::fs::read_dir(store) else { return Vec::new() };
    let mut v: Vec<CompactEntry> = rd
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().contains(".part-") && !e.file_name().to_string_lossy().contains(".old-"))
        .filter_map(|e| {
            let meta = std::fs::read_to_string(e.path().join("stems.txt")).ok()?;
            if field(&meta, "format") != Some("masks") {
                return None;
            }
            let file = PathBuf::from(field(&meta, "path")?);
            let size: u64 = field(&meta, "size")?.parse().ok()?;
            (std::fs::metadata(&file).ok()?.len() == size).then_some(())?;
            Some(CompactEntry { file, mode: Mode::parse(field(&meta, "mode")?)?, frames: field(&meta, "frames")?.parse().ok()? })
        })
        .collect();
    v.sort_by(|a, b| a.file.cmp(&b.file));
    v
}

/// HV-084 phase C: compact stems: the masks as `masks.bin` and `stems.txt` (`format=masks`), made
/// whole in a folder of their own first, as `write_cache` does.
pub fn write_masks(store: &Path, file: &Path, mode: Mode, masks: &crate::stemmask::Masks) -> Result<PathBuf, String> {
    let meta = stamp(file, mode).ok_or("the song file cannot be read")?;
    let dir = entry_of(store, &content_key(file).ok_or("the song file cannot be read")?, mode);
    let part = store.join(format!("{}.part-{}", dir.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let written = std::fs::write(part.join(MASKS_FILE), masks.to_bytes()).and_then(|_| std::fs::write(part.join("stems.txt"), format!("{meta}format=masks\nframes={}\n", masks.frames)));
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e.to_string());
    }
    install(&part, &dir)?;
    Ok(dir)
}

/// 16-bit values of the float samples with TPDF dither: plus or minus one least significant bit,
/// triangular (two uniform draws), from a fixed-seed xorshift generator, so the same stems always give
/// the same file (reproducible per song) and quiet passages keep no rounding distortion; no noise
/// shaping. The stored stems are 16-bit at the song's rate (the user, 16 Nov 2026).
#[cfg(any(test, feature = "stems"))]
pub(crate) fn quantize_dithered(x: &[f32]) -> Vec<i32> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    x.iter()
        .map(|v| {
            let d = uniform() - uniform();
            ((v.clamp(-1.0, 1.0) * 32767.0 + d).round()).clamp(-32767.0, 32767.0) as i32
        })
        .collect()
}

/// Interleaved stereo as a 16-bit FLAC file's bytes, padded with silence to whole blocks (a
/// short last frame from flacenc 0.5 does not decode; `stems.txt` keeps the true length).
#[cfg(feature = "stems")]
fn flac(x: &[f32], sr: u32) -> Result<Vec<u8>, String> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let config = flacenc::config::Encoder::default().into_verified().map_err(|e| format!("{e:?}"))?;
    let mut samples = quantize_dithered(x);
    samples.resize((samples.len() / 2).div_ceil(config.block_size) * config.block_size * 2, 0);
    let source = flacenc::source::MemSource::from_samples(&samples, 2, 16, sr as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size).map_err(|e| format!("{e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|e| format!("{e:?}"))?;
    Ok(sink.as_slice().to_vec())
}

/// A cache entry as stored: the four stems (interleaved stereo) and their rate, or (compact,
/// HV-084 phase C) the masks that make them from the song.
pub enum Stored {
    Audio([Vec<f32>; 4], u32),
    Masks(crate::stemmask::Masks),
}

impl Stored {
    /// The four stems, made from `song` (interleaved stereo at `sr`) for compact ones; an error
    /// when they do not fit it.
    pub fn stems_for(self, song: &[f32], sr: u32) -> Result<[Vec<f32>; 4], String> {
        let (data, at) = match self {
            Stored::Audio(d, at) => (d, at),
            Stored::Masks(m) => {
                if m.sr != sr || m.frames * 2 != song.len() {
                    return Err("the compact stems do not fit the song".into());
                }
                (m.stems(song), sr)
            }
        };
        if at != sr || data.iter().any(|x| x.len() != song.len()) {
            return Err("the stems do not fit the song (made from another version of the file?)".into());
        }
        Ok(data)
    }
}

/// Map stored `.flac` stems in `dir` onto DECKS's 4-stem deck mixer slots `[drums, bass, other, vocals]`.
/// When `Music4Stems` / `Music4Ultra` / legacy ONNX stems are present, reads `drums/bass/other/vocals.flac`
/// directly. Variable stem stores (`Music6Stems`, `Voice2Stems`, `Cinema4Stems`, `DrumSep`,
/// `VoiceSeparator`, `VoiceEnhance*`) map/fold cleanly into the 4 mixer slots without altering disk files.
fn four_stem_slot_sources(dir: &Path, meta: &str) -> [Vec<String>; 4] {
    let has = |name: &str| dir.join(format!("{name}.flac")).is_file();
    let collect = |names: &[&str]| -> Vec<String> {
        names
            .iter()
            .filter(|n| has(n))
            .map(|n| (*n).to_string())
            .collect()
    };

    if has("guitar") || has("piano") {
        return [
            collect(&["drums"]),
            collect(&["bass"]),
            collect(&["other", "guitar", "piano"]),
            collect(&["vocals"]),
        ];
    }
    if STEMS.iter().all(|n| has(n)) {
        return STEMS.map(|n| vec![n.to_string()]);
    }
    if has("voice") && has("instrumental") {
        return [Vec::new(), Vec::new(), vec!["instrumental".into()], vec!["voice".into()]];
    }
    if has("voice") && has("background") {
        return [Vec::new(), Vec::new(), vec!["background".into()], vec!["voice".into()]];
    }
    if has("voice") && (has("noise") || has("reverb")) {
        return [Vec::new(), Vec::new(), collect(&["noise", "reverb"]), vec!["voice".into()]];
    }
    if has("dialogue") {
        return [
            collect(&["effects"]),
            collect(&["music"]),
            collect(&["other"]),
            vec!["dialogue".into()],
        ];
    }
    if ["kick", "snare", "toms", "hihat", "cymbals"].iter().any(|n| has(n)) {
        return [
            collect(&["kick"]),
            collect(&["snare"]),
            collect(&["cymbals", "hihat"]),
            collect(&["toms", "other"]),
        ];
    }
    let _ = field(meta, "stems");
    STEMS.map(|n| vec![n.to_string()])
}

/// A cache entry, as stored.
pub fn read_cache(dir: &Path) -> Result<Stored, String> {
    let meta = std::fs::read_to_string(dir.join("stems.txt")).map_err(|e| e.to_string())?;
    let frames: usize = meta.lines().find_map(|l| l.strip_prefix("frames=")).and_then(|v| v.parse().ok()).ok_or("stems.txt has no length")?;
    if field(&meta, "format") == Some("masks") {
        let m = crate::stemmask::Masks::from_bytes(&std::fs::read(dir.join(MASKS_FILE)).map_err(|e| e.to_string())?)?;
        if m.frames != frames {
            return Err("the compact stems are not their song's length".into());
        }
        return Ok(Stored::Masks(m));
    }
    let slots = four_stem_slot_sources(dir, &meta);
    let mut out: [Vec<f32>; 4] = Default::default();
    let mut sr = field(&meta, "sr").and_then(|v| v.parse().ok()).unwrap_or(0);
    for (k, sources) in slots.iter().enumerate() {
        if sources.is_empty() {
            out[k] = vec![0.0; frames * 2];
            continue;
        }
        for (idx, name) in sources.iter().enumerate() {
            let d = crate::track::decode_file(&dir.join(format!("{name}.flac")), crate::track::Timeline::Gapless)?;
            sr = d.sr;
            let mut buf = d.data;
            buf.truncate(frames * 2);
            if buf.len() != frames * 2 {
                return Err(format!("{name}.flac is shorter than its song"));
            }
            if idx == 0 {
                out[k] = buf;
            } else {
                for (acc, &v) in out[k].iter_mut().zip(&buf) {
                    *acc += v;
                }
            }
        }
    }
    if sr == 0 {
        return Err("stems store has no audio files".into());
    }
    Ok(Stored::Audio(out, sr))
}

/// Is this cache entry the compact (masks) kind?
pub fn cache_is_masks(dir: &Path) -> Result<bool, String> {
    let meta = std::fs::read_to_string(dir.join("stems.txt")).map_err(|e| e.to_string())?;
    Ok(field(&meta, "format") == Some("masks"))
}

/// The four stems of an audio entry as the deck keeps them (16-bit, interleaved stereo), read one
/// stem at a time: each FLAC is decoded to 32-bit, converted and freed before the next, so a load
/// holds one 32-bit stem at a time (about 150 MB for a 7-minute song) and not four (HV-094
/// overnight soak, 16 Nov: 1.6 to 1.8 GB against the 1.5 GB budget). The values are the ones
/// `StemAudio::new` makes from the 32-bit stems.
pub fn read_cache_packed(dir: &Path) -> Result<([Vec<i16>; 4], u32), String> {
    let meta = std::fs::read_to_string(dir.join("stems.txt")).map_err(|e| e.to_string())?;
    let frames: usize = meta.lines().find_map(|l| l.strip_prefix("frames=")).and_then(|v| v.parse().ok()).ok_or("stems.txt has no length")?;
    if field(&meta, "format") == Some("masks") {
        return Err("compact stems have no audio files".into());
    }
    let slots = four_stem_slot_sources(dir, &meta);
    let mut out: [Vec<i16>; 4] = Default::default();
    let mut sr = field(&meta, "sr").and_then(|v| v.parse().ok()).unwrap_or(0);
    for (k, sources) in slots.iter().enumerate() {
        if sources.is_empty() {
            out[k] = vec![0i16; frames * 2];
            continue;
        }
        for (idx, name) in sources.iter().enumerate() {
            // decoded in chunks straight into 16-bit: no 32-bit stem is ever held (HV-021, the load peak)
            let (rate, mut d) = crate::track::decode_file_i16(&dir.join(format!("{name}.flac")))?;
            sr = rate;
            d.truncate(frames * 2);
            if d.len() != frames * 2 {
                return Err(format!("{name}.flac is shorter than its song"));
            }
            if idx == 0 {
                out[k] = d;
            } else {
                for (acc, &v) in out[k].iter_mut().zip(&d) {
                    *acc = acc.saturating_add(v);
                }
            }
        }
    }
    if sr == 0 {
        return Err("stems store has no audio files".into());
    }
    Ok((out, sr))
}

/// HV-081's job for one song: its stems in the store, made now unless they are there already.
/// The song is loaded as a deck loads it (so the stems line up with the deck's samples), taken
/// to 44.1 kHz for the models and back. Nothing is written next to the song.
#[cfg(feature = "stems")]
pub fn prepare(models: &Path, store: &Path, file: &Path, mode: Mode, threads: usize, progress: impl FnMut(f32), cancel: &AtomicBool, may_run: &dyn Fn() -> bool, paused: &mut dyn FnMut(bool)) -> Result<PathBuf, String> {
    recover_interrupted(store);
    if let Some(dir) = cached(store, file, mode) {
        // HV-173: an upgrade redoes a compact entry; the compact one stays until the new one is checked and in place
        if !(upgrading() && cache_is_masks(&dir).unwrap_or(false)) {
            return Ok(dir);
        }
    }
    let t = crate::track::load_file_quiet(file, String::new(), String::new())?;
    tmark("song_decoded");
    // the stop and the pause rule hold while the song is taken to the models' rate too
    let go = |paused: &mut dyn FnMut(bool)| -> bool {
        if cancel.load(Relaxed) {
            return false;
        }
        if !may_run() {
            paused(true);
            while !may_run() {
                if cancel.load(Relaxed) {
                    return false;
                }
                std::thread::sleep(PAUSE_POLL);
            }
            paused(false);
        }
        true
    };
    let at = resample_checked(&t.data, t.sr, RATE, &mut || go(&mut *paused)).ok_or("cancelled")?;
    tmark("song_resampled");
    let t0 = std::time::Instant::now();
    let mut first = true;
    let mut progress = progress;
    let mut progress = move |p: f32| {
        if first && p > 0.0 {
            first = false;
            tmark("first_segment_done");
        }
        progress(p)
    };
    let passes = if mode == Mode::VocalModel { 2.0 } else { 1.0 };
    // one model in memory at a time: HT-Demucs over the whole song, then the vocal model's pass
    let mut stems = {
        let mut sep = Separator::open(models, "htdemucs.onnx", threads)?;
        separate_lean(&mut sep, &at, |p| progress(p / passes), cancel, may_run, paused)?
    };
    if mode == Mode::VocalModel {
        let mut sep = Separator::open(models, "htdemucs_ft-3.onnx", threads)?;
        let [_, _, _, vocals] = separate_lean(&mut sep, &at, |p| progress(0.5 + p / 2.0), cancel, may_run, paused)?;
        stems[3] = vocals;
    }
    drop(at);
    tmark("separated");
    let dir = store_stems(store, file, mode, &t, stems, &mut || go(&mut *paused))?;
    tmark("stored");
    crate::health::event("stems", &format!("{}: {} stems in {:.0} s ({:.0} s of audio)", file.display(), mode.name(), t0.elapsed().as_secs_f64(), t.frames as f64 / t.sr as f64));
    Ok(dir)
}

/// The end of a separation: the stems (at the models' rate) back at the song's rate and length,
/// "other" again what is left over, into the store.
#[cfg(feature = "stems")]
fn store_stems(store: &Path, file: &Path, mode: Mode, t: &crate::track::Track, stems: [Vec<f32>; 4], go: &mut dyn FnMut() -> bool) -> Result<PathBuf, String> {
    tnote(&format!("store_start resample_threads={} cores={:?}", resample_threads(), crate::sys::physical_cores()));
    store_pin_step();
    // the app's word about the decks is followed for the whole store, FLAC writes included (dropped when it ends)
    let _watch = PinWatch::start();
    if !compact() {
        // HV-223: one stem at a time (the output is the same bytes as when all four were held together)
        return store_stems_one_at_a_time(store, file, mode, t, stems, go);
    }
    let mut back: Vec<Vec<f32>> = Vec::with_capacity(4);
    for (i, s) in stems.into_iter().enumerate() {
        // a deck that starts or stops playing during the store is followed at each step
        store_pin_step();
        let t0 = std::time::Instant::now();
        back.push(resample_checked(&s, RATE, t.sr, &mut *go).ok_or("cancelled")?);
        tnote(&format!("store_resample stem={i} ms={:.0} threads={}", t0.elapsed().as_secs_f64() * 1000.0, resample_threads()));
    }
    let Ok(mut stems) = <[Vec<f32>; 4]>::try_from(back) else { return Err("the stems were lost".into()) };
    for s in stems.iter_mut() {
        s.resize(t.data.len(), 0.0);
    }
    stems[2] = (0..t.data.len()).map(|i| t.data[i] - stems[0][i] - stems[1][i] - stems[3][i]).collect();
    write_masks(store, file, mode, &crate::stemmask::Masks::make(&stems, t.sr))
}

/// HV-223: the 16-bit FLAC entry made one stem at a time. Each model-rate stem is resampled to the song's rate and
/// length, taken off the running remainder, encoded (beside the next stem's resampling) and freed; "other" is the
/// remainder that is left, written last. The float arithmetic is the same, in the same order, as
/// `data - drums - bass - vocals` of the four-at-once way, so the bytes are the same (a fixture test holds that).
/// The entry is built in a folder of its own with `stems.txt` last and renamed into place at the end, as `write_cache` does.
#[cfg(feature = "stems")]
fn store_stems_one_at_a_time(store: &Path, file: &Path, mode: Mode, t: &crate::track::Track, stems: [Vec<f32>; 4], go: &mut dyn FnMut() -> bool) -> Result<PathBuf, String> {
    let meta = stamp(file, mode).ok_or("the song file cannot be read")?;
    let dir = entry_of(store, &content_key(file).ok_or("the song file cannot be read")?, mode);
    let part = store.join(format!("{}.part-{}", dir.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let len = t.data.len();
    let sr = t.sr;
    let written = (|| -> Result<(), String> {
        let mut rest = t.data.clone();
        let mut pending: Option<std::thread::JoinHandle<(usize, Result<Vec<u8>, String>, f64)>> = None;
        let mut stems = stems;
        // writes the encoded file of the stem encoded beside the last resample, if there is one
        let flush = |p: Option<std::thread::JoinHandle<(usize, Result<Vec<u8>, String>, f64)>>| -> Result<(), String> {
            if let Some(h) = p {
                let (k, r, enc) = h.join().unwrap_or((0, Err("flac thread".into()), 0.0));
                let t0 = std::time::Instant::now();
                std::fs::write(part.join(format!("{}.flac", STEMS[k])), r?).map_err(|e| e.to_string())?;
                tnote(&format!("store_flac stem={} encode_ms={enc:.0} write_ms={:.0} one_at_a_time", STEMS[k], t0.elapsed().as_secs_f64() * 1000.0));
            }
            Ok(())
        };
        for k in [0usize, 1, 3] {
            // a deck that starts or stops playing during the store is followed at each step
            store_pin_step();
            let t0 = std::time::Instant::now();
            let model = std::mem::take(&mut stems[k]);
            let mut s = resample_checked(&model, RATE, sr, &mut *go).ok_or("cancelled")?;
            drop(model);
            tnote(&format!("store_resample stem={k} ms={:.0} threads={}", t0.elapsed().as_secs_f64() * 1000.0, resample_threads()));
            s.resize(len, 0.0);
            for (r, x) in rest.iter_mut().zip(&s) {
                *r -= *x;
            }
            // the previous stem's encode ends before this one starts, so two stems are held at most
            flush(pending.take())?;
            pending = Some(std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                let r = flac(&s, sr);
                (k, r, t0.elapsed().as_secs_f64() * 1000.0)
            }));
        }
        drop(stems);
        flush(pending.take())?;
        store_pin_step();
        let t0 = std::time::Instant::now();
        let r = flac(&rest, sr)?;
        drop(rest);
        std::fs::write(part.join("other.flac"), r).map_err(|e| e.to_string())?;
        tnote(&format!("store_flac stem=other encode_ms={:.0} one_at_a_time", t0.elapsed().as_secs_f64() * 1000.0));
        std::fs::write(part.join("stems.txt"), format!("{meta}frames={}
", len / 2)).map_err(|e| e.to_string())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    finish_entry(&part, &dir, upgrading())?;
    Ok(dir)
}

/// HV-084 phase D: song frames are handed over in blocks of this many (live stems' quality is
/// kept per block, livestems.rs).
pub const LIVE_BLOCK: usize = 512;

/// The window to make next for live stems: the first not done that still lies ahead of the
/// playhead (`at`, models' frames, plus `lead` for the hand-over), else the first not done.
pub fn live_next(plan: &[(usize, (usize, usize))], done: &[bool], at: usize, lead: usize) -> Option<usize> {
    let ahead = (0..plan.len()).find(|&k| !done[k] && plan[k].1.1 > at + lead);
    ahead.or_else(|| done.iter().position(|d| !d))
}

/// The live stems child (`harvesta --separate-live <song> <mode> <models> <store> <outdir>`),
/// started by livestems.rs while the song plays on a Stem Deck (HV-084 phase D, a setting that is
/// off by default). It separates the window at the playhead first and then on ahead of it; each
/// window's own stretch of the song goes out at once, at the song's rate, as a file
/// `<outdir>/r<first>.f32` (drums, bass, vocals one after the other, interleaved stereo f32) and a
/// line `region <first> <end> <file>` (song frames, whole `LIVE_BLOCK`s). When every window is
/// done the stems go into the store as `prepare` makes them (`done <folder>`). Its input says
/// `at <frame>` (the playhead, song frames) and `stop`. Unlike `--separate` it does not wait while
/// a deck plays: it runs at below-normal priority on half the cores.
pub fn live_child_entry(args: &[String]) -> i32 {
    crate::crash::install_child();
    #[cfg(not(feature = "stems"))]
    {
        let _ = args;
        println!("error this build of DECKS cannot make stems");
        3
    }
    #[cfg(feature = "stems")]
    {
        use std::io::{BufRead, Write};
        use std::sync::atomic::AtomicU64;
        let [file, mode, models, store, outdir, rest @ ..] = args else {
            println!("error usage: --separate-live <song> <mode> <models> <store> <outdir> [--compact]");
            return 3;
        };
        match parse_child_flags(rest) {
            Ok(f) => set_child_flags(f),
            Err(e) => {
                println!("error {e}");
                return 3;
            }
        }
        let Some(mode) = Mode::parse(mode) else {
            println!("error unknown mode {mode}");
            return 3;
        };
        let (file, models, store, outdir) = (Path::new(file), Path::new(models), Path::new(store), Path::new(outdir));
        let at = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let slow = Arc::new(AtomicBool::new(false));
        {
            let (at, cancel, slow) = (at.clone(), cancel.clone(), slow.clone());
            let _ = std::thread::Builder::new().name("live stems input".into()).spawn(move || {
                for line in std::io::stdin().lock().lines() {
                    let Ok(l) = line else { break };
                    let l = l.trim();
                    if let Some(f) = l.strip_prefix("at ") {
                        if let Ok(f) = f.trim().parse::<u64>() {
                            at.store(f, Relaxed);
                        }
                    } else if l == "slow" {
                        slow.store(true, Relaxed);
                    } else if l == "full" {
                        slow.store(false, Relaxed);
                    } else if l == "stop" {
                        break;
                    }
                }
                // stopped, or the parent went away
                cancel.store(true, Relaxed);
            });
        }
        let say = |m: String| {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{m}");
            let _ = out.flush();
        };
        let r = (|| -> Result<PathBuf, String> {
            if let Some(dir) = cached(store, file, mode) {
                return Ok(dir);
            }
            // the decks keep half the cores while the song plays
            let threads = crate::sys::physical_cores().unwrap_or_else(|| std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).div_ceil(2).max(1);
            let threads = bench::<usize>("THREADS").unwrap_or(threads);
        // the song and the stems are resampled inside the same core budget as the model
        set_resample_threads(threads);
            let t = crate::track::load_file_quiet(file, String::new(), String::new())?;
            let mut go = || !cancel.load(Relaxed);
            let x = resample_checked(&t.data, t.sr, RATE, &mut go).ok_or("cancelled")?;
            let n44 = x.len() / 2;
            let ratio = t.sr as f64 / RATE as f64;
            let block = |f: usize| -> usize { (((f as f64 * ratio) / LIVE_BLOCK as f64).round() as usize * LIVE_BLOCK).min(t.frames) };
            let mut sep = Separator::open(models, "htdemucs.onnx", threads)?;
            let plan = windows(n44, sep.segment());
            std::fs::create_dir_all(outdir).map_err(|e| e.to_string())?;
            let passes = if mode == Mode::VocalModel { 2.0 } else { 1.0 };
            let mut last = -1i32;
            let mut progress = |p: f32| {
                let pc = (p * 100.0) as i32;
                if pc != last {
                    last = pc;
                    say(format!("progress {p:.3}"));
                }
            };
            let mut hook = |w: &Window| {
                let (a, b) = (block(w.own.0), if w.own.1 >= n44 { t.frames } else { block(w.own.1) });
                if b <= a {
                    return;
                }
                let seg = w.stems[0][0].len();
                let mut bytes = Vec::with_capacity(3 * (b - a) * 8);
                for s in [0usize, 1, 3] {
                    let part: Vec<f32> = (0..seg).flat_map(|i| [(w.stems[s][0][i] * w.scale) as f32, (w.stems[s][1][i] * w.scale) as f32]).collect();
                    for v in resample_part(&part, w.from, n44, RATE, t.sr, a, b) {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                }
                let path = outdir.join(format!("r{a}.f32"));
                let tmp = outdir.join(format!("r{a}.part"));
                if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                    say(format!("region {a} {b} {}", path.display()));
                }
            };
            let lead = RATE as usize;
            let mut next = |done: &[bool]| live_next(&plan, done, (at.load(Relaxed) as f64 / ratio) as usize, lead);
            let pacer = Pacer::new(slow.clone());
            let mut stems = separate_inner(&mut sep, &x, |p| progress(p / passes), &cancel, &|| pacer.gate(true), &mut |_| {}, &mut next, &mut hook, false)?;
            drop(sep);
            if mode == Mode::VocalModel {
                let mut sep = Separator::open(models, "htdemucs_ft-3.onnx", threads)?;
                let [_, _, _, vocals] = separate_lean(&mut sep, &x, |p| progress(0.5 + p / 2.0), &cancel, &|| true, &mut |_| {})?;
                stems[3] = vocals;
            }
            drop(x);
            store_stems(store, file, mode, &t, stems, &mut go)
        })();
        match r {
            Ok(dir) => {
                say(format!("done {}", dir.display()));
                0
            }
            Err(e) if e == "cancelled" => {
                say("cancelled".into());
                2
            }
            Err(e) => {
                say(format!("error {e}"));
                1
            }
        }
    }
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "standard" => Some(Mode::Standard),
            "vocal-model" => Some(Mode::VocalModel),
            _ => None,
        }
    }
}

/// The models' folder: the data folder's `models` (onnxruntime.dll, htdemucs.onnx, maybe
/// htdemucs_ft-3.onnx). Never shipped (tools/stems/README.md).
pub fn models_dir() -> PathBuf {
    crate::library::data_dir().join("models")
}

/// Which runtime the separation will try first, in words (the start-up log, next to build_features):
/// the OpenVINO one from `models\openvino` when it is there (its CPU provider), else the plain CPU one.
pub fn runtime_plan() -> String {
    let dir = models_dir();
    match runtime_order(&dir, None).first() {
        Some((Runtime::OpenVino, f)) => format!("OpenVINO runtime ({}), CPU provider first; the plain CPU runtime if it does not start; thread spinning off", f.display()),
        _ => format!("plain CPU runtime only ({} has no openvino folder with onnxruntime.dll); thread spinning off", dir.display()),
    }
}

/// True when local ONNX Runtime (`onnxruntime.dll` + `htdemucs.onnx`) is present in `models_dir()`.
pub fn onnx_models_ready() -> bool {
    if !cfg!(feature = "stems") {
        return false;
    }
    let dir = models_dir();
    ["onnxruntime.dll", "htdemucs.onnx"].into_iter().all(|f| dir.join(f).exists())
}

/// True when the BorisFX / iZotope Photon runtime and models are installed.
pub fn photon_ready() -> bool {
    cfg!(feature = "stems")
        && combine_io::stems_runtime::detect_backends(None, Some(&models_dir())).has_photon()
}

/// Why stems cannot be made here, in words for the log and the status line; None when they can:
/// this build separates (the `stems` feature) and either ONNX models or Photon are in place.
pub fn separate_blocker() -> Option<String> {
    if !cfg!(feature = "stems") {
        return Some("this build was made without the stems feature (cargo build --features stems)".into());
    }
    let dir = models_dir();
    let missing: Vec<&str> = ["onnxruntime.dll", "htdemucs.onnx"].into_iter().filter(|f| !dir.join(f).exists()).collect();
    if missing.is_empty() || photon_ready() {
        None
    } else {
        Some(format!("{} not in {}", missing.join(" and "), dir.display()))
    }
}

/// HV-098 (stems soak, 16 Nov): the longest song stems are made for. A recording or a mix of an
/// hour or more (the soak's pool held one of 2.5 hours) would hold the one separation slot for
/// hours, with every deck's song waiting behind it, and its four stems would need gigabytes. A song
/// over this is not queued and a deck plays it whole.
pub const MAX_SONG_SECS: f64 = 20.0 * 60.0;

/// Is a song of `secs` seconds too long for stems (see `MAX_SONG_SECS`)?
pub fn too_long(secs: f64) -> bool {
    secs > MAX_SONG_SECS
}

/// "Stems are not made for songs over 20 minutes (a recording or a mix)": the words for the user.
pub fn too_long_words() -> String {
    format!("Stems are not made for songs over {:.0} minutes (a recording or a mix).", MAX_SONG_SECS / 60.0)
}

/// About how long HT-Demucs takes on a song of `secs` seconds (one song-length, a little more: the
/// soak's 441 s for a 7-minute song on 4 cores with decks playing), in words: "about 2 h 45 min".
pub fn estimate_words(secs: f64) -> String {
    let m = (secs * 1.1 / 60.0).round() as u64;
    if m >= 60 {
        format!("about {} h {:02} min", m / 60, m % 60)
    } else {
        format!("about {m} min")
    }
}

/// Songs (by index) over `MAX_SONG_SECS`, split from the rest; a song of unknown length stays in the rest.
pub fn split_long(idxs: &[usize], secs_of: impl Fn(usize) -> Option<f64>) -> (Vec<usize>, Vec<usize>) {
    idxs.iter().partition(|&&i| !secs_of(i).is_some_and(too_long))
}

/// The dialog's words for a right-click Make stems on a long song (`n` such songs, the first named).
pub fn long_ask_text(title: &str, secs: f64, n: usize) -> String {
    let more = if n > 1 { format!(" ({} more long songs are in the selection)", n - 1) } else { String::new() };
    format!("\"{title}\" is {:.0} min long; making its stems takes {}{more}. It would hold the stems queue until it is done. Make stems anyway?", secs / 60.0, estimate_words(secs))
}

/// Stems can be made here: this build separates, and the models are in place.
pub fn can_separate() -> bool {
    separate_blocker().is_none()
}

#[cfg(feature = "stems")]
fn spawn_child_stdin_reader(playing: Arc<AtomicBool>, cancel: Arc<AtomicBool>, slow: Arc<AtomicBool>) {
    use std::io::BufRead;
    let _ = std::thread::Builder::new().name("stems input".into()).spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line.as_deref().map(str::trim) {
                Ok("play") => playing.store(true, Relaxed),
                Ok("idle") => playing.store(false, Relaxed),
                Ok("slow") => slow.store(true, Relaxed),
                Ok(l) if parse_deck_line(l).is_some() => STORE_PIN_WANT.store(parse_deck_line(l).unwrap_or(0), Relaxed),
                Ok("full") => slow.store(false, Relaxed),
                Ok("stop") | Err(_) => {
                    cancel.store(true, Relaxed);
                    break;
                }
                _ => {}
            }
        }
        // the parent went away: stop as for "stop"
        cancel.store(true, Relaxed);
    });
}

/// Separate one song via BorisFX / iZotope Photon into the variable-stem FLAC store layout
/// (`<store>/<key>-<mode>`, writing `stems.json`, `stems.txt`, and named `.flac` stems), emitting
/// fractional progress `0.0..=1.0`.
#[cfg(feature = "stems")]
pub fn prepare_photon(
    store: &Path,
    file: &Path,
    mode: Mode,
    algorithm: StemAlgorithm,
    mut progress: impl FnMut(f32),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    recover_interrupted(store);
    if let Some(dir) = cached(store, file, mode) {
        if !(upgrading() && cache_is_masks(&dir).unwrap_or(false)) {
            return Ok(dir);
        }
    }
    let install = combine_io::photon_ipc::PhotonInstall::discover()
        .ok_or_else(|| "Photon runtime or models not installed".to_string())?;
    let algo = if algorithm.photon_id().is_some() { algorithm } else { StemAlgorithm::Music4Stems };
    let t = crate::track::load_file_quiet(file, String::new(), String::new())?;
    let key = content_key(file).ok_or("the song file cannot be read")?;
    let dest_dir = entry_of(store, &key, mode);
    let cache_db = store.join("photon_chunks.sqlite3");
    let t0 = std::time::Instant::now();
    let manifest = combine_io::stems_runtime::separate_to_stem_flac_store(
        &install,
        &cache_db,
        &dest_dir,
        &key,
        algo,
        &t.data,
        t.sr,
        0,
        cancel,
        |p| {
            let frac = if p.total_chunks > 0 {
                ((p.completed_chunks as f32 + p.chunk_fraction.clamp(0.0, 1.0) as f32) / p.total_chunks as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            progress(frac);
        },
    )?;
    finalize_photon_stem_store(&dest_dir, file, mode, algo, &manifest)?;
    crate::health::event(
        "stems",
        &format!(
            "{}: {} photon stems ({}, {:?}) in {:.0} s ({:.0} s of audio)",
            file.display(),
            mode.name(),
            algorithm_key(algo),
            manifest.stems,
            t0.elapsed().as_secs_f64(),
            t.frames as f64 / t.sr.max(1) as f64
        ),
    );
    Ok(dest_dir)
}

/// Photon separation child (`decks --separate-photon <song> <mode> <algorithm> <store> [flags...]`),
/// speaking the same line protocol (`progress`, `done`, `error`, `cancelled`) as `--separate`.
pub fn photon_child_entry(args: &[String]) -> i32 {
    crate::crash::install_child();
    #[cfg(not(feature = "stems"))]
    {
        let _ = args;
        println!("error this build of DECKS cannot make stems");
        3
    }
    #[cfg(feature = "stems")]
    {
        use std::io::Write;
        let [file, mode, algo_str, store, rest @ ..] = args else {
            println!("error usage: --separate-photon <song> <mode> <algorithm> <store> [--share-half] [--compact] [--upgrade] [--eco]");
            return 3;
        };
        let flags = match parse_child_flags(rest) {
            Ok(f) => f,
            Err(e) => {
                println!("error {e}");
                return 3;
            }
        };
        set_child_flags(flags);
        let Some(mode) = Mode::parse(mode) else {
            println!("error unknown mode {mode}");
            return 3;
        };
        let algo = parse_algorithm(algo_str).unwrap_or(StemAlgorithm::Music4Stems);
        let playing = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let slow = Arc::new(AtomicBool::new(false));
        spawn_child_stdin_reader(playing.clone(), cancel.clone(), slow.clone());
        let say = |m: String| {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{m}");
            let _ = out.flush();
        };
        say(format!("runtime photon algorithm={}", algorithm_key(algo)));
        let mut last = -1i32;
        let r = prepare_photon(Path::new(store), Path::new(file), mode, algo, |p| {
            let pc = (p * 100.0) as i32;
            if pc != last {
                last = pc;
                say(format!("progress {p:.3}"));
            }
        }, &cancel);
        match r {
            Ok(dir) => {
                say(format!("done {}", dir.display()));
                0
            }
            Err(e) if e == "cancelled" || e.contains("cancelled") => {
                say("cancelled".into());
                2
            }
            Err(e) => {
                say(format!("error {e}"));
                1
            }
        }
    }
}

/// The separation child (`harvesta --separate <song> <mode> <models> <store>`), started by
/// stemjobs.rs at below-normal priority in a job object. One line per message on its output:
/// `progress <0..1>`, `paused`, `resumed`, `done <folder>`, `error <message>`, `cancelled`. Its
/// input says `play` (a deck plays: wait between segments), `idle` (none does) and `stop`
/// (finish the segment, write nothing, exit). Returns the exit code.
pub fn child_entry(args: &[String]) -> i32 {
    crate::crash::install_child();
    #[cfg(not(feature = "stems"))]
    {
        let _ = args;
        println!("error this build of DECKS cannot make stems");
        3
    }
    #[cfg(feature = "stems")]
    {
        use std::io::Write;
        tmark("child_start");
        let [file, mode, models, store, rest @ ..] = args else {
            println!("error usage: --separate <song> <mode> <models> <store> [--share-half] [--compact] [--upgrade]");
            return 3;
        };
        let flags = match parse_child_flags(rest) {
            Ok(f) => f,
            Err(e) => {
                println!("error {e}");
                return 3;
            }
        };
        set_child_flags(flags);
        let Some(mode) = Mode::parse(mode) else {
            println!("error unknown mode {mode}");
            return 3;
        };
        let playing = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let slow = Arc::new(AtomicBool::new(false));
        spawn_child_stdin_reader(playing.clone(), cancel.clone(), slow.clone());
        let say = |m: String| {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{m}");
            let _ = out.flush();
        };
        // the players' threads keep a core or two: the separation takes the rest
        // HV-084 (speed trial 11 Nov): one thread per physical core (as fast as one per logical
        // processor, and the second threads stay free for the audio and the screen); below-normal
        // priority (the parent starts it so); EcoQoS off (on cost about 6 %)
        let threads = crate::sys::physical_cores().unwrap_or_else(|| std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(2)).max(1);
        // a song made while decks play leaves the decks half the cores
        let threads = separation_threads(threads, flags);
        let threads = bench::<usize>("THREADS").unwrap_or(threads);
        // the song and the stems are resampled inside the same core budget as the model
        set_resample_threads(threads);
        crate::sys::bench_process(bench::<String>("PRIORITY").as_deref(), Some(bench::<String>("ECOQOS").as_deref().unwrap_or("off")), std::env::var("HARVESTA_BENCH_AFFINITY").ok().and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok()));
        if std::env::var_os("HARVESTA_BENCH_THREADS").is_some() || std::env::var_os("HARVESTA_BENCH_OVERLAP").is_some() {
            say(format!("bench threads {threads} overlap {}", overlap()));
        }
        let pacer = Pacer::new(slow.clone());
        let mut last = -1i32;
        let r = prepare(Path::new(models), Path::new(store), Path::new(file), mode, threads, |p| {
            let pc = (p * 100.0) as i32;
            if pc != last {
                last = pc;
                say(format!("progress {p:.3}"));
            }
        }, &cancel, &|| pacer.gate(!playing.load(Relaxed)), &mut |p| say(if p { "paused".into() } else { "resumed".into() }));
        match r {
            Ok(dir) => {
                say(format!("done {}", dir.display()));
                0
            }
            Err(e) if e == "cancelled" => {
                say("cancelled".into());
                2
            }
            Err(e) => {
                say(format!("error {e}"));
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-142 item 3: OpenVINO's compiled-model cache is in the data folder, and can be turned off or moved.
    #[test]
    fn the_compiled_model_cache_is_in_the_data_folder_and_can_be_turned_off() {
        let data = Path::new("D:/Harvesta");
        assert_eq!(ov_cache_from(None, data), Some(data.join("cache").join("openvino")));
        assert_eq!(ov_cache_from(Some(""), data), Some(data.join("cache").join("openvino")));
        for off in ["off", "OFF", "0", "no", " off "] {
            assert_eq!(ov_cache_from(Some(off), data), None, "{off}");
        }
        assert_eq!(ov_cache_from(Some("E:/ovc"), data), Some(PathBuf::from("E:/ovc")));
    }

    /// HV-081: HARVESTA_FILE through the whole job (`prepare`) with the models in
    /// HARVESTA_MODELS (default: the data folder's models) and HARVESTA_MODE (standard or
    /// vocal-model) into a store of its own; the time, the stems read back from the store
    /// against the song, and 30 s of each stem from 60 s on as WAVs in HARVESTA_STEMS_OUT.
    #[cfg(feature = "stems")]
    #[test]
    #[ignore = "env: requires HARVESTA_FILE"]
    fn stems_spike() {
        let file = std::path::PathBuf::from(std::env::var("HARVESTA_FILE").expect("HARVESTA_FILE"));
        let models = std::env::var_os("HARVESTA_MODELS").map(std::path::PathBuf::from).unwrap_or_else(|| crate::library::data_dir().join("models"));
        let mode = if std::env::var("HARVESTA_MODE").is_ok_and(|m| m == "vocal-model") { Mode::VocalModel } else { Mode::Standard };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let store = std::env::temp_dir().join(format!("hv081-spike-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        let t0 = std::time::Instant::now();
        let dir = prepare(&models, &store, &file, mode, threads, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).expect("prepare");
        let took = t0.elapsed().as_secs_f64();
        let t = crate::track::load_file_quiet(&file, "t".into(), String::new()).expect("load");
        let stems = read_cache(&dir).expect("read back").stems_for(&t.data, t.sr).expect("they fit");
        let sr = t.sr;
        let secs = t.frames as f64 / t.sr as f64;
        let ms = |x: &[f32]| x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64;
        let sum: Vec<f32> = (0..t.data.len()).map(|i| stems.iter().map(|s| s[i]).sum()).collect();
        let level = 10.0 * (ms(&sum) / ms(&t.data)).log10();
        let resid: Vec<f32> = sum.iter().zip(&t.data).map(|(a, b)| a - b).collect();
        let resid_db = 10.0 * (ms(&resid) / ms(&t.data)).log10();
        let size: u64 = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.metadata().map_or(0, |m| m.len())).sum();
        let peak = crate::sys::process_peak_commit_bytes().unwrap_or(0) as f64 / 1e9;
        println!("{}: {secs:.0} s of audio, {} mode: {took:.1} s for the whole job ({:.2} x real time, {threads} threads); store entry {:.1} MB; peak memory {peak:.2} GB", file.display(), mode.name(), took / secs, size as f64 / 1e6);
        println!("stems from the store summed vs the song: level {level:+.3} dB, residual {resid_db:.1} dB; stem levels {:?} dB", stems.iter().map(|s| (10.0 * (ms(s) / ms(&t.data)).log10() * 10.0).round() / 10.0).collect::<Vec<_>>());
        assert!(level.abs() < 1.0, "the stems' sum is within 1 dB of the song");
        if let Some(out) = std::env::var_os("HARVESTA_STEMS_OUT") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            let from = (60 * sr) as usize * 2;
            let to = (from + (30 * sr) as usize * 2).min(t.data.len());
            for (name, s) in STEMS.iter().zip(&stems) {
                write_wav(&out.join(format!("{}-{name}.wav", mode.name())), &s[from..to], sr);
            }
            write_wav(&out.join(format!("{}-all-four.wav", mode.name())), &sum[from..to], sr);
            write_wav(&out.join("original.wav"), &t.data[from..to], sr);
        }
        let _ = std::fs::remove_dir_all(&store);
    }

    #[cfg(feature = "stems")]
    fn write_wav(p: &Path, x: &[f32], sr: u32) {
        let mut b = Vec::with_capacity(44 + x.len() * 2);
        let n = (x.len() * 2) as u32;
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&sr.to_le_bytes());
        b.extend_from_slice(&(sr * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&n.to_le_bytes());
        for v in x {
            b.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(p, b).unwrap();
    }

    #[cfg(feature = "stems")]
    #[test]
    fn reflect_padding_matches_numpy() {
        // np.pad([1,2,3,4], (2,3), mode="reflect") = [3,2,1,2,3,4,3,2,1]
        assert_eq!(reflect_pad(&[1.0, 2.0, 3.0, 4.0], 2, 3), vec![3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 1.0]);
    }

    /// A network that splits each segment into fixed shares of the mix (0.1, 0.2, 0.3, 0.4),
    /// failing the calls listed in `fail` (counting from 0).
    struct Shares {
        seg: usize,
        calls: usize,
        fail: Vec<usize>,
    }

    impl Net for Shares {
        fn segment(&self) -> usize {
            self.seg
        }
        fn run(&mut self, mix: &[f32]) -> Result<Vec<[Vec<f64>; 2]>, String> {
            let call = self.calls;
            self.calls += 1;
            if self.fail.contains(&call) {
                return Err(format!("call {call} failed"));
            }
            let seg = self.seg;
            Ok([0.1, 0.2, 0.3, 0.4].iter().map(|k| [0, 1].map(|c| mix[c * seg..(c + 1) * seg].iter().map(|v| *v as f64 * k).collect())).collect())
        }
    }

    fn music(frames: usize) -> Vec<f32> {
        (0..frames).flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let v = 0.3 * (std::f32::consts::TAU * 110.0 * t).sin() + 0.1 * (std::f32::consts::TAU * 3000.0 * t).sin() + 0.01;
            [v, 0.8 * v]
        }).collect()
    }

    /// HV-223 follow-up: the lean separation (no "other" built) gives drums, bass and vocals bit for bit as `separate` does.
    #[test]
    fn the_lean_separation_gives_the_other_three_stems_bit_for_bit_and_no_other() {
        let data = music(10_007);
        let full = separate(&mut Shares { seg: 2048, calls: 0, fail: vec![] }, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).unwrap();
        let lean = separate_lean(&mut Shares { seg: 2048, calls: 0, fail: vec![] }, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).unwrap();
        for s in [0, 1, 3] {
            assert_eq!(full[s].iter().map(|v| v.to_bits()).collect::<Vec<_>>(), lean[s].iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "stem {s}");
        }
        assert!(lean[2].is_empty() && lean[2].capacity() == 0, "no other buffer is held");
    }

    #[test]
    fn the_segments_blend_back_and_the_stems_add_up_to_the_mix_exactly() {
        // overlapped segments with triangular weights give back each stem's share everywhere,
        // the track's ends and an odd length included; "other" is what is left, so the four add
        // up to the mix
        let data = music(10_007);
        let mut net = Shares { seg: 2048, calls: 0, fail: vec![] };
        let stems = separate(&mut net, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).unwrap();
        // the stems are shares of the mix less its DC offset, which goes to "other" with the rest
        let mean = data.iter().sum::<f32>() / data.len() as f32;
        for (s, k) in [(0, 0.1f32), (1, 0.2), (3, 0.4)] {
            let worst = stems[s].iter().zip(&data).map(|(a, b)| (a - (b - mean) * k).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1e-4, "stem {s}: {worst}");
        }
        let sum_err = (0..data.len()).map(|i| (stems.iter().map(|s| s[i]).sum::<f32>() - data[i]).abs()).fold(0.0f32, f32::max);
        assert!(sum_err < 1e-6, "{sum_err}");
        assert!(net.calls > 4, "{} segments", net.calls);
    }

    #[test]
    fn windows_taken_from_the_playhead_give_the_same_stems_and_each_shows_its_own_stretch() {
        // HV-084 phase D: the live order (from the middle on, then the rest) blends to the same
        // stems as the plain order, and every window's own stretch tiles the song
        let data = music(20_011);
        let mut a = Shares { seg: 2048, calls: 0, fail: vec![] };
        let plain = separate(&mut a, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).unwrap();
        let plan = windows(data.len() / 2, 2048);
        let mut b = Shares { seg: 2048, calls: 0, fail: vec![] };
        let mut seen = Vec::new();
        let live = separate_with(&mut b, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}, &mut |done| live_next(&plan, done, 10_000, 100), &mut |w| {
            // a window's drums at the first frame it owns, at the song's level
            let v = w.stems[0][0][(w.own.0 as isize - w.from) as usize] * w.scale;
            seen.push((w.k, w.own, v));
        })
        .unwrap();
        for (x, y) in plain.iter().zip(&live) {
            let worst = x.iter().zip(y).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1e-5, "{worst}");
        }
        assert_eq!(seen.len(), plan.len());
        assert!(seen[0].1.0 <= 10_100 && seen[0].1.1 > 10_100, "the playhead's window first: {:?}", seen[0]);
        let mut owns: Vec<(usize, usize)> = seen.iter().map(|s| s.1).collect();
        owns.sort();
        assert_eq!(owns.first().unwrap().0, 0);
        assert_eq!(owns.last().unwrap().1, data.len() / 2);
        assert!(owns.windows(2).all(|p| p[0].1 == p[1].0), "the own stretches tile the song");
        // a window's drums are 0.1 of the mix less its mean
        let mean = data.iter().sum::<f32>() / data.len() as f32;
        for (_, own, v) in &seen {
            assert!((*v as f32 - 0.1 * (data[2 * own.0] - mean)).abs() < 1e-4);
        }
    }

    #[test]
    fn a_stretch_resampled_on_its_own_matches_the_whole_song_resampled() {
        let n = 30_000;
        let x: Vec<f32> = (0..n).flat_map(|i| {
            let v = 0.5 * (std::f32::consts::TAU * 1234.5 * i as f32 / 44_100.0).sin() + 0.2 * (i as f32 * 0.37).sin();
            [v, -0.7 * v]
        }).collect();
        for to in [48_000u32, 44_100] {
            let whole = resample(&x, RATE, to);
            // source frames 10000..20000, outputs asked for well inside them
            let part = &x[2 * 10_000..2 * 20_000];
            let (o0, o1) = ((10_200u64 * to as u64 / RATE as u64) as usize, (19_800u64 * to as u64 / RATE as u64) as usize);
            let got = resample_part(part, 10_000, n, RATE, to, o0, o1);
            let worst = got.iter().zip(&whole[2 * o0..2 * o1]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1e-6, "{to}: {worst}");
        }
    }

    #[test]
    fn openvino_is_tried_first_when_its_runtime_is_there_and_the_cpu_after_it() {
        let d = std::env::temp_dir().join(format!("hv084-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("openvino")).unwrap();
        // no OpenVINO runtime: the plain one only
        assert_eq!(runtime_order(&d, None), vec![(Runtime::Cpu, d.clone())]);
        std::fs::write(d.join("openvino").join("onnxruntime.dll"), b"x").unwrap();
        assert_eq!(runtime_order(&d, None), vec![(Runtime::OpenVino, d.join("openvino")), (Runtime::Cpu, d.clone())]);
        // the bench can force the CPU
        assert_eq!(runtime_order(&d, Some("cpu")), vec![(Runtime::Cpu, d.clone())]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_private_runtimes_are_kept_out_of_git_and_out_of_a_release() {
        // HV-084: OpenVINO's runtime is private like the models (the user's OK, 11 Nov 2026)
        let ignore = include_str!("../../.gitignore");
        for p in ["*.onnx", "onnxruntime*.dll", "openvino*.dll", "tbb*.dll", "msvcp140*.dll", "vcruntime140*.dll"] {
            assert!(ignore.lines().any(|l| l.trim() == p), "{p} not in .gitignore");
        }
        let release = include_str!("../../tools/release.ps1");
        assert!(release.contains("(directml|openvino|tbb|msvcp140|vcruntime140)"), "release.ps1 does not refuse the GPU runtimes");
    }

    #[test]
    fn a_failed_segment_is_tried_once_more_and_a_second_failure_ends_the_job() {
        let data = music(10_000);
        let mut once = Shares { seg: 2048, calls: 0, fail: vec![2] };
        assert!(separate(&mut once, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).is_ok());
        let mut twice = Shares { seg: 2048, calls: 0, fail: vec![2, 3] };
        let e = separate(&mut twice, &data, |_| {}, &AtomicBool::new(false), &|| true, &mut |_| {}).unwrap_err();
        assert!(e.contains("failed twice") && e.contains("call 3 failed"), "{e}");
        let mut stopped = Shares { seg: 2048, calls: 0, fail: vec![] };
        assert_eq!(separate(&mut stopped, &data, |_| {}, &AtomicBool::new(true), &|| true, &mut |_| {}).unwrap_err(), "cancelled");
    }

    #[test]
    fn separation_waits_while_a_deck_plays() {
        // Reqs' rule: no segment runs while may_run says no; the wait is reported, then it goes on
        let data = music(10_000);
        let playing = std::cell::Cell::new(3u32);
        let may_run = || {
            let left = playing.get();
            playing.set(left.saturating_sub(1));
            left == 0
        };
        let mut net = Shares { seg: 2048, calls: 0, fail: vec![] };
        let mut said = Vec::new();
        let t0 = std::time::Instant::now();
        separate(&mut net, &data, |_| {}, &AtomicBool::new(false), &may_run, &mut |p| said.push(p)).unwrap();
        assert_eq!(said, vec![true, false], "paused once, then went on");
        assert!(t0.elapsed() >= PAUSE_POLL * 2, "it waited");
    }

    /// The resample thread count is global: the tests that set it, or count a stop's waves by it, take this lock and
    /// state their own count (they raced before: a parallel test's `set_resample_threads(4)` made a 3 s stop test run in
    /// one wave and never ask twice).
    pub(super) static RESAMPLE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn resampling_to_44_1_khz_and_back_keeps_the_music() {
        let _g = RESAMPLE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_resample_threads(1);
        // a 48 kHz song goes to the models' 44.1 kHz and the stems come back: a 1 kHz tone
        // returns within -60 dB (the ends aside)
        let n = 48_000;
        let x: Vec<f32> = (0..n).flat_map(|i| {
            let v = 0.5 * (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin();
            [v, -v]
        }).collect();
        let down = resample(&x, 48_000, RATE);
        assert_eq!(down.len() / 2, (n as u64 * RATE as u64 / 48_000) as usize);
        let back = resample(&down, RATE, 48_000);
        let inner = 2 * 200..2 * (back.len() / 2 - 200);
        let err: f64 = inner.clone().map(|i| ((back[i] - x[i]) as f64).powi(2)).sum::<f64>() / inner.len() as f64;
        let sig: f64 = inner.clone().map(|i| (x[i] as f64).powi(2)).sum::<f64>() / inner.len() as f64;
        assert!(10.0 * (err / sig).log10() < -60.0, "{} dB", 10.0 * (err / sig).log10());
        assert_eq!(resample(&x, 48_000, 48_000), x);
        // a stop reaches the resampling: it gives up within a second of output
        let x3 = x.repeat(3);
        let mut asked = 0;
        assert!(resample_checked(&x3, 48_000, RATE, &mut || {
            asked += 1;
            asked < 2
        })
        .is_none());
        assert_eq!(asked, 2);
        assert_eq!(resample_checked(&x, 48_000, RATE, &mut || true).map(|v| v.len()), Some(down.len()));
    }

    #[cfg(feature = "stems")]
    #[test]
    fn remove_stems_deletes_the_songs_entries_and_nothing_else() {
        let store = std::env::temp_dir().join(format!("hv084-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        std::fs::create_dir_all(&store).unwrap();
        let (a, b) = (store.join("a.wav"), store.join("b.wav"));
        std::fs::write(&a, b"song a").unwrap();
        std::fs::write(&b, b"song b, different").unwrap();
        let x = music(5000);
        let stems = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        write_cache(&store, &a, Mode::Standard, RATE, &stems).unwrap();
        write_cache(&store, &a, Mode::VocalModel, RATE, &stems).unwrap();
        write_cache(&store, &b, Mode::Standard, RATE, &stems).unwrap();
        assert_eq!(remove(&store, &a), 2, "both modes of the song");
        assert!(cached(&store, &a, Mode::Standard).is_none() && cached(&store, &a, Mode::VocalModel).is_none());
        assert!(cached(&store, &b, Mode::Standard).is_some(), "another song's stems stay");
        assert!(a.exists(), "the song itself is never touched");
        assert_eq!(remove(&store, &a), 0);
        let _ = std::fs::remove_dir_all(&store);
    }

    /// HV-171 (F): the child's flags come from its arguments (never the environment); an unknown argument is refused.
    #[test]
    fn the_childs_flags_come_from_its_arguments_and_a_typo_is_refused() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_child_flags(&a(&[])), Ok(ChildFlags::default()));
        assert_eq!(parse_child_flags(&a(&["--compact"])), Ok(ChildFlags { compact: true, ..Default::default() }));
        assert_eq!(parse_child_flags(&a(&["--share-half", "--upgrade", "--compact"])), Ok(ChildFlags { share_half: true, compact: true, upgrade: true, eco: false }));
        assert_eq!(parse_child_flags(&a(&["--eco"])), Ok(ChildFlags { eco: true, ..Default::default() }));
        let f = |eco, share_half| ChildFlags { eco, share_half, ..Default::default() };
        assert_eq!(separation_threads(8, f(false, false)), 8, "default unchanged");
        assert_eq!(separation_threads(8, f(true, false)), 4, "Eco: 4 threads");
        assert_eq!(separation_threads(2, f(true, false)), 2, "Eco never raises the count");
        assert_eq!(separation_threads(8, f(false, true)), 4);
        assert_eq!(separation_threads(8, f(true, true)), 2, "Eco and decks playing: half of 4");
        assert_eq!(separation_threads(1, f(true, true)), 1);
        assert!(parse_child_flags(&a(&["--compat"])).is_err(), "a misspelt flag is not a silent no-op");
        assert!(parse_child_flags(&a(&["half"])).is_err());
        // nothing in this file reads the old environment variables any more
        let src = include_str!("stems.rs");
        for old in ["HARVESTA_STEMS_COMPACT", "HARVESTA_STEMS_UPGRADE", "HARVESTA_STEMS_SHARE"] {
            let hits = src.matches(old).count();
            assert_eq!(hits, 1, "{old} appears only in this test's own list ({hits})");
        }
    }

    /// HV-178: the mask arrives in the message; with no message the child runs unpinned; a deck stopping unpins.
    #[test]
    fn the_store_step_is_pinned_by_the_apps_message_and_let_go_when_the_decks_stop() {
        // the Yoga: 8 processors, the audio callback on 2-7 (0xFC): the store gets 0 and 1 (0x3)
        assert_eq!(crate::sys::non_audio_mask(0xFF, 0xFC), Some(0x3));
        assert_eq!(crate::sys::non_audio_mask(0xFF, 0), None, "audio processors not chosen: no pin");
        assert_eq!(crate::sys::non_audio_mask(0xFF, 0xFF), None, "nothing left over: no pin");
        assert_eq!(crate::sys::non_audio_mask(0x0F, 0xF0), None, "audio outside this process's processors");
        assert_eq!(parse_deck_line("deck on 0x3"), Some(3));
        assert_eq!(parse_deck_line("deck on 3"), Some(3));
        assert_eq!(parse_deck_line("deck on 0xfc"), Some(0xfc));
        assert_eq!(parse_deck_line("deck on"), Some(0), "a deck plays but no mask is known: nothing to pin to");
        assert_eq!(parse_deck_line("deck on zz"), Some(0));
        assert_eq!(parse_deck_line("deck on 0"), Some(0));
        assert_eq!(parse_deck_line("deck off"), Some(0));
        assert_eq!(parse_deck_line("play"), None);
        assert_eq!(parse_deck_line("deckon"), None);
        // with no message the wanted mask is 0 and nothing is pinned; a message pins; the decks stopping unpins at the next step
        assert_eq!(pin_action(0, 0), PinAction::Nothing);
        assert_eq!(pin_action(3, 0), PinAction::Pin(3));
        assert_eq!(pin_action(3, 3), PinAction::Nothing);
        assert_eq!(pin_action(0, 3), PinAction::Unpin);
        assert_eq!(pin_action(0xfc, 3), PinAction::Pin(0xfc), "the audio processors changed: follow them");
    }

    /// FNV-1a 64 of some bytes (a fixed, dependency-free fingerprint for the stored-stems fixture).
    fn fnv(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3))
    }

    /// The synthetic song and model-rate stems of the HV-223/224 fixture: deterministic, 7 s at 48 kHz, the stems a
    /// few frames longer than the song (as a model's windows leave them) and built from noise plus tones.
    #[cfg(feature = "stems")]
    fn fixture_song_and_stems() -> (crate::track::Track, [Vec<f32>; 4]) {
        let mut x = 0x2545F4914F6CDD1Du64;
        let mut noise = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ((x >> 40) as f32 / (1u64 << 24) as f32) - 0.5
        };
        let frames = 48_000 * 7;
        let data: Vec<f32> = (0..frames * 2).map(|i| 0.3 * ((i / 2) as f32 * 0.05).sin() + 0.2 * noise()).collect();
        let t = crate::track::analyse("fixture".into(), String::new(), 48_000, data);
        let mf = (frames as f64 * RATE as f64 / 48_000.0) as usize + 37;
        let mut mk = |f: f32| -> Vec<f32> { (0..mf * 2).map(|i| 0.2 * ((i / 2) as f32 * f).sin() + 0.1 * noise()).collect() };
        (t, [mk(0.03), mk(0.011), mk(0.07), mk(0.02)])
    }

    /// HV-223/224: what `store_stems` writes for the fixture song, byte for byte (the four FLAC files, FNV-1a 64 each).
    /// These values were recorded from the code BEFORE HV-223/224 and must not change with them.
    #[cfg(feature = "stems")]
    #[test]
    fn store_stems_writes_the_same_bytes_as_before_the_memory_changes() {
        let dir = std::env::temp_dir().join(format!("hv223-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("song.bin");
        std::fs::write(&song, (0..5000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>()).unwrap();
        let store = dir.join("store");
        std::fs::create_dir_all(&store).unwrap();
        let (t, stems) = fixture_song_and_stems();
        let out = store_stems(&store, &song, Mode::Standard, &t, stems, &mut || true).unwrap();
        let got: Vec<u64> = STEMS.iter().map(|n| fnv(&std::fs::read(out.join(format!("{n}.flac"))).unwrap())).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, FIXTURE_HASHES.to_vec(), "{got:x?}");
    }
    /// HV-223: a stop in the middle of the one-at-a-time store leaves no entry and no half-written folder behind.
    #[cfg(feature = "stems")]
    #[test]
    fn a_cancelled_store_leaves_nothing_that_looks_finished() {
        let dir = std::env::temp_dir().join(format!("hv223-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("song.bin");
        std::fs::write(&song, (0..5000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>()).unwrap();
        let store = dir.join("store");
        std::fs::create_dir_all(&store).unwrap();
        let (t, stems) = fixture_song_and_stems();
        let mut asks = 0;
        let r = store_stems(&store, &song, Mode::Standard, &t, stems, &mut || {
            asks += 1;
            asks < 3
        });
        assert!(r.is_err(), "a stop ends the store");
        assert!(cached(&store, &song, Mode::Standard).is_none(), "no entry");
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 0, "and no part folder");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[cfg(feature = "stems")]
    const FIXTURE_HASHES: [u64; 4] = [0x99d594c75891c087, 0xbf2b915c828ac9fa, 0xfe30ae5120c037b0, 0x649f7450e22755cd];

    /// HV-178: the store's watcher looks at the app's word by itself, with the main thread busy elsewhere (the FLAC writes),
    /// and stops when dropped.
    #[test]
    fn the_store_watcher_checks_by_itself_until_it_is_dropped() {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn count() {
            CALLS.fetch_add(1, Relaxed);
        }
        let w = PinWatch::start_with(count);
        // the main thread does nothing here, yet the watcher keeps calling: wait for the third call by itself (an event,
        // not a clock: a busy machine only makes it later), with a generous bound so a real failure still ends the test
        let t0 = std::time::Instant::now();
        while CALLS.load(Relaxed) < 3 && t0.elapsed() < std::time::Duration::from_secs(60) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(CALLS.load(Relaxed) >= 3, "the watcher checked only {} times", CALLS.load(Relaxed));
        // dropping it joins its thread, so no call can come after the drop returns
        drop(w);
        let after = CALLS.load(Relaxed);
        std::thread::yield_now();
        assert_eq!(CALLS.load(Relaxed), after, "it stops when the store ends");
    }

    /// HV-178 (Yoga, 18 Nov 2026: the release was logged but the real affinity stayed pinned): pinning and releasing
    /// really change the process mask and the threads' own masks, and the release gives back what was there, read back
    /// from the system. Needs two processors.
    #[cfg(windows)]
    #[test]
    fn pinning_and_releasing_really_change_the_masks_and_the_release_gives_them_back() {
        let (before, _) = crate::sys::process_affinity();
        if before.count_ones() < 2 {
            return;
        }
        let me = crate::sys::current_thread_id();
        let thread_before = crate::sys::thread_mask_read(me).unwrap();
        // a second thread that exists when the pin comes, and one made after it
        let (tx, rx) = std::sync::mpsc::channel::<u32>();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let old = std::thread::spawn(move || {
            tx.send(crate::sys::current_thread_id()).unwrap();
            let _ = go_rx.recv();
        });
        let old_id = rx.recv().unwrap();
        // a thread with its OWN narrower mask, as OpenVINO's pool threads have (0x55 on the Yoga): the release must give
        // that mask back, not the process mask (Yoga, 18 Nov 2026: 2 of 3 jobs left the pair at 0xFF)
        if before.count_ones() >= 3 {
            let lowest = before & before.wrapping_neg();
            let rest = before & !lowest;
            crate::sys::set_thread_mask(old_id, lowest | (rest & rest.wrapping_neg()));
        }
        let old_before = crate::sys::thread_mask_read(old_id).unwrap();
        let one = before & before.wrapping_neg(); // the lowest processor
        let r = crate::sys::pin_process(one);
        assert!(r.ok(), "the pin is read back as in force: {}", r.words());
        assert_eq!(r.process, one, "the process mask really is the pin");
        assert_eq!(crate::sys::thread_mask_read(me), Some(one), "this thread is pinned too");
        assert_eq!(crate::sys::thread_mask_read(old_id), Some(one), "so is the thread that existed");
        let (tx2, rx2) = std::sync::mpsc::channel::<u32>();
        let (go2_tx, go2_rx) = std::sync::mpsc::channel::<()>();
        let newer = std::thread::spawn(move || {
            tx2.send(crate::sys::current_thread_id()).unwrap();
            let _ = go2_rx.recv();
        });
        let new_id = rx2.recv().unwrap();
        let r = crate::sys::unpin_process();
        assert!(r.ok(), "the release is read back as done: {}", r.words());
        assert_eq!(r.process, before, "the process mask is back to what it was");
        assert_eq!(crate::sys::thread_mask_read(me), Some(thread_before), "this thread has its own mask back");
        assert_eq!(crate::sys::thread_mask_read(old_id), Some(old_before), "so has the thread that existed");
        assert_eq!(crate::sys::thread_mask_read(new_id), Some(before), "a thread made while pinned gets the whole process mask");
        // a release with nothing pinned changes nothing and reports the state as it is
        assert!(crate::sys::unpin_process().ok());
        // the wording says only what the independent read also checks
        let rel = crate::sys::MaskReport { process: 0xff, expected: 0xff, read: 47, right: 45, unreadable: 9, release: true, pinned: 0x3, left_pinned: 0, ..Default::default() };
        assert!(rel.release_safe());
        assert_eq!(rel.words(), "released: process mask 0xff (as before the pin); no thread left pinned (47 threads read, 9 not readable)");
        assert!(!rel.words().contains("verified"), "the per-thread restore is never called verified");
        // a thread left at the pinned mask, or a process mask that did not come back: the release is incomplete and says so
        let stuck = crate::sys::MaskReport { left_pinned: 2, ..rel.clone() };
        assert!(!stuck.release_safe());
        assert_eq!(stuck.words(), "release incomplete: process mask 0xff where 0xff was before the pin; 2 threads left pinned at 0x3 (47 threads read, 9 not readable)");
        let proc = crate::sys::MaskReport { process: 0x3, ..rel.clone() };
        assert!(!proc.release_safe());
        assert_eq!(proc.words(), "release incomplete: process mask 0x3 where 0xff was before the pin; no thread left pinned (47 threads read, 9 not readable)");
        // the pin
        let pin = crate::sys::MaskReport { process: 0x3, expected: 0x3, read: 20, right: 20, unreadable: 0, ..Default::default() };
        assert!(pin.pin_held());
        assert_eq!(pin.words(), "pinned: process mask 0x3; 20 threads read at 0x3 (0 not readable)");
        let loose = crate::sys::MaskReport { right: 18, unreadable: 1, ..pin.clone() };
        assert!(!loose.pin_held());
        assert_eq!(loose.words(), "pin not in force: process mask 0x3 where 0x3 was asked; 18 of 20 threads read at 0x3 (1 not readable)");
        let _ = go_tx.send(());
        let _ = go2_tx.send(());
        old.join().unwrap();
        newer.join().unwrap();
    }

    /// A failing pin or release is said when it starts, not at every retry, and once more if it is still failing at the end.
    #[test]
    fn a_failing_release_is_logged_on_a_change_of_state_and_once_at_the_end() {
        let _g = RESAMPLE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        super::failure_over();
        let _ = super::take_failure();
        super::fail_on_change("release", "settings store release failed: a".into());
        super::fail_on_change("release", "settings store release failed: b".into());
        // the state is still the one failure, the last line kept for the end of the job
        assert_eq!(super::take_failure().as_deref(), Some("settings store release failed: b"));
        assert_eq!(super::take_failure(), None);
        super::fail_on_change("pin", "p".into());
        super::failure_over();
        assert_eq!(super::take_failure(), None, "a pin or release that worked leaves nothing to report at the end");
    }

    #[test]
    fn compact_stems_are_a_whole_entry_that_moves_like_any_other_and_makes_the_stems_from_the_song() {
        let root = std::env::temp_dir().join(format!("hv084-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = root.join("Stems");
        std::fs::create_dir_all(&store).unwrap();
        let song_file = root.join("song.wav");
        std::fs::write(&song_file, b"a compact song").unwrap();
        let x = music(20_000);
        let parts = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        let m = crate::stemmask::Masks::make(&parts, RATE);
        let dir = write_masks(&store, &song_file, Mode::Standard, &m).unwrap();
        assert_eq!(cached(&store, &song_file, Mode::Standard), Some(dir.clone()));
        assert!(whole(&dir).is_some(), "a whole entry");
        assert!(ready(&store, Mode::Standard).contains("song.wav"));
        let Ok(Stored::Masks(back)) = read_cache(&dir) else { panic!("compact") };
        assert_eq!(back, m);
        let song: Vec<f32> = (0..x.len()).map(|i| parts.iter().map(|p| p[i]).sum()).collect();
        let stems = Stored::Masks(back.clone()).stems_for(&song, RATE).unwrap();
        let sum_err = (0..song.len()).map(|i| (stems.iter().map(|s| s[i]).sum::<f32>() - song[i]).abs()).fold(0.0f32, f32::max);
        assert!(sum_err < 1e-5, "{sum_err}");
        assert!(Stored::Masks(back).stems_for(&song[..song.len() - 2], RATE).is_err(), "another song's length");
        // exported and imported like audio stems
        let usb = root.join("usb");
        let ex = export(&store, &[song_file.clone()], &usb).unwrap();
        assert_eq!(ex.copied, 1);
        let other = root.join("Stems2");
        let im = import(&usb, &other, &[song_file.clone()]).unwrap();
        assert_eq!((im.copied, im.skipped.len()), (1, 0));
        assert!(matches!(read_cache(&cached(&other, &song_file, Mode::Standard).unwrap()), Ok(Stored::Masks(_))));
        assert_eq!(remove(&store, &song_file), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// HV-173: an upgrade replaces a compact entry by 16-bit FLAC; a bad upgrade and an interrupted one both leave the
    /// compact stems usable; the compact ones are listed for the upgrade.
    #[cfg(feature = "stems")]
    #[test]
    fn an_upgrade_replaces_compact_stems_and_never_loses_them_on_the_way() {
        let root = std::env::temp_dir().join(format!("hv173-up-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = root.join("Stems");
        std::fs::create_dir_all(&store).unwrap();
        let song_file = root.join("song.wav");
        std::fs::write(&song_file, b"an upgraded song").unwrap();
        let x = music(8000);
        let parts = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        let dir = write_masks(&store, &song_file, Mode::Standard, &crate::stemmask::Masks::make(&parts, RATE)).unwrap();
        // listed: compact, song where it was
        let listed = compact_entries(&store);
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].file.clone(), listed[0].mode), (song_file.clone(), Mode::Standard));
        // a bad upgrade (an audio entry whose stem is cut short): refused, deleted, the compact entry untouched and usable
        let bad = store.join("bad.part-1");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("stems.txt"), "frames=1000\n").unwrap();
        assert!(finish_entry(&bad, &dir, true).is_err());
        assert!(!bad.exists());
        assert!(cache_is_masks(&dir).unwrap() && matches!(read_cache(&dir), Ok(Stored::Masks(_))), "the compact stems are kept");
        // an interrupted swap: the old entry set aside, the new one never came in -> put back
        let aside = store.join(format!("{}.old-77", dir.file_name().unwrap().to_string_lossy()));
        std::fs::rename(&dir, &aside).unwrap();
        assert!(cached(&store, &song_file, Mode::Standard).is_none());
        assert_eq!(recover_interrupted(&store), 1);
        assert!(matches!(read_cache(&cached(&store, &song_file, Mode::Standard).unwrap()), Ok(Stored::Masks(_))), "usable again");
        // the real upgrade: FLAC takes the place; nothing is left aside; not listed as compact any more
        let flac_dir = write_cache(&store, &song_file, Mode::Standard, RATE, &parts).unwrap();
        assert_eq!(flac_dir, dir);
        assert!(!cache_is_masks(&flac_dir).unwrap());
        assert!(matches!(read_cache(&flac_dir), Ok(Stored::Audio(..))));
        assert!(read_cache_packed(&flac_dir).is_ok(), "the upgrade checks out");
        assert!(compact_entries(&store).is_empty());
        assert!(!std::fs::read_dir(&store).unwrap().flatten().any(|e| { let n = e.file_name().to_string_lossy().to_string(); n.contains(".old-") || n.contains(".part-") }));
        // a finished swap's leftover (both there) is just deleted
        let left = store.join(format!("{}.old-5", dir.file_name().unwrap().to_string_lossy()));
        std::fs::create_dir_all(&left).unwrap();
        assert_eq!(recover_interrupted(&store), 1);
        assert!(!left.exists() && dir.exists());
        // the song moved: no longer offered
        write_masks(&store, &song_file, Mode::Standard, &crate::stemmask::Masks::make(&parts, RATE)).unwrap();
        std::fs::remove_file(&song_file).unwrap();
        assert!(compact_entries(&store).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(feature = "stems")]
    #[test]
    fn the_store_holds_finished_entries_only_and_knows_a_changed_song() {
        let store = std::env::temp_dir().join(format!("hv081-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        let song = store.join("song.wav");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(&song, b"a song").unwrap();
        let x = music(5000);
        let stems = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        assert!(cached(&store, &song, Mode::Standard).is_none());
        let dir = write_cache(&store, &song, Mode::Standard, RATE, &stems).unwrap();
        assert_eq!(cached(&store, &song, Mode::Standard), Some(dir.clone()));
        assert!(cached(&store, &song, Mode::VocalModel).is_none(), "the other mode is its own entry");
        let Ok(Stored::Audio(back, sr)) = read_cache(&dir) else { panic!("audio stems") };
        assert_eq!(sr, RATE);
        for (a, b) in back.iter().zip(&stems) {
            assert_eq!(a.len(), b.len());
            let worst = a.iter().zip(b).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
            // 16-bit with TPDF dither: within 2 LSB (rounding 0.5 plus the dither's 1)
            assert!(worst <= 2.0 / 32767.0 + 1e-6, "16-bit: {worst}");
        }
        // a write that fails leaves nothing, not even its folder in the making
        let mut bad = stems.clone();
        bad[3].pop();
        assert!(write_cache(&store, &song, Mode::VocalModel, RATE, &bad).is_err());
        assert!(cached(&store, &song, Mode::VocalModel).is_none());
        assert!(!std::fs::read_dir(&store).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".part-")));
        // the song changed: its stems are stale
        assert!(!stale(&store, &song, Mode::Standard));
        std::fs::write(&song, b"another song, longer").unwrap();
        assert!(cached(&store, &song, Mode::Standard).is_none());
        assert!(stale(&store, &song, Mode::Standard));
        let _ = std::fs::remove_dir_all(&store);
    }

    #[cfg(feature = "stems")]
    #[test]
    fn stems_follow_the_song_s_content_to_another_folder_and_computer() {
        let root = std::env::temp_dir().join(format!("hv081-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (mini, laptop, usb) = (root.join("mini"), root.join("laptop"), root.join("usb"));
        for d in [&mini, &laptop, &usb] {
            std::fs::create_dir_all(d.join("music")).unwrap();
        }
        let x = music(4000);
        let stems = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        // the same song in two places: the same stems
        let a = mini.join("music").join("Song.mp3");
        let b = root.join("elsewhere.mp3");
        std::fs::write(&a, b"the same bytes").unwrap();
        std::fs::write(&b, b"the same bytes").unwrap();
        let store = mini.join("Stems");
        let dir = write_cache(&store, &a, Mode::Standard, RATE, &stems).unwrap();
        assert_eq!(cached(&store, &b, Mode::Standard), Some(dir));
        assert!(ready(&store, Mode::Standard).contains("song.mp3"));
        // exported for a playlist; a song without stems is reported
        let none = mini.join("music").join("Other.mp3");
        std::fs::write(&none, b"no stems for me").unwrap();
        let usb_stems = usb.join("stems");
        let ex = export(&store, &[a.clone(), none], &usb_stems).unwrap();
        assert_eq!((ex.copied, ex.skipped.len()), (1, 1));
        // imported on the laptop, where the song lives elsewhere: found there
        let here = laptop.join("music").join("Song.mp3");
        std::fs::write(&here, b"the same bytes").unwrap();
        let lstore = laptop.join("Stems");
        let im = import(&usb_stems, &lstore, &[here.clone()]).unwrap();
        assert_eq!((im.copied, im.skipped.len()), (1, 0));
        assert!(cached(&lstore, &here, Mode::Standard).is_some());
        assert!(!std::fs::read_dir(&lstore).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".part-")));
        // a laptop whose "Song.mp3" (same name and size) is another version: skipped, reported
        let other = root.join("laptop2");
        std::fs::create_dir_all(&other).unwrap();
        let diff = other.join("Song.mp3");
        std::fs::write(&diff, b"the samf bytes").unwrap();
        let im2 = import(&usb_stems, &other.join("Stems"), &[diff.clone()]).unwrap();
        assert_eq!(im2.copied, 0);
        assert!(im2.skipped[0].contains("differs"), "{:?}", im2.skipped);
        assert!(cached(&other.join("Stems"), &diff, Mode::Standard).is_none());
        // a half-copied folder (no stems.txt) is not imported
        let broken = usb_stems.join("0000-standard");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("drums.flac"), b"x").unwrap();
        let im3 = import(&usb_stems, &root.join("laptop3"), &[]).unwrap();
        assert_eq!(im3.copied, 1);
        assert!(im3.skipped.iter().any(|s| s.contains("not a whole")));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The reason stems cannot be made names the cause (rc.53/rc.54 built without the feature said nothing).
    #[test]
    fn the_stems_blocker_names_its_cause() {
        let why = separate_blocker();
        if cfg!(feature = "stems") {
            // with the feature, only missing models can block: and then the folder is named
            if let Some(w) = &why {
                assert!(w.contains("not in") && w.contains("models"), "{w}");
            }
        } else {
            let w = why.clone().expect("a build without the feature cannot separate");
            assert!(w.contains("stems feature"), "{w}");
            assert!(!can_separate());
        }
        assert_eq!(can_separate(), why.is_none());
    }

    #[cfg(feature = "stems")]
    #[test]
    fn photon_variable_stem_store_preserves_stems_json_and_loads_in_four_stem_mixer() {
        use combine_io::stems_runtime::{export_stem_flac_store_from_cache, StemChunkCache};
        use std::collections::BTreeMap;

        let root = std::env::temp_dir().join(format!("decks-photon-varstems-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        let cases: &[(StemAlgorithm, &[(&str, f32)], Mode)] = &[
            (
                StemAlgorithm::Music4Ultra,
                &[("drums", 0.10), ("bass", 0.20), ("vocals", 0.30), ("other", 0.15)],
                Mode::VocalModel,
            ),
            (
                StemAlgorithm::Music6Stems,
                &[
                    ("vocals", 0.25),
                    ("drums", 0.10),
                    ("bass", 0.15),
                    ("guitar", 0.08),
                    ("piano", 0.12),
                    ("other", 0.05),
                ],
                Mode::Standard,
            ),
            (
                StemAlgorithm::Voice2Stems,
                &[("voice", 0.35), ("instrumental", 0.20)],
                Mode::Standard,
            ),
        ];

        for (idx, &(algo, stems_spec, mode)) in cases.iter().enumerate() {
            let case_dir = root.join(format!("case_{idx}"));
            let store = case_dir.join("Stems");
            let export_dir = case_dir.join("Export");
            let import_store = case_dir.join("ImportStems");
            std::fs::create_dir_all(&store).unwrap();

            let song = case_dir.join("song.wav");
            std::fs::write(&song, format!("photon test audio bytes {idx}")).unwrap();
            let key = content_key(&song).unwrap();
            let dest_dir = entry_of(&store, &key, mode);
            let cache_db = store.join("photon_chunks.sqlite3");

            let model_sr = algo.default_profile().sample_rate;
            let track_sr = 44_100u32;
            let model_frames = 256usize;
            let orig_frames =
                ((model_frames as u64 * track_sr as u64) / model_sr as u64) as usize;

            let mut cache = StemChunkCache::open(&cache_db).unwrap();
            cache
                .upsert_job(&key, algo, model_sr, 2, model_frames, model_frames, 0)
                .unwrap();
            let mut chunk = BTreeMap::new();
            for &(name, amp) in stems_spec {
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
            finalize_photon_stem_store(&dest_dir, &song, mode, algo, &manifest).unwrap();

            assert!(dest_dir.join("stems.json").is_file(), "stems.json missing for {algo:?}");
            let json_raw = std::fs::read_to_string(dest_dir.join("stems.json")).unwrap();
            for &(name, _) in stems_spec {
                assert!(dest_dir.join(format!("{name}.flac")).is_file(), "{name}.flac missing");
                assert!(json_raw.contains(&format!("\"{name}\"")), "stems.json missing {name}: {json_raw}");
            }

            let txt = std::fs::read_to_string(dest_dir.join("stems.txt")).unwrap();
            assert!(txt.contains(&format!("sr={track_sr}\n")), "{txt}");
            assert!(txt.contains("stems="), "{txt}");
            assert!(txt.contains("engine=photon\n"), "{txt}");
            assert_eq!(cached(&store, &song, mode), Some(dest_dir.clone()));
            assert_eq!(whole(&dest_dir), Some((key.clone(), mode)));

            let (packed, sr) = read_cache_packed(&dest_dir).unwrap();
            assert_eq!(sr, track_sr);
            for slot in &packed {
                assert_eq!(slot.len(), orig_frames * 2);
            }
            let Ok(Stored::Audio(audio, sr2)) = read_cache(&dest_dir) else {
                panic!("expected audio stems for {algo:?}");
            };
            assert_eq!(sr2, track_sr);

            match algo {
                StemAlgorithm::Music6Stems => {
                    // Slot 2 ("other") folds other (0.05) + guitar (0.08) + piano (0.12) = 0.25
                    assert!((audio[2][0] - 0.25).abs() < 0.01, "folded other: {}", audio[2][0]);
                }
                StemAlgorithm::Voice2Stems => {
                    assert!(audio[0].iter().all(|&v| v == 0.0));
                    assert!(audio[1].iter().all(|&v| v == 0.0));
                    assert!((audio[2][0] - 0.20).abs() < 0.01, "instrumental->other: {}", audio[2][0]);
                    assert!((audio[3][0] - 0.35).abs() < 0.01, "voice->vocals: {}", audio[3][0]);
                }
                _ => {
                    assert!((audio[0][0] - 0.10).abs() < 0.01);
                    assert!((audio[3][0] - 0.30).abs() < 0.01);
                }
            }

            // Export/import preserves stems.json + all variable stem FLACs.
            let ex = export(&store, &[song.clone()], &export_dir).unwrap();
            assert_eq!(ex.copied, 1);
            let im = import(&export_dir, &import_store, &[song.clone()]).unwrap();
            assert_eq!(im.copied, 1);
            let imported_dir = cached(&import_store, &song, mode).unwrap();
            assert!(imported_dir.join("stems.json").is_file());
            for &(name, _) in stems_spec {
                assert!(imported_dir.join(format!("{name}.flac")).is_file());
            }
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_photon_stems_meta_preserves_existing_variable_stem_fields() {
        let root = std::env::temp_dir().join(format!("decks-photon-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let song = root.join("track.wav");
        std::fs::write(&song, b"track bytes").unwrap();
        let dir = entry_of(&root, &content_key(&song).unwrap(), Mode::Standard);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("stems.txt"),
            "sr=48000\nmodel_sr=44100\nstems=vocals,drums,bass,guitar,piano,other\nformat=flac16\n",
        )
        .unwrap();

        write_photon_stems_meta(&dir, &song, Mode::Standard, StemAlgorithm::Music6Stems, 1024).unwrap();
        let updated = std::fs::read_to_string(dir.join("stems.txt")).unwrap();
        assert!(updated.contains("sr=48000\n"), "{updated}");
        assert!(updated.contains("model_sr=44100\n"), "{updated}");
        assert!(updated.contains("stems=vocals,drums,bass,guitar,piano,other\n"), "{updated}");
        assert!(updated.contains("models=photon-music-6-stems\n"), "{updated}");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// HV-094: the packed reader gives the 16-bit values the 32-bit reader's stems turn into.
    #[cfg(feature = "stems")]
    #[test]
    fn the_packed_reader_matches_the_32_bit_one() {
        let store = std::env::temp_dir().join(format!("hv094-packed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        let song = store.join("song.wav");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(&song, b"a song").unwrap();
        let x = music(5000);
        let stems = [0.1f32, 0.2, 0.3, 0.4].map(|k| x.iter().map(|v| v * k).collect::<Vec<f32>>());
        let dir = write_cache(&store, &song, Mode::Standard, RATE, &stems).unwrap();
        assert!(!cache_is_masks(&dir).unwrap());
        let (packed, sr) = read_cache_packed(&dir).unwrap();
        let Ok(Stored::Audio(back, sr2)) = read_cache(&dir) else { panic!("audio stems") };
        assert_eq!(sr, sr2);
        for (p, b) in packed.iter().zip(&back) {
            let want: Vec<i16> = b.iter().map(|&v| crate::stemdeck::to_i16(v)).collect();
            assert_eq!(*p, want);
        }
        let _ = std::fs::remove_dir_all(&store);
    }

    /// Measurement (HV-094): the peak memory of reading one real entry the old way (all four 32-bit stems)
    /// and the new way (one at a time, 16-bit). HARVESTA_STEMDIR=<entry> HARVESTA_STEMMODE=old|new, one per process.
    #[cfg(all(feature = "stems", windows))]
    #[test]
    #[ignore = "env: requires HARVESTA_STEMDIR"]
    fn measure_stem_read_memory() {
        let dir = std::path::PathBuf::from(std::env::var("HARVESTA_STEMDIR").expect("HARVESTA_STEMDIR"));
        let mode = std::env::var("HARVESTA_STEMMODE").unwrap_or_else(|_| "new".into());
        let before = crate::sys::process_peak_commit_bytes().unwrap_or(0) as f64 / 1e6;
        let held = if mode == "old" {
            let Ok(Stored::Audio(d, _)) = read_cache(&dir) else { panic!("audio entry") };
            let n: usize = d.iter().map(|x| x.len() * 4).sum();
            // what the old loader then did: 16-bit copies of three of them
            let packed: Vec<Vec<i16>> = d.iter().take(3).map(|x| x.iter().map(|&v| crate::stemdeck::to_i16(v)).collect()).collect();
            drop(d);
            n / 1_000_000 + packed.len()
        } else {
            let (p, _) = read_cache_packed(&dir).unwrap();
            p.iter().map(|x| x.len() * 2).sum::<usize>() / 1_000_000
        };
        let after = crate::sys::process_peak_commit_bytes().unwrap_or(0) as f64 / 1e6;
        println!("{mode}: peak commit {before:.0} -> {after:.0} MB (+{:.0} MB), {held} MB held at the end of the read", after - before);
    }

    /// HV-094: told `slow`, the child waits as long as each segment took; told `full` it does not.
    #[test]
    fn the_pacer_sleeps_only_when_slow() {
        let slow = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let p = Pacer::new(slow.clone());
        assert!(p.gate(true));
        std::thread::sleep(std::time::Duration::from_millis(120));
        let t = std::time::Instant::now();
        assert!(p.gate(true));
        // HV-227: "no sleep at full pace" is an upper wall bound: it is the ignored gate below (a busy machine fails it for no reason)
        let _ = t;
        slow.store(true, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(120));
        let t = std::time::Instant::now();
        assert!(!p.gate(false), "it passes the answer through");
        let waited = t.elapsed().as_millis();
        assert!(waited >= 90, "slow pace: it waited {waited} ms for a 120 ms segment");
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored the_pacer_full_pace_does_not_sleep --test-threads=1`.
    #[test]
    #[ignore = "perf-gate: median-of-3 under 60ms timing gate"]
    fn the_pacer_full_pace_does_not_sleep_median_of_three_under_60_ms() {
        let slow = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let p = Pacer::new(slow);
        assert!(p.gate(true));
        let mut ms: Vec<u128> = (0..3)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(120));
                let t = std::time::Instant::now();
                assert!(p.gate(true));
                t.elapsed().as_millis()
            })
            .collect();
        ms.sort();
        eprintln!("GATE pacer_full_pace_ms sorted: {:?} median {:?}", ms, ms[1]);
        assert!(ms[1] < 60, "full pace: no sleep; median {} ms of {ms:?}", ms[1]);
    }

    /// The bench options and the clocks (HV-084, 16 Nov): the hint is read as given or ignored, and Windows gives the clocks.
    #[test]
    fn the_openvino_bench_hint_is_read_strictly_and_the_clocks_are_there() {
        // SAFETY: tests that set this variable run in this one test
        unsafe {
            std::env::set_var("HARVESTA_OV_HINT", "THROUGHPUT");
            assert_eq!(ov_hint(), Some("THROUGHPUT"));
            std::env::set_var("HARVESTA_OV_HINT", "LATENCY");
            assert_eq!(ov_hint(), Some("LATENCY"));
            std::env::set_var("HARVESTA_OV_HINT", "fast");
            assert_eq!(ov_hint(), None, "anything else is the default");
            std::env::remove_var("HARVESTA_OV_HINT");
            assert_eq!(ov_hint(), None);
        }
        #[cfg(windows)]
        {
            let (cur, lim, max) = crate::sys::cpu_clocks_mhz().expect("Windows gives the processors' clocks");
            assert!(cur > 100 && cur < 10_000 && lim > 0 && max >= cur.min(lim), "{cur} {lim} {max}");
        }
    }

    /// HV-098: the windows overlap by 0.10 now (0.25 before), HARVESTA_STEMS_OVERLAP brings the old value
    /// back for a run, and the windows still cover the whole song either way.
    #[test]
    fn the_overlap_is_a_tenth_and_one_variable_reverts_it() {
        // SAFETY: only this test sets these variables
        unsafe {
            std::env::remove_var("HARVESTA_STEMS_OVERLAP");
            std::env::remove_var("HARVESTA_BENCH_OVERLAP");
        }
        assert_eq!(OVERLAP, 0.10);
        assert_eq!(overlap(), 0.10);
        let seg = 343_980; // 7.8 s at 44.1 kHz
        let n = 44_100 * 300;
        let new = windows(n, seg);
        unsafe {
            std::env::set_var("HARVESTA_STEMS_OVERLAP", "0.25");
        }
        assert_eq!(overlap(), 0.25);
        let old = windows(n, seg);
        unsafe {
            std::env::set_var("HARVESTA_STEMS_OVERLAP", "5");
            assert_eq!(overlap(), 0.9, "clamped");
            std::env::remove_var("HARVESTA_STEMS_OVERLAP");
        }
        assert!(new.len() < old.len(), "less overlap, fewer windows: {} against {}", new.len(), old.len());
        // both cover the song end to end: the last window reaches the end
        for plan in [&new, &old] {
            let last = plan.last().unwrap();
            assert!((last.1).1 >= n, "{:?}", last.1);
        }
    }
}

#[cfg(test)]
mod long_song_tests {
    use super::*;

    /// The stems soak's pool held a 2.5-hour recording that held the one separation slot for hours.
    #[test]
    fn a_recording_or_a_mix_is_too_long_for_stems() {
        assert!(!too_long(7.0 * 60.0) && !too_long(20.0 * 60.0), "a long song or a short mix is fine");
        assert!(too_long(20.0 * 60.0 + 1.0) && too_long(9103.5));
        assert!(too_long_words().contains("20 minutes"));
    }
}

#[cfg(test)]
mod long_confirm_tests {
    use super::*;

    /// HV-098: songs over 20 minutes are split off (never queued in the background); a right-click asks
    /// with the time it takes.
    #[test]
    fn long_songs_are_split_off_and_the_dialog_shows_the_time() {
        let secs = |i: usize| [Some(240.0), Some(9103.5), None, Some(1201.0)].get(i).copied().flatten();
        let (ok, long) = split_long(&[0, 1, 2, 3], secs);
        assert_eq!((ok, long), (vec![0, 2], vec![1, 3]), "a song of unknown length is not held back");
        assert_eq!(estimate_words(9103.5), "about 2 h 47 min");
        assert_eq!(estimate_words(1500.0), "about 28 min");
        let t = long_ask_text("Long Mix", 9103.5, 2);
        assert!(t.contains("152 min long") && t.contains("about 2 h 47 min") && t.contains("1 more") && t.contains("Make stems anyway?"), "{t}");
    }
}

#[cfg(test)]
mod dither_tests {
    use super::*;

    /// Power of `x` at `bin` cycles over its length (Goertzel).
    fn power(x: &[f32], bin: usize) -> f64 {
        let w = 2.0 * std::f64::consts::PI * bin as f64 / x.len() as f64;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            re += *v as f64 * (w * i as f64).cos();
            im += *v as f64 * (w * i as f64).sin();
        }
        (re * re + im * im) / (x.len() as f64 * x.len() as f64)
    }

    /// A sine at -90 dBFS (about one 16-bit step) through the 16-bit conversion: plain rounding gives
    /// harmonics of the sine; the dithered conversion gives a flat noise floor, and the same input
    /// always gives the same output.
    #[test]
    fn a_minus_90_dbfs_sine_has_no_harmonic_spikes_with_dither() {
        let n = 44100;
        let amp = 10f32.powf(-90.0 / 20.0);
        // 441 Hz at 44.1 kHz: 441 whole cycles in the second, the harmonics fall on whole bins
        let sine: Vec<f32> = (0..n).map(|i| amp * (2.0 * std::f32::consts::PI * 441.0 * i as f32 / 44100.0).sin()).collect();
        let dithered: Vec<f32> = quantize_dithered(&sine).iter().map(|&v| v as f32 / 32767.0).collect();
        let plain: Vec<f32> = sine.iter().map(|v| (v * 32767.0).round() / 32767.0).collect();
        let floor = |x: &[f32]| (3000..3040).map(|b| power(x, b)).sum::<f64>() / 40.0;
        let harmonics = |x: &[f32]| (2..=9).map(|h| power(x, 441 * h)).fold(0.0f64, f64::max);
        let (fd, fp) = (floor(&dithered), floor(&plain));
        assert!(harmonics(&dithered) < 4.0 * fd, "dithered: a harmonic stands out: {} vs floor {}", harmonics(&dithered), fd);
        assert!(harmonics(&plain) > 10.0 * fp, "the test sees the distortion plain rounding makes: {} vs floor {}", harmonics(&plain), fp);
        assert_eq!(quantize_dithered(&sine), quantize_dithered(&sine), "reproducible");
        // the error stays within 2 steps
        let worst = sine.iter().zip(quantize_dithered(&sine)).map(|(a, q)| (a * 32767.0 - q as f32).abs()).fold(0.0f32, f32::max);
        assert!(worst <= 2.0, "{worst}");
    }
}

#[cfg(all(test, feature = "stems"))]
mod chunked_decode_tests {
    use super::*;

    /// HV-021: the chunked 16-bit decode gives exactly the values the 32-bit decode followed by the
    /// 16-bit conversion gave, for a short stem (one decoder) and a long one (parallel runs).
    #[test]
    fn a_chunked_decode_gives_the_same_16_bit_values() {
        let store = std::env::temp_dir().join(format!("hv-chunk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        std::fs::create_dir_all(&store).unwrap();
        for secs in [3usize, 45] {
            let song = store.join(format!("song{secs}.wav"));
            std::fs::write(&song, format!("a song {secs}")).unwrap();
            let n = secs * 44100;
            let mk = |k: f32| -> Vec<f32> { (0..n * 2).map(|i| 0.3 * ((i / 2) as f32 * 0.0123 * k + (i % 2) as f32).sin() * (1.0 - 0.9 * ((i / 2) as f32 / n as f32))).collect() };
            let stems = [mk(1.0), mk(2.0), mk(3.5), mk(0.7)];
            let dir = write_cache(&store, &song, Mode::Standard, 44100, &stems).unwrap();
            for name in STEMS {
                let f = dir.join(format!("{name}.flac"));
                let old = crate::track::decode_file(&f, crate::track::Timeline::Gapless).unwrap();
                let want: Vec<i16> = old.data.iter().map(|&v| crate::stemdeck::to_i16(v)).collect();
                let (sr, got) = crate::track::decode_file_i16(&f).unwrap();
                assert_eq!(sr, old.sr);
                assert_eq!(got.len(), want.len(), "{secs} s {name}");
                assert!(got == want, "{secs} s {name}: the 16-bit values differ");
            }
        }
        let _ = std::fs::remove_dir_all(&store);
    }
}

/// HV-153: `--stem-load-bench <dir> <minutes>` makes a synthetic song's stems in `<dir>` (four FLAC files of
/// `<minutes>` minutes) and reads them twice with each way of reading, every read in a process of its own so
/// its peak is its own: "old" decodes each FLAC to 32-bit float and converts, "new" is `read_cache_packed` (the
/// chunked decode). Prints one line per read: mode, milliseconds, peak commit in MB. `--stem-load-bench-run
/// <entry> old|new` is one read (what the parent starts).
#[cfg(feature = "stems")]
pub fn load_bench(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("--stem-load-bench-run") {
        let (Some(entry), Some(mode)) = (args.get(1), args.get(2)) else { return 2 };
        let dir = std::path::PathBuf::from(entry);
        let t0 = std::time::Instant::now();
        let frames = std::fs::read_to_string(dir.join("stems.txt")).ok().and_then(|m| m.lines().find_map(|l| l.strip_prefix("frames=").and_then(|v| v.parse::<usize>().ok()))).unwrap_or(0);
        let got = if mode == "old" {
            // the way it was: each stem fully in 32-bit, then converted
            (|| -> Result<usize, String> {
                let mut out: Vec<Vec<i16>> = Vec::new();
                for name in STEMS {
                    let mut d = crate::track::decode_file(&dir.join(format!("{name}.flac")), crate::track::Timeline::Gapless)?;
                    d.data.truncate(frames * 2);
                    out.push(d.data.iter().map(|&v| crate::stemdeck::to_i16(v)).collect());
                }
                Ok(out.iter().map(|v| v.len()).sum())
            })()
        } else {
            read_cache_packed(&dir).map(|(o, _)| o.iter().map(|v| v.len()).sum())
        };
        let peak = crate::sys::process_peak_commit_bytes().unwrap_or(0) as f64 / 1e6;
        match got {
            Ok(n) => println!("mode={mode} ms={:.0} peak_commit_mb={peak:.0} samples={n}", t0.elapsed().as_secs_f64() * 1000.0),
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        }
        return 0;
    }
    let (Some(dir), Some(minutes)) = (args.get(1), args.get(2).and_then(|m| m.parse::<f64>().ok())) else {
        eprintln!("usage: --stem-load-bench <dir> <minutes>");
        return 2;
    };
    let dir = std::path::PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let song = dir.join("bench-song.wav");
    let _ = std::fs::write(&song, b"a bench song");
    let n = (minutes * 60.0 * 44100.0) as usize;
    let mut noise = 0x2545_F491u32;
    let mut make = |k: f32| -> Vec<f32> {
        (0..n * 2)
            .map(|i| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let r = ((noise >> 9) as f32 / 8_388_608.0 - 1.0) * 0.04;
                0.3 * ((i / 2) as f32 * 0.0123 * k + (i % 2) as f32).sin() + r
            })
            .collect()
    };
    let stems = [make(1.0), make(2.0), make(3.5), make(0.7)];
    let entry = match write_cache(&dir.join("store"), &song, Mode::Standard, 44100, &stems) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    drop(stems);
    let me = std::env::current_exe().unwrap_or_default();
    for mode in ["old", "new", "old", "new"] {
        let mut c = std::process::Command::new(&me);
        c.args(["--stem-load-bench-run", &entry.to_string_lossy(), mode]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        match c.output() {
            Ok(o) => print!("{}", String::from_utf8_lossy(&o.stdout)),
            Err(e) => eprintln!("{e}"),
        }
    }
    0
}

/// HV-142 follow-up (17 Nov): where the time goes between the song and the stored stems, for a clip at 48 kHz
/// (the resampling to the model's rate) and the 16-bit FLAC write, with and without the dither. Not run in the suite.
///   cargo test --release --features stems profile_resample_and_flac_write -- --ignored --nocapture
#[cfg(all(test, feature = "stems"))]
mod profile_tests {
    use super::*;

    fn plain_flac(x: &[f32], sr: u32) -> Result<Vec<u8>, String> {
        use flacenc::component::BitRepr;
        use flacenc::error::Verify;
        let config = flacenc::config::Encoder::default().into_verified().map_err(|e| format!("{e:?}"))?;
        let mut samples: Vec<i32> = x.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i32).collect();
        samples.resize((samples.len() / 2).div_ceil(config.block_size) * config.block_size * 2, 0);
        let source = flacenc::source::MemSource::from_samples(&samples, 2, 16, sr as usize);
        let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size).map_err(|e| format!("{e:?}"))?;
        let mut sink = flacenc::bitsink::ByteSink::new();
        stream.write(&mut sink).map_err(|e| format!("{e:?}"))?;
        Ok(sink.as_slice().to_vec())
    }

    /// The tabled kernel gives the resampler's old output: within 1e-5 (100 dB down) of the weights worked out
    /// with sin() and cos() for every tap, at both directions of the user's ratio and at the ends of a song.
    #[test]
    fn the_tabled_resampler_matches_the_exact_kernel() {
        let exact = |data: &[f32], from: u32, to: u32| -> Vec<f32> {
            let n_in = data.len() / 2;
            let n_out = ((n_in as u64 * to as u64) / from as u64) as usize;
            let step = from as f64 / to as f64;
            let cut = (to as f64 / from as f64).min(1.0) * 0.97;
            let mut out = vec![0.0f32; n_out * 2];
            for o in 0..n_out {
                let x = o as f64 * step;
                let base = x.floor() as isize;
                let (mut l, mut r, mut ws) = (0.0f64, 0.0f64, 0.0f64);
                for k in base - TAPS + 1..=base + TAPS {
                    if k < 0 || k as usize >= n_in {
                        continue;
                    }
                    let w = weight_exact(x - k as f64, cut);
                    l += data[2 * k as usize] as f64 * w;
                    r += data[2 * k as usize + 1] as f64 * w;
                    ws += w;
                }
                let g = if ws.abs() > 1e-9 { 1.0 / ws } else { 0.0 };
                out[2 * o] = (l * g) as f32;
                out[2 * o + 1] = (r * g) as f32;
            }
            out
        };
        // music-like: a few partials up to 18 kHz and a click, 2 s each way
        let mk = |sr: u32| -> Vec<f32> {
            (0..2 * sr as usize).flat_map(|i| {
                let t = i as f32 / sr as f32;
                let v = 0.3 * (2.0 * std::f32::consts::PI * 220.0 * t).sin() + 0.2 * (2.0 * std::f32::consts::PI * 3300.0 * t).sin() + 0.1 * (2.0 * std::f32::consts::PI * 17_800.0 * t).sin() + if i == 5000 { 0.5 } else { 0.0 };
                [v, 0.8 * v]
            }).collect()
        };
        for (from, to) in [(48_000u32, 44_100u32), (44_100, 48_000), (96_000, 44_100)] {
            let x = mk(from);
            let (a, b) = (resample(&x, from, to), exact(&x, from, to));
            assert_eq!(a.len(), b.len());
            let worst = a.iter().zip(&b).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
            assert!(worst < 1e-5, "{from} -> {to}: {worst}");
        }
    }

    /// A log sweep 20 Hz to 21 kHz at 48 kHz down to 44.1 kHz and music back up: the tabled and the threaded resamples
    /// give the same samples as the exact formula (no new aliasing: the difference stays under 1e-5 of full scale),
    /// and a threaded resample equals the single-threaded one exactly.
    #[test]
    fn a_sweep_resamples_like_the_exact_kernel_and_threads_change_nothing() {
        let _g = super::tests::RESAMPLE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let sr = 48_000u32;
        let n = 3 * sr as usize;
        let k = (21_000.0f64 / 20.0).ln() / 3.0;
        let x: Vec<f32> = (0..n)
            .flat_map(|i| {
                let t = i as f64 / sr as f64;
                let ph = 2.0 * std::f64::consts::PI * 20.0 * ((k * t).exp() - 1.0) / k;
                let v = (0.5 * ph.sin()) as f32;
                [v, -v]
            })
            .collect();
        set_resample_threads(1);
        let one = resample(&x, sr, RATE);
        set_resample_threads(4);
        let four = resample(&x, sr, RATE);
        set_resample_threads(1);
        assert_eq!(one, four, "the same samples with 4 threads");
        // against the exact weights at a few thousand points of the sweep
        let step = sr as f64 / RATE as f64;
        let cut = (RATE as f64 / sr as f64).min(1.0) * 0.97;
        let n_in = n;
        let mut worst = 0.0f32;
        for o in (0..one.len() / 2).step_by(37) {
            let xx = o as f64 * step;
            let base = xx.floor() as isize;
            let (mut l, mut ws) = (0.0f64, 0.0f64);
            for kk in base - TAPS + 1..=base + TAPS {
                if kk < 0 || kk as usize >= n_in {
                    continue;
                }
                let w = weight_exact(xx - kk as f64, cut);
                l += x[2 * kk as usize] as f64 * w;
                ws += w;
            }
            worst = worst.max((one[2 * o] - (l / ws) as f32).abs());
        }
        assert!(worst < 1e-5, "the tabled kernel differs from the exact one by {worst}");
        // a stop is heard: 12 s of output is 3 waves of 4 s; the second ask says no and the resample ends
        let long = vec![0.1f32; 2 * 12 * sr as usize];
        let mut asked = 0;
        set_resample_threads(4);
        assert!(resample_checked(&long, sr, RATE, &mut || { asked += 1; asked < 2 }).is_none());
        assert_eq!(asked, 2);
        set_resample_threads(1);
    }

    fn forty_seconds_of_48_khz() -> Vec<f32> {
        (0..40 * 48_000).flat_map(|i| { let v = (i as f32 * 0.05).sin() * 0.3; [v, v] }).collect()
    }

    /// 40 s of 48 kHz audio resampled to the models' rate: the right length and sound (no clock here: the speed is
    /// the next test's, which a busy machine cannot fail in the unit suite).
    #[test]
    fn forty_seconds_at_48_khz_resample_to_the_right_length() {
        let x = forty_seconds_of_48_khz();
        let y = resample(&x, 48_000, RATE);
        assert_eq!(y.len(), 2 * 40 * RATE as usize);
        let peak = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((0.29..0.31).contains(&peak), "a 0.3 tone stays a 0.3 tone: {peak}");
    }

    /// The speed budget: 40 s of 48 kHz audio resampled in a few seconds at most (about half a second on the mini PC;
    /// the exact formula took 11 s). A clock test, so it is NOT in the unit suite (a loaded machine took 4.45 s against
    /// the 4 s limit, 0.77 s alone): it is taken once on the built candidate at the gate, alone, the median of 3 runs:
    /// `cargo test --release --features asio,stems -- --ignored forty_seconds_at_48_khz_resample_speed --test-threads=1`.
    #[test]
    #[ignore = "perf-gate: median-of-3 under 4s resample speed gate"]
    fn forty_seconds_at_48_khz_resample_speed_median_of_three_under_4_s() {
        let x = forty_seconds_of_48_khz();
        let mut secs: Vec<f64> = (0..3)
            .map(|_| {
                let t = std::time::Instant::now();
                let y = resample(&x, 48_000, RATE);
                assert_eq!(y.len(), 2 * 40 * RATE as usize);
                t.elapsed().as_secs_f64()
            })
            .collect();
        secs.sort_by(|a, b| a.total_cmp(b));
        assert!(secs[1] < 4.0, "median {:.2} s of {secs:.2?}", secs[1]);
    }

    #[test]
    #[ignore = "env: requires 40s benchmark WAV fixtures"]
    fn profile_resample_and_flac_write() {
        for name in ["music40_48k.wav", "tone40_48k.wav"] {
            let p = std::path::Path::new("C:/HvCapture/bench/warm").join(name);
            let t = crate::track::load_file_quiet(&p, String::new(), String::new()).unwrap();
            let t0 = std::time::Instant::now();
            let at = resample_checked(&t.data, t.sr, RATE, &mut || true).unwrap();
            let rs = t0.elapsed().as_secs_f64();
            set_resample_threads(4);
            let t4 = std::time::Instant::now();
            let _ = resample_checked(&t.data, t.sr, RATE, &mut || true).unwrap();
            let rs4 = t4.elapsed().as_secs_f64();
            let t5 = std::time::Instant::now();
            let _ = resample_checked(&at, RATE, t.sr, &mut || true).unwrap();
            let back4 = t5.elapsed().as_secs_f64();
            set_resample_threads(1);
            let t6 = std::time::Instant::now();
            let _ = resample_checked(&at, RATE, t.sr, &mut || true).unwrap();
            let back1 = t6.elapsed().as_secs_f64();
            let t1 = std::time::Instant::now();
            let a = flac(&at, RATE).unwrap();
            let dith = t1.elapsed().as_secs_f64();
            let t2 = std::time::Instant::now();
            let b = plain_flac(&at, RATE).unwrap();
            let plain = t2.elapsed().as_secs_f64();
            let t3 = std::time::Instant::now();
            let q = quantize_dithered(&at);
            let qs = t3.elapsed().as_secs_f64();
            println!("{name}: {} s of audio at {} Hz: resample {rs:.2} s (4 threads {rs4:.2} s); one stem back to {} Hz {back1:.2} s (4 threads {back4:.2} s) | FLAC dithered {dith:.2} s ({} KB) | FLAC plain {plain:.2} s ({} KB) | dither alone {qs:.3} s ({} samples)", t.frames as f64 / t.sr as f64, t.sr, t.sr, a.len() / 1000, b.len() / 1000, q.len());
        }
    }
}
