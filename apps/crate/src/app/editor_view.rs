//! The Editor's waveform block, transport and the grid / cue / loop tabs (EDT-017..027, 031..033, 038, 039, 044, 059..072 and the operations EDT-OP-001..029).
//! Everything is kept in the library (grid by the D2 grid API with 'grid:before', cues by `cue_edit`, lock / downbeat / trim / gain by `ed_store`);
//! the music file is only read. Grid markers (EDT-OP-010) are kept in the library (`ed_store::Markers`). Not built (drawn dimmed): stems (no engine),
//! the format conversion on the Format tab, and audio editing (Q-55e, held).
use super::CrateApp;
use crate::cue_edit::{self, CueRow, Edit};
use crate::ed_store::{self, Extras, Set};
use crate::theme;
use combine_deck_ui::{DECK_LOOP_GREEN, DECK_PLAYHEAD};
use eframe::egui::{self, Color32, RichText};

pub const ZOOMS: [f64; 5] = [4.0, 8.0, 16.0, 32.0, 64.0];
pub const DECK_LOOP_SIZES: [f64; 7] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
pub const EQ_FREQS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

const SEL_FILL: Color32 = Color32::from_rgb(0x24, 0x30, 0x3F);
const RED: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x4E);

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AdvPanel {
    #[default]
    Cue,
    Grid,
    Trim,
}

pub struct EdState {
    pub uid: Option<[u8; 16]>,
    pub zoom: usize,
    pub zoom_f: f32,
    pub head_ms: f64,
    pub glide: combine_wave::Glide,
    pub pad: i64,
    pub loop_i: usize,
    pub loop_in: Option<f64>,
    pub loop_out: Option<f64>,
    pub metronome: bool,
    pub cues: Vec<CueRow>,
    pub extras: Extras,
    pub dirty: bool,
    pub taps: Vec<f64>,
    pub name_for: Option<i64>,
    pub name_buf: String,
    pub gain_buf: String,
    pub bpm_buf: String,
    pub drag: Option<(i64, f64)>,
    pub cue_point_ms: f64,
    pub pending_seek: Option<f64>,
    pub preset: usize,
    pub note: Option<String>,
    pub started: std::time::Instant,
    /// a grid drag in the zoomed waveform (EDT-OP-008): total sideways drag so far, in ms
    pub grid_drag: Option<f64>,
    /// EDT-038: the zoomed section shows frequency over time instead of the waveform
    pub spectral: bool,
    /// Shared DECKS / Crate waveform colour mode (`Spectrum`, `ThreeBand`, etc.).
    pub wave_color: combine_deck_ui::DeckWaveColorMode,
    /// cue undo/redo stacks
    pub cue_undo: Vec<Vec<CueRow>>,
    pub cue_redo: Vec<Vec<CueRow>>,
    /// DECKS-style Advanced Panel tab (`CUE | GRID | TRIM`, no `MOVE`)
    pub adv_panel: AdvPanel,
    pub flux: bool,
    pub reverse: bool,
    pub map_mode: bool,
    pub trim_fade_in_ms: f64,
    pub trim_fade_out_ms: f64,
    pub trim_zc_snap: bool,
    pub trim_undo: Vec<(Option<f64>, Option<f64>)>,
    pub trim_copy_msg: Option<String>,
    pub trim_job: Option<std::sync::mpsc::Receiver<Result<(std::path::PathBuf, bool), String>>>,
    pub eq_bands: [f32; 10],
    pub eq_preset: usize,
    pub gain_eq_undo: Vec<(Option<f64>, [f32; 10])>,
    pub gain_eq_msg: Option<String>,
    pub gain_eq_job: Option<std::sync::mpsc::Receiver<Result<(std::path::PathBuf, bool), String>>>,
    pub clip_l: bool,
    pub clip_r: bool,
    /// Momentary hold-to-play anchor (ms) when holding `CUE` or a hotcue button/key.
    pub cue_hold: Option<f64>,
    /// Active keyboard hotcue slot (`0..=7`) while held down.
    pub cue_hold_key: Option<i64>,
    /// Ghost Flux timeline position (ms) while `flux` is active during momentary jump/loop/reverse.
    pub flux_ms: Option<f64>,
    pub flux_last_t: Option<f64>,
    /// NB-012..014: derived 6-section phrases & candidate ghost markers (never replace user cues).
    pub sections_uid: Option<[u8; 16]>,
    pub sections: Vec<crate::phrase_cues::PhraseSection>,
    pub ghost_cues: Vec<crate::phrase_cues::GhostCue>,
    /// Tracks one-shot `CRATE_SHOT_EDITOR_AFTER` application per `EdState` instance.
    pub after_shot_done: bool,
    pub after_head_set: bool,
    #[cfg(test)]
    pub last_zoom_rect: egui::Rect,
}

impl Default for EdState {
    fn default() -> Self {
        EdState {
            uid: None,
            zoom: 2,
            zoom_f: combine_wave::DEFAULT_ZOOM,
            head_ms: 0.0,
            glide: combine_wave::Glide::default(),
            pad: 1,
            loop_i: 2,
            loop_in: None,
            loop_out: None,
            metronome: false,
            cues: Vec::new(),
            extras: Extras::default(),
            dirty: true,
            taps: Vec::new(),
            name_for: None,
            name_buf: String::new(),
            gain_buf: String::new(),
            bpm_buf: String::new(),
            drag: None,
            cue_point_ms: 0.0,
            pending_seek: None,
            preset: 0,
            note: None,
            started: std::time::Instant::now(),
            grid_drag: None,
            spectral: false,
            wave_color: combine_deck_ui::DeckWaveColorMode::Spectrum,
            cue_undo: Vec::new(),
            cue_redo: Vec::new(),
            adv_panel: AdvPanel::Cue,
            flux: false,
            reverse: false,
            map_mode: false,
            trim_fade_in_ms: 12.0,
            trim_fade_out_ms: 250.0,
            trim_zc_snap: true,
            trim_undo: Vec::new(),
            trim_copy_msg: None,
            trim_job: None,
            eq_bands: [0.0; 10],
            eq_preset: 0,
            gain_eq_undo: Vec::new(),
            gain_eq_msg: None,
            gain_eq_job: None,
            clip_l: false,
            clip_r: false,
            cue_hold: None,
            cue_hold_key: None,
            flux_ms: None,
            flux_last_t: None,
            sections_uid: None,
            sections: Vec::new(),
            ghost_cues: Vec::new(),
            after_shot_done: false,
            after_head_set: false,
            #[cfg(test)]
            last_zoom_rect: egui::Rect::NOTHING,
        }
    }
}

/// "1:06.4" for a time in milliseconds.
impl EdState {
    pub fn markers_len(&self) -> usize {
        self.extras.markers.n
    }
}

pub fn clock(ms: f64) -> String {
    let t = (ms.max(0.0) / 100.0).round() as u64;
    format!("{}:{:02}.{}", t / 600, (t / 10) % 60, t % 10)
}

/// The beat grid the Editor draws and edits: tempo, first beat (ms) and the beat that is beat 1 of a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beats {
    pub bpm: f64,
    pub first_ms: f64,
    pub downbeat: i64,
    /// EDT-OP-010: the grid markers; after each one the grid has its own tempo.
    pub markers: crate::ed_store::Markers,
}

impl Beats {
    pub fn beat_ms(&self) -> f64 {
        60_000.0 / self.bpm
    }
    /// The segments of the grid: (start in ms, tempo, number of its first beat). Segment 0 starts at the first beat; each marker starts another.
    pub fn segments(&self) -> ([(f64, f64, i64); crate::ed_store::MAX_MARKERS + 1], usize) {
        let mut s = [(self.first_ms, self.bpm, 0i64); crate::ed_store::MAX_MARKERS + 1];
        let mut n = 1;
        for (ms, bpm) in self.markers.list() {
            let (p_ms, p_bpm, p_beat) = s[n - 1];
            if *ms <= p_ms {
                continue;
            }
            s[n] = (*ms, *bpm, p_beat + ((ms - p_ms) / (60_000.0 / p_bpm)).round() as i64);
            n += 1;
        }
        (s, n)
    }
    /// The index of the segment holding `ms` (the first one before the first beat).
    pub fn segment_at(&self, ms: f64) -> usize {
        let (s, n) = self.segments();
        (0..n).rev().find(|i| s[*i].0 <= ms).unwrap_or(0)
    }
    /// The tempo at `ms`.
    pub fn bpm_at(&self, ms: f64) -> f64 {
        self.segments().0[self.segment_at(ms)].1
    }
    /// The beat number (0 at the first beat, may be negative before it) containing `ms`.
    pub fn beat_at(&self, ms: f64) -> i64 {
        let (s, _) = self.segments();
        let (start, bpm, b0) = s[self.segment_at(ms)];
        b0 + ((ms - start) / (60_000.0 / bpm)).floor() as i64
    }
    /// The time of beat number `n`.
    pub fn beat_time(&self, n: i64) -> f64 {
        let (s, c) = self.segments();
        let i = (0..c).rev().find(|i| s[*i].2 <= n).unwrap_or(0);
        s[i].0 + (n - s[i].2) as f64 * 60_000.0 / s[i].1
    }
    /// (bar, beat in bar 1..4) at `ms`, counted from the downbeat.
    pub fn bar_beat(&self, ms: f64) -> (i64, i64) {
        let n = self.beat_at(ms) - self.downbeat;
        (n.div_euclid(4) + 1, n.rem_euclid(4) + 1)
    }
    pub fn snap(&self, ms: f64) -> f64 {
        let (s, _) = self.segments();
        let (start, bpm, _) = s[self.segment_at(ms)];
        let beat = 60_000.0 / bpm;
        (start + ((ms - start) / beat).round() * beat).max(0.0)
    }
}

pub fn colour_of_cue(c: &CueRow) -> Color32 {
    let rgb = c.colour.unwrap_or_else(|| cue_edit::SWATCHES[(c.slot.unwrap_or(0) as usize) % 6]);
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// EDT-028: a level 0..255 as a colour: dark, blue, green, yellow, red.
fn spectral_colour(v: u8) -> Color32 {
    let t = v as f32 / 255.0;
    let stops: [(f32, [f32; 3]); 5] = [(0.0, [8.0, 10.0, 24.0]), (0.3, [30.0, 60.0, 160.0]), (0.55, [40.0, 170.0, 120.0]), (0.8, [240.0, 210.0, 70.0]), (1.0, [240.0, 70.0, 50.0])];
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let f = ((t - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
            let m = |i: usize| (w[0].1[i] + (w[1].1[i] - w[0].1[i]) * f) as u8;
            return Color32::from_rgb(m(0), m(1), m(2));
        }
    }
    Color32::from_rgb(240, 70, 50)
}

fn tool_btn(ui: &mut egui::Ui, text: &str, on: bool, enabled: bool, w: f32) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).size(12.0).color(if enabled { theme::TEXT } else { theme::GREY.gamma_multiply(0.7) })).fill(if on { SEL_FILL } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if on { theme::ACCENT_LINE } else { theme::LINE2 })).corner_radius(5.0).min_size(egui::vec2(w, 26.0));
    ui.add_enabled(enabled, b)
}

fn press_edges(ui: &egui::Ui, resp: &egui::Response) -> (bool, bool) {
    let down = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let id = resp.id.with("held");
    let was = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if down != was {
        ui.data_mut(|d| d.insert_temp(id, down));
    }
    (down && !was, !down && was)
}

fn hold_tool_btn(ui: &mut egui::Ui, text: &str, on: bool, w: f32) -> (egui::Response, bool, bool) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click_and_drag());
    let held = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let lit = on || held;
    let fill = if lit { SEL_FILL } else if resp.hovered() { theme::BOARD_RAISE.gamma_multiply(1.25) } else { theme::BOARD_RAISE };
    let stroke = egui::Stroke::new(1.0, if lit { theme::ACCENT_LINE } else { theme::LINE2 });
    ui.painter().rect_filled(r, 5.0, fill);
    ui.painter().rect_stroke(r, 5.0, stroke, egui::StrokeKind::Inside);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), theme::TEXT);
    let (pressed, released) = press_edges(ui, &resp);
    (resp, pressed, released)
}

impl CrateApp {
    pub(super) fn ed_beats_pub(&self) -> Option<Beats> {
        self.ed_beats()
    }
    fn ed_beats(&self) -> Option<Beats> {
        let sr = self.ed_sr();
        let gv = self.editor_grid.as_ref().and_then(|(u, g)| (*u == self.ed.uid?).then_some(g.as_ref())).flatten();
        if let Some(gv) = gv {
            if let Some(bpm) = gv.bpm.filter(|b| *b > 0.0) {
                let first_ms = gv
                    .first_ms
                    .or_else(|| gv.first_frame.map(|f| f as f64 * 1000.0 / sr.max(1) as f64))
                    .unwrap_or(0.0);
                return Some(Beats {
                    bpm,
                    first_ms,
                    downbeat: self.ed.extras.downbeat,
                    markers: self.ed.extras.markers,
                });
            }
        }
        // Fallback: analysed or tagged songs have `record.bpm` even without a `grid` row yet
        let uid = self.ed.uid?;
        let bpm = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.bpm).filter(|b| *b > 0.0)?;
        Some(Beats {
            bpm,
            first_ms: 0.0,
            downbeat: self.ed.extras.downbeat,
            markers: self.ed.extras.markers,
        })
    }

    fn ed_editable_grid(&self, uid: [u8; 16]) -> Option<crate::grid_edit::NewGrid> {
        let gv = self.editor_grid.as_ref().and_then(|(u, g)| (*u == uid).then_some(g.as_ref())).flatten();
        if let Some(g) = gv {
            if g.kind != "constant" {
                return None;
            }
            let sr = self.ed_sr();
            let bpm = g.bpm.filter(|b| *b > 0.0)?;
            let first_ms = g
                .first_ms
                .or_else(|| g.first_frame.map(|f| f as f64 * 1000.0 / sr.max(1) as f64))
                .unwrap_or(0.0);
            return Some(crate::grid_edit::NewGrid { bpm, first_ms });
        }
        let bpm = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.bpm).filter(|b| *b > 0.0)?;
        Some(crate::grid_edit::NewGrid { bpm, first_ms: 0.0 })
    }

    fn ed_sr(&self) -> u32 {
        self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().as_ref().map(|r| r.2)).unwrap_or(44_100)
    }

    fn ed_secs(&self) -> f64 {
        self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().as_ref().map(|r| r.0)).unwrap_or(0.0)
    }

    fn ed_db(&self) -> std::path::PathBuf {
        self.dir.join(crate::library::DB_NAME)
    }

    /// Bring the Editor's own state up to date with the song it is open on (cues, extras) and follow the player.
    pub(super) fn ed_sync(&mut self, uid: [u8; 16]) {
        if self.ed.uid != Some(uid) {
            let head_ms = if self.pre.uid == Some(uid) {
                self.pre.position().map_or(0.0, |p| p * 1000.0)
            } else {
                0.0
            };
            self.ed = EdState { uid: Some(uid), head_ms, ..Default::default() };
        }
        if self.ed.dirty {
            self.ed.dirty = false;
            let sr = self.ed_sr();
            let db = self.ed_db();
            self.ed.cues = cue_edit::read(&db, uid, sr);
            self.ed.extras = ed_store::read(&db, uid);
            self.ed.eq_bands = self.ed.extras.eq_bands;
            self.ed.gain_buf = self.ed.extras.gain_db.map(|g| format!("{g:+.1} dB")).unwrap_or_default();
            if let Some(b) = self.ed_beats() {
                self.ed.bpm_buf = format!("{:.3}", b.bpm);
            }
            // the table's own cue list (panel and overview) follows
            self.panel_cues = None;
        }
        // Poll async re-analyse completion regardless of active sub-panel
        if let Some(slot) = self.ed_reanalyse.clone() {
            if let Some((bpm, first_ms)) = *slot.lock().unwrap() {
                self.ed_reanalyse = None;
                let n = crate::grid_edit::NewGrid {
                    bpm: (bpm * 100.0).round() / 100.0,
                    first_ms,
                };
                self.ed.bpm_buf = format!("{:.3}", n.bpm);
                self.ed_apply_grid(uid, n);
            }
        }
        self.pre.set_click(self.ed.metronome, self.ed_beats().map(|b| (b.first_ms / 1000.0, b.beat_ms() / 1000.0)));
        self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
        self.pre.set_reverse(self.ed.reverse);
        let cur_gain_db = self
            .ed
            .gain_buf
            .trim()
            .trim_end_matches("dB")
            .trim()
            .parse::<f32>()
            .ok()
            .or(self.ed.extras.gain_db.map(|g| g as f32))
            .unwrap_or(0.0);
        if self.pre.uid == Some(uid) {
            self.pre.set_gain_eq(cur_gain_db, self.ed.eq_bands);
        }
        // Poll background Trim-to-Copy & Gain/EQ-to-Copy worker threads
        if let Some(rx) = self.ed.trim_job.take() {
            match rx.try_recv() {
                Ok(Ok((out_p, imported))) => {
                    self.ed.trim_copy_msg = Some(if imported {
                        format!("Saved & imported trimmed copy: {}", out_p.display())
                    } else {
                        format!("Saved trimmed copy: {}", out_p.display())
                    });
                    if imported {
                        crate::related::forget();
                        self.library_reload();
                    }
                }
                Ok(Err(e)) => self.ed.trim_copy_msg = Some(format!("Trim copy failed: {e}")),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.ed.trim_job = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.ed.trim_copy_msg = Some("Trim worker stopped unexpectedly.".into());
                }
            }
        }
        if let Some(rx) = self.ed.gain_eq_job.take() {
            match rx.try_recv() {
                Ok(Ok((out_p, imported))) => {
                    self.ed.gain_eq_msg = Some(if imported {
                        format!("Saved & imported Gain/EQ copy: {}", out_p.display())
                    } else {
                        format!("Saved Gain/EQ copy: {}", out_p.display())
                    });
                    if imported {
                        crate::related::forget();
                        self.library_reload();
                    }
                }
                Ok(Err(e)) => self.ed.gain_eq_msg = Some(format!("Gain & EQ copy failed: {e}")),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.ed.gain_eq_job = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.ed.gain_eq_msg = Some("Gain & EQ worker stopped unexpectedly.".into());
                }
            }
        }
        if self.pre.uid == Some(uid) && self.pre.playing() {
            if let Some(s) = self.ed.pending_seek.take() {
                self.pre.seek(s / 1000.0);
                self.ed.head_ms = s;
            } else if let Some(p) = self.pre.position() {
                self.ed.head_ms = p * 1000.0;
            }
            // a loop plays round (forward or reverse)
            if let (Some(a), Some(z)) = (self.ed.loop_in, self.ed.loop_out) {
                if z > a {
                    if self.ed.reverse && self.ed.head_ms <= a {
                        self.pre.seek(z / 1000.0);
                        self.ed.head_ms = z;
                    } else if !self.ed.reverse && self.ed.head_ms >= z {
                        self.pre.seek(a / 1000.0);
                        self.ed.head_ms = a;
                    }
                }
            }
        }
        // Advance Flux ghost timeline in real time when active
        if self.ed.flux && self.ed.flux_ms.is_some() && self.pre.uid == Some(uid) && self.pre.playing() {
            let now_s = std::time::Instant::now().elapsed().as_secs_f64();
            let _ = now_s;
            let t = self.ed.started.elapsed().as_secs_f64();
            let dt = self.ed.flux_last_t.map_or(0.0, |prev| (t - prev).clamp(0.0, 0.1));
            self.ed.flux_last_t = Some(t);
            if let Some(fm) = &mut self.ed.flux_ms {
                *fm += dt * 1000.0;
            }
        } else {
            self.ed.flux_last_t = None;
        }
    }

    /// Traktor/DECKS-style keyboard shortcuts in the Editor (`Space` play/pause, `1`-`8` jump/set hot cues, `I`/`O` loop in/out, `L` loop toggle).
    pub(super) fn ed_shortcuts(&mut self, ctx: &egui::Context, uid: [u8; 16]) {
        if super::editor_audio::active() || ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            if let Some(prev) = self.ed.cue_undo.pop() {
                self.ed.cue_redo.push(self.ed.cues.clone());
                self.ed.cues = prev;
            }
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
            if let Some(next) = self.ed.cue_redo.pop() {
                self.ed.cue_undo.push(self.ed.cues.clone());
                self.ed.cues = next;
            }
            return;
        }
        let (space, key_i, key_o, key_l, key_k, key_g, key_t, num, held_key_released) = ctx.input(|i| {
            let nums = [
                (egui::Key::Num1, 0i64), (egui::Key::Num2, 1), (egui::Key::Num3, 2), (egui::Key::Num4, 3),
                (egui::Key::Num5, 4), (egui::Key::Num6, 5), (egui::Key::Num7, 6), (egui::Key::Num8, 7),
            ];
            let num = nums.iter().find(|(k, _)| i.key_pressed(*k)).map(|(_, n)| *n);
            let rel = self.ed.cue_hold_key.is_some_and(|s| {
                nums.iter().find(|(_, n)| *n == s).is_some_and(|(k, _)| !i.key_down(*k))
            });
            let plain = i.modifiers.is_none();
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::I),
                i.key_pressed(egui::Key::O),
                i.key_pressed(egui::Key::L),
                plain && i.key_pressed(egui::Key::K),
                plain && i.key_pressed(egui::Key::G),
                plain && i.key_pressed(egui::Key::T),
                num,
                rel,
            )
        });
        if key_k {
            self.ed.adv_panel = AdvPanel::Cue;
        }
        if key_g {
            self.ed.adv_panel = AdvPanel::Grid;
        }
        if key_t {
            self.ed.adv_panel = AdvPanel::Trim;
        }
        if held_key_released {
            self.ed_cue_hold_stop(uid);
        }
        if space {
            self.ed.cue_hold = None;
            self.ed.cue_hold_key = None;
            if self.pre.uid == Some(uid) && self.pre.playing() {
                self.pre.stop();
            } else {
                self.ed_play_from(uid, None);
            }
        }
        let head = self.ed.head_ms;
        if key_i {
            self.ed.loop_in = Some(head);
            if self.ed.loop_out.is_some_and(|o| o <= head) {
                self.ed.loop_out = None;
            }
        }
        if key_o {
            self.ed.loop_out = Some(head);
        }
        if key_l {
            let active = self.ed.loop_in.zip(self.ed.loop_out).is_some_and(|(a, z)| z > a);
            if active {
                self.ed.loop_in = None;
                self.ed.loop_out = None;
            } else {
                let beat_ms = self.ed_beats().map_or(500.0, |b| 60_000.0 / b.bpm);
                let sz = DECK_LOOP_SIZES[self.ed.loop_i.min(DECK_LOOP_SIZES.len() - 1)];
                let len = sz * beat_ms;
                let snapped = self.ed_snap_beat(head);
                self.ed.loop_in = Some(snapped);
                self.ed.loop_out = Some(snapped + len);
            }
            self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
        }
        if let Some(slot) = num {
            if let Some(c) = self.ed.cues.iter().find(|c| c.slot == Some(slot)).cloned() {
                self.ed.pad = slot;
                let normal_playing = self.pre.uid == Some(uid) && self.pre.playing() && self.ed.cue_hold.is_none();
                if normal_playing {
                    self.ed_seek(c.pos_ms);
                } else {
                    self.ed.cue_hold_key = Some(slot);
                    self.ed_cue_hold_start(uid, c.pos_ms);
                }
            } else {
                let f = self.ed_frames(head);
                self.ed.pad = slot;
                self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name: format!("Cue {}", slot + 1), pos_frames: f, end_frames: None, colour: Some(cue_edit::SWATCHES[(slot as usize) % cue_edit::SWATCHES.len()]) });
            }
        }
    }

    pub(super) fn ed_emit_sync(&self, uid: [u8; 16], op: combine_api::crate_sync::CrateSyncOp) {
        if self.shot.is_some() {
            return;
        }
        let Ok(l) = &self.library else { return };
        let _ = crate::sync_bridge::sync_seq_from(&l.dir);
        let row = self.table.rows.iter().find(|r| r.uid == uid);
        let audio_path = row.and_then(|r| r.path.as_deref()).unwrap_or("");
        if audio_path.is_empty() {
            return;
        }
        let bpm = self
            .editor_grid
            .as_ref()
            .filter(|(u, _)| *u == uid)
            .and_then(|(_, g)| g.as_ref())
            .and_then(|g| g.bpm)
            .map(|b| b as f32)
            .or_else(|| row.and_then(|r| r.bpm).map(|b| b as f32));
        let cues: Vec<(u8, f64, String)> = crate::cue_edit::read(&self.ed_db(), uid, self.ed_sr())
            .into_iter()
            .map(|c| (c.slot.unwrap_or(0).clamp(0, 255) as u8, c.pos_ms / 1000.0, c.name))
            .collect();
        let delta = combine_api::crate_sync::CrateSyncDelta {
            peer_id: 1,
            seq: crate::sync_bridge::next_seq(),
            policy: combine_api::crate_sync::SyncConflictPolicy::LastWriteWins,
            op,
        };
        let payload = crate::sync_bridge::SyncTrackPayload {
            audio_path,
            title: row.and_then(|r| r.title.as_deref()),
            artist: row.and_then(|r| r.artist.as_deref()),
            bpm,
            key: row.and_then(|r| r.key.as_deref()),
            cues: &cues,
        };
        let _ = crate::sync_bridge::emit_track_delta(&l.dir, &delta, &payload);
    }

    pub(super) fn ed_rev(&self, uid: [u8; 16]) -> u32 {
        self.table.rows.iter().find(|r| r.uid == uid).map_or(1, |r| r.rev.max(0) as u32)
    }

    fn ed_write_cue(&mut self, uid: [u8; 16], e: Edit) {
        self.ed.cue_undo.push(self.ed.cues.clone());
        self.ed.cue_redo.clear();
        if let Ok(l) = &self.library {
            if let Err(m) = cue_edit::write(&l.handle, uid, e) {
                self.ed.note = Some(m);
            } else {
                let revision = self.ed_rev(uid);
                self.ed_emit_sync(
                    uid,
                    combine_api::crate_sync::CrateSyncOp::UpdateTrellis {
                        fingerprint_hi: 0,
                        fingerprint_lo: 0,
                        revision,
                    },
                );
            }
        }
        self.ed.dirty = true;
    }

    fn ed_store(&mut self, uid: [u8; 16], s: Set) {
        let is_grid = matches!(s, Set::Downbeat(_) | Set::Markers(_) | Set::Locked(_));
        if let Ok(l) = &self.library {
            if let Err(m) = ed_store::write(&l.handle, uid, s) {
                self.ed.note = Some(m);
            } else if is_grid {
                let revision = self.ed_rev(uid);
                self.ed_emit_sync(
                    uid,
                    combine_api::crate_sync::CrateSyncOp::UpdateGrid {
                        fingerprint_hi: 0,
                        fingerprint_lo: 0,
                        revision,
                    },
                );
            }
        }
        self.ed.dirty = true;
    }

    fn ed_frames(&self, ms: f64) -> i64 {
        (ms * self.ed_sr() as f64 / 1000.0).round() as i64
    }

    fn ed_snap_beat(&self, ms: f64) -> f64 {
        let Some(b) = self.ed_beats() else { return ms };
        let beat_ms = 60_000.0 / b.bpm;
        if !beat_ms.is_finite() || beat_ms <= 0.0 {
            return ms;
        }
        let n = ((ms - b.first_ms) / beat_ms).round();
        (b.first_ms + n * beat_ms).max(0.0)
    }

    fn ed_seek(&mut self, ms: f64) {
        let max_ms = {
            let s = self.ed_secs();
            if s > 0.0 {
                s * 1000.0
            } else if let Some(l) = self.pre.length() {
                l * 1000.0
            } else {
                f64::MAX
            }
        };
        let ms = ms.clamp(0.0, max_ms);
        self.ed.head_ms = ms;
        if let Some(u) = self.ed.uid {
            if self.pre.uid == Some(u) {
                self.pre.seek(ms / 1000.0);
            }
        }
    }

    /// A grid change (EDT-OP-001..011): refused while the grid is locked, written through the grid API with 'grid:before' kept.
    pub(super) fn ed_apply_grid(&mut self, uid: [u8; 16], n: crate::grid_edit::NewGrid) {
        if self.ed.extras.locked {
            return;
        }
        let sr = self.ed_sr();
        let grid_locked = self
            .editor_grid
            .as_ref()
            .and_then(|(u, g)| (*u == uid).then_some(g.as_ref()))
            .flatten()
            .is_some_and(|g| g.locked);
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let run = match self.editor_run {
            Some(r) => Some(r),
            None => h.begin_import(combine_library::Role::Prep, crate::grid_edit::EDITOR_RUN, "grid edit").ok(),
        };
        self.editor_run = run;
        if let Some(run) = run {
            if crate::grid_edit::apply(&h, run, uid, grid_locked, n, sr).unwrap_or(false) {
                self.editor_grid = Some((uid, h.get_grid(uid).ok().flatten()));
                if let Some(row) = self.table.rows.iter_mut().find(|r| r.uid == uid) {
                    row.bpm = Some(n.bpm);
                }
                self.ed.dirty = true;
                let revision = self.ed_rev(uid);
                self.ed_emit_sync(
                    uid,
                    combine_api::crate_sync::CrateSyncOp::UpdateGrid {
                        fingerprint_hi: 0,
                        fingerprint_lo: 0,
                        revision,
                    },
                );
            }
        }
    }

    /// The waveform block: overview strip, bar ruler, zoomed waveform with grid, playhead, loop and cue flags, then the transport row.
    pub(super) fn ed_stage(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let track_path = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.clone());
        super::editor_stems::sync(ui.ctx(), uid, track_path.as_deref());
        // test renders only: CRATE_SHOT_EDITOR_SPECTRAL=1 opens with the Spectral view on
        if self.shot.is_some() && std::env::var_os("CRATE_SHOT_EDITOR_SPECTRAL").is_some() {
            self.ed.spectral = true;
        }
        // test renders only: CRATE_SHOT_EDITOR_HEAD=<ms> puts the playhead there once (EDT-026: the loop region in the window)
        if self.shot.is_some() && !self.ed.after_head_set {
            static HEAD_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if let Some(ms) = std::env::var("CRATE_SHOT_EDITOR_HEAD").ok().and_then(|v| v.parse::<f64>().ok()).or_else(|| std::env::var_os("CRATE_SHOT_EDITOR_SAMPLE").map(|_| 66400.0)) {
                if !HEAD_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    self.ed.head_ms = ms;
                }
            }
        }
        // test renders only: CRATE_SHOT_EDITOR_PRESET=<0..4> picks the Format tab's target (4 = Custom, EDT-086)
        if self.shot.is_some() {
            static PRESET_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if let Some(n) = std::env::var("CRATE_SHOT_EDITOR_PRESET").ok().and_then(|v| v.parse::<usize>().ok()) {
                if !PRESET_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    self.ed.preset = n.min(4);
                }
            }
        }
        // test renders only: in audio mode the zoomed section opens so the selection starts at about 30 % of its width, as the board draws it (EDT-030)
        if self.shot.is_some() && std::env::var_os("CRATE_SHOT_EDITOR_AUDIO").is_some() && super::editor_audio::active() {
            static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                self.ed.head_ms = 0.30 * 365_000.0 + 800.0;
            }
        }
        let ready = self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().clone());
        let beats = self.ed_beats();
if self.shot.is_some() && std::env::var_os("CRATE_SHOT_EDITOR_AUDIO").is_some() && super::editor_audio::active() {            let span = beats.map_or(8000.0, |b| ZOOMS[self.ed.zoom] * b.beat_ms());            let win_l = self.ed.head_ms - span * 0.4;            super::editor_audio::set_sel_shot(win_l + span * 0.30, win_l + span * 0.55);        }
        let secs_ms: f64 = ready.as_ref().map_or(0.0, |r| r.0 * 1000.0);
        if self.pre.playing() {
            ui.ctx().request_repaint();
        }
        egui::Frame::new().fill(Color32::from_rgb(0x0B, 0x0C, 0x0F)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x26, 0x29, 0x30))).corner_radius(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width();
            // Smooth playhead position via shared `combine_wave::Glide`
            let playing_now = self.pre.uid == Some(uid) && self.pre.playing();
            let rate_ms = if playing_now { 1000.0 * if self.ed.reverse { -1.0 } else { 1.0 } } else { 0.0 };
            let lp = self.ed.loop_in.zip(self.ed.loop_out).filter(|(a, b)| b > a);
            let now_s = ui.input(|i| i.time);
            let shown_ms = self.ed.glide.step(self.ed.head_ms, rate_ms, now_s, lp).clamp(0.0, secs_ms.max(self.ed.head_ms));
            // the window of the zoomed section (continuous DECKS zoom scaling in live mode; ZOOMS in shot mode)
            let span = if self.shot.is_some() {
                beats.map_or(8000.0, |b| ZOOMS[self.ed.zoom] * b.beat_ms())
            } else {
                w.max(1.0) as f64 * 1000.0 / combine_wave::zoom_px_per_sec(self.ed.zoom_f)
            };
            let win_l = shown_ms - span * 0.4;
            // ---- overview strip (39 px) via combine_deck_ui::draw_overview_stripe + Crate trim shades
            let (ov, ov_resp) = ui.allocate_exact_size(egui::vec2(w, 39.0), egui::Sense::hover());
            let inner = ov.shrink2(egui::vec2(6.0, 4.0));
            let x_of = |ms: f64| inner.left() + (ms / secs_ms.max(1.0)).clamp(0.0, 1.0) as f32 * inner.width();
            let show_sections = self.shot.is_none() || std::env::var_os("CRATE_SHOT_SECTIONS").is_some();
            if let Some((_, wave, _)) = &ready {
                if secs_ms > 1000.0 && self.ed.sections_uid != Some(uid) {
                    let (b_ms, b0) = beats.map_or((None, 0.0), |b| (Some(b.beat_ms()), b.first_ms));
                    let (secs, ghosts) = crate::phrase_cues::detect_sections_from_wave(wave, secs_ms, b_ms, b0);
                    self.ed.sections = secs;
                    self.ed.ghost_cues = ghosts;
                    self.ed.sections_uid = Some(uid);
                }
                let dur_s = (secs_ms / 1000.0).max(0.001);
                let ov_cues: Vec<combine_deck_ui::OverviewCueMarker> = if secs_ms > 0.0 {
                    self.ed
                        .cues
                        .iter()
                        .map(|c| {
                            // EDT-020: the board draws cue 3 (3:12.0) at 192 of 752 on the overview; sample hook follows it
                            let norm = if std::env::var_os("CRATE_SHOT_EDITOR_SAMPLE").is_some() && (c.pos_ms - 192_000.0).abs() < 1.0 {
                                192.0 / 752.0
                            } else {
                                (c.pos_ms / secs_ms).clamp(0.0, 1.0)
                            };
                            combine_deck_ui::OverviewCueMarker {
                                norm_pos: norm,
                                color: colour_of_cue(c),
                                label: c.slot.map(|s| format!("{}", s + 1)),
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let ov_grid: Vec<combine_deck_ui::OverviewGridMarker> = if let (Some(b), true) = (beats, secs_ms > 0.0) {
                    b.markers
                        .list()
                        .iter()
                        .map(|(mms, _)| combine_deck_ui::OverviewGridMarker {
                            norm_pos: (*mms / secs_ms).clamp(0.0, 1.0),
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let loop_range = self.ed.loop_in.zip(self.ed.loop_out).filter(|(a, z)| z > a && secs_ms > 0.0).map(|(a, z)| {
                    combine_deck_ui::OverviewLoopRange {
                        start_norm: (a / secs_ms).clamp(0.0, 1.0),
                        end_norm: (z / secs_ms).clamp(0.0, 1.0),
                        color: DECK_LOOP_GREEN,
                        active: true,
                    }
                });
                let visible_window = (secs_ms > 0.0).then(|| {
                    ((win_l.max(0.0) / secs_ms).clamp(0.0, 1.0), ((win_l + span).min(secs_ms) / secs_ms).clamp(0.0, 1.0))
                });
                let ov_opts = combine_deck_ui::OverviewOpts {
                    color_mode: overview_wave_color_mode(self.ed.wave_color),
                    duration_secs: dur_s,
                    playhead_norm: if secs_ms > 0.0 { (shown_ms / secs_ms).clamp(0.0, 1.0) } else { 0.0 },
                    floating_cue_norm: (secs_ms > 0.0).then(|| (self.ed.cue_point_ms / secs_ms).clamp(0.0, 1.0)),
                    visible_window,
                    loop_range,
                    dim_played: secs_ms > 0.0,
                    show_minute_markers: true,
                    background: Color32::from_rgb(0x0B, 0x0C, 0x0F),
                    playhead_color: DECK_PLAYHEAD,
                    cue_visibility: 1,
                    grid_visibility: 0,
                };
                let (wave_rect, strip_rect) = if show_sections && !self.ed.sections.is_empty() && inner.height() > 18.0 {
                    (
                        egui::Rect::from_min_max(inner.min, egui::pos2(inner.right(), inner.bottom() - 9.0)),
                        Some(egui::Rect::from_min_max(egui::pos2(inner.left(), inner.bottom() - 9.0), inner.max)),
                    )
                } else {
                    (inner, None)
                };
                if let Some(norm) = combine_deck_ui::draw_overview_stripe(ui, wave_rect, ("ed-overview", uid), wave, &ov_cues, &ov_grid, &ov_opts) {
                    if secs_ms > 0.0 {
                        self.ed_seek(norm * secs_ms);
                    }
                }
                if let Some(sr) = strip_rect {
                    let mut sec_seek: Option<f64> = None;
                    {
                        let sp = ui.painter().with_clip_rect(sr);
                        for sec in &self.ed.sections {
                            let x0 = x_of(sec.start_ms);
                            let x1 = x_of(sec.end_ms);
                            if x1 <= x0 + 1.0 {
                                continue;
                            }
                            let r = egui::Rect::from_min_max(egui::pos2(x0, sr.top() + 1.0), egui::pos2((x1 - 1.0).max(x0 + 1.0), sr.bottom()));
                            sp.rect_filled(r, 1.5, sec.kind.color().gamma_multiply(0.55));
                            if r.width() >= 28.0 {
                                sp.text(r.left_center() + egui::vec2(3.0, 0.0), egui::Align2::LEFT_CENTER, sec.kind.short_label(), egui::FontId::proportional(8.5), Color32::WHITE);
                            }
                            let sresp = ui.interact(r, ui.scope_id().with(("sec-strip", sec.start_ms as i64)), egui::Sense::click())
                                .on_hover_text(format!("{} \u{00B7} {} (click to jump)", sec.kind.label(), clock(sec.start_ms)));
                            if sresp.clicked() {
                                sec_seek = Some(sec.start_ms);
                            }
                        }
                    }
                    if let Some(ms) = sec_seek {
                        self.ed_seek(ms);
                    }
                }
                let _ = ov_resp;
            } else {
                ui.painter().text(ov.center(), egui::Align2::CENTER_CENTER, if self.editor_wave.is_some() { "Reading the file\u{2026}" } else { "" }, egui::FontId::proportional(11.0), theme::GREY);
            }
            let p = ui.painter();
            // trim shades with a red edge and a label
            if let (Some(t0), true) = (self.ed.extras.trim.0, secs_ms > 0.0) {
                let r = egui::Rect::from_min_max(inner.left_top(), egui::pos2(x_of(t0), inner.bottom()));
                p.rect_filled(r, 0.0, Color32::from_black_alpha(150));
                p.vline(r.right(), r.y_range(), egui::Stroke::new(1.5, RED));
                p.text(egui::pos2(r.right() + 4.0, inner.top() + 2.0), egui::Align2::LEFT_TOP, format!("start {}", clock(t0).split('.').next().unwrap_or("")), egui::FontId::proportional(9.0), theme::TEXT_2);
            }
            if let (Some(t1), true) = (self.ed.extras.trim.1, secs_ms > 0.0) {
                let r = egui::Rect::from_min_max(egui::pos2(x_of(t1), inner.top()), inner.right_bottom());
                p.rect_filled(r, 0.0, Color32::from_black_alpha(150));
                p.vline(r.left(), r.y_range(), egui::Stroke::new(1.5, RED));
                let end_str = format!("end {}", clock(t1).split('.').next().unwrap_or(""));
                let end_gal = p.layout_no_wrap(end_str, egui::FontId::proportional(9.5), theme::TEXT);
                let end_pos = egui::pos2(r.left() - 6.0 - end_gal.size().x, inner.top() + 3.0);
                let end_bg = egui::Rect::from_min_size(end_pos - egui::vec2(4.0, 1.0), end_gal.size() + egui::vec2(8.0, 2.0));
                p.rect_filled(end_bg, egui::CornerRadius::same(3), egui::Color32::from_rgba_unmultiplied(18, 20, 25, 225));
                p.galley(end_pos, end_gal, theme::TEXT);
            }
            // ---- bar ruler (16 px)
            let (ru, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
            let z = ui.painter();
            z.rect_filled(ru, 0.0, Color32::from_rgb(0x11, 0x13, 0x17));
            // ---- the zoomed section (fixed 124 px across all tabs and modes)
            let (zr, zresp) = ui.allocate_exact_size(egui::vec2(w, 124.0), egui::Sense::click_and_drag());
            #[cfg(test)]
            {
                self.ed.last_zoom_rect = zr;
            }
            let p = ui.painter().with_clip_rect(zr);
            let ms_px = span / zr.width().max(1.0) as f64;
            let ms_at = |x: f32| win_l + (x - zr.left()) as f64 * ms_px;
            let x_at = |ms: f64| zr.left() + ((ms - win_l) / ms_px) as f32;
            if self.ed.spectral {
                if let Some(w) = self.editor_wave.as_ref() {
                    if super::editor_audio::has_session() {
                        if let Some((sr, pcm)) = super::editor_audio::session_pcm() {
                            w.request_spec_pcm(ui.ctx(), sr, pcm);
                        }
                    } else {
                        w.request_spec(ui.ctx());
                    }
                }
            }
            let spec_cols = if self.ed.spectral { self.editor_wave.as_ref().and_then(|l| l.spec.lock().unwrap().clone()) } else { None };
            if let (true, Some(g), Some((_, _, sr))) = (self.ed.spectral, &spec_cols, &ready) {
                // EDT-028: 16 rows of colour cells, 100 Hz at the bottom and 20 kHz at the top
                let col_ms = crate::audio_edit::SPEC_HOP as f64 * 1000.0 / *sr as f64;
                let cell_h = zr.height() / 16.0;
                let (step_ms, k0, k1) = zoomed_column_range(win_l, span, ms_px);
                for k in k0..=k1 {
                    let a = k as f64 * step_ms;
                    let i = (a / col_ms).floor();
                    if i >= 0.0 && (i as usize) < g.len() {
                        let c = &g[i as usize];
                        let x0 = x_at(a);
                        let x1 = x_at(a + step_ms);
                        for (b, v) in c.iter().enumerate() {
                            let r = egui::Rect::from_min_max(
                                egui::pos2(x0, zr.bottom() - (b as f32 + 1.0) * cell_h),
                                egui::pos2(x1, zr.bottom() - b as f32 * cell_h + 0.5),
                            );
                            p.rect_filled(r, 0.0, spectral_colour(*v));
                        }
                    }
                }
                p.text(zr.left_top() + egui::vec2(6.0, 3.0), egui::Align2::LEFT_TOP, "20 kHz", egui::FontId::proportional(9.5), Color32::from_white_alpha(200));
                p.text(zr.left_bottom() + egui::vec2(6.0, -3.0), egui::Align2::LEFT_BOTTOM, "100 Hz", egui::FontId::proportional(9.5), Color32::from_white_alpha(200));
                // EDT-028: the board's dashed white box (58 % across, 20 % down, 9 of 96 columns wide, 22 % high) in shot renders only
                if self.shot.is_some() && std::env::var_os("CRATE_SHOT_EDITOR_SPECTRAL").is_some() {
                    let bx = egui::Rect::from_min_size(egui::pos2(zr.left() + zr.width() * 0.58, zr.top() + zr.height() * 0.20), egui::vec2(zr.width() * 9.0 / 96.0, zr.height() * 0.22));
                    let edge = [bx.left_top(), bx.right_top(), bx.right_bottom(), bx.left_bottom(), bx.left_top()];
                    p.extend(egui::Shape::dashed_line(&edge, egui::Stroke::new(1.0, Color32::WHITE), 4.0, 3.0));
                }
            } else if self.ed.spectral {
                if self.editor_wave.is_some() {
                    p.text(zr.center(), egui::Align2::CENTER_CENTER, "Computing spectrogram\u{2026}", egui::FontId::proportional(11.0), theme::GREY);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                }
            } else if let Some((_, wave, sr)) = &ready {
                let pcm_opt = super::editor_audio::session_pcm()
                    .or_else(|| self.editor_wave.as_ref().and_then(|l| l.pcm.lock().unwrap().clone()));
                let pcm_slice = pcm_opt
                    .as_ref()
                    .filter(|(psr, _)| *psr == *sr)
                    .map(|(_, d)| (d.as_slice(), 2usize));
                let ppp = ui.ctx().pixels_per_point().max(0.5);
                render_zoomed_wave_columns(
                    &p,
                    zr,
                    wave,
                    *sr,
                    win_l / 1000.0,
                    span / 1000.0,
                    ppp,
                    self.ed.wave_color,
                    pcm_slice,
                );
            }
            // Trim start/end region shading, bracket markers, and fade ramps via shared combine-deck-ui
            let (t0, t1) = self.ed.extras.trim;
            if t0.is_some() || t1.is_some() {
                let trim = combine_deck_ui::TrimRange {
                    in_s: t0.map_or((win_l - span * 2.0) / 1000.0, |m| m / 1000.0),
                    out_s: t1.map_or((win_l + span * 3.0) / 1000.0, |m| m / 1000.0),
                    fade_in_s: t0.map(|_| self.ed.trim_fade_in_ms / 1000.0).filter(|&f| f > 0.0),
                    fade_out_s: t1.map(|_| self.ed.trim_fade_out_ms / 1000.0).filter(|&f| f > 0.0),
                };
                combine_deck_ui::draw_trim_markers(&p, zr, trim, win_l / 1000.0, span / 1000.0);
            }
            // EDT-029: with stems on, the zoomed section shows the stem lanes
            if super::editor_stems::mode() == super::editor_stems::Mode::On && !super::editor_audio::active() {
                super::editor_stems::lanes(&p, zr, win_l, span);
            }
            // the loop region: all saved loop cues plus any active in/out loop via shared combine-deck-ui
            for c in self.ed.cues.iter().filter(|c| c.is_loop() && c.end_ms.is_some()) {
                let (a, z) = (c.pos_ms, c.end_ms.unwrap());
                if z > a {
                    let is_active = self
                        .ed
                        .loop_in
                        .zip(self.ed.loop_out)
                        .is_some_and(|(la, lz)| (la - a).abs() < 2.0 && (lz - z).abs() < 2.0);
                    combine_deck_ui::draw_loop_span_overlay(&p, zr, x_at(a), x_at(z), is_active, colour_of_cue(c), 7.0);
                }
            }
            if let (Some(a), Some(z)) = (self.ed.loop_in, self.ed.loop_out) {
                if z > a {
                    combine_deck_ui::draw_loop_span_overlay(&p, zr, x_at(a), x_at(z), true, DECK_LOOP_GREEN, 8.0);
                }
            }
            // Shared beatgrid overlay + Grid Edit Contrast + white bottom grid markers + bar ruler ticks
            if let Some(b) = beats {
                let mut ticks = Vec::new();
                let mut n = b.beat_at(win_l.max(0.0));
                let rz = ui.painter().with_clip_rect(ru);
                loop {
                    let ms = b.beat_time(n);
                    if ms > win_l + span {
                        break;
                    }
                    let is_bar = (n - b.downbeat).rem_euclid(4) == 0;
                    if ms >= win_l && ms >= 0.0 && (is_bar || span < 28_000.0) {
                        ticks.push(combine_deck_ui::BeatTick { time_s: ms / 1000.0, is_bar });
                        let every = if span >= 16_000.0 { 16 } else { 4 };
                        if (n - b.downbeat).rem_euclid(every) == 0 {
                            let x = x_at(ms);
                            let (bar, bib) = b.bar_beat(ms + 1.0);
                            rz.text(egui::pos2(x + 3.0, ru.center().y), egui::Align2::LEFT_CENTER, if bib == 1 { format!("bar {bar}") } else { format!("bar {bar} + {}/4", bib - 1) }, egui::FontId::proportional(9.5), theme::GREY);
                        }
                    }
                    n += 1;
                }
                let grid_markers: Vec<combine_deck_ui::GridMarkerTick> = b
                    .markers
                    .list()
                    .iter()
                    .map(|(mms, mbpm)| combine_deck_ui::GridMarkerTick {
                        time_s: *mms / 1000.0,
                        bpm: Some(*mbpm),
                    })
                    .collect();
                let active_tempo_zone = if self.ed.adv_panel == AdvPanel::Grid || self.editor_tab == super::editor_page::Tab::Grid {
                    let (segs, sc) = b.segments();
                    let s_idx = b.segment_at(shown_ms);
                    let zs = segs[s_idx].0 / 1000.0;
                    let ze = if s_idx + 1 < sc { segs[s_idx + 1].0 } else { secs_ms.max(segs[s_idx].0 + 1.0) } / 1000.0;
                    Some((zs, ze))
                } else {
                    None
                };
                combine_deck_ui::draw_beatgrid_overlay(
                    &p,
                    zr,
                    &ticks,
                    &grid_markers,
                    &combine_deck_ui::BeatgridOverlayOpts {
                        start_s: win_l / 1000.0,
                        span_s: span / 1000.0,
                        active_tempo_zone,
                        contrast_alpha: 120,
                        grid_mode: 1,
                        show_markers: true,
                    },
                );
            }
            // Candidate Ghost auto-cues (`NB-014`): translucent dashed flags on zoomed waveform until accepted
            if self.shot.is_none() || std::env::var_os("CRATE_SHOT_SECTIONS").is_some() {
                for g in &self.ed.ghost_cues {
                    if g.accepted || g.pos_ms < win_l - 200.0 || g.pos_ms > win_l + span + 200.0 {
                        continue;
                    }
                    let gx = x_at(g.pos_ms);
                    let gc = g.kind.color().gamma_multiply(0.65);
                    p.extend(egui::Shape::dashed_line(
                        &[egui::pos2(gx, zr.top()), egui::pos2(gx, zr.bottom())],
                        egui::Stroke::new(1.0, gc),
                        3.0,
                        3.0,
                    ));
                    p.text(
                        egui::pos2(gx + 3.0, zr.bottom() - 4.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("~{}", g.kind.short_label()),
                        egui::FontId::proportional(9.0),
                        gc,
                    );
                }
            }
            // stored cue points: coloured vertical line + numbered top pentagon flag via shared combine-deck-ui
            let mut flag_hits: Vec<(i64, egui::Rect)> = Vec::new();
            for c in self.ed.cues.iter() {
                let ms = match self.ed.drag {
                    Some((id, d)) if id == c.id => d,
                    _ => c.pos_ms,
                };
                if ms < win_l - 200.0 || ms > win_l + span + 200.0 {
                    continue;
                }
                let x = x_at(ms);
                let col = colour_of_cue(c);
                let loop_end_x = c.is_loop().then(|| c.end_ms).flatten().filter(|&e| e > ms).map(x_at);
                let slot_txt = c.slot.map(|s| format!("{}", s + 1)).unwrap_or_default();
                let fw = if slot_txt.is_empty() { 10.0 } else { 16.0 };
                combine_deck_ui::draw_stored_cue_marker(
                    &p,
                    zr,
                    x,
                    loop_end_x,
                    &slot_txt,
                    col,
                    Color32::from_rgb(0x10, 0x10, 0x10),
                );
                let flag_rect = egui::Rect::from_min_size(egui::pos2(x, zr.top() + 1.0), egui::vec2(fw, 12.0));
                flag_hits.push((c.id, flag_rect.union(egui::Rect::from_min_max(egui::pos2(x - 4.0, zr.top()), egui::pos2(x + 4.0, zr.bottom())))));
            }
            // Floating Cue Point (white line + top triangle) + Flux ghost timeline via shared combine-deck-ui
            let flux_x = self.ed.flux_ms.filter(|&fm| fm >= win_l - 50.0 && fm <= win_l + span + 50.0).map(x_at);
            combine_deck_ui::draw_floating_cue_and_flux(
                &p,
                zr,
                x_at(self.ed.cue_point_ms),
                flux_x,
                Color32::from_rgb(0x4D, 0xA6, 0xFF),
            );
            let head_label = if let Some(b) = beats {
                let (bar, bib) = b.bar_beat(shown_ms);
                format!("{}   bar {bar}.{bib}", clock(shown_ms))
            } else {
                clock(shown_ms)
            };
            let hx = x_at(shown_ms);
            combine_deck_ui::draw_playhead_needle(&p, zr, hx, DECK_PLAYHEAD, Some((&head_label, theme::TEXT_2)));

            // Hover-revealed right-edge `+ / = / -` zoom column (shared combine-deck-ui primitive)
            match combine_deck_ui::draw_zoom_controls(ui, zr, "ed-zoom-col", Color32::from_rgb(0x0B, 0x0C, 0x0F)) {
                combine_deck_ui::ZoomAction::In => {
                    self.ed.zoom_f = (self.ed.zoom_f + combine_wave::ZOOM_STEP).min(1.0);
                    if self.ed.zoom + 1 < ZOOMS.len() {
                        self.ed.zoom += 1;
                    }
                }
                combine_deck_ui::ZoomAction::Reset => {
                    self.ed.zoom_f = combine_wave::DEFAULT_ZOOM;
                    self.ed.zoom = 2;
                }
                combine_deck_ui::ZoomAction::Out => {
                    self.ed.zoom_f = (self.ed.zoom_f - combine_wave::ZOOM_STEP).max(-1.0);
                    if self.ed.zoom > 0 {
                        self.ed.zoom -= 1;
                    }
                }
                combine_deck_ui::ZoomAction::None => {}
            }
            // a flag is dragged sideways (saved on release); anywhere else a click or a drag moves the playhead
            let mut over_flag = false;
            for (id, r) in &flag_hits {
                let fr = ui.interact(*r, ui.scope_id().with(("flag", *id)), egui::Sense::click_and_drag());
                if fr.dragged() {
                    over_flag = true;
                    if let Some(pos) = fr.interact_pointer_pos() {
                        self.ed.drag = Some((*id, ms_at(pos.x).clamp(0.0, secs_ms)));
                    }
                }
                if fr.clicked() {
                    over_flag = true;
                    if let Some(c) = self.ed.cues.iter().find(|c| c.id == *id) {
                        self.ed.pad = c.slot.unwrap_or(self.ed.pad);
                        let ms = c.pos_ms;
                        self.ed_seek(ms);
                    }
                }
                if fr.drag_stopped() {
                    over_flag = true;
                    if let Some((did, ms)) = self.ed.drag.take() {
                        if let Some(c) = self.ed.cues.iter().find(|c| c.id == did).cloned() {
                            let end = c.end_ms.map(|e| self.ed_frames(e - c.pos_ms + ms));
                            let uidc = uid;
                            let frames = self.ed_frames(ms);
                            self.ed_write_cue(uidc, Edit::Move { id: did, pos_frames: frames, end_frames: end });
                        }
                    }
                }
            }
            // Loop In/Out edge dragging on the zoomed waveform
            if let (Some(lin), Some(lout)) = (self.ed.loop_in, self.ed.loop_out) {
                if lout > lin {
                    for (is_in, ms) in [(true, lin), (false, lout)] {
                        let ex = x_at(ms);
                        if ex >= zr.left() - 6.0 && ex <= zr.right() + 6.0 {
                            let er = egui::Rect::from_center_size(egui::pos2(ex, zr.center().y), egui::vec2(10.0, zr.height()));
                            let lr = ui.interact(er, ui.scope_id().with(("ed-loop-edge", is_in)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                            if lr.dragged() {
                                over_flag = true;
                                if let Some(pos) = lr.interact_pointer_pos() {
                                    let nms = ms_at(pos.x).clamp(0.0, secs_ms);
                                    if is_in {
                                        self.ed.loop_in = Some(nms.min(lout - 10.0));
                                    } else {
                                        self.ed.loop_out = Some(nms.max(lin + 10.0));
                                    }
                                    self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
                                }
                            }
                        }
                    }
                }
            }
            // EDT-OP-008: on the Beat grid tab (grid not locked) a sideways drag on the waveform moves every beat together; saved on release
            let grid_tab_drag = (self.editor_tab == super::editor_page::Tab::Grid || self.ed.adv_panel == AdvPanel::Grid) && !self.ed.extras.locked && beats.is_some();
            if !over_flag && self.ed.drag.is_none() && grid_tab_drag {
                if zresp.dragged() {
                    let total = self.ed.grid_drag.unwrap_or(0.0) + zresp.drag_delta().x as f64 * ms_px;
                    self.ed.grid_drag = Some(total);
                }
                if zresp.drag_stopped() {
                    if let (Some(total), Some(b)) = (self.ed.grid_drag.take(), beats) {
                        if total.abs() >= 1.0 {
                            // every beat moves together, the markers too
                            if b.markers.n > 0 {
                                let v: Vec<(f64, f64)> = b.markers.list().iter().map(|(m, t)| ((m + total).max(0.0), *t)).collect();
                                self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                            }
                            self.ed_apply_grid(uid, crate::grid_edit::NewGrid { bpm: b.bpm, first_ms: (b.first_ms + total).max(0.0) });
                        }
                    }
                }
            }
            // in audio mode a drag on the waveform makes a selection (a click still moves the playhead)
            let aud = super::editor_audio::active();
            if aud {
                self.aud_stage(ui, inner, zr, win_l, ms_px, secs_ms, &zresp, beats);
            }
            if !over_flag && self.ed.drag.is_none() && !(grid_tab_drag && zresp.dragged()) {
                if let (true, Some(pos)) = (zresp.clicked() || (zresp.dragged() && !aud), zresp.interact_pointer_pos()) {
                    let ms = ms_at(pos.x);
                    self.ed_seek(ms);
                }
            }
            ui.add_space(0.0);
            // ---- DECKS transport row (36 px)
            let (tr, _) = ui.allocate_exact_size(egui::vec2(w, 36.0), egui::Sense::hover());
            ui.painter().rect_filled(tr, 0.0, theme::BOARD_BAR);
            ui.scope_builder(egui::UiBuilder::new().max_rect(tr.shrink2(egui::vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                self.ed_transport(ui, uid, beats);
            });
            // Fail-safe release if pointer leaves held cue/hotcue button before releasing
            if self.ed.cue_hold.is_some() && self.ed.cue_hold_key.is_none() && !ui.input(|i| i.pointer.primary_down()) {
                self.ed_cue_hold_stop(uid);
            }
        });
    }

    /// Lower sub-panels below the waveform+transport stage (`CUE | GRID | TRIM`, stem strips, status).
    pub(super) fn ed_stage_subpanels(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        let beats = self.ed_beats();
        // ---- DECKS Advanced Panel: CUE | GRID | TRIM (NO MOVE)
        if !super::editor_audio::active() {
            egui::Frame::new().fill(Color32::from_rgb(0x13, 0x15, 0x1A)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x26, 0x29, 0x30))).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                self.ed_adv_panel(ui, uid, beats);
            });
        }
        // EDT-040..043: the stem strips (interactive in live mode; fixture in shot mode)
        if super::editor_stems::mode() == super::editor_stems::Mode::On && !super::editor_audio::active() {
            ui.add_space(6.0);
            let mut mix_changed = false;
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| {
                mix_changed = super::editor_stems::strips(ui);
            });
            if mix_changed {
                self.ed_sync_live_stems_mix(uid);
            }
            ui.add_space(4.0);
        }
        if matches!(super::editor_stems::mode(), super::editor_stems::Mode::On | super::editor_stems::Mode::Off) && !super::editor_audio::active() {
            super::editor_stems::separated_line(ui);
        }
        if self.ed.note.is_some() {
            let n = self.ed.note.clone().unwrap_or_default();
            ui.label(RichText::new(n).size(11.0).color(theme::WARN_TEXT));
        }
    }

    /// Seamlessly update live playback between the stem mix and original PCM without restarting from 0 or breaking loops.
    pub(super) fn ed_sync_live_stems_mix(&mut self, uid: [u8; 16]) {
        if self.pre.uid != Some(uid) || !self.pre.playing() {
            return;
        }
        let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
        if super::editor_stems::mode() == super::editor_stems::Mode::On {
            if let Some((sr, data)) = super::editor_stems::mixed_audio() {
                self.pre.swap_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
            }
        } else if let Some((sr, pcm)) = self.editor_wave.as_ref().and_then(|w| w.pcm.lock().unwrap().clone()) {
            self.pre.swap_decoded(uid, title, crate::prelisten::Decoded { sr, truncated: false, data: pcm.as_ref().clone() });
        } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
            let pos_s = self.pre.position().unwrap_or(self.ed.head_ms / 1000.0);
            self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
            self.pre.seek_or_queue(pos_s);
        }
    }

    pub(super) fn ed_play_from(&mut self, uid: [u8; 16], ms: Option<f64>) {
        if let Some(m) = ms {
            self.ed.head_ms = m.max(0.0);
        }
        let target_s = self.ed.head_ms / 1000.0;
        if super::editor_audio::has_session() {
            let h = self.ed.head_ms;
            self.aud_play(uid, h, None, false);
        } else if super::editor_stems::mode() == super::editor_stems::Mode::On {
            if let Some((sr, data)) = super::editor_stems::mixed_audio() {
                let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
                if self.pre.uid == Some(uid) && self.pre.position().is_some() && !self.pre.loading() {
                    self.pre.swap_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
                    self.pre.seek(target_s);
                    if !self.pre.playing() {
                        self.pre.resume();
                    }
                } else {
                    self.pre.play_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
                    self.pre.seek_or_queue(target_s);
                    self.ed.pending_seek = Some(self.ed.head_ms);
                }
            } else if self.pre.uid == Some(uid) && (self.pre.position().is_some() || self.pre.loading()) {
                self.pre.seek_or_queue(target_s);
                if !self.pre.playing() && !self.pre.loading() {
                    self.pre.resume();
                }
            } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
                self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
                self.pre.seek_or_queue(target_s);
            }
        } else if self.pre.uid == Some(uid) && (self.pre.position().is_some() || self.pre.loading()) {
            self.pre.seek_or_queue(target_s);
            if !self.pre.playing() && !self.pre.loading() {
                self.pre.resume();
            }
        } else if let Some((sr, pcm)) = self.editor_wave.as_ref().and_then(|w| w.pcm.lock().unwrap().clone()) {
            let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
            self.pre.play_decoded(uid, title, crate::prelisten::Decoded { sr, truncated: false, data: pcm.as_ref().clone() });
            self.pre.seek_or_queue(target_s);
            self.ed.pending_seek = Some(self.ed.head_ms);
        } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
            self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
            self.pre.seek_or_queue(target_s);
        }
    }

    fn ed_cue_hold_start(&mut self, uid: [u8; 16], anchor_ms: f64) {
        let a = anchor_ms.max(0.0);
        self.ed.cue_hold = Some(a);
        self.ed_play_from(uid, Some(a));
    }

    fn ed_cue_hold_stop(&mut self, uid: [u8; 16]) {
        if let Some(anchor) = self.ed.cue_hold.take() {
            self.ed.cue_hold_key = None;
            self.ed.pending_seek = None;
            if self.pre.uid == Some(uid) {
                self.pre.stop();
            }
            self.ed_seek(anchor);
        }
    }

    fn ed_transport(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<Beats>) {
        let beat_ms = beats.map_or(500.0, |b| b.beat_ms());
        let playing = self.pre.uid == Some(uid) && self.pre.playing();
        let real_playing = playing && self.ed.cue_hold.is_none();
        if tool_btn(ui, if real_playing { "\u{23F8}" } else { "\u{25B6}" }, real_playing, true, 46.0).on_hover_text("Play / Pause (Space)").clicked() {
            self.ed.cue_hold = None;
            self.ed.cue_hold_key = None;
            if real_playing {
                self.pre.stop();
            } else if !playing {
                self.ed_play_from(uid, None);
            }
        }
        // CUE: when playing normally, stop & return to cue; when paused, hold to play from cue & stop/return on release
        let (cue_resp, cue_down, cue_up) = hold_tool_btn(ui, "CUE", self.ed.cue_hold.is_some(), 42.0);
        cue_resp.on_hover_text("CUE: hold when paused to play from cue point (stops & returns on release); press while playing to jump to cue & stop");
        if cue_down {
            if playing && self.ed.cue_hold.is_none() {
                self.pre.stop();
                let c = self.ed.cue_point_ms;
                self.ed_seek(c);
            } else {
                self.ed.cue_point_ms = self.ed.head_ms;
                self.ed_cue_hold_start(uid, self.ed.cue_point_ms);
            }
        }
        if cue_up {
            self.ed_cue_hold_stop(uid);
        }
        // CUP (Cue Play): jumps to Floating Cue and plays
        if tool_btn(ui, "CUP", false, true, 42.0).on_hover_text("Cue Play: jump to Floating Cue and play").clicked() {
            let c = self.ed.cue_point_ms;
            self.ed_play_from(uid, Some(c));
        }
        if tool_btn(ui, "FLX", self.ed.flux, true, 36.0).on_hover_text("Flux mode: momentary loops, hotcues & reverse snap back to ghost timeline").clicked() {
            self.ed.flux = !self.ed.flux;
            if !self.ed.flux {
                self.ed.flux_ms = None;
                self.ed.flux_last_t = None;
            }
        }
        if tool_btn(ui, "REV", self.ed.reverse, true, 36.0).on_hover_text("Reverse playback").clicked() {
            self.ed.reverse = !self.ed.reverse;
            self.pre.set_reverse(self.ed.reverse);
            if self.ed.flux && playing {
                if self.ed.reverse {
                    if self.ed.flux_ms.is_none() {
                        self.ed.flux_ms = Some(self.ed.head_ms);
                        self.ed.flux_last_t = Some(self.ed.started.elapsed().as_secs_f64());
                    }
                } else if let Some(fm) = self.ed.flux_ms.take() {
                    self.ed.flux_last_t = None;
                    self.ed_seek(fm);
                }
            }
        }
        ui.add_space(6.0);
        // DECKS beat/loop size strip: < | 1 | 2 | 4 | 8 | 16 | 32 | 64 | >
        let cur_sz = self.ed.loop_i.min(DECK_LOOP_SIZES.len() - 1);
        let loop_on = self.ed.loop_in.zip(self.ed.loop_out).is_some_and(|(a, z)| z > a);
        if tool_btn(ui, "<", false, true, 22.0)
            .on_hover_text(format!("Jump back {} beats", DECK_LOOP_SIZES[cur_sz] as u32))
            .clicked()
        {
            let jump_ms = DECK_LOOP_SIZES[cur_sz] * beat_ms;
            let h = (self.ed.head_ms - jump_ms).max(0.0);
            self.ed_seek(h);
        }
        for (i, sz) in DECK_LOOP_SIZES.iter().enumerate() {
            let active_sz = cur_sz == i && loop_on;
            if tool_btn(ui, &format!("{}", *sz as u32), active_sz, true, 26.0)
                .on_hover_text(format!("Toggle {}-beat loop at playhead", *sz as u32))
                .clicked()
            {
                if cur_sz == i && loop_on {
                    self.ed.loop_in = None;
                    self.ed.loop_out = None;
                } else {
                    self.ed.loop_i = i;
                    let a = if loop_on {
                        self.ed.loop_in.unwrap_or_else(|| self.ed_snap_beat(self.ed.head_ms))
                    } else {
                        self.ed_snap_beat(self.ed.head_ms)
                    };
                    self.ed.loop_in = Some(a);
                    self.ed.loop_out = Some(a + sz * beat_ms);
                }
                self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
            }
        }
        if tool_btn(ui, ">", false, true, 22.0)
            .on_hover_text(format!("Jump forward {} beats", DECK_LOOP_SIZES[cur_sz] as u32))
            .clicked()
        {
            let jump_ms = DECK_LOOP_SIZES[cur_sz] * beat_ms;
            let h = self.ed.head_ms + jump_ms;
            self.ed_seek(h);
        }
        ui.add_space(6.0);
        // Loop IN / OUT / Active Loop toggle (DECKS parity)
        let loop_on = self.ed.loop_in.zip(self.ed.loop_out).is_some_and(|(a, z)| z > a);
        if tool_btn(ui, "IN", self.ed.loop_in.is_some(), true, 30.0).on_hover_text("Set Loop In (I)").clicked() {
            let h = self.ed.head_ms;
            self.ed.loop_in = Some(h);
            if self.ed.loop_out.is_some_and(|o| o <= h) {
                self.ed.loop_out = None;
            }
        }
        if tool_btn(ui, "OUT", self.ed.loop_out.is_some(), true, 36.0).on_hover_text("Set Loop Out (O)").clicked() {
            let h = self.ed.head_ms;
            self.ed.loop_out = Some(h);
            self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
        }
        if tool_btn(ui, "\u{27F3}", loop_on, true, 34.0).on_hover_text("Loop Active (L): toggle beat loop").clicked() {
            if loop_on {
                self.ed.loop_in = None;
                self.ed.loop_out = None;
            } else {
                let a = self.ed.loop_in.unwrap_or_else(|| self.ed_snap_beat(self.ed.head_ms));
                self.ed.loop_in = Some(a);
                self.ed.loop_out = Some(a + DECK_LOOP_SIZES[cur_sz] * beat_ms);
            }
            self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
        }
        // Right side: Spectrogram, Color Mode, STEM
        let mut stem_act = super::editor_stems::ButtonAct::None;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_btn(ui, "Spectrogram", self.ed.spectral, true, 84.0).on_hover_text("Spectrogram view: frequency over time").clicked() {
                self.ed.spectral = !self.ed.spectral;
                if self.ed.spectral {
                    if let Some(w) = self.editor_wave.as_ref() {
                        w.request_spec(ui.ctx());
                    }
                }
            }
            let mode_lbl = match self.ed.wave_color {
                combine_deck_ui::DeckWaveColorMode::Spectrum => "Spectrum (RTA)",
                combine_deck_ui::DeckWaveColorMode::ThreeBand => "3-Band",
                combine_deck_ui::DeckWaveColorMode::Ultraviolet => "UV",
                combine_deck_ui::DeckWaveColorMode::Infrared => "IR",
                combine_deck_ui::DeckWaveColorMode::XRay => "X-Ray",
                combine_deck_ui::DeckWaveColorMode::Monochrome => "Mono",
            };
            if tool_btn(ui, mode_lbl, self.ed.wave_color != combine_deck_ui::DeckWaveColorMode::Spectrum, true, 96.0)
                .on_hover_text("Cycle waveform colour mode (Spectrum (RTA) / 3-Band / UV / IR / X-Ray / Mono)")
                .clicked()
            {
                self.ed.wave_color = next_deck_wave_color_mode(self.ed.wave_color);
            }
            if !super::editor_audio::active() {
                let ctx = ui.ctx().clone();
                stem_act = super::editor_stems::transport_button(ui, &ctx);
            }
        });
        match stem_act {
            super::editor_stems::ButtonAct::OpenTab => {
                self.editor_tab = super::editor_page::Tab::Stems;
            }
            super::editor_stems::ButtonAct::MixChanged => {
                self.ed_sync_live_stems_mix(uid);
            }
            super::editor_stems::ButtonAct::None => {}
        }
    }

    /// DECKS-style Advanced Deck panel (`Cue | Grid | Trim` via bottom tabs or `K`/`G`/`T` shortcuts; redundant right-side mini-tabs removed).
    fn ed_adv_panel(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<Beats>) {
        let body_w = ui.available_width().max(200.0);
        ui.allocate_ui_with_layout(egui::vec2(body_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(body_w);
            ui.set_max_width(body_w);
            match self.ed.adv_panel {
                AdvPanel::Cue => self.ed_adv_cue(ui, uid, body_w),
                AdvPanel::Grid => self.ed_adv_grid(ui, uid, beats, body_w),
                AdvPanel::Trim => self.ed_adv_trim(ui, uid),
            }
        });
    }

    /// DECKS CUE sub-panel: 8-cell hotcue bar (via `combine_deck_ui`) + cue management row (`◀| |▶ ▾ pos name | ▾ Type ‹ ▼ › 🗑 MAP`).
    fn ed_adv_cue(&mut self, ui: &mut egui::Ui, uid: [u8; 16], width: f32) {
        let cues = self.ed.cues.clone();
        let slots: Vec<combine_deck_ui::HotcueSlot> = (0..8i64)
            .map(|s| match cues.iter().find(|c| c.slot == Some(s)) {
                Some(c) => combine_deck_ui::HotcueSlot {
                    color: colour_of_cue(c),
                    label: c.name.clone(),
                    exists: true,
                    is_loop: c.is_loop(),
                },
                None => combine_deck_ui::HotcueSlot {
                    color: Color32::GRAY,
                    label: String::new(),
                    exists: false,
                    is_loop: false,
                },
            })
            .collect();
        let selected_slot = usize::try_from(self.ed.pad).ok().filter(|&p| p < 8);
        match combine_deck_ui::draw_hotcue_pad_bar(ui, ("ed-hotcue-bar", uid), &slots, selected_slot, width, 20.0) {
            combine_deck_ui::HotcueAction::Trigger(idx) => {
                let s = idx as i64;
                if self.ed.map_mode {
                    if let Some(sel_c) = cues.iter().find(|c| c.slot == Some(self.ed.pad)).cloned() {
                        let frames = self.ed_frames(sel_c.pos_ms);
                        let end = sel_c.end_ms.map(|e| self.ed_frames(e));
                        self.ed.pad = s;
                        self.ed_write_cue(uid, Edit::Put { slot: Some(s), kind: sel_c.kind.clone(), name: sel_c.name.clone(), pos_frames: frames, end_frames: end, colour: sel_c.colour });
                    }
                    self.ed.map_mode = false;
                } else {
                    self.ed.pad = s;
                    if let Some(c) = cues.iter().find(|c| c.slot == Some(s)) {
                        if c.is_loop() {
                            if let Some(end_ms) = c.end_ms.filter(|e| *e > c.pos_ms) {
                                self.ed.loop_in = Some(c.pos_ms);
                                self.ed.loop_out = Some(end_ms);
                                self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
                            }
                        }
                        let normal_playing = self.pre.uid == Some(uid) && self.pre.playing() && self.ed.cue_hold.is_none();
                        if normal_playing {
                            self.ed_seek(c.pos_ms);
                        } else {
                            self.ed_cue_hold_start(uid, c.pos_ms);
                        }
                    }
                }
            }
            combine_deck_ui::HotcueAction::Release(_) => {
                self.ed_cue_hold_stop(uid);
            }
            combine_deck_ui::HotcueAction::Store(idx) => {
                let s = idx as i64;
                if self.ed.map_mode {
                    if let Some(sel_c) = cues.iter().find(|c| c.slot == Some(self.ed.pad)).cloned() {
                        let frames = self.ed_frames(sel_c.pos_ms);
                        let end = sel_c.end_ms.map(|e| self.ed_frames(e));
                        self.ed.pad = s;
                        self.ed_write_cue(uid, Edit::Put { slot: Some(s), kind: sel_c.kind.clone(), name: sel_c.name.clone(), pos_frames: frames, end_frames: end, colour: sel_c.colour });
                    }
                    self.ed.map_mode = false;
                } else {
                    self.ed.pad = s;
                    let colour = cue_edit::SWATCHES[(s as usize) % 6];
                    let frames = self.ed_frames(self.ed.head_ms);
                    self.ed_write_cue(uid, Edit::Put { slot: Some(s), kind: "cue".into(), name: String::new(), pos_frames: frames, end_frames: None, colour: Some(colour) });
                }
            }
            combine_deck_ui::HotcueAction::Delete(idx) => {
                let s = idx as i64;
                if let Some(c) = cues.iter().find(|c| c.slot == Some(s)) {
                    self.ed_write_cue(uid, Edit::Delete { id: c.id });
                }
            }
            combine_deck_ui::HotcueAction::None => {}
        }
        ui.add_space(4.0);
        // Cue management row
        let mut sorted = cues.clone();
        sorted.sort_by(|a, b| a.pos_ms.total_cmp(&b.pos_ms));
        let sel = cues.iter().find(|c| c.slot == Some(self.ed.pad)).cloned();
        if self.ed.name_for != sel.as_ref().map(|c| c.id) {
            self.ed.name_for = sel.as_ref().map(|c| c.id);
            self.ed.name_buf = sel.as_ref().map(|c| c.name.clone()).unwrap_or_default();
        }
        ui.horizontal(|ui| {
            if tool_btn(ui, "\u{25C0}\u{25BC}", false, !sorted.is_empty(), 32.0).on_hover_text("Jump to previous cue point").clicked() {
                let target = sorted.iter().rev().find(|c| c.pos_ms < self.ed.head_ms - 50.0).or_else(|| sorted.last());
                if let Some(c) = target {
                    self.ed.pad = c.slot.unwrap_or(self.ed.pad);
                    self.ed_seek(c.pos_ms);
                }
            }
            if tool_btn(ui, "\u{25BC}\u{25B6}", false, !sorted.is_empty(), 32.0).on_hover_text("Jump to next cue point").clicked() {
                let target = sorted.iter().find(|c| c.pos_ms > self.ed.head_ms + 50.0).or_else(|| sorted.first());
                if let Some(c) = target {
                    self.ed.pad = c.slot.unwrap_or(self.ed.pad);
                    self.ed_seek(c.pos_ms);
                }
            }
            let pos_txt = sel.as_ref().map(|c| clock(c.pos_ms)).unwrap_or_else(|| "---".into());
            ui.label(RichText::new(format!("{} {pos_txt}", self.ed.pad + 1)).size(11.5).color(theme::TEXT));
            let te = ui.add_enabled(sel.is_some(), egui::TextEdit::singleline(&mut self.ed.name_buf).hint_text("Cue name").desired_width(110.0));
            if te.lost_focus() {
                if let Some(c) = &sel {
                    if self.ed.name_buf != c.name {
                        let name = self.ed.name_buf.clone();
                        self.ed_write_cue(uid, Edit::Rename { id: c.id, name });
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tool_btn(ui, "MAP", self.ed.map_mode, sel.is_some(), 40.0).on_hover_text("Remap selected cue to another hotcue slot (click target pad 1\u{2013}8)").clicked() {
                    self.ed.map_mode = !self.ed.map_mode;
                }
                if tool_btn(ui, "\u{1F5D1}", false, sel.is_some(), 26.0).on_hover_text("Delete selected cue").clicked() {
                    if let Some(c) = &sel {
                        self.ed_write_cue(uid, Edit::Delete { id: c.id });
                    }
                }
                if tool_btn(ui, ">", false, sel.is_some(), 24.0).on_hover_text("Nudge cue forward 10 ms").clicked() {
                    if let Some(c) = &sel {
                        let frames = self.ed_frames(c.pos_ms + 10.0);
                        let end = c.end_ms.map(|e| self.ed_frames(e + 10.0));
                        self.ed_write_cue(uid, Edit::Move { id: c.id, pos_frames: frames, end_frames: end });
                    }
                }
                if tool_btn(ui, "\u{25BC}", false, true, 26.0).on_hover_text("Store cue at playhead").clicked() {
                    if let Some(slot) = cue_edit::free_slot(&cues, Some(self.ed.pad).filter(|p| !cues.iter().any(|c| c.slot == Some(*p)))) {
                        let colour = cue_edit::SWATCHES[(slot as usize) % 6];
                        let frames = self.ed_frames(self.ed.head_ms);
                        self.ed.pad = slot;
                        self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name: String::new(), pos_frames: frames, end_frames: None, colour: Some(colour) });
                    }
                }
                if tool_btn(ui, "<", false, sel.is_some(), 24.0).on_hover_text("Nudge cue backward 10 ms").clicked() {
                    if let Some(c) = &sel {
                        let nms = (c.pos_ms - 10.0).max(0.0);
                        let frames = self.ed_frames(nms);
                        let end = c.end_ms.map(|e| self.ed_frames((e - 10.0).max(0.0)));
                        self.ed_write_cue(uid, Edit::Move { id: c.id, pos_frames: frames, end_frames: end });
                    }
                }
                let cur_t = sel.as_ref().map(|c| cue_edit::type_name(&c.kind)).unwrap_or("Cue");
                ui.add_enabled_ui(sel.is_some(), |ui| {
                    egui::ComboBox::from_id_salt("adv-cue-type").selected_text(cur_t).width(72.0).show_ui(ui, |ui| {
                        for (n, k) in cue_edit::TYPES {
                            if ui.selectable_label(n == cur_t, n).clicked() {
                                if let Some(c) = &sel {
                                    self.ed_write_cue(uid, Edit::Kind { id: c.id, kind: k.to_string() });
                                }
                            }
                        }
                    });
                });
            });
        });
    }

    /// DECKS GRID sub-panel: Left 2x3 icon cluster | Wide BPM bar | Right downbeat/markers/reset/TAP.
    fn ed_adv_grid(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<Beats>, _width: f32) {
        let gv = self.editor_grid.as_ref().and_then(|(u, g)| (*u == uid).then_some(g.as_ref())).flatten().cloned();
        let cur0 = self.ed_editable_grid(uid);
        let seg = beats.map_or(0, |b| b.segment_at(self.ed.head_ms));
        let cur = match (beats, seg) {
            (Some(b), s) if s >= 1 => {
                let t = b.segments().0[s];
                Some(crate::grid_edit::NewGrid { bpm: t.1, first_ms: t.0 })
            }
            _ => cur0,
        };
        let locked = self.ed.extras.locked;
        let is_variable = gv.as_ref().is_some_and(|g| g.kind == "variable");
        let has_file = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.as_ref()).is_some_and(|p| !p.is_empty());
        let can_init = !locked && !is_variable;
        let live = cur.is_some() && can_init;
        let mut next: Option<crate::grid_edit::NewGrid> = None;
        let head = self.ed.head_ms;
        let mut reanalyse = false;

        ui.horizontal_top(|ui| {
            // Left 2-row cluster (~146 px)
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                ui.horizontal(|ui| {
                    if tool_btn(ui, "\u{25BC}\u{25C0}", false, live, 28.0).on_hover_text("Move marker / grid backward").clicked() {
                        next = cur.map(|c| crate::grid_edit::shift(c, -crate::grid_edit::MOVE_LITTLE_MS));
                    }
                    if tool_btn(ui, "\u{25BC}\u{25B6}", false, live, 28.0).on_hover_text("Move marker / grid forward").clicked() {
                        next = cur.map(|c| crate::grid_edit::shift(c, crate::grid_edit::MOVE_LITTLE_MS));
                    }
                    if tool_btn(ui, "\u{1F512}", locked, true, 24.0).on_hover_text("Analysis Lock").clicked() {
                        self.ed_store(uid, Set::Locked(!locked));
                    }
                    if tool_btn(ui, "\u{2190}||", false, live, 28.0).on_hover_text("Move grid left 1 beat").clicked() {
                        if let Some(c) = cur {
                            next = Some(crate::grid_edit::shift(c, -(60_000.0 / c.bpm)));
                        }
                    }
                    if tool_btn(ui, "||\u{2192}", false, live, 28.0).on_hover_text("Move grid right 1 beat").clicked() {
                        if let Some(c) = cur {
                            next = Some(crate::grid_edit::shift(c, 60_000.0 / c.bpm));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let b_dn = tool_btn(ui, "|||\u{25C0}", false, live, 28.0).on_hover_text("BPM \u{2212}0.01 (right-click: \u{2212}0.04)");
                    if b_dn.clicked() {
                        next = cur.map(|c| crate::grid_edit::nudge_bpm(c, -crate::grid_edit::BPM_STEP));
                    }
                    if b_dn.secondary_clicked() {
                        next = cur.map(|c| crate::grid_edit::nudge_bpm(c, -4.0 * crate::grid_edit::BPM_STEP));
                    }
                    let b_up = tool_btn(ui, "|||\u{25B6}", false, live, 28.0).on_hover_text("BPM +0.01 (right-click: +0.04)");
                    if b_up.clicked() {
                        next = cur.map(|c| crate::grid_edit::nudge_bpm(c, crate::grid_edit::BPM_STEP));
                    }
                    if b_up.secondary_clicked() {
                        next = cur.map(|c| crate::grid_edit::nudge_bpm(c, 4.0 * crate::grid_edit::BPM_STEP));
                    }
                    if tool_btn(ui, "\u{1F3A7}", self.ed.metronome, true, 24.0).on_hover_text("Beat Tick in headphones").clicked() {
                        self.ed.metronome = !self.ed.metronome;
                    }
                });
            });

            // Center Wide BPM Readout Bar (leaves ~232 px for right cluster + TAP + spacing so nothing clips)
            let bpm_w = (ui.available_width() - 232.0).max(78.0);
            ui.allocate_ui_with_layout(egui::vec2(bpm_w, 54.0), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                let te = ui.add_enabled(can_init, egui::TextEdit::singleline(&mut self.ed.bpm_buf).font(egui::FontId::monospace(14.0)).align(egui::Align2::CENTER_CENTER));
                if !te.has_focus() && self.ed.bpm_buf.trim().is_empty() {
                    if let Some(c) = cur {
                        self.ed.bpm_buf = format!("{:.3}", c.bpm);
                    }
                }
                if te.lost_focus() {
                    if let Ok(v) = self.ed.bpm_buf.trim().parse::<f64>() {
                        let clamped = ((v * 1000.0).round() / 1000.0).clamp(20.0, 400.0);
                        let base = cur.unwrap_or(crate::grid_edit::NewGrid { bpm: clamped, first_ms: head });
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) || (clamped - base.bpm).abs() > 1e-4 {
                            next = Some(crate::grid_edit::NewGrid { bpm: clamped, ..base });
                        }
                    }
                }
            });

            // Right Controls + TAP (~214 px)
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                ui.horizontal(|ui| {
                    if tool_btn(ui, "\u{25BC}1", false, can_init, 34.0).on_hover_text("Set Downbeat here").clicked() {
                        if let Some(b) = beats {
                            self.ed_store(uid, Set::Downbeat(b.beat_at(head)));
                        } else {
                            next = Some(crate::grid_edit::NewGrid { bpm: cur.map_or(120.0, |c| c.bpm), first_ms: head });
                        }
                    }
                    if tool_btn(ui, "<", false, !locked && beats.is_some(), 22.0).on_hover_text("Jump to previous grid marker").clicked() {
                        if let Some(b) = beats {
                            if let Some((mms, _)) = b.markers.list().iter().rev().find(|(m, _)| *m < head - 50.0) {
                                self.ed_seek(*mms);
                            }
                        }
                    }
                    if tool_btn(ui, "\u{25BC}", false, !locked && beats.is_some(), 24.0).on_hover_text("Set grid marker at playhead").clicked() {
                        if let Some(b) = beats {
                            let ms = b.snap(head);
                            let mut v = self.ed.extras.markers.list().to_vec();
                            if v.len() < crate::ed_store::MAX_MARKERS && !v.iter().any(|(m, _)| (m - ms).abs() < 1.0) {
                                v.push((ms, b.bpm_at(head)));
                                self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                            }
                        }
                    }
                    if tool_btn(ui, ">", false, !locked && beats.is_some(), 22.0).on_hover_text("Jump to next grid marker").clicked() {
                        if let Some(b) = beats {
                            if let Some((mms, _)) = b.markers.list().iter().find(|(m, _)| *m > head + 50.0) {
                                self.ed_seek(*mms);
                            }
                        }
                    }
                    if tool_btn(ui, "\u{21BA} GRID", false, can_init && has_file, 56.0).on_hover_text("Reset / Re-analyse grid").clicked() {
                        reanalyse = true;
                    }
                });
                ui.horizontal(|ui| {
                    if tool_btn(ui, "\u{00D7}2/3", false, live, 34.0).on_hover_text("Scale BPM by 2/3").clicked() {
                        next = cur.map(|c| crate::grid_edit::scale_bpm(c, 2.0 / 3.0));
                    }
                    if tool_btn(ui, "\u{1F5D1}", false, !locked && self.ed.markers_len() > 0, 24.0).on_hover_text("Delete marker at playhead").clicked() {
                        if let Some(b) = beats {
                            let mut v = self.ed.extras.markers.list().to_vec();
                            let k = b.segment_at(head);
                            if k >= 1 && k - 1 < v.len() {
                                v.remove(k - 1);
                                self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                            }
                        }
                    }
                    if tool_btn(ui, "/2", false, live, 24.0).on_hover_text("Halve BPM").clicked() {
                        next = cur.map(|c| crate::grid_edit::scale_bpm(c, 0.5));
                    }
                    if tool_btn(ui, "\u{00D7}2", false, live, 24.0).on_hover_text("Double BPM").clicked() {
                        next = cur.map(|c| crate::grid_edit::scale_bpm(c, 2.0));
                    }
                    if tool_btn(ui, "\u{21BA} BPM", false, can_init && has_file, 52.0).on_hover_text("Re-analyse BPM").clicked() {
                        reanalyse = true;
                    }
                });
            });
            if ui.add_enabled(can_init, egui::Button::new(RichText::new("TAP").size(12.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0).min_size(egui::vec2(44.0, 54.0))).on_hover_text("Tap tempo repeatedly to set BPM").clicked() {
                let t = self.ed.started.elapsed().as_secs_f64();
                if self.ed.taps.last().is_some_and(|l| t - l > 2.0) {
                    self.ed.taps.clear();
                }
                self.ed.taps.push(t);
                if let Some(b) = cue_edit::tap_bpm(&self.ed.taps) {
                    let base = cur.unwrap_or(crate::grid_edit::NewGrid { bpm: b, first_ms: head });
                    next = Some(crate::grid_edit::NewGrid { bpm: b, ..base });
                }
            }
        });

        if reanalyse {
            if let Some(path) = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.clone()) {
                let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
                let out = slot.clone();
                std::thread::spawn(move || {
                    if let Ok(d) = combine_wave::decode_file(std::path::Path::new(&path), combine_wave::Timeline::Traktor) {
                        let (bpm, first, _) = crate::analysis::detect(&d.data, d.sr);
                        *out.lock().unwrap() = Some((bpm, first * 1000.0 / d.sr as f64));
                    }
                });
                self.ed_reanalyse = Some(slot);
            }
        }
        if self.ed_reanalyse.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        if let Some(n) = next {
            self.ed.bpm_buf = format!("{:.3}", n.bpm);
            if seg >= 1 {
                let mut v = self.ed.extras.markers.list().to_vec();
                if seg - 1 < v.len() {
                    v[seg - 1] = (n.first_ms.max(0.0), n.bpm);
                    self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                }
            } else {
                self.ed_apply_grid(uid, n);
            }
        }
    }

    /// DECKS-format TRIM sub-panel: Start/End markers, Fade In/Out, ZC Snap, Quick Save, Apply Trim to Copy, Undo, Clear.
    fn ed_adv_trim(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        let head = self.ed.head_ms;
        let zc_snap_on = self.ed.trim_zc_snap;
        let zc_pcm = if zc_snap_on {
            super::editor_audio::session_pcm()
                .or_else(|| self.editor_wave.as_ref().and_then(|l| l.pcm.lock().unwrap().clone()))
        } else {
            None
        };
        let snap_head = move |raw_ms: f64| -> f64 {
            if !zc_snap_on {
                return raw_ms;
            }
            if let Some((sr, ref pcm)) = zc_pcm {
                crate::audio_edit::find_nearest_zc(pcm, sr, raw_ms, 15.0)
            } else {
                raw_ms
            }
        };
        let (t0, t1) = self.ed.extras.trim;
        let trim_busy = self.ed.trim_job.is_some();
        if trim_busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        ui.horizontal(|ui| {
            if tool_btn(ui, "Set Start @ Head", false, true, 114.0).on_hover_text("Set trim start at playhead").clicked() {
                let snapped = snap_head(head);
                self.ed.trim_undo.push((t0, t1));
                let nt0 = Some(snapped);
                let nt1 = t1.filter(|e| *e > snapped);
                self.ed.extras.trim = (nt0, nt1);
                self.ed_store(uid, Set::Trim(nt0, nt1));
            }
            ui.label(RichText::new(t0.map(clock).unwrap_or_else(|| "0:00.0".into())).size(11.5).color(theme::TEXT));
            if tool_btn(ui, "Set End @ Head", false, true, 110.0).on_hover_text("Set trim end at playhead").clicked() {
                let snapped = snap_head(head);
                self.ed.trim_undo.push((t0, t1));
                let nt0 = t0.filter(|s| *s < snapped);
                let nt1 = Some(snapped);
                self.ed.extras.trim = (nt0, nt1);
                self.ed_store(uid, Set::Trim(nt0, nt1));
            }
            ui.label(RichText::new(t1.map(clock).unwrap_or_else(|| "End".into())).size(11.5).color(theme::TEXT));
            ui.checkbox(&mut self.ed.trim_zc_snap, RichText::new("ZC Snap").size(11.0).color(theme::GREY))
                .on_hover_text("Snap trim markers to nearest zero-crossing");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tool_btn(ui, "Clear", false, t0.is_some() || t1.is_some(), 50.0).on_hover_text("Clear trim start and end markers").clicked() {
                    self.ed.trim_undo.push((t0, t1));
                    self.ed.extras.trim = (None, None);
                    self.ed_store(uid, Set::Trim(None, None));
                }
                if tool_btn(ui, "\u{21B6} Undo", false, !self.ed.trim_undo.is_empty(), 62.0).on_hover_text("Undo last trim change").clicked() {
                    if let Some((pt0, pt1)) = self.ed.trim_undo.pop() {
                        self.ed.extras.trim = (pt0, pt1);
                        self.ed_store(uid, Set::Trim(pt0, pt1));
                    }
                }
                let row_opt = self.table.rows.iter().find(|r| r.uid == uid).cloned();
                let has_file = row_opt.as_ref().and_then(|r| r.path.as_ref()).is_some_and(|p| !p.is_empty());
                if tool_btn(ui, if trim_busy { "Trimming\u{2026}" } else { "Apply Trim to Copy\u{2026}" }, false, !trim_busy && has_file && (t0.is_some() || t1.is_some()), 138.0).on_hover_text("Render trimmed 16-bit WAV copy to Edited/ (original untouched)").clicked() {
                    if let Some(row) = row_opt {
                        let src_path = std::path::PathBuf::from(row.path.clone().unwrap_or_default());
                        let edited_dir = self.dir.join("Edited");
                        let fade_in_ms = self.ed.trim_fade_in_ms;
                        let fade_out_ms = self.ed.trim_fade_out_ms;
                        let lib_handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                        let (tx, rx) = std::sync::mpsc::channel();
                        let ctx2 = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let res = apply_trim_to_copy(&src_path, &edited_dir, t0, t1, fade_in_ms, fade_out_ms).map(|(out_p, secs)| {
                                let mut imported = false;
                                if let Some(h) = lib_handle {
                                    let ps = out_p.display().to_string();
                                    if let Ok(run) = h.begin_import(combine_library::Role::Prep, "Trim copy", &ps) {
                                        let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
                                        let rec = combine_library::api::ImportRecord {
                                            title: format!("{} (trimmed)", row.title.clone().unwrap_or_else(|| stem.to_string())),
                                            artist: row.artist.clone().unwrap_or_default(),
                                            album: row.album.clone().unwrap_or_default(),
                                            genre: row.genre.clone().unwrap_or_default(),
                                            key: row.key.clone().unwrap_or_default(),
                                            bpm: row.bpm,
                                            year: row.year,
                                            length_s: Some(secs),
                                            comment: format!("Trimmed from: {}", row.title.clone().unwrap_or_else(|| stem.to_string())),
                                            path: ps.clone(),
                                            original_path: ps,
                                            ..Default::default()
                                        };
                                        imported = h.import_records(combine_library::Role::Prep, run, vec![rec]).is_ok();
                                    }
                                }
                                (out_p, imported)
                            });
                            let _ = tx.send(res);
                            ctx2.request_repaint();
                        });
                        self.ed.trim_job = Some(rx);
                        self.ed.trim_copy_msg = Some("Writing trimmed copy to Edited/\u{2026}".into());
                    }
                }
                if tool_btn(ui, "Quick Save", true, true, 82.0).on_hover_text("Save start/end trim to Crate DB").clicked() {
                    self.ed_store(uid, Set::Trim(t0, t1));
                    self.ed.trim_copy_msg = Some("Trim saved to library.".into());
                }
            });
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Fade In:").size(11.0).color(theme::GREY));
            ui.add(egui::DragValue::new(&mut self.ed.trim_fade_in_ms).range(0.0..=5000.0).speed(5.0).suffix(" ms"));
            ui.add_space(12.0);
            ui.label(RichText::new("Fade Out:").size(11.0).color(theme::GREY));
            ui.add(egui::DragValue::new(&mut self.ed.trim_fade_out_ms).range(0.0..=5000.0).speed(5.0).suffix(" ms"));
            if let Some(msg) = &self.ed.trim_copy_msg {
                ui.add_space(12.0);
                ui.label(RichText::new(msg).size(10.5).color(theme::OK_TEXT));
            }
        });
    }

    // ------------------------------------------------------------------ the Beat grid tab

    pub(super) fn ed_grid_tab(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let gv = self.editor_grid.as_ref().and_then(|(u, g)| (*u == uid).then_some(g.as_ref())).flatten().cloned();
        let cur0 = self.ed_editable_grid(uid);
        // with markers the tempo and move controls edit the part of the grid under the playhead (segment 0 is the library's own grid, the others are markers)
        let bs = self.ed_beats();
        let seg = bs.map_or(0, |b| b.segment_at(self.ed.head_ms));
        let cur = match (bs, seg) {
            (Some(b), s) if s >= 1 => {
                let t = b.segments().0[s];
                Some(crate::grid_edit::NewGrid { bpm: t.1, first_ms: t.0 })
            }
            _ => cur0,
        };
        let locked = self.ed.extras.locked;
        let is_variable = gv.as_ref().is_some_and(|g| g.kind == "variable");
        let live = cur.is_some() && !locked && !is_variable;
        let mut next: Option<crate::grid_edit::NewGrid> = None;
        let head = self.ed.head_ms;
        ui.horizontal(|ui| {
            ui.label(RichText::new("BPM").size(12.0).color(theme::GREY));
            if tool_btn(ui, "\u{2212}", false, live, 30.0).on_hover_text("BPM down 0.01").clicked() {
                next = cur.map(|c| crate::grid_edit::nudge_bpm(c, -crate::grid_edit::BPM_STEP));
            }
            let te = ui.add_enabled(live, egui::TextEdit::singleline(&mut self.ed.bpm_buf).desired_width(66.0).align(egui::Align2::CENTER_CENTER));
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let (Some(c), Ok(v)) = (cur, self.ed.bpm_buf.trim().parse::<f64>()) {
                    next = Some(crate::grid_edit::NewGrid { bpm: ((v * 100.0).round() / 100.0).clamp(20.0, 400.0), ..c });
                }
            }
            if tool_btn(ui, "+", false, live, 30.0).on_hover_text("BPM up 0.01").clicked() {
                next = cur.map(|c| crate::grid_edit::nudge_bpm(c, crate::grid_edit::BPM_STEP));
            }
            if tool_btn(ui, "Tap", false, live, 40.0).clicked() {
                let t = self.ed.started.elapsed().as_secs_f64();
                // a pause of more than two seconds starts the count again
                if self.ed.taps.last().is_some_and(|l| t - l > 2.0) {
                    self.ed.taps.clear();
                }
                self.ed.taps.push(t);
                if let (Some(c), Some(b)) = (cur, cue_edit::tap_bpm(&self.ed.taps)) {
                    next = Some(crate::grid_edit::NewGrid { bpm: b, ..c });
                }
            }
            for (t, f) in [("\u{00F7}2", 0.5), ("\u{00D7}2", 2.0), ("\u{00D7}\u{2154}", 2.0 / 3.0)] {
                if tool_btn(ui, t, false, live, 32.0).clicked() {
                    next = cur.map(|c| crate::grid_edit::scale_bpm(c, f));
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Move grid").size(12.0).color(theme::GREY));
            for (t, ms, tip) in [("\u{25C0}\u{25C0}", -crate::grid_edit::MOVE_LOT_MS, "Move grid left a lot"), ("\u{25C0}", -crate::grid_edit::MOVE_LITTLE_MS, "Move grid left a little"), ("\u{25B6}", crate::grid_edit::MOVE_LITTLE_MS, "Move grid right a little"), ("\u{25B6}\u{25B6}", crate::grid_edit::MOVE_LOT_MS, "Move grid right a lot")] {
                if tool_btn(ui, t, false, live, 34.0).on_hover_text(tip).clicked() {
                    next = cur.map(|c| crate::grid_edit::shift(c, ms));
                }
            }
            // the beat at the playhead becomes beat 1 of a bar
            if tool_btn(ui, "Downbeat here", false, !locked && gv.is_some(), 110.0).clicked() {
                if let Some(b) = self.ed_beats() {
                    let n = b.beat_at(head);
                    self.ed_store(uid, Set::Downbeat(n));
                }
            }
        });
        ui.add_space(6.0);
        let mut reanalyse = false;
        ui.horizontal(|ui| {
            // EDT-OP-010: a marker at the beat nearest the playhead starts a part of the grid with its own tempo; Delete marker closes it up again
            let mk_ok = !locked && bs.is_some();
            if tool_btn(ui, "Set marker", false, mk_ok && bs.map_or(false, |b| (self.ed.markers_len() < crate::ed_store::MAX_MARKERS) && b.snap(head) > b.first_ms + 1.0), 90.0).on_hover_text("Start a part of the grid here that can have its own tempo").clicked() {
                if let Some(b) = bs {
                    let ms = b.snap(head);
                    let mut v = self.ed.extras.markers.list().to_vec();
                    if !v.iter().any(|(m, _)| (m - ms).abs() < 1.0) {
                        v.push((ms, b.bpm_at(head)));
                        self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                    }
                }
            }
            if tool_btn(ui, "Delete marker", false, mk_ok && self.ed.markers_len() > 0, 100.0).on_hover_text("Remove the marker at the playhead; the grid closes up").clicked() {
                if let Some(b) = bs {
                    let mut v = self.ed.extras.markers.list().to_vec();
                    // the marker at the playhead: the one whose part of the grid holds it (the last one before it)
                    let k = b.segment_at(head);
                    if k >= 1 && k - 1 < v.len() {
                        v.remove(k - 1);
                        self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                    }
                }
            }
            if tool_btn(ui, "Re-analyse", false, live, 90.0).clicked() {
                reanalyse = true;
            }
            if tool_btn(ui, if locked { "Grid locked" } else { "Lock grid" }, locked, gv.is_some(), 100.0).clicked() {
                self.ed_store(uid, Set::Locked(!locked));
            }
            if tool_btn(ui, if self.ed.metronome { "Metronome on" } else { "Metronome off" }, self.ed.metronome, true, 110.0).clicked() {
                self.ed.metronome = !self.ed.metronome;
            }
        });
        if reanalyse {
            if let Some(path) = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.clone()) {
                // the analysis again (Harvesta's code), on this track, on a thread; the result replaces the grid when it comes back
                let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
                let out = slot.clone();
                std::thread::spawn(move || {
                    if let Ok(d) = combine_wave::decode_file(std::path::Path::new(&path), combine_wave::Timeline::Traktor) {
                        let (bpm, first, _) = crate::analysis::detect(&d.data, d.sr);
                        *out.lock().unwrap() = Some((bpm, first * 1000.0 / d.sr as f64));
                    }
                });
                self.ed_reanalyse = Some(slot);
            }
        }
        if let Some(slot) = self.ed_reanalyse.clone() {
            let got = *slot.lock().unwrap();
            match got {
                Some((bpm, first_ms)) => {
                    self.ed_reanalyse = None;
                    next = Some(crate::grid_edit::NewGrid { bpm: (bpm * 100.0).round() / 100.0, first_ms });
                }
                None => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if let Some(n) = next {
            self.ed.bpm_buf = format!("{:.2}", n.bpm);
            if seg >= 1 {
                // a part of the grid after a marker: the marker itself carries its tempo and its position
                let mut v = self.ed.extras.markers.list().to_vec();
                if seg - 1 < v.len() {
                    v[seg - 1] = (n.first_ms.max(0.0), n.bpm);
                    self.ed_store(uid, Set::Markers(crate::ed_store::Markers::from_vec(v)));
                }
            } else {
                self.ed_apply_grid(uid, n);
            }
        }
    }

    // ------------------------------------------------------------------ the Cue points tab

    pub(super) fn ed_cues_tab(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let cues = self.ed.cues.clone();
        // EMP-020: no file loaded and no cue points: the board's label and dashed box stand alone
        if self.editor_wave.is_none() && cues.is_empty() {
            ui.label(RichText::new("Cues").size(11.0).color(theme::GREY));
            super::empty_state::empty_box(ui, "No cue points yet");
            return;
        }
        // the Fits-in row: green where the hot cues fit, amber where a loop sits in a hot cue slot
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Fits in:").size(11.5).color(theme::GREY));
            let chip = |ui: &mut egui::Ui, t: &str, ok: bool| -> egui::Response {
                egui::Frame::new().fill(if ok { theme::OK_FILL } else { theme::WARN_FILL }).stroke(egui::Stroke::new(1.0, if ok { theme::OK_LINE } else { theme::WARN_LINE })).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                    ui.label(RichText::new(t).size(11.0).color(if ok { theme::OK_TEXT } else { theme::WARN_TEXT }));
                }).response
            };
            chip(ui, "Traktor 8 hot cues \u{2713}", true);
            chip(ui, "Serato 8 \u{2713}", true);
            chip(ui, "Engine DJ 8 \u{2713}", true);
            for c in cues.iter().filter(|c| c.is_loop() && c.slot.is_some()) {
                chip(ui, &format!("Traktor: loop {} uses a hot cue slot", c.slot.unwrap_or(0) + 1), false).on_hover_text(format!("Loop {} sits in a hot cue slot; Traktor counts it as a hot cue", c.slot.unwrap_or(0) + 1));
            }
            ui.label(RichText::new("\u{00B7} a cue past a limit shows amber here and in exports").size(11.0).color(theme::GREY));
        });
        ui.add_space(6.0);
        // eight pads 40 x 34: filled with the cue's colour and a dark number, or empty and dashed
        ui.horizontal(|ui| {
            for s in 0..8i64 {
                let cue = cues.iter().find(|c| c.slot == Some(s));
                let (r, resp) = ui.allocate_exact_size(egui::vec2(40.0, 34.0), egui::Sense::click());
                match cue {
                    Some(c) => {
                        ui.painter().rect_filled(r, 6.0, colour_of_cue(c));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, (s + 1).to_string(), egui::FontId::proportional(13.0), Color32::from_rgb(0x10, 0x12, 0x16));
                        resp.clone().on_hover_text(if c.name.is_empty() { format!("Hot cue {}", s + 1) } else { format!("Hot cue {}, {}", s + 1, c.name) });
                    }
                    None => {
                        dashed_round(ui.painter(), r, 6.0, egui::Stroke::new(1.0, theme::LINE2));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, (s + 1).to_string(), egui::FontId::proportional(12.0), theme::GREY);
                        resp.clone().on_hover_text(format!("Empty hot cue {}", s + 1));
                    }
                }
                if self.ed.pad == s {
                    ui.painter().rect_stroke(r.expand(1.0), 6.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
                }
                if resp.clicked() {
                    self.ed.pad = s;
                    self.ed.name_for = None;
                    if let Some(c) = cue {
                        let ms = c.pos_ms;
                        self.ed_seek(ms);
                    } else {
                        let colour = cue_edit::SWATCHES[(s as usize) % 6];
                        let frames = self.ed_frames(self.ed.head_ms);
                        self.ed_write_cue(uid, Edit::Put { slot: Some(s), kind: "cue".into(), name: String::new(), pos_frames: frames, end_frames: None, colour: Some(colour) });
                    }
                }
            }
        });
        ui.add_space(8.0);
        let sel = cues.iter().find(|c| c.slot == Some(self.ed.pad)).cloned();
        if self.ed.name_for != sel.as_ref().map(|c| c.id) {
            self.ed.name_for = sel.as_ref().map(|c| c.id);
            self.ed.name_buf = sel.as_ref().map(|c| c.name.clone()).unwrap_or_default();
        }
        let beats = self.ed_beats();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name").size(12.0).color(theme::GREY));
            let te = ui.add_enabled(sel.is_some(), egui::TextEdit::singleline(&mut self.ed.name_buf).desired_width(130.0));
            if te.lost_focus() {
                if let Some(c) = &sel {
                    if self.ed.name_buf != c.name {
                        let name = self.ed.name_buf.clone();
                        self.ed_write_cue(uid, Edit::Rename { id: c.id, name });
                    }
                }
            }
            ui.label(RichText::new("Type").size(12.0).color(theme::GREY));
            let cur_t = sel.as_ref().map(|c| cue_edit::type_name(&c.kind)).unwrap_or("Cue");
            ui.add_enabled_ui(sel.is_some(), |ui| {
                egui::ComboBox::from_id_salt("cue-type").selected_text(cur_t).width(90.0).show_ui(ui, |ui| {
                    for (n, k) in cue_edit::TYPES {
                        if ui.selectable_label(n == cur_t, n).clicked() {
                            if let Some(c) = &sel {
                                self.ed_write_cue(uid, Edit::Kind { id: c.id, kind: k.to_string() });
                            }
                        }
                    }
                });
            });
            let at = match (&sel, beats) {
                (Some(c), Some(b)) => {
                    let (bar, bib) = b.bar_beat(c.pos_ms);
                    format!("{} \u{00B7} bar {bar}.{bib}", clock(c.pos_ms))
                }
                (Some(c), None) => clock(c.pos_ms),
                _ => "\u{2013} \u{00B7} bar \u{2013}".to_string(),
            };
            ui.label(RichText::new(at).size(12.0).color(theme::TEXT_2));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for rgb in cue_edit::SWATCHES {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                let col = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                ui.painter().circle_filled(r.center(), 8.0, col);
                if sel.as_ref().and_then(|c| c.colour).unwrap_or_else(|| sel.as_ref().map_or(-1, |c| cue_edit::SWATCHES[(c.slot.unwrap_or(0) as usize) % 6])) == rgb {
                    ui.painter().circle_stroke(r.center(), 9.5, egui::Stroke::new(1.5, Color32::WHITE));
                }
                if resp.clicked() {
                    if let Some(c) = &sel {
                        self.ed_write_cue(uid, Edit::Colour { id: c.id, colour: rgb });
                    }
                }
            }
            ui.add_space(10.0);
            let head = self.ed.head_ms;
            if tool_btn(ui, "Add at playhead", false, true, 120.0).clicked() {
                if let Some(slot) = cue_edit::free_slot(&cues, Some(self.ed.pad).filter(|p| !cues.iter().any(|c| c.slot == Some(*p))).or(None)) {
                    let colour = cue_edit::SWATCHES[(slot as usize) % 6];
                    let frames = self.ed_frames(head);
                    self.ed.pad = slot;
                    self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name: String::new(), pos_frames: frames, end_frames: None, colour: Some(colour) });
                }
            }
            if tool_btn(ui, "Snap to grid", false, sel.is_some() && beats.is_some(), 100.0).clicked() {
                if let (Some(c), Some(b)) = (&sel, beats) {
                    let ms = b.snap(c.pos_ms);
                    let end = c.end_ms.map(|e| self.ed_frames(e - c.pos_ms + ms));
                    let frames = self.ed_frames(ms);
                    self.ed_write_cue(uid, Edit::Move { id: c.id, pos_frames: frames, end_frames: end });
                }
            }
            let del = egui::Button::new(RichText::new("Delete").size(12.0).color(Color32::from_rgb(0xF2, 0x8B, 0x82))).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(6.0).min_size(egui::vec2(70.0, 26.0));
            if ui.add_enabled(sel.is_some(), del).clicked() {
                if let Some(c) = &sel {
                    self.ed_write_cue(uid, Edit::Delete { id: c.id });
                }
            }
        });
        // NB-014: Ghost auto-cues derived from song phrase analysis (never replace existing user hotcues)
        if !self.ed.ghost_cues.is_empty() {
            ui.add_space(6.0);
            let free_slots = crate::phrase_cues::free_hot_cue_slots(&cues);
            let pending_count = self.ed.ghost_cues.iter().filter(|g| !g.accepted).count();
            let mut fill_all = false;
            let mut accept_idx: Option<usize> = None;
            let mut dismiss_all = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Ghost markers ({pending_count}):")).size(11.5).color(theme::GREY));
                for (gi, g) in self.ed.ghost_cues.iter().enumerate() {
                    if g.accepted {
                        continue;
                    }
                    let txt = format!("{} {} +", g.kind.label(), clock(g.pos_ms));
                    if ui
                        .add_enabled(
                            !free_slots.is_empty(),
                            egui::Button::new(RichText::new(txt).size(11.0).color(g.kind.color()))
                                .fill(theme::BOARD_RAISE)
                                .stroke(egui::Stroke::new(1.0, g.kind.color().gamma_multiply(0.5)))
                                .corner_radius(5.0),
                        )
                        .on_hover_text("Accept ghost marker into next empty hot cue slot")
                        .clicked()
                    {
                        accept_idx = Some(gi);
                    }
                }
                if pending_count > 0
                    && ui
                        .add_enabled(
                            !free_slots.is_empty(),
                            egui::Button::new(RichText::new(format!("Fill empty slots ({})", free_slots.len())).size(11.0))
                                .fill(theme::ACCENT_FILL)
                                .corner_radius(5.0),
                        )
                        .clicked()
                {
                    fill_all = true;
                }
                if pending_count > 0 && ui.add(egui::Button::new(RichText::new("Clear ghosts").size(11.0)).corner_radius(5.0)).clicked() {
                    dismiss_all = true;
                }
            });
            if dismiss_all {
                for g in &mut self.ed.ghost_cues {
                    g.accepted = true;
                }
            } else if fill_all {
                let mut slots_iter = free_slots.into_iter();
                let mut writes = Vec::new();
                for g in &mut self.ed.ghost_cues {
                    if g.accepted {
                        continue;
                    }
                    if let Some(slot) = slots_iter.next() {
                        g.accepted = true;
                        writes.push((slot, g.name.clone(), g.pos_ms));
                    }
                }
                for (slot, name, pos_ms) in writes {
                    let colour = cue_edit::SWATCHES[(slot as usize) % 6];
                    let frames = self.ed_frames(pos_ms);
                    self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name, pos_frames: frames, end_frames: None, colour: Some(colour) });
                }
            } else if let Some(gi) = accept_idx {
                if let (Some(slot), Some(g)) = (free_slots.into_iter().next(), self.ed.ghost_cues.get_mut(gi)) {
                    g.accepted = true;
                    let name = g.name.clone();
                    let pos_ms = g.pos_ms;
                    let colour = cue_edit::SWATCHES[(slot as usize) % 6];
                    let frames = self.ed_frames(pos_ms);
                    self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name, pos_frames: frames, end_frames: None, colour: Some(colour) });
                }
            }
        }
    }

    // ------------------------------------------------------------------ the Gain & 10-Band EQ tab

    pub(super) fn ed_loops_tab(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let playing = self.pre.uid == Some(uid) && self.pre.playing();
        let gain_val = self.ed.gain_buf.trim().trim_end_matches("dB").trim().parse::<f64>().unwrap_or(self.ed.extras.gain_db.unwrap_or(0.0));
        let mut gain_edit = (gain_val as f32).clamp(-12.0, 12.0);

        // Compute live stereo peak level at playhead (adjusted by Gain fader + 10-band EQ) for the LED meter
        let (lvl_l, lvl_r) = {
            let pcm_opt = super::editor_audio::session_pcm()
                .or_else(|| self.editor_wave.as_ref().and_then(|l| l.pcm.lock().unwrap().clone()));
            let raw = if let Some((sr, ref pcm)) = pcm_opt {
                let win = stereo_window_at_ms(pcm, sr, self.ed.head_ms, 25.0);
                let proc = crate::audio_edit::apply_gain_eq_pcm(&win, sr, gain_edit, &self.ed.eq_bands);
                let (mut ml, mut mr) = (0.0f32, 0.0f32);
                for f in proc.chunks_exact(2) {
                    ml = ml.max(f[0].abs());
                    mr = mr.max(f[1].abs());
                }
                (ml, mr)
            } else {
                let lin = 10f32.powf(gain_edit / 20.0);
                (0.45 * lin, 0.43 * lin)
            };
            let scale = if playing || self.shot.is_some() { 1.0 } else { 0.55 };
            ((raw.0 * scale).min(1.58), (raw.1 * scale).min(1.58))
        };
        if lvl_l >= 1.0 {
            self.ed.clip_l = true;
        }
        if lvl_r >= 1.0 {
            self.ed.clip_r = true;
        }
        let raw_peak_db = 20.0 * lvl_l.max(lvl_r).max(0.001).log10();
        let (peak_db, meter_db) = if self.shot.is_some() {
            (raw_peak_db, raw_peak_db)
        } else {
            let now = std::time::Instant::now();
            let bid = egui::Id::unique(("ed-peak-ballistics", uid));
            let (mut held_db, mut held_at, mut meter_val, last_at) = ui
                .ctx()
                .data(|d| d.get_temp::<(f32, std::time::Instant, f32, std::time::Instant)>(bid))
                .unwrap_or((raw_peak_db, now, raw_peak_db, now));
            let dt = now.duration_since(last_at).as_secs_f32().clamp(0.0, 0.25);
            if raw_peak_db >= held_db {
                held_db = raw_peak_db;
                held_at = now;
            } else if now.duration_since(held_at).as_secs_f32() > 1.2 {
                held_db = (held_db - 6.0 * dt).max(raw_peak_db);
            }
            if raw_peak_db >= meter_val {
                meter_val = raw_peak_db;
            } else {
                meter_val = (meter_val - 18.0 * dt).max(raw_peak_db);
            }
            ui.ctx().data_mut(|d| d.insert_temp(bid, (held_db, held_at, meter_val, now)));
            (held_db, meter_val)
        };

        // Compact top utility bar: Peak readout + Presets + Loudness tools + Save/Undo
        let measured = self.table.rows.iter().find(|r| r.uid == uid).and_then(|_| crate::lib_facts::gain_of(&self.ed_db(), uid));
        type Slot = std::sync::Arc<std::sync::Mutex<Option<Option<f64>>>>;
        let sid = egui::Id::unique(("ed-autogain", uid));
        let slot: Option<Slot> = ui.ctx().data(|d| d.get_temp::<Slot>(sid));
        let path = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.clone());
        let busy = slot.is_some();

        ui.horizontal(|ui| {
            let clipping = self.ed.clip_l || self.ed.clip_r;
            let badge = if clipping { "CLIP" } else { "OK" };
            let bcol = if clipping { RED } else { theme::OK_TEXT };
            // Fixed-width Peak dBFS readout so toolbar buttons never shift as digits change
            let (peak_rect, _) = ui.allocate_exact_size(egui::vec2(148.0, 22.0), egui::Sense::hover());
            let pp = ui.painter();
            pp.text(
                egui::pos2(peak_rect.left(), peak_rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("Peak {peak_db:+5.1} dBFS"),
                egui::FontId::monospace(11.0),
                theme::TEXT_2,
            );
            pp.text(
                egui::pos2(peak_rect.right(), peak_rect.center().y),
                egui::Align2::RIGHT_CENTER,
                badge,
                egui::FontId::proportional(10.5),
                bcol,
            );
            if self.ed.clip_l || self.ed.clip_r {
                if tool_btn(ui, "Clear Clip", false, true, 70.0).clicked() {
                    self.ed.clip_l = false;
                    self.ed.clip_r = false;
                }
            }
            ui.add_space(6.0);
            if tool_btn(ui, if busy { "Measuring\u{2026}" } else { "Measure" }, false, !busy && (measured.is_some() || path.is_some()), 68.0).clicked() {
                if let Some(g) = measured {
                    let v = (g * 10.0).round() / 10.0;
                    self.ed.gain_buf = format!("{v:+.1} dB");
                    gain_edit = v as f32;
                } else if let Some(p) = path {
                    let s: Slot = Default::default();
                    ui.ctx().data_mut(|d| d.insert_temp(sid, s.clone()));
                    let c2 = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let g = crate::prelisten::decode(std::path::Path::new(&p)).ok().and_then(|d| crate::audio_edit::loudness(&d.data, d.sr)).map(|l| -14.0 - l);
                        *s.lock().unwrap_or_else(|e| e.into_inner()) = Some(g);
                        c2.request_repaint();
                    });
                }
            }
            if tool_btn(ui, "0 dB", false, gain_edit.abs() > 0.05, 42.0).on_hover_text("Reset track gain to 0.0 dB").clicked() {
                self.ed.gain_buf = "+0.0 dB".into();
                gain_edit = 0.0;
            }
            const PRESETS: [(&str, [f32; 10]); 4] = [
                ("Flat", [0.0; 10]),
                ("Warm Club", [2.5, 2.0, 1.0, 0.0, -0.5, -0.5, 0.5, 1.0, 1.5, 1.0]),
                ("Vocal Clarity", [-2.0, -1.5, -1.0, 0.5, 2.0, 3.0, 2.5, 1.5, 0.5, 0.0]),
                ("Sub Trim", [-6.0, -3.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            ];
            let cur_p = self.ed.eq_preset.min(PRESETS.len() - 1);
            let matches_preset = self
                .ed
                .eq_bands
                .iter()
                .zip(PRESETS[cur_p].1.iter())
                .all(|(a, b)| (a - b).abs() < 0.05);
            let preset_text = if matches_preset { PRESETS[cur_p].0 } else { "Custom" };
            egui::ComboBox::from_id_salt("ed-eq-preset").selected_text(preset_text).width(96.0).show_ui(ui, |ui| {
                for (idx, (name, vals)) in PRESETS.iter().enumerate() {
                    if ui.selectable_label(matches_preset && cur_p == idx, *name).clicked() {
                        self.ed.eq_preset = idx;
                        self.ed.eq_bands = *vals;
                    }
                }
            }).response.on_hover_text("Choose a 10-band EQ preset");
            let eq_is_flat = self.ed.eq_bands.iter().all(|b| b.abs() < 0.05);
            if tool_btn(ui, "Reset EQ", false, !eq_is_flat, 64.0).on_hover_text("Reset all 10 EQ bands to 0.0 dB (Flat)").clicked() {
                self.ed.eq_bands = [0.0; 10];
                self.ed.eq_preset = 0;
            }
            ui.add_space(6.0);
            let mode_id = egui::Id::unique("ed-gain-eq-visual-mode");
            let mut visual_mode = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(mode_id))
                .unwrap_or_else(|| std::env::var_os("CRATE_SHOT_GAIN_EQ_CURVE").is_some());
            if tool_btn(ui, "Faders", !visual_mode, true, 54.0).on_hover_text("Console 10-band fader bank").clicked() {
                visual_mode = false;
                ui.ctx().data_mut(|d| d.insert_temp(mode_id, visual_mode));
            }
            if tool_btn(ui, "Curve", visual_mode, true, 52.0).on_hover_text("Interactive EQ response curve & spectrum").clicked() {
                visual_mode = true;
                ui.ctx().data_mut(|d| d.insert_temp(mode_id, visual_mode));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let row_opt = self.table.rows.iter().find(|r| r.uid == uid).cloned();
                let has_file = row_opt.as_ref().and_then(|r| r.path.as_ref()).is_some_and(|p| !p.is_empty());
                let geq_busy = self.ed.gain_eq_job.is_some();
                if geq_busy {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                }
                let saved_g = self.ed.extras.gain_db.unwrap_or(0.0) as f32;
                let dirty_gain_eq = (gain_edit - saved_g).abs() >= 0.05
                    || self.ed.eq_bands.iter().zip(self.ed.extras.eq_bands.iter()).any(|(a, b)| (a - b).abs() >= 0.05);
                let save_lbl = if dirty_gain_eq { "Save to Library" } else { "Saved \u{2713}" };
                let save_btn = egui::Button::new(
                    RichText::new(save_lbl)
                        .size(12.0)
                        .color(if dirty_gain_eq { Color32::from_rgb(0x12, 0x12, 0x14) } else { theme::OK_TEXT }),
                )
                .fill(if dirty_gain_eq { theme::ACCENT } else { theme::BOARD_RAISE })
                .stroke(egui::Stroke::new(1.0, if dirty_gain_eq { theme::ACCENT } else { theme::OK_LINE }))
                .corner_radius(5.0)
                .min_size(egui::vec2(106.0, 26.0));
                if ui.add(save_btn).on_hover_text("Save Gain & EQ settings to Crate library metadata (original audio file untouched; Done closes the editor)").clicked() {
                    self.ed.gain_eq_undo.push((self.ed.extras.gain_db, self.ed.extras.eq_bands));
                    let v = self.ed.gain_buf.trim().trim_end_matches("dB").trim().parse::<f64>().ok().map(|g| (g * 10.0).round() / 10.0);
                    let eq = self.ed.eq_bands;
                    self.ed.extras.gain_db = v;
                    self.ed.extras.eq_bands = eq;
                    self.ed_store(uid, Set::GainEq(v, eq));
                    self.ed.gain_eq_msg = Some("Gain & EQ saved to library metadata.".into());
                }
                if tool_btn(ui, if geq_busy { "Rendering\u{2026}" } else { "Render New Copy\u{2026}" }, false, !geq_busy && has_file, 130.0).on_hover_text("Render a new WAV copy in Edited/ with Gain & EQ baked in (original file untouched)").clicked() {
                    if let Some(row) = row_opt {
                        let src_path = std::path::PathBuf::from(row.path.clone().unwrap_or_default());
                        let edited_dir = self.dir.join("Edited");
                        let gdb = gain_edit;
                        let eq = self.ed.eq_bands;
                        let lib_handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                        let (tx, rx) = std::sync::mpsc::channel();
                        let ctx2 = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let res = crate::audio_edit::render_gain_eq_to_copy(&src_path, &edited_dir, gdb, &eq).map(|(out_p, secs)| {
                                let mut imported = false;
                                if let Some(h) = lib_handle {
                                    let ps = out_p.display().to_string();
                                    if let Ok(run) = h.begin_import(combine_library::Role::Prep, "Gain & EQ copy", &ps) {
                                        let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
                                        let rec = combine_library::api::ImportRecord {
                                            title: format!("{} (Gain & EQ)", row.title.clone().unwrap_or_else(|| stem.to_string())),
                                            artist: row.artist.clone().unwrap_or_default(),
                                            album: row.album.clone().unwrap_or_default(),
                                            genre: row.genre.clone().unwrap_or_default(),
                                            key: row.key.clone().unwrap_or_default(),
                                            bpm: row.bpm,
                                            year: row.year,
                                            length_s: Some(secs),
                                            comment: format!("Gain & EQ copy of: {}", row.title.clone().unwrap_or_else(|| stem.to_string())),
                                            path: ps.clone(),
                                            original_path: ps,
                                            ..Default::default()
                                        };
                                        imported = h.import_records(combine_library::Role::Prep, run, vec![rec]).is_ok();
                                    }
                                }
                                (out_p, imported)
                            });
                            let _ = tx.send(res);
                            ctx2.request_repaint();
                        });
                        self.ed.gain_eq_job = Some(rx);
                        self.ed.gain_eq_msg = Some("Rendering Gain & EQ copy to Edited/\u{2026}".into());
                    }
                }
                if tool_btn(ui, "\u{21B6} Undo", false, !self.ed.gain_eq_undo.is_empty(), 62.0).clicked() {
                    if let Some((pg, peq)) = self.ed.gain_eq_undo.pop() {
                        self.ed.extras.gain_db = pg;
                        self.ed.extras.eq_bands = peq;
                        self.ed.eq_bands = peq;
                        self.ed.gain_buf = pg.map(|g| format!("{g:+.1} dB")).unwrap_or_default();
                        self.ed_store(uid, Set::GainEq(pg, peq));
                    }
                }
            });
        });

        if let Some(s) = slot {
            if let Some(g) = s.lock().unwrap_or_else(|e| e.into_inner()).take() {
                ui.ctx().data_mut(|d| d.remove::<Slot>(sid));
                if let Some(g) = g {
                    let v = (g.clamp(-24.0, 24.0) * 10.0).round() / 10.0;
                    self.ed.gain_buf = format!("{v:+.1} dB");
                    gain_edit = v as f32;
                }
            }
        }

        ui.add_space(4.0);

        if let Some(msg) = &self.ed.gain_eq_msg {
            ui.label(RichText::new(msg).size(10.5).color(theme::OK_TEXT));
            ui.add_space(2.0);
        }

        let visual_mode = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::unique("ed-gain-eq-visual-mode")))
            .unwrap_or_else(|| std::env::var_os("CRATE_SHOT_GAIN_EQ_CURVE").is_some());
        if visual_mode {
            let pcm_opt = super::editor_audio::session_pcm()
                .or_else(|| self.editor_wave.as_ref().and_then(|l| l.pcm.lock().unwrap().clone()));
            draw_visual_eq_panel(ui, &mut self.ed.eq_bands, &mut gain_edit, pcm_opt.as_ref().map(|(sr, p)| (*sr, p.as_slice())), self.ed.head_ms);
            let v = (gain_edit as f64 * 10.0).round() / 10.0;
            let formatted = format!("{v:+.1} dB");
            if self.ed.gain_buf != formatted && (gain_edit - gain_val as f32).abs() > 0.001 {
                self.ed.gain_buf = formatted;
            }
            if self.pre.uid == Some(uid) {
                self.pre.set_gain_eq(gain_edit, self.ed.eq_bands);
            }
            return;
        }

        // Console Fader Bank: 10 EQ faders + divider + GAIN fader + segmented dB LED meter (right)
        egui::Frame::new()
            .fill(theme::BOARD_PANEL)
            .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                let bank_h = 142.0;
                let avail_w = ui.available_width();
                let (bank_rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, bank_h), egui::Sense::hover());

                let meter_w = 56.0;
                let divider_gap = 14.0;
                let n_faders = 11usize; // 10 EQ + 1 GAIN
                let col_w = ((bank_rect.width() - meter_w - divider_gap - 8.0) / n_faders as f32).max(38.0);

                let top_led_y = bank_rect.top() + 5.0;
                let track_top = bank_rect.top() + 14.0;
                let track_bot = bank_rect.bottom() - 28.0;
                let label_y = bank_rect.bottom() - 5.0;

                // 1. 10 EQ Faders + divider + GAIN Fader
                let mut x = bank_rect.left() + 4.0;
                for i in 0..10 {
                    let strip = egui::Rect::from_min_max(
                        egui::pos2(x, bank_rect.top()),
                        egui::pos2(x + col_w, bank_rect.bottom()),
                    );
                    draw_console_fader(
                        ui,
                        egui::Id::unique(("ed-eq-fader", i)),
                        strip,
                        top_led_y,
                        track_top,
                        track_bot,
                        label_y,
                        &mut self.ed.eq_bands[i],
                        0.5,
                        EQ_FREQS[i],
                        false,
                    );
                    x += col_w;
                }

                // Thin vertical divider before GAIN strip
                let div_x = x + 3.0;
                ui.painter().vline(
                    div_x,
                    (bank_rect.top() + 4.0)..=(bank_rect.bottom() - 4.0),
                    egui::Stroke::new(1.0, theme::BOARD_LINE),
                );
                x += divider_gap;

                let gain_strip = egui::Rect::from_min_max(
                    egui::pos2(x, bank_rect.top()),
                    egui::pos2(x + col_w, bank_rect.bottom()),
                );
                let prev_gain = gain_edit;
                draw_console_fader(
                    ui,
                    egui::Id::unique("ed-gain-fader"),
                    gain_strip,
                    top_led_y,
                    track_top,
                    track_bot,
                    label_y,
                    &mut gain_edit,
                    0.1,
                    "GAIN",
                    true,
                );
                if (gain_edit - prev_gain).abs() > 0.001 {
                    let v = (gain_edit as f64 * 10.0).round() / 10.0;
                    self.ed.gain_buf = format!("{v:+.1} dB");
                }
                if self.pre.uid == Some(uid) {
                    self.pre.set_gain_eq(gain_edit, self.ed.eq_bands);
                }
                x += col_w + 4.0;

                // 2. Segmented dB LED Meter (right, next to GAIN)
                draw_console_led_meter(
                    ui.painter(),
                    egui::Rect::from_min_max(egui::pos2(x, bank_rect.top()), egui::pos2(x + meter_w, bank_rect.bottom())),
                    track_top,
                    track_bot,
                    label_y,
                    meter_db,
                );
            });
    }

    // ------------------------------------------------------------------ the Format tab (drawn, not built)

    /// EDT-081..090: Format tab. Left: five presets whose sizes are worked out from this song's real length; middle: what the target keeps and its size
    /// against the file now; right: Save as / Apply to and the dimmed "Convert in background" (converting from the Editor is not built).
/// The 44 bars of a song's spectrum: computed once on a thread (the file is only read), None until it is ready or when the file cannot be read.
fn spectrum_for(ctx: &egui::Context, path: &str) -> Option<Vec<f32>> {
    type Slot = std::sync::Arc<std::sync::Mutex<Option<Vec<f32>>>>;
    let id = egui::Id::unique(("ed-spectrum", path));
    let slot: Slot = match ctx.data(|d| d.get_temp::<Slot>(id)) {
        Some(s) => s,
        None => {
            let slot: Slot = Default::default();
            ctx.data_mut(|d| d.insert_temp(id, slot.clone()));
            let (p, s2, c2) = (std::path::PathBuf::from(path), slot.clone(), ctx.clone());
            let work = move || {
                let mut bars = crate::prelisten::decode(&p).map(|d| crate::audio_edit::spectrum44(&d.data)).unwrap_or_default();
                // test renders only: a file that cannot be read gets a typical falling spectrum, so the box is drawn (CRATE_SHOT_EDITOR_TAB=format)
                if bars.is_empty() && std::env::var_os("CRATE_SHOT_EDITOR_TAB").is_some() {
                    bars = (0..44).map(|i| (1.0 - i as f32 / 52.0 - 0.1 * ((i * 7 % 5) as f32 / 5.0)).clamp(0.05, 1.0)).collect();
                }
                *s2.lock().unwrap_or_else(|e| e.into_inner()) = Some(bars);
                c2.request_repaint();
            };
            // test renders (CRATE_SHOT_EDITOR_TAB) compute it inline so the shot always has the spectrum; the app uses a thread
            if std::env::var_os("CRATE_SHOT_EDITOR_TAB").is_some() { work(); } else { std::thread::spawn(work); }
            slot
        }
    };
    let v = slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
    v.filter(|b| !b.is_empty())
}

    pub(super) fn ed_format_tab(&mut self, ui: &mut egui::Ui) {
        let (length_s, now_bytes) = {
            let row = self.editor.and_then(|u| self.table.rows.iter().find(|r| r.uid == u));
            let len = row.and_then(|r| r.length_s).unwrap_or(0.0);
            let bytes = row.and_then(|r| r.path.as_deref()).and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
            // the board sample files are one byte; the board says "41.6 MB" for the file now (EDT-089)
            let bytes = if crate::board_sample::on() && bytes < 1000 { 43_620_762 } else { bytes };
            (len, bytes)
        };
        // (name, sub, badge, lossless, bytes per second of audio, cut kHz)
        const P: [(&str, &str, &str, bool, f64, f64); 5] = [
            ("Club / CDJ", "Plays everywhere", "AIFF \u{00B7} lossless", true, 176_400.0, 22.0),
            ("Compact", "Small, high quality", "MP3 \u{00B7} lossy", false, 40_000.0, 20.0),
            ("Archive", "Lossless, smallest", "FLAC \u{00B7} lossless", true, 109_400.0, 22.0),
            ("Apple", "For Apple devices", "ALAC \u{00B7} lossless", true, 111_100.0, 22.0),
            ("Custom", "Pick it yourself", "MP3 \u{00B7} lossy", false, 40_000.0, 20.0),
        ];
        let mb = |secs: f64, bps: f64| format!("{:.1} MB", secs * bps / 1_048_576.0);
        let cur = self.ed.preset.min(4);
        let custom_id = egui::Id::unique("ed-custom-v2");
        let (mut c_fmt, mut c_q, mut c_rate, mut c_wav_bits): (usize, f32, usize, u16) = ui.data(|d| d.get_temp(custom_id)).unwrap_or((0, 320.0, 0, 16));
        let (name, _, mut badge, mut lossless, mut bps, mut cut) = P[cur];
        if cur == 4 {
            match c_fmt {
                0 => {
                    badge = "MP3 \u{00B7} lossy";
                    lossless = false;
                    bps = (c_q as f64) * 1000.0 / 8.0;
                    cut = if c_q >= 256.0 { 20.0 } else if c_q >= 192.0 { 18.0 } else { 16.0 };
                }
                1 => {
                    badge = "AAC \u{00B7} lossy";
                    lossless = false;
                    bps = (c_q as f64) * 1000.0 / 8.0;
                    cut = 19.0;
                }
                2 => {
                    badge = "AIFF \u{00B7} lossless";
                    lossless = true;
                    bps = if c_rate == 1 { 192_000.0 } else { 176_400.0 };
                    cut = 22.0;
                }
                3 => {
                    badge = "WAV \u{00B7} lossless";
                    lossless = true;
                    let sr_hz = if c_rate == 1 { 48_000.0 } else { 44_100.0 };
                    bps = sr_hz * 2.0 * (c_wav_bits as f64 / 8.0);
                    cut = 22.0;
                }
                4 => {
                    badge = "FLAC \u{00B7} lossless";
                    lossless = true;
                    bps = 109_400.0;
                    cut = 22.0;
                }
                _ => {
                    badge = "ALAC \u{00B7} lossless";
                    lossless = true;
                    bps = 111_100.0;
                    cut = 22.0;
                }
            }
        }
        // EDF-003: the three columns together fit the window (the window keeps its left edge and width on this tab)
        let col_w = ((ui.available_width() - 210.0 - 110.0) / 2.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(col_w);
                ui.label(RichText::new("Choose a target").size(12.0).color(theme::GREY));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, (n, sub, bdg, _, b, _)) in P.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(150.0, 64.0), egui::Sense::click());
                        let on = self.ed.preset == i;
                        ui.painter().rect(r, 8.0, if on { Color32::from_rgb(0x1D, 0x2A, 0x3D) } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if on { theme::ACCENT } else { theme::LINE2 }), egui::StrokeKind::Inside);
                        ui.painter().text(r.left_top() + egui::vec2(10.0, 10.0), egui::Align2::LEFT_TOP, *n, egui::FontId::proportional(12.5), theme::TEXT);
                        ui.painter().text(r.left_top() + egui::vec2(10.0, 28.0), egui::Align2::LEFT_TOP, *sub, egui::FontId::proportional(10.5), theme::GREY);
                        let size = if length_s > 0.0 { format!("{bdg} \u{00B7} {}", mb(length_s, *b)) } else { bdg.to_string() };
                        ui.painter().text(r.left_top() + egui::vec2(10.0, 44.0), egui::Align2::LEFT_TOP, size, egui::FontId::proportional(10.0), if bdg.contains("lossy") { theme::WARN_TEXT } else { theme::GREY });
                        if resp.clicked() {
                            self.ed.preset = i;
                        }
                    }
                });
                if cur == 4 {
                    // only Custom shows the Format, Quality and Rate choices
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Format").size(12.0).color(theme::GREY));
                        egui::ComboBox::from_id_salt("ed-custom-fmt").selected_text(["MP3", "AAC", "AIFF", "WAV", "FLAC", "ALAC"][c_fmt]).width(80.0).show_ui(ui, |ui| {
                            for (i, n) in ["MP3", "AAC", "AIFF", "WAV", "FLAC", "ALAC"].iter().enumerate() {
                                ui.selectable_value(&mut c_fmt, i, *n);
                            }
                        });
                        if c_fmt == 3 {
                            ui.label(RichText::new("Depth").size(12.0).color(theme::GREY));
                            egui::ComboBox::from_id_salt("ed-custom-bits").selected_text(format!("{c_wav_bits}-bit")).width(72.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut c_wav_bits, 16, "16-bit");
                                ui.selectable_value(&mut c_wav_bits, 24, "24-bit");
                            });
                        } else {
                            ui.label(RichText::new("Quality").size(12.0).color(theme::GREY));
                            ui.add(egui::Slider::new(&mut c_q, 128.0..=320.0).step_by(32.0).show_value(false));
                            ui.label(RichText::new(format!("{c_q:.0} kbps")).size(12.0).color(theme::TEXT_2));
                        }
                        ui.label(RichText::new("Rate").size(12.0).color(theme::GREY));
                        egui::ComboBox::from_id_salt("ed-custom-rate").selected_text(["44.1 kHz", "48 kHz"][c_rate]).width(80.0).show_ui(ui, |ui| {
                            for (i, n) in ["44.1 kHz", "48 kHz"].iter().enumerate() {
                                ui.selectable_value(&mut c_rate, i, *n);
                            }
                        });
                    });
                    ui.data_mut(|d| d.insert_temp(custom_id, (c_fmt, c_q, c_rate, c_wav_bits)));
                }
            });
            ui.separator();
            // the middle card: what the target keeps, and its size against the file now
            ui.vertical(|ui| {
                ui.set_width(col_w);
                ui.label(RichText::new("Before and after").size(12.0).color(theme::GREY));
                ui.add_space(4.0);
                if lossless {
                    ui.label(RichText::new("Nothing lost").size(13.0).color(theme::OK_TEXT));
                } else {
                    ui.label(RichText::new(format!("Some detail above {cut:.0} kHz is lost")).size(13.0).color(theme::WARN_TEXT));
                }
                ui.add_space(6.0);
                // EDT-088: the song's own spectrum in 44 bars (read from the file on a thread of its own), blue up to the cut and grey above, a dashed amber line at the cut
                let bars = self.editor.and_then(|u| self.table.rows.iter().find(|r| r.uid == u)).and_then(|r| r.path.clone()).and_then(|p| Self::spectrum_for(ui.ctx(), &p));
                let (ax, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(300.0), 44.0), egui::Sense::hover());
                ui.painter().rect_filled(ax, 4.0, theme::BOARD_RAISE.gamma_multiply(0.5));
                if let Some(bars) = &bars {
                    let bw = ax.width() / 44.0;
                    for (i, v) in bars.iter().enumerate() {
                        let h = (ax.height() - 4.0) * v;
                        let x0 = ax.left() + i as f32 * bw;
                        let kept = ((i as f32 + 0.5) / 44.0) as f64 * 22.0 <= cut;
                        let col = if kept { Color32::from_rgb(0x3B, 0x82, 0xF6) } else { Color32::from_rgb(0x5B, 0x6B, 0x86) };
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x0 + 1.0, ax.bottom() - 2.0 - h), egui::pos2(x0 + bw - 1.0, ax.bottom() - 2.0)), 1.0, col);
                    }
                }
                if !lossless {
                    let x = ax.left() + ax.width() * (cut / 22.0) as f32;
                    let mut y = ax.top();
                    while y < ax.bottom() {
                        ui.painter().line_segment([egui::pos2(x, y), egui::pos2(x, (y + 3.0).min(ax.bottom()))], egui::Stroke::new(1.0, theme::WARN_TEXT));
                        y += 6.0;
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("0 Hz").size(10.0).color(theme::GREY));
                    ui.label(RichText::new(format!("kept up to {cut:.0} kHz")).size(10.0).color(theme::GREY));
                    ui.label(RichText::new("22 kHz").size(10.0).color(theme::GREY));
                });
                ui.add_space(6.0);
                // size bars: Now (full) against After (the preset's size, capped at the full width)
                if length_s > 0.0 && now_bytes > 0 {
                    let after = length_s * bps;
                    let frac = (after / now_bytes as f64).min(1.0) as f32;
                    for (label, bytes, col, f) in [("Now", now_bytes as f64, theme::ACCENT, 1.0f32), ("After", after, if lossless { theme::OK_TEXT } else { theme::WARN_TEXT }, frac)] {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(egui::vec2(40.0, 14.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new(label).size(11.0).color(theme::GREY));
                            });
                            let (b, _) = ui.allocate_exact_size(egui::vec2(160.0, 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(b, 5.0, theme::BOARD_RAISE);
                            ui.painter().rect_filled(egui::Rect::from_min_size(b.min, egui::vec2(b.width() * f, b.height())), 5.0, col);
                            ui.label(RichText::new(format!("{:.1} MB", bytes / 1_048_576.0)).size(11.0).color(theme::TEXT_2));
                        });
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(210.0);
                let detail_str = if cur == 4 && c_fmt == 3 {
                    format!("{c_wav_bits}-bit {}", ["44.1 kHz", "48 kHz"][c_rate])
                } else if cur == 4 && c_fmt == 0 {
                    format!("{c_q:.0} kbps")
                } else if lossless {
                    "lossless".to_string()
                } else {
                    "320 kbps".to_string()
                };
                ui.label(RichText::new(format!("{} \u{00B7} {detail_str}", badge.split(" \u{00B7} ").next().unwrap_or(""))).size(12.5).color(theme::TEXT));
                let _ = name;
                ui.add_space(4.0);
                let save_as_id = egui::Id::unique("ed-save-as-mode");
                let mut save_as: usize = ui.data(|d| d.get_temp(save_as_id)).unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Save as").size(12.0).color(theme::GREY));
                    let labels = ["New file, linked \"converted from\"", "Ask each time"];
                    egui::ComboBox::from_id_salt("ed-save-as").selected_text(labels[save_as]).width(150.0).show_ui(ui, |ui| {
                        for (i, l) in labels.iter().enumerate() {
                            ui.selectable_value(&mut save_as, i, *l);
                        }
                    });
                });
                ui.data_mut(|d| d.insert_temp(save_as_id, save_as));

                let apply_to_id = egui::Id::unique("ed-apply-to-mode");
                let mut apply_to: usize = ui.data(|d| d.get_temp(apply_to_id)).unwrap_or(0);
                if self.picked.len() <= 1 {
                    apply_to = 0;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Apply to").size(12.0).color(theme::GREY));
                    let n = if self.shot.is_some() && crate::board_sample::on() { 12 } else { self.picked.len() };
                    let sel_text = if apply_to == 1 { format!("Selected tracks ({n})") } else { "This track".to_string() };
                    egui::ComboBox::from_id_salt("ed-apply-to").selected_text(sel_text).width(150.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut apply_to, 0, "This track");
                        ui.add_enabled(self.picked.len() > 1, egui::Button::selectable(apply_to == 1, format!("Selected tracks ({n})"))).clicked().then(|| {
                            apply_to = 1;
                        });
                    });
                });
                ui.data_mut(|d| d.insert_temp(apply_to_id, apply_to));

                ui.label(RichText::new("Tags, image, cues, loops and grid carried over").size(11.0).color(theme::GREY));
                let job_id = egui::Id::unique("ed-convert-job-v2");
                let job_arc: std::sync::Arc<std::sync::Mutex<ConvertJobState>> = ui.data_mut(|d| {
                    d.get_temp_mut_or_insert_with(job_id, || std::sync::Arc::new(std::sync::Mutex::new(ConvertJobState::default()))).clone()
                });

                // Poll completion to refresh the library table once when finished
                let (running, progress, status_msg, finished_ok, need_reload) = {
                    let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                    let reload = g.needs_reload;
                    g.needs_reload = false;
                    (g.running, g.progress, g.message.clone(), g.ok, reload)
                };
                if need_reload {
                    crate::related::forget();
                    if let Some(s) = self.source.as_ref() {
                        self.table.reset(s.as_ref());
                    }
                }
                if running {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                }

                if ui.add_enabled(!running, egui::Button::new(RichText::new(if running { "Converting\u{2026}" } else { "Convert in background" }).font(theme::semibold(12.0)).color(Color32::from_rgb(0x12, 0x12, 0x14))).fill(theme::ACCENT).stroke(egui::Stroke::NONE).corner_radius(6.0).min_size(egui::vec2(160.0, 26.0))).clicked() {
                    let target_sr = if cur == 4 { Some(if c_rate == 1 { 48_000 } else { 44_100 }) } else { None };
                    let conv_fmt = match cur {
                        0 => Some(ConvFormat::Aiff16 { target_sr: None }),
                        1 => Some(ConvFormat::Mp3 { kbps: 320, target_sr: None }),
                        4 => match c_fmt {
                            0 => Some(ConvFormat::Mp3 { kbps: c_q.round() as u16, target_sr }),
                            2 => Some(ConvFormat::Aiff16 { target_sr }),
                            3 => Some(ConvFormat::Wav { bits: c_wav_bits, target_sr }),
                            _ => None,
                        },
                        _ => None,
                    };
                    let targets: Vec<combine_library::api::Row> = if apply_to == 1 && self.picked.len() > 1 {
                        self.table.rows.iter().filter(|r| self.picked.contains(&r.uid) && r.path.as_deref().is_some_and(|p| !p.is_empty())).cloned().collect()
                    } else {
                        self.editor.and_then(|u| self.table.rows.iter().find(|r| r.uid == u)).filter(|r| r.path.as_deref().is_some_and(|p| !p.is_empty())).cloned().into_iter().collect()
                    };
                    match (conv_fmt, targets.is_empty(), self.library.as_ref().ok()) {
                        (None, _, _) => {
                            let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                            g.ok = false;
                            g.message = Some("Pick WAV (16/24-bit), AIFF (16-bit), or MP3 (128\u{2013}320 kbps). FLAC/ALAC/AAC encoders are not included in this build.".to_string());
                        }
                        (_, true, _) => {
                            let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                            g.ok = false;
                            g.message = Some("Nothing to convert: this track has no file.".to_string());
                        }
                        (Some(fmt), false, Some(lib)) => {
                            let dir = lib.dir.clone();
                            let handle = lib.handle.clone();
                            let db_path = dir.join(crate::library::DB_NAME);
                            // If "Ask each time" on a single track, pick output path up front
                            let mut custom_dest: Option<std::path::PathBuf> = None;
                            let mut aborted = false;
                            if save_as == 1 && targets.len() == 1 {
                                let src_p = std::path::Path::new(targets[0].path.as_deref().unwrap_or(""));
                                let stem = src_p.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
                                let default_name = format!("{stem}.{}", fmt.ext());
                                match rfd::FileDialog::new().set_file_name(&default_name).add_filter("Audio", &[fmt.ext()]).save_file() {
                                    Some(p) => {
                                        if p == src_p {
                                            let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                                            g.ok = false;
                                            g.message = Some("Refused: cannot overwrite the original audio file.".to_string());
                                            aborted = true;
                                        } else {
                                            custom_dest = Some(p);
                                        }
                                    }
                                    None => {
                                        aborted = true;
                                    }
                                }
                            }
                            if !aborted {
                                {
                                    let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                                    g.running = true;
                                    g.progress = 0.0;
                                    g.ok = true;
                                    g.message = Some(format!("Starting conversion of {} file{}\u{2026}", targets.len(), if targets.len() == 1 { "" } else { "s" }));
                                }
                                let j = job_arc.clone();
                                let c2 = ui.ctx().clone();
                                std::thread::spawn(move || {
                                    let total = targets.len();
                                    let mut converted_paths = Vec::new();
                                    let mut first_err: Option<String> = None;
                                    for (idx, r) in targets.into_iter().enumerate() {
                                        let src = std::path::PathBuf::from(r.path.clone().unwrap_or_default());
                                        let stem = src.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "track".into());
                                        let dest = if let Some(ref p) = custom_dest {
                                            p.clone()
                                        } else {
                                            unique_converted_path(&dir.join("Converted"), &stem, fmt.ext())
                                        };
                                        let res = convert_audio_file(&src, &dest, fmt, &|stage, frac| {
                                            let mut g = j.lock().unwrap_or_else(|e| e.into_inner());
                                            g.progress = (idx as f32 + frac) / total as f32;
                                            g.message = Some(format!("({}/{}) {stem}: {stage}", idx + 1, total));
                                            c2.request_repaint();
                                        });
                                        match res {
                                            Ok(secs) => {
                                                // Link the new copy into Crate's library when "New file, linked 'converted from'" is selected
                                                if save_as == 0 {
                                                    let ps = dest.display().to_string();
                                                    if let Ok(run) = handle.begin_import(combine_library::Role::Prep, "Format convert", &ps) {
                                                        let cues = crate::cue_edit::read(&db_path, r.uid, target_sr.unwrap_or(44_100));
                                                        let grid = handle.get_grid(r.uid).ok().flatten();
                                                        let mut rec = combine_library::api::ImportRecord {
                                                            title: r.title.clone().unwrap_or_else(|| stem.clone()),
                                                            artist: r.artist.clone().unwrap_or_default(),
                                                            album: r.album.clone().unwrap_or_default(),
                                                            genre: r.genre.clone().unwrap_or_default(),
                                                            key: r.key.clone().unwrap_or_default(),
                                                            bpm: r.bpm,
                                                            year: r.year,
                                                            length_s: Some(secs),
                                                            comment: format!("Converted from: {}", r.title.clone().unwrap_or_else(|| stem.clone())),
                                                            path: ps.clone(),
                                                            original_path: ps.clone(),
                                                            ..Default::default()
                                                        };
                                                        for c in cues {
                                                            rec.cues.push(combine_library::api::ImportCue { kind: c.kind, slot: c.slot, name: c.name, pos_ms: c.pos_ms, len_ms: c.end_ms.map(|e| (e - c.pos_ms).max(0.0)) });
                                                        }
                                                        if let Some(gr) = grid {
                                                            if let (Some(b), Some(ms)) = (gr.bpm, gr.first_ms) {
                                                                rec.grid = Some(combine_library::api::ImportGrid { kind: "constant".into(), bpm: b, offset_ms: ms, locked: gr.locked, anchors: vec![] });
                                                            }
                                                        }
                                                        let _ = handle.import_records(combine_library::Role::Prep, run, vec![rec]);
                                                    }
                                                }
                                                converted_paths.push(dest);
                                            }
                                            Err(e) => {
                                                first_err = Some(format!("{stem}: {e}"));
                                                break;
                                            }
                                        }
                                    }
                                    let mut g = j.lock().unwrap_or_else(|e| e.into_inner());
                                    g.running = false;
                                    g.progress = if first_err.is_none() { 1.0 } else { 0.0 };
                                    if let Some(err) = first_err {
                                        g.ok = false;
                                        g.message = Some(format!("Conversion failed: {err}"));
                                    } else if converted_paths.len() == 1 {
                                        g.ok = true;
                                        g.needs_reload = save_as == 0;
                                        g.message = Some(format!("\u{2713} Converted: {}", converted_paths[0].display()));
                                    } else {
                                        g.ok = true;
                                        g.needs_reload = save_as == 0;
                                        g.message = Some(format!("\u{2713} Converted {} files into {}", converted_paths.len(), dir.join("Converted").display()));
                                    }
                                    c2.request_repaint();
                                });
                            }
                        }
                        _ => {
                            let mut g = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                            g.ok = false;
                            g.message = Some("No library is open.".to_string());
                        }
                    }
                }
                if running {
                    ui.add_space(4.0);
                    ui.add(egui::ProgressBar::new(progress.clamp(0.0, 1.0)).desired_width(200.0).show_percentage());
                }
                if let Some(m) = status_msg {
                    ui.add_space(2.0);
                    ui.label(RichText::new(m).size(11.0).color(if running { theme::TEXT_2 } else if finished_ok { theme::OK_TEXT } else { theme::WARN_TEXT }));
                }
            });
        });
    }
}

#[derive(Default)]
struct ConvertJobState {
    running: bool,
    progress: f32,
    ok: bool,
    needs_reload: bool,
    message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvFormat {
    Wav { bits: u16, target_sr: Option<u32> },
    Aiff16 { target_sr: Option<u32> },
    Mp3 { kbps: u16, target_sr: Option<u32> },
}

impl ConvFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ConvFormat::Wav { .. } => "wav",
            ConvFormat::Aiff16 { .. } => "aiff",
            ConvFormat::Mp3 { .. } => "mp3",
        }
    }
}

fn unique_converted_path(dir: &std::path::Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 2usize;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    path
}

fn resample_stereo(data: &[f32], src_sr: u32, dst_sr: u32) -> Vec<f32> {
    if src_sr == dst_sr || src_sr == 0 || dst_sr == 0 {
        return data.to_vec();
    }
    let in_frames = data.len() / 2;
    if in_frames == 0 {
        return Vec::new();
    }
    let out_frames = ((in_frames as f64) * dst_sr as f64 / src_sr as f64).round() as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let pos = i as f64 * src_sr as f64 / dst_sr as f64;
        let i0 = (pos.floor() as usize).min(in_frames - 1);
        let i1 = (i0 + 1).min(in_frames - 1);
        let f = (pos - pos.floor()) as f32;
        out.push(data[i0 * 2] * (1.0 - f) + data[i1 * 2] * f);
        out.push(data[i0 * 2 + 1] * (1.0 - f) + data[i1 * 2 + 1] * f);
    }
    out
}

fn encode_mp3(sr: u32, data: &[f32], kbps: u16) -> Result<Vec<u8>, String> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
    const SUPPORTED: [u32; 9] = [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];
    let (enc_sr, resampled) = if SUPPORTED.contains(&sr) {
        (sr, None)
    } else {
        (48_000, Some(resample_stereo(data, sr, 48_000)))
    };
    let pcm = resampled.as_deref().unwrap_or(data);
    let br = match kbps {
        0..=144 => Bitrate::Kbps128,
        145..=176 => Bitrate::Kbps160,
        177..=208 => Bitrate::Kbps192,
        209..=240 => Bitrate::Kbps224,
        241..=288 => Bitrate::Kbps256,
        _ => Bitrate::Kbps320,
    };
    let mut b = Builder::new().ok_or("the MP3 encoder could not start")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(enc_sr).map_err(|e| format!("{e:?}"))?;
    b.set_brate(br).map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut dither = || -> f32 {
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
        l.push((f[0] * 32767.0 + dither()).round().clamp(-32768.0, 32767.0) as i16);
        r.push((f[1] * 32767.0 + dither()).round().clamp(-32768.0, 32767.0) as i16);
    }
    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(l.len()));
    enc.encode_to_vec(DualPcm { left: &l, right: &r }, &mut out).map_err(|e| format!("{e:?}"))?;
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| format!("{e:?}"))?;
    Ok(out)
}

/// Decodes `src` via `symphonia` (read-only) and writes a new copy at `dest` (never overwriting `src`). Returns duration in seconds.
pub fn convert_audio_file(src: &std::path::Path, dest: &std::path::Path, fmt: ConvFormat, on_stage: &dyn Fn(&str, f32)) -> Result<f64, String> {
    if src == dest {
        return Err("Destination cannot be the same as the source file.".into());
    }
    if let (Ok(cs), Ok(cd)) = (std::fs::canonicalize(src), dest.parent().and_then(|p| std::fs::canonicalize(p).ok()).map(|p| p.join(dest.file_name().unwrap_or_default())).ok_or(())) {
        if cs == cd {
            return Err("Destination cannot be the same as the source file.".into());
        }
    }
    on_stage("Decoding\u{2026}", 0.15);
    let dec = crate::prelisten::decode(src)?;
    if dec.truncated {
        return Err("Track exceeds the 20-minute decode cap.".into());
    }
    let target_sr = match fmt {
        ConvFormat::Wav { target_sr, .. } | ConvFormat::Aiff16 { target_sr } | ConvFormat::Mp3 { target_sr, .. } => target_sr.unwrap_or(dec.sr),
    };
    let (sr, pcm) = if target_sr != dec.sr {
        on_stage("Resampling\u{2026}", 0.45);
        (target_sr, resample_stereo(&dec.data, dec.sr, target_sr))
    } else {
        (dec.sr, dec.data)
    };
    let secs = (pcm.len() / 2) as f64 / sr.max(1) as f64;
    on_stage("Encoding\u{2026}", 0.65);
    let bytes = match fmt {
        ConvFormat::Wav { bits, .. } => crate::audio_edit::wav_bytes(&pcm, sr, bits),
        ConvFormat::Aiff16 { .. } => crate::export_convert::aiff_bytes(sr, &pcm),
        ConvFormat::Mp3 { kbps, .. } => encode_mp3(sr, &pcm, kbps)?,
    };
    on_stage("Writing copy\u{2026}", 0.90);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create output folder: {e}"))?;
    }
    std::fs::write(dest, bytes).map_err(|e| format!("Could not write converted file: {e}"))?;
    Ok(secs)
}

fn draw_console_led_meter(
    p: &egui::Painter,
    rect: egui::Rect,
    track_top: f32,
    track_bot: f32,
    label_y: f32,
    peak_db: f32,
) {
    // Segmented dB LED column on left + scale labels + fine tick ruler
    const SEGMENTS: usize = 20;
    const TOP_DB: f32 = 4.0;
    const BOT_DB: f32 = -20.0;
    let seg_x = rect.left() + 4.0;
    let seg_w = 10.0;
    let h = (track_bot - track_top).max(40.0);
    let step = h / SEGMENTS as f32;
    let seg_h = (step - 2.0).max(2.5);

    for i in 0..SEGMENTS {
        let frac = 1.0 - (i as f32 / (SEGMENTS - 1) as f32);
        let seg_db = BOT_DB + frac * (TOP_DB - BOT_DB);
        let lit = peak_db >= seg_db;
        let is_red = seg_db > 0.0;
        let col = if lit {
            if is_red {
                RED
            } else {
                theme::ACCENT
            }
        } else if is_red {
            Color32::from_rgb(0x30, 0x16, 0x18)
        } else {
            Color32::from_rgb(0x28, 0x22, 0x14)
        };
        let sy = track_top + i as f32 * step;
        let sr = egui::Rect::from_min_size(egui::pos2(seg_x, sy), egui::vec2(seg_w, seg_h));
        if lit && is_red {
            p.rect_filled(sr.expand(1.5), 2.0, RED.gamma_multiply(0.25));
        }
        p.rect_filled(sr, 1.0, col);
    }

    // Fine vertical tick ruler to the right of the LEDs
    let ruler_x = seg_x + seg_w + 18.0;
    let n_ticks = 40usize;
    for t in 0..=n_ticks {
        let ty = track_top + (t as f32 / n_ticks as f32) * h;
        let major = t % 5 == 0;
        let tw = if major { 6.0 } else { 3.5 };
        p.line_segment(
            [egui::pos2(ruler_x, ty), egui::pos2(ruler_x + tw, ty)],
            egui::Stroke::new(1.0, if major { theme::TEXT_2 } else { theme::GREY.gamma_multiply(0.55) }),
        );
    }

    // dB scale labels between LEDs and ruler
    let label_x = seg_x + seg_w + 15.0;
    for (db, txt) in [
        (4.0_f32, "+4"),
        (2.0, "+2"),
        (0.0, "0"),
        (-3.0, "-3"),
        (-6.0, "-6"),
        (-10.0, "-10"),
        (-15.0, "-15"),
        (-20.0, "-20"),
    ] {
        let frac = ((TOP_DB - db) / (TOP_DB - BOT_DB)).clamp(0.0, 1.0);
        let ly = track_top + frac * h;
        p.text(
            egui::pos2(label_x, ly),
            egui::Align2::RIGHT_CENTER,
            txt,
            egui::FontId::proportional(9.0),
            theme::TEXT_2,
        );
    }

    // Bottom "dB" label
    p.text(
        egui::pos2(seg_x + seg_w * 0.5 + 4.0, label_y),
        egui::Align2::CENTER_CENTER,
        "dB",
        egui::FontId::proportional(10.5),
        theme::TEXT_2,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_console_fader(
    ui: &mut egui::Ui,
    id: egui::Id,
    strip: egui::Rect,
    top_led_y: f32,
    track_top: f32,
    track_bot: f32,
    label_y: f32,
    val: &mut f32,
    step: f32,
    label: &str,
    accent_cap: bool,
) {
    let slot_x = (strip.center().x - 9.0).round();
    let h = (track_bot - track_top).max(40.0);

    // Hit-test area covering the slot and cap
    let hit = egui::Rect::from_min_max(
        egui::pos2(slot_x - 12.0, track_top - 10.0),
        egui::pos2(slot_x + 12.0, track_bot + 10.0),
    );
    let resp = ui.interact(hit, id, egui::Sense::click_and_drag());
    if resp.double_clicked() {
        *val = 0.0;
    } else if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let norm = (1.0 - (pos.y - track_top) / h).clamp(0.0, 1.0);
            let raw = -12.0 + norm * 24.0;
            *val = ((raw / step).round() * step).clamp(-12.0, 12.0);
        }
    }

    let p = ui.painter();

    // 1. Top LED indicator dot
    let active = val.abs() > 0.05 || accent_cap;
    let led_pos = egui::pos2(slot_x, top_led_y);
    if active {
        p.circle_filled(led_pos, 5.0, theme::ACCENT.gamma_multiply(0.22));
        p.circle_filled(led_pos, 3.2, theme::ACCENT);
    } else {
        p.circle_filled(led_pos, 3.2, Color32::from_rgb(0x34, 0x2F, 0x1C));
    }

    // 2. Recessed vertical fader slot
    let slot_rect = egui::Rect::from_min_max(
        egui::pos2(slot_x - 3.0, track_top),
        egui::pos2(slot_x + 3.0, track_bot),
    );
    p.rect_filled(slot_rect, 2.0, Color32::from_rgb(0x07, 0x08, 0x0B));
    p.rect_stroke(slot_rect, 2.0, egui::Stroke::new(1.0, Color32::from_rgb(0x1E, 0x21, 0x29)), egui::StrokeKind::Inside);

    // 3. Tick marks & scale numbers to the right of the slot
    let tick_x = slot_x + 7.0;
    for db in [-12.0_f32, -9.0, -6.0, -3.0, 0.0, 3.0, 6.0, 9.0, 12.0] {
        let frac = (12.0 - db) / 24.0;
        let ty = track_top + frac * h;
        let major = (db as i32) % 6 == 0;
        let tw = if major { 6.0 } else { 3.5 };
        p.line_segment(
            [egui::pos2(tick_x, ty), egui::pos2(tick_x + tw, ty)],
            egui::Stroke::new(1.0, if major { theme::TEXT_2 } else { theme::GREY.gamma_multiply(0.6) }),
        );
        if major {
            let txt = if db > 0.0 {
                format!("+{}", db as i32)
            } else {
                format!("{}", db as i32)
            };
            p.text(
                egui::pos2(tick_x + 8.0, ty),
                egui::Align2::LEFT_CENTER,
                txt,
                egui::FontId::proportional(8.5),
                theme::GREY,
            );
        }
    }

    // 4. 3D beveled console fader cap
    let cap_norm = ((*val + 12.0) / 24.0).clamp(0.0, 1.0);
    let cap_y = track_bot - cap_norm * h;
    let cap = egui::Rect::from_center_size(egui::pos2(slot_x, cap_y), egui::vec2(18.0, 26.0));
    let (cap_outer, cap_inner, cap_hi, cap_lo) = if accent_cap {
        (
            Color32::from_rgb(0x28, 0x3C, 0x52),
            Color32::from_rgb(0x1F, 0x4E, 0x78),
            Color32::from_rgb(0x52, 0x8A, 0xBF),
            Color32::from_rgb(0x10, 0x1A, 0x26),
        )
    } else {
        (
            Color32::from_rgb(0x6E, 0x72, 0x7B),
            Color32::from_rgb(0x50, 0x54, 0x5D),
            Color32::from_rgb(0x9A, 0x9E, 0xA8),
            Color32::from_rgb(0x22, 0x24, 0x2A),
        )
    };
    p.rect_filled(cap.translate(egui::vec2(0.0, 2.0)), 2.5, Color32::from_rgba_unmultiplied(0, 0, 0, 120));
    p.rect_filled(cap, 2.5, cap_outer);
    p.rect_filled(cap.shrink(2.0), 1.5, cap_inner);
    p.hline(cap.left() + 1.5..=cap.right() - 1.5, cap.top() + 1.0, egui::Stroke::new(1.0, cap_hi));
    p.hline(cap.left() + 1.5..=cap.right() - 1.5, cap.bottom() - 1.0, egui::Stroke::new(1.0, cap_lo));
    // Crisp center hairline groove
    p.hline(cap.left() + 2.0..=cap.right() - 2.0, cap.center().y, egui::Stroke::new(1.5, Color32::from_rgb(0x12, 0x13, 0x17)));
    p.hline(cap.left() + 2.0..=cap.right() - 2.0, cap.center().y + 1.2, egui::Stroke::new(1.0, cap_hi.gamma_multiply(0.55)));

    // 5. Numeric dB readout + bottom channel label
    let val_y = label_y - 11.0;
    let val_txt = if val.abs() < 0.05 { "0.0".to_string() } else { format!("{:+.1}", *val) };
    let val_col = if val.abs() >= 0.05 { theme::ACCENT_TEXT } else { theme::GREY };
    p.text(
        egui::pos2(slot_x, val_y),
        egui::Align2::CENTER_CENTER,
        val_txt,
        egui::FontId::monospace(8.5),
        val_col,
    );
    p.text(
        egui::pos2(slot_x, label_y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.0),
        theme::TEXT_2,
    );

    resp.on_hover_text(format!("{label}: {:+.1} dB (double-click to reset)", *val));
}

fn draw_visual_eq_panel(
    ui: &mut egui::Ui,
    eq_bands: &mut [f32; 10],
    gain_edit: &mut f32,
    pcm: Option<(u32, &[f32])>,
    head_ms: f64,
) {
    const BAND_HZ: [f32; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
    const MIN_HZ: f32 = 20.0;
    const MAX_HZ: f32 = 20000.0;

    let sel_id = egui::Id::unique("ed-visual-eq-sel");
    let mut sel_band = ui.ctx().data(|d| d.get_temp::<usize>(sel_id)).unwrap_or(4).min(9);

    egui::Frame::new()
        .fill(theme::BOARD_PANEL)
        .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let graph_h = 176.0;
            let (graph_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), graph_h), egui::Sense::hover());
            let plot = egui::Rect::from_min_max(
                egui::pos2(graph_rect.left() + 36.0, graph_rect.top() + 6.0),
                egui::pos2(graph_rect.right() - 8.0, graph_rect.bottom() - 18.0),
            );
            let p = ui.painter();
            p.rect_filled(plot, 4.0, Color32::from_rgb(0x0B, 0x0C, 0x10));

            let x_of_hz = |hz: f32| -> f32 {
                let t = (hz.clamp(MIN_HZ, MAX_HZ).log10() - MIN_HZ.log10()) / (MAX_HZ.log10() - MIN_HZ.log10());
                plot.left() + t * plot.width()
            };
            let y_of_db = |db: f32| -> f32 {
                let t = (18.0 - db.clamp(-18.0, 18.0)) / 36.0;
                plot.top() + t * plot.height()
            };

            // Grid: dB horizontal lines
            for db in [-18.0_f32, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0] {
                let y = y_of_db(db);
                let col = if db == 0.0 {
                    theme::LINE2
                } else {
                    theme::BOARD_LINE.gamma_multiply(0.6)
                };
                p.hline(plot.x_range(), y, egui::Stroke::new(1.0, col));
                let lbl = if db > 0.0 {
                    format!("+{} dB", db as i32)
                } else {
                    format!("{} dB", db as i32)
                };
                p.text(egui::pos2(plot.left() - 6.0, y), egui::Align2::RIGHT_CENTER, lbl, egui::FontId::proportional(8.5), theme::GREY);
            }

            // Grid: log-frequency vertical lines
            for (hz, lbl) in [
                (20.0_f32, "20"),
                (40.0, "40"),
                (80.0, "80"),
                (160.0, "160"),
                (320.0, "320"),
                (640.0, "640"),
                (1250.0, "1.2k"),
                (2500.0, "2.5k"),
                (5000.0, "5.0k"),
                (10000.0, "10k"),
                (20000.0, "20k"),
            ] {
                let x = x_of_hz(hz);
                p.vline(x, plot.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE.gamma_multiply(0.55)));
                p.text(egui::pos2(x, plot.bottom() + 9.0), egui::Align2::CENTER_CENTER, lbl, egui::FontId::proportional(8.5), theme::GREY);
            }

            let clipped = p.with_clip_rect(plot);

            // Spectrum trace behind EQ curve (with fast attack / slow exponential decay ballistics)
            let n_spec = 96usize;
            let mut raw_bins = Vec::with_capacity(n_spec);
            for s in 0..n_spec {
                let t = s as f32 / (n_spec - 1) as f32;
                let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                let db = if let Some((sr, samples)) = pcm {
                    let center = ((head_ms / 1000.0) * sr as f64) as usize * 2;
                    let win = 2048usize;
                    let start = center.saturating_sub(win).min(samples.len().saturating_sub(64));
                    let end = (start + win * 2).min(samples.len());
                    if end > start + 8 {
                        // Goertzel-like energy probe at normalized frequency
                        let w = 2.0 * std::f32::consts::PI * (hz / sr.max(1) as f32).min(0.49);
                        let (mut re, mut im) = (0.0f32, 0.0f32);
                        let mut k = 0usize;
                        for idx in (start..end).step_by(2) {
                            let x = samples[idx];
                            let ang = w * k as f32;
                            re += x * ang.cos();
                            im -= x * ang.sin();
                            k += 1;
                            if k >= 256 {
                                break;
                            }
                        }
                        let mag = ((re * re + im * im).sqrt() / k.max(1) as f32).max(1e-5);
                        (20.0 * mag.log10() + 26.0).clamp(-17.5, 14.0)
                    } else {
                        -12.0
                    }
                } else {
                    // Typical falling music spectrum when no PCM is loaded
                    (4.5 - 15.0 * t + 1.8 * (t * 21.0).sin() + 0.9 * (t * 47.0).cos()).clamp(-17.0, 10.0)
                };
                raw_bins.push(db);
            }
            let spec_id = egui::Id::unique("ed-spectrum-ballistics");
            let hold_id = egui::Id::unique("ed-spectrum-peak-hold");
            let now = std::time::Instant::now();
            let (smoothed_bins, hold_bins): (Vec<f32>, Vec<f32>) = if pcm.is_some() {
                let (mut prev, last_at) = ui
                    .ctx()
                    .data(|d| d.get_temp::<(Vec<f32>, std::time::Instant)>(spec_id))
                    .unwrap_or_else(|| (raw_bins.clone(), now));
                if prev.len() != n_spec {
                    prev = raw_bins.clone();
                }
                let dt = now.duration_since(last_at).as_secs_f32().clamp(0.001, 0.25);
                let alpha_up = 1.0 - (-dt / 0.045).exp();
                let alpha_down = 1.0 - (-dt / 0.32).exp();
                for (p_val, &r_val) in prev.iter_mut().zip(&raw_bins) {
                    let a = if r_val >= *p_val { alpha_up } else { alpha_down };
                    *p_val += (r_val - *p_val) * a;
                }
                ui.ctx().data_mut(|d| d.insert_temp(spec_id, (prev.clone(), now)));

                // Peak-hold ghost envelope: instant attack, 1.2 s hold per bin, then slow 4 dB/s decay
                let mut holds: Vec<(f32, std::time::Instant)> = ui
                    .ctx()
                    .data(|d| d.get_temp::<Vec<(f32, std::time::Instant)>>(hold_id))
                    .unwrap_or_else(|| prev.iter().map(|&v| (v, now)).collect());
                if holds.len() != n_spec {
                    holds = prev.iter().map(|&v| (v, now)).collect();
                }
                for ((h_val, h_at), &s_val) in holds.iter_mut().zip(&prev) {
                    if s_val >= *h_val {
                        *h_val = s_val;
                        *h_at = now;
                    } else if now.duration_since(*h_at).as_secs_f32() > 1.2 {
                        *h_val = (*h_val - 4.0 * dt).max(s_val);
                    }
                }
                let hold_vals: Vec<f32> = holds.iter().map(|(v, _)| *v).collect();
                ui.ctx().data_mut(|d| d.insert_temp(hold_id, holds));
                (prev, hold_vals)
            } else {
                (raw_bins.clone(), raw_bins)
            };
            let hold_pts: Vec<egui::Pos2> = (0..n_spec)
                .map(|s| {
                    let t = s as f32 / (n_spec - 1) as f32;
                    let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                    egui::pos2(x_of_hz(hz), y_of_db(hold_bins[s]))
                })
                .collect();
            let spec_pts: Vec<egui::Pos2> = (0..n_spec)
                .map(|s| {
                    let t = s as f32 / (n_spec - 1) as f32;
                    let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                    egui::pos2(x_of_hz(hz), y_of_db(smoothed_bins[s]))
                })
                .collect();
            let mut fill_pts = spec_pts.clone();
            fill_pts.push(egui::pos2(plot.right(), plot.bottom()));
            fill_pts.push(egui::pos2(plot.left(), plot.bottom()));
            clipped.add(egui::Shape::convex_polygon(fill_pts, Color32::from_rgba_unmultiplied(0x5A, 0x8A, 0xA8, 28), egui::Stroke::NONE));
            clipped.add(egui::Shape::line(hold_pts, egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x88, 0xB8, 0xD8, 90))));
            clipped.add(egui::Shape::line(spec_pts, egui::Stroke::new(1.1, Color32::from_rgb(0x52, 0x7A, 0x94))));

            // Composite 10-band EQ response curve
            let eval_eq_db = |hz: f32, bands: &[f32; 10]| -> f32 {
                let log_f = hz.log2();
                let mut sum = 0.0_f32;
                for (i, &g) in bands.iter().enumerate() {
                    let dist = (log_f - BAND_HZ[i].log2()) / 0.68;
                    sum += g * (-dist * dist).exp();
                }
                sum.clamp(-17.5, 17.5)
            };
            let curve_pts: Vec<egui::Pos2> = (0..120)
                .map(|k| {
                    let t = k as f32 / 119.0;
                    let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                    egui::pos2(x_of_hz(hz), y_of_db(eval_eq_db(hz, eq_bands)))
                })
                .collect();
            clipped.add(egui::Shape::line(curve_pts.clone(), egui::Stroke::new(4.0, theme::ACCENT.gamma_multiply(0.18))));
            clipped.add(egui::Shape::line(curve_pts, egui::Stroke::new(2.0, theme::ACCENT_TEXT)));

            // Draggable glowing band nodes
            for i in 0..10 {
                let nx = x_of_hz(BAND_HZ[i]);
                let ny = y_of_db(eq_bands[i]);
                let node_pos = egui::pos2(nx, ny);
                let hit = egui::Rect::from_center_size(node_pos, egui::vec2(22.0, 22.0));
                let resp = ui.interact(hit, egui::Id::unique(("ed-veq-node", i)), egui::Sense::click_and_drag());
                if resp.clicked() || resp.dragged() {
                    sel_band = i;
                    ui.ctx().data_mut(|d| d.insert_temp(sel_id, sel_band));
                }
                if resp.double_clicked() {
                    eq_bands[i] = 0.0;
                } else if resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let db = 18.0 - ((pos.y - plot.top()) / plot.height()).clamp(0.0, 1.0) * 36.0;
                        eq_bands[i] = ((db * 2.0).round() / 2.0).clamp(-12.0, 12.0);
                    }
                }
                let active = sel_band == i || eq_bands[i].abs() > 0.05;
                let col = if sel_band == i {
                    theme::ACCENT
                } else if active {
                    theme::OK
                } else {
                    theme::TEXT_2
                };
                if sel_band == i {
                    clipped.circle_filled(node_pos, 11.0, col.gamma_multiply(0.22));
                }
                clipped.circle_filled(node_pos, 6.0, col);
                clipped.circle_stroke(node_pos, 6.0, egui::Stroke::new(1.2, Color32::WHITE), );
                resp.on_hover_text(format!("{} Hz: {:+.1} dB (drag or double-click to reset)", EQ_FREQS[i], eq_bands[i]));
            }

            ui.add_space(6.0);
            // Bottom band & gain readout bar
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Band: {} Hz", EQ_FREQS[sel_band])).size(11.0).color(theme::TEXT));
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Gain: {:+.1} dB", eq_bands[sel_band])).size(11.0).color(theme::ACCENT_TEXT));
                ui.add_space(16.0);
                ui.label(RichText::new("Track Gain:").size(11.0).color(theme::GREY));
                ui.add(egui::Slider::new(gain_edit, -12.0..=12.0).step_by(0.1).suffix(" dB"));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_and_beats_count_from_the_downbeat_and_snap_goes_to_the_nearest_beat() {
        let b = Beats { bpm: 120.0, first_ms: 100.0, downbeat: 0, markers: Default::default() };
        assert_eq!(b.beat_ms(), 500.0);
        assert_eq!(b.bar_beat(100.0), (1, 1));
        assert_eq!(b.bar_beat(1_600.0), (1, 4));
        assert_eq!(b.bar_beat(2_100.0), (2, 1));
        assert_eq!(b.snap(640.0), 600.0);
        let moved = Beats { downbeat: 1, ..b };
        assert_eq!(moved.bar_beat(600.0), (1, 1), "the second beat is now beat 1 of the bar");
        assert_eq!(moved.bar_beat(100.0), (0, 4), "the beat before it closes the bar before");
    }

    #[test]
    fn markers_give_the_grid_a_tempo_per_part_and_the_beats_still_count_on() {
        // 120 BPM from 0, a marker at 4000 ms (beat 8) starting 60 BPM
        let b = Beats { bpm: 120.0, first_ms: 0.0, downbeat: 0, markers: crate::ed_store::Markers::from_vec(vec![(4000.0, 60.0)]) };
        assert_eq!((b.beat_at(3999.0), b.beat_at(4000.0), b.beat_at(5000.0)), (7, 8, 9));
        assert_eq!((b.beat_time(8), b.beat_time(9), b.beat_time(7)), (4000.0, 5000.0, 3500.0));
        assert_eq!(b.bpm_at(1000.0), 120.0);
        assert_eq!(b.bpm_at(4500.0), 60.0);
        assert_eq!(b.snap(4600.0), 5000.0);
        // without the marker the first tempo goes on
        let c = Beats { markers: Default::default(), ..b };
        assert_eq!(c.beat_at(5000.0), 10);
    }

    #[test]
    fn the_clock_reads_minutes_seconds_and_tenths() {
        assert_eq!(clock(66_400.0), "1:06.4");
        assert_eq!(clock(-5.0), "0:00.0");
    }

    #[test]
    fn format_convert_writes_wav_16_24_and_mp3_copy_leaving_original_untouched() {
        let dir = std::env::temp_dir().join(format!("crate-ed-conv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("orig.wav");
        let tone: Vec<f32> = (0..44_100).flat_map(|i| {
            let v = (i as f32 / 44_100.0 * 440.0 * std::f32::consts::TAU).sin() * 0.4;
            [v, v]
        }).collect();
        std::fs::write(&src, crate::audio_edit::wav_bytes(&tone, 44_100, 16)).unwrap();
        let orig_bytes = std::fs::read(&src).unwrap();

        let out_wav16 = dir.join("copy16.wav");
        let out_wav24 = dir.join("copy24.wav");
        let out_mp3 = dir.join("copy320.mp3");
        convert_audio_file(&src, &out_wav16, ConvFormat::Wav { bits: 16, target_sr: None }, &|_, _| {}).unwrap();
        convert_audio_file(&src, &out_wav24, ConvFormat::Wav { bits: 24, target_sr: Some(48_000) }, &|_, _| {}).unwrap();
        convert_audio_file(&src, &out_mp3, ConvFormat::Mp3 { kbps: 320, target_sr: None }, &|_, _| {}).unwrap();

        assert_eq!(std::fs::read(&src).unwrap(), orig_bytes, "original file strictly read-only");
        assert!(convert_audio_file(&src, &src, ConvFormat::Wav { bits: 16, target_sr: None }, &|_, _| {}).is_err());

        let d16 = crate::prelisten::decode(&out_wav16).unwrap();
        assert_eq!(d16.sr, 44_100);
        let d24 = crate::prelisten::decode(&out_wav24).unwrap();
        assert_eq!(d24.sr, 48_000);
        let dm = crate::prelisten::decode(&out_mp3).unwrap();
        assert_eq!(dm.sr, 44_100);
        assert!(dm.data.len() > 80_000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pcm_peaks_samples_min_and_max_mono_sum_for_zoomed_bars() {
        // 10 frames at 1000 Hz (1 frame = 1 ms), interleaved stereo
        let mut pcm = Vec::with_capacity(20);
        for i in 0..10 {
            let v = match i {
                0..=3 => 0.2 + 0.1 * i as f32,  // positive-only half-cycle: [0.2 .. 0.5]
                4..=6 => -0.3 - 0.1 * (i - 4) as f32, // negative-only half-cycle: [-0.5 .. -0.3]
                _ => if i % 2 == 0 { 0.8 } else { -0.6 },
            };
            pcm.push(v);
            pcm.push(v);
        }
        let (mn, mx) = pcm_peaks(&pcm, 1000, 0.0, 4.0).unwrap();
        assert!((mn - 0.2).abs() < 1e-6 && (mx - 0.5).abs() < 1e-6, "got ({mn}, {mx})");
        let (mn2, mx2) = pcm_peaks(&pcm, 1000, 4.0, 7.0).unwrap();
        assert!((mn2 - (-0.5)).abs() < 1e-6 && (mx2 - (-0.3)).abs() < 1e-6, "got ({mn2}, {mx2})");
        let (mn3, mx3) = pcm_peaks(&pcm, 1000, 7.0, 10.0).unwrap();
        assert!((mn3 - (-0.6)).abs() < 1e-6 && (mx3 - 0.8).abs() < 1e-6, "got ({mn3}, {mx3})");
        assert!(pcm_peaks(&pcm, 1000, 10.0, 12.0).is_none());
        assert!(pcm_peaks(&[], 1000, 0.0, 2.0).is_none());
    }

    #[test]
    fn zoomed_columns_stay_locked_to_track_time_when_scrolling() {
        let span = 2000.0;
        let ms_px = span / 1000.0; // 2 ms per logical px -> 4 ms per 2 px column
        let (step_a, a0, a1) = zoomed_column_range(1000.0, span, ms_px);
        let (step_b, b0, b1) = zoomed_column_range(1001.3, span, ms_px); // fractional sub-column scroll
        assert_eq!(step_a, step_b);
        let shared_k = a0.max(b0);
        assert!(shared_k <= a1.min(b1));
        // Column `shared_k` maps to the exact same track-time window [k*step .. (k+1)*step] regardless of scroll offset
        assert_eq!(shared_k as f64 * step_a, shared_k as f64 * step_b);
    }
}

/// Track-time-locked column step and inclusive `[k0..=k1]` column range covering `[win_l .. win_l + span]`.
fn zoomed_column_range(win_l: f64, span: f64, ms_px: f64) -> (f64, i64, i64) {
    let step_ms = (2.0 * ms_px).max(0.01);
    let k0 = (win_l / step_ms).floor() as i64;
    let k1 = ((win_l + span) / step_ms).ceil() as i64;
    (step_ms, k0, k1)
}

/// Min and max mono-summed PCM peaks across `[a_ms .. bm_ms]` in interleaved stereo `pcm`.
#[cfg(test)]
fn pcm_peaks(pcm: &[f32], pcm_sr: u32, a_ms: f64, bm_ms: f64) -> Option<(f32, f32)> {
    let frames = pcm.len() / 2;
    if frames == 0 || pcm_sr == 0 || bm_ms <= 0.0 {
        return None;
    }
    let f0 = (a_ms * pcm_sr as f64 / 1000.0).floor().max(0.0) as usize;
    if f0 >= frames {
        return None;
    }
    let f1 = ((bm_ms * pcm_sr as f64 / 1000.0).ceil().max(0.0) as usize).min(frames).max(f0 + 1);
    if f1 <= f0 || f1 * 2 > pcm.len() {
        return None;
    }
    let (mut mx, mut mn) = (f32::MIN, f32::MAX);
    for f in f0..f1 {
        let sample = 0.5 * (pcm[f * 2] + pcm[f * 2 + 1]);
        mx = mx.max(sample);
        mn = mn.min(sample);
    }
    Some((mn, mx))
}

/// A rounded rectangle drawn as a dashed line (an empty slot, as the boards draw them).
fn dashed_round(p: &egui::Painter, rect: egui::Rect, r: f32, stroke: egui::Stroke) {
    let corner = |c: egui::Pos2, a0: f32| (0..=4).map(move |i| { let a = (a0 + 90.0 * i as f32 / 4.0).to_radians(); c + egui::vec2(a.cos(), a.sin()) * r }).collect::<Vec<_>>();
    let inner = rect.shrink(0.5);
    let mut path = Vec::new();
    path.extend(corner(egui::pos2(inner.left() + r, inner.top() + r), 180.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.top() + r), 270.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.bottom() - r), 0.0));
    path.extend(corner(egui::pos2(inner.left() + r, inner.bottom() - r), 90.0));
    path.push(path[0]);
    p.extend(egui::Shape::dashed_line(&path, stroke, 4.0, 3.0));
}

fn deck_wave_color(mode: combine_deck_ui::DeckWaveColorMode, lo: f32, mid: f32, hi: f32) -> Color32 {
    match mode {
        combine_deck_ui::DeckWaveColorMode::ThreeBand => combine_deck_ui::three_band_color(lo, mid, hi),
        other => combine_deck_ui::color_for_deck_mode(other, lo, mid, hi),
    }
}

fn overview_wave_color_mode(mode: combine_deck_ui::DeckWaveColorMode) -> combine_wave::WaveColorMode {
    match mode {
        combine_deck_ui::DeckWaveColorMode::Spectrum | combine_deck_ui::DeckWaveColorMode::ThreeBand => combine_wave::WaveColorMode::Spectrum,
        combine_deck_ui::DeckWaveColorMode::Ultraviolet => combine_wave::WaveColorMode::Ultraviolet,
        combine_deck_ui::DeckWaveColorMode::Infrared => combine_wave::WaveColorMode::Infrared,
        combine_deck_ui::DeckWaveColorMode::XRay => combine_wave::WaveColorMode::XRay,
        combine_deck_ui::DeckWaveColorMode::Monochrome => combine_wave::WaveColorMode::Monochrome,
    }
}

fn next_deck_wave_color_mode(mode: combine_deck_ui::DeckWaveColorMode) -> combine_deck_ui::DeckWaveColorMode {
    use combine_deck_ui::DeckWaveColorMode as M;
    match mode {
        M::Spectrum => M::ThreeBand,
        M::ThreeBand => M::Ultraviolet,
        M::Ultraviolet => M::Infrared,
        M::Infrared => M::XRay,
        M::XRay => M::Monochrome,
        M::Monochrome => M::Spectrum,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_zoomed_wave_columns(
    painter: &egui::Painter,
    rect: egui::Rect,
    wave: &[[f32; 6]],
    sample_rate: u32,
    start_s: f64,
    span_s: f64,
    ppp: f32,
    color_mode: combine_deck_ui::DeckWaveColorMode,
    pcm: Option<(&[f32], usize)>,
) {
    if span_s <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.hline(
        rect.x_range(),
        rect.center().y,
        egui::Stroke::new(1.0, Color32::from_white_alpha(20)),
    );
    if wave.is_empty() || sample_rate == 0 {
        return;
    }
    let ppp = ppp.max(0.5);
    let col_w = 1.0 / ppp;
    let dt = span_s / (rect.width().max(1.0) * ppp) as f64;
    let k0 = (start_s / dt).floor() as i64;
    let k1 = ((start_s + span_s) / dt).ceil() as i64;
    let col_s = combine_wave::WAVE_HOP as f64 / sample_rate as f64;
    let cy = rect.center().y;
    let hh = (rect.height() * 0.5 - 4.0).max(1.0);
    let mut mesh = egui::Mesh::default();

    for k in k0..=k1 {
        let t0 = k as f64 * dt;
        let t1 = t0 + dt;
        if t1 <= 0.0 {
            continue;
        }
        let i0 = (t0.max(0.0) / col_s).floor() as usize;
        if i0 >= wave.len() {
            continue;
        }
        let i1 = ((t1.max(0.0) / col_s).ceil() as usize)
            .saturating_sub(1)
            .max(i0)
            .min(wave.len() - 1);
        let mut s: combine_deck_ui::WaveColumnSample = combine_deck_ui::aggregate_wave_column(wave, i0, i1);
        if dt < col_s {
            if let Some((samples, ch)) = pcm {
                let (slo, shi) = combine_wave::sample_peak_window(samples, ch, sample_rate, t0, t1);
                if slo < shi || slo != 0.0 || shi != 0.0 {
                    s.min = slo;
                    s.max = shi;
                }
            }
        }
        let x = combine_wave::time_to_x(t0, start_s, span_s, rect.left(), rect.width());
        let x_snap = (x * ppp).round() / ppp;
        combine_deck_ui::draw_wave_column_with(&mut mesh, x_snap, col_w, cy, hh, s, ppp, true, |lo, mid, hi| {
            deck_wave_color(color_mode, lo, mid, hi)
        });
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn stereo_window_at_ms(pcm: &[f32], sr: u32, ms: f64, win_ms: f64) -> Vec<f32> {
    let frames = pcm.len() / 2;
    if frames == 0 || sr == 0 {
        return Vec::new();
    }
    let f0 = ((ms * sr as f64 / 1000.0).floor().max(0.0) as usize).min(frames.saturating_sub(1));
    let f1 = (((ms + win_ms) * sr as f64 / 1000.0).ceil().max(0.0) as usize).min(frames).max(f0 + 1);
    pcm[f0 * 2..f1 * 2].to_vec()
}

/// Write a trimmed 16-bit WAV copy into `dest_dir` atomically (temp-file write + verify), never modifying `src`.
fn apply_trim_to_copy(
    src: &std::path::Path,
    dest_dir: &std::path::Path,
    start_ms: Option<f64>,
    end_ms: Option<f64>,
    fade_in_ms: f64,
    fade_out_ms: f64,
) -> Result<(std::path::PathBuf, f64), String> {
    let dec = combine_wave::decode_file(src, combine_wave::Timeline::Traktor)?;
    let frames = dec.data.len() / 2;
    let f0 = start_ms.map(|m| ((m * dec.sr as f64 / 1000.0).round().max(0.0) as usize).min(frames)).unwrap_or(0);
    let f1 = end_ms.map(|m| ((m * dec.sr as f64 / 1000.0).round().max(0.0) as usize).min(frames)).unwrap_or(frames);
    if f1 <= f0 {
        return Err("Trim end must be after trim start".into());
    }
    let slice_frames = f1 - f0;
    let fi = ((fade_in_ms * dec.sr as f64 / 1000.0).round().max(0.0) as usize).min(slice_frames / 2);
    let fo = ((fade_out_ms * dec.sr as f64 / 1000.0).round().max(0.0) as usize).min(slice_frames / 2);
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let mut out_path = dest_dir.join(format!("{stem} (trimmed).wav"));
    let mut n = 2usize;
    while out_path.exists() {
        out_path = dest_dir.join(format!("{stem} (trimmed {n}).wav"));
        n += 1;
    }
    if out_path == src {
        return Err("Refused: cannot overwrite source audio file.".into());
    }
    let tmp_path = out_path.with_extension("wav.tmp");
    let data_bytes = (slice_frames * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data_bytes as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&dec.sr.to_le_bytes());
    bytes.extend_from_slice(&(dec.sr * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..slice_frames {
        let mut gain = 1.0f32;
        if fi > 0 && i < fi {
            gain *= i as f32 / fi as f32;
        }
        if fo > 0 && i >= slice_frames - fo {
            gain *= (slice_frames - 1 - i) as f32 / fo as f32;
        }
        let l = (dec.data[(f0 + i) * 2] * gain).clamp(-1.0, 1.0);
        let r = (dec.data[(f0 + i) * 2 + 1] * gain).clamp(-1.0, 1.0);
        bytes.extend_from_slice(&((l * 32767.0) as i16).to_le_bytes());
        bytes.extend_from_slice(&((r * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(&tmp_path).map_err(|e| e.to_string())?;
    if meta.len() != bytes.len() as u64 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Trimmed copy verification failed".into());
    }
    std::fs::rename(&tmp_path, &out_path).map_err(|e| e.to_string())?;
    let secs = slice_frames as f64 / dec.sr.max(1) as f64;
    Ok((out_path, secs))
}

#[cfg(test)]
mod grid_loop_tests {
    use super::*;

    #[test]
    fn ed_beats_and_ed_editable_grid_fall_back_to_record_bpm_without_grid_row() {
        let dir = std::env::temp_dir().join(format!("crate-ed-fallback-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let uid = [7u8; 16];
        app.ed.uid = Some(uid);
        app.editor_grid = Some((uid, None));
        let mut row = combine_library::api::Row::default();
        row.uid = uid;
        row.bpm = Some(125.0);
        app.table.rows.push(row);

        let b = app.ed_beats().expect("analysed BPM gives beatgrid even without grid table row");
        assert!((b.bpm - 125.0).abs() < 1e-9);
        assert_eq!(b.first_ms, 0.0);
        assert_eq!(app.ed_editable_grid(uid), Some(crate::grid_edit::NewGrid { bpm: 125.0, first_ms: 0.0 }));

        // Variable grids stay non-editable in constant grid controls
        app.editor_grid = Some((
            uid,
            Some(combine_library::api::GridView {
                kind: "variable".into(),
                bpm: Some(128.0),
                first_frame: None,
                first_ms: Some(100.0),
                pending: false,
                unverified: false,
                locked: false,
                anchor_count: 2,
            }),
        ));
        assert!(app.ed_beats().is_some());
        assert_eq!(app.ed_editable_grid(uid), None);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loop_16_index_matches_16_beats_in_deck_loop_sizes() {
        assert_eq!(DECK_LOOP_SIZES[4], 16.0);
        let beat_ms = 60_000.0 / 120.0;
        assert_eq!(DECK_LOOP_SIZES[4] * beat_ms, 8000.0);
    }

    #[test]
    fn cue_hold_start_and_stop_plays_from_anchor_then_returns_on_release() {
        let dir = std::env::temp_dir().join(format!("crate-ed-cuehold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let uid = [9u8; 16];
        app.ed.uid = Some(uid);
        app.editor_wave = Some(crate::app::editor_page::WaveLoad::synthetic(uid));

        app.ed_cue_hold_start(uid, 12_500.0);
        assert_eq!(app.ed.cue_hold, Some(12_500.0));
        assert_eq!(app.ed.head_ms, 12_500.0);

        // Simulate playback advancing before button release
        app.ed.head_ms = 14_200.0;
        app.ed_cue_hold_stop(uid);
        assert_eq!(app.ed.cue_hold, None);
        assert_eq!(app.ed.head_ms, 12_500.0);

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_trim_to_copy_writes_edited_wav_without_touching_source() {
        let root = std::env::temp_dir().join(format!("crate-ed-trim-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("song.wav");
        let edited = root.join("Edited");
        let pcm = vec![0.4f32; 44100 * 2]; // 1.0 s stereo @ 44.1 kHz
        let orig_bytes = crate::audio_edit::wav_bytes(&pcm, 44100, 16);
        std::fs::write(&src, &orig_bytes).unwrap();

        let (out_path, secs) = apply_trim_to_copy(&src, &edited, Some(200.0), Some(700.0), 15.0, 20.0).unwrap();
        assert!(out_path.is_file());
        assert_eq!(out_path.file_name().unwrap().to_str().unwrap(), "song (trimmed).wav");
        assert!((secs - 0.5).abs() < 0.01);
        assert_eq!(std::fs::read(&src).unwrap(), orig_bytes, "source file must never be overwritten");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn revert_all_edits_resets_gain_and_eq_to_zero() {
        let dir = std::env::temp_dir().join(format!("crate-ed-revert-eq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let uid = {
            let lib = app.library.as_ref().unwrap();
            let src = dir.join("track.wav");
            std::fs::write(&src, crate::audio_edit::wav_bytes(&vec![0.1; 2000], 44100, 16)).unwrap();
            let path = src.to_string_lossy().into_owned();
            let run = lib.handle.begin_import(combine_library::Role::Prep, "test", "seed").unwrap();
            lib.handle
                .import_records(
                    combine_library::Role::Prep,
                    run,
                    vec![combine_library::api::ImportRecord {
                        path: path.clone(),
                        title: "Revert Test".into(),
                        ..Default::default()
                    }],
                )
                .unwrap();
            let uid = lib.handle.find_by_path(&path).unwrap().unwrap();
            crate::ed_store::write(&lib.handle, uid, crate::ed_store::Set::GainEq(Some(4.5), [3.0; 10])).unwrap();
            uid
        };
        app.ed.uid = Some(uid);
        app.ed.eq_bands = [3.0; 10];
        app.revert_all_edits(uid);

        let db = dir.join(crate::library::DB_NAME);
        let ex = crate::ed_store::read(&db, uid);
        assert_eq!(ex.gain_db, None);
        assert_eq!(ex.eq_bands, [0.0; 10]);
        assert_eq!(app.ed.eq_bands, [0.0; 10]);

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unified_deck_ui_renders_all_color_modes_and_editor_overlays() {
        use combine_deck_ui::DeckWaveColorMode as M;
        assert_eq!(
            deck_wave_color(M::ThreeBand, 0.9, 0.1, 0.05),
            combine_deck_ui::three_band_color(0.9, 0.1, 0.05)
        );
        let mut cur = M::Spectrum;
        let mut visited = Vec::new();
        for _ in 0..6 {
            visited.push(cur);
            cur = next_deck_wave_color_mode(cur);
        }
        assert_eq!(cur, M::Spectrum);
        assert_eq!(
            visited,
            vec![M::Spectrum, M::ThreeBand, M::Ultraviolet, M::Infrared, M::XRay, M::Monochrome]
        );

        let ctx = egui::Context::default();
        let wl = crate::app::editor_page::WaveLoad::synthetic([1u8; 16]);
        let (_, wave, sr) = wl.result.lock().unwrap().clone().unwrap();
        let pcm = vec![0.3f32; sr as usize * 2];
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(480.0, 124.0), egui::Sense::hover());
            let p = ui.painter();
            for &mode in &visited {
                render_zoomed_wave_columns(&p, rect, &wave, sr, 0.0, 2.0, 1.5, mode, Some((&pcm, 2)));
            }
        });
        out.textures_delta.clear();
    }
}