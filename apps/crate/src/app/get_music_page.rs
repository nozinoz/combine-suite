//! Q-53: the Get music page (GetMusic board, canvas v51), built from the board's strings. Crate has no Soulseek connection, search results, downloads or
//! want list yet, so every part that needs that data is hidden or drawn inert: no result or download rows (and so no right-click menus), no
//! "Soulseek: connected" pill (nothing is connected), and no "Streaming" card ("Connect (later)" is not built). The counts shown are the real ones (0).
//! The buttons that need an engine are dimmed and do nothing.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, RichText};

const SEARCH_COLS: [(&str, f32); 8] = [("File", 0.0), ("Format", 80.0), ("Quality", 110.0), ("Size", 90.0), ("Length", 80.0), ("From", 130.0), ("Speed", 100.0), ("Check", 120.0)];
const DOWNLOAD_COLS: [(&str, f32); 6] = [("File", 0.0), ("From", 130.0), ("Size", 90.0), ("Progress", 260.0), ("Speed", 100.0), ("Status", 200.0)];

/// A column header row: the first column takes what the fixed ones leave.
fn header(ui: &mut egui::Ui, cols: &[(&str, f32)]) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::BOARD_BAR); // the board's filled table head
    let fixed: f32 = cols.iter().map(|c| c.1).sum();
    let mut x = r.left();
    for (i, (name, w)) in cols.iter().enumerate() {
        let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
        ui.painter().text(egui::pos2(x + 4.0, r.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(11.0), theme::GREY);
        x += w;
    }
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
}

impl CrateApp {
    /// The Inbox's new arrivals (read-only listing), looked at again every few seconds, not every frame.
    pub(super) fn arrivals(&self, ui: &egui::Ui) -> std::sync::Arc<Vec<crate::inbox::Arrival>> {
        let key = egui::Id::new("inbox-arrivals");
        if let Some((at, v)) = ui.data(|d| d.get_temp::<(std::time::Instant, std::sync::Arc<Vec<crate::inbox::Arrival>>)>(key)) {
            if at.elapsed() < std::time::Duration::from_secs(4) {
                return v;
            }
        }
        let mut v = match &self.library {
            Ok(l) => {
                let since = l.handle.list_import_runs().ok().and_then(crate::last_import::latest).map_or(0, |li| li.finished_ms);
                crate::inbox::arrivals(&crate::inbox::dir(&l.dir), since)
            }
            Err(_) => Vec::new(),
        };
        if std::env::var_os("CRATE_SHOT_INBOX").is_some() {
            // test render: twelve sample arrivals like the board's
            v = (1..=12).map(|i| crate::inbox::Arrival { name: format!("Artist 12 - Sample track {i:02}.mp3"), size: 17_616_077 + i * 1_048_576, modified_ms: 1_795_784_520_000 - i as i64 * 60_000 }).collect();
        }
        let v = std::sync::Arc::new(v);
        ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), v.clone())));
        v
    }

    pub(super) fn get_music_ui(&mut self, ui: &mut egui::Ui) {
        let arrivals = self.arrivals(ui);
        let full = ui.available_rect_before_wrap();
        let side_w = 340.0;
        let main = egui::Rect::from_min_max(full.min, egui::pos2(full.right() - side_w, full.bottom()));
        let side = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);
        ui.painter().rect_filled(side, 0.0, theme::BOARD_PANEL);
        ui.painter().vline(side.left() + 0.5, side.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));

        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
            let (head, _) = ui.allocate_exact_size(egui::vec2(main.width(), 64.0), egui::Sense::hover());
            ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
            ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
            // the board: the title and its sentence on one line
            let tg = ui.painter().layout_no_wrap("Get music".to_string(), egui::FontId::proportional(22.0), theme::TEXT);
            let tw = tg.size().x;
            ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - tg.size().y / 2.0), tg, theme::TEXT);
            ui.painter().text(egui::pos2(head.left() + 24.0 + tw + 14.0, head.center().y), egui::Align2::LEFT_CENTER, "Everything lands in Inbox: new arrivals, analysed, for you to accept", egui::FontId::proportional(12.0), theme::GREY);
            let all = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 137.0, head.top() + 16.0), egui::vec2(137.0, 32.0));
            let list = egui::Rect::from_min_size(egui::pos2(all.left() - 8.0 - 151.0, head.top() + 16.0), egui::vec2(151.0, 32.0));
            super::gigs_page::btn(ui, list, "Add a list of songs\u{2026}", false, false);
            super::gigs_page::btn(ui, all, "Search all missing", false, false);

            // the two views, with their live counts (nothing is searched or downloading yet)
            ui.add_space(head.bottom() + 13.0 - ui.cursor().top());
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                ui.add_space(24.0);
                // one bordered segmented control
                egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(7.0).inner_margin(2.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let fixture_on = super::get_music_fixture::on() && arrivals.is_empty();
                    let counts = if fixture_on { (5, 5) } else { (0, arrivals.len()) };
                    for (i, t) in [format!("Search results \u{00B7} {}", counts.0), format!("Downloads \u{00B7} {}", counts.1)].iter().enumerate() {
                        let on = self.gm_tab == i as u8;
                        let b = egui::Button::new(RichText::new(t.as_str()).size(12.5).color(if on { theme::TEXT } else { theme::GREY })).fill(if on { theme::BOARD_RAISE } else { egui::Color32::TRANSPARENT }).corner_radius(5.0).min_size(egui::vec2(0.0, 26.0));
                        if ui.add(b).clicked() {
                            self.gm_tab = i as u8;
                        }
                    }
                });
                // GET-010/011 (fixture only: the wording is the board's own click wording)
                if super::get_music_fixture::on() && arrivals.is_empty() {
                    ui.add_space(12.0);
                    let note = if self.gm_tab == 0 { "Right-click a result for options (click a row on this board)" } else { "Right-click a download for options (click a row on this board). Options depend on its state." };
                    ui.label(RichText::new(note).size(11.5).color(theme::GREY));
                }
            });
            ui.add_space((head.bottom() + 59.0 - ui.cursor().top()).max(0.0));
            ui.painter().hline(main.x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(1.0);
            let fixture = super::get_music_fixture::on() && arrivals.is_empty();
            if fixture && self.gm_tab == 0 && self.gm_query.is_empty() {
                self.gm_query = "Sample track 12".to_string();
            }
            ui.add_space(15.0);
            if self.gm_tab == 0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0; // the gaps are the board's 12 px, nothing more
                    ui.add_space(24.0);
                    // the search box: a bordered input with the magnifier, holding the user's text
                    let bw = main.width() - 24.0 - 24.0 - 12.0 - 129.0 - 12.0 - 57.0 - (12.0 + 139.0);
                    let (bx, _) = ui.allocate_exact_size(egui::vec2(bw, 36.0), egui::Sense::hover());
                    ui.painter().rect(bx, 6.0, theme::BOARD_PANEL, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                    ui.painter().text(egui::pos2(bx.left() + 12.0, bx.center().y), egui::Align2::LEFT_CENTER, "\u{2315}", egui::FontId::proportional(14.0), theme::GREY);
                    ui.put(egui::Rect::from_min_max(egui::pos2(bx.left() + 32.0, bx.top() + 4.0), egui::pos2(bx.right() - 8.0, bx.bottom() - 4.0)), egui::TextEdit::singleline(&mut self.gm_query).frame(egui::Frame::NONE).desired_width(bw - 40.0).vertical_align(egui::Align::Center));
                    // the three controls sit at the board's x positions: 12 px after the input, 12 apart
                    let at = |x: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, bx.center().y - h / 2.0), egui::vec2(w, h));
                    let sb = at(bx.right() + 12.0, 129.0, 32.0);
                    super::gigs_page::btn(ui, sb, "Search Soulseek", true, false);
                    let fb = at(sb.right() + 12.0, 57.0, 32.0);
                    super::gigs_page::btn(ui, fb, "Filter", false, false);
                    let pill = at(fb.right() + 12.0, 139.0, 22.0);
                    if fixture {
                        // GET-012 (fixture only): the board's green "connected" pill
                        ui.painter().rect(pill, 11.0, theme::OK_FILL, egui::Stroke::new(1.0, theme::OK_LINE), egui::StrokeKind::Inside);
                        ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, "Soulseek: connected", egui::FontId::proportional(11.0), theme::OK_TEXT);
                    } else {
                        // EMP-017: empty state draws "Soulseek: not connected"
                        ui.painter().rect(pill, 11.0, theme::BOARD_PANEL, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                        ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, "Soulseek: not connected", egui::FontId::proportional(11.0), theme::GREY);
                    }
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(main.width() - 48.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        header(ui, &SEARCH_COLS);
                        if fixture {
                            // GET-014..024: the board's five sample results, the first selected; a click selects a row and opens its menu; a menu item closes it
                            let ctx = ui.ctx().clone();
                            let (sel, open) = super::get_music_fixture::state(&ctx, "gm-res");
                            let (rects, clicked) = super::get_music_fixture::results(ui, &SEARCH_COLS, sel);
                            let (sel, mut open) = super::get_music_fixture::step((sel, open), clicked, false);
                            if open {
                                let at = egui::pos2(rects[sel].left() + 396.0, rects[sel].top() + 20.0); // the board: 396 px in, 20 px down from the row top
                                let item = super::get_music_fixture::menu(&ctx, "gm-res-menu", at, "", &super::get_music_fixture::RESULT_MENU);
                                open = super::get_music_fixture::step((sel, open), None, item).1;
                            }
                            super::get_music_fixture::set_state(&ctx, "gm-res", (sel, open));
                        } else {
                            super::empty_state::empty_box(ui, "Search Soulseek for a song");
                        }
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(RichText::new("Files land in Inbox, where you accept them. Pauses while Harvesta is playing.").size(11.5).color(theme::GREY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(24.0);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(110.0, 26.0), egui::Sense::hover());
                        super::gigs_page::btn(ui, r, "Clear finished", false, false);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(80.0, 26.0), egui::Sense::hover());
                        super::gigs_page::btn(ui, r, "Pause all", false, false);
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(main.width() - 48.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        header(ui, &DOWNLOAD_COLS);
                        // CRATE_SHOT_FIXTURE (GET-027..031): the board's five sample rows, dimmed. They are NOT transfers: Crate has no Soulseek engine.
                        let fixture = arrivals.is_empty() && std::env::var_os("CRATE_SHOT_FIXTURE").is_some();
                        if fixture {
                            let blue = egui::Color32::from_rgb(0x4A, 0x9E, 0xFF);
                            let green = egui::Color32::from_rgb(0x5C, 0xC9, 0x8A);
                            let red = egui::Color32::from_rgb(0xE0, 0x5C, 0x5C);
                            let rows: [(&str, &str, &str, f32, &str, &str, egui::Color32); 5] = [
                                ("Artist 12 - Sample track 11.flac", "user_one", "38.2 MB", 0.64, "4.1 MB/s", "Downloading", blue),
                                ("Artist 12 - Sample track 12 (Extended).flac", "user_one", "41.2 MB", 0.0, "-", "Queued (place 3)", theme::GREY),
                                ("Artist 12 - Sample track 09.mp3", "user_two", "16.8 MB", 1.0, "-", "Done, in Inbox", green),
                                ("Artist 12 - Sample track 04 (Remix).mp3", "user_three", "9.4 MB", 0.31, "0.9 MB/s", "Downloading", blue),
                                ("Artist 12 - Sample track 07.flac", "user_four", "36.0 MB", 0.12, "-", "Failed: user went offline", red),
                            ];
                            let dim = 0.5_f32;
                            let ctx = ui.ctx().clone();
                            let (sel, open) = super::get_music_fixture::state(&ctx, "gm-dl");
                            let (mut sel_now, mut open_now) = (sel, open);
                            let mut rects: Vec<egui::Rect> = Vec::new();
                            for (n, (name, from, size, frac, speed, status, col)) in rows.into_iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 37.0), egui::Sense::click());
                                if resp.clicked() {
                                    (sel_now, open_now) = super::get_music_fixture::step((sel_now, open_now), Some(n), false);
                                }
                                if n == sel {
                                    ui.painter().rect_filled(r, 0.0, theme::SEL.gamma_multiply(dim));
                                }
                                rects.push(r);
                                ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                                let fixed: f32 = DOWNLOAD_COLS.iter().skip(1).map(|c| c.1).sum();
                                let mid = r.center().y;
                                let mut x = r.left();
                                for (i, (_, w)) in DOWNLOAD_COLS.iter().enumerate() {
                                    let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
                                    let (text, tc) = match i {
                                        0 => (name.to_string(), theme::TEXT),
                                        1 => (from.to_string(), theme::TEXT_2),
                                        2 => (size.to_string(), theme::TEXT_2),
                                        3 => (format!("{}%", (frac * 100.0).round() as i32), theme::TEXT_2),
                                        4 => (speed.to_string(), theme::GREY),
                                        _ => (status.to_string(), col),
                                    };
                                    let tc = tc.gamma_multiply(dim);
                                    let tx = if i == 3 { x + 4.0 + (w - 70.0) + 8.0 } else { x + 4.0 };
                                    if i == 5 {
                                        // the status is a chip (Downloading), a plain pill (Queued) or a green / red pill, as the board draws them
                                        let (fill, line, ink) = if col == blue { (theme::ACCENT_FILL, theme::ACCENT_LINE, theme::ACCENT_TEXT) } else if col == green { (theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT) } else if col == red { (theme::DANGER_FILL, theme::DANGER_LINE, egui::Color32::from_rgb(0xF2, 0x8B, 0x82)) } else { (theme::BOARD_RAISE, theme::LINE2, theme::TEXT_2) };
                                        let g = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.5), ink.gamma_multiply(dim));
                                        let pill = egui::Rect::from_min_size(egui::pos2(x + 4.0, mid - 10.0), egui::vec2((g.size().x + 16.0).min(w - 8.0), 20.0));
                                        ui.painter().rect(pill, 10.0, fill.gamma_multiply(dim), egui::Stroke::new(1.0, line.gamma_multiply(dim)), egui::StrokeKind::Inside);
                                        ui.painter().with_clip_rect(pill).galley(pill.center() - g.size() / 2.0, g, ink);
                                    } else {
                                        // text stays in its own column (long file names are cut, not drawn over From)
                                        let clip = egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w - 6.0, 37.0));
                                        let font = egui::FontId::proportional(12.5);
                                        let (shown, cut) = if i == 0 { super::setup_page::ellipsize(ui.painter(), &text, &font, w - 14.0) } else { (text.to_string(), false) };
                                        ui.painter().with_clip_rect(clip).text(egui::pos2(tx, mid), egui::Align2::LEFT_CENTER, shown, font, tc);
                                        if cut {
                                            ui.interact(clip, egui::Id::new(("dl-name", n, i)), egui::Sense::hover()).on_hover_text(text.to_string());
                                        }
                                    }
                                    if i == 3 {
                                        let bar = egui::Rect::from_min_size(egui::pos2(x + 4.0, mid - 3.0), egui::vec2(w - 70.0, 6.0));
                                        ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                                        if frac > 0.0 {
                                            let bc = if col == theme::GREY { theme::GREY } else { col };
                                            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 6.0)), 3.0, bc.gamma_multiply(dim));
                                        }
                                    }
                                    x += w;
                                }
                            }
                            // GET-032..036: the menu of the selected row (it follows the row and depends on its state); a menu item closes it
                            if open_now {
                                let state = [0u8, 1, 2, 0, 3][sel_now.min(4)];
                                let at = egui::pos2(rects[sel_now].left() + 396.0, rects[sel_now].top() + 20.0);
                                let item = super::get_music_fixture::menu(&ctx, "gm-dl-menu", at, "", &super::get_music_fixture::download_menu(state));
                                open_now = super::get_music_fixture::step((sel_now, open_now), None, item).1;
                            }
                            super::get_music_fixture::set_state(&ctx, "gm-dl", (sel_now, open_now));
                        } else if arrivals.is_empty() {
                            super::empty_state::empty_box(ui, "No downloads");
                        }
                        // the files that arrived in Inbox since the last import (read-only: listed, not touched): done, in Inbox
                        let green = egui::Color32::from_rgb(0x5C, 0xC9, 0x8A);
                        // the page's own height (the row this sits in is only one line high)
                        let area = egui::Rect::from_min_max(ui.cursor().min, egui::pos2(ui.cursor().min.x + main.width() - 48.0, main.bottom() - 8.0));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| egui::ScrollArea::vertical().auto_shrink([false, true]).id_salt("inbox-rows").show(ui, |ui| {
                            for a in arrivals.iter().take(300) {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
                                ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                                let fixed: f32 = DOWNLOAD_COLS.iter().skip(1).map(|c| c.1).sum();
                                let mid = r.center().y;
                                let mut x = r.left();
                                for (i, (_, w)) in DOWNLOAD_COLS.iter().enumerate() {
                                    let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
                                    let (text, col) = match i {
                                        0 => (a.name.clone(), theme::TEXT),
                                        1 | 4 => ("-".to_string(), theme::GREY),
                                        2 => (crate::inbox::size_text(a.size), theme::TEXT_2),
                                        3 => ("100%".to_string(), theme::TEXT_2),
                                        _ => ("Done, in Inbox".to_string(), green),
                                    };
                                    let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(12.5), col);
                                    job.wrap.max_width = w - 12.0;
                                    job.wrap.max_rows = 1;
                                    job.wrap.break_anywhere = true;
                                    job.wrap.overflow_character = Some('\u{2026}');
                                    let g = ui.painter().layout_job(job);
                                    // the progress column: a full bar, then the percentage
                                    let tx = if i == 3 { x + 4.0 + (w - 70.0) + 8.0 } else { x + 4.0 };
                                    ui.painter().galley(egui::pos2(tx, mid - g.size().y / 2.0), g, col);
                                    if i == 3 {
                                        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x + 4.0, mid - 3.0), egui::vec2(w - 70.0, 6.0)), 3.0, green);
                                    }
                                    x += w;
                                }
                            }
                        }));
                    });
                });
            }
        });

        // the right panel: the active downloads (none), the want list (none) and the fixed lines
        ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink(16.0)), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("DOWNLOADS").size(10.5).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // the board's collapse button: drawn, no action
                    let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    super::gigs_page::btn(ui, r, "\u{203A}", false, false);
                    ui.label(RichText::new(if super::get_music_fixture::on() && arrivals.is_empty() { "2 active" } else { "0 active" }).size(12.0).color(theme::TEXT));
                });
            });
            // the board: with downloads running their cards come first and the note after them
            if super::get_music_fixture::on() && arrivals.is_empty() {
                ui.add_space(12.0);
                super::get_music_fixture::side_cards(ui);
                ui.add_space(2.0);
            } else {
                ui.add_space(8.0);
            }
            ui.label(RichText::new("Pauses while Harvesta is playing").size(11.5).color(theme::GREY));
            ui.add_space(18.0);
            let fix = super::get_music_fixture::on() && arrivals.is_empty();
            // GET-041: feature not built, so drawn dimmed; the fixture shows the board's count, real data shows no number
            ui.label(RichText::new(if fix { "WANT LIST \u{00B7} 7" } else { "WANT LIST \u{00B7} 0" }).size(10.5).color(theme::GREY.gamma_multiply(0.6)));
            ui.add_space(4.0);
            ui.label(RichText::new("Songs you did not have when you needed them: guest requests, tracks from a set check, and ones you noted at a gig. Crate keeps looking for them.").size(11.5).color(theme::GREY));
            ui.add_space(8.0);
            if !fix {
                super::empty_state::empty_box(ui, "Nothing on the want list");
            }
            ui.add_space(14.0);
            ui.label(RichText::new("STREAMING").size(10.5).color(theme::GREY));
            ui.add_space(4.0);
            ui.label(RichText::new("Streaming services appear as extra sources in the library tree, later in the plan.").size(11.5).color(theme::GREY));
            ui.add_space(8.0);
            // later in the plan: drawn, dimmed, no action
            ui.add_enabled(false, egui::Button::new(RichText::new("Connect (later)").size(12.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(6.0));
        });
        ui.allocate_rect(full, egui::Sense::hover());
    }
}
