//! The Mashup page (Mashup board v57, model A: lanes timeline with the Select / Split / Volume tool strip). Tracks come from the Library; their four stems come
//! from Harvesta's stems store (read only) or are made by Harvesta's own separation (started as its child process, the store is Harvesta's data). Playback goes
//! through the same output player as pre-listen. Render mixes down to a new 16-bit WAV in Crate's folder and adds it to the Library; the sources are never touched.
use super::{CrateApp, Page};
use crate::mashup::{self, Clip, MTrack, Project, Stem, TrackAudio};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

const LEFT_W: f32 = 210.0;
const LANE_H: f32 = 64.0;
const GROUP_H: f32 = 34.0;
const MASHUP_PRE_UID: [u8; 16] = *b"CRATE_MASHUP_PRE";
const TRACK_COLOURS: [Color32; 4] = [Color32::from_rgb(0x4C, 0x9A, 0xFF), Color32::from_rgb(0xE5, 0x8B, 0xD1), Color32::from_rgb(0xE3, 0xC0, 0x6A), Color32::from_rgb(0x5C, 0xC9, 0x8A)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Split,
    Volume,
}

enum Drag {
    /// moving a block: the clip, where it started on the timeline, and the bar under the pointer when the drag began
    Move(usize, f64, f64),
    /// the left edge: the clip's start state
    Left(usize, Clip),
    Right(usize, Clip),
    /// a volume point of a clip
    Point(usize, usize),
    /// Shift+drag loop range on ruler starting at bar
    LoopRange(f64),
    /// Dragging left (true) or right (false) bracket of loop_bars on ruler
    LoopEdge(bool),
}

type Slot = Arc<Mutex<Option<Result<TrackAudio, String>>>>;

struct Loading {
    track: usize,
    slot: Slot,
}

/// A stem separation job running for a track.
struct StemJob {
    track: usize,
    state: Arc<Mutex<(f32, Option<Result<(), String>>)>>,
    /// Keeps the spawned DECKS child handle owned for the job lifetime.
    _child: Option<std::process::Child>,
}

struct MixJob {
    rx: Receiver<Result<Vec<f32>, String>>,
    seek_s: f64,
    pair: bool,
}

struct RenderJob {
    rx: Receiver<Result<mashup::Rendered, String>>,
    progress: Arc<Mutex<(f32, String)>>,
    title: String,
}

enum PendingAction {
    SelectInLibrary([u8; 16]),
    PrepareInCrate { uid: [u8; 16], path: Option<String> },
}

struct Rendered {
    title: String,
    uid: Option<[u8; 16]>,
    path: Option<PathBuf>,
    error: Option<String>,
}

struct Picker {
    text: String,
    asked: Option<String>,
    rows: Vec<combine_library::api::Row>,
}

struct ProjPicker {
    items: Vec<(String, PathBuf)>,
    error: Option<String>,
}

struct AssistImportDlg {
    json_text: String,
    parsed: Option<mashup::AssistSmartSetDraft>,
    selected_preset: usize,
    error: Option<String>,
}

impl AssistImportDlg {
    fn new() -> Self {
        let mut dlg = Self {
            json_text: String::new(),
            parsed: None,
            selected_preset: 0,
            error: None,
        };
        for name in ["combine-assist-accepted.json", "combine-assist-drafts.json"] {
            let p = std::env::temp_dir().join(name);
            if let Ok(raw) = std::fs::read_to_string(&p) {
                if let Ok(parsed) = mashup::parse_assist_smart_set_json(&raw) {
                    dlg.json_text = raw;
                    dlg.parsed = Some(parsed);
                    break;
                }
            }
        }
        dlg
    }

    fn parse_now(&mut self) {
        match mashup::parse_assist_smart_set_json(&self.json_text) {
            Ok(d) => {
                self.selected_preset = 0;
                self.parsed = Some(d);
                self.error = None;
            }
            Err(e) => {
                self.parsed = None;
                self.error = Some(e);
            }
        }
    }
}

pub struct Mashup {
    /// how far the lanes are scrolled up (the wheel over them; CRATE_SHOT_MASHUP_LANES=<px> for a test render)
    lane_scroll: f32,
    p: Project,
    audio: Vec<Option<TrackAudio>>,
    loading: Vec<Loading>,
    jobs: Vec<StemJob>,
    tool: Tool,
    sel: Option<usize>,
    drag: Option<Drag>,
    dirty: bool,
    status: Option<String>,
    panel_open: bool,
    picker: Option<Picker>,
    proj_picker: Option<ProjPicker>,
    assist_import: Option<AssistImportDlg>,
    rendered: Option<Rendered>,
    /// the stems of a track are not there and cannot be made (no Harvesta found, or no models)
    no_stems: Vec<usize>,
    /// the project's tempo as typed
    tempo_text: String,
    last_pos_bar: f64,
    /// Timeline playback loop toggle & optional bar range `(start_bar, end_bar)`
    looping: bool,
    loop_bars: Option<(f64, f64)>,
    /// Track indices whose stem lanes are collapsed
    collapsed: BTreeSet<usize>,
    /// Background mixdown & render jobs
    mix_job: Option<MixJob>,
    render_job: Option<RenderJob>,
    last_mix_pair: bool,
    pending: Option<PendingAction>,
    undo: Vec<Project>,
    redo: Vec<Project>,
    drag_undo_saved: bool,
}

thread_local! {
    static STATE: RefCell<Option<Mashup>> = const { RefCell::new(None) };
}

/// Returns `(title, uid, bpm, key)` of the first track in the active Mashup project (if any), for Library inspector compatibility badges.
pub(super) fn active_seed() -> Option<(String, [u8; 16], f64, String)> {
    STATE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|m| m.p.tracks.first())
            .map(|t| (t.title.clone(), t.uid, t.bpm, t.key.clone()))
    })
}

/// Shared color-coded compatibility badge pill (`Match`/`Clean` green, `Caution` amber, `Clash` red).
pub(super) fn compat_badge_ui(ui: &mut egui::Ui, compat: &mashup::StemCompatibility, prefix: Option<&str>) {
    let (fill, stroke, text_col) = match compat.severity {
        mashup::ClashSeverity::Clean => (theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT),
        mashup::ClashSeverity::Caution => (theme::WARN_FILL, theme::WARN_LINE, theme::WARN_TEXT),
        mashup::ClashSeverity::Clash => (theme::DANGER_FILL, theme::DANGER_LINE, Color32::from_rgb(0xF2, 0x8B, 0x82)),
    };
    let label = match prefix {
        Some(p) => format!("{} \u{00B7} {p}", compat.badge),
        None if compat.severity == mashup::ClashSeverity::Clean => format!("{}% {}", compat.score, compat.severity.mashup_label()),
        None => compat.badge.clone(),
    };
    let hover = if prefix.is_some() {
        format!("{label}\n{}", compat.detail)
    } else {
        compat.detail.clone()
    };
    // Keep the badge within remaining row width so long partner titles never widen a fixed right panel.
    let max_inner = (ui.available_width() - 18.0).max(24.0);
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(11.0)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_max_width(max_inner);
            ui.add(egui::Label::new(RichText::new(label).size(11.0).color(text_col)).truncate())
                .on_hover_text(hover);
        });
}

impl Mashup {
    fn push_undo(&mut self) {
        if self.undo.len() >= 50 {
            self.undo.remove(0);
        }
        self.undo.push(self.p.clone());
        self.redo.clear();
    }

    fn undo_step(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(self.p.clone());
        self.p = prev;
        if let Some(ci) = self.sel {
            if ci >= self.p.clips.len() {
                self.sel = None;
            }
        }
        self.tempo_text = format!("{:.2} BPM", self.p.tempo);
        self.dirty = true;
        true
    }

    fn redo_step(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(self.p.clone());
        self.p = next;
        if let Some(ci) = self.sel {
            if ci >= self.p.clips.len() {
                self.sel = None;
            }
        }
        self.tempo_text = format!("{:.2} BPM", self.p.tempo);
        self.dirty = true;
        true
    }

    fn new() -> Mashup {
        Mashup {
            lane_scroll: std::env::var("CRATE_SHOT_MASHUP_LANES").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0),
            p: Project::new(),
            audio: Vec::new(),
            loading: Vec::new(),
            jobs: Vec::new(),
            tool: Tool::Volume,
            sel: None,
            drag: None,
            dirty: true,
            status: None,
            panel_open: true,
            picker: None,
            proj_picker: None,
            assist_import: None,
            rendered: None,
            no_stems: Vec::new(),
            tempo_text: String::new(),
            last_pos_bar: 0.0,
            looping: false,
            loop_bars: None,
            collapsed: BTreeSet::new(),
            mix_job: None,
            render_job: None,
            last_mix_pair: false,
            pending: None,
            undo: Vec::new(),
            redo: Vec::new(),
            drag_undo_saved: false,
        }
    }

    /// A test render: the board's two tracks with synthetic stems (no files), so the page can be seen without Harvesta's stems.
    fn sample() -> Mashup {
        let mut m = Mashup::new();
        let mk = |t: &str, bpm: f64, key: &str, n: u8| MTrack { uid: [n; 16], title: t.into(), path: String::new(), bpm, key: key.into(), first_beat: 0.0 };
        m.p.add_track(mk("Sample track 03", 124.0, "8A", 3));
        m.p.add_track(mk("Sample track 12", 123.0, "8A", 12));
        m.p.name = "Untitled mashup".into();
        let cl = |track: usize, stem: Stem, src: f64, pos: f64, len: f64, label: &str, loops: u32, copy: bool| Clip { track, stem, src_bar: src, len, pos, loops, copy, label: label.into(), level_db: 0.0, points: Vec::new(), pitch_st: 0.0, formant_preserve: false, rate_override: None };
        m.p.clips = vec![
            cl(0, Stem::Vocals, 0.0, 16.0, 12.0, "verse 1", 1, false),
            cl(0, Stem::Vocals, 0.0, 40.0, 12.0, "copy", 1, true),
            cl(0, Stem::Drums, 0.0, 0.0, 8.0, "intro", 2, false),
            cl(0, Stem::Drums, 8.0, 8.0, 11.5, "", 1, false),
            cl(0, Stem::Drums, 19.8, 19.8, 12.2, "", 1, false),
            cl(0, Stem::Drums, 36.0, 36.0, 28.0, "", 1, false),
            cl(0, Stem::Bass, 8.0, 8.0, 24.0, "", 1, false),
            cl(0, Stem::Bass, 36.0, 36.0, 20.0, "", 1, false),
            cl(0, Stem::Other, 0.0, 0.0, 32.0, "", 1, false),
            cl(1, Stem::Vocals, 32.0, 32.0, 32.0, "chorus", 1, false),
            cl(1, Stem::Drums, 0.0, 0.0, 64.0, "", 1, false),
            cl(1, Stem::Bass, 36.0, 36.0, 28.0, "", 1, false),
            cl(1, Stem::Other, 24.0, 24.0, 8.0, "", 1, false),
            cl(1, Stem::Other, 48.0, 48.0, 16.0, "hook", 4, false),
        ];
        m.p.clips[9].points = vec![(0.0, 0.0), (0.125, 0.0), (0.25, -9.0), (0.625, -9.0), (0.75, 0.0), (1.0, 0.0)];
        // MSH-046: the board's selected clip reads Level -3 dB; the 0 / -9 on the curve are its own axis ticks
        m.p.clips[9].level_db = -3.0;
        m.p.soloed.push((1, Stem::Vocals));
        m.p.muted.push((1, Stem::Drums));
        m.sel = Some(9);
        // synthetic stems: a pulse train per stem at its track's tempo, so the lanes have a shape
        let bar = mashup::bar_seconds(m.p.tempo);
        for (ti, t) in m.p.tracks.iter().enumerate() {
            let secs = bar * 66.0;
            let n = (secs * mashup::SR as f64) as usize;
            let mut stems: [Vec<f32>; 4] = Default::default();
            for (si, s) in stems.iter_mut().enumerate() {
                *s = (0..n).flat_map(|i| {
                    let beat = i as f64 / mashup::SR as f64 / (60.0 / t.bpm);
                    let ph = beat.fract();
                    let v = ((1.0 - ph * (2.0 + si as f64)).max(0.0) * (0.5 + 0.4 * ((beat / 16.0 + ti as f64 + si as f64).sin()))) as f32 * 0.5;
                    [v, v]
                }).collect();
            }
            let a = mashup::retime_track(t, &m.p, stems, mashup::SR);
            m.audio.push(Some(a));
        }
        m.tempo_text = format!("{:.2} BPM", m.p.tempo);
        m.last_pos_bar = 21.0;
        // test render only: CRATE_SHOT_MASHUP_TOOL = select | split | volume; CRATE_SHOT_MASHUP_RENDERED = 1 shows the card that follows a render
        match std::env::var("CRATE_SHOT_MASHUP_TOOL").as_deref() {
            Ok("select") => m.tool = Tool::Select,
            Ok("split") => m.tool = Tool::Split,
            _ => {}
        }
        // test render only (MSH-019/022/026): CRATE_SHOT_MASHUP_AFTER = move | trim | split | point_add | point_remove does that action on the selected block
        // (the sample's 10th: track 2 vocals) through the same model functions the drags and clicks call, so the page shows the state after it
        if let Ok(a) = std::env::var("CRATE_SHOT_MASHUP_AFTER") {
            let orig = m.p.clips[9].clone();
            match a.as_str() {
                "move" => { m.p.move_clip(9, orig.pos + 8.0); }
                "trim" => { m.p.trim_right(9, &orig, orig.pos + 20.0); m.p.trim_left(9, &orig, orig.pos + 4.0); }
                "split" => { m.p.split(9, orig.pos + 16.0); }
                "point_add" => { m.p.add_point(9, 0.9, -6.0); }
                "point_remove" => { m.p.remove_point(9, 2); }
                _ => {}
            }
            m.dirty = false;
        }
        if std::env::var_os("CRATE_SHOT_MASHUP_RENDERED").is_some() {
            m.rendered = Some(Rendered { title: mashup::render_title(&m.p), uid: Some([9; 16]), path: None, error: None });
        }
        m
    }
}

/// Test render only (MSH-058): renders the sample project into the library through the same function the Render button calls, then opens the Library
/// so the new "(Mashup)" track shows in the list like any other (CRATE_SHOT_MASHUP_LIBRARY=1).
pub(super) fn shot_render_into_library(app: &mut CrateApp) {
    let m = Mashup::sample();
    if let Ok(l) = &app.library {
        let _ = mashup::render_into_library(&l.handle, &app.dir, &m.p, &m.audio);
    }
    app.page = super::Page::Library;
    app.library_reload();
}

pub(super) fn decks_exe() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("CRATE_DECKS_EXE").or_else(|| std::env::var_os("CRATE_HARVESTA_EXE")) {
        return Some(p.into());
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = std::path::PathBuf::from(&local)
            .join("Combine")
            .join("bin")
            .join("decks")
            .join("decks.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    let mut found: Vec<std::path::PathBuf> = Vec::new();
    let local_progs = std::env::var_os("LOCALAPPDATA").map(|l| std::path::PathBuf::from(l).join("Programs"));
    let dirs = [
        Some(std::path::PathBuf::from(r"C:\DECKS")),
        local_progs.as_ref().map(|lp| lp.join("DECKS")),
        Some(std::path::PathBuf::from(r"C:\Harvesta-portable")),
        local_progs.as_ref().map(|lp| lp.join("Harvesta")),
    ];
    for dir in dirs.into_iter().flatten() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            found.extend(rd.flatten().map(|e| e.path()).filter(|p| {
                p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    && p.file_name().is_some_and(|n| {
                        let lo = n.to_string_lossy().to_lowercase();
                        lo.starts_with("decks") || lo.starts_with("harvesta")
                    })
            }));
        }
    }
    found.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    found.pop()
}

fn models_dir() -> std::path::PathBuf {
    std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("Harvesta").join("models")).unwrap_or_default()
}

/// Whether stem separation can run on this computer via authorized Photon or Harvesta/DECKS ONNX.
fn can_make_stems() -> bool {
    let det = combine_io::stems_runtime::detect_backends(None, None);
    if det.preferred_backend().is_some() {
        return true;
    }
    decks_exe().is_some() && ["onnxruntime.dll", "htdemucs.onnx"].iter().all(|f| models_dir().join(f).exists())
}

/// Start stem separation for one song using Photon (preferred when installed) or DECKS/Harvesta `--separate`.
fn start_stem_job(track: usize, song: &str) -> Result<StemJob, String> {
    if let Some(install) = combine_io::stems_runtime::detect_backends(None, None)
        .photon
        .filter(|p| p.has_models())
    {
        let song_path = std::path::PathBuf::from(song);
        let key = mashup::content_key(&song_path)
            .ok_or_else(|| format!("Could not fingerprint '{}'", song_path.display()))?;
        let dest_dir = mashup::stems_store().join(format!("{key}-standard"));
        let cache_db = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .map(|l| l.join("Combine").join("Crate").join("stem_cache.sqlite3"))
            .unwrap_or_else(|| mashup::stems_store().join("stem_cache.sqlite3"));

        let state = Arc::new(Mutex::new((0.0f32, None)));
        let st = state.clone();
        std::thread::spawn(move || {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let res = (|| -> Result<(), String> {
                let decoded = crate::prelisten::decode(&song_path)?;
                combine_io::stems_runtime::separate_to_four_stem_flac_store(
                    &install,
                    &cache_db,
                    &dest_dir,
                    &key,
                    combine_engine::stems::StemAlgorithm::Music4Stems,
                    &decoded.data,
                    decoded.sr,
                    0,
                    &cancel,
                    |p| {
                        let frac = if p.total_chunks > 0 {
                            (p.completed_chunks as f32 + p.chunk_fraction as f32) / (p.total_chunks as f32)
                        } else {
                            0.0
                        };
                        if let Ok(mut g) = st.lock() {
                            g.0 = frac.clamp(0.0, 0.99);
                        }
                    },
                )
            })();
            if let Ok(mut g) = st.lock() {
                if res.is_ok() {
                    g.0 = 1.0;
                }
                g.1 = Some(res);
            }
        });
        return Ok(StemJob { track, state, _child: None });
    }

    let exe = decks_exe().ok_or("DECKS was not found on this computer")?;
    let store = mashup::stems_store();
    let _ = std::fs::create_dir_all(&store);
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--separate", song, "standard"]).arg(models_dir()).arg(&store).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000); // no window, below normal priority
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let out = child.stdout.take().ok_or("no output from DECKS")?;
    let err_pipe = child.stderr.take();
    let stderr_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let stderr_bg = Arc::clone(&stderr_lines);
    let err_handle = err_pipe.map(|err| {
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                let t = line.trim();
                if !t.is_empty() {
                    if let Ok(mut b) = stderr_bg.lock() {
                        if b.len() >= 20 {
                            b.remove(0);
                        }
                        b.push(t.to_string());
                    }
                }
            }
        })
    });
    let state = Arc::new(Mutex::new((0.0f32, None)));
    let st = state.clone();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = line.strip_prefix("progress ") {
                g.0 = v.trim().parse().unwrap_or(g.0);
            } else if line.starts_with("done ") {
                g.1 = Some(Ok(()));
            } else if let Some(e) = line.strip_prefix("error ") {
                g.1 = Some(Err(e.to_string()));
            } else if line == "cancelled" {
                g.1 = Some(Err("stopped".into()));
            }
        }
        if let Some(h) = err_handle {
            let _ = h.join();
        }
        let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
        if g.1.is_none() {
            let tail = stderr_lines.lock().ok().and_then(|b| b.last().cloned()).filter(|s| !s.is_empty());
            g.1 = Some(Err(match tail {
                Some(detail) => format!("DECKS failed: {detail}"),
                None => "DECKS stopped before the stems were made".into(),
            }));
        }
    });
    Ok(StemJob { track, state, _child: Some(child) })
}

/// Load a track's stems from the store and retime them to the project, on a thread.
fn start_load(track: usize, t: MTrack, proj: Project) -> Loading {
    let slot: Slot = Arc::new(Mutex::new(None));
    let s2 = slot.clone();
    std::thread::spawn(move || {
        let r = (|| {
            let entry = mashup::stems_entry(&mashup::stems_store(), std::path::Path::new(&t.path)).ok_or_else(|| "no stems".to_string())?;
            let (parts, sr) = mashup::load_stems(&entry)?;
            Ok(mashup::retime_track(&t, &proj, parts, sr))
        })();
        *s2.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    });
    Loading { track, slot }
}

fn bars_text(a: f64, b: f64) -> String {
    format!("bars {}\u{2013}{}", a.floor() as i64 + 1, b.ceil() as i64)
}

fn db_text(db: f64) -> String {
    if db.abs() < 0.05 {
        "0 dB".to_string()
    } else {
        format!("{:.0} dB", db).replace('-', "-")
    }
}

impl CrateApp {
    /// Open the Mashup page with a track from the Library as its first track (or empty).
    pub(super) fn open_mashup(&mut self, first: Option<combine_library::api::Row>) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.is_none() {
                *s = Some(if std::env::var_os("CRATE_SHOT_MASHUP_SAMPLE").is_some() { Mashup::sample() } else { Mashup::new() });
            }
        });
        self.page = Page::Mashup;
        if let Some(row) = first {
            self.mashup_add_row(&row);
        }
    }

    fn mashup_add_row(&mut self, row: &combine_library::api::Row) {
        self.mashup_add_row_at(row, 0.0);
    }

    pub(super) fn mashup_add_row_at(&mut self, row: &combine_library::api::Row, pos_bar: f64) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let uid = row.uid;
        let grid = h.get_grid(uid).ok().flatten();
        let bpm = grid.as_ref().and_then(|g| g.bpm).or(row.bpm).filter(|b| *b > 0.0).unwrap_or(120.0);
        let first_beat = grid.as_ref().and_then(|g| g.first_ms).map(|m| (m / 1000.0).max(0.0)).unwrap_or(0.0);
        let t = MTrack { uid, title: row.title.clone().unwrap_or_default(), path: row.path.clone().unwrap_or_default(), bpm, key: row.key.clone().unwrap_or_default(), first_beat };
        let secs = row.length_s.unwrap_or(0.0);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(m) = s.as_mut() else { return };
            if m.p.tracks.iter().any(|x| x.uid == uid) {
                return;
            }
            let i = m.p.add_track(t.clone());
            if i == 0 {
                m.tempo_text = format!("{:.2} BPM", m.p.tempo);
            }
            m.p.add_whole_clips(i, secs, pos_bar.round().max(0.0));
            m.audio.push(None);
            m.dirty = true;
            let proj = m.p.clone();
            m.loading.push(start_load(i, t, proj));
        });
    }

    pub(super) fn mashup_ui(&mut self, ui: &mut egui::Ui) {
        let mut m = STATE.with(|s| s.borrow_mut().take()).unwrap_or_else(|| if std::env::var_os("CRATE_SHOT_MASHUP_SAMPLE").is_some() { Mashup::sample() } else { Mashup::new() });
        self.mashup_body(ui, &mut m);
        STATE.with(|s| *s.borrow_mut() = Some(m));
    }

    fn mashup_body(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        if !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                m.undo_step();
            } else if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                m.redo_step();
            }
        }
        // background work: stems loaded, separations finished
        let mut again: Vec<(usize, MTrack)> = Vec::new();
        m.loading.retain_mut(|l| {
            let done = l.slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            match done {
                None => true,
                Some(Ok(a)) => {
                    if l.track < m.audio.len() {
                        m.audio[l.track] = Some(a);
                    }
                    m.dirty = true;
                    false
                }
                Some(Err(e)) => {
                    if e == "no stems" {
                        if let Some(t) = m.p.tracks.get(l.track) {
                            again.push((l.track, t.clone()));
                        }
                    } else {
                        m.status = Some(e);
                    }
                    false
                }
            }
        });
        for (i, t) in again {
            if can_make_stems() && !t.path.is_empty() {
                match start_stem_job(i, &t.path) {
                    Ok(j) => m.jobs.push(j),
                    Err(e) => m.status = Some(e),
                }
            } else if !m.no_stems.contains(&i) {
                m.no_stems.push(i);
            }
        }
        let mut finished: Vec<(usize, Result<(), String>)> = Vec::new();
        for j in &m.jobs {
            if let Some(r) = j.state.lock().unwrap_or_else(|e| e.into_inner()).1.clone() {
                finished.push((j.track, r));
            }
        }
        for (i, r) in finished {
            m.jobs.retain(|j| j.track != i);
            match r {
                Ok(()) => {
                    if let Some(t) = m.p.tracks.get(i).cloned() {
                        let proj = m.p.clone();
                        m.loading.push(start_load(i, t, proj));
                    }
                }
                Err(e) => m.status = Some(format!("Stems could not be made: {e}")),
            }
        }
        if !m.loading.is_empty() || !m.jobs.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        // poll background preview mix job
        if let Some(job) = m.mix_job.take() {
            match job.rx.try_recv() {
                Ok(Ok(data)) => {
                    if data.is_empty() {
                        m.status = Some("Nothing to play yet: the blocks have no stems loaded.".into());
                    } else {
                        let title = if m.p.name.trim().is_empty() { "Mashup preview".to_string() } else { m.p.name.clone() };
                        self.pre.play_decoded(MASHUP_PRE_UID, title, crate::prelisten::Decoded { sr: mashup::SR, truncated: false, data });
                        self.sync_mashup_loop(m);
                        self.pre.seek_or_queue(job.seek_s);
                        m.dirty = false;
                        m.last_mix_pair = job.pair;
                        m.status = None;
                    }
                }
                Ok(Err(e)) => {
                    m.status = Some(e);
                }
                Err(TryRecvError::Empty) => {
                    m.mix_job = Some(job);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                }
                Err(TryRecvError::Disconnected) => {
                    m.status = Some("Mix worker stopped unexpectedly.".into());
                }
            }
        }
        // poll background render-into-library job
        if let Some(job) = m.render_job.take() {
            match job.rx.try_recv() {
                Ok(Ok(res)) => {
                    m.rendered = Some(Rendered {
                        title: res.title,
                        uid: Some(res.uid),
                        path: Some(res.path),
                        error: None,
                    });
                    m.status = Some("Rendered mashup added to Library.".into());
                    crate::related::forget();
                    self.library_reload();
                }
                Ok(Err(e)) => {
                    m.rendered = Some(Rendered {
                        title: job.title,
                        uid: None,
                        path: None,
                        error: Some(e),
                    });
                }
                Err(TryRecvError::Empty) => {
                    m.render_job = Some(job);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                }
                Err(TryRecvError::Disconnected) => {
                    m.rendered = Some(Rendered {
                        title: job.title,
                        uid: None,
                        path: None,
                        error: Some("Render worker stopped unexpectedly.".into()),
                    });
                }
            }
        }
        // the playhead follows the shared pre-listen player when playing the mashup
        let is_mashup_pre = self.pre.uid == Some(MASHUP_PRE_UID);
        let playing = is_mashup_pre && self.pre.playing();
        if is_mashup_pre {
            if let Some(pos_s) = self.pre.position() {
                m.last_pos_bar = pos_s / mashup::bar_seconds(m.p.tempo);
            }
        }
        if playing || (is_mashup_pre && self.pre.loading()) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }

        // the board's right panel runs the full height beside the title bar and the strips
        let page = ui.max_rect();
        let panel_w = if m.panel_open { 340.0 } else { 40.0 };
        let left = Rect::from_min_max(page.min, pos2(page.right() - panel_w, page.bottom()));
        let side = Rect::from_min_max(pos2(page.right() - panel_w, page.top()), page.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0; // the board stacks its strips with no gap
            self.mashup_header(ui, m);
            ui.add_space(17.0); // measured against the board: the strips start at y104
            self.mashup_project_strip(ui, m);
            self.mashup_tracks_row(ui, m);
            self.mashup_tool_strip(ui, m);
            let y_tl = ui.cursor().top();
            let main = Rect::from_min_max(pos2(left.left(), y_tl), left.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
                self.mashup_timeline(ui, m);
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
            self.mashup_panel(ui, m, side);
        });
        self.mashup_picker(ui.ctx(), m);
        self.mashup_project_picker(ui.ctx(), m);
        self.mashup_assist_import_dialog(ui.ctx(), m);
        if let Some(act) = m.pending.take() {
            match act {
                PendingAction::SelectInLibrary(uid) => {
                    self.library_reload();
                    self.sel_row = Some(uid);
                    self.picked = std::iter::once(uid).collect();
                    self.page = Page::Library;
                }
                PendingAction::PrepareInCrate { uid, path } => {
                    self.library_reload();
                    self.sel_row = Some(uid);
                    self.picked = std::iter::once(uid).collect();
                    self.editor = Some(uid);
                    self.editor_tab = super::editor_page::Tab::Stems;
                    self.page = Page::Library;
                    if let Some(p) = path {
                        let need_sep = mashup::stems_entry(&mashup::stems_store(), std::path::Path::new(&p)).is_none();
                        if need_sep && can_make_stems() {
                            self.mashup_prepare_rendered(Some(p));
                        }
                    }
                }
            }
        }
    }

    fn mashup_header(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let t = ui.painter().layout_no_wrap("Mashup".into(), egui::FontId::proportional(20.0), theme::TEXT);
        let tw = t.size().x;
        ui.painter().galley(pos2(head.left() + 24.0, head.center().y - t.size().y / 2.0), t, theme::TEXT);
        let sub = "Layer tracks and their stems on lanes, trim, split, loop and shape the volume of each block, then render a new track";
        let by = head.top() + 16.0;
        let back = Rect::from_min_size(pos2(head.right() - 24.0 - 119.0, by), vec2(119.0, 32.0));
        let render = Rect::from_min_size(pos2(back.left() - 8.0 - 70.0, by), vec2(70.0, 32.0));
        let save = Rect::from_min_size(pos2(render.left() - 8.0 - 109.0, by), vec2(109.0, 32.0));
        let pair = Rect::from_min_size(pos2(save.left() - 8.0 - 79.0, by), vec2(79.0, 32.0));
        let room = pair.left() - 12.0 - (head.left() + 24.0 + tw + 14.0);
        let g = ui.painter().layout(sub.into(), egui::FontId::proportional(12.0), theme::GREY, room.max(80.0));
        ui.painter().galley(pos2(head.left() + 24.0 + tw + 14.0, head.center().y - g.size().y / 2.0), g, theme::GREY);
        let have = m.audio.iter().any(|a| a.is_some());
        let mix_busy = m.mix_job.is_some();
        let render_busy = m.render_job.is_some();
        if super::gigs_page::btn(ui, pair, "Play pair", false, have && !mix_busy) {
            self.mashup_play(ui.ctx(), m, true);
        }
        if super::gigs_page::btn(ui, save, "Save mashup", false, true) {
            match mashup::save(&self.dir, &m.p) {
                Ok(p) => m.status = Some(format!("Saved to {}", p.display())),
                Err(e) => m.status = Some(format!("Could not save: {e}")),
            }
        }
        if super::gigs_page::btn(ui, render, if render_busy { "Rendering\u{2026}" } else { "Render" }, true, have && !render_busy) {
            self.mashup_render(ui.ctx(), m);
        }
        if super::gigs_page::btn(ui, back, "Back to Library", false, true) {
            if self.pre.uid == Some(MASHUP_PRE_UID) {
                self.pre.stop();
            }
            self.page = Page::Library;
        }
        if let Some(rj) = &m.render_job {
            let (frac, stage) = rj.progress.lock().map(|g| (g.0, g.1.clone())).unwrap_or((0.0, String::new()));
            let badge = format!("{stage} {:.0}%", frac * 100.0);
            let bg = Rect::from_min_size(pos2(pair.left() - 190.0, by + 4.0), vec2(180.0, 24.0));
            ui.painter().rect_filled(bg, 12.0, theme::ACCENT_FILL);
            ui.painter().rect_stroke(bg, 12.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
            ui.painter().text(bg.center(), egui::Align2::CENTER_CENTER, badge, egui::FontId::proportional(11.0), theme::ACCENT_TEXT);
        } else if m.mix_job.is_some() {
            let bg = Rect::from_min_size(pos2(pair.left() - 150.0, by + 4.0), vec2(140.0, 24.0));
            ui.painter().rect_filled(bg, 12.0, theme::BOARD_RAISE);
            ui.painter().rect_stroke(bg, 12.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            ui.painter().text(bg.center(), egui::Align2::CENTER_CENTER, "Mixing preview\u{2026}", egui::FontId::proportional(11.0), theme::TEXT_2);
        }
    }

    fn mashup_project_strip(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        let strip_w = ui.available_width();
        let compact = strip_w < 1160.0;
        egui::Frame::new().fill(theme::BOARD_PANEL).inner_margin(egui::Margin::symmetric(24, 10)).show(ui, |ui| {
            ui.set_width((strip_w - 48.0).max(200.0));
            ui.set_max_width((strip_w - 48.0).max(200.0));
            ui.set_min_height(33.0); // the board's strip is 53 px
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = if compact { 8.0 } else { 14.0 };
                let proj_w = if compact { 156.0 } else { 240.0 };
                let tempo_w = if compact { 96.0 } else { 130.0 };
                let key_w = if compact { 58.0 } else { 90.0 };
                ui.label(RichText::new("PROJECT").size(11.0).color(theme::GREY));
                ui.add(egui::TextEdit::singleline(&mut m.p.name).desired_width(proj_w).min_size(vec2(proj_w, 32.0)).align(egui::Align2::LEFT_CENTER));
                ui.label(RichText::new("TEMPO").size(11.0).color(theme::GREY));
                if m.tempo_text.is_empty() {
                    m.tempo_text = format!("{:.2} BPM", m.p.tempo);
                }
                let r = ui.add(egui::TextEdit::singleline(&mut m.tempo_text).desired_width(tempo_w).min_size(vec2(tempo_w, 32.0)).align(egui::Align2::LEFT_CENTER));
                if r.lost_focus() {
                    let v: Option<f64> = m.tempo_text.trim().trim_end_matches("BPM").trim().parse().ok();
                    match v.filter(|v| (40.0..=240.0).contains(v)) {
                        Some(v) if (v - m.p.tempo).abs() > 1e-6 => {
                            m.p.tempo = v;
                            // every clip keeps its place in the music (bars); the stems are retimed to the new tempo
                            for i in 0..m.p.tracks.len() {
                                m.audio[i] = None;
                                let (t, proj) = (m.p.tracks[i].clone(), m.p.clone());
                                m.loading.push(start_load(i, t, proj));
                            }
                            m.dirty = true;
                        }
                        _ => {}
                    }
                    m.tempo_text = format!("{:.2} BPM", m.p.tempo);
                }
                ui.label(RichText::new("KEY").size(11.0).color(theme::GREY));
                let r = ui.add(egui::TextEdit::singleline(&mut m.p.key).desired_width(key_w).min_size(vec2(key_w, 32.0)).align(egui::Align2::LEFT_CENTER));
                if r.lost_focus() {
                    m.dirty = true;
                }
                if let Some(t) = m.p.tracks.get(1) {
                    let note = mashup::match_note(t, &m.p);
                    let compat_opt = mashup::score_project_compatibility(&m.p, &m.audio);
                    let reserve_compat = if compat_opt.is_some() { 96.0 } else { 0.0 };
                    let note_max = (ui.available_width() - reserve_compat - 12.0).max(90.0);
                    egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(11.0).inner_margin(egui::Margin::symmetric(9, 2)).show(ui, |ui| {
                        ui.set_max_width(note_max);
                        ui.add(egui::Label::new(RichText::new(note).size(if compact { 11.5 } else { 12.0 }).color(theme::OK_TEXT)).truncate());
                    });
                    if let Some(compat) = compat_opt {
                        compat_badge_ui(ui, &compat, None);
                    }
                }
                // MSH-009/010: the line is drawn only when it fits after the pills (at 1440 it would overprint them)
                let full = "Sources untouched \u{00B7} the result is a new file in Crate's folder";
                let short = "Sources untouched";
                let font = egui::FontId::proportional(12.0);
                let wid = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), theme::GREY).size().x;
                let room = ui.available_width() - 24.0;
                let txt = if wid(full) <= room { Some(full) } else if wid(short) <= room { Some(short) } else { None };
                if let Some(t) = txt {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(t).size(12.0).color(theme::GREY));
                    });
                }
            });
        });
        ui.painter().hline(ui.min_rect().x_range(), ui.min_rect().bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
    }

    fn mashup_tracks_row(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        let row_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.set_width(row_w);
            ui.set_max_width(row_w);
            ui.set_min_height(42.0); // the board's strip is 42 px
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(RichText::new("TRACKS").size(10.5).color(theme::GREY));
            let pill_max = if m.p.tracks.len() > 3 { 112.0 } else { 142.0 };
            for (i, t) in m.p.tracks.iter().enumerate() {
                let c = TRACK_COLOURS[i % TRACK_COLOURS.len()];
                let busy = m.jobs.iter().find(|j| j.track == i).map(|j| j.state.lock().unwrap_or_else(|e| e.into_inner()).0);
                egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, c)).corner_radius(11.0).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
                    ui.set_max_width(pill_max);
                    ui.add(egui::Label::new(RichText::new(format!("\u{25CF} {}", t.title)).size(11.0).color(theme::TEXT_2)).wrap_mode(egui::TextWrapMode::Truncate))
                        .on_hover_text(&t.title);
                });
                if let Some(p) = busy {
                    ui.label(RichText::new(format!("making stems {:.0}%", p * 100.0)).size(11.0).color(theme::WARN));
                } else if m.no_stems.contains(&i) {
                    ui.label(RichText::new("no stems yet \u{00B7} click Separate stems or open DECKS to make them").size(11.0).color(theme::WARN));
                } else if m.audio.get(i).is_some_and(|a| a.is_none()) && m.loading.iter().any(|l| l.track == i) {
                    ui.label(RichText::new("loading stems\u{2026}").size(11.0).color(theme::GREY));
                }
            }
            ui.spacing_mut().button_padding = vec2(6.0, 3.0);
            if ui.add(egui::Button::new(RichText::new("+ Add track from the Library").size(11.0)).corner_radius(6.0)).clicked() {
                m.picker = Some(Picker { text: String::new(), asked: None, rows: Vec::new() });
            }
            let partners = self.mashup_partners(m);
            let sub = if partners.is_empty() { "or drag one in".to_string() } else { format!("or drag one in \u{00B7} {} partners suggested: {}", partners.len(), partners.iter().take(2).map(|(p, k)| format!("{p}% {k}")).collect::<Vec<_>>().join(", ") + "\u{2026}") };
            // MSH-011/012: the legend keeps the right edge; the suggestion line gives way cleanly without cutting the first 2 suggested matches at 1440w
            let legend = "M mute \u{00B7} S solo \u{00B7} \u{21BB} loops \u{00B7} dashed = copy";
            let font = egui::FontId::proportional(11.0);
            let lw = ui.painter().layout_no_wrap(legend.to_string(), font.clone(), theme::GREY).size().x;
            let room = ui.available_width() - lw - 24.0;
            if room > 40.0 {
                let shown = super::setup_page::ellipsize(ui.painter(), &sub, &font, room).0;
                ui.label(RichText::new(shown).size(11.0).color(theme::GREY));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(legend).size(11.0).color(theme::GREY));
            });
        });
    }

    /// The partners suggested for the first track: the percent match and key, from the library's own tempo and keys (see related.rs).
    fn mashup_partners(&self, m: &Mashup) -> Vec<(u32, String)> {
        let Some(t) = m.p.tracks.first() else { return Vec::new() };
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return Vec::new() };
        let rows = crate::related::cached_rows(&h);
        let found: Vec<(u32, String)> = crate::related::suggest(&rows, &t.uid, t.bpm, &t.key, 5).into_iter().map(|r| (r.percent, crate::keys::show(&r.key))).collect();
        // test render only (MSH-011): the sample's two tracks are not in the library, so the board's five partners stand in
        if found.is_empty() && std::env::var_os("CRATE_SHOT_MASHUP_SAMPLE").is_some() {
            return [(94, "8A"), (91, "9A"), (88, "7A"), (85, "8B"), (82, "9B")].into_iter().map(|(p, k)| (p, k.to_string())).collect();
        }
        found
    }

    fn mashup_tool_strip(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            ui.add_space(24.0);
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new("TOOL").size(11.0).color(theme::GREY));
            let (r, _) = ui.allocate_exact_size(vec2(270.0, 32.0), egui::Sense::hover());
            ui.painter().rect_stroke(r, 8.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            let w = r.width() / 3.0;
            for (i, (t, text)) in [(Tool::Select, "\u{2316} Select"), (Tool::Split, "\u{2702} Split"), (Tool::Volume, "\u{223F} Volume")].into_iter().enumerate() {
                let cell = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w, 32.0));
                let on = m.tool == t;
                if on {
                    ui.painter().rect_filled(cell.shrink(1.0), 7.0, Color32::from_rgb(0x24, 0x30, 0x3F));
                }
                ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.5), if on { Color32::WHITE } else { theme::TEXT_2 });
                let resp = ui.interact(cell, ui.scope_id().with(("tool", i)), egui::Sense::click());
                if resp.clicked() {
                    m.tool = t;
                }
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui
                    .add_enabled(
                        !m.undo.is_empty(),
                        egui::Button::new(RichText::new("\u{21B6} Undo").size(11.5)).corner_radius(6.0).min_size(vec2(0.0, 28.0)),
                    )
                    .on_hover_text("Undo (Ctrl+Z)")
                    .clicked()
                {
                    m.undo_step();
                }
                if ui
                    .add_enabled(
                        !m.redo.is_empty(),
                        egui::Button::new(RichText::new("\u{21B7} Redo").size(11.5)).corner_radius(6.0).min_size(vec2(0.0, 28.0)),
                    )
                    .on_hover_text("Redo (Ctrl+Y)")
                    .clicked()
                {
                    m.redo_step();
                }
            });
            let note = match m.tool {
                Tool::Select => "Drag a block to move it. Drag an edge to shorten it, or pull it out to show more of the track: the music keeps its speed.",
                Tool::Split => "Click a block to cut it in two at that point. It snaps to the bar.",
                Tool::Volume => "Click a block's line to add a point, drag a point to change the level, right-click a point to remove it.",
            };
            ui.add(egui::Label::new(RichText::new(note).size(12.0).color(theme::GREY)).truncate());
        });
        ui.add_space(10.0); // the board's tool strip is 42 px, the control at its top
    }

    fn mashup_timeline(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        let avail = ui.available_rect_before_wrap();
        let outer = Rect::from_min_max(pos2(avail.left() + 24.0, avail.top()), pos2(avail.right() - 24.0, avail.bottom() - 55.0));
        ui.painter().rect_stroke(outer, 10.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
        let bars = m.p.bars();
        let lane_x0 = outer.left() + LEFT_W;
        let lane_w = (outer.right() - 1.0 - lane_x0).max(100.0);
        let ppb = lane_w / bars as f32;
        // the ruler
        let ruler = Rect::from_min_size(outer.min, vec2(outer.width(), 30.0));
        ui.painter().rect_filled(ruler.shrink(1.0), 10.0, theme::BOARD_BAR);
        if let Some(c) = m.sel.and_then(|i| m.p.clips.get(i)) {
            let sx0 = (lane_x0 + c.pos as f32 * ppb).clamp(lane_x0, outer.right() - 1.0);
            let sx1 = (lane_x0 + c.end() as f32 * ppb).clamp(lane_x0, outer.right() - 1.0);
            if sx1 > sx0 + 2.0 {
                let band = Rect::from_min_max(pos2(sx0, ruler.top() + 2.0), pos2(sx1, ruler.bottom() - 1.0));
                ui.painter().rect_filled(band, 2.0, theme::ACCENT.gamma_multiply(0.16));
                ui.painter().rect_filled(Rect::from_min_max(pos2(sx0, ruler.bottom() - 2.5), pos2(sx1, ruler.bottom() - 0.5)), 0.0, theme::ACCENT);
                ui.painter().vline(sx0, ruler.top() + 3.0..=ruler.bottom() - 1.0, egui::Stroke::new(1.0, theme::ACCENT));
                ui.painter().vline(sx1, ruler.top() + 3.0..=ruler.bottom() - 1.0, egui::Stroke::new(1.0, theme::ACCENT));
            }
        }
        ui.painter().hline(ruler.x_range(), ruler.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.painter().vline(lane_x0, outer.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.painter().text(pos2(outer.left() + 10.0, ruler.center().y), egui::Align2::LEFT_CENTER, "Bars \u{00B7} snap to bar", egui::FontId::proportional(12.0), theme::GREY);
        let step = if bars <= 72.0 { 8.0 } else if bars <= 144.0 { 16.0 } else { 32.0 };
        let mut b = 0.0;
        while b < bars {
            let x = lane_x0 + b as f32 * ppb;
            ui.painter().vline(x, ruler.top() + 5.0..=ruler.bottom() - 5.0, egui::Stroke::new(1.0, theme::LINE2));
            ui.painter().text(pos2(x + 4.0, ruler.center().y), egui::Align2::LEFT_CENTER, format!("{}", b as i64 + 1), egui::FontId::proportional(10.0), theme::GREY);
            b += step;
        }
        // loop range highlight on the ruler (Shift+drag or bracket edge drag)
        if let Some((la, lb)) = m.loop_bars.filter(|(a, b)| b > a) {
            let lx0 = (lane_x0 + la as f32 * ppb).clamp(lane_x0, outer.right() - 1.0);
            let lx1 = (lane_x0 + lb as f32 * ppb).clamp(lane_x0, outer.right() - 1.0);
            if lx1 > lx0 + 2.0 {
                let lc = if m.looping { Color32::from_rgb(0xBD, 0xF1, 0x64) } else { Color32::from_rgb(0xBD, 0xF1, 0x64).gamma_multiply(0.5) };
                let band = Rect::from_min_max(pos2(lx0, ruler.top() + 2.0), pos2(lx1, ruler.bottom() - 1.0));
                ui.painter().rect_filled(band, 2.0, lc.gamma_multiply(if m.looping { 0.28 } else { 0.12 }));
                ui.painter().hline(lx0..=lx1, ruler.top() + 2.0, egui::Stroke::new(2.0, lc));
                for ex in [lx0, lx1] {
                    ui.painter().vline(ex, ruler.top() + 1.0..=ruler.bottom() - 1.0, egui::Stroke::new(2.0, lc));
                    combine_deck_ui::draw_triangle(ui.painter(), ex, ruler.bottom(), 7.0, 5.0, true, lc);
                }
            }
        }
        // a click/drag on the ruler moves the playhead; Shift+drag selects a loop range
        let rr_rect = Rect::from_min_max(pos2(lane_x0, ruler.top()), pos2(outer.right(), ruler.bottom()));
        let rr = ui.interact(rr_rect, ui.scope_id().with("ruler"), egui::Sense::click_and_drag());
        if rr.secondary_clicked() {
            m.loop_bars = None;
            m.looping = false;
            self.sync_mashup_loop(m);
        }
        let shift_held = ui.input(|i| i.modifiers.shift);
        if rr.drag_started() {
            if let Some(pp) = rr.interact_pointer_pos() {
                let bar = (((pp.x - lane_x0) / ppb) as f64).clamp(0.0, bars);
                if let Some((la, lb)) = m.loop_bars.filter(|(a, b)| b > a) {
                    let lx0 = lane_x0 + la as f32 * ppb;
                    let lx1 = lane_x0 + lb as f32 * ppb;
                    if (pp.x - lx0).abs() <= 7.0 {
                        m.drag = Some(Drag::LoopEdge(true));
                    } else if (pp.x - lx1).abs() <= 7.0 {
                        m.drag = Some(Drag::LoopEdge(false));
                    } else if shift_held {
                        let start_b = bar.round().clamp(0.0, (bars - 1.0).max(0.0));
                        m.loop_bars = Some((start_b, (start_b + 1.0).min(bars)));
                        m.looping = true;
                        m.drag = Some(Drag::LoopRange(start_b));
                        self.sync_mashup_loop(m);
                    }
                } else if shift_held {
                    let start_b = bar.round().clamp(0.0, (bars - 1.0).max(0.0));
                    m.loop_bars = Some((start_b, (start_b + 1.0).min(bars)));
                    m.looping = true;
                    m.drag = Some(Drag::LoopRange(start_b));
                    self.sync_mashup_loop(m);
                }
            }
        }
        if (rr.clicked() || rr.dragged()) && !shift_held && !matches!(m.drag, Some(Drag::LoopRange(_) | Drag::LoopEdge(_))) {
            if let Some(pp) = rr.interact_pointer_pos() {
                let bar = (((pp.x - lane_x0) / ppb) as f64).clamp(0.0, bars);
                m.last_pos_bar = bar;
                if self.pre.uid == Some(MASHUP_PRE_UID) {
                    self.pre.seek_or_queue(bar * mashup::bar_seconds(m.p.tempo));
                }
            }
        }
        let body = Rect::from_min_max(pos2(outer.left() + 1.0, ruler.bottom() + 1.0), pos2(outer.right() - 1.0, outer.bottom() - 1.0));
        let mut act = Act::None;
        let multi = m.p.tracks.len();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        // MSH-038/039: the lanes scroll with the wheel when they are taller than the area (respecting collapsed headers)
        let total_tracks_h: f32 = (0..multi)
            .map(|ti| GROUP_H + if m.collapsed.contains(&ti) { 0.0 } else { LANE_H * 4.0 })
            .sum();
        let max_scroll = (total_tracks_h - body.height()).max(0.0);
        if pointer.is_some_and(|p| body.contains(p)) {
            m.lane_scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        m.lane_scroll = m.lane_scroll.clamp(0.0, max_scroll);
        let mut y = body.top() - m.lane_scroll;
        let old_clip = ui.clip_rect();
        ui.set_clip_rect(body.intersect(old_clip));
        for ti in 0..multi {
            let tcol = TRACK_COLOURS[ti % TRACK_COLOURS.len()];
            let is_collapsed = m.collapsed.contains(&ti);
            // the track's header row
            let gh = Rect::from_min_size(pos2(body.left(), y), vec2(body.width(), GROUP_H));
            if gh.bottom() > body.bottom() + 40.0 {
                break;
            }
            ui.painter().rect_filled(gh, 0.0, theme::BOARD_BAR);
            ui.painter().hline(gh.x_range(), gh.top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.painter().circle_filled(pos2(gh.left() + 18.0, gh.center().y), 5.0, tcol);
            let t = &m.p.tracks[ti];
            ui.painter().text(pos2(gh.left() + 32.0, gh.center().y), egui::Align2::LEFT_CENTER, &t.title, egui::FontId::proportional(13.0), theme::TEXT);
            let chev_rect = Rect::from_center_size(pos2(lane_x0 - 22.0, gh.center().y), vec2(26.0, GROUP_H - 4.0));
            let chev_glyph = if is_collapsed { "\u{25B8}" } else { "\u{25BE}" };
            ui.painter().text(chev_rect.center(), egui::Align2::CENTER_CENTER, chev_glyph, egui::FontId::proportional(12.0), theme::GREY);
            if ui.interact(Rect::from_min_max(gh.min, pos2(lane_x0, gh.bottom())), ui.scope_id().with(("track-collapse", ti)), egui::Sense::click()).on_hover_text(if is_collapsed { "Expand stem lanes" } else { "Collapse stem lanes" }).clicked() {
                if is_collapsed {
                    m.collapsed.remove(&ti);
                } else {
                    m.collapsed.insert(ti);
                }
            }
            let speed = if t.bpm > 0.0 { m.p.tempo / t.bpm } else { 1.0 };
            let tempo_part = if ti == 0 && (speed - 1.0).abs() < 0.0005 {
                "tempo: project".to_string()
            } else {
                format!("tempo {:+.1}%", (speed - 1.0) * 100.0)
            };
            let sh = mashup::key_shift(&t.key, &m.p.key);
            let key_part = if ti == 0 && sh == 0 {
                "key: project".to_string()
            } else {
                format!("key {sh}")
            };
            let telemetry = format!(
                "{:.0} BPM \u{00B7} {} \u{00B7} {} \u{00B7} {}",
                t.bpm,
                crate::keys::show(&t.key),
                tempo_part,
                key_part
            );
            let g = ui.painter().layout_no_wrap(telemetry, egui::FontId::proportional(11.5), theme::TEXT_2);
            let pr = Rect::from_min_size(pos2(lane_x0 + 12.0, gh.center().y - 10.0), vec2(g.size().x + 18.0, 20.0));
            ui.painter().rect_filled(pr, 10.0, theme::BOARD_RAISE);
            ui.painter().rect_stroke(pr, 10.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            ui.painter().galley(pos2(pr.left() + 9.0, pr.center().y - g.size().y / 2.0), g, theme::TEXT_2);
            y += GROUP_H;
            if !is_collapsed {
                for s in Stem::ALL {
                    let lane = Rect::from_min_size(pos2(body.left(), y), vec2(body.width(), LANE_H));
                    if lane.top() > body.bottom() {
                        break;
                    }
                    self.mashup_lane(ui, m, ti, s, lane, lane_x0, ppb, bars, pointer, &mut act);
                    y += LANE_H;
                }
            }
        }
        ui.set_clip_rect(old_clip);
        // Loop range faint vertical guides across lanes
        if let Some((la, lb)) = m.loop_bars.filter(|(a, b)| b > a) {
            let lc = if m.looping { Color32::from_rgb(0xBD, 0xF1, 0x64) } else { Color32::from_rgb(0xBD, 0xF1, 0x64).gamma_multiply(0.35) };
            for bar_edge in [la, lb] {
                let ex = lane_x0 + bar_edge as f32 * ppb;
                if ex >= lane_x0 && ex <= outer.right() {
                    ui.painter().vline(ex, body.top()..=body.bottom(), egui::Stroke::new(1.0, lc.gamma_multiply(0.6)));
                }
            }
        }
        // Library row DragAndDrop target onto mashup_timeline
        let dnd_resp = ui.interact(outer, ui.scope_id().with("mashup-dnd-drop"), egui::Sense::hover());
        if egui::DragAndDrop::payload::<combine_library::api::Row>(ui.ctx()).is_some() {
            let over_tl = pointer.is_some_and(|p| outer.contains(p));
            if over_tl {
                ui.painter().rect_stroke(outer.shrink(1.0), 10.0, egui::Stroke::new(2.0, theme::ACCENT), egui::StrokeKind::Inside);
                let drop_bar = pointer
                    .map(|p| (((p.x - lane_x0) / ppb) as f64).round().clamp(0.0, bars))
                    .unwrap_or(0.0);
                let dx = (lane_x0 + drop_bar as f32 * ppb).clamp(lane_x0, outer.right());
                ui.painter().vline(dx, body.y_range(), egui::Stroke::new(1.5, theme::ACCENT));
                ui.painter().text(
                    pos2(dx + 6.0, body.top() + 8.0),
                    egui::Align2::LEFT_TOP,
                    format!("Drop to add at bar {}", drop_bar as i64 + 1),
                    egui::FontId::proportional(11.0),
                    theme::ACCENT_TEXT,
                );
            }
            if let Some(dropped_arc) = dnd_resp.dnd_release_payload::<combine_library::api::Row>() {
                let drop_bar = pointer
                    .map(|p| (((p.x - lane_x0) / ppb) as f64).round().clamp(0.0, bars))
                    .unwrap_or(0.0);
                let held = std::mem::take(m);
                STATE.with(|s| *s.borrow_mut() = Some(held));
                self.mashup_add_row_at(&dropped_arc, drop_bar);
                if let Some(back) = STATE.with(|s| s.borrow_mut().take()) {
                    *m = back;
                }
            }
        }
        if m.p.tracks.is_empty() {
            ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(body.left() + 24.0, body.top() + 16.0), vec2(body.width() - 48.0, 260.0))), |ui| {
                // EMP-022/023: the empty page: a "Tracks" box and a "Lanes" box
                ui.label(RichText::new("Tracks").size(11.0).color(theme::GREY));
                super::empty_state::empty_box(ui, "Add a track from the Library to start");
                ui.add_space(10.0);
                ui.label(RichText::new("Lanes").size(11.0).color(theme::GREY));
                super::empty_state::empty_box(ui, "Lanes appear when you add a track");
                if self.shot.is_none() {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.add(egui::Button::new(RichText::new("+ Add track from the Library").size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(6.0)).clicked() {
                            m.picker = Some(Picker { text: String::new(), asked: None, rows: Vec::new() });
                        }
                        if ui.add(egui::Button::new(RichText::new("Open saved mashup\u{2026}").size(12.0)).corner_radius(6.0)).clicked() {
                            m.proj_picker = Some(ProjPicker { items: mashup::list_saved(&self.dir), error: None });
                        }
                        if ui.add(egui::Button::new(RichText::new("Import Assist JSON\u{2026}").size(12.0)).corner_radius(6.0)).clicked() {
                            m.assist_import = Some(AssistImportDlg::new());
                        }
                    });
                }
            });
        }
        // the playhead: a red line across the lanes
        let px = lane_x0 + (m.last_pos_bar as f32) * ppb;
        if px >= lane_x0 && px <= outer.right() {
            ui.painter().vline(px, outer.top() + 1.0..=outer.bottom() - 1.0, egui::Stroke::new(2.0, Color32::from_rgb(0xFF, 0x5A, 0x4E)));
        }
        // the cut line of the Split tool follows the pointer over a block
        if m.tool == Tool::Split {
            // a test render has no pointer: the board's cut is at bar 49
            let shot_pp = (pointer.is_none() && std::env::var_os("CRATE_SHOT_MASHUP_SAMPLE").is_some()).then(|| pos2(lane_x0 + 48.0 * ppb, body.center().y));
            if let (Some(pp), true) = (pointer.or(shot_pp), body.contains(pointer.or(shot_pp).unwrap_or_default())) {
                if pp.x > lane_x0 {
                    let bar = ((pp.x - lane_x0) / ppb).round();
                    let cx = lane_x0 + bar * ppb;
                    let over = m.p.clips.iter().any(|c| (c.pos..c.end()).contains(&(bar as f64)) && c.pos < bar as f64);
                    if over {
                        for k in 0..((body.height() / 8.0) as i32) {
                            let yy = body.top() + k as f32 * 8.0;
                            ui.painter().vline(cx, yy..=(yy + 4.0).min(body.bottom()), egui::Stroke::new(1.0, Color32::WHITE));
                        }
                        // MSH-021: the tag is a white chip with dark text
                        let g = ui.painter().layout_no_wrap(format!("\u{2702} Split at bar {}", bar as i64 + 1), egui::FontId::proportional(11.0), theme::BG);
                        let chip = Rect::from_min_size(pos2(cx + 4.0, body.top() + 4.0), g.size() + vec2(12.0, 4.0));
                        ui.painter().rect_filled(chip, 4.0, Color32::WHITE);
                        ui.painter().galley(chip.min + vec2(6.0, 2.0), g, theme::BG);
                    }
                }
            }
        }
        self.mashup_apply(ui, m, act, lane_x0, ppb);
        // transport row and selection row under the timeline
        let t0 = outer.bottom() + 18.0;
        let trow = Rect::from_min_max(pos2(outer.left(), t0), pos2((outer.left() + 300.0).min(outer.right()), t0 + 30.0));
        let mut transport_right = (outer.left() + 258.0).min(outer.right());
        ui.scope_builder(egui::UiBuilder::new().max_rect(trow).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let is_mashup_pre = self.pre.uid == Some(MASHUP_PRE_UID);
            let playing = is_mashup_pre && self.pre.playing();
            if ui.add(egui::Button::new("\u{23EE}").min_size(vec2(32.0, 28.0))).on_hover_text("Start").clicked() {
                m.last_pos_bar = 0.0;
                if is_mashup_pre {
                    self.pre.seek_or_queue(0.0);
                }
            }
            if ui.add(egui::Button::new(RichText::new(if playing { "\u{23F8}" } else { "\u{25B6}" })).min_size(vec2(32.0, 28.0))).on_hover_text("Play").clicked() {
                if playing {
                    self.pre.stop();
                } else {
                    self.mashup_play(ui.ctx(), m, false);
                }
            }
            if ui.add(egui::Button::new("\u{25A0}").min_size(vec2(32.0, 28.0))).on_hover_text("Stop").clicked() {
                if is_mashup_pre {
                    self.pre.stop();
                    self.pre.seek_or_queue(0.0);
                }
                m.last_pos_bar = 0.0;
            }
            if ui.add(egui::Button::new("\u{21BB}").fill(if m.looping { Color32::from_rgb(0x24, 0x30, 0x3F) } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if m.looping { Color32::from_rgb(0xBD, 0xF1, 0x64) } else { theme::LINE2 })).min_size(vec2(32.0, 28.0))).on_hover_text("Loop (Shift+drag ruler to set range)").clicked() {
                m.looping = !m.looping;
                if m.looping && m.loop_bars.is_none() {
                    let range = m.sel
                        .and_then(|i| m.p.clips.get(i))
                        .map(|c| (c.pos, c.end()))
                        .filter(|(a, b)| b > a)
                        .unwrap_or((0.0, m.p.bars()));
                    m.loop_bars = Some(range);
                }
                self.sync_mashup_loop(m);
            }
            let disp_bar = m.last_pos_bar.max(0.0);
            let secs = disp_bar * mashup::bar_seconds(m.p.tempo);
            let bar_num = disp_bar.floor() as i64 + 1;
            let beat_num = ((disp_bar.fract() * 4.0).floor() as i64 + 1).clamp(1, 4);
            let bar_txt = format!("bar {bar_num}.{beat_num}");
            ui.label(RichText::new(format!("{}:{:04.1}", secs as u64 / 60, secs % 60.0)).size(15.0).color(theme::TEXT));
            ui.label(RichText::new(bar_txt).size(12.0).color(theme::GREY));
            if let Some(s) = &m.status {
                ui.label(RichText::new(s.as_str()).size(12.0).color(theme::WARN));
            }
            transport_right = ui.min_rect().right();
        });
        let srow = Rect::from_min_max(pos2((transport_right + 14.0).min(outer.right()), t0), pos2(outer.right(), t0 + 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(srow), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(c) = m.sel.and_then(|i| m.p.clips.get(i)).cloned() {
                let t = m.p.tracks.get(c.track).map(|t| t.title.clone()).unwrap_or_default();
                let seg_text = format!("Selected: {t} \u{00B7} {} \u{00B7} {}", c.stem.name(), bars_text(c.src_bar, c.src_bar + c.len / c.loops.max(1) as f64));
                let btns_w = 342.0_f32.min((srow.width() * 0.56).max(180.0));
                let text_w = (srow.width() - btns_w - 8.0).max(140.0);
                let text_r = Rect::from_min_size(srow.min, vec2(text_w, srow.height()));
                let btns_r = Rect::from_min_max(pos2((text_r.right() + 8.0).min(srow.right()), srow.top()), srow.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(text_r).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    ui.add(egui::Label::new(RichText::new(seg_text).size(12.0).color(theme::TEXT_2)).wrap_mode(egui::TextWrapMode::Truncate));
                });
                ui.scope_builder(egui::UiBuilder::new().max_rect(btns_r).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.spacing_mut().button_padding = vec2(7.0, 4.0);
                    self.mashup_selection_buttons(ui, m);
                });
            } else {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Selected: nothing \u{00B7} click a block").size(12.5).color(theme::GREY));
                });
            }
        });
        ui.advance_cursor_after_rect(Rect::from_min_max(avail.min, pos2(avail.right(), outer.bottom() + 55.0)));
    }

    #[allow(clippy::too_many_arguments)]
    fn mashup_lane(&mut self, ui: &mut egui::Ui, m: &mut Mashup, ti: usize, s: Stem, lane: Rect, lane_x0: f32, ppb: f32, bars: f64, pointer: Option<egui::Pos2>, act: &mut Act) {
        let col = s.rgb();
        let c32 = Color32::from_rgb(col[0], col[1], col[2]);
        let (muted, solo) = (m.p.is_muted(ti, s), m.p.is_soloed(ti, s));
        let any_solo = !m.p.soloed.is_empty();
        let solo_dimmed = any_solo && !solo && !muted;
        let lane_audible = m.p.audible(ti, s);
        let left = Rect::from_min_size(lane.min, vec2(LEFT_W, LANE_H));
        ui.painter().rect_filled(left, 0.0, theme::BOARD_PANEL);
        ui.painter().hline(lane.x_range(), lane.top(), egui::Stroke::new(1.0, Color32::from_rgb(0x16, 0x18, 0x1C)));
        let hdr_alpha = if lane_audible { 1.0 } else { 0.42 };
        ui.painter().rect_filled(Rect::from_min_size(pos2(left.left() + 10.0, left.center().y - 11.0), vec2(3.0, 22.0)), 2.0, TRACK_COLOURS[ti % TRACK_COLOURS.len()].gamma_multiply(hdr_alpha));
        ui.painter().rect_filled(Rect::from_center_size(pos2(left.left() + 20.0, left.center().y), vec2(7.0, 7.0)), 2.0, c32.gamma_multiply(hdr_alpha));
        ui.painter().text(pos2(left.left() + 28.0, left.center().y), egui::Align2::LEFT_CENTER, s.name(), egui::FontId::proportional(12.0), if lane_audible { theme::TEXT } else { theme::GREY });
        // Per-lane Gain (dB) control
        let mut lane_db = m.p.lane_gain_db(ti, s);
        let gain_rect = Rect::from_min_size(pos2(left.left() + 74.0, left.center().y - 10.0), vec2(38.0, 20.0));
        let gain_resp = ui.put(
            gain_rect,
            egui::DragValue::new(&mut lane_db)
                .range(-24.0..=6.0)
                .speed(0.2)
                .custom_formatter(|v, _| if v.abs() < 0.05 { "0dB".into() } else { format!("{v:+.0}") }),
        ).on_hover_text("Lane gain (dB) \u{00B7} drag or double-click to reset");
        if gain_resp.drag_started() {
            m.push_undo();
        }
        if gain_resp.double_clicked() {
            m.push_undo();
            lane_db = 0.0;
        }
        if (lane_db - m.p.lane_gain_db(ti, s)).abs() > 0.04 {
            if !gain_resp.dragged() && !gain_resp.double_clicked() {
                m.push_undo();
            }
            m.p.set_lane_gain_db(ti, s, lane_db);
            m.dirty = true;
        }
        // M and S
        let (mr, sr) = (Rect::from_min_size(pos2(left.left() + 114.0, left.center().y - 10.0), vec2(20.0, 20.0)), Rect::from_min_size(pos2(left.left() + 136.0, left.center().y - 10.0), vec2(20.0, 20.0)));
        for (r, text, on, fill, id) in [(mr, "M", muted, Color32::from_rgb(0xC8, 0x4B, 0x43), 0), (sr, "S", solo, Color32::from_rgb(0xD9, 0xA4, 0x2B), 1)] {
            ui.painter().rect_filled(r, 5.0, if on { fill } else { theme::BOARD_RAISE });
            ui.painter().rect_stroke(r, 5.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.0), if on { Color32::BLACK } else { theme::TEXT });
            if ui.interact(r, ui.scope_id().with(("ms", ti, s.idx(), id)), egui::Sense::click()).clicked() {
                *act = Act::Toggle(ti, s, id == 0);
            }
        }
        // stereo peak-envelope level meter (L / R) + dB readout + clip LED indicator
        let playing = self.pre.uid == Some(MASHUP_PRE_UID) && self.pre.playing();
        let (lvl_l, lvl_r) = lane_stereo_level(&m.p, &m.audio, ti, s, m.last_pos_bar, playing);
        let peak_lin = lvl_l.max(lvl_r);
        let clipping = peak_lin >= 0.99;
        let meter = Rect::from_min_size(pos2(left.right() - 48.0, left.center().y - 10.0), vec2(32.0, 9.0));
        for (ch, lvl) in [(0, lvl_l), (1, lvl_r)] {
            let y0 = meter.top() + ch as f32 * 5.0;
            let bar = Rect::from_min_size(pos2(meter.left(), y0), vec2(meter.width(), 3.5));
            ui.painter().rect_filled(bar, 1.5, theme::LINE);
            let fill_w = (bar.width() * lvl.clamp(0.0, 1.0)).max(0.0);
            if fill_w > 0.5 {
                let col_bar = if lvl > 0.9 { Color32::from_rgb(0xFF, 0x5A, 0x4E) } else { c32 };
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(fill_w, 3.5)), 1.5, col_bar);
            }
        }
        // Red clip LED dot to the right of meter bars
        let clip_led = Rect::from_min_size(pos2(meter.right() + 3.0, meter.top()), vec2(5.0, 8.5));
        ui.painter().rect_filled(clip_led, 1.5, if clipping { Color32::from_rgb(0xFF, 0x3E, 0x3E) } else { Color32::from_rgb(0x2A, 0x1A, 0x1A) });
        let db_lbl = if clipping {
            "CLIP".to_string()
        } else if peak_lin > 1e-4 {
            format!("{:+.0} dB", 20.0 * peak_lin.log10())
        } else {
            "-inf".to_string()
        };
        ui.painter().text(
            pos2(left.right() - 8.0, meter.bottom() + 6.5),
            egui::Align2::RIGHT_CENTER,
            db_lbl,
            egui::FontId::monospace(8.5),
            if clipping { Color32::from_rgb(0xFF, 0x5A, 0x4E) } else { theme::GREY },
        );
        // the lane's bar lines
        let area = Rect::from_min_max(pos2(lane_x0, lane.top()), pos2(lane.right(), lane.bottom()));
        ui.painter().rect_filled(area, 0.0, theme::BG);
        let mut b = 0.0;
        while b < bars {
            ui.painter().vline(lane_x0 + b as f32 * ppb, area.y_range(), egui::Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1F, 0x24)));
            b += 8.0;
        }
        if muted {
            // a muted lane: a hatched strip across it
            let mut x = area.left();
            while x < area.right() {
                ui.painter().line_segment([pos2(x, area.bottom() - 3.0), pos2((x + 10.0).min(area.right()), area.top() + 3.0)], egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xF2, 0x8B, 0x82, 60)));
                x += 12.0;
            }
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, "muted", egui::FontId::proportional(11.0), theme::GREY);
        }
        for (ci, c) in m.p.clips.clone().iter().enumerate() {
            if c.track != ti || c.stem != s {
                continue;
            }
            let r = Rect::from_min_max(pos2(lane_x0 + c.pos as f32 * ppb, lane.top() + 3.0), pos2(lane_x0 + c.end() as f32 * ppb, lane.bottom() - 3.0));
            let r = r.intersect(Rect::from_min_max(area.min, pos2(area.right() - 1.0, area.bottom())));
            if r.width() < 2.0 {
                continue;
            }
            let selected = m.sel == Some(ci);
            let a = if solo_dimmed {
                0.24
            } else if selected || muted {
                1.0
            } else {
                0.55
            };
            let fill_alpha = if solo_dimmed { 16 } else { 48 };
            let stroke_col = if selected {
                Color32::WHITE
            } else if solo_dimmed {
                c32.gamma_multiply(0.35)
            } else {
                c32
            };
            ui.painter().rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(col[0], col[1], col[2], fill_alpha));
            if c.copy {
                for pts in [[r.left_top(), r.right_top()], [r.right_top(), r.right_bottom()], [r.right_bottom(), r.left_bottom()], [r.left_bottom(), r.left_top()]] {
                    ui.painter().extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.0, stroke_col), 4.0, 3.0));
                }
            } else {
                ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(if selected { 2.0 } else { 1.0 }, stroke_col), egui::StrokeKind::Inside);
            }
            // the block's waveform
            if let Some(Some(au)) = m.audio.get(ti) {
                let env = &au.env[s.idx()];
                let bar_f = mashup::bar_seconds(m.p.tempo) * mashup::SR as f64;
                let seg = c.len / c.loops.max(1) as f64;
                let mut x = r.left() + 2.0;
                while x < r.right() - 2.0 {
                    let rel = ((x - (lane_x0 + c.pos as f32 * ppb)) / ppb) as f64;
                    let within = rel % seg;
                    let frame = au.first_beat * mashup::SR as f64 + (c.src_bar + within) * bar_f;
                    let i = (frame.max(0.0) as usize) / mashup::ENV_FRAMES;
                    let h = env.get(i).copied().unwrap_or(0.0).min(1.0) * (r.height() - 8.0);
                    ui.painter().rect_filled(Rect::from_min_max(pos2(x, r.bottom() - 3.0 - h.max(1.0)), pos2((x + 2.0).min(r.right() - 2.0), r.bottom() - 3.0)), 0.0, Color32::from_rgba_unmultiplied(col[0], col[1], col[2], (a * 200.0) as u8));
                    x += 3.0;
                }
            }
            if !c.label.is_empty() {
                ui.painter().text(pos2(r.left() + 6.0, r.top() + 8.0), egui::Align2::LEFT_TOP, &c.label, egui::FontId::proportional(11.0), if solo_dimmed { theme::GREY } else { theme::TEXT });
            }
            if c.loops > 1 {
                ui.painter().text(pos2(r.right() - 6.0, r.top() + 8.0), egui::Align2::RIGHT_TOP, format!("\u{21BB} \u{00D7}{}", c.loops), egui::FontId::proportional(11.0), if solo_dimmed { theme::GREY } else { theme::TEXT_2 });
            }
            // the Volume tool: the curve over the block, and its points (suppressed on muted lanes so "muted" stays crisp)
            if m.tool == Tool::Volume && !muted {
                let line_y = |db: f64| r.bottom() - 6.0 - (((db + 24.0) / 30.0).clamp(0.0, 1.0) as f32) * (r.height() - 26.0).max(10.0);
                let mut pts: Vec<egui::Pos2> = Vec::new();
                for k in 0..=24 {
                    let f = k as f64 / 24.0;
                    pts.push(pos2(r.left() + (r.width() * f as f32), line_y(c.db_at(f))));
                }
                let curve_stroke = if selected {
                    egui::Stroke::new(2.0, Color32::from_rgb(0xE8, 0xE9, 0xEB))
                } else {
                    egui::Stroke::new(1.0, Color32::from_rgb(0xE8, 0xE9, 0xEB).gamma_multiply(if solo_dimmed { 0.18 } else { 0.38 }))
                };
                let pt_radius = if selected { 4.5 } else { 3.0 };
                let pt_fill = if selected { Color32::WHITE } else { Color32::WHITE.gamma_multiply(if solo_dimmed { 0.22 } else { 0.45 }) };
                let pt_stroke = if selected {
                    egui::Stroke::new(1.0, theme::BG)
                } else {
                    egui::Stroke::new(1.0, theme::BG.gamma_multiply(0.6))
                };
                ui.painter().add(egui::Shape::line(pts, curve_stroke));
                // a block with no points yet still shows its two end handles (a click on the line adds a point)
                if c.points.is_empty() {
                    for fx in [0.0f32, 1.0] {
                        let pp = pos2(r.left() + r.width() * fx, line_y(c.level_db));
                        ui.painter().circle_filled(pp, pt_radius, pt_fill);
                        ui.painter().circle_stroke(pp, pt_radius, pt_stroke);
                    }
                }
                let mut placed_labels: Vec<Rect> = Vec::new();
                for (pi, (fx, db)) in c.points.iter().enumerate() {
                    let pp = pos2(r.left() + r.width() * *fx as f32, line_y(c.level_db + db));
                    ui.painter().circle_filled(pp, pt_radius, pt_fill);
                    ui.painter().circle_stroke(pp, pt_radius, pt_stroke);
                    if selected {
                        // MSH-025: keep label inside lane with vertical clearance and collision avoidance so adjacent points never collide ("0 dB 0 dB").
                        let (al_primary, dx, dy_primary) = if *fx > 0.9 {
                            (egui::Align2::RIGHT_BOTTOM, -6.0, -10.0)
                        } else if *fx < 0.1 {
                            (egui::Align2::LEFT_TOP, 6.0, 10.0)
                        } else {
                            (egui::Align2::CENTER_BOTTOM, 0.0, -10.0)
                        };
                        let alt_align = |a: egui::Align2| -> (egui::Align2, f32) {
                            match a {
                                egui::Align2::RIGHT_BOTTOM => (egui::Align2::RIGHT_TOP, 10.0),
                                egui::Align2::RIGHT_TOP => (egui::Align2::RIGHT_BOTTOM, -10.0),
                                egui::Align2::LEFT_TOP => (egui::Align2::LEFT_BOTTOM, -10.0),
                                egui::Align2::LEFT_BOTTOM => (egui::Align2::LEFT_TOP, 10.0),
                                egui::Align2::CENTER_BOTTOM => (egui::Align2::CENTER_TOP, 10.0),
                                _ => (egui::Align2::CENTER_BOTTOM, -10.0),
                            }
                        };
                        let (al0, dy0) = if pp.y - 24.0 < r.top() + 14.0 && al_primary == egui::Align2::CENTER_BOTTOM {
                            (egui::Align2::CENTER_TOP, 10.0)
                        } else if pp.y - 24.0 < r.top() + 14.0 && al_primary == egui::Align2::RIGHT_BOTTOM {
                            (egui::Align2::RIGHT_TOP, 10.0)
                        } else {
                            (al_primary, dy_primary)
                        };
                        let label_txt = db_text(*db);
                        let g = ui.painter().layout_no_wrap(label_txt, egui::FontId::proportional(10.0), theme::TEXT_2);
                        let make_bg = |al: egui::Align2, dy: f32| {
                            let anchor = pos2(pp.x + dx, (pp.y + dy).clamp(r.top() + 12.0, r.bottom() - 10.0));
                            al.anchor_size(anchor, g.size() + vec2(6.0, 2.0))
                        };
                        let bg0 = make_bg(al0, dy0);
                        let (al1, dy1) = alt_align(al0);
                        let bg1 = make_bg(al1, dy1);
                        let chosen_bg = if !placed_labels.iter().any(|p| p.intersects(bg0.expand2(vec2(3.0, 2.0)))) {
                            Some(bg0)
                        } else if !placed_labels.iter().any(|p| p.intersects(bg1.expand2(vec2(3.0, 2.0)))) {
                            Some(bg1)
                        } else {
                            None
                        };
                        if let Some(bg) = chosen_bg {
                            placed_labels.push(bg);
                            ui.painter().rect_filled(bg, 3.0, theme::BG.gamma_multiply(0.88));
                            ui.painter().galley(pos2(bg.left() + 3.0, bg.top() + 1.0), g, theme::TEXT_2);
                        }
                    }
                    let resp = ui.interact(Rect::from_center_size(pp, vec2(14.0, 14.0)), ui.scope_id().with(("pt", ci, pi)), egui::Sense::click_and_drag())
                        .on_hover_text(format!("{} (drag to adjust, right-click to remove)", db_text(*db)));
                    if resp.secondary_clicked() {
                        *act = Act::RemovePoint(ci, pi);
                    } else if resp.drag_started() {
                        m.drag = Some(Drag::Point(ci, pi));
                        m.drag_undo_saved = false;
                    }
                }
            }
            if m.tool == Tool::Select && selected && c.src_bar > 0.0 {
                // the music before the block's start that could be pulled out: a hatched, dashed strip
                let w = (c.src_bar.min(6.0) as f32 * ppb).min(r.left() - lane_x0);
                if w > 4.0 {
                    let sr = Rect::from_min_max(pos2(r.left() - w, r.top()), pos2(r.left(), r.bottom()));
                    let mut x = sr.left() - sr.height();
                    while x < sr.right() {
                        let (a, b) = (pos2(x.max(sr.left()), if x < sr.left() { sr.bottom() - (sr.left() - x) } else { sr.bottom() }), pos2((x + sr.height()).min(sr.right()), if x + sr.height() > sr.right() { sr.bottom() - (sr.right() - x) } else { sr.top() }));
                        ui.painter().line_segment([a, b], egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xAA, 0xB0, 0xBB, 50)));
                        x += 10.0;
                    }
                    ui.painter().extend(egui::Shape::dashed_line(&[sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom(), sr.left_top()], egui::Stroke::new(1.0, theme::LINE2), 4.0, 3.0));
                    ui.painter().text(sr.center(), egui::Align2::CENTER_CENTER, "more of the track", egui::FontId::proportional(9.5), theme::GREY);
                }
            }
            if m.tool == Tool::Select && selected {
                // white edge handles with a grip line
                for x in [r.left(), r.right() - 9.0] {
                    let hr = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(9.0, r.height() - 8.0));
                    ui.painter().rect_filled(hr, 2.0, Color32::WHITE);
                    ui.painter().vline(hr.center().x, hr.top() + 6.0..=hr.bottom() - 6.0, egui::Stroke::new(1.0, Color32::from_rgb(0x55, 0x58, 0x60)));
                }
                // MSH-017: the label of the block being edited, "bars 33-64 · 32 bars"
                let label = format!("bars {}\u{2013}{} \u{00B7} {} bars", c.pos.round() as i64 + 1, (c.pos + c.len).round() as i64, c.len.round() as i64);
                let g = ui.painter().layout_no_wrap(label, egui::FontId::proportional(10.5), Color32::WHITE);
                let tag = Rect::from_center_size(pos2(r.center().x, r.top() + 14.0), g.size() + vec2(10.0, 4.0));
                if tag.width() + 24.0 < r.width() {
                    ui.painter().rect_filled(tag, 3.0, Color32::from_rgb(0x0B, 0x0C, 0x0F));
                    ui.painter().galley(tag.center() - g.size() / 2.0, g, Color32::WHITE);
                }
            }
            let resp = ui.interact(r, ui.scope_id().with(("clip", ci)), egui::Sense::click_and_drag());
            if resp.clicked() {
                m.sel = Some(ci);
                if m.tool == Tool::Split {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        *act = Act::Split(ci, ((pp.x - lane_x0) / ppb) as f64);
                    }
                } else if m.tool == Tool::Volume {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let fx = ((pp.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64;
                        let curve_h = (r.height() - 26.0).max(10.0) as f64;
                        let db = (((r.bottom() - 6.0 - pp.y) as f64 / curve_h) * 30.0 - 24.0).clamp(-24.0, 6.0);
                        // a point near an existing one is the same point
                        if !c.points.iter().any(|p| ((p.0 as f32 * r.width()) - fx as f32 * r.width()).abs() < 7.0) {
                            *act = Act::AddPoint(ci, fx, db - c.level_db);
                        }
                    }
                }
            }
            if m.tool == Tool::Select && resp.drag_started() && m.drag.is_none() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    m.sel = Some(ci);
                    m.drag_undo_saved = false;
                    let bar_at = ((pp.x - lane_x0) / ppb) as f64;
                    m.drag = Some(if pp.x - r.left() < 10.0 {
                        Drag::Left(ci, c.clone())
                    } else if r.right() - pp.x < 10.0 {
                        Drag::Right(ci, c.clone())
                    } else {
                        Drag::Move(ci, c.pos, bar_at)
                    });
                }
            }
            let _ = pointer;
        }
        if solo_dimmed {
            ui.painter().rect_filled(area, 0.0, Color32::from_rgba_unmultiplied(0x12, 0x12, 0x14, 110));
        }
    }

    fn mashup_apply(&mut self, ui: &mut egui::Ui, m: &mut Mashup, act: Act, lane_x0: f32, ppb: f32) {
        // a drag in progress
        if let Some(d) = m.drag.take() {
            let down = ui.input(|i| i.pointer.primary_down());
            let pp = ui.input(|i| i.pointer.interact_pos());
            if down {
                if let Some(pp) = pp {
                    if !m.drag_undo_saved && !matches!(d, Drag::LoopRange(_) | Drag::LoopEdge(_)) {
                        m.push_undo();
                        m.drag_undo_saved = true;
                    }
                    let bar = ((pp.x - lane_x0) / ppb) as f64;
                    match &d {
                        Drag::Move(ci, start, grab) => {
                            m.p.move_clip(*ci, start + (bar - grab));
                        }
                        Drag::Left(ci, orig) => {
                            m.p.trim_left(*ci, orig, bar);
                        }
                        Drag::Right(ci, orig) => {
                            m.p.trim_right(*ci, orig, bar);
                        }
                        Drag::Point(ci, pi) => {
                            if let Some(c) = m.p.clips.get(*ci).cloned() {
                                let r_left = lane_x0 + c.pos as f32 * ppb;
                                let r_w = c.len as f32 * ppb;
                                let fx = ((pp.x - r_left) / r_w).clamp(0.0, 1.0) as f64;
                                // the vertical position gives the level: the lane height is the same for every block
                                let lane_top = ui.input(|i| i.pointer.hover_pos()).map(|p| p.y).unwrap_or(pp.y);
                                let _ = lane_top;
                                if let Some(cc) = m.p.clips.get_mut(*ci) {
                                    if let Some(pt) = cc.points.get_mut(*pi) {
                                        pt.0 = fx;
                                        pt.1 = pt.1 + (ui.input(|i| i.pointer.delta().y) as f64) * -(30.0 / (LANE_H as f64 - 18.0));
                                        pt.1 = pt.1.clamp(-24.0 - c.level_db, 6.0 - c.level_db);
                                    }
                                    cc.points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                                }
                            }
                        }
                        Drag::LoopRange(anchor_bar) => {
                            let max_b = m.p.bars();
                            let b_cur = bar.round().clamp(0.0, max_b);
                            let (a, b) = if b_cur >= *anchor_bar {
                                (*anchor_bar, b_cur.max(*anchor_bar + 1.0).min(max_b))
                            } else {
                                (b_cur, (*anchor_bar).max(b_cur + 1.0).min(max_b))
                            };
                            m.loop_bars = Some((a, b));
                            m.looping = true;
                            self.sync_mashup_loop(m);
                        }
                        Drag::LoopEdge(is_start) => {
                            let max_b = m.p.bars();
                            if let Some((la, lb)) = m.loop_bars {
                                let b_cur = bar.round().clamp(0.0, max_b);
                                let next = if *is_start {
                                    (b_cur.min(lb - 1.0).max(0.0), lb)
                                } else {
                                    (la, b_cur.max(la + 1.0).min(max_b))
                                };
                                m.loop_bars = Some(next);
                                self.sync_mashup_loop(m);
                            }
                        }
                    }
                }
                m.drag = Some(d);
                if !matches!(m.drag, Some(Drag::LoopRange(_) | Drag::LoopEdge(_))) {
                    m.dirty = true;
                }
            } else if !matches!(d, Drag::LoopRange(_) | Drag::LoopEdge(_)) {
                m.dirty = true;
            }
        }
        match act {
            Act::None => {}
            Act::Toggle(t, s, mute) => {
                m.push_undo();
                let list = if mute { &mut m.p.muted } else { &mut m.p.soloed };
                if let Some(i) = list.iter().position(|x| *x == (t, s)) {
                    list.remove(i);
                } else {
                    list.push((t, s));
                }
                m.dirty = true;
            }
            Act::Split(ci, bar) => {
                m.push_undo();
                if m.p.split(ci, bar) {
                    m.sel = Some(ci);
                    m.dirty = true;
                }
            }
            Act::AddPoint(ci, fx, db) => {
                m.push_undo();
                if m.p.add_point(ci, fx, db) {
                    m.dirty = true;
                }
            }
            Act::RemovePoint(ci, pi) => {
                m.push_undo();
                if m.p.remove_point(ci, pi) {
                    m.dirty = true;
                }
            }
        }
    }

    fn mashup_selection_buttons(&mut self, ui: &mut egui::Ui, m: &mut Mashup) {
        let Some(ci) = m.sel else { return };
        let b = |ui: &mut egui::Ui, t: &str| ui.add(egui::Button::new(RichText::new(t).size(11.5)).corner_radius(6.0).min_size(vec2(0.0, 26.0))).clicked();
        // Right-to-left order places Delete rightmost so narrow viewports truncate the label first, never clipping buttons.
        if b(ui, "Delete") {
            m.push_undo();
            m.p.clips.remove(ci);
            m.sel = None;
            m.dirty = true;
            return;
        }
        if b(ui, "Repeat") {
            m.push_undo();
            mashup_repeat(m, ci);
        }
        if b(ui, "Copy") {
            m.push_undo();
            mashup_copy(m, ci);
        }
        if b(ui, "Loop \u{00D7}4") {
            m.push_undo();
            mashup_loop(m, ci, 4);
        }
        if b(ui, "Split at playhead") {
            let bar = m.last_pos_bar;
            m.push_undo();
            if m.p.split(ci, bar) {
                m.dirty = true;
            }
        }
    }

    fn mashup_panel(&mut self, ui: &mut egui::Ui, m: &mut Mashup, side: Rect) {
        ui.painter().rect_filled(side, 0.0, theme::BOARD_PANEL);
        ui.painter().vline(side.left(), side.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        if !m.panel_open {
            if ui.put(Rect::from_min_size(pos2(side.left() + 8.0, side.top() + 8.0), vec2(24.0, 24.0)), egui::Button::new("\u{2039}")).on_hover_text("Open panel (Ctrl+B)").clicked() {
                m.panel_open = true;
            }
            return;
        }
        let inner = side.shrink2(vec2(17.0, 12.0));
        // Reserve bottom space when a rendered track card is present so it is always unclipped & visible
        let render_reserve = if m.rendered.is_some() { 154.0 } else { 0.0 };
        let scroll_rect = Rect::from_min_max(
            inner.min,
            pos2(inner.right(), (inner.bottom() - render_reserve).max(inner.top() + 80.0)),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
            let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
            // screenshot hook: CRATE_SHOT_MASHUP_SCROLL=<pixels> scrolls the right panel
            if let Some(y) = std::env::var("CRATE_SHOT_MASHUP_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                area = area.vertical_scroll_offset(y);
            }
            area.show(ui, |ui| {
                ui.set_width(inner.width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SELECTED CLIP").size(10.5).color(theme::GREY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let col_r = ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)");
                        super::shot_hover_tip(ui.ctx(), col_r.rect, "collapse", &["MSH-044"], "Collapse panel (Ctrl+B)");
                        if col_r.clicked() {
                            m.panel_open = false;
                        }
                    });
                });
                let sel = m.sel.and_then(|i| m.p.clips.get(i).cloned().map(|c| (i, c)));
                if let Some((ci, c)) = sel {
                    let t = m.p.tracks.get(c.track).cloned();
                    let tt = t.as_ref().map(|t| t.title.clone()).unwrap_or_default();
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("{tt} \u{00B7} {}", c.stem.name())).font(theme::semibold(15.0)).color(theme::TEXT));
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let kv = |ui: &mut egui::Ui, k: &str, v: String| {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(vec2(102.0, 15.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                            });
                            ui.label(RichText::new(v).size(12.0).color(theme::TEXT));
                        });
                    };
                    let seg = c.len / c.loops.max(1) as f64;
                    kv(ui, "Source", tt.clone());
                    kv(ui, "Section", format!("{} of the track", bars_text(c.src_bar, c.src_bar + seg)));
                    kv(ui, "Position", format!("{} in the mashup", bars_text(c.pos, c.end())));
                    kv(ui, "Loop", format!("\u{00D7}{}", c.loops));
                    if let Some(t) = &t {
                        let pct = if t.bpm > 0.0 { (m.p.tempo / t.bpm - 1.0) * 100.0 } else { 0.0 };
                        kv(ui, "Tempo", format!("project {:.2} ({:+.1}%)", m.p.tempo, pct));
                        let sh = mashup::key_shift(&t.key, &m.p.key);
                        kv(ui, "Key shift", if sh == 0 { format!("0 ({} matches)", crate::keys::show(&m.p.key)) } else { format!("{sh:+}") });
                    }
                    let mut clip_gain_val = c.level_db;
                    let mut clip_gain_reset = false;
                    let mut pitch_val = c.pitch_st;
                    let mut formant_val = c.formant_preserve;
                    let mut pitch_reset = false;
                    let mut custom_rate = c.rate_override.is_some();
                    let mut rate_val = c.rate_override.unwrap_or(1.0);
                    let mut clip_gain_drag_start = false;
                    let mut clip_gain_changed = false;
                    let mut pitch_changed = false;
                    let mut rate_changed = false;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(vec2(102.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new("Clip Gain").size(12.0).color(theme::GREY));
                        });
                        let dv = ui.add(
                            egui::DragValue::new(&mut clip_gain_val)
                                .range(-24.0..=6.0)
                                .speed(0.2)
                                .custom_formatter(|v, _| if v.abs() < 0.05 { "0 dB".into() } else { format!("{v:+.1} dB") }),
                        );
                        if dv.drag_started() {
                            clip_gain_drag_start = true;
                        }
                        if dv.changed() {
                            clip_gain_changed = true;
                        }
                        if clip_gain_val.abs() > 0.05 && ui.small_button("0").on_hover_text("Reset clip gain to 0 dB").clicked() {
                            clip_gain_reset = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(vec2(102.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new("Pitch shift").size(12.0).color(theme::GREY));
                        });
                        let pv = ui.add(egui::DragValue::new(&mut pitch_val).range(-12.0..=12.0).speed(0.25).suffix(" st"));
                        if pv.drag_started() {
                            m.push_undo();
                        }
                        if pv.changed() {
                            pitch_changed = true;
                        }
                        if ui.checkbox(&mut formant_val, "Formant").on_hover_text("Preserve vocal and instrument formants while pitch shifting").changed() {
                            m.push_undo();
                            pitch_changed = true;
                        }
                        if pitch_val.abs() > 0.01 && ui.small_button("0").on_hover_text("Reset pitch").clicked() {
                            pitch_reset = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(vec2(102.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new("Rate override").size(12.0).color(theme::GREY));
                        });
                        if ui.checkbox(&mut custom_rate, "").on_hover_text("Override playback speed for this clip").changed() {
                            m.push_undo();
                            rate_changed = true;
                        }
                        if custom_rate {
                            let rv = ui.add(egui::DragValue::new(&mut rate_val).range(0.5..=2.0).speed(0.01).suffix("\u{00D7}"));
                            if rv.drag_started() {
                                m.push_undo();
                            }
                            if rv.changed() {
                                rate_changed = true;
                            }
                        } else {
                            ui.label(RichText::new("Project tempo").size(11.5).color(theme::GREY));
                        }
                    });
                    if clip_gain_drag_start || clip_gain_reset {
                        m.push_undo();
                    }
                    if clip_gain_changed || clip_gain_reset {
                        if let Some(cc) = m.p.clips.get_mut(ci) {
                            cc.level_db = if clip_gain_reset { 0.0 } else { clip_gain_val };
                            m.dirty = true;
                        }
                    }
                    if pitch_reset {
                        m.push_undo();
                        if let Some(cc) = m.p.clips.get_mut(ci) {
                            cc.pitch_st = 0.0;
                            m.dirty = true;
                        }
                    } else if pitch_changed {
                        if let Some(cc) = m.p.clips.get_mut(ci) {
                            cc.pitch_st = pitch_val;
                            cc.formant_preserve = formant_val;
                            m.dirty = true;
                        }
                    }
                    if rate_changed {
                        if let Some(cc) = m.p.clips.get_mut(ci) {
                            cc.rate_override = if custom_rate { Some(rate_val) } else { None };
                            m.dirty = true;
                        }
                    }
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        ui.spacing_mut().button_padding = vec2(10.0, 4.0);
                        if ui.add(egui::Button::new(RichText::new("Trim to selection").size(12.0))).clicked() {
                            // the block is cut to the section the playhead sits in: its start moves to the playhead's bar
                            let bar = m.last_pos_bar.floor();
                            if bar > c.pos && bar < c.end() {
                                m.push_undo();
                                let d = bar - c.pos;
                                if let Some(cc) = m.p.clips.get_mut(ci) {
                                    let orig = cc.clone();
                                    cc.pos = bar;
                                    cc.src_bar += d;
                                    cc.len -= d;
                                    cc.points = mashup::remap_clip_points(&orig, cc.pos, cc.len);
                                    m.dirty = true;
                                }
                            }
                        }
                        if ui.add(egui::Button::new(RichText::new("Loop \u{00D7}4").size(12.0))).clicked() {
                            m.push_undo();
                            mashup_loop(m, ci, 4);
                        }
                        if ui.add(egui::Button::new(RichText::new("Copy").size(12.0))).clicked() {
                            m.push_undo();
                            mashup_copy(m, ci);
                        }
                        if ui.add(egui::Button::new(RichText::new("Repeat").size(12.0))).clicked() {
                            m.push_undo();
                            mashup_repeat(m, ci);
                        }
                    });
                    ui.add_space(6.0);
                    egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let cur_pts = m.p.clips.get(ci).map(|cc| cc.points.clone()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("VOLUME CURVE \u{00B7} {} POINTS", cur_pts.len())).size(10.5).color(theme::GREY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Reset to flat").size(11.0))).clicked() {
                                m.push_undo();
                                if let Some(cc) = m.p.clips.get_mut(ci) {
                                    cc.points.clear();
                                    m.dirty = true;
                                }
                            }
                            if ui.add(egui::Button::new(RichText::new("+ Point").size(11.0))).clicked() {
                                m.push_undo();
                                let fx = ((m.last_pos_bar - c.pos) / c.len.max(1.0)).clamp(0.0, 1.0);
                                let fx = if cur_pts.iter().any(|p| (p.0 - fx).abs() < 0.02) { 0.5 } else { fx };
                                if m.p.add_point(ci, fx, 0.0) {
                                    m.dirty = true;
                                }
                            }
                            if self.shot.is_none() && std::env::var_os("CRATE_SHOT_MASHUP_SAMPLE").is_none() {
                                if ui.add(egui::Button::new(RichText::new("Assist\u{2026}").size(11.0))).on_hover_text("Import Combine Assist curve preset JSON").clicked() {
                                    m.assist_import = Some(AssistImportDlg::new());
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let mut remove_idx: Option<usize> = None;
                    for (pi, (x, db)) in cur_pts.iter().enumerate() {
                        let bar = (c.pos + c.len * x).clamp(c.pos, c.end());
                        let mut edit_db = *db;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("bar {:.1}", bar + 1.0)).size(11.5).color(theme::GREY));
                            let dv = ui.add(egui::DragValue::new(&mut edit_db).range(-24.0..=6.0).speed(0.2).suffix(" dB"));
                            if dv.drag_started() {
                                m.push_undo();
                            }
                            if dv.changed() {
                                if let Some(pt) = m.p.clips.get_mut(ci).and_then(|cc| cc.points.get_mut(pi)) {
                                    pt.1 = edit_db.clamp(-24.0 - c.level_db, 6.0 - c.level_db);
                                    m.dirty = true;
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("\u{00D7}").on_hover_text("Delete volume point").clicked() {
                                    remove_idx = Some(pi);
                                }
                            });
                        });
                    }
                    if let Some(pi) = remove_idx {
                        m.push_undo();
                        if m.p.remove_point(ci, pi) {
                            m.dirty = true;
                        }
                    }
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new("Each block has its own curve. Drag a point on the block, or change it here.").size(11.5).color(theme::GREY)).wrap());
                    });
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new("Each clip follows the project tempo and key. Override stretch or key shift here when a clip needs its own.").size(11.0).color(theme::GREY)).wrap());
                } else {
                    ui.add_space(8.0);
                    super::empty_state::empty_box(ui, "Click a block on the timeline to see its details");
                }
                if let Some(compat) = mashup::score_project_compatibility(&m.p, &m.audio) {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(theme::BOARD_PANEL)
                        .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                        .corner_radius(10.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("STEM COMPATIBILITY").size(10.5).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    compat_badge_ui(ui, &compat, None);
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "Harmonic {}% \u{00B7} Vocal/Bass {}% \u{00B7} Tempo {}%",
                                    compat.harmonic_score, compat.spectral_score, compat.tempo_score
                                ))
                                .size(11.5)
                                .color(theme::TEXT_2),
                            );
                            if let Some(h) = &compat.hint {
                                ui.add_space(2.0);
                                ui.add(egui::Label::new(RichText::new(h.as_str()).size(11.0).color(theme::WARN_TEXT)).wrap());
                            }
                        });
                }
                ui.add_space(8.0);
            });
        });

        if let Some(r) = &m.rendered {
            let card_rect = Rect::from_min_max(
                pos2(inner.left(), (scroll_rect.bottom() + 8.0).min(inner.bottom() - 40.0)),
                inner.max,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                let ok = r.error.is_none();
                egui::Frame::new()
                    .fill(if ok { theme::OK_FILL } else { theme::DANGER_FILL })
                    .stroke(egui::Stroke::new(1.0, if ok { theme::OK_LINE } else { theme::DANGER_LINE }))
                    .corner_radius(10.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(e) = &r.error {
                            ui.add(egui::Label::new(RichText::new(format!("The render did not finish: {e}")).size(12.0).color(theme::TEXT)).wrap());
                        } else {
                            ui.add(egui::Label::new(RichText::new("\u{2713} After Render: added to Library as a new track").font(theme::semibold(12.0)).color(theme::OK_TEXT)).wrap());
                            ui.add_space(2.0);
                            ui.add(egui::Label::new(RichText::new(r.title.as_str()).font(theme::semibold(13.0)).color(theme::TEXT)).wrap());
                            ui.add_space(2.0);
                            ui.add(egui::Label::new(RichText::new("It has its own metadata, stems, preparation and cues, like any song. The project file stays reopenable.").size(11.0).color(theme::GREY)).wrap());
                            ui.add_space(6.0);
                            let (sep_r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
                            ui.painter().hline(sep_r.x_range(), sep_r.center().y, egui::Stroke::new(1.0, theme::OK_LINE.gamma_multiply(0.6)));
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                                if ui.add(egui::Button::new(RichText::new("Open in Library").size(12.0)).corner_radius(6.0).min_size(vec2(114.0, 26.0))).clicked() {
                                    if let Some(u) = r.uid {
                                        m.pending = Some(PendingAction::SelectInLibrary(u));
                                    } else {
                                        self.page = Page::Library;
                                    }
                                }
                                let can = can_make_stems();
                                if ui.add_enabled(can || r.uid.is_some(), egui::Button::new(RichText::new("Prepare").font(theme::semibold(12.0)).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(6.0).min_size(vec2(76.0, 26.0))).clicked() {
                                    if let Some(u) = r.uid {
                                        m.pending = Some(PendingAction::PrepareInCrate { uid: u, path: m_path_of(r) });
                                    } else {
                                        self.mashup_prepare_rendered(m_path_of(r));
                                    }
                                }
                            });
                        }
                    });
            });
        }
    }

    fn mashup_prepare_rendered(&mut self, path: Option<String>) {
        if let Some(p) = path {
            if let Ok(j) = start_stem_job(usize::MAX, &p) {
                // the separation runs on its own; the new track's stems appear in Harvesta's store
                std::mem::forget(j);
            }
        }
    }

    fn mashup_picker(&mut self, ctx: &egui::Context, m: &mut Mashup) {
        let Some(mut pk) = m.picker.take() else { return };
        let mut keep = true;
        let mut pick: Option<combine_library::api::Row> = None;
        if pk.asked.as_deref() != Some(pk.text.as_str()) {
            if let Ok(l) = &self.library {
                pk.rows = crate::related::search(&l.handle, &pk.text, 40);
            }
            pk.asked = Some(pk.text.clone());
        }
        let mut suggested: Vec<(u32, combine_library::api::Row)> = Vec::new();
        if pk.text.trim().is_empty() {
            if let (Some(seed), Ok(l)) = (m.p.tracks.first(), &self.library) {
                let all_rows = crate::related::cached_rows(&l.handle);
                for match_row in crate::related::suggest(&all_rows, &seed.uid, seed.bpm, &seed.key, 5) {
                    if !m.p.tracks.iter().any(|x| x.uid == match_row.uid) {
                        if let Some(full_row) = all_rows.iter().find(|r| r.uid == match_row.uid) {
                            suggested.push((match_row.percent, full_row.clone()));
                        }
                    }
                }
            }
        }
        egui::Window::new("mashup-picker").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([520.0, 0.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(12.0).inner_margin(16.0)).show(ctx, |ui| {
            ui.label(RichText::new("Add track from the Library").size(15.0).color(theme::TEXT));
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut pk.text).hint_text("Search title or artist").desired_width(f32::INFINITY));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                if !suggested.is_empty() {
                    ui.label(RichText::new("HARMONIC & TEMPO MATCHES").size(10.5).color(theme::ACCENT));
                    let seed_ref = m.p.tracks.first().map(|s| (s.bpm, s.key.as_str()));
                    for (pct, r) in &suggested {
                        let compat_tag = seed_ref
                            .and_then(|(sb, sk)| mashup::score_metadata_compatibility(sb, sk, &[], r.bpm.unwrap_or(0.0), r.key.as_deref().unwrap_or(""), &[]))
                            .map(|c| {
                                if c.severity == mashup::ClashSeverity::Clean {
                                    format!(" [{}% {}]", c.score, c.severity.mashup_label())
                                } else {
                                    format!(" [{}]", c.badge)
                                }
                            })
                            .unwrap_or_default();
                        let line = format!("{pct}%{compat_tag}  \u{00B7}  {}  \u{00B7}  {}  \u{00B7}  {:.0} BPM  {}", r.title.as_deref().unwrap_or(""), r.artist.as_deref().unwrap_or(""), r.bpm.unwrap_or(0.0), crate::keys::show(r.key.as_deref().unwrap_or("")));
                        if ui.add(egui::Button::new(RichText::new(line).size(12.5).color(theme::TEXT)).fill(Color32::TRANSPARENT).min_size(vec2(ui.available_width(), 26.0))).clicked() {
                            pick = Some(r.clone());
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("ALL LIBRARY TRACKS").size(10.5).color(theme::GREY));
                }
                let seed_ref = m.p.tracks.first().map(|s| (s.bpm, s.key.as_str()));
                for r in &pk.rows {
                    let compat_tag = seed_ref
                        .and_then(|(sb, sk)| mashup::score_metadata_compatibility(sb, sk, &[], r.bpm.unwrap_or(0.0), r.key.as_deref().unwrap_or(""), &[]))
                        .map(|c| {
                            if c.severity == mashup::ClashSeverity::Clean {
                                format!("  [{}% {}]", c.score, c.severity.mashup_label())
                            } else {
                                format!("  [{}]", c.badge)
                            }
                        })
                        .unwrap_or_default();
                    let line = format!("{}  \u{00B7}  {}  \u{00B7}  {:.0} BPM  {}{}", r.title.as_deref().unwrap_or(""), r.artist.as_deref().unwrap_or(""), r.bpm.unwrap_or(0.0), crate::keys::show(r.key.as_deref().unwrap_or("")), compat_tag);
                    if ui.add(egui::Button::new(RichText::new(line).size(12.5)).fill(Color32::TRANSPARENT).min_size(vec2(ui.available_width(), 26.0))).clicked() {
                        pick = Some(r.clone());
                    }
                }
                if pk.rows.is_empty() {
                    ui.label(RichText::new("Nothing found").size(12.0).color(theme::GREY));
                }
            });
            ui.add_space(8.0);
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        if let Some(r) = pick {
            // adding goes through the state's own slot, so it is put back first
            let held = std::mem::take(m);
            STATE.with(|s| *s.borrow_mut() = Some(held));
            self.mashup_add_row(&r);
            if let Some(back) = STATE.with(|s| s.borrow_mut().take()) {
                *m = back;
            }
            return;
        }
        if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            m.picker = Some(pk);
        }
    }

    fn mashup_reset_project(&mut self, m: &mut Mashup, proj: Project) {
        if self.pre.uid == Some(MASHUP_PRE_UID) {
            self.pre.stop();
        }
        m.jobs.clear();
        m.loading.clear();
        m.audio.clear();
        m.no_stems.clear();
        m.collapsed.clear();
        m.mix_job = None;
        m.render_job = None;
        m.pending = None;
        m.looping = false;
        m.loop_bars = None;
        m.sel = None;
        m.drag = None;
        m.rendered = None;
        m.status = None;
        m.last_pos_bar = 0.0;
        m.tempo_text = format!("{:.2} BPM", proj.tempo);
        m.p = proj;
        m.dirty = true;
        for (i, t) in m.p.tracks.iter().enumerate() {
            m.audio.push(None);
            m.loading.push(start_load(i, t.clone(), m.p.clone()));
        }
    }

    fn mashup_project_picker(&mut self, ctx: &egui::Context, m: &mut Mashup) {
        let Some(mut pp) = m.proj_picker.take() else { return };
        let mut keep = true;
        let mut chosen: Option<std::path::PathBuf> = None;
        let mut new_proj = false;
        egui::Window::new("mashup-projects").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([460.0, 0.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(12.0).inner_margin(16.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Saved mashups").size(15.0).color(theme::TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("+ New empty").size(12.0))).clicked() {
                        new_proj = true;
                        keep = false;
                    }
                    if ui.add(egui::Button::new(RichText::new("Import Assist JSON\u{2026}").size(12.0))).clicked() {
                        m.assist_import = Some(AssistImportDlg::new());
                        keep = false;
                    }
                });
            });
            ui.add_space(8.0);
            if let Some(err) = &pp.error {
                ui.label(RichText::new(err).size(12.0).color(theme::DANGER_LINE));
                ui.add_space(4.0);
            }
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                if pp.items.is_empty() {
                    ui.label(RichText::new("No saved .mashup files yet in Mashups folder.").size(12.0).color(theme::GREY));
                } else {
                    for (name, path) in &pp.items {
                        if ui.add(egui::Button::new(RichText::new(name).size(12.5)).fill(Color32::TRANSPARENT).min_size(vec2(ui.available_width(), 26.0))).clicked() {
                            chosen = Some(path.clone());
                        }
                    }
                }
            });
            ui.add_space(8.0);
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        if new_proj {
            self.mashup_reset_project(m, Project::new());
            return;
        }
        if let Some(path) = chosen {
            match mashup::load(&path) {
                Ok(proj) => {
                    self.mashup_reset_project(m, proj);
                    m.status = Some(format!("Opened {}", path.display()));
                    return;
                }
                Err(e) => pp.error = Some(format!("Could not open {}: {e}", path.display())),
            }
        }
        if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            m.proj_picker = Some(pp);
        }
    }

    fn apply_assist_preset_to_mashup(&mut self, m: &mut Mashup, preset: &mashup::AssistMashupPreset, draft: &mashup::AssistSmartSetDraft) -> usize {
        if m.p.tracks.is_empty() && !draft.gig_order.is_empty() {
            if let Ok(lib) = &self.library {
                let rows = crate::related::cached_rows(&lib.handle);
                let held = std::mem::take(m);
                STATE.with(|s| *s.borrow_mut() = Some(held));
                for item in draft.gig_order.iter().take(2) {
                    if let Some(row) = rows.iter().find(|r| {
                        r.title.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&item.title))
                            && (item.artist.is_empty()
                                || r.artist.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&item.artist)))
                    }) {
                        self.mashup_add_row(row);
                    }
                }
                if let Some(back) = STATE.with(|s| s.borrow_mut().take()) {
                    *m = back;
                }
            }
        }
        let updated = mashup::apply_assist_curve_preset(&mut m.p, preset, None);
        m.dirty = true;
        updated
    }

    fn import_assist_smart_set_into_gigs(&mut self, draft: &mashup::AssistSmartSetDraft) -> Result<(i64, usize), String> {
        self.ensure_gigs();
        let rows = self
            .library
            .as_ref()
            .ok()
            .map(|l| crate::related::cached_rows(&l.handle))
            .unwrap_or_default();
        let store = self
            .gigs
            .as_mut()
            .ok_or_else(|| "Gigs database is not open".to_string())?;
        let res = store.import_assist_smart_set(None, draft, |item| {
            rows.iter()
                .find(|r| {
                    r.title.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&item.title))
                        && (item.artist.is_empty()
                            || r.artist.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&item.artist)))
                })
                .map(|r| crate::gigs::ListTrack {
                    record: r.uid,
                    title: r.title.clone().unwrap_or_else(|| item.title.clone()),
                    artist: r.artist.clone().unwrap_or_else(|| item.artist.clone()),
                    key: r.key.clone().unwrap_or_else(|| item.key.clone()),
                    bpm: r.bpm.or(item.bpm),
                    secs: r.length_s,
                    path: r.path.clone().unwrap_or_default(),
                })
        })?;
        self.gig_list = store.list().unwrap_or_default();
        self.gig_tracks = store.track_counts();
        Ok(res)
    }

    fn mashup_assist_import_dialog(&mut self, ctx: &egui::Context, m: &mut Mashup) {
        let Some(mut dlg) = m.assist_import.take() else { return };
        let mut keep = true;
        let mut apply_curve = false;
        let mut create_gig = false;

        egui::Window::new("assist-import-dlg")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size([560.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(12.0)
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Import Combine Assist Draft / Curve Preset").size(15.0).color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Browse JSON\u{2026}").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Combine Assist JSON", &["json"])
                                .pick_file()
                            {
                                match std::fs::read_to_string(&path) {
                                    Ok(raw) => {
                                        dlg.json_text = raw;
                                        dlg.parse_now();
                                    }
                                    Err(e) => dlg.error = Some(format!("Read failed: {e}")),
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Paste Combine Assist SmartSetMashupPlanner JSON or a MashupCurvePreset JSON:")
                        .size(11.5)
                        .color(theme::GREY),
                );
                ui.add_space(4.0);
                let te = egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut dlg.json_text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .font(egui::FontId::monospace(10.5)),
                    )
                });
                if te.inner.changed() {
                    dlg.parse_now();
                }

                if let Some(ref err) = dlg.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(Color32::from_rgb(0xF2, 0x8B, 0x82)));
                }

                if let Some(ref draft) = dlg.parsed {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Parsed: {} ({} Gig Order tracks, {} Mashup curve presets)",
                            draft.title,
                            draft.gig_order.len(),
                            draft.presets.len()
                        ))
                        .size(12.0)
                        .color(theme::OK_TEXT),
                    );
                    if !draft.presets.is_empty() {
                        ui.add_space(4.0);
                        egui::ComboBox::from_id_salt("assist_preset_pick")
                            .selected_text(
                                draft
                                    .presets
                                    .get(dlg.selected_preset)
                                    .map(|p| p.name.as_str())
                                    .unwrap_or("Preset"),
                            )
                            .width(480.0)
                            .show_ui(ui, |ui| {
                                for (idx, p) in draft.presets.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut dlg.selected_preset,
                                        idx,
                                        format!(
                                            "{} ({} bars, swap bar {:.1}, duck {:.1} dB)",
                                            p.name, p.transition_bars, p.bass_swap_bar, p.vocal_duck_db
                                        ),
                                    );
                                }
                            });
                    }
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let has_preset = dlg.parsed.as_ref().is_some_and(|d| !d.presets.is_empty());
                    let has_gig = dlg.parsed.as_ref().is_some_and(|d| !d.gig_order.is_empty());
                    if ui
                        .add_enabled(
                            has_preset,
                            egui::Button::new("Apply Curve to Mashup").fill(theme::ACCENT),
                        )
                        .clicked()
                    {
                        apply_curve = true;
                    }
                    if ui
                        .add_enabled(has_gig, egui::Button::new("Create Gig from Smart Set"))
                        .clicked()
                    {
                        create_gig = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            keep = false;
                        }
                    });
                });
            });

        if apply_curve {
            if let Some(ref draft) = dlg.parsed {
                if let Some(preset) = draft.presets.get(dlg.selected_preset).cloned() {
                    let n = self.apply_assist_preset_to_mashup(m, &preset, draft);
                    m.status = Some(format!(
                        "Applied Assist preset '{}' across {n} Bass/Vocal clips",
                        preset.name
                    ));
                    keep = false;
                }
            }
        } else if create_gig {
            if let Some(ref draft) = dlg.parsed {
                match self.import_assist_smart_set_into_gigs(draft) {
                    Ok((_, count)) => {
                        m.status = Some(format!(
                            "Created Gig '{}' with {count} Smart Order tracks",
                            draft.title
                        ));
                        keep = false;
                    }
                    Err(e) => dlg.error = Some(e),
                }
            }
        }

        if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            m.assist_import = Some(dlg);
        }
    }

    fn sync_mashup_loop(&mut self, m: &Mashup) {
        if m.looping {
            if let Some((a, b)) = m.loop_bars.filter(|(a, b)| b > a) {
                let bar_ms = mashup::bar_seconds(m.p.tempo) * 1000.0;
                self.pre.set_loop_ms(Some(a * bar_ms), Some(b * bar_ms));
                return;
            }
        }
        self.pre.set_loop_ms(None, None);
    }

    /// Play the mix (all lanes), or the first pair only on a background worker thread.
    fn mashup_play(&mut self, ctx: &egui::Context, m: &mut Mashup, pair: bool) {
        if self.pre.gig_lock.load(std::sync::atomic::Ordering::Relaxed) {
            m.status = Some("Playback is off while a gig is on.".into());
            return;
        }
        let pos = m.last_pos_bar * mashup::bar_seconds(m.p.tempo);
        if !m.dirty && m.last_mix_pair == pair && self.pre.uid == Some(MASHUP_PRE_UID) && (self.pre.position().is_some() || self.pre.loading()) {
            self.sync_mashup_loop(m);
            self.pre.seek_or_queue(pos);
            if !self.pre.playing() && !self.pre.loading() {
                self.pre.resume();
            }
            m.status = None;
            return;
        }
        if m.mix_job.is_some() {
            return;
        }
        self.pre.stop();
        let proj = m.p.clone();
        let audio = m.audio.clone();
        let (tx, rx) = channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let only: Option<&dyn Fn(&Clip) -> bool> = if pair { Some(&|c: &Clip| c.track < 2) } else { None };
            let data = mashup::mix(&proj, &audio, only);
            let _ = tx.send(Ok(data));
            ctx2.request_repaint();
        });
        m.mix_job = Some(MixJob { rx, seek_s: pos, pair });
        m.status = Some("Mixing preview\u{2026}".into());
    }

    fn mashup_render(&mut self, ctx: &egui::Context, m: &mut Mashup) {
        if m.render_job.is_some() {
            return;
        }
        let title = mashup::render_title(&m.p);
        let Ok(l) = &self.library else {
            m.rendered = Some(Rendered { title, uid: None, path: None, error: Some("no library".into()) });
            return;
        };
        let handle = l.handle.clone();
        let dir = self.dir.clone();
        let proj = m.p.clone();
        let audio = m.audio.clone();
        let progress = Arc::new(Mutex::new((0.0f32, "Starting render\u{2026}".to_string())));
        let prog_bg = Arc::clone(&progress);
        let (tx, rx) = channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let res = mashup::render_into_library_with_progress(&handle, &dir, &proj, &audio, |frac, stage| {
                if let Ok(mut g) = prog_bg.lock() {
                    g.0 = frac;
                    g.1 = stage.to_string();
                }
                ctx2.request_repaint();
            });
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
        m.render_job = Some(RenderJob { rx, progress, title });
    }
}

fn m_path_of(r: &Rendered) -> Option<String> {
    r.path.as_ref().map(|p| p.display().to_string())
}

/// Real stereo peak-envelope levels `(left, right)` in `0.0..=1.0` for a track stem lane,
/// computed read-only from decoded stem audio.
fn lane_stereo_level(p: &Project, audio: &[Option<TrackAudio>], ti: usize, s: Stem, pos_bar: f64, playing: bool) -> (f32, f32) {
    if !p.audible(ti, s) {
        return (0.0, 0.0);
    }
    let Some(Some(au)) = audio.get(ti) else {
        return (0.0, 0.0);
    };
    let samples = &au.stems[s.idx()];
    let total_frames = samples.len() / 2;
    let bar_f = mashup::bar_seconds(p.tempo) * mashup::SR as f64;
    let lane_db = p.lane_gain_db(ti, s);
    let window_stereo = |start_frame: usize, len_frames: usize, gain: f32| -> (f32, f32) {
        if total_frames == 0 || len_frames == 0 {
            return (0.0, 0.0);
        }
        let end = (start_frame + len_frames).min(total_frames);
        if start_frame >= end {
            return (0.0, 0.0);
        }
        let (mut l, mut r) = (0.0f32, 0.0f32);
        let step = ((end - start_frame) / 256).max(1);
        let mut f = start_frame;
        while f < end {
            l = l.max(samples[f * 2].abs());
            r = r.max(samples[f * 2 + 1].abs());
            f += step;
        }
        ((l * gain).clamp(0.0, 2.0), (r * gain).clamp(0.0, 2.0))
    };
    if let Some(c) = p.clips.iter().find(|c| c.track == ti && c.stem == s && pos_bar >= c.pos && pos_bar < c.end()) {
        let rel = (pos_bar - c.pos).max(0.0);
        let seg = (c.len / c.loops.max(1) as f64).max(1e-6);
        let within = rel % seg;
        let frame = ((au.first_beat * mashup::SR as f64) + (c.src_bar + within) * bar_f).max(0.0) as usize;
        let gain = 10f32.powf(((c.db_at((rel / c.len.max(1e-6)).clamp(0.0, 1.0)) + lane_db) as f32) / 20.0);
        return window_stereo(frame, mashup::ENV_FRAMES.saturating_mul(2), gain);
    }
    if playing {
        return (0.0, 0.0);
    }
    let mut best = (0.0f32, 0.0f32);
    for c in p.clips.iter().filter(|c| c.track == ti && c.stem == s) {
        let seg = (c.len / c.loops.max(1) as f64).max(0.0);
        let start = ((au.first_beat * mashup::SR as f64) + c.src_bar * bar_f).max(0.0) as usize;
        let span = (seg * bar_f).max(1.0) as usize;
        let gain = 10f32.powf(((c.level_db + lane_db) as f32) / 20.0);
        let (l, r) = window_stereo(start, span, gain);
        best.0 = best.0.max(l);
        best.1 = best.1.max(r);
    }
    best
}

fn mashup_loop(m: &mut Mashup, ci: usize, n: u32) {
    if let Some(c) = m.p.clips.get_mut(ci) {
        c.loops = if c.loops == n { 1 } else { n };
        m.dirty = true;
    }
}

fn mashup_copy(m: &mut Mashup, ci: usize) {
    if let Some(c) = m.p.clips.get(ci).cloned() {
        let mut d = c.clone();
        d.copy = true;
        d.pos = c.end();
        let base = c.label.trim();
        let root = if base.is_empty() { c.stem.name() } else { base };
        d.label = if root.ends_with(" (copy)") {
            root.to_string()
        } else {
            format!("{root} (copy)")
        };
        m.p.clips.push(d);
        m.sel = Some(m.p.clips.len() - 1);
        m.dirty = true;
    }
}

/// Repeat: the same block again right after itself (a real repeat, not marked as a copy).
fn mashup_repeat(m: &mut Mashup, ci: usize) {
    if let Some(c) = m.p.clips.get(ci).cloned() {
        let mut d = c.clone();
        d.pos = c.end();
        m.p.clips.push(d);
        m.sel = Some(m.p.clips.len() - 1);
        m.dirty = true;
    }
}

enum Act {
    None,
    Toggle(usize, Stem, bool),
    Split(usize, f64),
    AddPoint(usize, f64, f64),
    RemovePoint(usize, usize),
}

impl Default for Mashup {
    fn default() -> Mashup {
        Mashup::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_stereo_level_reflects_decoded_stems_and_mute() {
        let mut p = Project::new();
        p.tempo = 120.0;
        p.add_track(MTrack { uid: [1; 16], title: "T".into(), path: String::new(), bpm: 120.0, key: "8A".into(), first_beat: 0.0 });
        p.clips.push(Clip {
            track: 0,
            stem: Stem::Drums,
            src_bar: 0.0,
            pos: 0.0,
            len: 4.0,
            loops: 1,
            copy: false,
            label: String::new(),
            level_db: 0.0,
            points: Vec::new(),
            pitch_st: 0.0,
            formant_preserve: false,
            rate_override: None,
        });
        let frames = (mashup::bar_seconds(120.0) * 4.0 * mashup::SR as f64) as usize;
        let mut drums = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            drums.push(0.8);
            drums.push(0.4);
        }
        let empty = std::sync::Arc::new(Vec::new());
        let au = TrackAudio {
            stems: [empty.clone(), std::sync::Arc::new(drums), empty.clone(), empty],
            first_beat: 0.0,
            env: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            profile: mashup::StemProfile::default(),
        };
        let audio = vec![Some(au)];

        let (l, r) = lane_stereo_level(&p, &audio, 0, Stem::Drums, 1.0, true);
        assert!((l - 0.8).abs() < 0.02, "left peak {l}");
        assert!((r - 0.4).abs() < 0.02, "right peak {r}");

        p.muted.push((0, Stem::Drums));
        assert_eq!(lane_stereo_level(&p, &audio, 0, Stem::Drums, 1.0, true), (0.0, 0.0));
    }

    #[test]
    fn collapsible_tracks_and_loop_bars_state_work() {
        let mut st = Mashup::new();
        st.looping = true;
        st.loop_bars = Some((4.0, 12.0));
        assert!(st.looping);
        assert_eq!(st.loop_bars, Some((4.0, 12.0)));
        assert!(!st.collapsed.contains(&0));
        st.collapsed.insert(0);
        assert!(st.collapsed.contains(&0));
        st.collapsed.remove(&0);
        assert!(!st.collapsed.contains(&0));
    }

    #[test]
    fn mashup_sample_renders_compatibility_badge_in_strip_and_inspector() {
        let dir = std::env::temp_dir().join(format!("crate-mashup-compat-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        STATE.with(|s| *s.borrow_mut() = Some(Mashup::sample()));

        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 800.0)));
        let mut out = ctx.run_ui(input, |ui| {
            app.mashup_ui(ui);
        });
        out.textures_delta.clear();
        let mut texts = Vec::new();
        for cs in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        assert!(texts.iter().any(|t| t == "STEM COMPATIBILITY"), "missing inspector compatibility header: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("% Match") || t.contains("% Caution") || t.contains("% Clash")), "missing compatibility badge: {texts:?}");

        STATE.with(|s| *s.borrow_mut() = None);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mashup_page_imports_assist_smart_set_and_curve_preset_into_mashup_and_gigs() {
        let dir = std::env::temp_dir().join(format!("crate-mashup-assist-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let mut m = Mashup::sample();

        let json = r#"{
            "schema": "combine.assist.draft.v1",
            "draft_id": "draft-smart-set-mashup-01b",
            "pipeline": "smart_set_mashup_planner",
            "title": "Assist Smart Set & Curve",
            "read_only_verified": true,
            "summary": "2 tracks",
            "operations": [],
            "payload": {
                "gig_order": [
                    { "slot": 1, "id": 1, "title": "Sample track 03", "artist": "Artist 03", "bpm": 124.0, "key": "8A" },
                    { "slot": 2, "id": 2, "title": "Sample track 12", "artist": "Artist 12", "bpm": 123.0, "key": "8A" }
                ],
                "mashup_presets": [
                    {
                        "preset_id": "mashup-1-2",
                        "name": "Harmonic Stem Lock (8A)",
                        "transition_bars": 8,
                        "bass_swap_bar": 4.0,
                        "vocal_duck_db": -3.5,
                        "hpf_sweep_hz": 180.0,
                        "curve_points": [
                            { "bar": 0.0, "deck_a_bass": 1.0, "deck_b_bass": 0.0, "deck_a_vocal": 1.0, "deck_b_vocal": 0.15, "crossfader": -1.0 },
                            { "bar": 4.0, "deck_a_bass": 0.1, "deck_b_bass": 0.95, "deck_a_vocal": 0.55, "deck_b_vocal": 0.9, "crossfader": 0.0 },
                            { "bar": 8.0, "deck_a_bass": 0.0, "deck_b_bass": 1.0, "deck_a_vocal": 0.0, "deck_b_vocal": 1.0, "crossfader": 1.0 }
                        ]
                    }
                ]
            }
        }"#;

        let draft = mashup::parse_assist_smart_set_json(json).unwrap();
        let updated = app.apply_assist_preset_to_mashup(&mut m, &draft.presets[0], &draft);
        assert!(updated >= 4, "expected Bass/Vocal clips updated, got {updated}");
        assert!(m.dirty);

        let (_gig_id, count) = app.import_assist_smart_set_into_gigs(&draft).unwrap();
        assert_eq!(count, 2);
        assert!(app.gig_list.iter().any(|g| g.name == "Assist Smart Set & Curve"));

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
