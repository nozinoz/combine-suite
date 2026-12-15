//! The Editor's stem separation, 4-lane waveform display, interactive mixer strips, and Stems tab
//! (EDT-029, 034..036, 040..043, 045, 073..080).
//! Uses the local DECKS/Harvesta stem engine (`--separate`) and ONNX models (`onnxruntime.dll`, `htdemucs.onnx`)
//! when available, reading/writing only the shared stems store (`mashup::stems_store()`). Original music files
//! are strictly read-only.
//! Test renders only: `CRATE_SHOT_EDITOR_STEMS=on|off|working` preserves the board's fixture states.

use crate::mashup::{self, Stem};
use crate::theme;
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
    Color32::from_rgb(0xF2, 0x8B, 0x82),
    Color32::from_rgb(0xE3, 0xA2, 0x4A),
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
            missing.push("stem engine (DECKS / Harvesta)");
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
    if let Some(p) = super::mashup_page::harvesta_exe() {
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
    /// Signed Voice Enhance / Dereverb gain in `-1.0..=1.0` (used by `mix_signed_stems_clamped`).
    dereverb_gain: f32,
    /// Speaker-print tag stored via Q8_0 quantization in `StemChunkCache`.
    print_name: String,
    print_note: Option<String>,
}

impl Default for PhotonRuntimeExt {
    fn default() -> Self {
        Self {
            backend: combine_io::stems_runtime::detect_backends(None, None),
            algorithm: combine_engine::stems::StemAlgorithm::Music4Stems,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            dereverb_gain: 0.0,
            print_name: "lead-vocal".to_string(),
            print_note: None,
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

fn start_separation_smart(st: &mut StemsState, ctx: &egui::Context) {
    let algo = PHOTON_EXT.with(|cell| cell.borrow().algorithm);
    let photon = PHOTON_EXT.with(|cell| cell.borrow().backend.photon.clone());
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
                combine_io::stems_runtime::separate_to_four_stem_flac_store(
                    &install,
                    &cache_db,
                    &dest_dir,
                    &key,
                    algo,
                    &decoded.data,
                    decoded.sr,
                    0,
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
                )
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
        st.status = Some(format!("Separating stems via Photon ({})\u{2026}", algo.label()));
        return;
    }

    start_separation(st, ctx);
}

struct LoadedStems {
    sr: u32,
    /// Ordered as NAMES: [Drums, Bass, Vocals, Other], interleaved stereo f32.
    pcm: [Vec<f32>; 4],
    /// Peak envelope per `mashup::ENV_FRAMES` frames for each stem (in NAMES order).
    env: [Vec<f32>; 4],
    /// Relative energy ratio (0..1) per stem for strip display.
    share: [f32; 4],
    /// Meta description from stems.txt.
    meta_line: String,
}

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
    muted: [bool; 4],
    soloed: Option<usize>,
    /// Dials per stem: [HP, LP, Gate, Level] in 0..=100.
    dials: [[u32; 4]; 4],
    selected_stem: usize,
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
            muted: [false; 4],
            soloed: None,
            dials: [
                [0, 100, 0, 80],
                [0, 100, 0, 80],
                [0, 100, 0, 80],
                [0, 100, 0, 80],
            ],
            selected_stem: 2, // Vocals
            status: None,
            engine: detect_engine(),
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
        if self.muted[idx] {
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
        let res = (|| -> Result<LoadedStems, String> {
            let (parts, sr) = mashup::load_stems(&entry)?;
            // mashup::Stem::ALL is [Vocals, Drums, Bass, Other]; reorder to NAMES [Drums, Bass, Vocals, Other].
            let pcm = [
                parts[Stem::Drums.idx()].clone(),
                parts[Stem::Bass.idx()].clone(),
                parts[Stem::Vocals.idx()].clone(),
                parts[Stem::Other.idx()].clone(),
            ];
            let env = [
                mashup::envelope(&pcm[0]),
                mashup::envelope(&pcm[1]),
                mashup::envelope(&pcm[2]),
                mashup::envelope(&pcm[3]),
            ];
            let rms: [f32; 4] = std::array::from_fn(|i| {
                if pcm[i].is_empty() {
                    0.0
                } else {
                    (pcm[i].iter().map(|v| v * v).sum::<f32>() / pcm[i].len() as f32).sqrt()
                }
            });
            let total = rms.iter().sum::<f32>().max(1e-6);
            let share = rms.map(|r| (r / total).clamp(0.05, 0.95));
            let mode_label = entry
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.rsplit_once('-').map(|(_, m)| m))
                .unwrap_or("HT-Demucs");
            let meta_line = format!("Stems ready \u{00B7} {mode_label} \u{00B7} 16-bit FLAC");
            Ok(LoadedStems { sr, pcm, env, share, meta_line })
        })();
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        ctx2.request_repaint();
    });
}

fn start_separation(st: &mut StemsState, ctx: &egui::Context) {
    if st.job.is_some() {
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
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let out = child.stdout.take();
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
                let mut g = st_arc.lock().unwrap_or_else(|e| e.into_inner());
                if g.1.is_none() {
                    g.1 = Some(Err("Stem separation stopped before finishing.".into()));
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
                            st.status = Some("Separation finished, but stem files were not found in the store.".to_string());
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
                        st.loaded = Some(loaded);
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

/// EDT-029: four lanes in the zoomed section. Uses real loaded stem waveforms in live mode, or the board fixture in shot mode.
pub fn lanes(p: &egui::Painter, zr: egui::Rect, win_l: f64, span: f64) {
    if shot_mode().is_some() {
        lanes_fixture(p, zr);
        return;
    }
    p.rect_filled(zr, 0.0, Color32::from_rgb(0x0B, 0x0C, 0x0F));
    let h = zr.height() / 4.0;
    STEMS.with(|cell| {
        let borrow = cell.borrow();
        let st = borrow.as_ref();
        let loaded = st.and_then(|s| s.loaded.as_ref());
        let loading = st.is_some_and(|s| s.load_job.is_some());
        for i in 0..4 {
            let lane = egui::Rect::from_min_size(egui::pos2(zr.left(), zr.top() + i as f32 * h), egui::vec2(zr.width(), h));
            let audible = st.map_or(true, |s| s.is_audible(i));
            let col = if audible { COLOURS[i] } else { LANE_GREY };
            let mid = lane.center().y;
            let half = h / 2.0 - 2.0;
            if let Some(ld) = loaded {
                let env = &ld.env[i];
                let col_ms = mashup::ENV_FRAMES as f64 * 1000.0 / ld.sr.max(1) as f64;
                let ms_px = span / zr.width().max(1.0) as f64;
                let mut x = 0.0f32;
                while x < lane.width() {
                    let a_ms = win_l + x as f64 * ms_px;
                    let b_ms = a_ms + 3.0 * ms_px;
                    let i0 = (a_ms / col_ms).floor().max(0.0) as usize;
                    let i1 = (b_ms / col_ms).ceil().max(0.0) as usize;
                    if b_ms > 0.0 && i0 < env.len() {
                        let pk = env[i0..i1.max(i0 + 1).min(env.len())].iter().copied().fold(0.0f32, f32::max);
                        let amp = (pk.clamp(0.0, 1.0) * half).max(1.0);
                        p.line_segment(
                            [egui::pos2(lane.left() + x + 1.0, mid - amp), egui::pos2(lane.left() + x + 1.0, mid + amp)],
                            egui::Stroke::new(2.0, col.gamma_multiply(0.8)),
                        );
                    }
                    x += 3.0;
                }
            }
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
    resp.on_hover_text(if live { format!("{label}: {}% (drag vertically, double-click to reset)", *pct) } else { format!("{} percent", *pct) });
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
        let shares = st.loaded.as_ref().map(|l| l.share).unwrap_or([0.25, 0.25, 0.25, 0.25]);
        ui.spacing_mut().item_spacing.y = 4.0;
        for i in 0..4 {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
            let p = ui.painter();
            let muted = st.muted[i];
            let soloed = st.soloed == Some(i);
            p.rect_filled(r, 6.0, theme::BOARD_BAR);
            p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 1.0, if st.is_audible(i) { COLOURS[i] } else { LANE_GREY });
            p.text(r.left_center() + egui::vec2(14.0, -8.0), egui::Align2::LEFT_CENTER, NAMES[i], egui::FontId::proportional(12.0), theme::TEXT);
            // Energy / share bar
            let br = egui::Rect::from_min_size(r.left_center() + egui::vec2(14.0, 4.0), egui::vec2(60.0, 4.0));
            let share = shares[i];
            p.rect_filled(br, 2.0, LANE_GREY);
            p.rect_filled(egui::Rect::from_min_size(br.min, egui::vec2(br.width() * share, 4.0)), 2.0, if share < 0.5 { GREEN } else { AMBER });
            p.text(br.right_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("energy {}%", (share * 100.0).round() as u32), egui::FontId::proportional(9.0), theme::GREY);

            // Interactive M and S buttons
            let m_rect = egui::Rect::from_min_size(egui::pos2(r.left() + 190.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
            let m_resp = ui.interact(m_rect, ui.id().with(("stem-m", i)), egui::Sense::click()).on_hover_text(format!("Mute {}", NAMES[i]));
            p.rect(m_rect, 4.0, if muted { MUTE_FILL } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if muted { COLOURS[0] } else { theme::LINE2 }), egui::StrokeKind::Inside);
            p.text(m_rect.center(), egui::Align2::CENTER_CENTER, "M", egui::FontId::proportional(11.0), if muted { theme::TEXT } else { theme::TEXT_2 });
            if m_resp.clicked() {
                st.muted[i] = !st.muted[i];
                changed = true;
            }

            let s_rect = egui::Rect::from_min_size(egui::pos2(r.left() + 218.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
            let s_resp = ui.interact(s_rect, ui.id().with(("stem-s", i)), egui::Sense::click()).on_hover_text(format!("Solo {}", NAMES[i]));
            p.rect(s_rect, 4.0, if soloed { SOLO_FILL } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if soloed { theme::ACCENT_LINE } else { theme::LINE2 }), egui::StrokeKind::Inside);
            p.text(s_rect.center(), egui::Align2::CENTER_CENTER, "S", egui::FontId::proportional(11.0), if soloed { theme::TEXT } else { theme::TEXT_2 });
            if s_resp.clicked() {
                st.soloed = if soloed { None } else { Some(i) };
                changed = true;
            }

            // Interactive dials
            let defaults = [0u32, 100, 0, 80];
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

fn mix_stems_with_dereverb(st: &StemsState, dereverb_gain: f32) -> Option<(u32, Vec<f32>)> {
    let ld = st.loaded.as_ref()?;
    let len = ld.pcm.iter().map(|v| v.len()).max().unwrap_or(0);
    if len == 0 {
        return None;
    }
    let dt = 1.0 / ld.sr.max(1) as f32;
    let mut base = vec![0.0f32; len];
    for i in 0..4 {
        if !st.is_audible(i) {
            continue;
        }
        let gain = st.dials[i][3] as f32 / 80.0;
        if gain <= 0.0001 {
            continue;
        }
        let hp_pct = st.dials[i][0].min(100);
        let lp_pct = st.dials[i][1].min(100);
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
        let gate_thresh = if st.dials[i][2] > 0 { st.dials[i][2] as f32 * 0.001 } else { 0.0 };
        let (mut hp_x, mut hp_y) = ([0.0f32; 2], [0.0f32; 2]);
        let mut lp_y = [0.0f32; 2];
        for (idx, (o, s)) in base.iter_mut().zip(ld.pcm[i].iter()).enumerate() {
            let ch = idx & 1;
            let mut v = *s;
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
            *o += v * gain;
        }
    }
    if dereverb_gain.abs() > 0.001 {
        let vocals = &ld.pcm[2];
        let other = &ld.pcm[3];
        let mut blended = vec![0.0f32; len];
        let v_delta = dereverb_gain.clamp(-1.0, 1.0) * 0.35;
        let r_delta = -dereverb_gain.clamp(-1.0, 1.0) * 0.50;
        combine_engine::stems::mix_signed_stems_clamped(&base, &[vocals, other], &[v_delta, r_delta], &mut blended);
        return Some((ld.sr, blended));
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
            .or_else(|| st.entry.as_ref().map(|_| "Stems found in store \u{00B7} HT-Demucs \u{00B7} 16-bit FLAC".to_string()))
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
            let dot_col = if has_entry { GREEN } else if ready { theme::ACCENT_LINE } else { AMBER };
            let (dr, _) = ui.allocate_exact_size(egui::vec2(10.0, 18.0), egui::Sense::hover());
            ui.painter().circle_filled(dr.center(), 4.0, dot_col);
            ui.label(RichText::new(runtime_summary(&st.engine)).size(12.0).color(theme::TEXT));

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
                egui::ComboBox::from_id_salt("crate_stem_algo")
                    .selected_text(cur_algo.label())
                    .show_ui(ui, |ui| {
                        for &algo in &[
                            combine_engine::stems::StemAlgorithm::Music4Stems,
                            combine_engine::stems::StemAlgorithm::Music6Stems,
                            combine_engine::stems::StemAlgorithm::Voice2Stems,
                            combine_engine::stems::StemAlgorithm::Cinema4Stems,
                            combine_engine::stems::StemAlgorithm::VoiceSeparator,
                            combine_engine::stems::StemAlgorithm::VoiceEnhanceDesign,
                            combine_engine::stems::StemAlgorithm::HtDemucs4,
                        ] {
                            ui.selectable_value(&mut cur_algo, algo, algo.label());
                        }
                    });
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
                let sep_label = if photon_ready() {
                    "Separate 4 stems (Photon BS-Roformer)"
                } else {
                    "Separate 4 stems (HT-Demucs)"
                };
                let btn = egui::Button::new(RichText::new(sep_label).size(12.0).color(if can_run { Color32::WHITE } else { theme::GREY }))
                    .fill(if can_run { Color32::from_rgb(0x2F, 0x6F, 0xDB) } else { theme::BOARD_RAISE })
                    .corner_radius(6.0);
                let resp = ui.add_enabled(can_run, btn).on_disabled_hover_text(if !has_song {
                    "This track has no file to separate.".to_string()
                } else {
                    format!(
                        "Install Photon or DECKS/Harvesta and place onnxruntime.dll + htdemucs.onnx in {}",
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

        ui.add_space(6.0);
        // Audio fidelity & bleed-removal tuning bar (Vocal Focus / De-bleed / Instrumental Clean + selected stem HP/LP/Gate/Level)
        egui::Frame::new()
            .fill(theme::BOARD_RAISE)
            .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Fidelity & De-bleed:").size(11.5).color(theme::GREY));
                    if ui.add(egui::Button::new(RichText::new("Vocal Focus (De-bleed)").size(11.0)).corner_radius(5.0)).clicked() {
                        st.selected_stem = 2;
                        st.soloed = Some(2);
                        st.muted = [false; 4];
                        st.dials[2] = [35, 92, 28, 95]; // Vocals: cut sub-rumble & gate low bleed
                        st.dials[0] = [15, 85, 40, 50];
                        st.dials[1] = [5, 45, 35, 55];
                        st.dials[3] = [20, 78, 45, 45];
                        st.status = Some("Applied Vocal Focus (De-bleed) tuning.".into());
                        act = TabAct::MixChanged;
                    }
                    if ui.add(egui::Button::new(RichText::new("Balanced 4-Stem").size(11.0)).corner_radius(5.0)).clicked() {
                        st.soloed = None;
                        st.muted = [false; 4];
                        st.dials = [[0, 100, 0, 80]; 4];
                        st.status = Some("Reset stems to Balanced 4-Stem.".into());
                        act = TabAct::MixChanged;
                    }
                    if ui.add(egui::Button::new(RichText::new("Instrumental Clean").size(11.0)).corner_radius(5.0)).clicked() {
                        st.soloed = None;
                        st.muted = [false, false, true, false];
                        st.dials[3] = [15, 80, 22, 75];
                        st.status = Some("Muted Vocals and tuned Other lane for clean instrumental.".into());
                        act = TabAct::MixChanged;
                    }
                    ui.separator();
                    let k = st.selected_stem.min(3);
                    ui.label(RichText::new(format!("{} tune:", NAMES[k])).size(11.0).color(COLOURS[k]));
                    ui.spacing_mut().slider_width = 56.0;
                    for (di, dlabel) in [(0usize, "HP"), (1, "LP"), (2, "Gate"), (3, "Level")] {
                        let mut val = st.dials[k][di] as f32;
                        ui.label(RichText::new(dlabel).size(10.5).color(theme::GREY));
                        if ui.add(egui::Slider::new(&mut val, 0.0..=100.0).step_by(1.0).show_value(false)).changed() {
                            st.dials[k][di] = val as u32;
                            act = TabAct::MixChanged;
                        }
                        ui.label(RichText::new(format!("{}", st.dials[k][di])).size(10.5).color(theme::TEXT_2));
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let mut dereverb_pct = PHOTON_EXT.with(|cell| cell.borrow().dereverb_gain * 100.0);
                    ui.label(RichText::new("Dereverb / Enhance (signed):").size(11.0).color(theme::GREY));
                    if ui.add(egui::Slider::new(&mut dereverb_pct, -100.0..=100.0).step_by(1.0).suffix("%")).changed() {
                        PHOTON_EXT.with(|cell| cell.borrow_mut().dereverb_gain = dereverb_pct / 100.0);
                        act = TabAct::MixChanged;
                    }
                    ui.separator();
                    let mut tag = PHOTON_EXT.with(|cell| cell.borrow().print_name.clone());
                    ui.label(RichText::new("Speaker print (Q8_0):").size(11.0).color(theme::GREY));
                    if ui.add(egui::TextEdit::singleline(&mut tag).desired_width(96.0)).changed() {
                        PHOTON_EXT.with(|cell| cell.borrow_mut().print_name = tag.clone());
                    }
                    let has_loaded_vocals = st.loaded.as_ref().is_some_and(|l| !l.pcm[2].is_empty());
                    if ui.add_enabled(has_loaded_vocals && !tag.trim().is_empty(), egui::Button::new(RichText::new("Save print").size(10.5)).corner_radius(5.0)).clicked() {
                        if let Some(ld) = &st.loaded {
                            let sample_slice: Vec<f32> = ld.pcm[2].iter().copied().take(64).collect();
                            match combine_io::stems_runtime::StemChunkCache::open(&crate_stem_cache_path())
                                .and_then(|c| c.put_print(tag.trim(), combine_engine::stems::StemAlgorithm::VoiceSeparator, &sample_slice))
                            {
                                Ok(()) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(format!("Saved Q8_0 print '{}'", tag.trim()))),
                                Err(e) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(e)),
                            }
                        }
                    }
                    if ui.add_enabled(!tag.trim().is_empty(), egui::Button::new(RichText::new("Load print").size(10.5)).corner_radius(5.0)).clicked() {
                        match combine_io::stems_runtime::StemChunkCache::open(&crate_stem_cache_path())
                            .and_then(|c| c.get_print(tag.trim()))
                        {
                            Ok(Some(vec)) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(format!("Loaded Q8_0 print '{}' ({} dims)", tag.trim(), vec.len()))),
                            Ok(None) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(format!("No print '{}' in cache", tag.trim()))),
                            Err(e) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(e)),
                        }
                    }
                    if let Some(note) = PHOTON_EXT.with(|cell| cell.borrow().print_note.clone()) {
                        ui.label(RichText::new(note).size(10.5).color(theme::TEXT_2));
                    }
                });
            });

        ui.add_space(6.0);
        let cards: [(&str, Color32, &str, [&str; 3]); 5] = [
            ("Clean up", GREEN, "Pick a stem, then isolate or solo it", ["Solo selected", "Mute selected", "Reset mixer"]),
            ("Rebuild", theme::ACCENT_LINE, "Separate again from the source file", ["Re-separate track", "Reload from store", "Check engine"]),
            ("Vocal", AMBER, "Focus on the vocals stem", ["Solo vocals", "Mute vocals", "Reset vocals"]),
            ("Check", COLOURS[3], "See and hear the result", ["Spectral view", "A/B with original", "Sum check"]),
            ("Versions", theme::GREY, if has_entry { "Stems stored in local cache" } else { "No cached stems yet" }, ["Open store folder", "Export stems (WAV)", "Remove stems"]),
        ];
        ui.columns(5, |cols| {
            for (i, (title, col, desc, items)) in cards.iter().enumerate() {
                let ui = &mut cols[i];
                egui::Frame::new()
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(*title).size(12.0).strong().color(*col));
                        ui.label(RichText::new(*desc).size(10.0).color(theme::GREY));
                        ui.add_space(4.0);
                        if i == 0 {
                            ui.horizontal_wrapped(|ui| {
                                for (k, n) in NAMES.iter().enumerate() {
                                    let on = st.selected_stem == k;
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(*n).size(10.0).color(if on { theme::TEXT } else { theme::TEXT_2 }))
                                                .stroke(egui::Stroke::new(1.0, if on { COLOURS[k] } else { theme::LINE2 }))
                                                .corner_radius(5.0),
                                        )
                                        .clicked()
                                    {
                                        st.selected_stem = k;
                                    }
                                }
                            });
                        }
                        for it in items {
                            let red = *it == "Remove stems";
                            let enabled = match *it {
                                "Re-separate track" => ready && has_song && !running,
                                "Check engine" => true,
                                "Open store folder" => mashup::stems_store().exists(),
                                "Spectral view" => has_song,
                                _ => has_entry,
                            };
                            let b = egui::Button::new(
                                RichText::new(*it)
                                    .size(11.0)
                                    .color(if !enabled { theme::GREY } else if red { COLOURS[0] } else { theme::TEXT }),
                            )
                            .corner_radius(5.0);
                            if ui.add_enabled(enabled, b).clicked() {
                                match *it {
                                    "Solo selected" => {
                                        let k = st.selected_stem;
                                        st.soloed = if st.soloed == Some(k) { None } else { Some(k) };
                                        st.view_on = true;
                                        start_load_stems(st, ctx);
                                        act = TabAct::MixChanged;
                                    }
                                    "Mute selected" => {
                                        let k = st.selected_stem;
                                        st.muted[k] = !st.muted[k];
                                        st.view_on = true;
                                        start_load_stems(st, ctx);
                                        act = TabAct::MixChanged;
                                    }
                                    "Reset mixer" => {
                                        st.muted = [false; 4];
                                        st.soloed = None;
                                        st.dials = [[0, 100, 0, 80]; 4];
                                        st.status = Some("Stem mixer reset to default levels.".into());
                                        act = TabAct::MixChanged;
                                    }
                                    "Re-separate track" => {
                                        st.loaded = None;
                                        start_separation_smart(st, ctx);
                                    }
                                    "Reload from store" => {
                                        st.loaded = None;
                                        st.entry = st
                                            .song_path
                                            .as_deref()
                                            .and_then(|p| mashup::stems_entry(&mashup::stems_store(), Path::new(p)));
                                        start_load_stems(st, ctx);
                                    }
                                    "Check engine" => {
                                        st.engine = detect_engine();
                                        refresh_photon_backend();
                                        st.status = Some(runtime_summary(&st.engine));
                                    }
                                    "Solo vocals" => {
                                        st.soloed = if st.soloed == Some(2) { None } else { Some(2) };
                                        st.view_on = true;
                                        start_load_stems(st, ctx);
                                        act = TabAct::MixChanged;
                                    }
                                    "Mute vocals" => {
                                        st.muted[2] = !st.muted[2];
                                        st.view_on = true;
                                        start_load_stems(st, ctx);
                                        act = TabAct::MixChanged;
                                    }
                                    "Reset vocals" => {
                                        st.muted[2] = false;
                                        if st.soloed == Some(2) {
                                            st.soloed = None;
                                        }
                                        st.dials[2] = [0, 100, 0, 80];
                                        act = TabAct::MixChanged;
                                    }
                                    "Spectral view" => {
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
                                            let frames = ld.pcm.iter().map(|v| v.len() / 2).min().unwrap_or(0);
                                            let mut peak = 0.0f32;
                                            for idx in 0..frames * 2 {
                                                let sum = ld.pcm[0][idx] + ld.pcm[1][idx] + ld.pcm[2][idx] + ld.pcm[3][idx];
                                                peak = peak.max(sum.abs());
                                            }
                                            st.status = Some(format!("Sum check: 4 stems loaded ({} s @ {} Hz), summed peak {:.2} FS.", frames / ld.sr.max(1) as usize, ld.sr, peak));
                                        } else {
                                            start_load_stems(st, ctx);
                                            st.status = Some("Loading stems for sum check\u{2026}".into());
                                        }
                                    }
                                    "Open store folder" => {
                                        let _ = std::process::Command::new("explorer").arg(mashup::stems_store()).spawn();
                                    }
                                    "Export stems (WAV)" => {
                                        if let (Some(ld), Some(lib)) = (st.loaded.as_ref(), lib_dir) {
                                            let safe: String = song_title.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
                                            let folder_name = if safe.trim().is_empty() { "track".to_string() } else { safe.trim().to_string() };
                                            let out_dir = lib.join("Stems").join(folder_name);
                                            match std::fs::create_dir_all(&out_dir) {
                                                Ok(()) => {
                                                    let mut err = None;
                                                    for k in 0..4 {
                                                        let dest = out_dir.join(format!("{}.wav", NAMES[k].to_lowercase()));
                                                        let bytes = crate::audio_edit::wav_bytes(&ld.pcm[k], ld.sr, 16);
                                                        if let Err(e) = std::fs::write(&dest, bytes) {
                                                            err = Some(e.to_string());
                                                            break;
                                                        }
                                                    }
                                                    st.status = Some(match err {
                                                        None => format!("Exported 4 stem WAVs to {}", out_dir.display()),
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
                        }
                    });
            }
        });
        if let Some(msg) = &st.status {
            ui.add_space(6.0);
            ui.label(RichText::new(msg).size(11.5).color(theme::TEXT_2));
        }
    });
    act
}

fn tab_fixture(ui: &mut egui::Ui) {
    let cards: [(&str, Color32, &str, [&str; 3]); 5] = [
        ("Clean up", GREEN, "Pick a stem, then remove what leaked into it", ["De-bleed", "De-reverb", "De-noise"]),
        ("Rebuild", theme::ACCENT_LINE, "Separate again, or split finer", ["Re-separate selection", "Finer split\u{2026}", "Move sound to stem\u{2026}"]),
        ("Vocal", AMBER, "Works on the vocals stem", ["Pitch / key \u{00B1}", "Tune to 8A", "Cut phrase"]),
        ("Check", COLOURS[3], "See and hear the result", ["Spectral view", "A/B with original", "Sum check"]),
        ("Versions", theme::GREY, "Version 2 \u{00B7} cleaned (1 earlier)", ["Earlier versions\u{2026}", "Export stems", "Remove stems"]),
    ];
    ui.add_enabled_ui(false, |ui| {
        ui.columns(5, |cols| {
            for (i, (title, col, desc, items)) in cards.iter().enumerate() {
                let ui = &mut cols[i];
                egui::Frame::new()
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(*title).size(12.0).strong().color(*col));
                        ui.label(RichText::new(*desc).size(10.0).color(theme::GREY));
                        ui.add_space(4.0);
                        if i == 0 {
                            ui.horizontal_wrapped(|ui| {
                                for (k, n) in NAMES.iter().enumerate() {
                                    let on = k == 2;
                                    ui.add(egui::Button::new(RichText::new(*n).size(10.0)).stroke(egui::Stroke::new(1.0, if on { COLOURS[k] } else { theme::LINE2 })).corner_radius(5.0));
                                }
                            });
                        }
                        for it in items {
                            let red = *it == "Remove stems";
                            ui.add(egui::Button::new(RichText::new(*it).size(11.0).color(if red { COLOURS[0] } else { theme::TEXT_2 })).corner_radius(5.0));
                        }
                    });
            }
        });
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
        s.loaded = Some(LoadedStems {
            sr: 44100,
            pcm: [
                vec![0.4, 0.4],
                vec![0.2, 0.2],
                vec![0.8, 0.8],
                vec![0.1, 0.1],
            ],
            env: Default::default(),
            share: [0.25; 4],
            meta_line: "test".into(),
        });
        assert!(s.is_audible(0) && s.is_audible(2));
        s.muted[0] = true;
        assert!(!s.is_audible(0));
        s.soloed = Some(2);
        assert!(!s.is_audible(1) && s.is_audible(2));
    }

    #[test]
    fn signed_dereverb_mix_adjusts_vocal_and_reverb_balance() {
        let mut s = StemsState::new([2; 16], None);
        s.loaded = Some(LoadedStems {
            sr: 44100,
            pcm: [
                vec![0.0, 0.0],
                vec![0.0, 0.0],
                vec![0.5, 0.5],
                vec![0.4, 0.4],
            ],
            env: Default::default(),
            share: [0.25; 4],
            meta_line: "test".into(),
        });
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
        s.loaded = Some(LoadedStems {
            sr,
            pcm: [low, zeros.clone(), zeros.clone(), zeros],
            env: Default::default(),
            share: [0.25; 4],
            meta_line: "test".into(),
        });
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
}
