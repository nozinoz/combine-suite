//! Q-50: the Home page (Main board, canvas v17): the library's path and "Open Library", then the cards that have real data, then "Recently added".
//! Shown: the LIBRARY card (track count, and the unverified and missing counts the library holds), INBOX, NEXT GIG (the next upcoming saved gig, its lists,
//! tracks and what the Gig check says to fix), LAST IMPORT and the five latest songs. Not built: WANT LIST and DEVICES (their own rows). Empty states are the EmptyStates board's.
use super::*;
use crate::gigs;
use eframe::egui::{self, RichText};

/// "today", "yesterday" or "N days ago" for a time in milliseconds since 1970.
pub(super) fn age_text(added_ms: i64, now_ms: i64) -> String {
    match ((now_ms - added_ms).max(0) / 86_400_000) as u64 {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n => format!("{n} days ago"),
    }
}

/// The latest songs added: title, artist, key, BPM and the time added, newest first.
fn latest(h: &combine_library::LibraryHandle, n: usize) -> Vec<combine_library::api::Row> {
    use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey};
    let q = ListQuery { sort: SortKey::DateAdded, dir: Dir::Desc, after: None, limit: Some(n), filter: Filter::default(), columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Key, Column::Bpm, Column::DateAdded]) };
    h.list_page(q).map(|p| p.rows).unwrap_or_default()
}

impl CrateApp {
    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui) {
        let board = self.shot.is_some() && crate::board_sample::on();
        let today = gigs::today();
        // the gig list is read when Home opens and every few seconds after (it is otherwise only read on the Gigs page)
        let stamp = egui::Id::new("home-gigs-read");
        if ui.data(|d| d.get_temp::<std::time::Instant>(stamp)).map_or(true, |t| t.elapsed() > std::time::Duration::from_secs(3)) {
            self.load_gigs_pub();
            ui.data_mut(|d| d.insert_temp(stamp, std::time::Instant::now()));
        }
        // the page header (64 px): the title, the library's path and "Crate opens here", and "Open Library"
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.painter().text(egui::pos2(head.left() + 24.0, head.top() + 22.0), egui::Align2::LEFT_CENTER, "Home", egui::FontId::proportional(20.0), theme::TEXT);
        let dir = self.library.as_ref().ok().map(|l| l.dir.display().to_string());
        if let Some(d) = &dir {
            ui.painter().text(egui::pos2(head.left() + 24.0, head.top() + 46.0), egui::Align2::LEFT_CENTER, format!("{d} \u{00B7} Crate opens here"), egui::FontId::proportional(11.5), theme::GREY);
        }
        let open_b = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 120.0, head.top() + 16.0), egui::vec2(120.0, 32.0));
        let open_resp = ui.interact(open_b, ui.id().with("home-open-lib"), egui::Sense::click());
        ui.painter().rect(open_b, 8.0, theme::ACCENT_FILL, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
        ui.painter().text(open_b.center(), egui::Align2::CENTER_CENTER, "Open Library", egui::FontId::proportional(12.5), theme::ACCENT_TEXT);
        if open_resp.clicked() {
            self.page = Page::Library;
        }
        let records = self.library.as_ref().ok().and_then(|l| l.handle.status().ok()).map(|s| s.records);
        // the next upcoming saved gig (a template's working copy is never a gig)
        let next = self.gig_list.iter().filter(|g| g.shadow_of.is_none() && g.date.as_deref().is_some_and(|d| d >= today.as_str())).min_by(|a, b| a.date.cmp(&b.date)).cloned();
        let gig_facts = next.as_ref().and_then(|g| {
            let lists = self.gigs.as_ref().and_then(|st| st.lists(g.id).ok())?;
            // the Gig check looks at every file: worked out again every few seconds, not every frame
            let key = egui::Id::new(("home-gig-fix", g.id));
            let cached = ui.data(|d| d.get_temp::<(std::time::Instant, usize)>(key)).filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(5));
            let fix = match cached {
                Some((_, n)) => n,
                None => {
                    let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                    let exists = |p: &str| std::path::Path::new(p).exists();
                    let cues = |u: &[u8; 16]| handle.as_ref().and_then(|h| h.get_cues(*u).ok()).map(|c| c.len()).unwrap_or(0);
                    let n = gigs::gig_check(&lists, &exists, &cues).iter().filter(|r| !r.ok).count();
                    ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), n)));
                    n
                }
            };
            let tracks: usize = lists.iter().map(|l| l.tracks.len()).sum();
            Some((lists.len(), tracks, fix))
        });
        let rows = self.library.as_ref().ok().map(|l| latest(&l.handle, 5)).unwrap_or_default();
        let mut last_import = self.library.as_ref().ok().and_then(|l| l.handle.list_import_runs().ok()).and_then(crate::last_import::latest);
        if std::env::var_os("CRATE_SHOT_LASTIMPORT").is_some() {
            // test render: the board's sample
            last_import = Some(crate::last_import::LastImport { finished_ms: 1_795_784_520_000, done: 3311, of: 3311, skipped: 0, backup: true });
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let mut go: Option<Page> = None;
        let mut open_gig: Option<i64> = None;
        let mut new_gig = false;
        let mut open_inbox = false;
        let arrivals = self.arrivals(ui);
        // the LIBRARY card's "unverified" and "files missing" lines: counted from what the library holds, again every few seconds
        let facts_key = egui::Id::new("home-lib-facts");
        let (unverified, missing) = match ui.data(|d| d.get_temp::<(std::time::Instant, (u64, u64))>(facts_key)).filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(5)) {
            Some((_, f)) => f,
            None => {
                let mut f = self.library.as_ref().ok().map_or((0, 0), |l| crate::lib_facts::counts(&l.dir.join(crate::library::DB_NAME)));
                if std::env::var_os("CRATE_SHOT_LIBFACTS").is_some() {
                    // test render: the board's sample
                    f = (14, 3);
                }
                ui.data_mut(|d| d.insert_temp(facts_key, (std::time::Instant::now(), f)));
                f
            }
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(36.0);
            // HOM-010..015: six cards in a grid of three across and two down
            let cw = ((ui.available_width() - 48.0 - 32.0) / 3.0).floor().max(260.0);
            ui.horizontal_top(|ui| {
              ui.add_space(24.0);
              egui::Grid::new("home-cards").spacing(egui::vec2(16.0, 16.0)).min_col_width(cw).show(ui, |ui| {
                let mut cards = 0;
                if let Some(n) = records {
                    super::import_page::card(ui, cw, "Library", None, |ui| {
                    ui.set_min_height(129.0);
                        ui.label(RichText::new(format!("{} tracks", thousands(n.max(0) as u64))).size(22.0).color(theme::TEXT));
                        // the board's lines under the count; a line at 0 is left out, the button shows only when files are missing (it has no Missing files page behind it yet: dimmed)
                        if unverified > 0 {
                            ui.label(RichText::new(format!("{} unverified", thousands(unverified))).size(12.0).color(theme::GREY));
                        }
                        if missing > 0 {
                            ui.label(RichText::new(format!("{} {} missing", thousands(missing), if missing == 1 { "file" } else { "files" })).size(12.0).color(theme::GREY));
                            ui.add_space(4.0);
                            ui.add_enabled(false, egui::Button::new(RichText::new("Open Missing files").size(12.0)).corner_radius(6.0));
                        }
                        if n == 0 {
                            // the empty state (EmptyStates board)
                            ui.label(RichText::new("Nothing imported yet").size(12.0).color(theme::GREY));
                            ui.add_space(4.0);
                            if ui.add(egui::Button::new(RichText::new("Start the setup guide").size(12.0)).corner_radius(6.0)).clicked() {
                                go = Some(Page::Setup);
                            }
                        }
                    });
                    cards += 1;
                    if cards % 3 == 0 {
                        ui.end_row();
                    }
                }
                // INBOX: the new arrivals of the watched Inbox folder since the last import (read-only)
                super::import_page::card(ui, cw, "Inbox", None, |ui| {
                    ui.set_min_height(129.0);
                    if arrivals.is_empty() && board {
                        // CRATE_SHOT_BOARD (HOM-011): the board's sample arrivals
                        ui.label(RichText::new("12 new arrivals").size(18.0).color(theme::TEXT));
                        ui.label(RichText::new("since the last import").size(12.0).color(theme::GREY));
                        ui.label(RichText::new("from Soulseek and folders").size(12.0).color(theme::GREY));
                        ui.add_space(4.0);
                        ui.add(egui::Button::new(RichText::new("Open Inbox").size(12.0)).corner_radius(6.0));
                    } else if arrivals.is_empty() {
                        ui.label(RichText::new("Nothing new").size(15.0).color(theme::TEXT));
                        ui.label(RichText::new("New arrivals will show here").size(12.0).color(theme::GREY));
                    } else {
                        let n = arrivals.len();
                        ui.label(RichText::new(format!("{} new {}", thousands(n as u64), if n == 1 { "arrival" } else { "arrivals" })).size(18.0).color(theme::TEXT));
                        ui.label(RichText::new("since the last import").size(12.0).color(theme::GREY));
                        ui.label(RichText::new("from Soulseek and folders").size(12.0).color(theme::GREY));
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new(RichText::new("Open Inbox").size(12.0)).corner_radius(6.0)).clicked() {
                            open_inbox = true;
                        }
                    }
                });
                cards += 1;
                if cards % 3 == 0 {
                    ui.end_row();
                }
                if next.is_none() {
                    super::import_page::card(ui, cw, "Next gig", None, |ui| {
                    ui.set_min_height(129.0);
                        ui.label(RichText::new("No upcoming gig").size(15.0).color(theme::TEXT));
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new(RichText::new("New gig").size(12.0)).corner_radius(6.0)).clicked() {
                            new_gig = true;
                        }
                    });
                    cards += 1;
                    if cards % 3 == 0 {
                        ui.end_row();
                    }
                }
                if let (Some(g), Some((mut n_lists, mut n_tracks, mut fix))) = (&next, gig_facts) {
                    // CRATE_SHOT_BOARD (HOM-012): the board's sample figures for the next gig
                    if board {
                        (n_lists, n_tracks, fix) = (9, 212, 4);
                    }
                    let label = format!("Next gig \u{00B7} {}", g.date.as_deref().map(gigs::day_month).unwrap_or_default());
                    super::import_page::card(ui, cw, &label, None, |ui| {
                    ui.set_min_height(129.0);
                        ui.label(RichText::new(&g.name).size(15.0).color(theme::TEXT));
                        if n_tracks > 0 {
                            ui.label(RichText::new(format!("{n_lists} {} \u{00B7} {n_tracks} {}", if n_lists == 1 { "playlist" } else { "playlists" }, if n_tracks == 1 { "track" } else { "tracks" })).size(12.0).color(theme::GREY));
                        }
                        if fix > 0 {
                            ui.label(RichText::new(format!("{fix} {} to fix before the gig", if fix == 1 { "thing" } else { "things" })).size(12.0).color(theme::GREY));
                        }
                        ui.add_space(8.0);
                        if ui.button("Open the gig").clicked() {
                            open_gig = Some(g.id);
                        }
                    });
                    cards += 1;
                    if cards % 3 == 0 {
                        ui.end_row();
                    }
                }
                // WANT LIST and DEVICES: the features are not built yet, so the cards show their empty versions (EMP-004, EMP-005)
                super::import_page::card(ui, cw, "Want list", None, |ui| {
                    ui.set_min_height(130.0);
                    if board {
                        ui.label(RichText::new("7 tracks").size(18.0).color(theme::TEXT));
                        ui.label(RichText::new("2 found, waiting to download").size(12.0).color(theme::GREY));
                        ui.label(RichText::new("Soulseek search ready").size(12.0).color(theme::GREY));
                    } else {
                        let wants = crate::want_store::load_wantlist();
                        let n = wants.len();
                        ui.label(RichText::new(format!("{n} tracks")).size(15.0).color(theme::TEXT));
                        if let Some(first) = wants.first() {
                            ui.label(RichText::new(&first.query).size(12.0).color(theme::GREY));
                        } else {
                            ui.label(RichText::new("Nothing on the list").size(12.0).color(theme::GREY));
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new("Open want list").size(12.0)).corner_radius(6.0)).clicked() {
                        self.page = Page::GetMusic;
                    }
                });
                cards += 1;
                if cards % 3 == 0 {
                    ui.end_row();
                }
                super::import_page::card(ui, cw, "Devices", None, |ui| {
                    ui.set_min_height(130.0);
                    if board {
                        ui.label(RichText::new("3 of 4 online").size(18.0).color(theme::TEXT));
                        ui.label(RichText::new("Mini PC 4,020 \u{00B7} Carbon 2,870").size(12.0).color(theme::GREY));
                        ui.label(RichText::new("Gig laptop offline").size(12.0).color(theme::GREY));
                    } else {
                        let sticks = crate::drives::sticks();
                        let peers = crate::lan_peers::discovered_peers();
                        if sticks.is_empty() && peers.is_empty() {
                            ui.label(RichText::new("This laptop only").size(15.0).color(theme::TEXT));
                        } else {
                            ui.label(RichText::new(format!("{} USB, {} LAN", sticks.len(), peers.len())).size(15.0).color(theme::TEXT));
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new("Open device list").size(12.0)).corner_radius(6.0)).clicked() {
                        self.page = Page::Prefs;
                    }
                });
                cards += 1;
                if cards % 3 == 0 {
                    ui.end_row();
                }
                // LAST IMPORT: the latest real import (the Editor's own runs are not imports); "Open the report" has no report page behind it yet, so it is dimmed
                super::import_page::card(ui, cw, "Last import", None, |ui| {
                    ui.set_min_height(130.0);
                    match &last_import {
                    Some(li) => {
                        ui.label(RichText::new(crate::last_import::stamp(li.finished_ms)).size(18.0).color(theme::TEXT));
                        ui.label(RichText::new(format!("{} of {}, {} skipped", thousands(li.done), thousands(li.of), thousands(li.skipped))).size(13.0).color(theme::TEXT_2));
                        if li.backup {
                            ui.label(RichText::new("backup made before import").size(12.0).color(theme::GREY));
                        }
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new(RichText::new("Open the report").size(12.0)).corner_radius(6.0)).clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("home-import-report"), true));
                        }
                        if ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("home-import-report"))).unwrap_or(false) {
                            let mut open = true;
                            egui::Window::new("Last Import Report").open(&mut open).collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                                ui.label(RichText::new(format!("Finished: {}", crate::last_import::stamp(li.finished_ms))).size(13.0).color(theme::TEXT));
                                ui.label(RichText::new(format!("Imported: {} of {} ({} skipped)", thousands(li.done), thousands(li.of), thousands(li.skipped))).size(12.5).color(theme::TEXT_2));
                                ui.label(RichText::new(if li.backup { "Backup: made before import" } else { "Backup: none" }).size(12.0).color(theme::GREY));
                            });
                            if !open {
                                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("home-import-report"), false));
                            }
                        }
                    }
                    None => {
                        ui.label(RichText::new("No import yet").size(15.0).color(theme::TEXT));
                    }
                }
                });
                cards += 1;
                if cards % 3 == 0 {
                    ui.end_row();
                }
              });
            });
            if rows.is_empty() {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 24.0);
                        super::empty_state::label(ui, "Recently added");
                        ui.add_space(4.0);
                        super::empty_state::empty_box(ui, "Tracks you add will show here");
                    });
                });
            }
            if !rows.is_empty() {
                ui.add_space(16.0);
                let w = ui.available_width() - 48.0;
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    // a card like the others: panel border, 16 px padding, the small uppercase label; columns title 300, artist 240, key and BPM, age at the right
                    super::import_page::card(ui, w, "Recently added", None, |ui| {
                        // HOM-017 (CRATE_SHOT_BOARD): the board's first row is a mashup render, which Crate cannot make; the row is a sample
                        let mut lines: Vec<(String, String, String, Option<String>)> = Vec::new();
                        if board {
                            lines.push(("Sample track 03 \u{00D7} Sample track 12 (Mashup)".into(), "rendered from a mashup".into(), "124 \u{00B7} 8A".into(), Some("today".into())));
                            // HOM-018..021: the board's rows 2 to 5 (songs the 16-song fixture does not have)
                            for (t, a, kb, age) in [("Sample track 12", "Artist 12", "8A \u{00B7} 125", "yesterday"), ("Sample track 27", "Artist 27", "9A \u{00B7} 123", "yesterday"), ("Sample track 08", "Artist 08", "7A \u{00B7} 125", "2 days ago"), ("Sample track 31", "Artist 31", "8B \u{00B7} 124", "2 days ago")] {
                                lines.push((t.into(), a.into(), kb.into(), Some(age.into())));
                            }
                        }
                        for r in rows.iter().take(if board { 0 } else { 5 }) {
                            let kb = [r.key.as_deref().filter(|k| !k.is_empty()).map(crate::keys::show), r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}"))].into_iter().flatten().collect::<Vec<_>>().join(" \u{00B7} ");
                            lines.push((r.title.clone().unwrap_or_default(), r.artist.clone().unwrap_or_default(), kb, r.date_added.map(|d| age_text(d, now))));
                        }
                        for (title, artist, kb, age) in &lines {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
                            ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                            let mid = rect.center().y;
                            let col = |x: f32, w: f32, t: String, size: f32, c: egui::Color32| {
                                let mut job = egui::text::LayoutJob::simple_singleline(t, egui::FontId::proportional(size), c);
                                job.wrap.max_width = w;
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                job.wrap.overflow_character = Some('\u{2026}');
                                let g = ui.painter().layout_job(job);
                                ui.painter().galley(egui::pos2(rect.left() + x, mid - g.size().y / 2.0), g, c);
                            };
                            col(0.0, 288.0, title.clone(), 12.5, theme::TEXT);
                            col(300.0, 228.0, artist.clone(), 12.0, theme::GREY);
                            col(540.0, 140.0, kb.clone(), 12.0, theme::TEXT_2);
                            if let Some(a) = age {
                                ui.painter().text(egui::pos2(rect.right(), mid), egui::Align2::RIGHT_CENTER, a, egui::FontId::proportional(12.0), theme::GREY);
                            }
                        }
                    });
                });
            }
        });
        if let Some(id) = open_gig {
            self.open_gig(id);
            go = Some(Page::Gigs);
        }
        if open_inbox {
            self.gm_tab = 1;
            go = Some(Page::GetMusic);
        }
        if new_gig {
            self.new_gig = Some(super::gigs_page::NewGig::new(None));
            go = Some(Page::Gigs);
        }
        if let Some(p) = go {
            self.page = p;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::age_text;

    #[test]
    fn the_age_of_a_song_is_today_yesterday_or_days_ago() {
        let day = 86_400_000;
        assert_eq!(age_text(10 * day + 5, 10 * day + 900), "today");
        assert_eq!(age_text(9 * day, 10 * day + 1), "yesterday");
        assert_eq!(age_text(8 * day, 10 * day + 1), "2 days ago");
        assert_eq!(age_text(11 * day, 10 * day), "today");
    }
}
