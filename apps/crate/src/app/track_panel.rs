//! Q-21c: the right-hand "Selected track" panel of the approved Library board, built from the selected song's real data. It has no MyTag, tag
//! group or "Filter by tag" (those left it); what Crate cannot show yet is drawn dimmed, never as a live control.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type WaveReady = (f64, Vec<[f32; 6]>, Vec<u8>);

/// Background real audio overview decoder for the side-panel waveform + vinyl groove envelope.
pub struct PanelWaveLoad {
    pub uid: [u8; 16],
    pub path: String,
    pub result: Arc<Mutex<Option<Result<WaveReady, ()>>>>,
}

impl PanelWaveLoad {
    pub fn start(uid: [u8; 16], path: String, ctx: egui::Context) -> Self {
        let result = Arc::new(Mutex::new(None));
        let out = result.clone();
        let p_clone = path.clone();
        std::thread::spawn(move || {
            let res = combine_wave::decode_file(std::path::Path::new(&p_clone), combine_wave::Timeline::Traktor)
                .map(|d| {
                    let secs = (d.data.len() / 2) as f64 / d.sr.max(1) as f64;
                    let wave = combine_wave::overview(d.sr, &d.data);
                    let bars = crate::analysis::bars(&wave);
                    (secs, wave, bars)
                })
                .map_err(|_| ());
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            ctx.request_repaint();
        });
        Self { uid, path, result }
    }

    pub fn peek(&self) -> Option<(f64, Vec<[f32; 6]>, Vec<u8>)> {
        let guard = self.result.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|r| r.as_ref().ok().cloned())
    }
}

/// Computes normalized playback fraction `(0.0..=1.0)` for the side panel waveform and stylus.
pub fn playback_fraction(pos_secs: f64, total_secs: Option<f64>) -> Option<f32> {
    let total = total_secs.filter(|t| *t > 0.0)?;
    Some((pos_secs / total).clamp(0.0, 1.0) as f32)
}

/// Maps a normalized `[0.0..=1.0]` drag/click offset in the waveform rect to target seconds.
pub fn seek_seconds_at(x: f32, inner: egui::Rect, total_secs: f64) -> Option<f64> {
    if !(total_secs > 0.0) || inner.width() <= 0.0 {
        return None;
    }
    let frac = ((x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
    Some(frac * total_secs)
}

/// "10 Nov" from a time in milliseconds since 1970 (UTC; the civil date by the days-from-epoch rule).
/// "10 Nov 2026".
pub fn day_month_year(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{} {year}", day_month(ms))
}

pub fn day_month(ms: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = era;
    format!("{} {}", day, MONTHS[(month - 1) as usize])
}

/// "6:05" from seconds.
fn clock(s: f64) -> String {
    format!("{}:{:02}", s as u64 / 60, s as u64 % 60)
}

/// Whether the file is there, looked up at most every ten seconds per song (a read-only check of the path).
pub fn file_found(files: &mut std::collections::HashMap<[u8; 16], (bool, Instant)>, uid: [u8; 16], path: &str) -> bool {
    let e = files.entry(uid).or_insert_with(|| (std::path::Path::new(path).exists(), Instant::now()));
    if e.1.elapsed() > Duration::from_secs(10) {
        *e = (std::path::Path::new(path).exists(), Instant::now());
    }
    e.0
}

impl CrateApp {
    pub(super) fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        let _ = crate::views::save_panel(&self.dir, self.panel_open);
    }

    /// The open panel (340 px): the header with its collapse button, then the selected song, if one is selected (no empty-state text).
    pub(super) fn track_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SELECTED TRACK").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)").clicked() {
                    self.toggle_panel();
                }
            });
        });
        let Some(uid) = self.sel_row else { return };
        let Some(r) = self.table.rows.iter().find(|r| r.uid == uid).cloned() else { return };
        if self.panel_cues.as_ref().map_or(true, |(u, _)| *u != uid) {
            let cues = self.library.as_ref().ok().and_then(|l| l.handle.get_cues(uid).ok()).unwrap_or_default();
            self.panel_cues = Some((uid, cues));
        }
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        let now_s = ui.input(|i| i.time);
        let track_path_str = r.path.as_deref().unwrap_or("").to_string();

        // Start/reuse async full-resolution Spectrum waveform decode for the selected track
        if !track_path_str.is_empty()
            && self.panel_spec.as_ref().is_none_or(|s| s.uid != uid || s.path != track_path_str)
        {
            self.panel_spec = Some(PanelWaveLoad::start(uid, track_path_str.clone(), ctx.clone()));
        }
        let spec_ready = self.panel_spec.as_ref().filter(|s| s.uid == uid).and_then(PanelWaveLoad::peek);

        // Keep 90-bar loudness envelope synced: prefer freshly decoded `combine_wave` bars, else DB fallback
        if let Some((_, _, ref decoded_bars)) = spec_ready {
            if self.panel_wave.as_ref().is_none_or(|(u, w)| *u != uid || *w != *decoded_bars) {
                self.panel_wave = Some((uid, decoded_bars.clone()));
            }
        } else if self.panel_wave.as_ref().map_or(true, |(u, w)| {
            *u != uid
                || (w.is_empty()
                    && self
                        .analysis
                        .as_ref()
                        .is_some_and(|a| a.progress.done.load(std::sync::atomic::Ordering::Relaxed) > 0))
        }) {
            let w = self
                .library
                .as_ref()
                .ok()
                .map(|l| crate::analysis::overview_of(&l.dir.join(crate::library::DB_NAME), uid))
                .unwrap_or_default();
            let w = if self.shot.is_some() && std::env::var_os("CRATE_SHOT_PANEL_WAVE").is_some() {
                (0..crate::analysis::BARS)
                    .map(|i| (60.0 + 150.0 * ((i as f32 / 6.0).sin() * 0.5 + 0.5)) as u8)
                    .collect()
            } else {
                w
            };
            self.panel_wave = Some((uid, w));
        }

        // Playback tracking for BOTH the vinyl stage and live side-panel waveform
        let total_secs = spec_ready
            .as_ref()
            .map(|(s, _, _)| *s)
            .filter(|s| *s > 0.0)
            .or_else(|| if self.pre.uid == Some(uid) { self.pre.length() } else { None })
            .or(r.length_s);
        let is_current = self.pre.uid == Some(uid);
        let is_playing = (is_current && self.pre.playing())
            || self.play.as_ref().is_some_and(|(u, _, _)| *u == uid);
        let raw_pos = if is_current { self.pre.position().unwrap_or(0.0) } else { 0.0 };
        let shown_secs = self
            .panel_glide
            .step(raw_pos, if is_playing { 1.0 } else { 0.0 }, now_s, None)
            .max(0.0);
        if is_playing || (is_current && self.pre.loading()) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let pos_frac = if is_current {
            playback_fraction(shown_secs, total_secs)
        } else {
            None
        };

        let cover_tex = self.covers.get(&ctx, r.uid, r.path.as_deref()).flatten();
        let has_cover = cover_tex.is_some();
        let empty_bars: Vec<u8> = Vec::new();
        let bars_slice: &[u8] = self.panel_wave.as_ref().map(|(_, w)| w.as_slice()).unwrap_or(&empty_bars);
        let title_str = r.title.as_deref().unwrap_or("Untitled");
        let artist_str = r.artist.as_deref().unwrap_or("");
        let bpm_str = r.bpm.map(|b| format!("{b:.1} BPM")).unwrap_or_default();

        let stage_resp = super::vinyl_view::paint_stage(
            ui,
            &mut self.vinyl,
            super::vinyl_view::VinylStageParams {
                uid,
                path: r.path.as_deref(),
                title: title_str,
                artist: artist_str,
                bpm_text: &bpm_str,
                bars: bars_slice,
                cover_tex,
                playing: is_playing,
                position_frac: pos_frac,
                is_shot: self.shot.is_some(),
            },
        );
        if stage_resp
            .on_hover_text(if is_playing { "Click to pause" } else { "Click to play" })
            .clicked()
        {
            if is_playing {
                self.pre.stop();
            } else if is_current && (self.pre.position().is_some() || self.pre.loading()) {
                self.pre.resume();
            } else if !track_path_str.is_empty() {
                self.play = Some((uid, track_path_str.clone(), title_str.to_string()));
            }
        }

        ui.add_space(8.0);
        if !has_cover {
            if let Some(track_path) = r.path.as_deref() {
                if ui.small_button("Scan folder art").on_hover_text("Read-only scan of this track's folder for cover/label art into Crate's art-cache").clicked() {
                    let tp = std::path::PathBuf::from(track_path);
                    std::thread::spawn(move || {
                        let Some(dir) = tp.parent() else { return };
                        let Some(local) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) else { return };
                        let cache_dir = local.join("Combine").join("Crate").join("art-cache");
                        let _ = std::fs::create_dir_all(&cache_dir);
                        let mut hasher = sha2::Sha256::new();
                        use sha2::Digest;
                        hasher.update(dir.to_string_lossy().as_bytes());
                        let key = format!("{:x}", hasher.finalize());
                        for (kind, names) in [
                            ("sleeve", ["cover", "folder", "front", "sleeve", "album"]),
                            ("label", ["label", "centre", "center", "disc", "vinyl"]),
                        ] {
                            'found: for n in names {
                                for ext in ["jpg", "jpeg", "png", "webp"] {
                                    let cand = dir.join(format!("{n}.{ext}"));
                                    if cand.is_file() {
                                        let _ = std::fs::copy(&cand, cache_dir.join(format!("{key}_{kind}.{ext}")));
                                        break 'found;
                                    }
                                }
                            }
                        }
                    });
                }
                ui.add_space(4.0);
            }
        }
        let tw = ui.available_width();
        let line = |text: &str, size: f32, color: Color32| {
            let mut j = egui::text::LayoutJob::simple_singleline(text.to_string(), egui::FontId::proportional(size), color);
            j.wrap.max_width = tw;
            j.wrap.max_rows = 1;
            j.wrap.break_anywhere = true;
            j.wrap.overflow_character = Some('\u{2026}');
            j
        };
        let (meta_rect, _) = ui.allocate_exact_size(egui::vec2(tw, 58.0), egui::Sense::hover());
        let p = ui.painter();
        let g = p.layout_job(line(r.title.as_deref().unwrap_or(""), 14.0, theme::TEXT));
        p.galley(egui::pos2(meta_rect.left(), meta_rect.top()), g, Color32::WHITE);
        let g = p.layout_job(line(r.artist.as_deref().unwrap_or(""), 12.0, theme::TEXT_2));
        p.galley(egui::pos2(meta_rect.left(), meta_rect.top() + 20.0), g, Color32::WHITE);
        let mut facts: Vec<String> = Vec::new();
        if let Some(b) = r.bpm.filter(|b| *b > 0.0) {
            facts.push(format!("{b:.0} BPM"));
        }
        if let Some(k) = r.key.as_ref().filter(|k| !k.trim().is_empty()) {
            facts.push(crate::keys::show(k));
        }
        if let Some(l) = r.length_s {
            facts.push(clock(l));
        }
        let g = p.layout_job(line(&facts.join(" \u{00B7} "), 11.0, theme::GREY));
        p.galley(egui::pos2(meta_rect.left(), meta_rect.top() + 38.0), g, Color32::WHITE);
        ui.add_space(6.0);
        // Compact Editor button (Q-55)
        let (eb, eresp) = ui.allocate_exact_size(egui::vec2(114.0_f32.min(ui.available_width()), 20.0), egui::Sense::click());
        let eb_resp = eresp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let eb_fill = if eb_resp.hovered() { theme::ACCENT.gamma_multiply(0.16) } else { theme::BOARD_RAISE };
        ui.painter().rect_filled(eb, 4.0, eb_fill);
        ui.painter().rect_stroke(eb, 4.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
        ui.painter().text(eb.center(), egui::Align2::CENTER_CENTER, "Edit grid and cues", egui::FontId::proportional(10.5), theme::TEXT);
        if eb_resp.clicked() {
            self.editor = Some(r.uid);
        }
        ui.add_space(10.0);
        // Live interactive Spectrum waveform preview (64 px) matching DECKS / Crate Editor via combine-deck-ui
        let (wf, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(wf, 6.0, Color32::from_rgb(16, 17, 21));
        ui.painter().rect_stroke(wf, 6.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
        let inner = wf.shrink2(egui::vec2(6.0, 5.0));

        let synth_shot: Option<Vec<[f32; 6]>> = if spec_ready.is_none()
            && self.shot.is_some()
            && std::env::var_os("CRATE_SHOT_PANEL_WAVE").is_some()
        {
            Some(
                (0..180)
                    .map(|i| {
                        let t = i as f32 / 180.0;
                        let env = 0.28 + 0.62 * ((t * 14.0).sin() * 0.5 + 0.5) * ((t * 47.0).cos().abs() * 0.45 + 0.55);
                        let lo = env * (0.45 + 0.45 * (t * 9.0).cos().abs());
                        let mid = env * (0.35 + 0.35 * (t * 21.0).sin().abs());
                        let hi = env * (0.08 + 0.16 * (t * 63.0).sin().abs());
                        [lo, mid, hi, env, -env * 0.92, env * 0.65]
                    })
                    .collect(),
            )
        } else {
            None
        };
        let wave_ref: Option<&[[f32; 6]]> = spec_ready
            .as_ref()
            .map(|(_, w, _)| w.as_slice())
            .or(synth_shot.as_deref());

        let mut seek_target_secs: Option<f64> = None;
        if let Some(wave) = wave_ref {
            let total = total_secs.filter(|t| *t > 0.0).unwrap_or(0.0);
            let mut ov_cues = Vec::new();
            if total > 0.0 {
                if let Some((_, ref cues)) = self.panel_cues {
                    for cue in cues {
                        if let Some(pos_ms) = cue.pos_ms {
                            let ccol = match cue.kind.as_str() {
                                "loop" => Color32::from_rgb(46, 204, 113),
                                "load" => Color32::from_rgb(77, 166, 255),
                                "fade_in" | "fade_out" => Color32::from_rgb(245, 166, 35),
                                _ => Color32::from_rgb(0xC9, 0xA2, 0x27),
                            };
                            ov_cues.push(combine_deck_ui::OverviewCueMarker {
                                norm_pos: ((pos_ms / 1000.0) / total).clamp(0.0, 1.0),
                                color: ccol,
                                label: None,
                            });
                        }
                    }
                }
            }
            let opts = combine_deck_ui::OverviewOpts {
                color_mode: combine_wave::WaveColorMode::Spectrum,
                duration_secs: total,
                playhead_norm: if is_current && total > 0.0 { (shown_secs / total).clamp(0.0, 1.0) } else { 0.0 },
                floating_cue_norm: None,
                visible_window: None,
                loop_range: None,
                dim_played: is_current && total > 0.0,
                show_minute_markers: true,
                background: Color32::from_rgb(16, 17, 21),
                playhead_color: Color32::from_rgb(242, 76, 68),
                cue_visibility: 1,
                grid_visibility: 2,
            };
            if let Some(norm) = combine_deck_ui::draw_overview_stripe(ui, inner, ("panel-overview", uid), wave, &ov_cues, &[], &opts) {
                if total > 0.0 {
                    seek_target_secs = Some(norm * total);
                }
            }
        } else {
            let wfr = ui.interact(wf, ui.scope_id().with(("panel-wave-fallback", uid)), egui::Sense::click_and_drag())
                .on_hover_cursor(if total_secs.is_some_and(|t| t > 0.0) { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
            wfr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Waveform preview"));
            let p = ui.painter_at(inner);
            let mid = inner.center().y;
            let bars = self.panel_wave.as_ref().map(|(_, w)| w.as_slice()).unwrap_or(&[]);
            if bars.is_empty() {
                p.line_segment([egui::pos2(inner.left(), mid), egui::pos2(inner.right(), mid)], egui::Stroke::new(1.0, theme::LINE2));
            } else {
                let step = inner.width() / bars.len() as f32;
                for (i, &v) in bars.iter().enumerate() {
                    let h = ((v as f32 / 255.0) * inner.height()).max(2.0);
                    let x = inner.left() + step * (i as f32 + 0.5);
                    p.line_segment(
                        [egui::pos2(x, mid - h * 0.5), egui::pos2(x, mid + h * 0.5)],
                        egui::Stroke::new((step * 0.65).max(1.0), theme::ACCENT_LINE),
                    );
                }
            }
            if let Some(total) = total_secs.filter(|t| *t > 0.0) {
                if is_current {
                    let frac = (shown_secs / total).clamp(0.0, 1.0) as f32;
                    let hx = inner.left() + frac * inner.width();
                    let warn_active = total > 30.0
                        && (total - shown_secs) <= 30.0
                        && ((shown_secs * 2.0).floor() as i64 % 2 == 0);
                    combine_deck_ui::draw_played_and_end_warning_overlay(
                        &p,
                        inner,
                        hx,
                        warn_active,
                        false,
                        Color32::from_rgba_premultiplied(150, 0, 0, 0),
                    );
                    combine_deck_ui::draw_playhead_needle(&p, inner, hx, Color32::from_rgb(242, 76, 68), None);
                }
                if (wfr.clicked() || wfr.dragged()) && !track_path_str.is_empty() {
                    if let Some(ptr) = wfr.interact_pointer_pos() {
                        seek_target_secs = seek_seconds_at(ptr.x, inner, total);
                    }
                }
            }
        }
        // Interactive seek when clicking or dragging on the side panel waveform
        if let Some(target_secs) = seek_target_secs {
            if !track_path_str.is_empty() {
                self.panel_glide.shown = target_secs;
                self.panel_glide.raw = target_secs;
                if self.pre.uid == Some(uid) {
                    self.pre.seek_or_queue(target_secs);
                } else if let Ok(l) = &self.library {
                    self.pre.play(&l.handle, uid, track_path_str.clone(), title_str.to_string());
                    self.pre.seek_or_queue(target_secs);
                }
            }
        }
        ui.add_space(10.0);
        // the cues and loops the library holds for the song
        if let Some((_, cues)) = &self.panel_cues {
            {
                // the label is always there (LIB-069); with no cues the board's empty line stands under it
                ui.label(RichText::new("CUES AND LOOPS (FROM TRAKTOR)").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
                ui.add_space(2.0);
                if cues.is_empty() {
                    super::empty_state::empty_box(ui, "No cue points yet");
                }
                let mut clicked_ms: Option<f64> = None;
                for c in cues.iter().take(16) {
                    let tag = match (c.slot, c.kind.to_lowercase().contains("loop")) {
                        (_, true) => "L".to_string(),
                        (Some(s), _) => (s + 1).to_string(),
                        _ => String::new(),
                    };
                    let name = if c.name.trim().is_empty() { c.kind.clone() } else { c.name.clone() };
                    // a cue the user made here has frames only; one imported has the source's milliseconds
                    let pos_ms = c.pos_ms.or(c.pos_frames.map(|f| f as f64 / 44.1));
                    let time = pos_ms.map(|m| clock(m / 1000.0)).unwrap_or_default();
                    let can_jump = pos_ms.is_some() && !track_path_str.is_empty();
                    // LIB-070: rows 30 px; chips blue, green, amber, purple by slot (as the Editor's flags), a loop purple
                    let (row_rect, row_resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
                    let row_resp = if can_jump {
                        row_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    } else {
                        row_resp
                    };
                    if row_resp.hovered() && can_jump {
                        ui.painter().rect_filled(row_rect, 4.0, theme::BOARD_RAISE);
                    }
                    let row_p = ui.painter();
                    let sq = egui::Rect::from_center_size(egui::pos2(row_rect.left() + 9.0, row_rect.center().y), egui::vec2(18.0, 18.0));
                    let rgb = if tag == "L" { 0xB98CF5 } else { crate::cue_edit::SWATCHES[c.slot.unwrap_or(0).max(0) as usize % 6] };
                    let fill = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                    row_p.rect_filled(sq, 4.0, fill);
                    row_p.text(sq.center(), egui::Align2::CENTER_CENTER, &tag, egui::FontId::proportional(11.0), Color32::from_rgb(0x10, 0x12, 0x16));
                    let time_g = row_p.layout_no_wrap(time, egui::FontId::proportional(11.0), theme::GREY);
                    let time_w = time_g.size().x;
                    row_p.galley(egui::pos2(row_rect.right() - time_w - 4.0, row_rect.center().y - time_g.size().y / 2.0), time_g, theme::GREY);
                    let name_max_w = (row_rect.width() - 26.0 - time_w - 12.0).max(24.0);
                    let mut name_job = egui::text::LayoutJob::simple_singleline(name, egui::FontId::proportional(12.0), theme::TEXT);
                    name_job.wrap.max_width = name_max_w;
                    name_job.wrap.max_rows = 1;
                    name_job.wrap.break_anywhere = true;
                    name_job.wrap.overflow_character = Some('\u{2026}');
                    let name_g = row_p.layout_job(name_job);
                    row_p.galley(egui::pos2(sq.right() + 8.0, row_rect.center().y - name_g.size().y / 2.0), name_g, theme::TEXT);
                    if row_resp.clicked() && can_jump {
                        clicked_ms = pos_ms;
                    }
                }
                if let Some(ms) = clicked_ms {
                    let target_secs = (ms / 1000.0).max(0.0);
                    self.panel_glide.shown = target_secs;
                    self.panel_glide.raw = target_secs;
                    if self.editor == Some(uid) {
                        self.ed.head_ms = ms.max(0.0);
                    }
                    if self.pre.uid == Some(uid) {
                        self.pre.seek_or_queue(target_secs);
                        if !self.pre.playing() && !self.pre.loading() {
                            self.pre.resume();
                        }
                    } else if let Ok(l) = &self.library {
                        self.pre.play(&l.handle, uid, track_path_str.clone(), title_str.to_string());
                        self.pre.seek_or_queue(target_secs);
                    }
                }
                ui.add_space(8.0);
            }
        }
        // key / value
        let kv = |ui: &mut egui::Ui, k: &str, v: RichText| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(110.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                });
                // a long value (an import's file path) is cut with an ellipsis, so it cannot widen the panel
                ui.add(egui::Label::new(v).truncate());
            });
        };
        if let Some(g) = r.genre.as_ref().filter(|g| !g.trim().is_empty()) {
            kv(ui, "Genre", RichText::new(g.as_str()).size(12.0).color(theme::TEXT));
        }
        let n = r.rating.unwrap_or(0).clamp(0, 5) as usize;
        let mut stars = egui::text::LayoutJob::default();
        let f = egui::FontId::proportional(12.0);
        if n > 0 {
            stars.append(&"\u{2605}".repeat(n), 0.0, egui::TextFormat::simple(f.clone(), Color32::from_rgb(0xE3, 0xA2, 0x4A)));
        }
        stars.append(&"\u{2606}".repeat(5 - n), 0.0, egui::TextFormat::simple(f, theme::GREY));
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(110.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(RichText::new("Rating").size(12.0).color(theme::GREY));
            });
            ui.label(stars);
        });
        if let Some(d) = r.date_added {
            kv(ui, "Added", RichText::new(day_month(d)).size(12.0).color(theme::TEXT));
        }
        if self.panel_source.as_ref().map_or(true, |(u, _)| *u != uid) {
            let s = self.library.as_ref().ok().and_then(|l| crate::lib_facts::source_of(&l.dir.join(crate::library::DB_NAME), uid));
            self.panel_source = Some((uid, s));
        }
        {
            // the row is always there: the import it came from, or Crate itself when the song was added here
            let src = self.panel_source.as_ref().and_then(|(_, s)| s.clone()).unwrap_or_else(|| "Crate".to_string());
            kv(ui, "Source", RichText::new(src).size(12.0).color(theme::TEXT));
        }
        if let Some(path) = r.path.as_deref().filter(|p| !p.is_empty()) {
            let found = file_found(&mut self.files, r.uid, path);
            kv(ui, "File", if found { RichText::new("found, unchanged").size(12.0).color(theme::OK_TEXT) } else { RichText::new("File missing").size(12.0).color(Color32::from_rgb(0xF2, 0x8B, 0x82)) });
        }
        // Detected phrase structure markers (Intro, Build, Drop, Breakdown, Outro) + Mashup compatibility badge
        let show_inspector_extras = self.shot.is_none() || std::env::var_os("CRATE_SHOT_COMPAT").is_some();
        if show_inspector_extras {
            let phrases: Vec<crate::analysis::PhraseMarker> = if let Ok(l) = &self.library {
                let ph_id = egui::Id::unique(("panel-phrases", uid));
                ui.ctx().data_mut(|d| {
                    if let Some(cached) = d.get_temp::<Vec<crate::analysis::PhraseMarker>>(ph_id) {
                        cached
                    } else {
                        let loaded = crate::analysis::phrases_of(&l.dir.join(crate::library::DB_NAME), uid);
                        d.insert_temp(ph_id, loaded.clone());
                        loaded
                    }
                })
            } else {
                Vec::new()
            };
            if !phrases.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(110.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Phrases").size(12.0).color(theme::GREY));
                    });
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for ph in &phrases {
                        let rgb = ph.kind.cue_colour();
                        let col = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                        egui::Frame::new()
                            .fill(col.gamma_multiply(0.16))
                            .stroke(egui::Stroke::new(1.0, col.gamma_multiply(0.65)))
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(ph.kind.short_label()).size(10.0).color(col))
                                    .on_hover_text(format!("{} ({})", ph.kind.label(), clock(ph.start_ms / 1000.0)));
                            });
                    }
                });
            }
            if let (Some(bpm), Some(key)) = (r.bpm.filter(|b| *b > 0.0), r.key.as_deref().filter(|k| !k.trim().is_empty())) {
                let mut ref_target: Option<(String, f64, String, Vec<u8>)> = super::mashup_page::active_seed()
                    .filter(|(_, suid, _, _)| *suid != uid)
                    .map(|(title, _, sb, sk)| (title, sb, sk, Vec::new()));
                if ref_target.is_none() {
                    if let Some(pu) = self.pre.uid.filter(|pu| *pu != uid) {
                        if let Some(pr) = self.table.rows.iter().find(|row| row.uid == pu) {
                            if let (Some(pb), Some(pk)) = (pr.bpm.filter(|b| *b > 0.0), pr.key.as_deref()) {
                                ref_target = Some((pr.title.clone().unwrap_or_else(|| "Playing".into()), pb, pk.to_string(), Vec::new()));
                            }
                        }
                    }
                }
                if ref_target.is_none() {
                    if let Ok(l) = &self.library {
                        let rows = crate::related::cached_rows(&l.handle);
                        if let Some(best) = crate::related::suggest(&rows, &uid, bpm, key, 1).into_iter().next() {
                            ref_target = Some((best.title, best.bpm, best.key, Vec::new()));
                        }
                    }
                }
                if let Some((ref_title, ref_bpm, ref_key, ref_bars)) = ref_target {
                    if let Some(compat) = crate::mashup::score_metadata_compatibility(bpm, key, bars_slice, ref_bpm, &ref_key, &ref_bars) {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(egui::vec2(110.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new("Compatibility").size(12.0).color(theme::GREY));
                            });
                            super::mashup_page::compat_badge_ui(ui, &compat, Some(&ref_title));
                        });
                    }
                }
            }
        }
    }

    /// The collapsed panel (a 40 px strip): the expand button and the vertical label.
    pub(super) fn track_panel_collapsed_ui(&mut self, ui: &mut egui::Ui) {
        self.track_panel_collapsed_ui_for("Selected track", ui);
    }

    pub(super) fn track_panel_collapsed_ui_for(&mut self, label: &str, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            if ui.button("\u{2039}").on_hover_text("Expand panel (Ctrl+B)").clicked() {
                if self.page == super::Page::Library && self.sel_row.is_none() {
                    self.empty_panel_open = true;
                } else {
                    self.toggle_panel();
                }
            }
        });
        let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.0), theme::GREY);
        let rect = ui.max_rect();
        let pos = egui::pos2(rect.center().x - galley.size().y / 2.0, rect.top() + 56.0 + galley.size().x);
        ui.painter().add(egui::epaint::TextShape::new(pos, galley, theme::GREY).with_angle(-std::f32::consts::FRAC_PI_2));
    }

    /// Compact empty-state rail when no track is selected and the user expanded the hint drawer.
    pub(super) fn track_panel_empty_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SELECTED TRACK").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel").clicked() {
                    self.empty_panel_open = false;
                }
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Select a track to inspect waveform, cues, and file info.").size(12.0).color(theme::GREY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_in_milliseconds_reads_as_day_and_month() {
        assert_eq!(day_month(0), "1 Jan");
        assert_eq!(day_month(1_699_574_400_000), "10 Nov", "10 Nov 2023");
        assert_eq!(day_month(1_709_164_800_000), "29 Feb", "a leap day");
    }

    #[test]
    fn playback_fraction_and_seek_clamps_within_waveform_bounds() {
        assert_eq!(playback_fraction(30.0, Some(120.0)), Some(0.25));
        assert_eq!(playback_fraction(150.0, Some(120.0)), Some(1.0));
        assert_eq!(playback_fraction(10.0, None), None);
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 0.0), egui::pos2(210.0, 50.0));
        assert_eq!(seek_seconds_at(110.0, rect, 200.0), Some(100.0));
        assert_eq!(seek_seconds_at(0.0, rect, 200.0), Some(0.0));
        assert_eq!(seek_seconds_at(300.0, rect, 200.0), Some(200.0));
    }

    #[test]
    fn clicking_saved_cue_in_side_panel_jumps_playhead_to_cue_time() {
        let dir = std::env::temp_dir().join(format!("crate-panel-cue-jump-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let h = app.library.as_ref().ok().expect("library").handle.clone();
        let run = h.begin_import(combine_library::Role::Prep, "t", "synthetic").unwrap();
        let path = dir.join("song.wav").display().to_string();
        h.import_records(
            combine_library::Role::Prep,
            run,
            vec![combine_library::api::ImportRecord {
                title: "Cue Test".into(),
                artist: "Artist".into(),
                path: path.clone(),
                length_s: Some(240.0),
                cues: vec![combine_library::api::ImportCue {
                    kind: "cue".into(),
                    slot: Some(0),
                    name: "First drop".into(),
                    pos_ms: 64_000.0,
                    len_ms: None,
                }],
                ..Default::default()
            }],
        )
        .unwrap();
        let uid = h.find_by_path(&path).unwrap().expect("in");
        app.table.reload_keep(&crate::table::LibrarySource(h));
        app.sel_row = Some(uid);
        app.editor = Some(uid);
        app.pre.uid = Some(uid);

        let run_frame = |app: &mut CrateApp, events: Vec<egui::Event>| {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(340.0, 800.0)));
            input.events = events;
            let mut out = ctx.run_ui(input, |ui| {
                egui::Panel::right("panel").exact_size(340.0).show(ui, |ui| {
                    app.track_panel_ui(ui);
                });
            });
            out.textures_delta.clear();
            out
        };

        // First frame caches panel_cues and lays out the cue row
        let out = run_frame(&mut app, vec![]);
        let mut click_pos = None;
        for cs in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                if t.galley.text() == "First drop" {
                    click_pos = Some(t.pos + egui::vec2(10.0, 6.0));
                }
            }
        }
        let pos = click_pos.expect("saved cue row rendered in right panel");
        run_frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
            ],
        );

        assert!((app.panel_glide.shown - 64.0).abs() < 0.01, "side panel playhead jumped to 64s, got {}", app.panel_glide.shown);
        assert!((app.ed.head_ms - 64_000.0).abs() < 1.0, "editor head jumped to 64000ms, got {}", app.ed.head_ms);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn library_inspector_renders_phrase_badges_and_compatibility_badge() {
        let dir = std::env::temp_dir().join(format!("crate-panel-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let h = app.library.as_ref().ok().expect("library").handle.clone();
        let run = h.begin_import(combine_library::Role::Prep, "t", "synthetic").unwrap();
        let p1 = dir.join("track1.wav").display().to_string();
        let p2 = dir.join("track2.wav").display().to_string();
        h.import_records(
            combine_library::Role::Prep,
            run,
            vec![
                combine_library::api::ImportRecord {
                    title: "Seed Track".into(),
                    artist: "Artist A".into(),
                    bpm: Some(124.0),
                    key: "8A".into(),
                    path: p1.clone(),
                    length_s: Some(240.0),
                    ..Default::default()
                },
                combine_library::api::ImportRecord {
                    title: "Partner Track".into(),
                    artist: "Artist B".into(),
                    bpm: Some(124.0),
                    key: "9A".into(),
                    path: p2.clone(),
                    length_s: Some(240.0),
                    ..Default::default()
                },
            ],
        )
        .unwrap();
        let uid1 = h.find_by_path(&p1).unwrap().expect("in1");
        h.run_write(combine_library::Role::Background, move |b| {
            let rev = b.next_rev()?;
            let tx = b.tx();
            let id1: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&uid1[..]], |r| r.get(0)).unwrap();
            tx.execute(
                "INSERT INTO analysis(record, kind, algorithm, source, result, edited, locked, made_at, rev) VALUES (?1, 'phrases', 'harvesta-analysis-1', 'computed', 'Intro@0-30000:0.90;Build@30000-60000:0.85;Drop@60000-120000:0.92;Breakdown@120000-180000:0.80;Outro@180000-240000:0.75', 0, 0, 1000, ?2)",
                rusqlite::params![id1, rev],
            ).unwrap();
            Ok(combine_library::Progress::Done)
        }).unwrap();
        crate::related::forget();
        app.table.reload_keep(&crate::table::LibrarySource(h));
        app.sel_row = Some(uid1);

        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(340.0, 900.0)));
        let mut out = ctx.run_ui(input, |ui| {
            egui::Panel::right("panel").exact_size(340.0).show(ui, |ui| {
                app.track_panel_ui(ui);
            });
        });
        out.textures_delta.clear();
        let mut texts = Vec::new();
        for cs in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        assert!(texts.iter().any(|t| t == "Phrases"), "missing Phrases row: {texts:?}");
        assert!(texts.iter().any(|t| t == "DRP"), "missing Drop phrase badge: {texts:?}");
        assert!(texts.iter().any(|t| t == "Compatibility"), "missing Compatibility row: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("% Clean") && t.contains("Partner Track")), "missing compatibility badge: {texts:?}");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn right_panel_stays_340px_with_long_compatibility_partner_title() {
        let dir = std::env::temp_dir().join(format!("crate-panel-width-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let h = app.library.as_ref().ok().expect("library").handle.clone();
        let run = h.begin_import(combine_library::Role::Prep, "t", "synthetic").unwrap();
        let p1 = dir.join("track1.wav").display().to_string();
        let p2 = dir.join("track2.wav").display().to_string();
        h.import_records(
            combine_library::Role::Prep,
            run,
            vec![
                combine_library::api::ImportRecord {
                    title: "Always Wish I Didnt Miss You (Glenn-D Underground Vocal)".into(),
                    artist: "Tasha LaRae, DJ Spen, John Morales".into(),
                    bpm: Some(124.0),
                    key: "8A".into(),
                    path: p1.clone(),
                    length_s: Some(385.0),
                    ..Default::default()
                },
                combine_library::api::ImportRecord {
                    title: "A Very Long Compatible Partner Track Title That Must Ellipsize Inside Badge".into(),
                    artist: "Partner Artist".into(),
                    bpm: Some(124.0),
                    key: "9A".into(),
                    path: p2.clone(),
                    length_s: Some(240.0),
                    ..Default::default()
                },
            ],
        )
        .unwrap();
        let uid1 = h.find_by_path(&p1).unwrap().expect("in1");
        crate::related::forget();
        app.table.reload_keep(&crate::table::LibrarySource(h));
        app.sel_row = Some(uid1);

        let mut panel_rect = egui::Rect::NOTHING;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 800.0)));
        let mut out = ctx.run_ui(input, |ui| {
            panel_rect = egui::Panel::right("details")
                .exact_size(340.0)
                .show(ui, |ui| {
                    app.track_panel_ui(ui);
                })
                .response
                .rect;
            egui::CentralPanel::default().show(ui, |_ui| {});
        });
        out.textures_delta.clear();
        assert!(
            (panel_rect.width() - 340.0).abs() <= 1.0 && (panel_rect.left() - 1100.0).abs() <= 1.0,
            "right panel shrunk/shifted due to overflow: rect={panel_rect:?}"
        );
        let mut header_left = None;
        for cs in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                if t.galley.text() == "SELECTED TRACK" {
                    header_left = Some(t.pos.x);
                }
            }
        }
        let hl = header_left.expect("SELECTED TRACK header rendered");
        assert!(
            hl >= panel_rect.left(),
            "SELECTED TRACK header ({hl}) clipped left of panel ({})",
            panel_rect.left()
        );
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
