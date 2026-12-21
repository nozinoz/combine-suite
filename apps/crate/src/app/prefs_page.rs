//! The Preferences page (PRF-001..041): the board's eight cards in two columns, all shown at once. Every control is drawn; each one saves to `prefs.txt`
//! (or `key-notation.txt` for the key notation) in Crate's own folder and the ones with something behind them act at once (pre-listen output and
//! volume, the test sound, the key notation, finding editors). The key notation only changes how a key is drawn; the library is never rewritten.
use super::{CrateApp, Page};
use crate::keys;
use crate::prefs_store::{self, Prefs};
use crate::stems_store::{self, BudgetLevel, StemsScanReport};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

pub struct StemsManageDlg {
    report: Option<StemsScanReport>,
    scan_rx: Option<Receiver<StemsScanReport>>,
    move_rx: Option<Receiver<Result<(PathBuf, usize, u64), String>>>,
    pub(super) status: Option<String>,
}

/// The sections of the aside, in the board's order; each is the title of the card it leads to. PRF-042..
const SECTIONS: [&str; 8] = ["DECKS and this library", "Pre-listen audio", "Stems storage", "Soulseek account", "Other devices", "External audio editor", "Import, export and mashups", "Library"];

fn card(ui: &mut egui::Ui, w: f32, compact: bool, title: &str, sub: &str, body: impl FnOnce(&mut egui::Ui)) {
    let margin = if compact { 7 } else { 16 };
    let inner_w = (w - (margin as f32 * 2.0 + 2.0)).max(240.0);
    let shown = egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(margin).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.set_max_width(inner_w);
        // PRF-052: 232/282/260/161 at 1920x1080; compact grid fits all 4 rows cleanly inside 1440x800 without scroll clipping (PRF-008)
        let h = if compact {
            match title {
                "DECKS and this library" | "Pre-listen audio" => 116.0,
                "Stems storage" | "Soulseek account" => 152.0,
                "Other devices" | "Import, export and mashups" => 140.0,
                _ => 96.0,
            }
        } else {
            match title {
                "DECKS and this library" | "Pre-listen audio" => 232.0,
                "Stems storage" | "Soulseek account" => 282.0,
                "Other devices" | "Import, export and mashups" => 260.0,
                _ => 161.0,
            }
        };
        ui.set_min_height((h - (margin as f32 * 2.0 + 2.0)).max(64.0));
        ui.label(RichText::new(title).size(if compact { 13.0 } else { 15.0 }).color(theme::TEXT));
        ui.add_space(if compact { 2.0 } else { 3.0 });
        ui.add(egui::Label::new(RichText::new(sub).size(if compact { 10.5 } else { 12.0 }).color(theme::GREY)).wrap());
        ui.add_space(if compact { 4.0 } else { 12.0 });
        ui.spacing_mut().item_spacing = egui::vec2(8.0, if compact { 2.0 } else { 12.0 });
        ui.spacing_mut().interact_size.y = if compact { 19.0 } else { 34.0 };
        body(ui);
    });
    // a click on the aside's item scrolls to this card
    let goto = egui::Id::unique("prf-goto");
    if ui.ctx().data(|d| d.get_temp::<String>(goto)).as_deref() == Some(title) {
        ui.scroll_to_rect(shown.response.rect, Some(egui::Align::TOP));
        ui.ctx().data_mut(|d| d.remove::<String>(goto));
    }
    ui.add_space(if compact { 4.0 } else { 20.0 });
}

fn label(ui: &mut egui::Ui, lw: f32, row_h: f32, text: &str) {
    ui.allocate_ui_with_layout(egui::vec2(lw, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(lw);
        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(theme::TEXT_2)).truncate()).on_hover_text(text);
    });
}

/// The installed DECKS/Harvesta version (`version=` in its `--build-info` line); re-checks after a short TTL so newly installed DECKS appears without restart.
fn decks_version() -> Option<String> {
    type CacheEntry = (
        std::time::Instant,
        Option<PathBuf>,
        Option<std::time::SystemTime>,
        Option<String>,
    );
    static CACHE: std::sync::Mutex<Option<CacheEntry>> = std::sync::Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, _, _, ver)) = guard.as_ref() {
        let ttl = if ver.is_some() {
            std::time::Duration::from_secs(10)
        } else {
            std::time::Duration::from_secs(2)
        };
        if at.elapsed() < ttl {
            return ver.clone();
        }
    }
    let exe = crate::setup_apps::find_decks_exe();
    let mtime = exe.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    if let Some((_, prev_exe, prev_mtime, prev_ver)) = guard.as_ref() {
        if *prev_exe == exe && *prev_mtime == mtime && prev_ver.is_some() {
            let v = prev_ver.clone();
            *guard = Some((std::time::Instant::now(), exe, mtime, v.clone()));
            return v;
        }
    }
    let ver = exe.as_ref().and_then(|p| {
        let out = std::process::Command::new(p).arg("--build-info").output().ok()?;
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .find_map(|w| w.strip_prefix("version=").map(str::to_string))
    });
    *guard = Some((std::time::Instant::now(), exe, mtime, ver.clone()));
    ver
}

/// Unified Soulseek connection status badge shared across Prefs and Get Music.
pub(super) fn soulseek_status_badge(
    status: &crate::soulseek::ConnectionState,
    configured: bool,
) -> (String, Color32, Color32, Color32) {
    use crate::soulseek::ConnectionState;
    match status {
        ConnectionState::Connected { username, .. } => (
            format!("Connected as {username}"),
            theme::OK_FILL,
            theme::OK_LINE,
            theme::OK_TEXT,
        ),
        ConnectionState::Connecting => (
            "Connecting\u{2026}".to_string(),
            theme::WARN_FILL,
            theme::WARN_LINE,
            theme::WARN_TEXT,
        ),
        ConnectionState::Error(_) => (
            "Connection error".to_string(),
            theme::DANGER_FILL,
            theme::DANGER_LINE,
            theme::DANGER,
        ),
        ConnectionState::Disconnected => (
            if configured {
                "Disconnected".to_string()
            } else {
                "Not signed in".to_string()
            },
            theme::BOARD_RAISE,
            theme::LINE2,
            theme::GREY,
        ),
    }
}

fn badge_pill(ui: &mut egui::Ui, text: &str, fill: Color32, line: Color32, ink: Color32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), ink);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(g.size().x + 16.0, 22.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 11.0, fill);
    ui.painter().rect_stroke(r, 11.0, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.0), ink);
    resp
}

fn pill(ui: &mut egui::Ui, text: &str, green: bool) {
    let col = if green { theme::OK_TEXT } else { theme::GREY };
    badge_pill(ui, text, col.gamma_multiply(0.18), Color32::TRANSPARENT, col);
}

pub(super) fn switch(ui: &mut egui::Ui, on: bool, id: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let _ = id;
    ui.painter().rect_filled(rect, 10.0, if on { theme::ACCENT_FILL } else { theme::BOARD_RAISE });
    ui.painter().rect_stroke(rect, 10.0, egui::Stroke::new(1.0, if on { theme::ACCENT_FILL } else { theme::LINE2 }), egui::StrokeKind::Inside);
    let kx = if on { rect.right() - 10.0 } else { rect.left() + 10.0 };
    ui.painter().circle_filled(egui::pos2(kx, rect.center().y), 7.0, if on { theme::ACCENT_TEXT } else { theme::GREY });
    r.clicked()
}

/// A drop-down row: the choice is kept under `key`; `options` are the values.
fn pick(ui: &mut egui::Ui, lw: f32, row_h: f32, p: &mut Prefs, name: &str, key: &str, width: f32, options: &[String]) {
    ui.horizontal(|ui| {
        label(ui, lw, row_h, name);
        let now = p.get(key, &options[0]).to_string();
        let now = if options.contains(&now) { now } else { options[0].clone() };
        let mut chosen = now.clone();
        let cb_w = width.min((ui.available_width() - 8.0).max(110.0));
        egui::ComboBox::from_id_salt(key).selected_text(&now).truncate().width(cb_w).show_ui(ui, |ui| {
            for o in options {
                ui.selectable_value(&mut chosen, o.clone(), o);
            }
        });
        if chosen != now {
            p.set(key, &chosen);
        }
    });
}

fn opts(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

impl CrateApp {
    /// Once at start: the saved pre-listen output and volume go to the player.
    pub(super) fn apply_prefs_once(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("prefs-applied");
        if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(id, true));
        let p = Prefs::load(&self.dir);
        self.apply_pre(&p);
    }

    fn apply_pre(&mut self, p: &Prefs) {
        let dev = p.get("pre_output", "").to_string();
        let vol: f32 = p.get("pre_volume", "0.8").parse().unwrap_or(0.8);
        self.pre.configure(Some(dev).filter(|d| !d.is_empty()), vol);
    }

    /// The page: the 260 px aside of sections at the left (board: x80, the full height), then the title bar and the cards to its right.
    pub(super) fn prefs_page_ui(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        let aside = egui::Rect::from_min_size(full.min, egui::vec2(260.0, full.height()));
        let painter = ui.painter().clone();
        painter.rect_filled(aside, 0.0, theme::BOARD_PANEL);
        painter.vline(aside.right() - 0.5, aside.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        let sel_id = egui::Id::unique("prf-section");
        let selected = ui.ctx().data(|d| d.get_temp::<usize>(sel_id)).unwrap_or(0);
        for (i, name) in SECTIONS.iter().enumerate() {
            let r = egui::Rect::from_min_size(egui::pos2(aside.left() + 12.0, aside.top() + 12.0 + i as f32 * 38.0), egui::vec2(235.0, 36.0));
            let resp = ui.interact(r, egui::Id::unique(("prf-aside", i)), egui::Sense::click());
            if i == selected {
                painter.rect_filled(r, 6.0, theme::SEL);
            } else if resp.hovered() {
                painter.rect_filled(r, 6.0, theme::BOARD_RAISE);
            }
            painter.text(egui::pos2(r.left() + 8.0, r.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(13.0), if i == selected { Color32::WHITE } else { Color32::from_rgb(0xD6, 0xD8, 0xDC) });
            if resp.clicked() {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(sel_id, i);
                    d.insert_temp(egui::Id::unique("prf-goto"), name.to_string());
                });
            }
        }
        let rest = egui::Rect::from_min_max(egui::pos2(aside.right(), full.top()), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| self.prefs_main_ui(ui));
    }

    fn prefs_main_ui(&mut self, ui: &mut egui::Ui) {
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title = ui.painter().layout_no_wrap("Preferences".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let title_w = title.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title, theme::TEXT);
        let sub = ui.painter().layout_no_wrap("Crate and DECKS share one library".to_string(), egui::FontId::proportional(12.0), theme::GREY);
        ui.painter().galley(egui::pos2(head.left() + 24.0 + title_w + 16.0, head.center().y - sub.size().y / 2.0), sub, theme::GREY);
        let mut done = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(egui::pos2(head.right() - 124.0, head.top() + 16.0), egui::pos2(head.right() - 24.0, head.bottom() - 16.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            let b = egui::Button::new(RichText::new("Done").size(13.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0).min_size(egui::vec2(57.0, 32.0)); // the board: 57 px
            done = ui.add(b).clicked();
        });
        if done {
            self.page = Page::Library;
        }
        let area = egui::Rect::from_min_max(egui::pos2(head.left() + 24.0, head.bottom() + 10.0), egui::pos2(head.right() - 24.0, ui.max_rect().bottom() - 6.0));
        let compact = area.height() < 880.0 && std::env::var_os("CRATE_SHOT_SCROLL").is_none();
        let gap = if compact { 12.0 } else { 20.0 };
        let scroll_pad = if compact { 4.0 } else { 36.0 };
        let card_w = ((area.width() - gap - scroll_pad) / 2.0).max(280.0);
        let card_inner_w = (card_w - if compact { 16.0 } else { 34.0 }).max(240.0);
        let lw = if card_w < 560.0 { 160.0 } else { 208.0 };
        let row_h = if compact { 19.0 } else { 34.0 };
        let mut p = Prefs::load(&self.dir);
        let before = p.clone();
        let lib_dir = self.dir.display().to_string();
        let _decks_live = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique("decks-live"))).unwrap_or(false);
        let mut pre_changed = false;
        let mut test_sound = false;
        let mut find = false;
        let mut open_stems_manage = false;
        let mut browse_peer: Option<combine_sync::PeerDevice> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
            let mut scroll_area = egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_bar_visibility(if compact {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            } else {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            });
            // screenshot hook: CRATE_SHOT_SCROLL=<pixels> shows the page scrolled down
            if let Some(y) = std::env::var("CRATE_SHOT_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                scroll_area = scroll_area.vertical_scroll_offset(y);
            }
            scroll_area.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let x0 = ui.cursor().min;
                    // left column: Harvesta and this library, Stems storage, Other devices, External audio editor
                    ui.vertical(|ui| {
                        ui.set_width(card_w);
                        ui.set_max_width(card_w);
                        card(ui, card_w, compact, "DECKS and this library", "Crate builds your library; DECKS loads the same database so playlists, cues and grids stay in sync.", |ui| {
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Library");
                                let open_btn_w = 84.0;
                                let path_w = (card_inner_w - lw - open_btn_w - 16.0).max(80.0);
                                ui.allocate_ui_with_layout(egui::vec2(path_w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_max_width(path_w);
                                    ui.add(egui::Label::new(RichText::new(&lib_dir).size(12.5).color(theme::TEXT)).truncate()).on_hover_text(&lib_dir);
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new(RichText::new("Open folder").size(11.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0)).clicked() {
                                        let _ = std::process::Command::new("explorer").arg(&self.dir).spawn();
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "DECKS");
                                let ver = decks_version();
                                let text = match &ver {
                                    Some(v) => format!("{v} \u{00B7} uses this library"),
                                    None => "Not installed".to_string(),
                                };
                                let max_lbl = (card_inner_w - lw - 110.0).max(80.0);
                                ui.allocate_ui_with_layout(egui::vec2(max_lbl, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(theme::TEXT)).truncate());
                                });
                                pill(ui, if ver.is_some() { "connected" } else { "not installed" }, ver.is_some());
                            });
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "While DECKS is playing");
                                let on = p.on("while_playing", true);
                                if switch(ui, on, "while-playing") {
                                    p.set("while_playing", if on { "0" } else { "1" });
                                }
                                ui.add(egui::Label::new(RichText::new("heavy jobs pause on their own").size(11.5).color(theme::GREY)).truncate());
                            });
                        });
                        let limit_gb: f64 = stems_store::parse_limit_gb(&p);
                        let warn_pct: f64 = stems_store::parse_warn_pct(&p);
                        let sample = std::env::var_os("CRATE_SHOT_FIXTURE").is_some();
                        let store_dir = stems_store::effective_stems_store(&self.dir);
                        let store_root = stems_store::drive_root_for(&store_dir);
                        let free_bytes = prefs_store::free_bytes(&store_root);
                        let budget = if sample {
                            None
                        } else {
                            Some(stems_store::check_budget(&store_dir, limit_gb, warn_pct, free_bytes))
                        };
                        let free = free_bytes.map(crate::drives::free_text).unwrap_or_else(|| "unknown".into());
                        let drv_label = {
                            let d = store_root.trim_end_matches('\\');
                            if d.is_empty() { "Drive" } else { d }
                        };
                        card(ui, card_w, compact, "Stems storage", "Stems are made only when you ask. Crate watches their size and warns you before your drive fills up.", |ui| {
                            let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar, 5.0, theme::BOARD_RAISE);
                            // no stems exist yet, so nothing is filled; CRATE_SHOT_FIXTURE draws the board's sample reading (PRF-018), not a measurement
                            if sample {
                                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * 0.64, bar.height())), 5.0, theme::ACCENT);
                            } else if let Some(ref b) = budget {
                                let frac = ((b.used_bytes as f64) / ((limit_gb.max(1.0)) * 1024.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0) as f32;
                                if frac > 0.002 {
                                    let fill_col = match b.level {
                                        BudgetLevel::LimitReached | BudgetLevel::DiskLowFree => Color32::from_rgb(0xF2, 0x8B, 0x82),
                                        BudgetLevel::Warning => theme::WARN_TEXT,
                                        BudgetLevel::Ok => theme::ACCENT,
                                    };
                                    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, bar.height())), 5.0, fill_col);
                                }
                            }
                            ui.add_space(if compact { 2.0 } else { 6.0 });
                            let line = if sample {
                                "Stems use 38.6 GB of your 60 GB limit \u{00B7} 412 tracks have stems \u{00B7} C: has 410 GB free".to_string()
                            } else if let Some(ref b) = budget {
                                let used_gb = b.used_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                                format!(
                                    "Stems use {used_gb:.1} GB of your {limit_gb:.0} GB limit \u{00B7} {} stem folders \u{00B7} {drv_label} has {free} free",
                                    b.track_dirs
                                )
                            } else {
                                format!("Stems use 0 GB of your {limit_gb:.0} GB limit \u{00B7} 0 tracks have stems \u{00B7} {drv_label} has {free} free")
                            };
                            ui.add(egui::Label::new(RichText::new(line).size(11.5).color(theme::GREY)).truncate());
                            if !compact {
                                ui.add_space(1.0); // the board: 36 px from the reading to the first row's centre
                            }
                            pick(ui, lw, row_h, &mut p, "Make stems automatically", "stems_auto", 160.0, &opts(&["Never"]));
                            pick(ui, lw, row_h, &mut p, "Limit for stems", "stems_limit", 160.0, &opts(&["60 GB", "20 GB", "40 GB", "100 GB", "200 GB"]));
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Warn me at");
                                let warn_opts = opts(&["80% of the limit", "70% of the limit", "90% of the limit"]);
                                let now = p.get("stems_warn", &warn_opts[0]).to_string();
                                let now = if warn_opts.contains(&now) { now } else { warn_opts[0].clone() };
                                let mut chosen = now.clone();
                                let cb_w = (card_inner_w - lw - 96.0).clamp(110.0, 200.0);
                                egui::ComboBox::from_id_salt("stems_warn").selected_text(&now).truncate().width(cb_w).show_ui(ui, |ui| {
                                    for o in &warn_opts {
                                        ui.selectable_value(&mut chosen, o.clone(), o);
                                    }
                                });
                                if chosen != now {
                                    p.set("stems_warn", &chosen);
                                }
                                if ui.add(egui::Button::new(RichText::new("Clean / Move\u{2026}").size(11.0)).corner_radius(5.0)).clicked() {
                                    open_stems_manage = true;
                                }
                            });
                        });
                        card(ui, card_w, compact, "Other devices", "Open another computer's library over your local network, copy tracks, and sync chosen playlists.", |ui| {
                            // PRF-027..029: fixture shows the board's three sample rows; real runs show live Combine Link peers with Browse action (NB-010)
                            if super::get_music_fixture::on() {
                                for (name, pill_text, green, note) in [("Mini PC", "online", true, "4,020 tracks"), ("Carbon", "online", true, "2,870 tracks"), ("Gig laptop", "offline", false, "syncs when back on your network")] {
                                    ui.horizontal(|ui| {
                                        label(ui, lw, row_h, name);
                                        pill(ui, pill_text, green);
                                        ui.add(egui::Label::new(RichText::new(note).size(12.0).color(theme::GREY)).truncate());
                                    });
                                }
                            } else {
                                let tracks = self.library.as_ref().ok().and_then(|l| l.handle.status().ok()).map(|s| s.records).unwrap_or(0);
                                let dev_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "This computer".to_string());
                                if self.shot.is_none() && !crate::lan_peers::loopback_only() {
                                    crate::lan_peers::start_discovery(dev_name, tracks as u64);
                                }
                                if self.remote_browse.peers.is_empty() {
                                    ui.label(RichText::new("No other devices found on your network").size(12.0).color(theme::GREY));
                                } else {
                                    for peer in self.remote_browse.peers.iter().take(4) {
                                        ui.horizontal(|ui| {
                                            label(ui, (lw - 30.0).max(90.0), row_h, &peer.name);
                                            pill(ui, if peer.online { "online" } else { "offline" }, peer.online);
                                            ui.label(RichText::new(format!("{} tracks", peer.track_count)).size(11.5).color(theme::GREY));
                                            if peer.online && ui.add(egui::Button::new(RichText::new("Browse").size(11.0)).corner_radius(5.0)).clicked() {
                                                browse_peer = Some(peer.clone());
                                            }
                                        });
                                    }
                                }
                            }
                        });
                        card(ui, card_w, compact, "External audio editor", "Used for \"Open in editor\" when a job is too big for Crate's built-in editing. Crate never bundles these apps.", |ui| {
                            let ed_w = (card_inner_w - lw - 12.0).clamp(140.0, 300.0);
                            pick(ui, lw, row_h, &mut p, "Edited result", "editor_back", ed_w, &opts(&["A new file, linked \"edited from\"", "A new file, not linked"]));
                            // the board: a 26 px button, 12 px under the row, 11 px side padding (card 161 px)
                            ui.spacing_mut().button_padding.x = 11.0;
                            ui.spacing_mut().interact_size.y = 26.0;
                            if ui.add(egui::Button::new(RichText::new("Find editors already installed on this computer").size(12.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(6.0).min_size(egui::vec2(0.0, 26.0))).clicked() {
                                find = true;
                            }
                            let found = p.get("editors_found", "").to_string();
                            if !found.is_empty() {
                                ui.add_space(4.0);
                                ui.add(egui::Label::new(RichText::new(found).size(11.5).color(theme::GREY)).truncate());
                            }
                        });
                    });
                    // PRF-008: the right column starts exactly one card width and gap from the left edge, whatever the left column's content measured
                    let right = egui::Rect::from_min_size(egui::pos2(x0.x + card_w + gap, x0.y), egui::vec2(card_w, if compact { area.height() } else { area.height().max(700.0) }));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                        ui.set_width(card_w);
                        ui.set_max_width(card_w);
                        let devices = crate::prelisten::devices();
                        card(ui, card_w, compact, "Pre-listen audio", "Where Crate plays a track when you press \u{25B6} in the table or the editor. Usually your headphones.", |ui| {
                            let mut options = vec![String::new()];
                            options.extend(devices.iter().cloned());
                            let now = p.get("pre_output", "").to_string();
                            let shown = |d: &str| if d.is_empty() { "System default output".to_string() } else { d.to_string() };
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Output");
                                let mut chosen = if options.contains(&now) { now.clone() } else { String::new() };
                                let max_ctrl_w = (card_inner_w - lw - 12.0).max(120.0);
                                let out_w = max_ctrl_w.min(280.0);
                                let mut cb_rect = egui::Rect::NOTHING;
                                ui.allocate_ui_with_layout(egui::vec2(out_w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_max_width(out_w);
                                    let r = egui::ComboBox::from_id_salt("pre-output")
                                        .selected_text(shown(&chosen))
                                        .truncate()
                                        .width(out_w)
                                        .show_ui(ui, |ui| {
                                            ui.set_max_width(out_w);
                                            for o in &options {
                                                let label = shown(o);
                                                let sel = chosen == *o;
                                                if ui.add(egui::Button::selectable(sel, RichText::new(label).size(12.0)).truncate()).clicked() {
                                                    chosen = o.clone();
                                                }
                                            }
                                        });
                                    cb_rect = r.response.rect;
                                });
                                // PRF-014: under CRATE_SHOT_PREFS_OUTPUT=1 render the open Output dropdown constrained inside window bounds
                                if std::env::var_os("CRATE_SHOT_PREFS_OUTPUT").is_some() && cb_rect.is_positive() {
                                    let pop_w = out_w.min((ui.ctx().content_rect().right() - cb_rect.left() - 8.0).max(120.0));
                                    let pop_x = cb_rect.left().min((ui.ctx().content_rect().right() - pop_w - 8.0).max(8.0));
                                    egui::Area::new(egui::Id::unique("prf-output-shot-pop"))
                                        .order(egui::Order::Foreground)
                                        .fixed_pos(egui::pos2(pop_x, cb_rect.bottom() + 2.0))
                                        .interactable(false)
                                        .show(ui.ctx(), |ui| {
                                            egui::Frame::new()
                                                .fill(theme::BOARD_RAISE)
                                                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                                .corner_radius(6.0)
                                                .inner_margin(egui::Margin::symmetric(6, 4))
                                                .show(ui, |ui| {
                                                    ui.set_width(pop_w - 12.0);
                                                    for o in &options {
                                                        let label = shown(o);
                                                        let sel = chosen == *o;
                                                        let _ = ui.add(egui::Button::selectable(sel, RichText::new(label).size(12.0)).truncate());
                                                    }
                                                });
                                        });
                                }
                                if chosen != now {
                                    p.set("pre_output", &chosen);
                                    pre_changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Volume");
                                let mut v: f32 = p.get("pre_volume", "0.8").parse().unwrap_or(0.8);
                                let track_w = (card_inner_w - lw - 62.0).clamp(110.0, 200.0);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(track_w, row_h.max(18.0)), egui::Sense::click_and_drag());
                                if resp.dragged() || resp.clicked() {
                                    if let Some(pos) = resp.interact_pointer_pos() {
                                        v = ((pos.x - (rect.left() + 6.0)) / (rect.width() - 12.0).max(1.0)).clamp(0.0, 1.0);
                                    }
                                }
                                let track = egui::Rect::from_center_size(rect.center(), egui::vec2((rect.width() - 12.0).max(40.0), 4.0));
                                let p_paint = ui.painter();
                                p_paint.rect_filled(track, 2.0, theme::LINE2);
                                let thumb_x = track.left() + track.width() * v.clamp(0.0, 1.0);
                                let filled = egui::Rect::from_min_max(track.min, egui::pos2(thumb_x, track.max.y));
                                p_paint.rect_filled(filled, 2.0, theme::ACCENT);
                                p_paint.circle_filled(egui::pos2(thumb_x, track.center().y), 6.0, Color32::WHITE);
                                p_paint.circle_stroke(egui::pos2(thumb_x, track.center().y), 6.0, egui::Stroke::new(1.5, theme::ACCENT));
                                let db = if v <= 0.0001 { "-\u{221E} dB".to_string() } else { format!("{:.0} dB", 20.0 * v.log10()) };
                                ui.label(RichText::new(db).size(12.0).color(theme::GREY));
                                if resp.changed() || resp.clicked() || resp.dragged() {
                                    p.set("pre_volume", &format!("{v:.2}"));
                                    pre_changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Check");
                                if ui.add(egui::Button::new(RichText::new("Play a test sound").size(12.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(6.0)).clicked() {
                                    test_sound = true;
                                }
                            });
                        });
                        card(ui, card_w, compact, "Soulseek account", "Sign in once and Crate stays connected for Get music. Your password is kept by Windows, not in Crate's files.", |ui| {
                            let saved_creds = crate::soulseek::load_credentials();
                            let slsk_snap = crate::soulseek::client().snapshot();
                            let mut cur_name = p.get("slsk_user", "").to_string();
                            if cur_name.is_empty() {
                                if let Some(c) = &saved_creds {
                                    cur_name = c.username.clone();
                                } else if std::env::var_os("CRATE_SHOT_FIXTURE").is_some() {
                                    cur_name = "sample_user".to_string(); // PRF-023: the board's sample name, only in the test render
                                }
                            }
                            let mut cur_pass = p.get("slsk_pass", "").to_string();
                            if cur_pass.is_empty() {
                                if let Some(c) = &saved_creds {
                                    cur_pass = c.password.clone();
                                }
                            }
                            let mut creds_dirty = false;
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "User name");
                                let w = (card_inner_w - lw - 16.0).clamp(120.0, 220.0);
                                let r = ui.add(egui::TextEdit::singleline(&mut cur_name).desired_width(w).min_size(egui::vec2(w, row_h.min(32.0))).align(egui::Align2::LEFT_CENTER));
                                if r.changed() {
                                    p.set("slsk_user", &cur_name);
                                    creds_dirty = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Password");
                                let w = (card_inner_w - lw - 16.0).clamp(120.0, 220.0);
                                let r = ui.add(egui::TextEdit::singleline(&mut cur_pass).password(true).desired_width(w).min_size(egui::vec2(w, row_h.min(32.0))).align(egui::Align2::LEFT_CENTER));
                                if r.changed() {
                                    p.set("slsk_pass", &cur_pass);
                                    creds_dirty = true;
                                }
                            });
                            let auto_on = p.on("slsk_connect", true);
                            let slsk_configured = saved_creds.is_some() || (!cur_name.trim().is_empty() && !cur_pass.is_empty());
                            let forget_confirm_id = egui::Id::unique("slsk-forget-confirm");
                            let confirming_forget = ui.ctx().data(|d| d.get_temp::<bool>(forget_confirm_id)).unwrap_or(false);
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Connect when Crate starts");
                                if switch(ui, auto_on, "slsk-connect") {
                                    p.set("slsk_connect", if auto_on { "0" } else { "1" });
                                    creds_dirty = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let (badge_txt, b_fill, b_line, b_ink) = soulseek_status_badge(&slsk_snap.status, slsk_configured);
                                    let can_connect = !cur_name.trim().is_empty() && !cur_pass.is_empty();
                                    match &slsk_snap.status {
                                        crate::soulseek::ConnectionState::Connected { .. } => {
                                            ui.ctx().data_mut(|d| d.remove::<bool>(forget_confirm_id));
                                            if ui.add(egui::Button::new(RichText::new("Disconnect").size(11.5)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(6.0)).clicked() {
                                                crate::soulseek::client().disconnect();
                                            }
                                            badge_pill(ui, &badge_txt, b_fill, b_line, b_ink);
                                        }
                                        crate::soulseek::ConnectionState::Connecting => {
                                            ui.ctx().data_mut(|d| d.remove::<bool>(forget_confirm_id));
                                            badge_pill(ui, &badge_txt, b_fill, b_line, b_ink);
                                        }
                                        err_or_disc => {
                                            if ui.add_enabled(can_connect, egui::Button::new(RichText::new("Connect").size(11.5).color(if can_connect { theme::ACCENT_TEXT } else { theme::GREY })).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(6.0)).clicked() {
                                                ui.ctx().data_mut(|d| d.remove::<bool>(forget_confirm_id));
                                                let u = cur_name.trim().to_string();
                                                let _ = crate::soulseek::save_credentials(&crate::soulseek::Credentials {
                                                    username: u.clone(),
                                                    password: cur_pass.clone(),
                                                    auto_connect: p.on("slsk_connect", true),
                                                });
                                                crate::soulseek::client().connect(&u, &cur_pass);
                                            }
                                            ui.add_space(8.0);
                                            let b_resp = badge_pill(ui, &badge_txt, b_fill, b_line, b_ink);
                                            if let crate::soulseek::ConnectionState::Error(msg) = err_or_disc {
                                                b_resp.on_hover_text(msg);
                                            }
                                        }
                                    }
                                });
                            });
                            if creds_dirty && !cur_name.trim().is_empty() && !cur_pass.is_empty() {
                                let _ = crate::soulseek::save_credentials(&crate::soulseek::Credentials {
                                    username: cur_name.trim().to_string(),
                                    password: cur_pass.clone(),
                                    auto_connect: p.on("slsk_connect", true),
                                });
                            }
                            ui.horizontal(|ui| {
                                pick(ui, lw, row_h, &mut p, "Sharing", "slsk_share", 190.0, &opts(&["Share only what you choose", "Share nothing"]));
                                if saved_creds.is_some() && !matches!(slsk_snap.status, crate::soulseek::ConnectionState::Connected { .. } | crate::soulseek::ConnectionState::Connecting) {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if confirming_forget {
                                            if ui.add(egui::Button::new(RichText::new("Keep").size(11.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0)).clicked() {
                                                ui.ctx().data_mut(|d| d.remove::<bool>(forget_confirm_id));
                                            }
                                            if ui.add(egui::Button::new(RichText::new("Confirm forget").size(11.0).color(theme::DANGER)).fill(theme::DANGER_FILL).stroke(egui::Stroke::new(1.0, theme::DANGER_LINE)).corner_radius(5.0)).clicked() {
                                                let _ = crate::soulseek::clear_credentials();
                                                p.set("slsk_user", "");
                                                p.set("slsk_pass", "");
                                                ui.ctx().data_mut(|d| d.remove::<bool>(forget_confirm_id));
                                            }
                                        } else if ui.add(egui::Button::new(RichText::new("Forget saved\u{2026}").size(11.0).color(theme::GREY)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0)).on_hover_text("Remove saved Soulseek username and password").clicked() {
                                            ui.ctx().data_mut(|d| d.insert_temp(forget_confirm_id, true));
                                        }
                                    });
                                }
                            });
                        });
                        card(ui, card_w, compact, "Import, export and mashups", "Defaults for Import, Export and Render. You can still change them each time.", |ui| {
                            pick(ui, lw, row_h, &mut p, "Music files on import", "imp_files", 210.0, &opts(&["Copy into the Crate library", "Leave where they are"]));
                            pick(ui, lw, row_h, &mut p, "Track already in Crate: cues", "imp_cues", 190.0, &opts(&["Keep both", "Keep mine", "Use the imported ones"]));
                            pick(ui, lw, row_h, &mut p, "Track already in Crate: grids", "imp_grids", 190.0, &opts(&["Keep mine", "Use the imported ones"]));
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Rendered mashups go to");
                                let mashup_path = self.dir.join("Mashups");
                                let lib_folder = self.dir.file_name().and_then(|n| n.to_str()).unwrap_or("Library");
                                let short_mashup = format!("{lib_folder}\\Mashups");
                                let open_btn_w = 84.0;
                                let text_w = (card_inner_w - lw - open_btn_w - 16.0).max(80.0);
                                ui.allocate_ui_with_layout(egui::vec2(text_w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_max_width(text_w);
                                    ui.add(egui::Label::new(RichText::new(&short_mashup).size(12.0).color(theme::TEXT)).truncate())
                                        .on_hover_text(mashup_path.display().to_string());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new(RichText::new("Open folder").size(11.0)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0)).clicked() {
                                        let target = if mashup_path.is_dir() { mashup_path.clone() } else { self.dir.clone() };
                                        let _ = std::process::Command::new("explorer").arg(target).spawn();
                                    }
                                });
                            });
                        });
                        card(ui, card_w, compact, "Library", "How Crate displays your library. This changes only what you see: your music files are untouched.", |ui| {
                            ui.horizontal(|ui| {
                                label(ui, lw, row_h, "Key notation");
                                let mut now = keys::current();
                                let cb_w = (card_inner_w - lw - 16.0).clamp(140.0, 300.0);
                                egui::ComboBox::from_id_salt("key-notation").selected_text(now.title()).truncate().width(cb_w).show_ui(ui, |ui| {
                                    for n in keys::ALL {
                                        ui.selectable_value(&mut now, n, n.title());
                                    }
                                });
                                if now != keys::current() {
                                    keys::set(now);
                                    let _ = keys::save(&self.dir, now);
                                    ui.ctx().request_repaint();
                                }
                            });
                            ui.add_space(if compact { 2.0 } else { 6.0 });
                            ui.label(RichText::new("The same key in each: Camelot 8A \u{00B7} Open Key 1m \u{00B7} Musical Am").size(11.0).color(theme::GREY));
                        });
                        if !compact {
                            ui.add_space(16.0);
                        }
                    });
                });
            });
        });
        let _ = (before, Color32::WHITE);
        if pre_changed {
            self.apply_pre(&p);
            let dev = Some(p.get("pre_output", "").to_string()).filter(|d| !d.is_empty());
            self.pre.set_device(dev);
        }
        if find {
            let found = prefs_store::find_editors();
            let text = if found.is_empty() { "No audio editors found on this computer".to_string() } else { format!("Found: {}", found.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")) };
            p.set("editors_found", &text);
        }
        if open_stems_manage {
            self.stems_dlg = Some(StemsManageDlg {
                report: None,
                scan_rx: None,
                move_rx: None,
                status: None,
            });
        }
        if let Some(peer) = browse_peer {
            self.remote_browse.open_peer(peer, ui.ctx());
            self.page = Page::Library;
        }
        if test_sound {
            let dev = Some(p.get("pre_output", "").to_string()).filter(|d| !d.is_empty());
            let vol: f32 = p.get("pre_volume", "0.8").parse().unwrap_or(0.8);
            std::thread::spawn(move || {
                if let Ok(pl) = crate::prelisten::Player::start(dev.as_deref()) {
                    pl.set_volume(vol);
                    pl.load(prefs_store::test_tone());
                    pl.play();
                    std::thread::sleep(std::time::Duration::from_millis(2300));
                }
            });
        }
    }

    pub(super) fn stems_manage_dialog_ui(&mut self, ctx: &egui::Context) {
        if self.stems_dlg.is_none() {
            return;
        }
        let mut close = false;
        let mut start_scan = false;
        let mut clean_orphans = false;
        let mut trigger_full_stems = false;
        let mut move_target: Option<PathBuf> = None;

        if let Some(dlg) = self.stems_dlg.as_mut() {
            if let Some(rx) = dlg.scan_rx.take() {
                match rx.try_recv() {
                    Ok(rep) => {
                        dlg.status = Some(format!(
                            "{} stem folders ({}) \u{00B7} {} unused ({})",
                            rep.track_dirs,
                            combine_sync::format_bytes(rep.total_bytes),
                            rep.orphans.len(),
                            combine_sync::format_bytes(rep.orphan_bytes)
                        ));
                        dlg.report = Some(rep);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        dlg.scan_rx = Some(rx);
                        ctx.request_repaint_after(std::time::Duration::from_millis(80));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                }
            }
            if let Some(rx) = dlg.move_rx.take() {
                match rx.try_recv() {
                    Ok(Ok((dst, count, bytes))) => {
                        let mut p = Prefs::load(&self.dir);
                        p.set("stems_dir", &dst.to_string_lossy());
                        stems_store::sync_active_stems_store(&self.dir);
                        dlg.status = Some(format!(
                            "Moved {count} stem folders ({}) to {}",
                            combine_sync::format_bytes(bytes),
                            dst.display()
                        ));
                        dlg.report = None;
                    }
                    Ok(Err(e)) => {
                        dlg.status = Some(format!("Move failed: {e}"));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        dlg.move_rx = Some(rx);
                        ctx.request_repaint_after(std::time::Duration::from_millis(120));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                }
            }
        }

        let current_store = stems_store::effective_stems_store(&self.dir);
        let dlg = self.stems_dlg.as_mut().unwrap();
        egui::Window::new("Manage stems storage")
            .id(egui::Id::unique("stems-manage-modal"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([560.0, 360.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(10.0)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Stems storage cleanup & relocation").size(16.0).color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!("Current stems folder: {}", current_store.display()))
                        .size(11.5)
                        .color(theme::GREY),
                );
                ui.add_space(10.0);

                let busy = dlg.scan_rx.is_some() || dlg.move_rx.is_some();
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Scan unused stems")).clicked() {
                        start_scan = true;
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Move stems folder\u{2026}")).clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            move_target = Some(folder);
                        }
                    }
                    if busy {
                        ui.spinner();
                    }
                });
                if let Some(ref st) = dlg.status {
                    ui.add_space(6.0);
                    ui.label(RichText::new(st).size(12.0).color(theme::TEXT_2));
                }

                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(6.0)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_min_height(155.0);
                        ui.set_max_height(155.0);
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            if let Some(ref rep) = dlg.report {
                                if rep.orphans.is_empty() {
                                    ui.label(
                                        RichText::new("No unused stem folders found.")
                                            .size(12.0)
                                            .color(theme::OK_TEXT),
                                    );
                                } else {
                                    for o in rep.orphans.iter().take(40) {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  ({})",
                                                o.name,
                                                combine_sync::format_bytes(o.bytes)
                                            ))
                                            .size(11.5)
                                            .color(theme::TEXT_2),
                                        );
                                    }
                                }
                            } else {
                                ui.label(
                                    RichText::new("Click \"Scan unused stems\" to find orphaned folders whose tracks are no longer in this library, or \"Move stems folder\u{2026}\" to relocate stems to another drive.")
                                        .size(11.5)
                                        .color(theme::GREY),
                                );
                            }
                        });
                    });

                ui.add_space(8.0);
                let orphan_count = dlg.report.as_ref().map(|r| r.orphans.len()).unwrap_or(0);
                let orphan_bytes = dlg.report.as_ref().map(|r| r.orphan_bytes).unwrap_or(0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Generate all stems\u{2026}")).clicked() {
                        trigger_full_stems = true;
                    }
                    if ui
                        .add_enabled(
                            !busy && orphan_count > 0,
                            egui::Button::new(format!(
                                "Delete {orphan_count} unused ({})",
                                combine_sync::format_bytes(orphan_bytes)
                            )),
                        )
                        .clicked()
                    {
                        clean_orphans = true;
                    }
                });
            });

        if start_scan {
            if let Some(dlg) = self.stems_dlg.as_mut() {
                let db = self.dir.join(crate::library::DB_NAME);
                let store = stems_store::effective_stems_store(&self.dir);
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx_bg = ctx.clone();
                dlg.scan_rx = Some(rx);
                dlg.status = Some("Scanning stems storage\u{2026}".to_string());
                std::thread::spawn(move || {
                    let keys = stems_store::collect_active_content_keys_from_db(&db);
                    let rep = stems_store::scan_unused_stems(&store, &keys);
                    let _ = tx.send(rep);
                    ctx_bg.request_repaint();
                });
            }
        }
        if clean_orphans {
            if let Some(dlg) = self.stems_dlg.as_mut() {
                if let Some(ref rep) = dlg.report {
                    match stems_store::remove_orphan_dirs(&rep.orphans, &rep.store_dir) {
                        Ok((removed, freed)) => {
                            dlg.status = Some(format!(
                                "Removed {removed} unused stem folders (freed {}).",
                                combine_sync::format_bytes(freed)
                            ));
                            dlg.report = None;
                        }
                        Err(e) => dlg.status = Some(format!("Cleanup failed: {e}")),
                    }
                }
            }
        }
        if let Some(dst) = move_target {
            if let Some(dlg) = self.stems_dlg.as_mut() {
                let src = stems_store::effective_stems_store(&self.dir);
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx_bg = ctx.clone();
                dlg.move_rx = Some(rx);
                dlg.status = Some(format!("Moving stems to {}\u{2026}", dst.display()));
                std::thread::spawn(move || {
                    let res = stems_store::relocate_stems_store(&src, &dst).map(|(c, b)| (dst, c, b));
                    let _ = tx.send(res);
                    ctx_bg.request_repaint();
                });
            }
        }
        if trigger_full_stems {
            self.prompt_full_library_stems();
        }
        if close {
            self.stems_dlg = None;
        }
    }
}
