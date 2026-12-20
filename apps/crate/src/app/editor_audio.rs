//! Q-55e: the Editor's audio mode (EDT-007..016, 030, 037, 091..105): select a range, cut, copy, paste, delete, trim, silence, fades, gain, normalise, tempo, pitch,
//! reverse, noise reduction, de-click and spectral repair, with a history. The song is decoded for this window only; nothing is ever written to the music file:
//! "Save as new file" writes a WAV in Crate's `Edits` folder and adds it to the library as a new track (the cues and the grid follow the edits when that box is ticked).
use super::CrateApp;
use crate::audio_edit::{self as ae, Effect, Level, Session};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

const BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
const SEL_FILL: Color32 = Color32::from_rgb(0x24, 0x30, 0x3F);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SelTool {
    Range,
    Bars,
}

/// The effects remaining in the dedicated bottom Edit audio tab (Level/Fade/Normalise/Gain live in Gain & EQ).
const LIST: [(&str, &[&str]); 2] = [
    ("TIME AND PITCH", &["Tempo", "Pitch", "Reverse"]),
    ("REPAIR", &["Noise reduction", "De-click", "Spectral repair"]),
];

struct Params {
    fade_in: f32,
    fade_out: f32,
    smooth: bool,
    peak: f32,
    lufs: f32,
    gain: f32,
    tempo: f32,
    quality: Level,
    semis: i32,
    formants: bool,
    nr_db: f32,
    nr_sens: Level,
    dc: Level,
    sr_db: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { fade_in: 2.0, fade_out: 4.0, smooth: true, peak: -1.0, lufs: -14.0, gain: 1.5, tempo: 0.0, quality: Level::High, semis: 0, formants: true, nr_db: -12.0, nr_sens: Level::Medium, dc: Level::Medium, sr_db: -18.0 }
    }
}

type Decode = Arc<Mutex<Option<Result<(u32, Vec<f32>), String>>>>;
type SaveJob = Arc<Mutex<Option<Result<String, String>>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveFmt {
    Wav16,
    Wav24,
    Mp3_320,
}

impl SaveFmt {
    fn ext(self) -> &'static str {
        match self {
            SaveFmt::Wav16 | SaveFmt::Wav24 => "wav",
            SaveFmt::Mp3_320 => "mp3",
        }
    }
}

struct Aud {
    uid: [u8; 16],
    on: bool,
    ses: Option<Session>,
    decode: Option<Decode>,
    /// the selection in ms
    sel: Option<(f64, f64)>,
    tool: SelTool,
    snap: bool,
    follow: bool,
    effect: &'static str,
    p: Params,
    menu: Option<egui::Pos2>,
    ext_menu: Option<egui::Pos2>,
    track_path: Option<String>,
    note: Option<String>,
    /// the waveform before the first edit, put back when everything is undone
    orig_wave: Option<(f64, Vec<[f32; 6]>, u32)>,
    /// the revision of the song the player holds, and the one now
    rev: u64,
    played_rev: u64,
    play_end: Option<f64>,
    looping: bool,
    wave_job: Option<Arc<Mutex<Option<(Vec<[f32; 6]>, Option<Vec<[u8; 16]>>)>>>>,
    save_job: Option<SaveJob>,
    /// cached Arc of `ses.data` for `rev` so per-frame zoomed waveform reads do not clone the PCM Vec
    pcm_cache: Option<(u64, Arc<Vec<f32>>)>,
    text: (String, String, u64),
    title: String,
}

thread_local! {
    static AUD: RefCell<Option<Aud>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Aud) -> R) -> Option<R> {
    AUD.with(|a| a.borrow_mut().as_mut().map(f))
}

/// Whether the Editor is in audio mode now.
pub fn active() -> bool {
    AUD.with(|a| a.borrow().as_ref().is_some_and(|a| a.on))
}

/// Whether the decoded audio session is ready in audio mode.
pub fn has_session() -> bool {
    AUD.with(|a| a.borrow().as_ref().is_some_and(|a| a.on && a.ses.is_some()))
}

/// Shared read-only reference to the current edited audio session PCM `(sr, interleaved_stereo)` when audio mode is active.
pub fn session_pcm() -> Option<(u32, Arc<Vec<f32>>)> {
    with(|a| {
        if !a.on {
            return None;
        }
        let s = a.ses.as_ref()?;
        let arc = match &a.pcm_cache {
            Some((rev, arc)) if *rev == a.rev => Arc::clone(arc),
            _ => {
                let arc = Arc::new(s.data.clone());
                a.pcm_cache = Some((a.rev, Arc::clone(&arc)));
                arc
            }
        };
        Some((s.sr, arc))
    })
    .flatten()
}

/// The edits made and not saved as a new file.
pub fn unsaved() -> usize {
    with(|a| a.ses.as_ref().map_or(0, |s| s.unsaved())).unwrap_or(0)
}

/// The Editor closed on another song, or closed: the session goes.
pub fn forget() {
    AUD.with(|a| *a.borrow_mut() = None);
}

pub enum HeaderAct {
    Discard,
    SaveMenu(egui::Pos2),
    OpenExternal(String, String),
    ExternalPicker(egui::Pos2),
    NoExternalEditor(egui::Pos2),
}

fn clock3(ms: f64) -> String {
    let t = ms.max(0.0).round() as u64;
    format!("{}:{:02}.{:03}", t / 60_000, (t / 1000) % 60, t % 1000)
}

fn parse_clock(s: &str) -> Option<f64> {
    let s = s.trim();
    let (m, rest) = match s.split_once(':') {
        Some((m, r)) => (m.trim().parse::<f64>().ok()?, r),
        None => (0.0, s),
    };
    Some((m * 60.0 + rest.trim().parse::<f64>().ok()?) * 1000.0)
}

fn icon_btn(ui: &mut egui::Ui, glyph: &str, tip: &str, on: bool, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 30.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let fill = if on { SEL_FILL } else if resp.hovered() && enabled { theme::BOARD_RAISE } else { Color32::TRANSPARENT };
    ui.painter().rect(rect, 6.0, fill, if on { egui::Stroke::new(1.0, BLUE) } else { egui::Stroke::NONE }, egui::StrokeKind::Inside);
    let col = if enabled { theme::TEXT } else { theme::GREY.gamma_multiply(0.6) };
    if let Some(d) = tool_path(tip) {
        // EDT-011: the board's SVG icon, 16 px from its 24 x 24 viewBox, 1.8 stroke
        let k = 16.0 / 24.0;
        let o = rect.center() - egui::vec2(8.0, 8.0);
        for l in path_lines(d) {
            ui.painter().add(egui::Shape::line(l.into_iter().map(|(x, y)| o + egui::vec2(x * k, y * k)).collect(), egui::Stroke::new(1.8 * k, col)));
        }
    } else {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(14.0), col);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    resp.on_hover_text(tip)
}

fn sep(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 30.0), egui::Sense::hover());
    ui.painter().vline(r.center().x, r.y_range().shrink(5.0), egui::Stroke::new(1.0, theme::LINE2));
}

pub(super) fn set_active(on: bool) {
    with(|a| a.on = on);
}

impl CrateApp {
    /// "Edit audio": the song is decoded (read only) and the audio mode opens.
    pub(super) fn aud_enter(&mut self, uid: [u8; 16], path: Option<String>, title: String) {
        let keep = AUD.with(|a| a.borrow().as_ref().is_some_and(|a| a.uid == uid));
        if keep {
            with(|a| a.on = true);
            return;
        }
        let decode: Decode = Arc::new(Mutex::new(None));
        let mut a = Aud { uid, on: true, ses: None, decode: None, sel: None, tool: SelTool::Range, snap: true, follow: true, effect: "Tempo", p: Params::default(), menu: None, ext_menu: None, track_path: path.clone(), note: None, orig_wave: None, rev: 0, played_rev: u64::MAX, play_end: None, looping: false, wave_job: None, save_job: None, pcm_cache: None, text: (String::new(), String::new(), u64::MAX), title };
        if self.shot.is_some() && std::env::var_os("CRATE_SHOT_EDITOR_AUDIO").is_some() {
            // test render only: a song of 365 s kept at 100 frames a second, with the board's four steps done
            let data: Vec<f32> = (0..36_500).flat_map(|i| [((i as f32) * 0.05).sin() * 0.3, ((i as f32) * 0.05).sin() * 0.3]).collect();
            let mut s = Session::new(100, data);
            s.apply(&Effect::FadeIn { secs: 2.0, smooth: true }, Some((0, 200)));
            s.copy(9_000, 10_084);
            s.delete(9_000, 10_084, "Cut 1:30-1:40 (repeated bar)");
            s.apply(&Effect::Normalise { peak_db: -1.0, lufs: -14.0 }, None);
            a.ses = Some(s);
            a.sel = Some((0.30 * 365_000.0, 0.55 * 365_000.0));
            // CRATE_SHOT_EDITOR_EFFECT=<name> picks the effect (EDT-094..103)
            if let Ok(e) = std::env::var("CRATE_SHOT_EDITOR_EFFECT") {
                if let Some(n) = LIST.iter().flat_map(|(_, items)| items.iter()).find(|n| n.eq_ignore_ascii_case(&e)) {
                    a.effect = *n;
                }
            }
        } else if let Some((sr, pcm)) = self.editor_wave.as_ref().and_then(|w| w.pcm.lock().unwrap().clone()) {
            a.ses = Some(Session::new(sr, pcm.as_ref().clone()));
        } else if let Some(p) = path.filter(|p| !p.is_empty()) {
            let out = decode.clone();
            std::thread::spawn(move || {
                let r = combine_wave::decode_file(std::path::Path::new(&p), combine_wave::Timeline::Traktor).map(|d| (d.sr, d.data));
                *out.lock().unwrap() = Some(r);
            });
            a.decode = Some(decode);
        } else {
            a.note = Some("This song has no file to edit.".into());
        }
        AUD.with(|s| *s.borrow_mut() = Some(a));
    }

    /// Inline header row inside the bottom Edit audio tab (`Editing audio · N changes | Open in <Editor> ▾ | Discard | Save as new file ▾`).
    pub(super) fn aud_inline_header(&mut self, ui: &mut egui::Ui) -> Option<HeaderAct> {
        let mut act = None;
        let n = unsaved();
        let detected = cached_detected_editors(ui.ctx());
        let prefs = crate::prefs_store::Prefs::load(&self.dir);
        let pref_name = prefs.get("external_editor", "").trim().to_string();
        let pref_path = prefs.get("external_editor_path", "").trim().to_string();
        let resolved: Option<(String, String)> = if !pref_path.is_empty() && std::path::Path::new(&pref_path).is_file() {
            let nm = if pref_name.is_empty() {
                std::path::Path::new(&pref_path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("External Editor")
                    .to_string()
            } else {
                pref_name.clone()
            };
            Some((nm, pref_path.clone()))
        } else if !pref_name.is_empty() {
            detected
                .iter()
                .find(|(nm, _)| nm.eq_ignore_ascii_case(&pref_name))
                .map(|(nm, p)| (nm.clone(), p.clone()))
        } else if detected.len() == 1 {
            Some(detected[0].clone())
        } else {
            None
        };
        let btn_label = match &resolved {
            Some((nm, _)) => format!("Open in {nm} \u{25BE}"),
            None => "Open in Audacity \u{25BE}".to_string(),
        };
        let tip = match &resolved {
            Some((nm, _)) => format!("Open track in {nm} (click \u{25BE} or right-click to switch external editor)"),
            None if detected.len() > 1 => "Multiple editors detected — click to pick your external editor".to_string(),
            None => "Your chosen external editor, set in Preferences (none detected yet — click to browse)".to_string(),
        };
        ui.horizontal(|ui| {
            let text = format!("Editing audio \u{00B7} {n} change{} not saved", if n == 1 { "" } else { "s" });
            egui::Frame::new().fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                ui.label(RichText::new(text).size(11.0).color(theme::ACCENT_TEXT));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_btn = ui.add(
                    egui::Button::new(RichText::new("Save as new file \u{25BE}").font(theme::semibold(11.5)).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                        .fill(theme::ACCENT)
                        .corner_radius(5.0),
                );
                if save_btn.clicked() {
                    act = Some(HeaderAct::SaveMenu(egui::pos2(save_btn.rect.left(), save_btn.rect.bottom() + 4.0)));
                }
                if ui.add_enabled(n > 0, egui::Button::new(RichText::new("Discard").size(11.5)).corner_radius(5.0)).clicked() {
                    act = Some(HeaderAct::Discard);
                }
                let aud_btn = ui.add(
                    egui::Button::new(RichText::new(&btn_label).size(11.5).color(theme::TEXT))
                        .fill(theme::BOARD_RAISE)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(5.0),
                );
                let brect = aud_btn.rect;
                if aud_btn.secondary_clicked() {
                    act = Some(HeaderAct::ExternalPicker(egui::pos2(brect.left(), brect.bottom() + 4.0)));
                } else if aud_btn.clicked() {
                    if let Some((nm, exe)) = &resolved {
                        if detected.len() > 1 && pref_path.is_empty() && pref_name.is_empty() {
                            act = Some(HeaderAct::ExternalPicker(egui::pos2(brect.left(), brect.bottom() + 4.0)));
                        } else {
                            act = Some(HeaderAct::OpenExternal(nm.clone(), exe.clone()));
                        }
                    } else if detected.len() > 1 {
                        act = Some(HeaderAct::ExternalPicker(egui::pos2(brect.left(), brect.bottom() + 4.0)));
                    } else {
                        act = Some(HeaderAct::NoExternalEditor(egui::pos2(brect.left(), brect.bottom() + 4.0)));
                    }
                }
                let _ = aud_btn.on_hover_text(tip);
                let show_audacity_tip = std::env::var_os("CRATE_SHOT_EDITOR_TIP").is_some()
                    || matches!(std::env::var("CRATE_SHOT_HOVER").ok().as_deref(), Some("audacity" | "EDT-006"));
                if show_audacity_tip {
                    let shot_tip = "Your chosen external editor, set in Preferences";
                    let g = ui.painter().layout_no_wrap(shot_tip.to_string(), egui::FontId::proportional(12.0), theme::TEXT);
                    let tw = g.size().x + 16.0;
                    let x = brect.left().clamp(8.0, (ui.ctx().content_rect().right() - tw - 8.0).max(8.0));
                    // Anchor above the header button so the tooltip never obscures the toolbar hint row below.
                    let pos = egui::pos2(x, (brect.top() - 32.0).max(8.0));
                    egui::Area::new(egui::Id::unique("audacity-tip-layer"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(pos)
                        .interactable(false)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::new()
                                .fill(theme::BOARD_RAISE)
                                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                .corner_radius(4.0)
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(shot_tip).size(12.0).color(theme::TEXT));
                                });
                        });
                }
            });
        });
        act
    }

    pub(super) fn aud_header_act(&mut self, act: HeaderAct) {
        match act {
            HeaderAct::Discard => {
                self.pre.stop();
                let restore = with(|a| {
                    if let Some(s) = a.ses.as_mut() {
                        s.goto(0);
                        s.saved = 0;
                    }
                    a.on = false;
                    a.played_rev = u64::MAX;
                    a.sel = None;
                    a.rev += 1;
                    a.pcm_cache = None;
                    a.orig_wave.clone()
                })
                .flatten();
                if let (Some(w), Some(l)) = (restore, self.editor_wave.as_ref()) {
                    *l.result.lock().unwrap() = Some(w);
                    l.reset_spec();
                }
            }
            HeaderAct::SaveMenu(p) => with(|a| {
                a.ext_menu = None;
                a.menu = if a.menu.is_some() { None } else { Some(p) };
            })
            .unwrap_or(()),
            HeaderAct::ExternalPicker(p) => with(|a| {
                a.menu = None;
                a.ext_menu = if a.ext_menu.is_some() { None } else { Some(p) };
            })
            .unwrap_or(()),
            HeaderAct::OpenExternal(name, exe) => {
                self.launch_external_editor(&name, &exe);
            }
            HeaderAct::NoExternalEditor(p) => with(|a| {
                a.menu = None;
                a.ext_menu = Some(p);
                a.note = Some("No external audio editor detected (Audacity, REAPER, ocenaudio). Choose an editor executable or install one.".to_string());
            })
            .unwrap_or(()),
        }
    }

    fn launch_external_editor(&mut self, name: &str, exe: &str) {
        let track_path = with(|a| a.track_path.clone())
            .flatten()
            .or_else(|| {
                with(|a| a.uid).and_then(|uid| {
                    self.table
                        .rows
                        .iter()
                        .find(|r| r.uid == uid)
                        .and_then(|r| r.path.clone())
                })
            })
            .filter(|p| !p.trim().is_empty());
        let Some(track_path) = track_path else {
            with(|a| a.note = Some("This track has no audio file on disk to open.".to_string()));
            return;
        };
        match std::process::Command::new(exe).arg(&track_path).spawn() {
            Ok(_) => {
                let file_name = std::path::Path::new(&track_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&track_path);
                with(|a| {
                    a.ext_menu = None;
                    a.note = Some(format!("Opened {file_name} in {name}."));
                });
            }
            Err(e) => {
                with(|a| a.note = Some(format!("Could not launch {name}: {e}")));
            }
        }
    }

    /// The small menu under "Save as new file ▾" and external editor picker menu.
    pub(super) fn aud_menu(&mut self, ctx: &egui::Context) {
        if let Some(pos) = with(|a| a.ext_menu).flatten() {
            let detected = cached_detected_editors(ctx);
            let mut pick_editor: Option<(String, String)> = None;
            let mut browse_custom = false;
            let mut rescan = false;
            let area = egui::Area::new(egui::Id::unique("aud-ext-menu")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(236.0);
                    ui.label(RichText::new("External audio editor").size(11.0).color(theme::GREY));
                    ui.add_space(4.0);
                    if detected.is_empty() {
                        ui.label(RichText::new("No editors found automatically.").size(11.5).color(theme::WARN_TEXT));
                        ui.label(RichText::new("Install Audacity / REAPER or pick an executable below.").size(10.5).color(theme::GREY));
                    } else {
                        for (name, path) in &detected {
                            if ui.add(egui::Button::new(RichText::new(format!("Open in {name}")).size(12.0)).fill(Color32::TRANSPARENT).min_size(egui::vec2(224.0, 26.0))).clicked() {
                                pick_editor = Some((name.clone(), path.clone()));
                            }
                        }
                    }
                    ui.separator();
                    if ui.add(egui::Button::new(RichText::new("Choose executable\u{2026}").size(12.0)).fill(Color32::TRANSPARENT).min_size(egui::vec2(224.0, 24.0))).clicked() {
                        browse_custom = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Re-scan installed editors").size(11.5).color(theme::GREY)).fill(Color32::TRANSPARENT).min_size(egui::vec2(224.0, 22.0))).clicked() {
                        rescan = true;
                    }
                });
            });
            if let Some((name, path)) = pick_editor {
                let mut prefs = crate::prefs_store::Prefs::load(&self.dir);
                prefs.set("external_editor", &name);
                prefs.set("external_editor_path", &path);
                with(|a| a.ext_menu = None);
                self.launch_external_editor(&name, &path);
            } else if browse_custom {
                with(|a| a.ext_menu = None);
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Choose external audio editor")
                    .add_filter("Programs", &["exe"])
                    .pick_file()
                {
                    let name = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("External Editor")
                        .to_string();
                    let path_str = p.display().to_string();
                    let mut prefs = crate::prefs_store::Prefs::load(&self.dir);
                    prefs.set("external_editor", &name);
                    prefs.set("external_editor_path", &path_str);
                    ctx.data_mut(|d| d.remove::<Vec<(String, String)>>(egui::Id::unique("aud-detected-editors")));
                    self.launch_external_editor(&name, &path_str);
                }
            } else if rescan {
                ctx.data_mut(|d| d.remove::<Vec<(String, String)>>(egui::Id::unique("aud-detected-editors")));
            } else if ctx.input(|i| i.pointer.any_click()) && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) {
                with(|a| a.ext_menu = None);
            }
        }
        let Some(pos) = with(|a| a.menu).flatten() else { return };
        let mut chosen: Option<SaveFmt> = None;
        let busy = with(|a| a.save_job.is_some()).unwrap_or(false);
        let area = egui::Area::new(egui::Id::unique("aud-save-menu")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).inner_margin(4.0).show(ui, |ui| {
                ui.set_width(216.0);
                for (label, fmt) in [
                    ("Save as WAV \u{00B7} 16-bit", SaveFmt::Wav16),
                    ("Save as WAV \u{00B7} 24-bit", SaveFmt::Wav24),
                    ("Save as MP3 \u{00B7} 320 kbps", SaveFmt::Mp3_320),
                ] {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new(label).size(12.5)).fill(Color32::TRANSPARENT).min_size(egui::vec2(208.0, 26.0))).clicked() {
                        chosen = Some(fmt);
                    }
                }
                ui.label(RichText::new("A new file in Crate's Edits folder; the original is not touched.").size(10.5).color(theme::GREY));
            });
        });
        if let Some(fmt) = chosen {
            with(|a| a.menu = None);
            self.aud_save(ctx, fmt);
        } else if ctx.input(|i| i.pointer.any_click()) && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) {
            with(|a| a.menu = None);
        }
    }

    /// The new file: a WAV or MP3 in `Edits`, encoded on a background thread and added to the library as a track (with cues and grid mapped through the edits).
    fn aud_save(&mut self, ctx: &egui::Context, fmt: SaveFmt) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let dir = self.dir.join("Edits");
        let cues = self.panel_cues.clone();
        let grid = self.editor_grid.as_ref().and_then(|(_, g)| g.clone());
        let row = with(|a| a.uid).and_then(|u| self.table.rows.iter().find(|r| r.uid == u).cloned());
        let prep = with(|a| -> Result<(u32, Vec<f32>, Vec<combine_library::api::ImportCue>, Option<combine_library::api::ImportGrid>, combine_library::api::Row, f64), String> {
            let (Some(s), Some(row)) = (a.ses.as_ref(), row.as_ref()) else { return Err("there is nothing to save yet".into()) };
            if a.save_job.is_some() {
                return Err("a save is already in progress".into());
            }
            let mut imp_cues = Vec::new();
            let mut imp_grid = None;
            if a.follow {
                if let Some((_, cs)) = cues {
                    for c in cs {
                        let ms = c.pos_ms.or_else(|| c.pos_frames.map(|f| f as f64 * 1000.0 / s.sr as f64));
                        let Some(ms) = ms else { continue };
                        imp_cues.push(combine_library::api::ImportCue { kind: c.kind.clone(), slot: c.slot, name: c.name.clone(), pos_ms: s.map_ms(ms), len_ms: c.len_ms });
                    }
                }
                if let Some(g) = grid.as_ref() {
                    if let (Some(b), Some(ms)) = (g.bpm, g.first_ms) {
                        imp_grid = Some(combine_library::api::ImportGrid { kind: "constant".into(), bpm: b, offset_ms: s.map_ms(ms), locked: false, anchors: vec![] });
                    }
                }
            }
            Ok((s.sr, s.data.clone(), imp_cues, imp_grid, row.clone(), s.seconds()))
        });
        let (sr, data, imp_cues, imp_grid, row, secs) = match prep {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                with(|a| a.note = Some(format!("Not saved: {e}")));
                return;
            }
            None => return,
        };
        let slot: SaveJob = Arc::new(Mutex::new(None));
        let slot_out = slot.clone();
        let ctx2 = ctx.clone();
        with(|a| {
            a.save_job = Some(slot);
            a.note = Some("Saving new copy into Crate's Edits folder\u{2026}".into());
        });
        std::thread::spawn(move || {
            let res = (|| -> Result<String, String> {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let base: String = row.title.clone().unwrap_or_else(|| "track".into()).chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
                let base = if base.trim().is_empty() { "track".to_string() } else { base };
                let ext = fmt.ext();
                let mut path = dir.join(format!("{base} (edit).{ext}"));
                let mut n = 2;
                while path.exists() {
                    path = dir.join(format!("{base} (edit {n}).{ext}"));
                    n += 1;
                }
                let bytes = match fmt {
                    SaveFmt::Wav16 => ae::wav_bytes(&data, sr, 16),
                    SaveFmt::Wav24 => ae::wav_bytes(&data, sr, 24),
                    SaveFmt::Mp3_320 => mp3_bytes_320(sr, &data)?,
                };
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                let ps = path.display().to_string();
                let run = h.begin_import(combine_library::Role::Prep, "Audio edit", &ps).map_err(|e| format!("{e:?}"))?;
                let rec = combine_library::api::ImportRecord {
                    title: format!("{} (edit)", row.title.clone().unwrap_or_default()),
                    artist: row.artist.clone().unwrap_or_default(),
                    album: row.album.clone().unwrap_or_default(),
                    genre: row.genre.clone().unwrap_or_default(),
                    key: row.key.clone().unwrap_or_default(),
                    bpm: row.bpm,
                    year: row.year,
                    length_s: Some(secs),
                    comment: format!("Edited from: {}", row.title.clone().unwrap_or_default()),
                    path: ps.clone(),
                    original_path: ps.clone(),
                    cues: imp_cues,
                    grid: imp_grid,
                    ..Default::default()
                };
                h.import_records(combine_library::Role::Prep, run, vec![rec]).map_err(|e| format!("{e:?}"))?;
                Ok(ps)
            })();
            *slot_out.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            ctx2.request_repaint();
        });
    }

    /// Each frame in audio mode: the decode finishing, the waveform following the edits, the stop at the end of a played selection.
    pub(super) fn aud_tick(&mut self, ctx: &egui::Context) {
        let Some(done) = with(|a| {
            let mut got = None;
            if let Some(d) = &a.decode {
                if let Some(r) = d.lock().unwrap().take() {
                    got = Some(r);
                }
            }
            got
        })
        .flatten() else {
            self.aud_follow(ctx);
            return;
        };
        match done {
            Ok((sr, data)) => {
                let wave = self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().clone());
                with(|a| {
                    a.ses = Some(Session::new(sr, data));
                    a.decode = None;
                    a.pcm_cache = None;
                    a.orig_wave = wave;
                });
            }
            Err(e) => {
                with(|a| {
                    a.decode = None;
                    a.note = Some(format!("The song could not be read: {e}"));
                });
            }
        }
        self.aud_follow(ctx);
    }

    fn aud_follow(&mut self, ctx: &egui::Context) {
        // background save completion
        let saved = with(|a| {
            let r = a.save_job.as_ref().and_then(|j| j.lock().unwrap_or_else(|e| e.into_inner()).take());
            if r.is_some() {
                a.save_job = None;
            }
            r
        })
        .flatten();
        if let Some(res) = saved {
            match res {
                Ok(p) => {
                    with(|a| {
                        if let Some(s) = a.ses.as_mut() {
                            s.saved = s.cursor;
                        }
                        a.note = Some(format!("Saved as a new track: {p}"));
                    });
                    crate::related::forget();
                    if let Some(s) = self.source.as_ref() {
                        self.table.reset(s.as_ref());
                    }
                }
                Err(e) => {
                    with(|a| a.note = Some(format!("Not saved: {e}")));
                }
            }
        }
        // the waveform of the edited song replaces the one on screen when its job is done
        let ready = with(|a| {
            let r = a.wave_job.as_ref().and_then(|j| j.lock().unwrap().take());
            if r.is_some() {
                a.wave_job = None;
            }
            r
        })
        .flatten();
        if let (Some((w, sp)), Some(l)) = (ready, self.editor_wave.as_ref()) {
            let sr = with(|a| a.ses.as_ref().map(|s| (s.sr, s.seconds()))).flatten();
            if let Some((sr, secs)) = sr {
                *l.result.lock().unwrap() = Some((secs, w, sr));
                if let Some(g) = sp {
                    *l.spec.lock().unwrap() = Some(g);
                } else {
                    l.reset_spec();
                }
                self.ed.head_ms = self.ed.head_ms.min(secs * 1000.0);
            }
        }
        if with(|a| a.wave_job.is_some() || a.decode.is_some() || a.save_job.is_some()).unwrap_or(false) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // a played selection stops at its end (or goes round)
        let (end, looping, start) = with(|a| (a.play_end, a.looping, a.sel.map(|s| s.0))).unwrap_or((None, false, None));
        if let (Some(e), true) = (end, self.pre.playing()) {
            if self.ed.head_ms >= e {
                if looping {
                    if let Some(s) = start {
                        self.pre.seek(s / 1000.0);
                    }
                } else {
                    self.pre.stop();
                    with(|a| a.play_end = None);
                }
            }
        }
    }

    /// The waveform (and spectrogram if enabled) is worked out again from the edited song, on a thread.
    fn aud_rewave(&mut self) {
        let want_spec = self.ed.spectral;
        with(|a| {
            let Some(s) = a.ses.as_ref() else { return };
            let (sr, data) = (s.sr, s.data.clone());
            let out = Arc::new(Mutex::new(None));
            let o = out.clone();
            std::thread::spawn(move || {
                let ov = combine_wave::overview(sr, &data);
                let sp = want_spec.then(|| ae::spectrogram16(sr, &data));
                *o.lock().unwrap() = Some((ov, sp));
            });
            a.wave_job = Some(out);
            a.rev += 1;
        });
    }

    pub(super) fn aud_play(&mut self, uid: [u8; 16], from_ms: f64, to_ms: Option<f64>, looping: bool) {
        let Some((sr, need, title)) = with(|a| {
            a.play_end = to_ms;
            a.looping = looping;
            a.ses.as_ref().map(|s| (s.sr, a.played_rev != a.rev, a.title.clone()))
        })
        .flatten() else {
            return;
        };
        if need {
            let data = with(|a| a.ses.as_ref().map(|s| s.data.clone())).flatten().unwrap_or_default();
            self.pre.play_decoded(uid, title, crate::prelisten::Decoded { sr, truncated: false, data });
            with(|a| a.played_rev = a.rev);
            self.ed.pending_seek = Some(from_ms);
        } else {
            self.pre.seek(from_ms / 1000.0);
            self.pre.resume();
        }
        self.ed.head_ms = from_ms;
    }

    /// One effect (or edit) was made: the waveform and the player follow.
    fn aud_changed(&mut self) {
        self.pre.stop();
        self.aud_rewave();
    }

    fn sel_frames(&self) -> Option<(usize, usize)> {
        with(|a| {
            let s = a.ses.as_ref()?;
            let (x, y) = a.sel?;
            let f = |ms: f64| (ms / 1000.0 * s.sr as f64).round().max(0.0) as usize;
            Some((f(x), f(y))).filter(|(x, y)| y > x)
        })
        .flatten()
    }

    /// The audio tools (EDT-011..016): icon buttons in four groups and the hint at the right.
    pub(super) fn aud_toolbar(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<super::editor_view::Beats>) {
        let (has, tool, can_paste, can_undo, can_redo) = with(|a| (a.ses.is_some(), a.tool, a.ses.as_ref().is_some_and(|s| s.clip.is_some()), a.ses.as_ref().is_some_and(|s| s.cursor > 0), a.ses.as_ref().is_some_and(|s| s.cursor < s.steps.len()))).unwrap_or((false, SelTool::Range, false, false, false));
        let sel = self.sel_frames();
        let has_sel = sel.is_some() && has;
        let sr = with(|a| a.ses.as_ref().map(|s| s.sr)).flatten().unwrap_or(44_100);
        let mut act: Option<&'static str> = None;
        egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.scope(|ui| {
                    ui.set_height(30.0);
                    if icon_btn(ui, "\u{25B6}", "Play selection (Space)", false, has).clicked() {
                        act = Some("play");
                    }
                    if icon_btn(ui, "\u{21BB}", "Loop selection (L)", false, has_sel).clicked() {
                        act = Some("loop");
                    }
                    if icon_btn(ui, "\u{23EE}", "To start (Home)", false, has).clicked() {
                        act = Some("start");
                    }
                    sep(ui);
                    if icon_btn(ui, "[ ]", "Select range (S)", tool == SelTool::Range, has).clicked() {
                        act = Some("range");
                    }
                    if icon_btn(ui, "|||", "Select whole bars (B)", tool == SelTool::Bars, has && beats.is_some()).clicked() {
                        act = Some("bars");
                    }
                    if icon_btn(ui, "+", "Zoom to selection (Ctrl+E)", false, has_sel).clicked() {
                        act = Some("zoom");
                    }
                    sep(ui);
                    if icon_btn(ui, "\u{2702}", "Cut (Ctrl+X)", false, has_sel).clicked() {
                        act = Some("cut");
                    }
                    if icon_btn(ui, "Cp", "Copy (Ctrl+C)", false, has_sel).clicked() {
                        act = Some("copy");
                    }
                    if icon_btn(ui, "Pa", "Paste (Ctrl+V)", false, can_paste).clicked() {
                        act = Some("paste");
                    }
                    if icon_btn(ui, "\u{2715}", "Delete (Del)", false, has_sel).clicked() {
                        act = Some("delete");
                    }
                    if icon_btn(ui, "][", "Trim to selection (Ctrl+T)", false, has_sel).clicked() {
                        act = Some("trim");
                    }
                    if icon_btn(ui, "\u{2014}", "Silence (Ctrl+L)", false, has_sel).clicked() {
                        act = Some("silence");
                    }
                    sep(ui);
                    if icon_btn(ui, "\u{21BA}", "Undo (Ctrl+Z)", false, can_undo).clicked() {
                        act = Some("undo");
                    }
                    if icon_btn(ui, "\u{27F3}", "Redo (Ctrl+Y)", false, can_redo).clicked() {
                        act = Some("redo");
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Hover a tool for its name and key \u{00B7} Space plays \u{00B7} Ctrl+Z undoes").size(11.0).color(theme::GREY));
                });
            });
        });
        // the keys (not while a field has the keyboard)
        if ui.memory(|m| m.focused().is_none()) {
            let k = |key: egui::Key, ctrl: bool| ui.input(|i| i.key_pressed(key) && (i.modifiers.command == ctrl) && !i.modifiers.alt);
            let keys: [(egui::Key, bool, &'static str); 13] = [
                (egui::Key::Space, false, "play"),
                (egui::Key::L, false, "loop"),
                (egui::Key::Home, false, "start"),
                (egui::Key::S, false, "range"),
                (egui::Key::B, false, "bars"),
                (egui::Key::E, true, "zoom"),
                (egui::Key::X, true, "cut"),
                (egui::Key::C, true, "copy"),
                (egui::Key::V, true, "paste"),
                (egui::Key::Delete, false, "delete"),
                (egui::Key::T, true, "trim"),
                (egui::Key::Z, true, "undo"),
                (egui::Key::Y, true, "redo"),
            ];
            for (key, ctrl, name) in keys {
                if k(key, ctrl) {
                    act = Some(name);
                }
            }
            if k(egui::Key::L, true) {
                act = Some("silence");
            }
        }
        let Some(act) = act else { return };
        let head = self.ed.head_ms;
        let sel_ms = with(|a| a.sel).flatten();
        let secs = self.ed_secs_pub();
        match act {
            "play" => {
                let (from, to) = match sel_ms {
                    Some((a, b)) => (a, Some(b)),
                    None => (head, None),
                };
                if self.pre.playing() {
                    self.pre.stop();
                } else {
                    self.aud_play(uid, from, to, false);
                }
            }
            "loop" => {
                if let Some((a, b)) = sel_ms {
                    self.aud_play(uid, a, Some(b), true);
                }
            }
            "start" => {
                self.ed.head_ms = 0.0;
                self.pre.seek(0.0);
            }
            "range" => {
                with(|a| a.tool = SelTool::Range);
            }
            "bars" => {
                with(|a| a.tool = SelTool::Bars);
                if let (Some(b), Some((x, y))) = (beats, sel_ms) {
                    let bar = b.beat_ms() * 4.0;
                    let g = b.beat_time(b.downbeat);
                    let (x, y) = (g + ((x - g) / bar).floor() * bar, g + ((y - g) / bar).ceil() * bar);
                    with(|a| a.sel = Some((x.max(0.0), y.min(secs * 1000.0))));
                }
            }
            "zoom" => {
                if let (Some((x, y)), Some(b)) = (sel_ms, beats) {
                    let beats_in = (y - x) / b.beat_ms();
                    let zi = super::editor_view::ZOOMS.iter().position(|z| *z >= beats_in).unwrap_or(super::editor_view::ZOOMS.len() - 1);
                    self.ed.zoom = zi;
                    self.ed.head_ms = x + (y - x) * 0.5 - super::editor_view::ZOOMS[zi] * b.beat_ms() * 0.1;
                    self.ed.head_ms = self.ed.head_ms.max(0.0);
                }
            }
            "copy" | "cut" | "delete" | "trim" | "silence" | "paste" | "undo" | "redo" => {
                let changed = with(|a| {
                    let Some(s) = a.ses.as_mut() else { return false };
                    let (x, y) = sel.unwrap_or((0, 0));
                    match act {
                        "copy" => {
                            s.copy(x, y);
                            false
                        }
                        "cut" => s.cut(x, y),
                        "delete" => s.delete(x, y, &format!("Delete {}-{}", ae::clock(x, sr), ae::clock(y, sr))),
                        "trim" => s.trim(x, y),
                        "silence" => s.silence(x, y),
                        "paste" => {
                            let at = (head / 1000.0 * s.sr as f64) as usize;
                            s.paste(at)
                        }
                        "undo" => s.undo(),
                        _ => s.redo(),
                    }
                })
                .unwrap_or(false);
                if changed {
                    // a cut, delete or trim leaves the selection where it was cut from, or none
                    if matches!(act, "cut" | "delete" | "trim") {
                        with(|a| a.sel = None);
                    }
                    self.aud_changed();
                }
            }
            _ => {}
        }
    }

    fn ed_secs_pub(&self) -> f64 {
        self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().as_ref().map(|r| r.0)).unwrap_or(0.0)
    }

    /// Over the waveform: the blue selection (EDT-030), made by a drag on the zoomed section, its edges dragged, and drawn on the overview too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn aud_stage(&mut self, ui: &mut egui::Ui, ov_inner: egui::Rect, zr: egui::Rect, win_l: f64, ms_px: f64, secs_ms: f64, zresp: &egui::Response, beats: Option<super::editor_view::Beats>) {
        let (sel, tool, snap) = with(|a| (a.sel, a.tool, a.snap)).unwrap_or((None, SelTool::Range, true));
        let x_at = |ms: f64| zr.left() + ((ms - win_l) / ms_px) as f32;
        let ms_at = |x: f32| win_l + (x - zr.left()) as f64 * ms_px;
        let p = ui.painter().clone();
        let snapped = |ms: f64| -> f64 {
            let ms = ms.clamp(0.0, secs_ms);
            match (beats, snap || tool == SelTool::Bars) {
                (Some(b), true) if tool == SelTool::Bars => {
                    let bar = b.beat_ms() * 4.0;
                    let g = b.beat_time(b.downbeat);
                    g + ((ms - g) / bar).round() * bar
                }
                (Some(b), true) => b.snap(ms),
                _ => ms,
            }
        };
        if let Some((a, b)) = sel {
            // the overview
            let ox = |ms: f64| ov_inner.left() + (ms / secs_ms.max(1.0)).clamp(0.0, 1.0) as f32 * ov_inner.width();
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(ox(a), ov_inner.top()), egui::pos2(ox(b), ov_inner.bottom())), 0.0, Color32::from_rgba_unmultiplied(0x9C, 0xC1, 0xF5, 70));
            // the zoomed section
            let (l, r) = (x_at(a).max(zr.left()), x_at(b).min(zr.right()));
            if r > l {
                let pz = p.with_clip_rect(zr);
                let rect = egui::Rect::from_min_max(egui::pos2(l, zr.top()), egui::pos2(r, zr.bottom()));
                pz.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0x3B, 0x82, 0xF6, 56));
                pz.vline(x_at(a), zr.y_range(), egui::Stroke::new(2.0, BLUE));
                pz.vline(x_at(b), zr.y_range(), egui::Stroke::new(2.0, BLUE));
                let g = pz.layout_no_wrap("Selection \u{00B7} drag the edges".to_string(), egui::FontId::proportional(10.0), Color32::WHITE);
                let tag = egui::Rect::from_min_size(egui::pos2(l + 4.0, zr.top() + 4.0), g.size() + egui::vec2(10.0, 4.0));
                pz.rect_filled(tag, 4.0, BLUE);
                pz.galley(tag.min + egui::vec2(5.0, 2.0), g, Color32::WHITE);
            }
        }
        // a drag on empty waveform makes a selection; a drag on an edge moves that edge
        let mut moved: Option<(f64, f64)> = None;
        if let Some((a, b)) = sel {
            for (which, ms) in [(0, a), (1, b)] {
                let x = x_at(ms);
                if x < zr.left() - 6.0 || x > zr.right() + 6.0 {
                    continue;
                }
                let hit = egui::Rect::from_min_max(egui::pos2(x - 5.0, zr.top()), egui::pos2(x + 5.0, zr.bottom()));
                let resp = ui.interact(hit, ui.scope_id().with(("aud-edge", which)), egui::Sense::drag());
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let m = snapped(ms_at(pos.x));
                        moved = Some(if which == 0 { (m.min(b), b) } else { (a, m.max(a)) });
                    }
                }
            }
        }
        if moved.is_none() && zresp.drag_started() {
            if let Some(pos) = zresp.interact_pointer_pos() {
                let m = snapped(ms_at(pos.x));
                with(|a| a.text.2 = u64::MAX);
                with(|a| a.sel = Some((m, m)));
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("aud-anchor"), m));
            }
        } else if moved.is_none() && zresp.dragged() {
            if let (Some(pos), Some(anchor)) = (zresp.interact_pointer_pos(), ui.data(|d| d.get_temp::<f64>(egui::Id::unique("aud-anchor")))) {
                let m = snapped(ms_at(pos.x));
                moved = Some((anchor.min(m), anchor.max(m)));
            }
        }
        if let Some(s) = moved {
            with(|a| {
                a.sel = Some(s);
                a.text.2 = u64::MAX;
            });
        }
        // a selection of no width is none
        with(|a| {
            if let Some((x, y)) = a.sel {
                if zresp.drag_stopped() && (y - x) < 1.0 {
                    a.sel = None;
                }
            }
        });
    }

    /// The body of audio mode (EDT-091..105): the selection row, then effects, their settings and the history.
    pub(super) fn aud_body(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<super::editor_view::Beats>) {
        self.aud_tick(ui.ctx());
        let (sel, ready, note) = with(|a| (a.sel, a.ses.is_some(), a.note.clone())).unwrap_or((None, false, None));
        egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(205.0);
            // the selection row
            let mut typed: Option<(Option<f64>, Option<f64>)> = None;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Selection").size(12.0).color(theme::TEXT));
                ui.add_space(8.0);
                let (a, b) = sel.unwrap_or((0.0, 0.0));
                // the boxes follow the selection unless one is being typed in
                if !ui.memory(|m| m.focused().is_some()) {
                    with(|s| s.text = (sel.map(|x| clock3(x.0)).unwrap_or_default(), sel.map(|x| clock3(x.1)).unwrap_or_default(), 0));
                }
                let (mut t0, mut t1) = with(|s| (s.text.0.clone(), s.text.1.clone())).unwrap_or_default();
                ui.label(RichText::new("Start").size(11.0).color(theme::GREY));
                let r0 = ui.add(egui::TextEdit::singleline(&mut t0).desired_width(78.0));
                ui.label(RichText::new("End").size(11.0).color(theme::GREY));
                let r1 = ui.add(egui::TextEdit::singleline(&mut t1).desired_width(78.0));
                if r0.lost_focus() || r1.lost_focus() {
                    typed = Some((parse_clock(&t0), parse_clock(&t1)));
                }
                with(|s| s.text = (t0.clone(), t1.clone(), 0));
                ui.label(RichText::new("Length").size(11.0).color(theme::GREY));
                ui.label(RichText::new(format!("{:.3} s", (b - a) / 1000.0)).size(12.0).color(theme::TEXT));
                if let Some(bt) = beats {
                    ui.label(RichText::new(format!("= {:.1} beats", (b - a) / bt.beat_ms())).size(12.0).color(theme::TEXT_2));
                }
                ui.add_space(12.0);
                let (mut snap, mut follow) = with(|s| (s.snap, s.follow)).unwrap_or((true, true));
                ui.checkbox(&mut snap, RichText::new("Snap to beats").size(11.5));
                ui.checkbox(&mut follow, RichText::new("Cues and grid follow edits").size(11.5));
                with(|s| {
                    s.snap = snap;
                    s.follow = follow;
                });
                if ready {
                    let busy = with(|a| a.save_job.is_some()).unwrap_or(false);
                    let has_path = self.table.rows.iter().any(|r| r.uid == uid && r.path.as_deref().is_some_and(|p| !p.is_empty()));
                    let mut preview_steady = false;
                    let mut render_steady = false;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui
                            .add_enabled(!busy && has_path, egui::Button::new(RichText::new("Steady-Beat Copy").size(11.5)).corner_radius(5.0))
                            .on_hover_text("Render a lossless steady-BPM WAV copy in Crate's Edits folder (source untouched)")
                            .clicked()
                        {
                            render_steady = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("\u{25B6} Preview Steady-Beat").size(11.5)).corner_radius(5.0))
                            .on_hover_text("Preview non-destructive steady-BPM DSP conformance without saving")
                            .clicked()
                        {
                            preview_steady = true;
                        }
                    });
                    if preview_steady {
                        self.aud_steady_beat_preview(uid, beats);
                    }
                    if render_steady {
                        self.aud_steady_beat_copy(ui.ctx(), uid, beats);
                    }
                }
            });
            if let Some((x, y)) = typed {
                with(|s| {
                    let (a, b) = s.sel.unwrap_or((0.0, 0.0));
                    s.sel = Some((x.unwrap_or(a), y.unwrap_or(b)));
                    if let Some((p, q)) = s.sel {
                        s.sel = Some((p.min(q), p.max(q)));
                    }
                });
            }
            ui.add_space(6.0);
            if !ready {
                ui.label(RichText::new(note.clone().unwrap_or_else(|| "Reading the file\u{2026}".into())).size(12.0).color(theme::GREY));
                return;
            }
            let total_w = ui.available_width();
            ui.horizontal_top(|ui| {
                // EDT-093: tall enough for all ten effects and their three group labels without scrolling
                let h = 300.0;
                // effects
                ui.allocate_ui_with_layout(egui::vec2(230.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::vertical().id_salt("aud-fx").max_height(h).show(ui, |ui| {
                        ui.set_width(220.0);
                        ui.label(RichText::new("Effects").size(11.0).color(theme::GREY));
                        for (group, items) in LIST {
                            ui.label(RichText::new(group).size(9.5).color(theme::GREY));
                            for name in items {
                                let on = with(|a| a.effect == *name).unwrap_or(false);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(220.0, 22.0), egui::Sense::click());
                                if on {
                                    ui.painter().rect_filled(rect, 5.0, SEL_FILL);
                                }
                                ui.painter().circle_filled(egui::pos2(rect.left() + 10.0, rect.center().y), 3.5, if on { BLUE } else { theme::LINE2 });
                                ui.painter().text(egui::pos2(rect.left() + 22.0, rect.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(12.5), if on { theme::TEXT } else { theme::TEXT_2 });
                                if resp.clicked() {
                                    with(|a| a.effect = *name);
                                }
                            }
                        }
                    });
                });
                ui.separator();
                // settings
                ui.allocate_ui_with_layout(egui::vec2((total_w - 230.0 - 240.0 - 64.0).max(120.0), h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    self.aud_settings(ui, uid);
                });
                ui.separator();
                // history
                ui.allocate_ui_with_layout(egui::vec2(240.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    self.aud_history(ui);
                });
            });
            if let Some(n) = note {
                ui.add_space(4.0);
                ui.label(RichText::new(n).size(11.0).color(theme::WARN_TEXT));
            }
        });
    }

    fn aud_settings(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        let name = with(|a| a.effect).unwrap_or("Fade out");
        let desc = match name {
            "Fade in" => "Gradually raise the start of the selection",
            "Fade out" => "Gradually lower the end of the selection",
            "Normalise" => "Raise the level so the loudest peak hits a target",
            "Gain" => "Make the selection louder or quieter",
            "Tempo" => "Change speed, keep the pitch",
            "Pitch" => "Change pitch, keep the speed",
            "Reverse" => "Play the selection backwards",
            "Noise reduction" => "Learn a noise, then remove it",
            "De-click" => "Remove clicks and pops",
            _ => "Box a sound in the spectral view and lower it",
        };
        ui.label(RichText::new(name).size(13.0).color(theme::TEXT));
        ui.label(RichText::new(desc).size(11.0).color(theme::GREY));
        ui.add_space(4.0);
        let mut p = with(|a| std::mem::take(&mut a.p)).unwrap_or_default();
        let level = |ui: &mut egui::Ui, id: &str, v: &mut Level| {
            egui::ComboBox::from_id_salt(id).selected_text(v.name()).width(90.0).show_ui(ui, |ui| {
                for l in [Level::Low, Level::Medium, Level::High] {
                    ui.selectable_value(v, l, l.name());
                }
            });
        };
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                match name {
                    "Fade in" => {
                        ui.horizontal(|ui| {
                            ui.label("Length");
                            ui.add(egui::Slider::new(&mut p.fade_in, 0.1..=30.0).suffix(" s").fixed_decimals(1));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Curve");
                            egui::ComboBox::from_id_salt("aud-curve").selected_text(if p.smooth { "smooth" } else { "straight" }).width(90.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut p.smooth, true, "smooth");
                                ui.selectable_value(&mut p.smooth, false, "straight");
                            });
                        });
                    }
                    "Fade out" => {
                        ui.horizontal(|ui| {
                            ui.label("Length");
                            ui.add(egui::Slider::new(&mut p.fade_out, 0.1..=30.0).suffix(" s").fixed_decimals(1));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Curve");
                            egui::ComboBox::from_id_salt("aud-curve").selected_text(if p.smooth { "smooth" } else { "straight" }).width(90.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut p.smooth, true, "smooth");
                                ui.selectable_value(&mut p.smooth, false, "straight");
                            });
                        });
                    }
                    "Normalise" => {
                        ui.horizontal(|ui| {
                            ui.label("Target");
                            ui.add(egui::Slider::new(&mut p.peak, -12.0..=0.0).suffix(" dB").fixed_decimals(1));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Loudness");
                            ui.add(egui::Slider::new(&mut p.lufs, -30.0..=-6.0).suffix(" LUFS").fixed_decimals(0));
                        });
                    }
                    "Gain" => {
                        ui.horizontal(|ui| {
                            ui.label("Change");
                            ui.add(egui::Slider::new(&mut p.gain, -24.0..=24.0).suffix(" dB").custom_formatter(|v, _| format!("{v:+.1}")).custom_parser(|s| s.trim().trim_start_matches('+').parse::<f64>().ok()));
                        });
                    }
                    "Tempo" => {
                        ui.horizontal(|ui| {
                            ui.label("Change");
                            ui.add(egui::Slider::new(&mut p.tempo, -30.0..=30.0).suffix(" %").custom_formatter(|v, _| if (v - v.round()).abs() < 0.05 { format!("{}", v.round() as i64) } else { format!("{v:.1}") }));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Quality");
                            level(ui, "aud-q", &mut p.quality);
                        });
                    }
                    "Pitch" => {
                        ui.horizontal(|ui| {
                            ui.label("Semitones");
                            ui.add(egui::Slider::new(&mut p.semis, -12..=12));
                        });
                        ui.checkbox(&mut p.formants, "Keep formants");
                    }
                    "Reverse" => {
                        ui.label(RichText::new("No settings").size(11.5).color(theme::GREY));
                    }
                    "Noise reduction" => {
                        ui.horizontal(|ui| {
                            ui.label("Reduce by");
                            ui.add(egui::Slider::new(&mut p.nr_db, -40.0..=-3.0).suffix(" dB").fixed_decimals(0));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Sensitivity");
                            level(ui, "aud-nr", &mut p.nr_sens);
                        });
                    }
                    "De-click" => {
                        ui.horizontal(|ui| {
                            ui.label("Strength");
                            level(ui, "aud-dc", &mut p.dc);
                        });
                    }
                    _ => {
                        ui.horizontal(|ui| {
                            ui.label("Reduce by");
                            ui.add(egui::Slider::new(&mut p.sr_db, -40.0..=-3.0).suffix(" dB").fixed_decimals(0));
                        });
                    }
                }
            });
            // the 160 x 60 shape of the effect
            let (r, _) = ui.allocate_exact_size(egui::vec2(160.0, 60.0), egui::Sense::hover());
            ui.painter().rect(r, 6.0, theme::BG, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            shape(ui, r, name, &p);
        });
        let effect = effect_of(name, &p);
        with(|a| a.p = p);
        ui.add_space(6.0);
        let _has_sel = self.sel_frames().is_some();
        let mut preview = false;
        let mut apply = false;
        ui.horizontal(|ui| {
            preview = ui.add(egui::Button::new(RichText::new("\u{25B6} Preview").size(12.0)).min_size(egui::vec2(84.0, 28.0))).clicked();
            apply = ui.add(egui::Button::new(RichText::new("Apply to selection").font(theme::semibold(12.0)).color(Color32::from_rgb(0x12, 0x12, 0x14))).fill(theme::ACCENT).min_size(egui::vec2(140.0, 28.0))).clicked();
            ui.label(RichText::new("Applies to the selection, or the whole track if nothing is selected").size(10.5).color(theme::GREY));
        });
        if apply {
            let sel = self.sel_frames();
            let ok = with(|a| a.ses.as_mut().map(|s| s.apply(&effect, sel)).unwrap_or(false)).unwrap_or(false);
            if ok {
                self.aud_changed();
            }
        }
        if preview {
            // the effect on the selection (or the song) is played from a copy; the song is not changed
            let sel = self.sel_frames();
            let out = with(|a| a.ses.as_ref().map(|s| (s.sr, s.preview(&effect, sel)))).flatten();
            if let Some((sr, (_, _, data))) = out {
                let n = data.len() / 2;
                let secs = n as f64 / sr as f64;
                self.pre.play_decoded(uid, "Preview".into(), crate::prelisten::Decoded { sr, truncated: false, data });
                let _ = secs;
                with(|a| {
                    a.played_rev = u64::MAX;
                    a.play_end = None;
                });
                self.ed.pending_seek = Some(0.0);
            }
        }
    }

    fn aud_history(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("History").size(11.0).color(theme::GREY));
        let (steps, cursor, saved, title) = with(|a| a.ses.as_ref().map(|s| (s.steps.iter().map(|x| x.label.clone()).collect::<Vec<_>>(), s.cursor, s.saved, a.title.clone()))).flatten().unwrap_or_default();
        let mut go: Option<usize> = None;
        egui::ScrollArea::vertical().id_salt("aud-hist").max_height(150.0).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, label: &str, col: Color32, text_col: Color32| -> bool {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(200.0), 20.0), egui::Sense::click());
                ui.painter().circle_filled(egui::pos2(rect.left() + 8.0, rect.center().y), 3.5, col);
                ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), text_col);
                resp.clicked()
            };
            if row(ui, &format!("Opened {title}"), theme::GREY, theme::TEXT_2) {
                go = Some(0);
            }
            for (i, l) in steps.iter().enumerate() {
                let now = i + 1 == cursor;
                let future = i + 1 > cursor;
                if row(ui, l, if now { BLUE } else { theme::LINE2 }, if future { theme::GREY.gamma_multiply(0.6) } else { theme::TEXT }) {
                    go = Some(i + 1);
                }
            }
            if cursor != saved {
                let _ = row(ui, "Not saved yet", theme::WARN, theme::WARN_TEXT);
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Click a step to go back to it").size(10.5).color(theme::GREY));
        if let Some(n) = go {
            let changed = with(|a| a.ses.as_mut().map(|s| {
                let was = s.cursor;
                s.goto(n);
                was != s.cursor
            }))
            .flatten()
            .unwrap_or(false);
            if changed {
                self.aud_changed();
            }
        }
    }
}

impl CrateApp {
    fn aud_steady_beat_params(&self, beats: Option<super::editor_view::Beats>) -> (f64, f64, Vec<(f64, f64)>) {
        let base_bpm = beats
            .map(|b| b.bpm)
            .or_else(|| self.editor_grid.as_ref().and_then(|(_, g)| g.as_ref()).and_then(|g| g.bpm))
            .unwrap_or(120.0)
            .clamp(20.0, 400.0);
        let target_bpm = (base_bpm * 100.0).round() / 100.0;
        let markers = self.ed.extras.markers.list().to_vec();
        (target_bpm, base_bpm, markers)
    }

    fn aud_steady_beat_preview(&mut self, uid: [u8; 16], beats: Option<super::editor_view::Beats>) {
        let (target_bpm, base_bpm, markers) = self.aud_steady_beat_params(beats);
        let rendered = with(|a| {
            let s = a.ses.as_ref()?;
            let segs = ae::steady_beat_segments(base_bpm, &markers, s.frames(), s.sr);
            let data = ae::render_steady_beat_pcm(&s.data, s.sr, &segs, target_bpm);
            Some((s.sr, data))
        })
        .flatten();
        if let Some((sr, data)) = rendered {
            self.pre.play_decoded(
                uid,
                format!("Steady-Beat Preview ({target_bpm:.2} BPM)"),
                crate::prelisten::Decoded { sr, truncated: false, data },
            );
            with(|a| {
                a.played_rev = u64::MAX;
                a.play_end = None;
                a.note = Some(format!("Previewing non-destructive steady-beat DSP @ {target_bpm:.2} BPM."));
            });
            self.ed.pending_seek = Some(0.0);
        }
    }

    fn aud_steady_beat_copy(&mut self, ctx: &egui::Context, uid: [u8; 16], beats: Option<super::editor_view::Beats>) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let Some(row) = self.table.rows.iter().find(|r| r.uid == uid).cloned() else { return };
        let Some(src_str) = row.path.clone().filter(|p| !p.is_empty()) else {
            with(|a| a.note = Some("This track has no source audio file.".into()));
            return;
        };
        if with(|a| a.save_job.is_some()).unwrap_or(false) {
            return;
        }
        let (target_bpm, base_bpm, markers) = self.aud_steady_beat_params(beats);
        let first_ms = beats
            .map(|b| b.first_ms)
            .or_else(|| self.editor_grid.as_ref().and_then(|(_, g)| g.as_ref()).and_then(|g| g.first_ms))
            .unwrap_or(0.0);
        let edits_dir = self.dir.join("Edits");
        let src_path = std::path::PathBuf::from(src_str);
        let slot: SaveJob = Arc::new(Mutex::new(None));
        let slot_out = slot.clone();
        let ctx2 = ctx.clone();
        with(|a| {
            a.save_job = Some(slot);
            a.note = Some(format!("Rendering lossless Steady-Beat Copy @ {target_bpm:.2} BPM\u{2026}"));
        });
        std::thread::spawn(move || {
            let res = ae::render_steady_beat_copy(&src_path, &edits_dir, target_bpm, base_bpm, &markers).and_then(
                |(out_path, secs, _segs)| {
                    let ps = out_path.display().to_string();
                    let run = h
                        .begin_import(combine_library::Role::Prep, "Steady-Beat Copy", &ps)
                        .map_err(|e| format!("{e:?}"))?;
                    let title_base = row.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Track".into());
                    let rec = combine_library::api::ImportRecord {
                        title: format!("{title_base} (steady-beat)"),
                        artist: row.artist.clone().unwrap_or_default(),
                        album: row.album.clone().unwrap_or_default(),
                        genre: row.genre.clone().unwrap_or_default(),
                        key: row.key.clone().unwrap_or_default(),
                        bpm: Some(target_bpm),
                        year: row.year,
                        length_s: Some(secs),
                        comment: format!("Steady-beat lossless copy from: {title_base}"),
                        path: ps.clone(),
                        original_path: ps.clone(),
                        grid: Some(combine_library::api::ImportGrid {
                            kind: "constant".into(),
                            bpm: target_bpm,
                            offset_ms: first_ms,
                            locked: false,
                            anchors: vec![],
                        }),
                        ..Default::default()
                    };
                    h.import_records(combine_library::Role::Prep, run, vec![rec])
                        .map_err(|e| format!("{e:?}"))?;
                    Ok(ps)
                },
            );
            *slot_out.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            ctx2.request_repaint();
        });
    }
}

fn effect_of(name: &str, p: &Params) -> Effect {
    match name {
        "Fade in" => Effect::FadeIn { secs: p.fade_in, smooth: p.smooth },
        "Fade out" => Effect::FadeOut { secs: p.fade_out, smooth: p.smooth },
        "Normalise" => Effect::Normalise { peak_db: p.peak, lufs: p.lufs },
        "Gain" => Effect::Gain { db: p.gain },
        "Tempo" => Effect::Tempo { pct: p.tempo },
        "Pitch" => Effect::Pitch { semis: p.semis },
        "Reverse" => Effect::Reverse,
        "Noise reduction" => Effect::NoiseReduce { db: p.nr_db, sens: p.nr_sens },
        "De-click" => Effect::DeClick { strength: p.dc },
        _ => Effect::SpectralRepair { db: p.sr_db },
    }
}

/// The board's shape preview (EDT-096..103): its SVG path for each effect, drawn in the 160 x 60 box from the board's 120 x 50 viewBox.
const SHAPES: [(&str, &str); 12] = [
    ("Fade in", "M4 46 C 40 46, 80 10, 116 4"),
    ("Fade out", "M4 4 C 40 10, 80 46, 116 46"),
    ("Normalise", "M4 30 L 30 14 L 60 20 L 90 10 L 116 16"),
    ("Gain", "M4 25 L 116 25"),
    ("Tempo", "M4 40 L 116 10"),
    ("Pitch", "M4 25 C 30 5, 60 45, 116 25"),
    ("Reverse", "M116 25 L 4 25 M 14 15 L 4 25 L 14 35"),
    ("Noise reduction", "M4 25 l6 -8 l6 14 l6 -10 l6 6 l70 0"),
    ("De-click", "M4 25 L 50 25 L 54 5 L 58 45 L 62 25 L 116 25"),
    ("Spectral repair", "M20 10 h40 v30 h-40 z"),
    ("Trim", "M4 25 L 116 25"),
    ("Remove silence", "M4 25 L 116 25"),
];

/// Parse the subset of SVG path syntax the board uses (M m L l H h V v C A a z; cubics and circular arcs sampled) into polylines.
pub(super) fn path_lines(d: &str) -> Vec<Vec<(f32, f32)>> {
    let toks: Vec<String> = {
        let mut v = Vec::new();
        let mut cur = String::new();
        for ch in d.chars() {
            if ch.is_ascii_alphabetic() {
                if !cur.is_empty() { v.push(std::mem::take(&mut cur)); }
                v.push(ch.to_string());
            } else if ch == ' ' || ch == ',' {
                if !cur.is_empty() { v.push(std::mem::take(&mut cur)); }
            } else if ch == '-' && !cur.is_empty() {
                v.push(std::mem::take(&mut cur));
                cur.push(ch);
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() { v.push(cur); }
        v
    };
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let (mut x, mut y, mut start) = (0.0f32, 0.0f32, (0.0f32, 0.0f32));
    let mut i = 0;
    let num = |i: &mut usize| -> f32 { let n = toks.get(*i).and_then(|t| t.parse().ok()).unwrap_or(0.0); *i += 1; n };
    let mut cmd = ' ';
    while i < toks.len() {
        if toks[i].chars().all(|c| c.is_ascii_alphabetic()) {
            cmd = toks[i].chars().next().unwrap_or(' ');
            i += 1;
            if cmd == 'z' || cmd == 'Z' {
                if let Some(l) = out.last_mut() { l.push(start); }
                x = start.0;
                y = start.1;
                continue;
            }
        }
        let push = |out: &mut Vec<Vec<(f32, f32)>>, p: (f32, f32)| { if let Some(l) = out.last_mut() { l.push(p); } };
        match cmd {
            'M' | 'm' => {
                let (a, b) = (num(&mut i), num(&mut i));
                if cmd == 'm' { x += a; y += b; } else { x = a; y = b; }
                start = (x, y);
                out.push(vec![(x, y)]);
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' => { x = num(&mut i); y = num(&mut i); push(&mut out, (x, y)); }
            'l' => { x += num(&mut i); y += num(&mut i); push(&mut out, (x, y)); }
            'H' => { x = num(&mut i); push(&mut out, (x, y)); }
            'h' => { x += num(&mut i); push(&mut out, (x, y)); }
            'V' => { y = num(&mut i); push(&mut out, (x, y)); }
            'v' => { y += num(&mut i); push(&mut out, (x, y)); }
            'C' => {
                let (x1, y1, x2, y2, x3, y3) = (num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i));
                let (x0, y0) = (x, y);
                for s in 1..=24 {
                    let t = s as f32 / 24.0;
                    let u = 1.0 - t;
                    push(&mut out, (u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x3, u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y3));
                }
                x = x3;
                y = y3;
            }
            'A' | 'a' => {
                let (rx, _ry, _rot, large, sweep, mut ex, mut ey) = (num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i));
                if cmd == 'a' { ex += x; ey += y; }
                // circular arcs only: the centre from the two endpoints
                let (dx, dy) = ((ex - x) / 2.0, (ey - y) / 2.0);
                let d2 = (dx * dx + dy * dy).max(1e-6);
                let r = rx.max(d2.sqrt());
                let h = (r * r - d2).max(0.0).sqrt();
                let sign = if (large != 0.0) == (sweep != 0.0) { -1.0 } else { 1.0 };
                let (mx, my) = ((x + ex) / 2.0, (y + ey) / 2.0);
                let len = d2.sqrt();
                let (cx, cy) = (mx + sign * h * (-dy / len), my + sign * h * (dx / len));
                let a0 = (y - cy).atan2(x - cx);
                let mut a1 = (ey - cy).atan2(ex - cx);
                if sweep != 0.0 && a1 < a0 { a1 += std::f32::consts::TAU; }
                if sweep == 0.0 && a1 > a0 { a1 -= std::f32::consts::TAU; }
                for s in 1..=24 {
                    let a = a0 + (a1 - a0) * s as f32 / 24.0;
                    push(&mut out, (cx + r * a.cos(), cy + r * a.sin()));
                }
                x = ex;
                y = ey;
            }
            _ => { i += 1; }
        }
    }
    out
}

/// A small drawing of what the effect does, in the 160 x 60 box (the board's 120 x 50 path, a 2 px blue line).
fn shape(ui: &mut egui::Ui, r: egui::Rect, name: &str, _p: &Params) {
    let Some((_, d)) = SHAPES.iter().find(|(n, _)| *n == name) else { return };
    let to = |(x, y): (f32, f32)| egui::pos2(r.left() + x / 120.0 * r.width(), r.top() + y / 50.0 * r.height());
    for l in path_lines(d) {
        ui.painter().add(egui::Shape::line(l.into_iter().map(to).collect(), egui::Stroke::new(2.0, egui::Color32::from_rgb(0x7F, 0xB2, 0xFF))));
    }
}

/// Test renders only (EDT-030): the selection of the board, 30 % across the zoomed section and 25 % of its width.
pub fn set_sel_shot(a: f64, b: f64) {
    let _ = with(|s| s.sel = Some((a, b)));
}

/// The board's toolbar icon paths (24 x 24 viewBox, 1.8 px stroke), by the tool's name.
fn tool_path(tip: &str) -> Option<&'static str> {
    Some(match tip.split(" (").next().unwrap_or("") {
        "Play selection" => "M7 5l12 7-12 7z",
        "Loop selection" => "M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3",
        "To start" => "M6 5v14M19 5L9 12l10 7z",
        "Select range" => "M4 4h4M4 4v4M20 4h-4M20 4v4M4 20h4M4 20v-4M20 20h-4M20 20v-4",
        "Select whole bars" => "M4 6v12M10 6v12M16 6v12M22 6v12",
        "Zoom to selection" => "M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14M21 21l-5-5M8 11h6",
        "Cut" => "M6 4l12 16M18 4L6 20",
        "Copy" => "M8 8h12v12H8zM4 4h12v4",
        "Paste" => "M8 4h8v4H8zM6 6H4v14h16V6h-2",
        "Delete" => "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13",
        "Trim to selection" => "M7 4v16M17 4v16M3 12h4M17 12h4",
        "Silence" => "M4 12h16",
        "Undo" => "M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3",
        "Redo" => "M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3",
        _ => return None,
    })
}

/// Encode stereo f32 PCM at `sr` to 320 kbps MP3 using LAME (resampling to 48 kHz if `sr` is unsupported by MP3).
fn mp3_bytes_320(sr: u32, data: &[f32]) -> Result<Vec<u8>, String> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
    const SUPPORTED: [u32; 9] = [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];
    let (enc_sr, owned): (u32, Option<Vec<f32>>) = if SUPPORTED.contains(&sr) {
        (sr, None)
    } else {
        let target = 48_000u32;
        let in_frames = data.len() / 2;
        let out_frames = ((in_frames as f64) * target as f64 / sr.max(1) as f64).round() as usize;
        let mut resampled = Vec::with_capacity(out_frames * 2);
        for i in 0..out_frames {
            let pos = i as f64 * sr as f64 / target as f64;
            let i0 = (pos.floor() as usize).min(in_frames.saturating_sub(1));
            let i1 = (i0 + 1).min(in_frames.saturating_sub(1));
            let f = (pos - pos.floor()) as f32;
            resampled.push(data[i0 * 2] * (1.0 - f) + data[i1 * 2] * f);
            resampled.push(data[i0 * 2 + 1] * (1.0 - f) + data[i1 * 2 + 1] * f);
        }
        (target, Some(resampled))
    };
    let pcm = owned.as_deref().unwrap_or(data);
    let mut b = Builder::new().ok_or("the MP3 encoder could not start")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(enc_sr).map_err(|e| format!("{e:?}"))?;
    b.set_brate(Bitrate::Kbps320).map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut next_dither = || -> f32 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let a = (rng >> 40) as f32 / (1u64 << 24) as f32 - 0.5;
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let b = (rng >> 40) as f32 / (1u64 << 24) as f32 - 0.5;
        a + b
    };
    let (mut l, mut r) = (Vec::with_capacity(pcm.len() / 2), Vec::with_capacity(pcm.len() / 2));
    for f in pcm.chunks_exact(2) {
        l.push((f[0] * 32767.0 + next_dither()).round().clamp(-32768.0, 32767.0) as i16);
        r.push((f[1] * 32767.0 + next_dither()).round().clamp(-32768.0, 32767.0) as i16);
    }
    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(l.len()));
    enc.encode_to_vec(DualPcm { left: &l, right: &r }, &mut out).map_err(|e| format!("{e:?}"))?;
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| format!("{e:?}"))?;
    Ok(out)
}

fn cached_detected_editors(ctx: &egui::Context) -> Vec<(String, String)> {
    let id = egui::Id::unique("aud-detected-editors");
    if let Some(v) = ctx.data(|d| d.get_temp::<Vec<(String, String)>>(id)) {
        return v;
    }
    let found: Vec<(String, String)> = crate::prefs_store::find_editors()
        .into_iter()
        .map(|(n, p)| (n.to_string(), p))
        .collect();
    ctx.data_mut(|d| d.insert_temp(id, found.clone()));
    found
}
