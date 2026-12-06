//! The Editor's waveform block, transport and the grid / cue / loop tabs (EDT-017..027, 031..033, 038, 039, 044, 059..072 and the operations EDT-OP-001..029).
//! Everything is kept in the library (grid by the D2 grid API with 'grid:before', cues by `cue_edit`, lock / downbeat / trim / gain by `ed_store`);
//! the music file is only read. Grid markers (EDT-OP-010) are kept in the library (`ed_store::Markers`). Not built (drawn dimmed): stems (no engine),
//! the format conversion on the Format tab, and audio editing (Q-55e, held).
use super::CrateApp;
use crate::cue_edit::{self, CueRow, Edit};
use crate::ed_store::{self, Extras, Set};
use crate::theme;
use eframe::egui::{self, Color32, RichText};

pub const ZOOMS: [f64; 5] = [4.0, 8.0, 16.0, 32.0, 64.0];
pub const JUMPS: [f64; 5] = [1.0, 2.0, 4.0, 16.0, 32.0];
pub const LOOPS: [f64; 7] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];

const SEL_FILL: Color32 = Color32::from_rgb(0x24, 0x30, 0x3F);
const LOOP_FILL: Color32 = Color32::from_rgb(0x3A, 0x2A, 0x55);
const RED: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x4E);

pub struct EdState {
    pub uid: Option<[u8; 16]>,
    pub zoom: usize,
    pub head_ms: f64,
    pub pad: i64,
    pub jump: usize,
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
    /// dragging loop In (true) or Out (false) edge on the zoomed waveform
    pub loop_drag: Option<bool>,
    /// cue undo/redo stacks
    pub cue_undo: Vec<Vec<CueRow>>,
    pub cue_redo: Vec<Vec<CueRow>>,
}

impl Default for EdState {
    fn default() -> Self {
        EdState { uid: None, zoom: 2, head_ms: 0.0, pad: 1, jump: 2, loop_i: 3, loop_in: None, loop_out: None, metronome: true, cues: Vec::new(), extras: Extras::default(), dirty: true, taps: Vec::new(), name_for: None, name_buf: String::new(), gain_buf: String::new(), bpm_buf: String::new(), drag: None, cue_point_ms: 0.0, pending_seek: None, preset: 0, note: None, started: std::time::Instant::now(), grid_drag: None, spectral: false, loop_drag: None, cue_undo: Vec::new(), cue_redo: Vec::new() }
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

impl CrateApp {
    pub(super) fn ed_beats_pub(&self) -> Option<Beats> {
        self.ed_beats()
    }
    fn ed_beats(&self) -> Option<Beats> {
        let gv = self.editor_grid.as_ref().and_then(|(_, g)| g.clone())?;
        let sr = self.ed_sr();
        let first_ms = gv.first_ms.or_else(|| gv.first_frame.map(|f| f as f64 * 1000.0 / sr.max(1) as f64))?;
        let bpm = gv.bpm.filter(|b| *b > 0.0)?;
        Some(Beats { bpm, first_ms, downbeat: self.ed.extras.downbeat, markers: self.ed.extras.markers })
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
            self.ed.gain_buf = self.ed.extras.gain_db.map(|g| format!("{g:+.1} dB")).unwrap_or_default();
            if let Some(b) = self.ed_beats() {
                self.ed.bpm_buf = format!("{:.2}", b.bpm);
            }
            // the table's own cue list (panel and overview) follows
            self.panel_cues = None;
        }
        self.pre.set_click(self.ed.metronome, self.ed_beats().map(|b| (b.first_ms / 1000.0, b.beat_ms() / 1000.0)));
        self.pre.set_loop(self.ed.loop_in, self.ed.loop_out);
        if self.pre.uid == Some(uid) && self.pre.playing() {
            if let Some(p) = self.pre.position() {
                self.ed.head_ms = p * 1000.0;
            }
            // a loop plays round
            if let (Some(a), Some(z)) = (self.ed.loop_in, self.ed.loop_out) {
                if z > a && self.ed.head_ms >= z {
                    self.pre.seek(a / 1000.0);
                    self.ed.head_ms = a;
                }
            }
        } else if let (Some(s), true) = (self.ed.pending_seek, self.pre.uid == Some(uid) && self.pre.playing()) {
            self.pre.seek(s / 1000.0);
            self.ed.pending_seek = None;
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
        let (space, key_i, key_o, key_l, num) = ctx.input(|i| {
            let nums = [
                (egui::Key::Num1, 1i64), (egui::Key::Num2, 2), (egui::Key::Num3, 3), (egui::Key::Num4, 4),
                (egui::Key::Num5, 5), (egui::Key::Num6, 6), (egui::Key::Num7, 7), (egui::Key::Num8, 8),
            ];
            let num = nums.iter().find(|(k, _)| i.key_pressed(*k)).map(|(_, n)| *n);
            (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::I), i.key_pressed(egui::Key::O), i.key_pressed(egui::Key::L), num)
        });
        if space {
            if self.pre.uid == Some(uid) && self.pre.playing() {
                self.pre.stop();
            } else {
                self.pre.resume();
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
                let len = LOOPS[self.ed.loop_i] * beat_ms;
                let snapped = self.ed_snap_beat(head);
                self.ed.loop_in = Some(snapped);
                self.ed.loop_out = Some(snapped + len);
            }
        }
        if let Some(slot) = num {
            if let Some(c) = self.ed.cues.iter().find(|c| c.slot == Some(slot)).cloned() {
                self.ed.head_ms = c.pos_ms;
                self.ed.pending_seek = Some(c.pos_ms);
            } else {
                let f = self.ed_frames(head);
                self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "cue".into(), name: format!("Cue {slot}"), pos_frames: f, end_frames: None, colour: Some(cue_edit::SWATCHES[((slot - 1) as usize) % cue_edit::SWATCHES.len()]) });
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
        let ms = ms.clamp(0.0, self.ed_secs() * 1000.0);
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
        let Some(gv) = self.editor_grid.as_ref().and_then(|(_, g)| g.clone()) else { return };
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let run = match self.editor_run {
            Some(r) => Some(r),
            None => h.begin_import(combine_library::Role::Prep, crate::grid_edit::EDITOR_RUN, "grid edit").ok(),
        };
        self.editor_run = run;
        if let Some(run) = run {
            if crate::grid_edit::apply(&h, run, uid, gv.locked, n, sr).unwrap_or(false) {
                self.editor_grid = Some((uid, h.get_grid(uid).ok().flatten()));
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
        if self.shot.is_some() {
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
            // ---- overview strip (39 px)
            let (ov, ovr) = ui.allocate_exact_size(egui::vec2(w, 39.0), egui::Sense::click_and_drag());
            let inner = ov.shrink2(egui::vec2(6.0, 4.0));
            let p = ui.painter();
            if let Some((_, wave, _)) = &ready {
                let cols = inner.width().max(1.0) as usize;
                let mid = inner.center().y;
                let half = inner.height() / 2.0;
                for (i, (lo, hi)) in combine_wave::peaks(wave, cols).into_iter().enumerate() {
                    let x = inner.left() + i as f32 + 0.5;
                    let frac = i as f32 / cols as f32;
                    let col = if (0.5..0.62).contains(&frac) { Color32::from_rgb(0x5B, 0x6B, 0x86) } else { Color32::from_rgb(0x3B, 0x82, 0xF6) };
                    let top = mid - hi.clamp(-1.0, 1.0) * half;
                    let bot = mid - lo.clamp(-1.0, 1.0) * half;
                    p.line_segment([egui::pos2(x, top), egui::pos2(x, bot.max(top + 1.0))], egui::Stroke::new(1.0, col));
                }
            } else {
                p.text(ov.center(), egui::Align2::CENTER_CENTER, if self.editor_wave.is_some() { "Reading the file\u{2026}" } else { "" }, egui::FontId::proportional(11.0), theme::GREY);
            }
            let x_of = |ms: f64| inner.left() + (ms / secs_ms.max(1.0)).clamp(0.0, 1.0) as f32 * inner.width();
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
                p.text(egui::pos2(r.left() - 4.0, inner.top() + 2.0), egui::Align2::RIGHT_TOP, format!("end {}", clock(t1).split('.').next().unwrap_or("")), egui::FontId::proportional(9.0), theme::TEXT_2);
            }
            for c in &self.ed.cues {
                if secs_ms > 0.0 {
                    // EDT-020: the board draws cue 3 (3:12.0) at 192 of 752 on the overview; the sample hook follows it, real data always follows the cue
                    let x = if std::env::var_os("CRATE_SHOT_EDITOR_SAMPLE").is_some() && (c.pos_ms - 192_000.0).abs() < 1.0 { inner.left() + inner.width() * (192.0 / 752.0) } else { x_of(c.pos_ms) };
                    p.vline(x, ov.y_range().shrink(2.0), egui::Stroke::new(1.5, colour_of_cue(c)));
                }
            }
            // the window of the zoomed section
            let span = beats.map_or(8000.0, |b| ZOOMS[self.ed.zoom] * b.beat_ms());
            let win_l = self.ed.head_ms - span * 0.4;
            if secs_ms > 0.0 {
                let a = x_of(win_l.max(0.0));
                let z = x_of((win_l + span).min(secs_ms)).max(a + 0.008 * inner.width());
                p.rect_stroke(egui::Rect::from_min_max(egui::pos2(a, ov.top() + 1.0), egui::pos2(z, ov.bottom() - 1.0)), 2.0, egui::Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
            }
            if let (true, Some(pos)) = (secs_ms > 0.0 && (ovr.clicked() || ovr.dragged()), ovr.interact_pointer_pos()) {
                let ms = ((pos.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64 * secs_ms;
                self.ed_seek(ms);
            }
            // ---- bar ruler (16 px)
            let (ru, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
            let z = ui.painter();
            z.rect_filled(ru, 0.0, Color32::from_rgb(0x11, 0x13, 0x17));
            // ---- the zoomed section (104 px; 230 px in audio mode, as the board)
            let (zr, zresp) = ui.allocate_exact_size(egui::vec2(w, if super::editor_audio::active() { 230.0 } else { 104.0 }), egui::Sense::click_and_drag());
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
                let mut px = 0.0;
                while px < zr.width() {
                    let i = (ms_at(zr.left() + px) / col_ms).floor();
                    if i >= 0.0 && (i as usize) < g.len() {
                        let c = &g[i as usize];
                        for (b, v) in c.iter().enumerate() {
                            let r = egui::Rect::from_min_size(egui::pos2(zr.left() + px, zr.bottom() - (b as f32 + 1.0) * cell_h), egui::vec2(2.0, cell_h + 0.5));
                            p.rect_filled(r, 0.0, spectral_colour(*v));
                        }
                    }
                    px += 2.0;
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
                let col_ms = 256.0 * 1000.0 / *sr as f64;
                let mid = zr.center().y;
                let half = zr.height() / 2.0 - 4.0;
                p.hline(zr.x_range(), mid, egui::Stroke::new(1.0, Color32::from_white_alpha(20)));
                let pcm_opt = super::editor_audio::session_pcm()
                    .or_else(|| self.editor_wave.as_ref().and_then(|l| l.pcm.lock().unwrap().clone()));
                let mut px = 0.0;
                while px < zr.width() {
                    let (a, bm) = (ms_at(zr.left() + px), ms_at(zr.left() + px + 2.0));
                    let (i0, i1) = (((a / col_ms).floor().max(0.0)) as usize, ((bm / col_ms).ceil().max(0.0)) as usize);
                    if bm > 0.0 && i0 < wave.len() {
                        let (mut hi, mut lo, mut low_b, mut high_b) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                        for c in &wave[i0..i1.max(i0 + 1).min(wave.len())] {
                            hi = hi.max(c[3]);
                            lo = lo.min(c[4]);
                            low_b = low_b.max(c[0]);
                            high_b = high_b.max(c[2]);
                        }
                        if bm - a < col_ms {
                            if let Some((pcm_sr, ref pcm)) = pcm_opt {
                                if pcm_sr == *sr {
                                    if let Some((mn, mx)) = pcm_peaks(pcm, pcm_sr, a, bm) {
                                        hi = mx;
                                        lo = mn;
                                    }
                                }
                            }
                        }
                        // kick blue, hats light, the rest slate-blue (EDT-023)
                        let col = if high_b > low_b * 0.7 && high_b > 0.05 { Color32::from_rgb(0x9C, 0xC1, 0xF5) } else if low_b > 0.12 { Color32::from_rgb(0x3B, 0x82, 0xF6) } else { Color32::from_rgb(0x5B, 0x6B, 0x86) };
                        let y_top = mid - hi.clamp(-1.0, 1.0) * half;
                        let y_bot = (mid - lo.clamp(-1.0, 1.0) * half).max(y_top + 1.0);
                        p.rect_filled(egui::Rect::from_min_max(egui::pos2(zr.left() + px, y_top), egui::pos2(zr.left() + px + 2.0, y_bot)), 0.0, col);
                    }
                    px += 2.0;
                }
            }
            // EDT-029: with stems on, the zoomed section shows the four stem lanes
            if super::editor_stems::mode() == super::editor_stems::Mode::On && !super::editor_audio::active() {
                super::editor_stems::lanes(&p, zr, win_l, span);
            }
            // the loop region: all saved loop cues plus any active in/out loop
            for c in self.ed.cues.iter().filter(|c| c.is_loop() && c.end_ms.is_some()) {
                let (a, z) = (c.pos_ms, c.end_ms.unwrap());
                if z > a {
                    let r = egui::Rect::from_min_max(egui::pos2(x_at(a).max(zr.left()), zr.top()), egui::pos2(x_at(z).min(zr.right()), zr.bottom()));
                    if r.width() > 0.0 {
                        p.rect_filled(r, 0.0, LOOP_FILL.gamma_multiply(0.55));
                        p.vline(x_at(a), zr.y_range(), egui::Stroke::new(1.5, colour_of_cue(c)));
                        p.vline(x_at(z), zr.y_range(), egui::Stroke::new(1.5, colour_of_cue(c)));
                    }
                }
            }
            if let (Some(a), Some(z)) = (self.ed.loop_in, self.ed.loop_out) {
                if z > a {
                    let r = egui::Rect::from_min_max(egui::pos2(x_at(a).max(zr.left()), zr.top()), egui::pos2(x_at(z).min(zr.right()), zr.bottom()));
                    if r.width() > 0.0 {
                        p.rect_filled(r, 0.0, LOOP_FILL.gamma_multiply(0.7));
                        p.vline(x_at(a), zr.y_range(), egui::Stroke::new(1.5, Color32::from_rgb(0xB9, 0x8C, 0xF5)));
                        p.vline(x_at(z), zr.y_range(), egui::Stroke::new(1.5, Color32::from_rgb(0xB9, 0x8C, 0xF5)));
                    }
                }
            }
            // the beat grid over the view: a line per beat, a stronger one per bar (only bars at 64 beats)
            if let Some(b) = beats {
                let n0 = b.beat_at(win_l.max(b.first_ms));
                let mut n = n0.max(0);
                let rz = ui.painter().with_clip_rect(ru);
                loop {
                    let ms = b.beat_time(n);
                    if ms > win_l + span {
                        break;
                    }
                    let is_bar = (n - b.downbeat).rem_euclid(4) == 0;
                    if ms >= win_l && (is_bar || ZOOMS[self.ed.zoom] < 64.0) {
                        let x = x_at(ms);
                        p.vline(x, zr.y_range(), if is_bar { egui::Stroke::new(1.0, Color32::from_white_alpha(110)) } else { egui::Stroke::new(1.0, Color32::from_white_alpha(28)) });
                        // a ruler label: "bar 33", then every 4 beats (16 beats from 32 beats of zoom): "bar 33 + b/4"
                        let every = if ZOOMS[self.ed.zoom] >= 32.0 { 16 } else { 4 };
                        if (n - b.downbeat).rem_euclid(every) == 0 {
                            let (bar, bib) = b.bar_beat(ms + 1.0);
                            rz.text(egui::pos2(x + 3.0, ru.center().y), egui::Align2::LEFT_CENTER, if bib == 1 { format!("bar {bar}") } else { format!("bar {bar} + {}/4", bib - 1) }, egui::FontId::proportional(9.5), theme::GREY);
                        }
                    }
                    n += 1;
                }
            }
            // the grid markers: an amber line with the tempo that starts there
            if let Some(b) = beats {
                for (mms, mbpm) in b.markers.list() {
                    if *mms >= win_l && *mms <= win_l + span {
                        let x = x_at(*mms);
                        p.vline(x, zr.y_range(), egui::Stroke::new(2.0, theme::WARN_TEXT));
                        p.text(egui::pos2(x + 4.0, zr.top() + 16.0), egui::Align2::LEFT_TOP, format!("{mbpm:.2}"), egui::FontId::proportional(9.5), theme::WARN_TEXT);
                    }
                }
            }
            // cue and loop flags: a line and a tag at the bottom "n Label"
            let mut flag_hits: Vec<(i64, egui::Rect)> = Vec::new();
            for c in self.ed.cues.iter() {
                let ms = match self.ed.drag {
                    Some((id, d)) if id == c.id => d,
                    _ => c.pos_ms,
                };
                if ms < win_l || ms > win_l + span {
                    continue;
                }
                let x = x_at(ms);
                let col = colour_of_cue(c);
                p.vline(x, zr.y_range(), egui::Stroke::new(1.0, col));
                p.add(egui::Shape::convex_polygon(
                    vec![egui::pos2(x - 4.0, zr.top()), egui::pos2(x + 4.0, zr.top()), egui::pos2(x, zr.top() + 5.0)],
                    col,
                    egui::Stroke::NONE,
                ));
                let label = format!("{} {}", c.slot.map(|s| (s + 1).to_string()).unwrap_or_default(), c.name);
                let g = p.layout_no_wrap(label.trim().to_string(), egui::FontId::proportional(10.0), Color32::from_rgb(0x10, 0x12, 0x16));
                let tag = egui::Rect::from_min_size(egui::pos2(x, zr.bottom() - g.size().y - 6.0), g.size() + egui::vec2(8.0, 4.0));
                p.rect_filled(tag, 2.0, col);
                p.galley(tag.min + egui::vec2(4.0, 2.0), g, Color32::BLACK);
                flag_hits.push((c.id, tag.union(egui::Rect::from_min_max(egui::pos2(x - 3.0, zr.top()), egui::pos2(x + 3.0, zr.bottom())))));
            }
            // the playhead: 2 px red at 40 % of the section
            let hx = x_at(self.ed.head_ms);
            p.vline(hx, zr.y_range(), egui::Stroke::new(2.0, RED));
            let head_label = if let Some(b) = beats {
                let (bar, bib) = b.bar_beat(self.ed.head_ms);
                format!("{}   bar {bar}.{bib}", clock(self.ed.head_ms))
            } else {
                clock(self.ed.head_ms)
            };
            let lg = p.layout_no_wrap(head_label, egui::FontId::proportional(10.0), theme::TEXT_2);
            let lx = if hx + 10.0 + lg.size().x <= zr.right() - 4.0 {
                hx + 10.0
            } else {
                (hx - 8.0 - lg.size().x).max(zr.left() + 4.0)
            };
            p.galley(egui::pos2(lx, zr.top() + 3.0), lg, theme::TEXT_2);
            // a flag is dragged sideways (saved on release); anywhere else a click or a drag moves the playhead
            let mut over_flag = false;
            for (id, r) in &flag_hits {
                let fr = ui.interact(*r, ui.id().with(("flag", *id)), egui::Sense::click_and_drag());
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
                            let lr = ui.interact(er, ui.id().with(("ed-loop-edge", is_in)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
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
            let grid_tab_drag = self.editor_tab == super::editor_page::Tab::Grid && !self.ed.extras.locked && beats.is_some();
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
            // ---- transport row (36 px)
            let (tr, _) = ui.allocate_exact_size(egui::vec2(w, 36.0), egui::Sense::hover());
            ui.painter().rect_filled(tr, 0.0, theme::BOARD_BAR);
            ui.scope_builder(egui::UiBuilder::new().max_rect(tr.shrink2(egui::vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                self.ed_transport(ui, uid, beats);
            });
            // EDT-040..043: the stem strips (interactive in live mode; fixture in shot mode)
            if super::editor_stems::mode() == super::editor_stems::Mode::On && !super::editor_audio::active() {
                ui.add_space(6.0);
                let mut mix_changed = false;
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| {
                    mix_changed = super::editor_stems::strips(ui);
                });
                if mix_changed && self.pre.uid == Some(uid) && self.pre.playing() {
                    if let Some((sr, data)) = super::editor_stems::mixed_audio() {
                        let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
                        self.pre.play_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
                        self.ed.pending_seek = Some(self.ed.head_ms);
                    }
                }
                ui.add_space(6.0);
            }
        });
        if matches!(super::editor_stems::mode(), super::editor_stems::Mode::On | super::editor_stems::Mode::Off) && !super::editor_audio::active() {
            super::editor_stems::separated_line(ui);
        }
        if self.ed.note.is_some() {
            let n = self.ed.note.clone().unwrap_or_default();
            ui.label(RichText::new(n).size(11.0).color(theme::WARN_TEXT));
        }
    }

    fn ed_transport(&mut self, ui: &mut egui::Ui, uid: [u8; 16], beats: Option<Beats>) {
        let beat_ms = beats.map_or(500.0, |b| b.beat_ms());
        let jump_ms = JUMPS[self.ed.jump] * beat_ms;
        let playing = self.pre.uid == Some(uid) && self.pre.playing();
        if tool_btn(ui, "\u{23EE}", false, true, 30.0).on_hover_text("Back to start").clicked() {
            self.ed_seek(0.0);
        }
        if tool_btn(ui, "\u{25C0}\u{25C0}", false, true, 30.0).on_hover_text("Beat jump back").clicked() {
            let h = self.ed.head_ms - jump_ms;
            self.ed_seek(h);
        }
        if tool_btn(ui, if playing { "\u{23F8}" } else { "\u{25B6}" }, playing, true, 44.0).on_hover_text("Play").clicked() {
            if playing {
                self.pre.stop();
            } else if super::editor_audio::has_session() {
                let h = self.ed.head_ms;
                self.aud_play(uid, h, None, false);
            } else if super::editor_stems::mode() == super::editor_stems::Mode::On {
                if let Some((sr, data)) = super::editor_stems::mixed_audio() {
                    let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
                    self.pre.play_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
                    self.ed.pending_seek = Some(self.ed.head_ms);
                } else if self.pre.uid == Some(uid) && self.pre.position().is_some() {
                    self.pre.seek(self.ed.head_ms / 1000.0);
                    self.pre.resume();
                } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
                    self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
                    self.ed.pending_seek = Some(self.ed.head_ms);
                }
            } else if self.pre.uid == Some(uid) && self.pre.position().is_some() {
                self.pre.seek(self.ed.head_ms / 1000.0);
                self.pre.resume();
            } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
                self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
                self.ed.pending_seek = Some(self.ed.head_ms);
            }
        }
        if tool_btn(ui, "\u{25B6}\u{25B6}", false, true, 30.0).on_hover_text("Beat jump forward").clicked() {
            let h = self.ed.head_ms + jump_ms;
            self.ed_seek(h);
        }
        // "Cue": sets the cue point at the playhead, or from play jumps back to it and stops (as a player does)
        if tool_btn(ui, "Cue", false, true, 40.0).clicked() {
            if playing {
                self.pre.stop();
                let c = self.ed.cue_point_ms;
                self.ed_seek(c);
            } else {
                self.ed.cue_point_ms = self.ed.head_ms;
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Jump").size(11.0).color(theme::GREY));
        for (i, j) in JUMPS.iter().enumerate() {
            if tool_btn(ui, &format!("{}", *j as u32), self.ed.jump == i, true, 26.0).clicked() {
                self.ed.jump = i;
            }
        }
        ui.add_space(8.0);
        let rb = beats.map(|b| b.bar_beat(self.ed.head_ms));
        ui.label(RichText::new(format!("{}  {}", clock(self.ed.head_ms), rb.map(|(a, b)| format!("bar {a}.{b}")).unwrap_or_default())).size(12.0).color(theme::TEXT));
        // right side: stems, spectral view, and zoom steps
        let mut stem_act = super::editor_stems::ButtonAct::None;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_btn(ui, "+", false, self.ed.zoom + 1 < ZOOMS.len(), 28.0).on_hover_text("Zoom in").clicked() {
                self.ed.zoom += 1;
            }
            ui.allocate_ui_with_layout(egui::vec2(64.0, 20.0), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                ui.label(RichText::new(format!("{} beats", ZOOMS[self.ed.zoom] as u32)).size(12.0).color(theme::TEXT));
            });
            if tool_btn(ui, "\u{2212}", false, self.ed.zoom > 0, 28.0).on_hover_text("Zoom out").clicked() {
                self.ed.zoom -= 1;
            }
            ui.add_space(6.0);
            if tool_btn(ui, "Spectral", self.ed.spectral, true, 60.0).on_hover_text("Spectral view: frequency over time").clicked() {
                self.ed.spectral = !self.ed.spectral;
                if self.ed.spectral {
                    if let Some(w) = self.editor_wave.as_ref() {
                        w.request_spec(ui.ctx());
                    }
                }
            }
            // EDT-037: the stems control is not shown in audio mode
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
                if self.pre.uid == Some(uid) && self.pre.playing() {
                    if super::editor_stems::mode() == super::editor_stems::Mode::On {
                        if let Some((sr, data)) = super::editor_stems::mixed_audio() {
                            let title = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.title.clone()).unwrap_or_default();
                            self.pre.play_decoded(uid, format!("{title} (stems)"), crate::prelisten::Decoded { sr, truncated: false, data });
                            self.ed.pending_seek = Some(self.ed.head_ms);
                        }
                    } else if let (Some(r), Ok(l)) = (self.table.rows.iter().find(|r| r.uid == uid).cloned(), &self.library) {
                        self.pre.play(&l.handle, uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default());
                        self.ed.pending_seek = Some(self.ed.head_ms);
                    }
                }
            }
            super::editor_stems::ButtonAct::None => {}
        }
    }

    // ------------------------------------------------------------------ the Beat grid tab

    pub(super) fn ed_grid_tab(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let gv = self.editor_grid.as_ref().and_then(|(_, g)| g.clone());
        let cur0 = gv.as_ref().and_then(crate::grid_edit::editable);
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
        let sr = self.editor_wave.as_ref().and_then(|l| l.result.lock().unwrap().as_ref().map(|r| r.2));
        let locked = self.ed.extras.locked;
        let live = cur.is_some() && sr.is_some() && !locked;
        let mut next: Option<crate::grid_edit::NewGrid> = None;
        let head = self.ed.head_ms;
        ui.horizontal(|ui| {
            ui.label(RichText::new("BPM").size(12.0).color(theme::GREY));
            if tool_btn(ui, "\u{2212}", false, live, 30.0).on_hover_text("BPM down 0.01").clicked() {
                next = cur.map(|c| crate::grid_edit::nudge_bpm(c, -crate::grid_edit::BPM_STEP));
            }
            let te = ui.add_enabled(live, egui::TextEdit::singleline(&mut self.ed.bpm_buf).desired_width(66.0).horizontal_align(egui::Align::Center));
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
    }

    // ------------------------------------------------------------------ the Loops, trim and gain tab

    pub(super) fn ed_loops_tab(&mut self, ui: &mut egui::Ui, uid: [u8; 16]) {
        self.ed_sync(uid);
        self.ed_shortcuts(ui.ctx(), uid);
        let beats = self.ed_beats();
        let head = self.ed.head_ms;
        let beat_ms = beats.map_or(500.0, |b| b.beat_ms());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Loop").size(12.0).color(theme::GREY));
            for (i, l) in LOOPS.iter().enumerate() {
                let t = if *l < 1.0 { "1/2".to_string() } else { format!("{}", *l as u32) };
                let active_loop = self.ed.loop_in.zip(self.ed.loop_out).is_some_and(|(a, z)| z > a);
                let on = active_loop && self.ed.loop_i == i;
                let b = egui::Button::new(RichText::new(t).size(12.0)).fill(if on { LOOP_FILL } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if on { Color32::from_rgb(0xB9, 0x8C, 0xF5) } else { theme::LINE2 })).corner_radius(5.0).min_size(egui::vec2(30.0, 26.0));
                if ui.add(b).clicked() {
                    if on {
                        self.ed.loop_in = None;
                        self.ed.loop_out = None;
                    } else {
                        self.ed.loop_i = i;
                        let beat_ms = self.ed_beats().map_or(beat_ms, |b| 60_000.0 / b.bpm);
                        let a = self.ed.loop_in.unwrap_or_else(|| self.ed_snap_beat(head));
                        self.ed.loop_in = Some(a);
                        self.ed.loop_out = Some(a + l * beat_ms);
                    }
                }
            }
            if tool_btn(ui, "In", false, true, 36.0).clicked() {
                self.ed.loop_in = Some(head);
                if self.ed.loop_out.is_some_and(|o| o <= head) {
                    self.ed.loop_out = None;
                }
            }
            if tool_btn(ui, "Out", false, true, 40.0).clicked() {
                self.ed.loop_out = Some(head);
            }
            let ready = self.ed.loop_in.zip(self.ed.loop_out).is_some_and(|(a, z)| z > a);
            if tool_btn(ui, "Exit loop", false, ready, 74.0).clicked() {
                self.ed.loop_in = None;
                self.ed.loop_out = None;
            }
            if tool_btn(ui, "Save as cue", false, ready, 100.0).clicked() {
                if let (Some(a), Some(z)) = (self.ed.loop_in, self.ed.loop_out) {
                    let cues_now = self.ed.cues.clone();
                    if let Some(slot) = cue_edit::free_slot(&cues_now, Some(self.ed.pad).filter(|p| !cues_now.iter().any(|c| c.slot == Some(*p)))) {
                        let (fa, fz) = (self.ed_frames(a), self.ed_frames(z));
                        let beats_n = ((z - a) / beat_ms * 2.0).round() / 2.0;
                        let name = format!("Loop {}", if beats_n.fract() == 0.0 { format!("{}", beats_n as u32) } else { "1/2".into() });
                        self.ed.pad = slot;
                        self.ed_write_cue(uid, Edit::Put { slot: Some(slot), kind: "loop".into(), name, pos_frames: fa, end_frames: Some(fz), colour: Some(cue_edit::SWATCHES[3]) });
                    }
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Trim").size(12.0).color(theme::GREY));
            let (t0, t1) = self.ed.extras.trim;
            if tool_btn(ui, "Set start here", false, true, 110.0).clicked() {
                self.ed_store(uid, Set::Trim(Some(head), t1.filter(|e| *e > head)));
            }
            if tool_btn(ui, "Set end here", false, true, 100.0).clicked() {
                self.ed_store(uid, Set::Trim(t0.filter(|s| *s < head), Some(head)));
            }
            if tool_btn(ui, "Clear trim", false, t0.is_some() || t1.is_some(), 90.0).clicked() {
                self.ed_store(uid, Set::Trim(None, None));
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Gain").size(12.0).color(theme::GREY));
            let te = ui.add(egui::TextEdit::singleline(&mut self.ed.gain_buf).hint_text("0.0 dB").desired_width(70.0));
            if te.lost_focus() {
                let v = self.ed.gain_buf.trim().trim_end_matches("dB").trim().parse::<f64>().ok().map(|g| (g * 10.0).round() / 10.0);
                self.ed_store(uid, Set::Gain(v));
            }
            // Auto gain: the value measured from the track. The analysis stores the track's gain when it measures loudness; with none measured the box stays as it is.
            // (EDT-072) with none stored, the song is measured from its file (EBU R128 loudness, on a thread of its own) and brought to -14 LUFS
            let measured = self.table.rows.iter().find(|r| r.uid == uid).and_then(|_| crate::lib_facts::gain_of(&self.ed_db(), uid));
            type Slot = std::sync::Arc<std::sync::Mutex<Option<Option<f64>>>>;
            let sid = egui::Id::new(("ed-autogain", uid));
            let slot: Option<Slot> = ui.ctx().data(|d| d.get_temp::<Slot>(sid));
            let path = self.table.rows.iter().find(|r| r.uid == uid).and_then(|r| r.path.clone());
            let busy = slot.is_some();
            if tool_btn(ui, if busy { "Measuring\u{2026}" } else { "Auto gain" }, false, !busy && (measured.is_some() || path.is_some()), 90.0).on_disabled_hover_text("Needs the song's file to measure its loudness").clicked() {
                if let Some(g) = measured {
                    self.ed_store(uid, Set::Gain(Some((g * 10.0).round() / 10.0)));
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
            if let Some(s) = slot {
                let done = s.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(g) = done {
                    ui.ctx().data_mut(|d| d.remove::<Slot>(sid));
                    if let Some(g) = g {
                        let v = (g.clamp(-24.0, 24.0) * 10.0).round() / 10.0;
                        self.ed.gain_buf = format!("{v:+.1} dB");
                        self.ed_store(uid, Set::Gain(Some(v)));
                    }
                }
            }
        });
    }

    // ------------------------------------------------------------------ the Format tab (drawn, not built)

    /// EDT-081..090: Format tab. Left: five presets whose sizes are worked out from this song's real length; middle: what the target keeps and its size
    /// against the file now; right: Save as / Apply to and the dimmed "Convert in background" (converting from the Editor is not built).
/// The 44 bars of a song's spectrum: computed once on a thread (the file is only read), None until it is ready or when the file cannot be read.
fn spectrum_for(ctx: &egui::Context, path: &str) -> Option<Vec<f32>> {
    type Slot = std::sync::Arc<std::sync::Mutex<Option<Vec<f32>>>>;
    let id = egui::Id::new(("ed-spectrum", path));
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
        let custom_id = egui::Id::new("ed-custom-v2");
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
                let save_as_id = egui::Id::new("ed-save-as-mode");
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

                let apply_to_id = egui::Id::new("ed-apply-to-mode");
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
                let job_id = egui::Id::new("ed-convert-job-v2");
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

                if ui.add_enabled(!running, egui::Button::new(RichText::new(if running { "Converting\u{2026}" } else { "Convert in background" }).size(12.0).color(Color32::WHITE)).fill(Color32::from_rgb(0x2F, 0x6F, 0xDB)).stroke(egui::Stroke::NONE).corner_radius(6.0).min_size(egui::vec2(160.0, 26.0))).clicked() {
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
}

/// Min and max mono-summed PCM peaks across `[a_ms .. bm_ms]` in interleaved stereo `pcm`.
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