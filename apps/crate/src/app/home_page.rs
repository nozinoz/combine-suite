//! Home page: Analog Console overview matching the Combine Crate Stitch Home layout, backed by real library, gig, inbox, and import data.
use super::*;
use crate::gigs;
use eframe::egui::{self, Color32, RichText};

const CUE_BLUE: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);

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
    let q = ListQuery {
        sort: SortKey::DateAdded,
        dir: Dir::Desc,
        after: None,
        limit: Some(n),
        filter: Filter::default(),
        columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Key, Column::Bpm, Column::DateAdded]),
    };
    h.list_page(q).map(|p| p.rows).unwrap_or_default()
}

fn console_card(ui: &mut egui::Ui, width: f32, min_h: f32, body: impl FnOnce(&mut egui::Ui)) {
    let inner_w = (width - 32.0).max(120.0);
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                if min_h > 0.0 {
                    ui.set_min_height((min_h - 32.0).max(40.0));
                }
                body(ui);
            });
        });
}

fn progress_bar(ui: &mut egui::Ui, frac: f32, fill: Color32, height: f32) {
    let w = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::hover());
    ui.painter().rect_filled(rect, height / 2.0, theme::BOARD_LINE);
    let fw = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { height } else { 0.0 });
    if fw > 0.0 {
        let frect = egui::Rect::from_min_size(rect.min, egui::vec2(fw, height));
        ui.painter().rect_filled(frect, height / 2.0, fill);
    }
}

fn link_btn(ui: &mut egui::Ui, id_salt: &str, text: &str, color: Color32) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(text).size(11.5).color(color))
            .fill(Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .corner_radius(4.0),
    );
    let _ = id_salt;
    resp.clicked()
}

fn quick_action_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    badge_bg: Color32,
    badge_fg: Color32,
    glyph: &str,
    title: &str,
    sub: &str,
) -> bool {
    let w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 52.0), egui::Sense::click());
    let bg = if resp.hovered() { theme::PANEL_2 } else { theme::BOARD_RAISE };
    let border = if resp.hovered() { theme::LINE2 } else { theme::BOARD_LINE };
    let p = ui.painter();
    p.rect(rect, 8.0, bg, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);

    let icon_r = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 14.0), egui::vec2(28.0, 28.0));
    p.rect_filled(icon_r, 6.0, badge_bg);
    p.text(icon_r.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(13.5), badge_fg);

    let tx = icon_r.right() + 12.0;
    let max_tw = (rect.right() - 28.0 - tx).max(40.0);
    let mut tj = egui::text::LayoutJob::simple_singleline(title.to_string(), theme::semibold(12.5), theme::TEXT);
    tj.wrap.max_width = max_tw;
    tj.wrap.max_rows = 1;
    tj.wrap.overflow_character = Some('\u{2026}');
    let tg = p.layout_job(tj);
    p.galley(egui::pos2(tx, rect.top() + 10.0), tg, theme::TEXT);

    let mut sj = egui::text::LayoutJob::simple_singleline(sub.to_string(), egui::FontId::proportional(11.0), theme::GREY);
    sj.wrap.max_width = max_tw;
    sj.wrap.max_rows = 1;
    sj.wrap.overflow_character = Some('\u{2026}');
    let sg = p.layout_job(sj);
    p.galley(egui::pos2(tx, rect.top() + 28.0), sg, theme::GREY);

    p.text(egui::pos2(rect.right() - 14.0, rect.center().y), egui::Align2::CENTER_CENTER, "\u{203A}", egui::FontId::proportional(16.0), theme::GREY);
    let _ = id_salt;
    resp.clicked()
}

impl CrateApp {
    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui) {
        let board = self.shot.is_some() && crate::board_sample::on();
        let today = gigs::today();
        let stamp = egui::Id::unique("home-gigs-read");
        if ui.data(|d| d.get_temp::<std::time::Instant>(stamp)).map_or(true, |t| t.elapsed() > std::time::Duration::from_secs(3)) {
            self.load_gigs_pub();
            ui.data_mut(|d| d.insert_temp(stamp, std::time::Instant::now()));
        }

        let dir = self.library.as_ref().ok().map(|l| l.dir.display().to_string());
        let records = self.library.as_ref().ok().and_then(|l| l.handle.status().ok()).map(|s| s.records);
        let next = self
            .gig_list
            .iter()
            .filter(|g| g.shadow_of.is_none() && g.date.as_deref().is_some_and(|d| d >= today.as_str()))
            .min_by(|a, b| a.date.cmp(&b.date))
            .cloned();

        let gig_detail = next.as_ref().and_then(|g| {
            let lists = self.gigs.as_ref().and_then(|st| st.lists(g.id).ok())?;
            let key = egui::Id::unique(("home-gig-fix-v2", g.id));
            let cached = ui.data(|d| d.get_temp::<(std::time::Instant, usize, Vec<(String, usize, usize)>)>(key)).filter(|(at, _, _)| at.elapsed() < std::time::Duration::from_secs(5));
            let (fix, slots) = match cached {
                Some((_, f, s)) => (f, s),
                None => {
                    let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                    let exists = |p: &str| std::path::Path::new(p).exists();
                    let cues = |u: &[u8; 16]| handle.as_ref().and_then(|h| h.get_cues(*u).ok()).map(|c| c.len()).unwrap_or(0);
                    let checks = gigs::gig_check(&lists, &exists, &cues);
                    let f = checks.iter().filter(|r| !r.ok).count();
                    let mut slots = Vec::with_capacity(lists.len());
                    for l in &lists {
                        let total = l.tracks.len();
                        let list_checks = gigs::gig_check(std::slice::from_ref(l), &exists, &cues);
                        let bad = list_checks.iter().filter(|r| !r.ok).count();
                        slots.push((l.name.clone(), total.saturating_sub(bad), total));
                    }
                    ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), f, slots.clone())));
                    (f, slots)
                }
            };
            let tracks: usize = lists.iter().map(|l| l.tracks.len()).sum();
            Some((lists.len(), tracks, fix, slots))
        });

        let rows = self.library.as_ref().ok().map(|l| latest(&l.handle, 5)).unwrap_or_default();
        let mut last_import = self.library.as_ref().ok().and_then(|l| l.handle.list_import_runs().ok()).and_then(crate::last_import::latest);
        if std::env::var_os("CRATE_SHOT_LASTIMPORT").is_some() {
            last_import = Some(crate::last_import::LastImport { finished_ms: 1_795_784_520_000, done: 3311, of: 3311, skipped: 0, backup: true });
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let mut go: Option<Page> = None;
        let mut open_gig: Option<i64> = None;
        let mut new_gig = false;
        let mut open_inbox = false;
        let mut open_prefs_slsk = false;
        let mut open_playlist: Option<PlaylistNode> = None;
        let arrivals = self.pending_arrivals(ui);
        let empty_library = !board && records.unwrap_or(0) == 0 && rows.is_empty();

        let facts_key = egui::Id::unique("home-lib-facts");
        let (unverified, missing) = match ui.data(|d| d.get_temp::<(std::time::Instant, (u64, u64))>(facts_key)).filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(5)) {
            Some((_, f)) => f,
            None => {
                let mut f = self.library.as_ref().ok().map_or((0, 0), |l| crate::lib_facts::counts(&l.dir.join(crate::library::DB_NAME)));
                if std::env::var_os("CRATE_SHOT_LIBFACTS").is_some() {
                    f = (14, 3);
                }
                ui.data_mut(|d| d.insert_temp(facts_key, (std::time::Instant::now(), f)));
                f
            }
        };

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let pad = 24.0;
            let content_w = (ui.available_width() - pad * 2.0).max(640.0);

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(content_w);

                    // Hero Header
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                egui::Frame::new()
                                    .fill(theme::OK_FILL)
                                    .stroke(egui::Stroke::new(1.0, theme::OK_LINE))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("\u{25CF} LIBRARY ONLINE").size(10.5).color(theme::OK_TEXT));
                                    });
                                if let Some(d) = &dir {
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(d).size(11.5).monospace().color(theme::GREY));
                                }
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new("Welcome back to Combine Crate").font(theme::semibold(22.0)).color(theme::TEXT));
                            let hero_sub = if empty_library {
                                "Set up your library in three quick steps, or launch DECKS to mix."
                            } else {
                                "Your analog-grade library console is synced and ready for prep."
                            };
                            ui.label(RichText::new(hero_sub).size(12.5).color(theme::GREY));
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let open_btn = egui::Button::new(RichText::new("Open Library").font(theme::semibold(12.5)).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                                .fill(theme::ACCENT)
                                .corner_radius(6.0)
                                .min_size(egui::vec2(114.0, 32.0));
                            if ui.add(open_btn).clicked() {
                                go = Some(Page::Library);
                            }
                            ui.add_space(8.0);
                            let sync_txt = match &last_import {
                                Some(li) => format!("Last import: {}", crate::last_import::stamp(li.finished_ms)),
                                None => "No import yet".to_string(),
                            };
                            egui::Frame::new()
                                .fill(theme::PANEL)
                                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(sync_txt).size(11.5).monospace().color(theme::TEXT_2));
                                });
                        });
                    });

                    ui.add_space(16.0);

                    let gap = 14.0;
                    if empty_library {
                        let sticks = crate::drives::sticks();
                        let peers = crate::lan_peers::discovered_peers();
                        let dev_pill = if sticks.is_empty() && peers.is_empty() {
                            "Devices: This laptop only".to_string()
                        } else {
                            format!("Devices: {} USB, {} LAN", sticks.len(), peers.len())
                        };
                        let slsk_user = crate::soulseek::load_credentials()
                            .map(|c| c.username)
                            .filter(|u| !u.trim().is_empty())
                            .or_else(|| {
                                let p = crate::prefs_store::Prefs::load(&self.dir);
                                let u = p.get("slsk_user", "").trim().to_string();
                                (!u.is_empty()).then_some(u)
                            });
                        let slsk_pill = match &slsk_user {
                            Some(u) => format!("Soulseek: {u}"),
                            None => "Soulseek: Not configured".to_string(),
                        };
                        let gigs_n = self.gig_list.iter().filter(|g| g.shadow_of.is_none()).count();
                        let arr_n = arrivals.len();

                        let metric_pill = |ui: &mut egui::Ui, label: &str, active: bool, col: Color32| -> bool {
                            let bg = if active { theme::PANEL_2 } else { theme::PANEL };
                            let stroke = if active { theme::LINE2 } else { theme::BOARD_LINE };
                            let resp = ui.add(
                                egui::Button::new(RichText::new(label).size(11.5).color(col))
                                    .fill(bg)
                                    .stroke(egui::Stroke::new(1.0, stroke))
                                    .corner_radius(14.0)
                                    .min_size(egui::vec2(0.0, 26.0)),
                            );
                            resp.clicked()
                        };

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                            if metric_pill(ui, "Tracks: 0", false, theme::TEXT_2) {
                                go = Some(Page::Library);
                            }
                            if metric_pill(
                                ui,
                                &format!("Inbox: +{arr_n}"),
                                arr_n > 0,
                                if arr_n > 0 { CUE_BLUE } else { theme::GREY },
                            ) {
                                open_inbox = true;
                            }
                            if metric_pill(
                                ui,
                                &format!("Gigs: {gigs_n}"),
                                gigs_n > 0,
                                if gigs_n > 0 { theme::ACCENT_TEXT } else { theme::GREY },
                            ) {
                                go = Some(Page::Gigs);
                            }
                            if metric_pill(
                                ui,
                                &slsk_pill,
                                slsk_user.is_some(),
                                if slsk_user.is_some() { theme::OK_TEXT } else { theme::GREY },
                            ) {
                                open_prefs_slsk = true;
                            }
                            if metric_pill(ui, &dev_pill, !sticks.is_empty() || !peers.is_empty(), theme::GREY) {
                                go = Some(Page::Prefs);
                            }
                        });

                        ui.add_space(14.0);

                        let step_w = ((content_w - gap * 2.0) / 3.0).floor().max(190.0);
                        ui.horizontal_top(|ui| {
                            // Step 1: Import folder / DJ collection
                            console_card(ui, step_w, 162.0, |ui| {
                                egui::Frame::new()
                                    .fill(theme::ACCENT_FILL)
                                    .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("STEP 1").size(10.0).color(theme::ACCENT_TEXT));
                                    });
                                ui.add_space(8.0);
                                ui.label(RichText::new("Import folder").font(theme::semibold(15.0)).color(theme::TEXT));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Scan a music folder or sync Traktor, Rekordbox, Serato, or Mixxx.")
                                            .size(12.0)
                                            .color(theme::GREY),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(14.0);
                                let btn = egui::Button::new(RichText::new("Import folder \u{2192}").font(theme::semibold(12.0)).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                                    .fill(theme::ACCENT)
                                    .corner_radius(6.0)
                                    .min_size(egui::vec2(118.0, 28.0));
                                if ui.add(btn).clicked() {
                                    go = Some(Page::Import);
                                }
                            });

                            ui.add_space(gap);

                            // Step 2: Configure Soulseek / Devices
                            console_card(ui, step_w, 162.0, |ui| {
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(0x16, 0x2A, 0x3A))
                                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x28, 0x4E, 0x6B)))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("STEP 2").size(10.0).color(CUE_BLUE));
                                    });
                                ui.add_space(8.0);
                                ui.label(RichText::new("Configure Soulseek / Devices").font(theme::semibold(15.0)).color(theme::TEXT));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Sign in to Soulseek for Get music, or check connected USB sticks and LAN peers.")
                                            .size(12.0)
                                            .color(theme::GREY),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    let prefs_btn = egui::Button::new(RichText::new("Soulseek in Prefs").size(12.0).color(theme::TEXT))
                                        .fill(theme::BOARD_RAISE)
                                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                        .corner_radius(6.0)
                                        .min_size(egui::vec2(0.0, 28.0));
                                    if ui.add(prefs_btn).clicked() {
                                        open_prefs_slsk = true;
                                    }
                                    if link_btn(ui, "home-step2-gm", "Get music \u{2192}", CUE_BLUE) {
                                        go = Some(Page::GetMusic);
                                    }
                                });
                            });

                            ui.add_space(gap);

                            // Step 3: Create first gig / Open DECKS
                            console_card(ui, step_w, 162.0, |ui| {
                                egui::Frame::new()
                                    .fill(theme::OK_FILL)
                                    .stroke(egui::Stroke::new(1.0, theme::OK_LINE))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("STEP 3").size(10.0).color(theme::OK_TEXT));
                                    });
                                ui.add_space(8.0);
                                ui.label(RichText::new("Create first gig").font(theme::semibold(15.0)).color(theme::TEXT));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Organize setlist slots with Gig Check, or open DECKS on this shared library.")
                                            .size(12.0)
                                            .color(theme::GREY),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    let gig_btn = egui::Button::new(RichText::new("+ Create first gig").size(12.0).color(theme::TEXT))
                                        .fill(theme::BOARD_RAISE)
                                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                        .corner_radius(6.0)
                                        .min_size(egui::vec2(0.0, 28.0));
                                    if ui.add(gig_btn).clicked() {
                                        new_gig = true;
                                    }
                                    if link_btn(ui, "home-step3-decks", "Open DECKS \u{2192}", theme::OK_TEXT) {
                                        super::launch_decks();
                                    }
                                });
                            });
                        });
                    } else {
                    // Row 1: 4 KPI Cards
                    let kpi_w = ((content_w - gap * 3.0) / 4.0).floor().max(160.0);
                    ui.horizontal_top(|ui| {
                        // 1. Total Tracks
                        console_card(ui, kpi_w, 118.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Total Tracks").size(12.0).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("\u{266B}").size(13.0).color(theme::ACCENT));
                                });
                            });
                            ui.add_space(6.0);
                            let total_str = records.map(|n| thousands(n.max(0) as u64)).unwrap_or_else(|| "0".into());
                            ui.label(RichText::new(total_str).font(theme::semibold(24.0)).color(theme::TEXT));
                            ui.add_space(6.0);
                            let sub = if records == Some(0) {
                                "Nothing imported yet".to_string()
                            } else if unverified > 0 || missing > 0 {
                                format!("{} unverified \u{00B7} {} missing", thousands(unverified), thousands(missing))
                            } else {
                                "All tracks verified on disk".to_string()
                            };
                            ui.label(RichText::new(sub).size(11.0).color(theme::GREY));
                        });
                        ui.add_space(gap);

                        // 2. Upcoming Gig Readiness
                        console_card(ui, kpi_w, 118.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Upcoming Gig Readiness").size(12.0).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("\u{2714}").size(12.5).color(theme::OK));
                                });
                            });
                            ui.add_space(6.0);
                            if let Some((_, mut n_tracks, mut fix, _)) = gig_detail.as_ref().map(|(l, t, f, s)| (*l, *t, *f, s)) {
                                if board {
                                    (n_tracks, fix) = (212, 4);
                                }
                                let ready = n_tracks.saturating_sub(fix);
                                let pct = if n_tracks > 0 { ((ready * 100) / n_tracks).min(100) } else { 100 };
                                let col = if fix == 0 || pct >= 90 { theme::OK } else if pct >= 60 { theme::ACCENT } else { theme::DANGER };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{pct}%")).font(theme::semibold(24.0)).color(col));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let pending_txt = if fix == 0 {
                                            format!("{n_tracks} ready")
                                        } else {
                                            format!("{fix} / {n_tracks} to fix")
                                        };
                                        ui.label(RichText::new(pending_txt).size(11.0).monospace().color(theme::GREY));
                                    });
                                });
                                ui.add_space(8.0);
                                progress_bar(ui, pct as f32 / 100.0, col, 5.0);
                            } else {
                                ui.label(RichText::new("\u{2014}").font(theme::semibold(24.0)).color(theme::GREY));
                                ui.add_space(6.0);
                                if link_btn(ui, "home-kpi-new-gig", "Plan a gig \u{2192}", theme::ACCENT) {
                                    new_gig = true;
                                }
                            }
                        });
                        ui.add_space(gap);

                        // 3. Recent Imports / Inbox
                        console_card(ui, kpi_w, 118.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Inbox & Arrivals").size(12.0).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("\u{21E9}").size(13.0).color(CUE_BLUE));
                                });
                            });
                            ui.add_space(6.0);
                            let arr_n = if arrivals.is_empty() && board { 12 } else { arrivals.len() };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("+{}", thousands(arr_n as u64))).font(theme::semibold(24.0)).color(theme::TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if link_btn(ui, "home-kpi-inbox", "Open Inbox \u{2192}", CUE_BLUE) {
                                        open_inbox = true;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new(if arr_n == 0 { "No new arrivals since import" } else { "From Soulseek and folders" }).size(11.0).color(theme::GREY));
                        });
                        ui.add_space(gap);

                        // 4. Missing / Unverified
                        console_card(ui, kpi_w, 118.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Missing / Unverified").size(12.0).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("\u{26A0}").size(12.5).color(if unverified + missing > 0 { theme::ACCENT } else { theme::OK }));
                                });
                            });
                            ui.add_space(6.0);
                            let issue_n = unverified + missing;
                            let num_col = if issue_n > 0 { theme::ACCENT } else { theme::OK };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(thousands(issue_n)).font(theme::semibold(24.0)).color(num_col));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if link_btn(ui, "home-kpi-lib", "Open Library \u{2192}", theme::ACCENT) {
                                        go = Some(Page::Library);
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("{} unverified \u{00B7} {} missing", thousands(unverified), thousands(missing))).size(11.0).color(theme::GREY));
                        });
                    });

                    ui.add_space(16.0);

                    // Row 2: 2-Column Split (Next Gig 62% | Quick Actions 38%)
                    let left_w = ((content_w - gap) * 0.62).floor();
                    let right_w = content_w - gap - left_w;
                    ui.horizontal_top(|ui| {
                        // Left: Next Gig Card
                        console_card(ui, left_w, 272.0, |ui| {
                            if let (Some(g), Some((mut n_lists, mut n_tracks, mut fix, slots))) = (&next, &gig_detail) {
                                if board {
                                    (n_lists, n_tracks, fix) = (9, 212, 4);
                                }
                                ui.horizontal(|ui| {
                                    egui::Frame::new()
                                        .fill(theme::ACCENT_FILL)
                                        .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("NEXT GIG").size(10.5).color(theme::ACCENT_TEXT));
                                        });
                                    if let Some(d) = g.date.as_deref() {
                                        ui.add_space(6.0);
                                        ui.label(RichText::new(gigs::day_month(d).to_uppercase()).size(11.5).monospace().color(theme::GREY));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let btn = egui::Button::new(RichText::new("\u{25B6} Open Gig").font(theme::semibold(12.0)).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                                            .fill(theme::ACCENT)
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(96.0, 28.0));
                                        if ui.add(btn).clicked() {
                                            open_gig = Some(g.id);
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                ui.label(RichText::new(&g.name).font(theme::semibold(18.0)).color(theme::TEXT));
                                let sub = format!(
                                    "{n_lists} {} \u{00B7} {n_tracks} {} \u{00B7} {}",
                                    if n_lists == 1 { "playlist" } else { "playlists" },
                                    if n_tracks == 1 { "track" } else { "tracks" },
                                    if fix == 0 { "all tracks ready".to_string() } else { format!("{fix} to fix") }
                                );
                                ui.label(RichText::new(sub).size(12.0).color(theme::GREY));
                                ui.add_space(12.0);

                                if slots.is_empty() {
                                    ui.label(RichText::new("No slots added to this gig yet.").size(12.0).color(theme::GREY));
                                } else {
                                    for (idx, (sname, ready, total)) in slots.iter().take(4).enumerate() {
                                        let pct = if *total > 0 { ((ready * 100) / total).min(100) } else { 100 };
                                        let bar_col = if *total > 0 && *ready < *total {
                                            if idx % 2 == 0 { CUE_BLUE } else { theme::ACCENT }
                                        } else {
                                            theme::OK
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(format!("{:02}. {}", idx + 1, sname)).size(12.0).color(theme::TEXT_2));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(RichText::new(format!("{pct}% \u{00B7} {ready}/{total}")).size(11.5).monospace().color(bar_col));
                                            });
                                        });
                                        ui.add_space(3.0);
                                        progress_bar(ui, pct as f32 / 100.0, bar_col, 5.0);
                                        ui.add_space(8.0);
                                    }
                                }

                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let wants = crate::want_store::load_wantlist();
                                    ui.label(RichText::new(format!("Want list: {} tracks", wants.len())).size(11.5).color(theme::GREY));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let st = if fix == 0 { "Verified" } else { "Needs attention" };
                                        let st_col = if fix == 0 { theme::OK } else { theme::ACCENT };
                                        ui.label(RichText::new(st).size(11.5).color(st_col));
                                    });
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    egui::Frame::new()
                                        .fill(theme::ACCENT_FILL)
                                        .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("NEXT GIG").size(10.5).color(theme::ACCENT_TEXT));
                                        });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let btn = egui::Button::new(RichText::new("+ New Gig").font(theme::semibold(12.0)).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                                            .fill(theme::ACCENT)
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(92.0, 28.0));
                                        if ui.add(btn).clicked() {
                                            new_gig = true;
                                        }
                                    });
                                });
                                ui.add_space(10.0);
                                ui.label(RichText::new("No upcoming gig scheduled").font(theme::semibold(17.0)).color(theme::TEXT));
                                ui.label(RichText::new("Create a gig to organize time slots, run Gig Check, and export to USB.").size(12.0).color(theme::GREY));
                            }
                        });

                        ui.add_space(gap);

                        // Right: Quick Actions Card
                        console_card(ui, right_w, 272.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Quick Actions").font(theme::semibold(14.0)).color(theme::TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("Console Shortcuts").size(11.0).color(theme::GREY));
                                });
                            });
                            ui.add_space(10.0);
                            if quick_action_row(
                                ui,
                                "qa-import",
                                theme::ACCENT_FILL,
                                theme::ACCENT,
                                "\u{21E9}",
                                "Import from Stick / Traktor",
                                "Sync NML, Rekordbox XML, or USB drives",
                            ) {
                                go = Some(Page::Import);
                            }
                            ui.add_space(8.0);
                            if quick_action_row(
                                ui,
                                "qa-gig",
                                theme::OK_FILL,
                                theme::OK,
                                "\u{25B6}",
                                "New Gig",
                                "Create setlist slots & readiness targets",
                            ) {
                                new_gig = true;
                            }
                            ui.add_space(8.0);
                            if quick_action_row(
                                ui,
                                "qa-lib",
                                Color32::from_rgb(0x16, 0x2A, 0x3A),
                                CUE_BLUE,
                                "\u{266B}",
                                "Open Library",
                                "Browse crates, waveforms & tag editor",
                            ) {
                                go = Some(Page::Library);
                            }

                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let sticks = crate::drives::sticks();
                                let peers = crate::lan_peers::discovered_peers();
                                let dev_txt = if board {
                                    "Devices: 3 of 4 online".to_string()
                                } else if sticks.is_empty() && peers.is_empty() {
                                    "Devices: This laptop only".to_string()
                                } else {
                                    format!("Devices: {} USB, {} LAN", sticks.len(), peers.len())
                                };
                                ui.label(RichText::new(dev_txt).size(11.5).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if link_btn(ui, "qa-prefs", "Devices \u{2192}", theme::ACCENT) {
                                        go = Some(Page::Prefs);
                                    }
                                });
                            });
                        });
                    });

                    ui.add_space(16.0);

                    // Row 3: Playlists & Crates strip (when available) + Recently Added
                    let playlists: Vec<PlaylistNode> = self
                        .tree
                        .iter()
                        .filter(|n| n.kind != combine_library::api::PlaylistKind::Folder)
                        .take(4)
                        .cloned()
                        .collect();
                    if !playlists.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Crates & Playlists").font(theme::semibold(14.0)).color(theme::TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if link_btn(ui, "home-all-crates", "View All Crates \u{2192}", theme::ACCENT) {
                                    go = Some(Page::Library);
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let crate_w = ((content_w - gap * 3.0) / 4.0).floor().max(160.0);
                        ui.horizontal_top(|ui| {
                            for (i, node) in playlists.iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(gap);
                                }
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(crate_w, 66.0), egui::Sense::click());
                                let p = ui.painter();
                                p.rect(
                                    rect,
                                    8.0,
                                    if resp.hovered() { theme::PANEL_2 } else { theme::PANEL },
                                    egui::Stroke::new(1.0, if resp.hovered() { theme::LINE2 } else { theme::BOARD_LINE }),
                                    egui::StrokeKind::Inside,
                                );
                                let mut nj = egui::text::LayoutJob::simple_singleline(node.name.clone(), theme::semibold(13.0), theme::TEXT);
                                nj.wrap.max_width = (rect.width() - 28.0).max(40.0);
                                nj.wrap.max_rows = 1;
                                nj.wrap.overflow_character = Some('\u{2026}');
                                let ng = p.layout_job(nj);
                                p.galley(egui::pos2(rect.left() + 14.0, rect.top() + 14.0), ng, theme::TEXT);
                                let cnt = format!("{} tracks", thousands(node.items));
                                p.text(egui::pos2(rect.left() + 14.0, rect.top() + 42.0), egui::Align2::LEFT_CENTER, cnt, egui::FontId::proportional(11.5), theme::GREY);
                                if resp.clicked() {
                                    open_playlist = Some(node.clone());
                                }
                            }
                        });
                        ui.add_space(16.0);
                    }

                    // Recently Added
                    if rows.is_empty() && !board {
                        super::empty_state::label(ui, "Recently added");
                        ui.add_space(4.0);
                        super::empty_state::empty_box(ui, "Tracks you add will show here");
                    } else {
                        console_card(ui, content_w, 0.0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("RECENTLY ADDED").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if link_btn(ui, "home-recent-lib", "Open Library \u{2192}", theme::ACCENT) {
                                        go = Some(Page::Library);
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            let mut lines: Vec<(String, String, String, Option<String>)> = Vec::new();
                            if board {
                                lines.push(("Sample track 03 \u{00D7} Sample track 12 (Mashup)".into(), "rendered from a mashup".into(), "124 \u{00B7} 8A".into(), Some("today".into())));
                                for (t, a, kb, age) in [
                                    ("Sample track 12", "Artist 12", "8A \u{00B7} 125", "yesterday"),
                                    ("Sample track 27", "Artist 27", "9A \u{00B7} 123", "yesterday"),
                                    ("Sample track 08", "Artist 08", "7A \u{00B7} 125", "2 days ago"),
                                    ("Sample track 31", "Artist 31", "8B \u{00B7} 124", "2 days ago"),
                                ] {
                                    lines.push((t.into(), a.into(), kb.into(), Some(age.into())));
                                }
                            }
                            for r in rows.iter().take(if board { 0 } else { 5 }) {
                                let kb = [
                                    r.key.as_deref().filter(|k| !k.is_empty()).map(crate::keys::show),
                                    r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}")),
                                ]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<_>>()
                                .join(" \u{00B7} ");
                                lines.push((r.title.clone().unwrap_or_default(), r.artist.clone().unwrap_or_default(), kb, r.date_added.map(|d| age_text(d, now))));
                            }
                            for (title, artist, kb, age) in &lines {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
                                ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                                let mid = rect.center().y;
                                let col = |x: f32, w: f32, t: String, size: f32, c: Color32| {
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
                    }
                    }
                    ui.add_space(20.0);
                });
            });
        });

        if let Some(node) = open_playlist {
            self.select(&node);
            go = Some(Page::Library);
        }
        if let Some(id) = open_gig {
            self.open_gig(id);
            go = Some(Page::Gigs);
        }
        if open_inbox {
            self.quick = 3;
            self.selected = None;
            go = Some(Page::Library);
        }
        if open_prefs_slsk {
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("prf-goto"), "Soulseek account".to_string());
            });
            go = Some(Page::Prefs);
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
