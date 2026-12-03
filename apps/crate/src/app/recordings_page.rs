//! Q-54: the Recordings tab of the Library (Recordings board, canvas v51). Crate has no recordings catalogue yet (no list, lengths, dates, places or
//! found tracklists), so the list, the tracklist (and its four buttons) and the Date / Place / Length / Tracks found / Format rows are hidden until they
//! have data. What is drawn: the Tracks | Recordings | Sounds tabs, the "Recordings" list heading, and the "Recording" panel with its fixed line.
//! There is no Sounds page (no board).
use super::{CrateApp, Page};
use crate::recordings::{self, Rec};
use crate::theme;
use eframe::egui::{self, RichText};
use std::sync::Mutex;

/// The catalogue shown (scanned when the page is first drawn and again on Recordings tab clicks) and the row picked.
static CAT: Mutex<Option<(Vec<Rec>, Option<usize>)>> = Mutex::new(None);

fn with_cat<R>(dir: &std::path::Path, f: impl FnOnce(&mut Vec<Rec>, &mut Option<usize>) -> R) -> R {
    let mut g = CAT.lock().unwrap();
    let c = g.get_or_insert_with(|| if fixture() { (sample(), Some(0)) } else { (recordings::scan(dir), None) });
    f(&mut c.0, &mut c.1)
}

/// CRATE_SHOT_RECORDINGS=1 (test renders only): the board's three recordings, the first one picked, with its five sample tracks
fn fixture() -> bool {
    std::env::var_os("CRATE_SHOT_RECORDINGS").is_some() && std::env::var_os("CRATE_SHOT_PAGE_RECORDINGS").is_some()
}

fn sample() -> Vec<Rec> {
    [("Sample venue", 1_795_305_600u64, 3 * 3600 + 12 * 60 + 40), ("Sample club", 1_794_700_800, 2 * 3600 + 5 * 60 + 10), ("rehearsal", 1_794_096_000, 48 * 60 + 22)]
        .into_iter()
        .map(|(n, when, seconds)| Rec { path: std::path::PathBuf::from(format!("{n}.wav")), when, seconds, format: "WAV 24-bit".into() })
        .collect()
}

fn picked(dir: &std::path::Path) -> Option<Rec> {
    with_cat(dir, |l, s| s.and_then(|i| l.get(i).cloned()))
}

impl CrateApp {
    /// The 64 px header bar of the main area with the title.
    pub(super) fn recordings_ui(&mut self, ui: &mut egui::Ui) {
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title_g = ui.painter().layout_no_wrap("Recordings".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let title_w = title_g.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title_g.size().y / 2.0), title_g, theme::TEXT);
        // REC-011: the sub line sits inline after the title; it names the recording (date, file name, length: Harvesta writes no place)
        let pick = picked(&self.dir);
        let sub = pick.as_ref().map(|r| format!("Tracklist \u{00B7} {}", recordings::label(r))).unwrap_or_else(|| "Tracklist".to_string());
        // EMP-019: the sub line stops where the buttons begin (the four buttons take about 580 px), it never runs under them
        let sub_clip = egui::Rect::from_min_max(head.min, egui::pos2((head.right() - 24.0 - 590.0).max(head.left() + 24.0 + title_w + 14.0 + 60.0), head.bottom()));
        ui.painter().with_clip_rect(sub_clip).text(egui::pos2(head.left() + 24.0 + title_w + 14.0, head.center().y + 2.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(12.0), theme::GREY);
        // REC-012: the four buttons are right-aligned in the title row, in the board's order; none has a tracklist to work on yet, so they are dimmed
        ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(egui::pos2(head.left() + 24.0, head.top() + 16.0), egui::pos2(head.right() - 24.0, head.bottom() - 16.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            // EMP-019: in a narrow window the buttons that do not fit beside the title are left out (rightmost kept), never drawn over it
            let room = head.width() - 48.0 - title_w - 14.0 - 90.0;
            let mut used = 0.0;
            for (i, t) in ["Open in editor", "Save .cue sheet", "Export as MP3 for sharing", "Make a playlist from it"].into_iter().enumerate().collect::<Vec<_>>().into_iter().rev() {
                used += t.chars().count() as f32 * 7.0 + 34.0;
                if used > room {
                    continue;
                }
                let mut b = egui::Button::new(RichText::new(t).size(13.0)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0));
                if i == 3 {
                    b = b.fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE));
                }
                ui.add_enabled(false, b);
            }
        });
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 24.0);
                ui.add_space(12.0);
                // REC-013: the waveform panel, 90 px high; the bars come with the recording's audio
                let (wave, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
                ui.painter().rect_filled(wave, 6.0, theme::BOARD_BAR);
                ui.painter().rect_stroke(wave, 6.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                if pick.is_some() {
                    // about 190 bars; the recording's real waveform is not read yet, so a fixed dimmed shape stands in for it (no source data yet)
                    let n = 190;
                    let bw = (wave.width() - 24.0) / n as f32;
                    for i in 0..n {
                        let h = 10.0 + 60.0 * (((i * 37 % 29) as f32) / 29.0) * (0.4 + 0.6 * ((i as f32 / 13.0).sin().abs()));
                        let x = wave.left() + 12.0 + i as f32 * bw;
                        ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(x + bw / 2.0, wave.center().y), egui::vec2((bw - 1.0).max(1.0), h)), 0.0, egui::Color32::from_rgb(0x4C, 0x9A, 0xFF));
                    }
                }
                ui.add_space(20.0);
                // REC-014: the tracklist's columns (Time 100 px, Title, Artist, Key 80 px); rows need a tracklist
                // the header and the rows are painted at fixed columns: Time 100 px, Title and Artist share the rest, Key 80 px
                let row = |ui: &mut egui::Ui, h: f32, cells: [(String, f32, egui::Color32); 4]| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
                    let w = r.width() - 2.0;
                    let mut x = r.left() + 1.0 + 8.0;
                    for (i, (txt, size, col)) in cells.into_iter().enumerate() {
                        let cw = match i { 0 => 100.0, 2 => 404.0, 3 => 80.0, _ => w - 584.0 };
                        ui.painter().with_clip_rect(egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(cw - 8.0, h))).text(egui::pos2(x, r.center().y), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(size), col);
                        x += cw;
                    }
                };
                let card_bg = ui.painter().add(egui::Shape::Noop);
                let card_top = ui.cursor().top(); ui.spacing_mut().item_spacing.y = 0.0;
                let head_h = 33.0;
                row(ui, head_h, [("Time".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)), ("Title".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)), ("Artist".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)), ("Key".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0))]);
                if fixture() && pick.is_some() {
                    // the board's five tracks (sample data of the test render only)
                    for (time, n, key) in [("00:00", 1, "8A"), ("06:41", 2, "9A"), ("13:50", 3, "8A"), ("19:55", 7, "7A"), ("26:40", 10, "9B")] {
                        row(ui, 33.0, [(time.to_string(), 13.0, theme::TEXT), (format!("Sample track {n:02}"), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)), (format!("Artist {n:02}"), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)), (key.to_string(), 13.0, theme::GREY)]);
                    }
                } else {
                    super::empty_state::empty_box(ui, "Select a recording to see its tracks");
                }
                if fixture() && pick.is_some() {
                    let card = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), card_top), egui::pos2(ui.max_rect().right(), ui.cursor().top()));
                    let band = egui::Rect::from_min_size(card.min, egui::vec2(card.width(), head_h));
                    ui.painter().set(card_bg, egui::Shape::Vec(vec![
                        egui::Shape::rect_filled(card, 8.0, theme::BOARD_PANEL),
                        egui::Shape::rect_filled(band, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, theme::BOARD_RAISE),
                        egui::Shape::rect_stroke(card, 8.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside),
                    ]));
                }
            });
        });
    }

    /// The left column of the Recordings tab: the tabs (Tracks goes back to the track list) and the "Recordings" list heading.
    pub(super) fn recordings_list_ui(&mut self, ui: &mut egui::Ui) {
        self.library_tabs_ui(ui, true);
        ui.add_space(8.0);
        ui.label(RichText::new("RECORDINGS").size(11.0).color(theme::GREY));
        ui.add_space(6.0);
        // REC-008..010: one row per WAV in <library>\Recordings, newest first; none: the empty box (EmptyStates board)
        let rows: Vec<(String, String, bool)> = with_cat(&self.dir, |l, s| l.iter().enumerate().map(|(i, r)| (recordings::label(r), recordings::length_text(r.seconds), *s == Some(i))).collect());
        if rows.is_empty() {
            super::empty_state::empty_box(ui, "No recordings yet");
        }
        let mut click = None;
        for (i, (name, len, on)) in rows.iter().enumerate() {
            let (rr, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 27.0), egui::Sense::click());
            ui.add_space(1.0);
            if *on {
                ui.painter().rect_filled(rr, 6.0, egui::Color32::from_rgb(0x1D, 0x2A, 0x3D));
            } else if resp.hovered() {
                ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
            }
            let ink = if *on { egui::Color32::WHITE } else { egui::Color32::from_rgb(0xD6, 0xD8, 0xDC) };
            ui.painter().text(egui::pos2(rr.left() + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, "\u{25CF}", egui::FontId::proportional(13.0), ink);
            let ng = ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(13.0), ink);
            let nw = ng.size().x;
            ui.painter().galley(egui::pos2(rr.left() + 30.0, rr.center().y - ng.size().y / 2.0), ng, ink);
            ui.painter().text(egui::pos2(rr.left() + 30.0 + nw + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, len, egui::FontId::proportional(12.0), theme::GREY);
            if resp.clicked() {
                click = Some(i);
            }
        }
        if let Some(i) = click {
            with_cat(&self.dir, |_, s| *s = Some(i));
        }
    }

    /// The Tracks | Recordings | Sounds tabs; `recordings` says which one is on. Sounds has no board: dimmed, no action.
    pub(super) fn library_tabs_ui(&mut self, ui: &mut egui::Ui, recordings: bool) {
        let on = |t: &str| egui::Button::new(RichText::new(t).size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(6.0);
        // LIB-007: the board draws the two unselected buttons with no fill ("background:none"), not dimmed
        let off = |t: &str| egui::Button::new(RichText::new(t).size(12.0)).fill(egui::Color32::TRANSPARENT).corner_radius(6.0);
        // on the Recordings tab the three buttons are equal and fill the column
        let w = (ui.available_width() - 12.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let size = egui::vec2(w, 0.0);
            if ui.add(if recordings { off("Tracks").min_size(size) } else { on("Tracks").min_size(size) }).clicked() {
                self.page = Page::Library;
            }
            if ui.add(if recordings { on("Recordings").min_size(size) } else { off("Recordings").min_size(size) }).clicked() {
                self.page = Page::Recordings;
            }
            // the Sounds shelf has no page of its own yet: the button is drawn as the board has it and stays on the current tab
            let _ = ui.add(off("Sounds").min_size(size));
        });
    }

    /// The right panel: "Recording" with its collapse button and the fixed drag line.
    pub(super) fn recording_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("RECORDING").size(10.5).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)").clicked() {
                    self.toggle_panel();
                }
            });
        });
        ui.add_space(8.0);
        if let Some(r) = picked(&self.dir) {
            // REC-022: what the file itself tells (Place and Tracks found need a tracklist Harvesta does not write)
            egui::Grid::new("rec_facts").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                for (k, v) in [("Date", recordings::date_text(r.when)), ("Place", if fixture() { "Sample venue".to_string() } else { "\u{2013}".to_string() }), ("Length", recordings::length_text(r.seconds)), ("Tracks found", if fixture() { "41 of 44".to_string() } else { "\u{2013}".to_string() }), ("Format", r.format.clone())] {
                    ui.label(RichText::new(k).size(11.5).color(theme::GREY));
                    ui.label(RichText::new(v).size(12.0));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        }
        ui.label(RichText::new("Drag a recording onto a Remix Deck in Harvesta, or into Forage.").size(12.0).color(theme::GREY));
    }
}
