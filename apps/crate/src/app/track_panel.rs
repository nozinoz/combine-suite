//! Q-21c: the right-hand "Selected track" panel of the approved Library board, built from the selected song's real data. It has no MyTag, tag
//! group or "Filter by tag" (those left it); what Crate cannot show yet is drawn dimmed, never as a live control.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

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
        // Sleeve + sliding vinyl visual (33⅓ RPM when playing), metadata shifted below
        let playing = self.play.is_some();
        let stage_h = 116.0;
        let (stage_rect, stage_resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), stage_h), egui::Sense::click());
        let sleeve_sz: f32 = 104.0;
        let disc_r: f32 = 50.0;
        let gap: f32 = 14.0;
        let total_w = (sleeve_sz + gap + disc_r * 2.0).min(stage_rect.width());
        let left_x = stage_rect.center().x - total_w / 2.0;
        let sleeve_rect = egui::Rect::from_min_size(egui::pos2(left_x, stage_rect.top() + (stage_h - sleeve_sz) / 2.0), egui::vec2(sleeve_sz, sleeve_sz));
        let disc_center = egui::pos2(sleeve_rect.right() + gap + disc_r, sleeve_rect.center().y);

        let p = ui.painter();
        // Vinyl disc (behind sleeve on the left, sliding out to the right)
        p.circle_filled(disc_center + egui::vec2(0.0, 2.0), disc_r, Color32::from_black_alpha(90));
        p.circle_filled(disc_center, disc_r, Color32::from_rgb(16, 16, 18));
        for gr in [49.0, 44.0, 39.0, 34.0, 29.0, 24.0] {
            p.circle_stroke(disc_center, gr, egui::Stroke::new(0.8, Color32::from_rgb(34, 34, 38)));
        }
        let angle = if playing {
            ctx.request_repaint();
            (ui.input(|i| i.time) * (100.0 / 3.0 / 60.0) * std::f64::consts::TAU) as f32
        } else {
            0.0
        };
        // Subtle rotating sheen & center label (33⅓ RPM)
        let sheen_dir = egui::vec2(angle.cos(), angle.sin());
        p.line_segment([disc_center + sheen_dir * 21.0, disc_center + sheen_dir * (disc_r - 3.0)], egui::Stroke::new(1.5, Color32::from_white_alpha(26)));
        p.line_segment([disc_center - sheen_dir * 21.0, disc_center - sheen_dir * (disc_r - 3.0)], egui::Stroke::new(1.5, Color32::from_white_alpha(26)));
        p.circle_filled(disc_center, 18.0, Color32::from_rgb(235, 227, 210));
        p.circle_stroke(disc_center, 17.5, egui::Stroke::new(1.0, Color32::from_black_alpha(40)));
        p.circle_filled(disc_center + sheen_dir * 11.0, 1.8, Color32::from_rgb(180, 140, 45));
        p.circle_filled(disc_center, 3.2, Color32::from_rgb(29, 28, 26));

        // Record sleeve (on top of the left half of the disc)
        p.rect_filled(sleeve_rect.translate(egui::vec2(0.0, 2.0)), 6.0, Color32::from_black_alpha(95));
        p.rect_filled(sleeve_rect, 6.0, theme::BOARD_RAISE);
        p.text(sleeve_rect.center(), egui::Align2::CENTER_CENTER, "art", egui::FontId::proportional(11.0), theme::GREY);
        let has_cover = matches!(self.covers.get(&ctx, r.uid, r.path.as_deref()), Some(Some(_)));
        if let Some(Some(tex)) = self.covers.get(&ctx, r.uid, r.path.as_deref()) {
            let ts = tex.size_vec2();
            let s = (sleeve_sz / ts.x).max(sleeve_sz / ts.y);
            let (vw, vh) = (sleeve_sz / s / ts.x, sleeve_sz / s / ts.y);
            let uv = egui::Rect::from_min_max(egui::pos2((1.0 - vw) / 2.0, (1.0 - vh) / 2.0), egui::pos2((1.0 + vw) / 2.0, (1.0 + vh) / 2.0));
            p.image(tex.id(), sleeve_rect, uv, Color32::WHITE);
        }
        p.rect_stroke(sleeve_rect, 6.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
        if stage_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if self.play.is_some() {
                self.play = None;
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
        // opens the Editor over the Library (Q-55)
        let (eb, eresp) = ui.allocate_exact_size(egui::vec2(150.0_f32.min(ui.available_width()), 24.0), egui::Sense::click());
        ui.painter().rect_filled(eb, 6.0, theme::BOARD_RAISE);
        ui.painter().rect_stroke(eb, 6.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
        ui.painter().text(eb.center(), egui::Align2::CENTER_CENTER, "Edit grid and cues", egui::FontId::proportional(11.5), theme::TEXT);
        if eresp.clicked() {
            self.editor = Some(r.uid);
        }
        ui.add_space(10.0);
        // the waveform preview (64 px): 90 thin bars, the first 30 blue and the rest lighter; with no analysis yet the bars are drawn flat and dim
        if self.panel_wave.as_ref().map_or(true, |(u, w)| *u != uid || (w.is_empty() && self.analysis.as_ref().map_or(false, |a| a.progress.done.load(std::sync::atomic::Ordering::Relaxed) > 0))) {
            let w = self.library.as_ref().ok().map(|l| crate::analysis::overview_of(&l.dir.join(crate::library::DB_NAME), uid)).unwrap_or_default();
            // test renders only: CRATE_SHOT_PANEL_WAVE=1 gives the preview 90 bars (LIB-068)
            let w = if self.shot.is_some() && std::env::var_os("CRATE_SHOT_PANEL_WAVE").is_some() { (0..crate::analysis::BARS).map(|i| (60.0 + 150.0 * ((i as f32 / 6.0).sin() * 0.5 + 0.5)) as u8).collect() } else { w };
            self.panel_wave = Some((uid, w));
        }
        let (wf, wfr) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        wfr.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Waveform preview"));
        ui.painter().rect_filled(wf, 8.0, theme::BOARD_RAISE.gamma_multiply(0.5));
        ui.painter().rect_stroke(wf, 8.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
        {
            let bars: Vec<u8> = self.panel_wave.as_ref().map(|(_, w)| w.clone()).unwrap_or_default();
            let inner = wf.shrink2(egui::vec2(8.0, 8.0));
            let step = inner.width() / crate::analysis::BARS as f32;
            for i in 0..crate::analysis::BARS {
                let h = bars.get(i).map_or(2.0, |v| (*v as f32 / 255.0 * inner.height()).max(2.0));
                let col = if bars.is_empty() { theme::LINE2 } else if i < 30 { theme::ACCENT } else { theme::ACCENT_LINE };
                let x = inner.left() + step * (i as f32 + 0.5);
                ui.painter().line_segment([egui::pos2(x, inner.center().y - h / 2.0), egui::pos2(x, inner.center().y + h / 2.0)], egui::Stroke::new((step * 0.55).max(1.0), col));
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
                for c in cues.iter().take(16) {
                    let tag = match (c.slot, c.kind.to_lowercase().contains("loop")) {
                        (_, true) => "L".to_string(),
                        (Some(s), _) => (s + 1).to_string(),
                        _ => String::new(),
                    };
                    let name = if c.name.trim().is_empty() { c.kind.clone() } else { c.name.clone() };
                    // a cue the user made here has frames only; one imported has the source's milliseconds
                    let time = c.pos_ms.or(c.pos_frames.map(|f| f as f64 / 44.1)).map(|m| clock(m / 1000.0)).unwrap_or_default();
                    // LIB-070: rows 30 px; chips blue, green, amber, purple by slot (as the Editor's flags), a loop purple
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let (sq, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                        let rgb = if tag == "L" { 0xB98CF5 } else { crate::cue_edit::SWATCHES[c.slot.unwrap_or(0).max(0) as usize % 6] };
                        let fill = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                        ui.painter().rect_filled(sq, 4.0, fill);
                        ui.painter().text(sq.center(), egui::Align2::CENTER_CENTER, &tag, egui::FontId::proportional(11.0), Color32::from_rgb(0x10, 0x12, 0x16));
                        ui.label(RichText::new(name).size(12.0).color(theme::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(time).size(11.0).color(theme::GREY));
                        });
                    });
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
    }

    /// The collapsed panel (a 40 px strip): the expand button and the vertical label.
    pub(super) fn track_panel_collapsed_ui(&mut self, ui: &mut egui::Ui) {
        self.track_panel_collapsed_ui_for("Selected track", ui);
    }

    pub(super) fn track_panel_collapsed_ui_for(&mut self, label: &str, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            if ui.button("\u{2039}").on_hover_text("Expand panel (Ctrl+B)").clicked() {
                self.toggle_panel();
            }
        });
        let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.0), theme::GREY);
        let rect = ui.max_rect();
        let pos = egui::pos2(rect.center().x - galley.size().y / 2.0, rect.top() + 56.0 + galley.size().x);
        ui.painter().add(egui::epaint::TextShape::new(pos, galley, theme::GREY).with_angle(-std::f32::consts::FRAC_PI_2));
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
}
