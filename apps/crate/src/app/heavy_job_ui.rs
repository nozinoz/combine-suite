//! NB-001: Shared `ConfirmHeavyJob` modal + full-library stem batch runner UI.

use super::CrateApp;
use crate::heavy_job::{format_bytes, format_count, format_duration, ConfirmHeavyJob, HeavyJobKind, StemTarget};
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, Visibility, PAGE_MAX};
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Background full-library stem generation queue (pauses automatically while DECKS plays).
pub struct StemBatchJob {
    pub total: usize,
    pub done: Arc<AtomicUsize>,
    pub succeeded: Arc<AtomicUsize>,
    pub failed: Arc<AtomicUsize>,
    pub current: Arc<Mutex<String>>,
    pub finished: Arc<AtomicBool>,
    pub paused_by_decks: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub last_error: Arc<Mutex<Option<String>>>,
}

impl StemBatchJob {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl CrateApp {
    /// Collects visible tracks with existing audio files that do not yet have stems,
    /// and opens the NB-001 `ConfirmHeavyJob` modal.
    pub(super) fn prompt_full_library_stems(&mut self) {
        let Ok(lib) = &self.library else {
            self.table.error = Some("Open a library first before generating stems.".into());
            return;
        };
        let store = crate::stems_store::effective_stems_store(&self.dir);
        let mut missing: Vec<StemTarget> = Vec::new();
        let mut after = None;
        loop {
            let Ok(page) = lib.handle.list_page(ListQuery {
                sort: SortKey::Title,
                dir: Dir::Asc,
                after: after.take(),
                limit: Some(PAGE_MAX),
                filter: Filter {
                    visibility: Visibility::Visible,
                    ..Default::default()
                },
                columns: ColumnSet(vec![Column::Title, Column::Path]),
            }) else {
                break;
            };
            for r in page.rows {
                let Some(path_str) = r.path.as_deref().filter(|p| !p.is_empty()) else {
                    continue;
                };
                let p = Path::new(path_str);
                if !p.is_file() {
                    continue;
                }
                if crate::mashup::stems_entry(&store, p).is_none() {
                    let title = r
                        .title
                        .clone()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or_else(|| {
                            p.file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Track")
                                .to_string()
                        });
                    missing.push((r.uid, p.to_path_buf(), title));
                }
            }
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        if missing.is_empty() {
            if let Some(dlg) = self.stems_dlg.as_mut() {
                dlg.status = Some("All available library tracks already have stems.".into());
            } else {
                self.table.error = Some("All available library tracks already have stems.".into());
            }
            return;
        }
        self.heavy_job_confirm = Some(ConfirmHeavyJob::for_full_stems(missing));
    }

    /// Starts the confirmed full-library stem generation worker.
    pub(super) fn execute_full_library_stems(&mut self, tracks: Vec<StemTarget>, ctx: &egui::Context) {
        if let Some(prev) = self.stem_batch.take() {
            prev.cancel();
        }
        let eng = super::editor_stems::detect_engine();
        let det = combine_io::stems_runtime::detect_backends(None, None);
        if det.preferred_backend().is_none() && !eng.ready() {
            let msg = eng.summary();
            if let Some(dlg) = self.stems_dlg.as_mut() {
                dlg.status = Some(msg.clone());
            } else {
                self.table.error = Some(msg);
            }
            return;
        }
        let store = crate::stems_store::effective_stems_store(&self.dir);
        let lib_dir = self.dir.clone();
        let total = tracks.len();
        let done = Arc::new(AtomicUsize::new(0));
        let succeeded = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicUsize::new(0));
        let current = Arc::new(Mutex::new(String::new()));
        let finished = Arc::new(AtomicBool::new(false));
        let paused_by_decks = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let last_error = Arc::new(Mutex::new(None));

        let job = StemBatchJob {
            total,
            done: done.clone(),
            succeeded: succeeded.clone(),
            failed: failed.clone(),
            current: current.clone(),
            finished: finished.clone(),
            paused_by_decks: paused_by_decks.clone(),
            cancel: cancel.clone(),
            last_error: last_error.clone(),
        };
        let ctx_bg = ctx.clone();
        let models_dir = eng.models_dir.clone().unwrap_or_else(|| eng.checked_models_dir.clone());
        let exe_opt = eng.exe.clone();

        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&store);
            let cache_db = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .map(|l| l.join("Combine").join("Crate").join("stem_cache.sqlite3"))
                .unwrap_or_else(|| store.join("stem_cache.sqlite3"));

            for (_uid, song_path, title) in tracks {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                while paused_by_decks.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(mut g) = current.lock() {
                    *g = title.clone();
                }
                ctx_bg.request_repaint();

                let res: Result<(), String> = if let Some(ref install) = det
                    .photon
                    .as_ref()
                    .filter(|p| p.has_models())
                    .cloned()
                {
                    let key = crate::mashup::content_key(&song_path)
                        .ok_or_else(|| format!("Could not fingerprint '{}'", song_path.display()));
                    match key {
                        Ok(k) => {
                            let dest_dir = store.join(format!("{k}-standard"));
                            match crate::prelisten::decode(&song_path) {
                                Ok(dec) => combine_io::stems_runtime::separate_to_four_stem_flac_store(
                                    install,
                                    &cache_db,
                                    &dest_dir,
                                    &k,
                                    combine_engine::stems::StemAlgorithm::Music4Stems,
                                    &dec.data,
                                    dec.sr,
                                    0,
                                    &cancel,
                                    |_| {},
                                )
                                .map(|_| ()),
                                Err(e) => Err(e),
                            }
                        }
                        Err(e) => Err(e),
                    }
                } else if let Some(ref exe) = exe_opt {
                    let mut cmd = std::process::Command::new(exe);
                    cmd.args(["--separate"])
                        .arg(&song_path)
                        .arg("standard")
                        .arg(&models_dir)
                        .arg(&store)
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
                    }
                    match cmd.status() {
                        Ok(st) if st.success() => Ok(()),
                        Ok(st) => Err(format!("Stem process exited with {st}")),
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("No stem separation engine available.".into())
                };

                match res {
                    Ok(()) => {
                        succeeded.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        if let Ok(mut g) = last_error.lock() {
                            *g = Some(e);
                        }
                    }
                }
                done.fetch_add(1, Ordering::Relaxed);
                ctx_bg.request_repaint();
            }
            let _ = lib_dir;
            finished.store(true, Ordering::Relaxed);
            ctx_bg.request_repaint();
        });

        self.stem_batch = Some(job);
    }

    /// Renders the NB-001 `ConfirmHeavyJob` modal and dispatches execution ONLY after explicit confirmation.
    pub(super) fn confirm_heavy_job_modal_ui(&mut self, ctx: &egui::Context) {
        let Some(ref mut job) = self.heavy_job_confirm else {
            return;
        };
        let mut clicked_confirm = false;
        let mut clicked_cancel = false;

        egui::Area::new(egui::Id::unique("confirm-heavy-job-veil"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let r = ctx.content_rect();
                ui.allocate_rect(r, egui::Sense::click());
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(155));
            });

        egui::Window::new("Confirm whole-library operation")
            .id(egui::Id::unique("confirm-heavy-job-modal"))
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size([520.0, 290.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::WARN_LINE))
                    .corner_radius(10.0)
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(theme::WARN_FILL)
                        .stroke(egui::Stroke::new(1.0, theme::WARN_LINE))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(RichText::new("NB-001 PRE-FLIGHT CHECK").size(10.5).color(theme::WARN_TEXT));
                        });
                    ui.add_space(6.0);
                    ui.label(RichText::new(job.estimate.title).size(15.5).color(theme::TEXT));
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(&job.estimate.summary_line)
                        .size(12.0)
                        .color(theme::TEXT_2),
                );
                ui.add_space(10.0);

                egui::Frame::new()
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(8.0)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::Grid::new("heavy-job-metrics")
                            .num_columns(2)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Estimated tracks").size(12.0).color(theme::GREY));
                                ui.label(RichText::new(format_count(job.estimate.track_count)).size(12.0).color(theme::TEXT));
                                ui.end_row();

                                ui.label(RichText::new("Processing time").size(12.0).color(theme::GREY));
                                ui.label(RichText::new(format_duration(job.estimate.estimated_secs)).size(12.0).color(theme::TEXT));
                                ui.end_row();

                                ui.label(RichText::new("CPU / I/O impact").size(12.0).color(theme::GREY));
                                ui.label(RichText::new(job.estimate.cpu_impact).size(12.0).color(theme::WARN_TEXT));
                                ui.end_row();

                                ui.label(RichText::new("Estimated disk cost").size(12.0).color(theme::GREY));
                                ui.label(RichText::new(format_bytes(job.estimate.disk_cost_bytes)).size(12.0).color(theme::TEXT));
                                ui.end_row();
                            });
                    });

                ui.add_space(8.0);
                ui.label(RichText::new(job.estimate.safety_note).size(11.5).color(theme::OK_TEXT));
                ui.add_space(14.0);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Confirm & Start").size(12.5).color(Color32::WHITE))
                                .fill(theme::ACCENT)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(6.0),
                        )
                        .clicked()
                    {
                        clicked_confirm = true;
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("Cancel").size(12.5)).corner_radius(6.0))
                        .clicked()
                    {
                        clicked_cancel = true;
                    }
                });
            });

        if clicked_cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            job.cancel();
            self.heavy_job_confirm = None;
            return;
        }
        if clicked_confirm {
            job.confirm();
        }
        if let Some(kind) = ConfirmHeavyJob::try_take_confirmed(&mut self.heavy_job_confirm) {
            match kind {
                HeavyJobKind::HuntAllUnmatched { uids } => {
                    self.start_batch_lookup(&uids, false);
                }
                HeavyJobKind::FullLibraryStems { tracks } => {
                    self.execute_full_library_stems(tracks, ctx);
                }
                HeavyJobKind::DuplicateHashScan { .. } => {
                    self.execute_duplicate_scan(ctx);
                }
            }
        }
    }

    /// Non-blocking banner shown while a confirmed full-library stem batch is running.
    pub(super) fn stem_batch_banner_ui(&mut self, ui: &mut egui::Ui, pause_while_decks: bool) {
        let Some(ref job) = self.stem_batch else {
            return;
        };
        job.paused_by_decks.store(pause_while_decks, Ordering::Relaxed);
        let done = job.done.load(Ordering::Relaxed);
        let ok = job.succeeded.load(Ordering::Relaxed);
        let fail = job.failed.load(Ordering::Relaxed);
        let finished = job.finished.load(Ordering::Relaxed);
        let cur = job.current.lock().map(|g| g.clone()).unwrap_or_default();
        let err = job.last_error.lock().ok().and_then(|g| g.clone());
        if !finished {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }

        let mut cancel_req = false;
        let mut dismiss_req = false;
        let (band, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::hover());
        ui.painter().rect_filled(band, 0.0, theme::BOARD_BAR);
        ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(band.shrink2(egui::vec2(12.0, 6.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                if !finished {
                    ui.spinner();
                    let status = if pause_while_decks {
                        format!("Stems batch paused (DECKS live): {done} of {} done", job.total)
                    } else if cur.is_empty() {
                        format!("Generating stems: {done} of {} tracks", job.total)
                    } else {
                        format!("Generating stems ({done}/{}): {cur}", job.total)
                    };
                    ui.label(RichText::new(status).size(12.0).color(theme::TEXT));
                } else {
                    let msg = if let Some(e) = err.filter(|_| fail > 0 && ok == 0) {
                        format!("Stem batch stopped: {e}")
                    } else {
                        format!("Stem batch complete: {ok} generated, {fail} failed")
                    };
                    ui.label(RichText::new(msg).size(12.0).color(if fail > 0 { theme::WARN_TEXT } else { theme::OK_TEXT }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if finished {
                        if ui.add(egui::Button::new(RichText::new("Dismiss").size(11.5)).corner_radius(6.0)).clicked() {
                            dismiss_req = true;
                        }
                    } else if ui.add(egui::Button::new(RichText::new("Cancel").size(11.5)).corner_radius(6.0)).clicked() {
                        cancel_req = true;
                    }
                });
            },
        );
        if cancel_req {
            job.cancel();
        }
        if dismiss_req {
            job.cancel();
            self.stem_batch = None;
        }
    }
}
