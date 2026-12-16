//! Non-blocking Library batch metadata & album-art hunt progress banner and review/apply modal.
//! Uses `crate::online_lookup::BatchLookupQueue` (1 req/s background worker) and commits user-approved
//! fields non-destructively to Crate's SQLite library (`edits`) and `art-cache` (`extras`).

use super::CrateApp;
use crate::online_lookup::{
    apply_lookup_match_to_library, collect_unmatched_uids, BatchItemStatus, BatchLookupQueue,
    BatchTrackEntry, ExistingTrackFields, FieldMatchKind, OnlineTrackQuery,
};
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeSet;

/// UI state held on `CrateApp` for the active or completed Library metadata/art hunt.
#[derive(Default)]
pub struct LibraryLookupUi {
    pub queue: Option<BatchLookupQueue>,
    pub modal_open: bool,
    pub note: Option<String>,
    /// NB-001: pending whole-library confirmation (`None` when confirmed or idle)
    pub confirm_uids: Option<Vec<[u8; 16]>>,
}

#[derive(Clone, Default)]
struct LookupTokenUi {
    open: bool,
    buf: String,
    loaded: bool,
}

impl CrateApp {
    /// Starts a rate-limited background lookup queue for the given track UIDs.
    pub(super) fn start_batch_lookup(&mut self, uids: &[[u8; 16]], open_modal: bool) {
        let Ok(lib) = &self.library else {
            self.table.error = Some("Open a library first before looking up metadata.".into());
            return;
        };
        if uids.is_empty() {
            if let Some(st) = &mut self.lookup_batch {
                st.note = Some("All tracks already have album, genre, year, and cover art.".into());
            } else {
                self.lookup_batch = Some(LibraryLookupUi {
                    queue: None,
                    modal_open: false,
                    note: Some("All tracks already have album, genre, year, and cover art.".into()),
                    confirm_uids: None,
                });
            }
            return;
        }
        if let Some(prev) = self.lookup_batch.as_ref().and_then(|b| b.queue.as_ref()) {
            prev.cancel();
        }
        let db = lib.dir.join(crate::library::DB_NAME);
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        for &uid in uids {
            if !seen.insert(uid) {
                continue;
            }
            let row = self
                .table
                .rows
                .iter()
                .find(|r| r.uid == uid)
                .cloned()
                .or_else(|| crate::online_lookup::fetch_row(&lib.handle, uid));
            let Some(r) = row else { continue };
            let extra = crate::edits::read_extra(&db, uid);
            let ext_local = crate::extras::get(&lib.dir, &uid);
            let existing = ExistingTrackFields::from_row(&r, extra.as_ref(), &ext_local);
            entries.push(BatchTrackEntry::new(OnlineTrackQuery::from_row(&r), existing));
        }
        if entries.is_empty() {
            return;
        }
        let tok = crate::online_lookup::load_discogs_token_from_prefs(&lib.dir);
        crate::online_lookup::set_active_discogs_token(tok.as_deref());
        let ctx_opt = self.lookup_ctx.clone();
        let queue = BatchLookupQueue::start(entries, move || {
            if let Some(ref ctx) = ctx_opt {
                ctx.request_repaint();
            }
        });
        self.lookup_batch = Some(LibraryLookupUi {
            queue: Some(queue),
            modal_open: open_modal,
            note: None,
            confirm_uids: None,
        });
    }

    /// Scans all tracks in the library and queues any missing album, genre, year, or cover art.
    pub(super) fn start_hunt_all_unmatched(&mut self) {
        let Ok(lib) = &self.library else { return };
        let h = lib.handle.clone();
        let dir = lib.dir.clone();
        let mut all_rows = Vec::new();
        let mut after = None;
        loop {
            let q = ListQuery {
                sort: SortKey::Title,
                dir: Dir::Asc,
                after: after.take(),
                limit: Some(PAGE_MAX),
                filter: Filter::default(),
                columns: ColumnSet(vec![
                    Column::Title,
                    Column::Artist,
                    Column::Album,
                    Column::Genre,
                    Column::Year,
                    Column::Key,
                    Column::Bpm,
                    Column::Comment,
                    Column::Path,
                ]),
            };
            let Ok(page) = h.list_page(q) else { break };
            all_rows.extend(page.rows);
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        let uids = collect_unmatched_uids(&all_rows, &dir);
        if uids.is_empty() {
            self.start_batch_lookup(&uids, false);
            return;
        }
        // NB-001: any library-wide batch job shows estimated time & cost and waits for user confirmation
        self.lookup_batch = Some(LibraryLookupUi {
            queue: None,
            modal_open: false,
            note: None,
            confirm_uids: Some(uids),
        });
    }

    /// Non-blocking progress banner shown at the top of the Library page during/after a batch hunt.
    pub(super) fn lookup_banner_ui(&mut self, ui: &mut egui::Ui) {
        self.lookup_ctx = Some(ui.ctx().clone());
        let Some(ref mut batch) = self.lookup_batch else { return };
        if let Some(msg) = batch.note.clone() {
            let mut dismiss = false;
            let (band, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::hover());
            ui.painter().rect_filled(band, 0.0, theme::BOARD_BAR);
            ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(band.shrink2(egui::vec2(12.0, 6.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.label(RichText::new(msg).size(12.0).color(theme::TEXT_2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Dismiss").size(11.5)).corner_radius(6.0)).clicked() {
                            dismiss = true;
                        }
                    });
                },
            );
            if dismiss {
                self.lookup_batch = None;
            }
            return;
        }
        let Some(ref q) = batch.queue else { return };
        let (total, done, matched, ambiguous, no_match, errors, running, cancelled, applied_cnt) = {
            let g = q.state.lock().unwrap_or_else(|e| e.into_inner());
            let applied = g.items.iter().filter(|i| i.applied).count();
            (
                g.items.len(),
                g.done,
                g.matched,
                g.ambiguous,
                g.no_match,
                g.errors,
                g.running,
                g.cancelled,
                applied,
            )
        };
        if running {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }

        let mut open_review = false;
        let mut cancel_req = false;
        let mut dismiss_req = false;
        let (band, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::hover());
        ui.painter().rect_filled(band, 0.0, theme::BOARD_BAR);
        ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(band.shrink2(egui::vec2(12.0, 6.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if running {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!(
                            "Hunting metadata & art: {done} of {total} \u{00B7} {matched} matched, {ambiguous} ambiguous"
                        ))
                        .size(12.0)
                        .color(theme::TEXT),
                    );
                } else {
                    let prefix = if cancelled { "Metadata hunt stopped" } else { "Metadata hunt complete" };
                    let mut parts = vec![format!("{matched} matched")];
                    if ambiguous > 0 {
                        parts.push(format!("{ambiguous} ambiguous"));
                    }
                    if no_match > 0 {
                        parts.push(format!("{no_match} unmatched"));
                    }
                    if errors > 0 {
                        parts.push(format!("{errors} failed"));
                    }
                    if applied_cnt > 0 {
                        parts.push(format!("{applied_cnt} applied"));
                    }
                    ui.label(
                        RichText::new(format!("{prefix}: {}", parts.join(" \u{00B7} ")))
                            .size(12.0)
                            .color(if matched > 0 { theme::OK_TEXT } else { theme::TEXT_2 }),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !running {
                        if ui.add(egui::Button::new(RichText::new("Dismiss").size(11.5)).corner_radius(6.0)).clicked() {
                            dismiss_req = true;
                        }
                    } else if ui.add(egui::Button::new(RichText::new("Cancel").size(11.5)).corner_radius(6.0)).clicked() {
                        cancel_req = true;
                    }
                    let rev_btn = egui::Button::new(
                        RichText::new(if batch.modal_open { "Reviewing\u{2026}" } else { "Review & apply" })
                            .size(11.5)
                            .color(theme::ACCENT_TEXT),
                    )
                    .fill(theme::ACCENT_FILL)
                    .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                    .corner_radius(6.0);
                    if ui.add(rev_btn).clicked() {
                        open_review = true;
                    }
                });
            },
        );
        if open_review {
            batch.modal_open = true;
        }
        if cancel_req {
            q.cancel();
        }
        if dismiss_req {
            q.cancel();
            self.lookup_batch = None;
        }
    }

    /// Review/apply modal for matched & ambiguous fields before committing to DB + `art-cache`.
    pub(super) fn lookup_review_modal_ui(&mut self, ctx: &egui::Context) {
        let lib_dir = self.library.as_ref().ok().map(|l| l.dir.clone());
        let pending_confirm = self
            .lookup_batch
            .as_ref()
            .and_then(|b| b.confirm_uids.clone());
        if let Some(uids) = pending_confirm {
            let mut confirm_start = false;
            let mut confirm_cancel = false;
            let n = uids.len();
            let est_secs = n as u64;
            let est_art_mb = (n as f64 * 0.25).round().max(1.0);
            egui::Window::new("Confirm library metadata hunt")
                .id(egui::Id::new("library-lookup-confirm-modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size([480.0, 210.0])
                .frame(
                    egui::Frame::new()
                        .fill(theme::BOARD_PANEL)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(10.0)
                        .inner_margin(16.0),
                )
                .show(ctx, |ui| {
                    ui.label(RichText::new("Whole-library metadata & art hunt (NB-001)").size(15.0).color(theme::TEXT));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "Found {n} unmatched tracks.\nEstimated time: ~{est_secs} s (rate-limited to 1 req/s).\nEstimated cache disk cost: ~{est_art_mb:.0} MB in art-cache.\nMusic files on disk are never touched."
                        ))
                        .size(12.0)
                        .color(theme::TEXT_2),
                    );
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Start hunt").fill(theme::ACCENT).stroke(egui::Stroke::NONE)).clicked() {
                            confirm_start = true;
                        }
                        if ui.button("Cancel").clicked() {
                            confirm_cancel = true;
                        }
                    });
                });
            if confirm_start {
                self.start_batch_lookup(&uids, false);
            } else if confirm_cancel {
                self.lookup_batch = None;
            }
            return;
        }
        let Some(ref mut batch) = self.lookup_batch else { return };
        if !batch.modal_open {
            return;
        }
        let Some(ref q) = batch.queue else {
            batch.modal_open = false;
            return;
        };

        let mut close_modal = false;
        let mut apply_all_selected = false;
        let mut accept_all_empty = false;
        let mut cancel_run = false;

        let mut open = true;
        egui::Window::new("Look up metadata & album art")
            .id(egui::Id::new("library-lookup-review-modal"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(740.0)
            .default_height(500.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x36, 0x3C, 0x46)))
                    .corner_radius(12.0)
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                let mut g = q.state.lock().unwrap_or_else(|e| e.into_inner());
                let total = g.items.len();
                let done = g.done;
                let running = g.running;

                let tok_id = egui::Id::new("library-lookup-discogs-token");
                let mut tok_ui = ui.ctx().data(|d| d.get_temp::<LookupTokenUi>(tok_id)).unwrap_or_default();

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Review online matches (MusicBrainz, Discogs, Beatport, iTunes) before saving to Crate's library and art cache.")
                            .size(12.0)
                            .color(theme::GREY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Discogs token").size(11.0).color(theme::TEXT_2))
                                    .stroke(egui::Stroke::new(1.0, if tok_ui.open { theme::ACCENT_LINE } else { theme::LINE2 }))
                                    .corner_radius(6.0),
                            )
                            .clicked()
                        {
                            tok_ui.open = !tok_ui.open;
                            if tok_ui.open && !tok_ui.loaded {
                                tok_ui.buf = crate::online_lookup::configured_discogs_token(None, lib_dir.as_deref()).unwrap_or_default();
                                tok_ui.loaded = true;
                            }
                        }
                    });
                });
                if tok_ui.open {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Discogs token:").size(11.0).color(theme::GREY));
                        ui.add(
                            egui::TextEdit::singleline(&mut tok_ui.buf)
                                .password(true)
                                .hint_text("Optional personal token (or CRATE_DISCOGS_TOKEN)")
                                .desired_width(220.0),
                        );
                        if ui.add(egui::Button::new(RichText::new("Save").size(11.0)).corner_radius(5.0)).clicked() {
                            if let Some(ref d) = lib_dir {
                                crate::online_lookup::save_discogs_token_to_prefs(d, &tok_ui.buf);
                            } else {
                                crate::online_lookup::set_active_discogs_token((!tok_ui.buf.trim().is_empty()).then_some(tok_ui.buf.trim()));
                            }
                            tok_ui.open = false;
                        }
                        if ui.add(egui::Button::new(RichText::new("Clear").size(11.0)).corner_radius(5.0)).clicked() {
                            tok_ui.buf.clear();
                            if let Some(ref d) = lib_dir {
                                crate::online_lookup::save_discogs_token_to_prefs(d, "");
                            } else {
                                crate::online_lookup::set_active_discogs_token(None);
                            }
                            tok_ui.open = false;
                        }
                    });
                }
                ui.ctx().data_mut(|d| d.insert_temp(tok_id, tok_ui));
                ui.add_space(6.0);
                let frac = if total > 0 { done as f32 / total as f32 } else { 1.0 };
                ui.add(
                    egui::ProgressBar::new(frac).text(format!(
                        "{done} of {total} checked \u{00B7} {} matched \u{00B7} {} ambiguous",
                        g.matched, g.ambiguous
                    )),
                );
                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .max_height(350.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (idx, item) in g.items.iter_mut().enumerate() {
                            let label_title = if item.query.title.is_empty() {
                                item.query.file_stem.clone()
                            } else {
                                item.query.title.clone()
                            };
                            let header_line = if item.query.artist.is_empty() {
                                label_title
                            } else {
                                format!("{} \u{2014} {}", item.query.artist, label_title)
                            };
                            let has_ambig = item.has_ambiguous();
                            let border = if item.applied {
                                theme::OK_LINE
                            } else if has_ambig {
                                theme::WARN_LINE
                            } else {
                                theme::BOARD_LINE
                            };
                            egui::Frame::new()
                                .fill(theme::BOARD_BAR)
                                .stroke(egui::Stroke::new(1.0, border))
                                .corner_radius(8.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&header_line).font(theme::semibold(12.5)).color(theme::TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            match &item.status {
                                                BatchItemStatus::Pending => {
                                                    ui.label(RichText::new("Queued").size(11.0).color(theme::GREY));
                                                }
                                                BatchItemStatus::Fetching => {
                                                    ui.spinner();
                                                    ui.label(RichText::new("Looking up\u{2026}").size(11.0).color(theme::ACCENT_TEXT));
                                                }
                                                BatchItemStatus::NoMatch => {
                                                    ui.label(RichText::new("No match").size(11.0).color(theme::GREY));
                                                }
                                                BatchItemStatus::Error(e) => {
                                                    ui.label(RichText::new(e).size(11.0).color(theme::DANGER));
                                                }
                                                BatchItemStatus::Matched(cands) => {
                                                    let sel_cand = cands.get(item.selected_candidate);
                                                    let src = sel_cand.map(|c| c.source.as_str()).filter(|s| !s.is_empty()).unwrap_or("Online");
                                                    let pct = sel_cand.map(|c| c.score).unwrap_or(0);
                                                    if item.applied {
                                                        ui.label(RichText::new(format!("\u{2713} Applied ({src})")).size(11.0).color(theme::OK_TEXT));
                                                    } else if has_ambig {
                                                        ui.label(
                                                            RichText::new(format!("{src} {pct}% \u{00B7} Ambiguous fields \u{2014} review"))
                                                                .size(11.0)
                                                                .color(theme::WARN_TEXT),
                                                        );
                                                    } else {
                                                        ui.label(
                                                            RichText::new(format!("{src} {pct}%"))
                                                                .size(11.0)
                                                                .color(theme::OK_TEXT),
                                                        );
                                                    }
                                                }
                                            }
                                        });
                                    });

                                    let mut next_cand: Option<usize> = None;
                                    let mut has_art_ready = false;
                                    if let BatchItemStatus::Matched(ref cands) = item.status {
                                        if cands.len() > 1 {
                                            ui.add_space(4.0);
                                            ui.horizontal_wrapped(|ui| {
                                                for (ci, c) in cands.iter().enumerate() {
                                                    let sel = ci == item.selected_candidate;
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(format!("{} #{} ({}%)", c.source, ci + 1, c.score))
                                                                    .size(11.0)
                                                                    .color(if sel { theme::ACCENT_TEXT } else { theme::TEXT_2 }),
                                                            )
                                                            .fill(if sel { theme::SEL } else { theme::BOARD_RAISE })
                                                            .stroke(egui::Stroke::new(1.0, if sel { theme::ACCENT_LINE } else { theme::LINE2 }))
                                                            .corner_radius(5.0),
                                                        )
                                                        .clicked()
                                                    {
                                                        next_cand = Some(ci);
                                                    }
                                                }
                                            });
                                        }
                                        has_art_ready = cands
                                            .get(item.selected_candidate)
                                            .is_some_and(|c| c.cover_bytes.is_some());
                                    }
                                    if let Some(ci) = next_cand {
                                        item.selected_candidate = ci;
                                        item.recompute_proposals();
                                    }

                                    if !item.proposals.is_empty() || has_art_ready {
                                        ui.add_space(4.0);
                                        for (pi, prop) in item.proposals.iter_mut().enumerate() {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.push_id((idx, pi), |ui| {
                                                    ui.checkbox(&mut prop.selected, "");
                                                });
                                                ui.label(RichText::new(format!("{}:", prop.field)).size(11.5).color(theme::GREY));
                                                match prop.kind {
                                                    FieldMatchKind::FillEmpty => {
                                                        ui.label(RichText::new(&prop.suggested).size(11.5).color(theme::OK_TEXT));
                                                    }
                                                    FieldMatchKind::AmbiguousConflict => {
                                                        ui.label(RichText::new(&prop.current).size(11.5).color(theme::TEXT_2));
                                                        ui.label(RichText::new("\u{2192}").size(11.5).color(theme::WARN_TEXT));
                                                        ui.label(RichText::new(&prop.suggested).size(11.5).color(theme::WARN_TEXT));
                                                        ui.label(RichText::new("(differs)").size(10.5).color(theme::GREY));
                                                    }
                                                    FieldMatchKind::Identical => {}
                                                }
                                            });
                                        }
                                        if has_art_ready {
                                            ui.horizontal(|ui| {
                                                ui.push_id(("art", idx), |ui| {
                                                    ui.checkbox(&mut item.apply_art, "");
                                                });
                                                let lbl = if item.existing.has_art {
                                                    "Cover art ready (replaces cached artwork)"
                                                } else {
                                                    "Cover art ready (saves to art-cache)"
                                                };
                                                ui.label(
                                                    RichText::new(lbl)
                                                        .size(11.5)
                                                        .color(if item.existing.has_art { theme::WARN_TEXT } else { theme::OK_TEXT }),
                                                );
                                            });
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                        }
                    });

                ui.add_space(10.0);
                let pending_tracks = g.items.iter().filter(|i| i.has_pending_changes()).count();
                ui.horizontal(|ui| {
                    let apply_btn = egui::Button::new(
                        RichText::new(format!("Apply selected ({pending_tracks})"))
                            .size(12.5)
                            .color(if pending_tracks > 0 { theme::ACCENT_TEXT } else { theme::GREY }),
                    )
                    .fill(if pending_tracks > 0 { theme::ACCENT_FILL } else { theme::BOARD_RAISE })
                    .stroke(egui::Stroke::new(1.0, if pending_tracks > 0 { theme::ACCENT_LINE } else { theme::LINE2 }))
                    .corner_radius(8.0);
                    if ui.add_enabled(pending_tracks > 0, apply_btn).clicked() {
                        apply_all_selected = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Accept all empty fields").size(12.0)).corner_radius(8.0)).clicked() {
                        accept_all_empty = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Close").size(12.0)).corner_radius(8.0)).clicked() {
                            close_modal = true;
                        }
                        if running && ui.add(egui::Button::new(RichText::new("Stop hunt").size(12.0)).corner_radius(8.0)).clicked() {
                            cancel_run = true;
                        }
                    });
                });
            });

        if !open || close_modal {
            batch.modal_open = false;
        }
        if cancel_run {
            q.cancel();
        }
        if accept_all_empty {
            let mut g = q.state.lock().unwrap_or_else(|e| e.into_inner());
            for item in &mut g.items {
                if !item.applied {
                    item.select_all_empty();
                }
            }
            apply_all_selected = true;
        }
        if apply_all_selected {
            self.commit_batch_lookup_selection();
        }
    }

    fn commit_batch_lookup_selection(&mut self) {
        let Ok(lib) = &self.library else { return };
        let h = lib.handle.clone();
        let dir = lib.dir.clone();
        let Some(ref batch) = self.lookup_batch else { return };
        let Some(ref q) = batch.queue else { return };

        let mut to_sync = Vec::new();
        let mut any_db_reload = false;
        {
            let mut g = q.state.lock().unwrap_or_else(|e| e.into_inner());
            for item in &mut g.items {
                if !item.has_pending_changes() {
                    continue;
                }
                let fields: Vec<(String, String)> = item
                    .proposals
                    .iter()
                    .filter(|p| p.selected)
                    .map(|p| (p.field.clone(), p.suggested.clone()))
                    .collect();
                let cover_bytes = if item.apply_art {
                    if let BatchItemStatus::Matched(ref cands) = item.status {
                        cands.get(item.selected_candidate).and_then(|c| c.cover_bytes.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                let rev = h
                    .get_record(item.query.uid)
                    .map(|r| r.rev)
                    .unwrap_or(0);
                match apply_lookup_match_to_library(
                    &h,
                    &dir,
                    item.query.uid,
                    rev,
                    &fields,
                    cover_bytes.as_deref(),
                ) {
                    Ok(summary) => {
                        item.applied = true;
                        if summary.db_reloaded {
                            any_db_reload = true;
                        }
                        if summary.fields_saved > 0 || summary.art_saved_path.is_some() {
                            to_sync.push(item.query.uid);
                        }
                    }
                    Err(e) => {
                        self.table.error = Some(e);
                    }
                }
            }
        }
        if any_db_reload {
            self.table.reload_keep(&crate::table::LibrarySource(h));
        }
        for uid in to_sync {
            self.ed_emit_sync(
                uid,
                combine_api::crate_sync::CrateSyncOp::UpsertTrack {
                    fingerprint_hi: 0,
                    fingerprint_lo: 0,
                },
            );
        }
    }
}
