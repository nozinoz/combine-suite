//! Q-32: the Export page's preview ("How it will look in <format>"), the footer line, and the right panel "Check before export", with the board's
//! strings (BACKLOG-v2, "Verbatim Export strings"). The figures are real: the tracks and their size come from the picked playlists and the files
//! on disk, read on a thread (only read; nothing is written). Lines the board has no wording for stay unbuilt. "Export" is drawn and waits for Q-33.
use super::export_page::{GigRow, What, Where, FORMATS, REKORDBOX, SERATO, TRAKTOR};
use super::CrateApp;
use crate::export_write::{write, GigOut, Plan, Plist, Track, Written};
use crate::gigcopy::size_text;
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
use combine_library::LibraryHandle;
use eframe::egui::{self, Color32, RichText};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Receiver};

/// The target's short name as the board writes it in a heading ("rekordbox" for the long title).
pub fn short_name(format: usize) -> &'static str {
    if format == REKORDBOX {
        "rekordbox"
    } else {
        FORMATS[format].0
    }
}

/// How it will look in a target: the gig as its root with its kind, the first playlists numbered with their times, "… N more", and the gig sheet.
#[derive(Debug, PartialEq)]
pub struct Preview {
    pub title: String,
    pub root: String,
    pub kind: &'static str,
    pub folder_glyph: &'static str,
    /// "01 Doors and arrivals" and its times
    pub shown: Vec<(String, String)>,
    /// "… 5 more numbered, timed playlists" (Serato: sub-crates)
    pub more: Option<String>,
}

/// The preview of the first gig that has a picked playlist; None when no gig does (the board draws only a gig).
pub fn preview(format: usize, gigs: &[GigRow], what: &What) -> Option<Preview> {
    let g = gigs.iter().find(|g| g.lists.iter().any(|l| what.gig_lists.contains(&l.id)))?;
    let picked: Vec<(usize, &super::export_page::ListRow)> = g.lists.iter().enumerate().filter(|(_, l)| what.gig_lists.contains(&l.id)).collect();
    let serato = format == SERATO;
    let flat = format == MIXXX || format == VIRTUALDJ;
    let rest = picked.len().saturating_sub(3);
    Some(Preview {
        title: format!("How it will look in {}", short_name(format)),
        // Mixxx has no folders: the files written are flat playlists named for the gig, as written to disk
        root: if flat { "Playlists".to_string() } else { g.title.clone() },
        kind: if serato { "a crate with sub-crates" } else if flat { if format == VIRTUALDJ { "a flat list" } else { "flat, no folders" } } else { "a folder" },
        folder_glyph: if serato { "▾ ▤" } else { "▾ ▣" },
        shown: picked.iter().take(3).map(|(i, l)| (if flat { format!("{} - {:02} {}", g.title, i + 1, l.name) } else { format!("{:02} {}", i + 1, l.name) }, l.times.clone())).collect(),
        more: (rest > 0).then(|| format!("… {rest} more numbered, timed {}", if serato { "sub-crates" } else { "playlists" })),
    })
}

/// What is picked, in words: a gig as the board writes it ("Sample wedding and party · 8 of 9 playlists"); All music and the library playlists each on a line of their own.
pub fn what_text(gigs: &[GigRow], what: &What, lists: usize, smart: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if what.all {
        parts.push("All music".to_string());
    }
    for g in gigs {
        let k = g.lists.iter().filter(|l| what.gig_lists.contains(&l.id)).count();
        if k > 0 {
            parts.push(format!("{} · {k} of {} playlists", g.name, g.lists.len()));
        }
    }
    if lists > 0 {
        parts.push(if lists == 1 { "1 playlist".to_string() } else { format!("{lists} playlists") });
    }
    if smart > 0 {
        parts.push(if smart == 1 { "1 smart playlist".to_string() } else { format!("{smart} smart playlists") });
    }
    parts.join("\n")
}

/// The Tracks row: "195 · 7.2 GB", or "195 · collection file only" while the files are not copied.
pub fn tracks_text(tracks: usize, bytes: u64, copy: bool) -> String {
    format!("{} · {}", super::export_page::group(tracks as u64), if copy { size_text(bytes) } else { "collection file only".to_string() })
}

/// What is picked, ready for the thread: All music, library playlists (a smart one with its rule), and the tracks of the picked gig playlists.
#[derive(Clone, Default)]
pub struct Pick {
    pub all: bool,
    pub playlists: Vec<(i64, Option<String>)>,
    pub gig_tracks: Vec<([u8; 16], String)>,
}

/// The different tracks of a pick with the path of each (a track in two playlists is one).
pub fn collect(h: &LibraryHandle, pick: &Pick) -> HashMap<[u8; 16], String> {
    let mut out: HashMap<[u8; 16], String> = HashMap::new();
    for (u, p) in &pick.gig_tracks {
        out.insert(*u, p.clone());
    }
    let mut scopes: Vec<Filter> = Vec::new();
    if pick.all {
        scopes.push(Filter::default());
    }
    for (id, rule) in &pick.playlists {
        scopes.push(match rule {
            Some(r) => Filter { text: Some(r.clone()), ..Default::default() },
            None => Filter { playlist: Some(*id), ..Default::default() },
        });
    }
    for f in scopes {
        let mut after = None;
        loop {
            let q = ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: f.clone(), columns: ColumnSet(vec![Column::Path]) };
            let Ok(page) = h.list_page(q) else { break };
            for r in &page.rows {
                out.insert(r.uid, r.path.clone().unwrap_or_default());
            }
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
    }
    out
}

/// How many tracks, how many files exist on disk, and how many bytes existing files take.
pub fn tally_ready(tracks: &HashMap<[u8; 16], String>) -> (usize, usize, u64) {
    let mut ready = 0usize;
    let mut bytes = 0u64;
    for p in tracks.values() {
        if !p.is_empty() {
            if let Ok(m) = std::fs::metadata(p) {
                if m.is_file() {
                    ready += 1;
                    bytes += m.len();
                }
            }
        }
    }
    (tracks.len(), ready, bytes)
}

/// How many tracks, and how many bytes their files take (a path that is not a file adds none).
pub fn tally(tracks: &HashMap<[u8; 16], String>) -> (usize, u64) {
    let (count, _, bytes) = tally_ready(tracks);
    (count, bytes)
}

/// How many tracks, how many bytes their files take, and how many have cached artwork + artwork bytes.
pub fn tally_with_artwork(lib_dir: &std::path::Path, tracks: &HashMap<[u8; 16], String>) -> (usize, u64, usize, u64) {
    let (count, _, bytes) = tally_ready(tracks);
    let mut art_count = 0usize;
    let mut art_bytes = 0u64;
    for uid in tracks.keys() {
        let ext = crate::extras::get(lib_dir, uid);
        if let Some(p) = ext.get("image").filter(|s| !s.trim().is_empty()) {
            if let Ok(meta) = std::fs::metadata(p) {
                if meta.is_file() {
                    art_count += 1;
                    art_bytes += meta.len();
                }
            }
        }
    }
    (count, bytes, art_count, art_bytes)
}

pub fn artwork_text(art_count: usize, art_bytes: u64) -> String {
    match art_count {
        0 => "0 covers".to_string(),
        1 => format!("1 cover · {}", size_text(art_bytes)),
        n => format!("{} covers · {}", super::export_page::group(n as u64), size_text(art_bytes)),
    }
}

pub fn lan_peer_summary(peer: Option<&combine_sync::PeerDevice>) -> String {
    match peer {
        Some(p) => format!("{} · {}:{}", p.display_label(), p.addr, p.sync_port),
        None => "No LAN device selected".to_string(),
    }
}

pub fn lan_scope_summary(what: &What, gigs: &[GigRow], lists: usize, smart: usize) -> String {
    let wt = what_text(gigs, what, lists, smart);
    if wt.is_empty() {
        "Nothing selected".to_string()
    } else {
        wt
    }
}

/// Count selected tracks' cues that cannot carry over to external DJ formats (no millisecond position or unmapped cue kind, Q-41).
pub fn count_unportable_cues(h: &LibraryHandle, tracks: &HashMap<[u8; 16], String>) -> usize {
    let mut skipped = 0usize;
    for uid in tracks.keys() {
        if let Ok(cues) = h.get_cues(*uid) {
            for c in &cues {
                if cue_of(c).is_none() {
                    skipped += 1;
                }
            }
        }
    }
    skipped
}

/// The count and size of what is picked, worked out on a thread when the pick changes.
#[derive(Default)]
pub struct Stats {
    asked: Option<u64>,
    pub shown: Option<(usize, u64)>,
    pub ready_count: Option<usize>,
    pub art_shown: Option<(usize, u64)>,
    pub cues_no_ms: usize,
    rx: Option<Receiver<(usize, usize, u64, usize, u64, usize)>>,
}

impl Stats {
    pub fn update(&mut self, sig: u64, ctx: &egui::Context, make: impl FnOnce() -> (LibraryHandle, std::path::PathBuf, Pick)) {
        if let Some(rx) = &self.rx {
            if let Ok((t, ready, b, ac, ab, no_ms)) = rx.try_recv() {
                self.shown = Some((t, b));
                self.ready_count = Some(ready);
                self.art_shown = Some((ac, ab));
                self.cues_no_ms = no_ms;
                self.rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if self.asked != Some(sig) && self.rx.is_none() {
            self.asked = Some(sig);
            let (h, lib_dir, pick) = make();
            // test renders (CRATE_SHOT_EXPORT_GIG=1): worked out at once so the shot is not taken before the thread ends
            if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                if pick.gig_tracks.is_empty() {
                    self.asked = None;
                    return;
                }
                let mut seen: Vec<[u8; 16]> = pick.gig_tracks.iter().map(|t| t.0).collect();
                seen.sort();
                seen.dedup();
                self.shown = Some((seen.len(), seen.len() as u64 * 36_000_000));
                self.ready_count = Some(seen.len());
                self.art_shown = Some((0, 0));
                self.cues_no_ms = if std::env::var_os("CRATE_SHOT_EXPORT_NO_MS").is_some() { 3 } else { 0 };
                return;
            }
            if std::env::var_os("CRATE_SHOT_EXPORT_LAN").is_some() {
                let tracks = collect(&h, &pick);
                let (_, ready, _) = tally_ready(&tracks);
                let (t, b, ac, ab) = tally_with_artwork(&lib_dir, &tracks);
                self.shown = Some((t, b));
                self.ready_count = Some(ready);
                self.art_shown = Some((ac, ab));
                self.cues_no_ms = count_unportable_cues(&h, &tracks);
                return;
            }
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let tracks = collect(&h, &pick);
                let (_, ready, _) = tally_ready(&tracks);
                let (t, b, ac, ab) = tally_with_artwork(&lib_dir, &tracks);
                let no_ms = count_unportable_cues(&h, &tracks);
                let _ = tx.send((t, ready, b, ac, ab, no_ms));
            });
            self.rx = Some(rx);
        }
    }
}

/// A signature of what is picked (the thread runs again when it changes).
pub fn pick_sig(w: &What) -> u64 {
    let mut s = std::collections::hash_map::DefaultHasher::new();
    (w.all, &w.playlists, &w.gig_lists).hash(&mut s);
    s.finish()
}

fn kv(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(110.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(110.0);
            ui.label(RichText::new(k).size(12.0).color(theme::GREY));
        });
        ui.add(egui::Label::new(RichText::new(v).size(12.0).color(theme::TEXT)).wrap());
    });
}

/// The preview box that closes the "4. How" card: a bordered box with the heading, the gig as its root with its kind, the first playlists, "… N more"
/// and "Gig sheet" as its last row.
pub fn preview_box(ui: &mut egui::Ui, p: &Preview) {
    ui.add_space(6.0);
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
        let box_w = ui.available_width().max(80.0);
        ui.set_width(box_w);
        ui.set_max_width(box_w);
        ui.label(RichText::new(&p.title).size(11.5).color(theme::GREY));
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            let glyph_resp = ui.label(RichText::new(p.folder_glyph).size(12.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)));
            let kind_g = ui.painter().layout_no_wrap(p.kind.to_string(), egui::FontId::proportional(11.0), theme::GREY);
            let kind_w = kind_g.size().x;
            let glyph_w = glyph_resp.rect.width();
            let gap = ui.spacing().item_spacing.x;
            // Reserve both folder glyph and trailing kind width so kind never clips to an orphan "a" (EXP-052..055).
            let root_max = (box_w - glyph_w - kind_w - gap * 2.0 - 8.0).max(40.0);
            let mut root_job = egui::text::LayoutJob::simple_singleline(p.root.clone(), egui::FontId::proportional(12.0), theme::TEXT);
            root_job.wrap.max_width = root_max;
            root_job.wrap.max_rows = 1;
            root_job.wrap.break_anywhere = true;
            root_job.wrap.overflow_character = Some('\u{2026}');
            ui.add(egui::Label::new(root_job));
            ui.add(egui::Label::new(RichText::new(p.kind).size(11.0).color(theme::GREY)).wrap_mode(egui::TextWrapMode::Extend));
        });
        for (name, times) in &p.shown {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let glyph_r = ui.label(RichText::new("≡").size(12.0).color(theme::TEXT_2));
                let gap = ui.spacing().item_spacing.x;
                let times_w = if times.is_empty() {
                    0.0
                } else {
                    ui.painter().layout_no_wrap(times.clone(), egui::FontId::proportional(11.0), theme::GREY).size().x + gap
                };
                let max_name_w = (box_w - 16.0 - glyph_r.rect.width() - gap * 2.0 - times_w - 6.0).max(32.0);
                let (shown_name, cut) = super::setup_page::ellipsize(ui.painter(), name, &egui::FontId::proportional(12.0), max_name_w);
                let nr = ui.label(RichText::new(shown_name).size(12.0).color(theme::TEXT));
                if cut {
                    nr.on_hover_text(name);
                }
                if !times.is_empty() {
                    ui.label(RichText::new(times).size(11.0).color(theme::GREY));
                }
            });
        }
        if let Some(m) = &p.more {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(16.0);
                ui.add(egui::Label::new(RichText::new(m).size(11.5).color(theme::GREY)).wrap());
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("▤").size(12.0).color(theme::OK_TEXT));
            ui.label(RichText::new("Gig sheet").size(12.0).color(theme::TEXT));
            ui.add(egui::Label::new(RichText::new("(one-page running order)").size(12.0).color(theme::GREY)).wrap());
        });
    });
}

impl CrateApp {
    /// The right panel "Check before export".
    pub(super) fn export_check_panel_ui(&mut self, ui: &mut egui::Ui) {
        // what is picked: the library playlists by kind, and the tracks of the picked gig playlists
        let node = |id: i64| self.tree.iter().find(|n| n.id == id);
        let smart = self.export.what.playlists.iter().filter(|i| node(**i).is_some_and(|n| n.kind == combine_library::api::PlaylistKind::Smart)).count();
        let lists = self.export.what.playlists.len() - smart.min(self.export.what.playlists.len());
        let sig = pick_sig(&self.export.what);
        let lib_info = self.library.as_ref().ok().map(|l| (l.handle.clone(), l.dir.clone()));
        if let Some((h, lib_dir)) = lib_info {
            let what = &self.export.what;
            let pick = Pick {
                all: what.all,
                playlists: what.playlists.iter().map(|i| (*i, node(*i).filter(|n| n.kind == combine_library::api::PlaylistKind::Smart).and_then(|n| n.rule.clone()))).collect(),
                gig_tracks: self.export.gigs.iter().flat_map(|g| g.lists.iter()).filter(|l| what.gig_lists.contains(&l.id)).flat_map(|l| l.uids.iter().cloned().zip(l.paths.iter().cloned())).collect(),
            };
            let ctx = ui.ctx().clone();
            self.export.stats.update(sig, &ctx, || (h, lib_dir, pick));
        }
        let (tracks, bytes) = self.export.stats.shown.unwrap_or((0, 0));
        let (art_count, art_bytes) = self.export.stats.art_shown.unwrap_or((0, 0));
        let f = self.export.format;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Check before export").size(12.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)").clicked() {
                    self.toggle_panel();
                }
            });
        });
        ui.add_space(8.0);
        use super::export_page::{LanTransferStatus, Where};
        let loc = self.export.loc;
        let is_lan = loc == Where::LanDevice;
        let written = self.export.job.as_ref().map_or(false, |j| matches!(j.result, Some(Ok(_))));
        let lan_done = matches!(self.export.lan.status, LanTransferStatus::Complete { .. });
        let count = if tracks == 1 { "1 track".to_string() } else { format!("{} tracks", super::export_page::group(tracks as u64)) };
        let headline = if is_lan {
            if lan_done {
                count
            } else if let Some(line) = self.export.lan.status.summary_line() {
                line
            } else {
                format!("{count} \u{00B7} ready for LAN sync")
            }
        } else if written {
            count
        } else {
            format!("{count} \u{00B7} nothing has been written yet")
        };
        ui.label(RichText::new(headline).size(13.0).color(theme::TEXT));
        ui.add_space(10.0);
        if is_lan {
            kv(ui, "Target", &lan_peer_summary(self.export.lan.selected_peer()));
            kv(ui, "Scope", &lan_scope_summary(&self.export.what, &self.export.gigs, lists, smart));
            if self.export.stats.shown.is_some() && tracks > 0 {
                kv(ui, "Tracks", &tracks_text(tracks, bytes, true));
                kv(ui, "Artwork", &artwork_text(art_count, art_bytes));
            }
        } else {
            kv(ui, "Format", FORMATS[f].0);
            let what_line = what_text(&self.export.gigs, &self.export.what, lists, smart);
            if !what_line.is_empty() {
                kv(ui, "What", &what_line);
            }
            if self.export.stats.shown.is_some() && tracks > 0 {
                kv(ui, "Tracks", &tracks_text(tracks, bytes, self.export.how.copy));
                let gig_entries: usize = self
                    .export
                    .gigs
                    .iter()
                    .flat_map(|g| g.lists.iter())
                    .filter(|l| self.export.what.gig_lists.contains(&l.id))
                    .map(|l| l.uids.len())
                    .sum();
                let ready = self.export.stats.ready_count.unwrap_or(tracks);
                let missing = tracks.saturating_sub(ready);
                if gig_entries > tracks || missing > 0 {
                    let mut notes: Vec<String> = Vec::new();
                    if gig_entries > tracks {
                        notes.push(format!("{gig_entries} across picked lists \u{2192} {tracks} unique tracks"));
                    }
                    if missing > 0 {
                        notes.push(format!("{ready} ready on disk \u{00B7} {missing} missing"));
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(110.0);
                        ui.add(egui::Label::new(RichText::new(notes.join(" \u{00B7} ")).size(11.0).color(if missing > 0 { theme::WARN_TEXT } else { theme::GREY })).wrap());
                    });
                }
                if art_count > 0 {
                    kv(ui, "Artwork", &artwork_text(art_count, art_bytes));
                }
            }
        }
        // EXP-061: the time comes from a measured write speed: the last copy Crate logged to this drive, the running export measured
        // over its first seconds, or a conservative baseline estimate when copy is on; the test render (CRATE_SHOT_EXPORT_GIG=1) shows "about 8 min".
        const BASELINE_COPY_BYTES_PER_SEC: f64 = 45_000_000.0;
        if !is_lan && self.export.stats.shown.is_some() && tracks > 0 {
            let first = self.export.dests().into_iter().next();
            let logged = first.as_ref().and_then(|d| crate::export_speed::lookup(&self.dir, d));
            let live = self.export.job.as_ref().filter(|j| j.result.is_none()).and_then(|j| {
                let (secs, done) = (j.started_secs(), j.done.load(std::sync::atomic::Ordering::Relaxed));
                (secs >= 3.0 && done > 0).then(|| done as f64 / secs)
            });
            let text = if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                "about 8 min".to_string()
            } else {
                match (live.or(logged), self.export.how.copy) {
                    (Some(v), true) => crate::export_speed::time_text(bytes, v),
                    (None, true) => format!("{} (est.)", crate::export_speed::time_text(bytes, BASELINE_COPY_BYTES_PER_SEC)),
                    _ => "–".to_string(),
                }
            };
            kv(ui, "Time", &text);
        }
        let (stick_line, folder) = (self.export.sticks.get(self.export.stick).map(|s| s.line()), self.export.folder.as_ref().map(|p| p.display().to_string()));
        if matches!(loc, Where::Stick | Where::Both) {
            if let Some(l) = &stick_line {
                kv(ui, "USB stick", l);
                if self.export.sticks.get(self.export.stick).is_some_and(crate::drives::Stick::is_ntfs) {
                    ui.horizontal(|ui| {
                        ui.add_space(110.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(if f == REKORDBOX || self.export.how.pioneer {
                                    "NTFS: CDJs require FAT32 or exFAT"
                                } else {
                                    "NTFS: macOS & CDJs require exFAT/FAT32"
                                })
                                .size(11.0)
                                .color(theme::WARN_TEXT),
                            )
                            .wrap(),
                        );
                    });
                }
                // "fits": the copy takes less than the stick has free
                let free = self.export.sticks.get(self.export.stick).map_or(0, |s| s.free);
                if self.export.how.copy && tracks > 0 && bytes <= free {
                    ui.horizontal(|ui| {
                        ui.add_space(110.0);
                        egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.label(RichText::new("fits").size(11.5).color(theme::OK_TEXT));
                        });
                    });
                }
            }
        }
        if matches!(loc, Where::Folder | Where::Both) {
            if let Some(p) = &folder {
                kv(ui, "Folder", p);
            }
        }
        // what the target will not carry (only what Crate really has to lose)
        let gig_picked = preview(f, &self.export.gigs, &self.export.what).is_some();
        let stems = self.export.how.stems;
        let cues_no_ms = self.export.stats.cues_no_ms;
        if !is_lan && (gig_picked || stems || cues_no_ms > 0) {
            ui.add_space(12.0);
            egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("Won't carry over to {}", short_name(f))).size(12.0).color(theme::GREY));
                ui.add_space(6.0);
                if cues_no_ms > 0 {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("✕").size(11.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)));
                        ui.label(RichText::new("Cues without millisecond position").size(12.0).color(theme::TEXT));
                    });
                    let unit = if cues_no_ms == 1 { "cue" } else { "cues" };
                    ui.label(RichText::new(format!("{cues_no_ms} Crate {unit} skipped (no ms)")).size(11.0).color(theme::GREY));
                    ui.add_space(6.0);
                }
                if gig_picked {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("✕").size(11.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)));
                        ui.label(RichText::new("Gig info: date, venue, notes").size(12.0).color(theme::TEXT));
                    });
                    ui.label(RichText::new("short note → Comment").size(11.0).color(theme::GREY));
                    ui.add_space(6.0);
                    // EXP-066..068: deduped gig/project caveats (single combined Gig info & notes line)
                    for (name, note) in [("Energy arc", ""), ("Mashup projects", "rendered tracks export instead")] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("✕").size(11.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)).weak());
                            ui.label(RichText::new(name).size(12.0).color(theme::TEXT.gamma_multiply(0.4)));
                        });
                        if !note.is_empty() {
                            ui.add(egui::Label::new(RichText::new(note).size(11.0).color(theme::GREY.gamma_multiply(0.5))).wrap());
                        }
                        ui.add_space(6.0);
                    }
                }
                if stems {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("✕").size(11.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)));
                        ui.label(RichText::new("Stems").size(12.0).color(theme::TEXT));
                    });
                    ui.label(RichText::new(if f == TRAKTOR { "exported as stem files" } else { "copied as audio files" }).size(11.0).color(theme::GREY));
                }
            });
        }
        ui.add_space(16.0);
        if is_lan {
            let db_path = self.library.as_ref().ok().map(|l| l.dir.join(crate::library::DB_NAME));
            let has_what = self.export.what.has_selection();
            let lan_active = self.export.lan.status.is_active();
            let can_send = self.export.lan.can_send(has_what) && db_path.is_some();
            let send_lbl = if lan_active { "Sending\u{2026}".to_string() } else { self.export.lan.send_button_label() };
            let mut send_clicked = false;
            ui.horizontal(|ui| {
                let b = if can_send {
                    egui::Button::new(RichText::new(&send_lbl).size(13.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                } else {
                    egui::Button::new(RichText::new(&send_lbl).size(13.0).color(theme::GREY)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2))
                }
                .corner_radius(8.0)
                .min_size(egui::vec2(124.0, 36.0));
                let r = ui.add_enabled(can_send, b);
                send_clicked = r.clicked() && can_send;
                if !can_send {
                    let why = if lan_active {
                        "LAN transfer in progress"
                    } else if self.export.lan.selected_peer().is_none() {
                        "Select a LAN device first"
                    } else if !has_what {
                        "Choose Whole Library, a gig, or playlists in 3. What"
                    } else {
                        "Open a library first"
                    };
                    r.on_hover_text(why);
                }
                let c = egui::Button::new(RichText::new("Reset choices").size(12.5).color(theme::TEXT_2)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).min_size(egui::vec2(114.0, 36.0));
                if ui.add(c).on_hover_text("Resets every choice back to the defaults").clicked() {
                    self.export.reset();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Reset choices clears every choice back to the defaults").size(12.0).color(theme::GREY));
            if send_clicked {
                if let Some(db) = db_path {
                    self.trigger_lan_transfer(&db);
                }
            }
            if let Some(status_line) = self.export.lan.status.summary_line() {
                ui.add_space(10.0);
                let ink = match &self.export.lan.status {
                    LanTransferStatus::Complete { .. } => theme::OK_TEXT,
                    LanTransferStatus::Declined { .. } => theme::WARN_TEXT,
                    LanTransferStatus::Error(_) => Color32::from_rgb(0xF2, 0x8B, 0x82),
                    _ => theme::TEXT_2,
                };
                ui.add(egui::Label::new(RichText::new(status_line).size(12.0).color(ink)).wrap());
            }
            return;
        }
        // "Export" writes into the chosen folder or stick for all six targets (Traktor, Serato, rekordbox, VirtualDJ, Mixxx, Other).
        // "Cancel" clears every choice back to the defaults.
        let dests = self.export.dests();
        let running = self.export.job.as_mut().map_or(false, |j| j.running());
        let can_export = (f == OTHER || f == TRAKTOR || f == MIXXX || f == VIRTUALDJ || f == SERATO || f == REKORDBOX) && tracks > 0 && !dests.is_empty() && !running;
        let mut go = false;
        ui.horizontal(|ui| {
            let b = if can_export {
                egui::Button::new(RichText::new("Export").size(13.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
            } else {
                egui::Button::new(RichText::new(if running { "Exporting\u{2026}" } else { "Export" }).size(13.0).color(theme::GREY)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2))
            }
            .corner_radius(8.0)
            .min_size(egui::vec2(96.0, 36.0));
            let r = ui.add(b);
            go = r.clicked() && can_export;
            if !can_export {
                let why = if running {
                    "Export in progress"
                } else if tracks == 0 {
                    "Choose what to export first"
                } else {
                    "Choose a folder or USB stick first"
                };
                r.on_hover_text(why);
            }
            let c = egui::Button::new(RichText::new("Reset choices").size(12.5).color(theme::TEXT_2)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).min_size(egui::vec2(114.0, 36.0));
            if ui.add(c).on_hover_text("Resets every choice back to the defaults").clicked() {
                self.export.reset();
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Reset choices clears every choice back to the defaults").size(12.0).color(theme::GREY));
        if go {
            self.start_export(dests, bytes, tracks as u64);
        }
        let copy_on = self.export.how.copy;
        if let Some(j) = self.export.job.as_mut() {
            ui.add_space(10.0);
            if j.running() {
                let done = j.done.load(std::sync::atomic::Ordering::Relaxed);
                let td = j.tracks_done.load(std::sync::atomic::Ordering::Relaxed);
                let msg = if copy_on && j.total > 0 {
                    format!("Writing {} of {}", size_text(done.min(j.total)), size_text(j.total))
                } else if j.tracks_total > 0 {
                    format!("Writing {} of {} tracks\u{2026}", td.min(j.tracks_total), j.tracks_total)
                } else {
                    "Writing export files\u{2026}".to_string()
                };
                ui.label(RichText::new(msg).size(12.0).color(theme::TEXT_2));
                if copy_on && j.total > 0 {
                    ui.add_space(4.0);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 3.0, Color32::from_rgb(0x26, 0x29, 0x30));
                    let share = (done as f32 / j.total as f32).clamp(0.0, 1.0);
                    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, 6.0)), 3.0, Color32::from_rgb(0x4C, 0x9A, 0xFF));
                } else if j.tracks_total > 0 {
                    ui.add_space(4.0);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 3.0, Color32::from_rgb(0x26, 0x29, 0x30));
                    let share = (td as f32 / j.tracks_total as f32).clamp(0.0, 1.0);
                    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, 6.0)), 3.0, Color32::from_rgb(0x4C, 0x9A, 0xFF));
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            } else {
                match j.result.as_ref() {
                    Some(Ok(w)) => {
                        for x in w {
                            ui.label(RichText::new(format!("\u{2713} Written to {}", x.folder.display())).size(12.0).color(theme::OK_TEXT));
                            let mut stats = vec![format!("{} files", x.files)];
                            if x.copied > 0 {
                                stats.push(format!("{} copied", x.copied));
                            }
                            if x.converted > 0 {
                                stats.push(format!("{} converted", x.converted));
                            }
                            if x.tagged > 0 {
                                stats.push(format!("{} tagged", x.tagged));
                            }
                            if x.cues > 0 {
                                stats.push(format!("{} cues", x.cues));
                            }
                            if x.stems_copied > 0 {
                                stats.push(format!("{} stems", x.stems_copied));
                            }
                            ui.label(RichText::new(stats.join(" \u{00B7} ")).size(11.5).color(theme::GREY));
                            if x.missing > 0 {
                                ui.label(RichText::new(format!("{} files not on disk, skipped", x.missing)).size(11.5).color(theme::WARN_TEXT));
                            }
                        }
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e).size(12.0).color(Color32::from_rgb(0xF2, 0x8B, 0x82)));
                    }
                    None => {}
                }
            }
        }
    }

    /// Starts writing what is picked into each destination, on a thread. The destination checks and every write rule are in `export_write`.
    fn start_export(&mut self, dests: Vec<std::path::PathBuf>, total: u64, tracks_total: u64) {
        let Some(h) = self.library.as_ref().ok().map(|l| l.handle.clone()) else { return };
        let what = &self.export.what;
        let nodes: Vec<(String, Option<String>, i64)> = what.playlists.iter().filter_map(|id| self.tree.iter().find(|n| n.id == *id)).map(|n| (n.name.clone(), if n.kind == combine_library::api::PlaylistKind::Smart { n.rule.clone() } else { None }, n.id)).collect();
        let gigs: Vec<GigOut> = self
            .export
            .gigs
            .iter()
            .filter_map(|g| {
                let lists: Vec<(usize, Plist)> = g.lists.iter().enumerate().filter(|(_, l)| what.gig_lists.contains(&l.id)).map(|(i, l)| (i + 1, Plist { name: l.name.clone(), times: l.times.clone(), tracks: l.items.clone() })).collect();
                (!lists.is_empty()).then(|| GigOut { root: g.title.clone(), lists })
            })
            .collect();
        let (all, copy, traktor, cues, flat) = (what.all, self.export.how.copy, self.export.format == TRAKTOR, self.export.how.cues, self.export.format == MIXXX || self.export.format == VIRTUALDJ);
        let (virtualdj, mixxx) = (self.export.format == VIRTUALDJ, self.export.format == MIXXX);
        let serato = self.export.format == SERATO;
        let rekordbox = self.export.format == REKORDBOX;
        let tag = self.export.how.tag;
        let pioneer = rekordbox && (self.export.how.pioneer || self.export.loc == Where::Stick || self.export.loc == Where::Both);
        let stems = self.export.how.stems;
        // "Convert files the target cannot play": ticked, with its choice (AIFF 16-bit or MP3 320), and only with the music copied
        let convert = (self.export.how.convert && self.export.how.copy).then(|| if self.export.how.aiff { crate::export_convert::To::Aiff16 } else { crate::export_convert::To::Mp3_320 });
        let done = std::sync::Arc::new(AtomicU64::new(0));
        let tracks_done = std::sync::Arc::new(AtomicU64::new(0));
        let d2 = done.clone();
        let td2 = tracks_done.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(run_export_with_progress(&h, gigs, nodes, all, copy, traktor, cues, flat, virtualdj, mixxx, serato, rekordbox, convert, tag, pioneer, stems, dests, &d2, Some(&td2)));
        });
        self.export.job = Some(ExportJob { done, total, tracks_done, tracks_total, rx, result: None, started: std::time::Instant::now(), speed_dir: self.dir.clone(), dests: self.export.dests(), logged: false });
    }
}

/// The whole export: the library's playlists read (read only), then the plan written into each destination.
#[cfg_attr(not(test), allow(dead_code))]
pub fn run_export(h: &LibraryHandle, gigs: Vec<GigOut>, nodes: Vec<(String, Option<String>, i64)>, all: bool, copy: bool, traktor: bool, cues: bool, flat: bool, virtualdj: bool, mixxx: bool, serato: bool, rekordbox: bool, convert: Option<crate::export_convert::To>, dests: Vec<std::path::PathBuf>, done: &AtomicU64) -> Result<Vec<Written>, String> {
    run_export_with_progress(h, gigs, nodes, all, copy, traktor, cues, flat, virtualdj, mixxx, serato, rekordbox, convert, false, false, false, dests, done, None)
}

/// The whole export with optional `lofty` metadata tag writing into copied files.
#[cfg_attr(not(test), allow(dead_code))]
pub fn run_export_with_tag(h: &LibraryHandle, gigs: Vec<GigOut>, nodes: Vec<(String, Option<String>, i64)>, all: bool, copy: bool, traktor: bool, cues: bool, flat: bool, virtualdj: bool, mixxx: bool, serato: bool, rekordbox: bool, convert: Option<crate::export_convert::To>, tag: bool, dests: Vec<std::path::PathBuf>, done: &AtomicU64) -> Result<Vec<Written>, String> {
    run_export_with_progress(h, gigs, nodes, all, copy, traktor, cues, flat, virtualdj, mixxx, serato, rekordbox, convert, tag, false, false, dests, done, None)
}

/// The whole export with optional track progress counter (`tracks_done`). When `all == true` (`WholeLibrary`),
/// preserves all library playlist names in addition to `"All music"`.
pub fn run_export_with_progress(
    h: &LibraryHandle,
    gigs: Vec<GigOut>,
    nodes: Vec<(String, Option<String>, i64)>,
    all: bool,
    copy: bool,
    traktor: bool,
    cues: bool,
    flat: bool,
    virtualdj: bool,
    mixxx: bool,
    serato: bool,
    rekordbox: bool,
    convert: Option<crate::export_convert::To>,
    tag: bool,
    pioneer: bool,
    stems: bool,
    dests: Vec<std::path::PathBuf>,
    done: &AtomicU64,
    tracks_done: Option<&AtomicU64>,
) -> Result<Vec<Written>, String> {
    let mut playlists: Vec<Plist> = Vec::new();
    let mut seen_ids: std::collections::HashSet<i64> = nodes.iter().map(|(_, _, id)| *id).collect();
    if all {
        let all_tracks = library_tracks(h, Filter::default());
        if let Some(td) = tracks_done {
            td.fetch_add(all_tracks.len() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        playlists.push(Plist { name: "All music".to_string(), times: String::new(), tracks: all_tracks });
        if let Ok(tree) = h.playlist_tree() {
            for n in tree {
                if n.kind == combine_library::api::PlaylistKind::Folder || !seen_ids.insert(n.id) {
                    continue;
                }
                let f = match (n.kind, n.rule.as_ref()) {
                    (combine_library::api::PlaylistKind::Smart, Some(r)) => Filter { text: Some(r.clone()), ..Default::default() },
                    _ => Filter { playlist: Some(n.id), ..Default::default() },
                };
                let tr = library_tracks(h, f);
                if let Some(td) = tracks_done {
                    td.fetch_add(tr.len() as u64, std::sync::atomic::Ordering::Relaxed);
                }
                playlists.push(Plist { name: n.name, times: String::new(), tracks: tr });
            }
        }
    }
    for (name, rule, id) in nodes {
        let f = match rule {
            Some(r) => Filter { text: Some(r), ..Default::default() },
            None => Filter { playlist: Some(id), ..Default::default() },
        };
        let tr = library_tracks(h, f);
        if let Some(td) = tracks_done {
            td.fetch_add(tr.len() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        playlists.push(Plist { name, times: String::new(), tracks: tr });
    }
    if let Some(td) = tracks_done {
        let gig_count: u64 = gigs.iter().flat_map(|g| g.lists.iter()).map(|(_, l)| l.tracks.len() as u64).sum();
        if gig_count > 0 && !all {
            td.fetch_add(gig_count, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let mut plan = Plan { gigs, playlists, copy, traktor, cues, flat, virtualdj, mixxx, serato, rekordbox, convert, tag, pioneer, stems, stems_dir: None };
    // Enrich gig tracks with full library metadata (album, genre, comment, rating) when available
    if !plan.gigs.is_empty() {
        let by_uid: HashMap<[u8; 16], Track> = library_tracks(h, Filter::default()).into_iter().filter_map(|t| t.uid.map(|u| (u, t))).collect();
        for t in plan.gigs.iter_mut().flat_map(|g| g.lists.iter_mut()).flat_map(|l| l.1.tracks.iter_mut()) {
            if let Some(u) = t.uid {
                if let Some(lib_t) = by_uid.get(&u) {
                    if t.album.is_empty() { t.album = lib_t.album.clone(); }
                    if t.genre.is_empty() { t.genre = lib_t.genre.clone(); }
                    if t.comment.is_empty() { t.comment = lib_t.comment.clone(); }
                    if t.rating.is_none() { t.rating = lib_t.rating; }
                    if t.bpm.is_none() { t.bpm = lib_t.bpm; }
                    if t.key.is_empty() { t.key = lib_t.key.clone(); }
                }
            }
        }
    }
    if wants_cues(traktor, rekordbox || pioneer || virtualdj || mixxx, serato, cues) {
        for t in plan.gigs.iter_mut().flat_map(|g| g.lists.iter_mut()).flat_map(|l| l.1.tracks.iter_mut()).chain(plan.playlists.iter_mut().flat_map(|l| l.tracks.iter_mut())) {
            if t.cues.is_empty() {
                if let Some(u) = t.uid {
                    t.cues = cues_of(h, u);
                }
            }
        }
    }
    dests.iter().map(|d| write(&plan, d, done)).collect()
}

/// The Other target (M3U playlists and a text list) and the Traktor target (a collection file, NML): the two targets with a writer so far.
pub const OTHER: usize = 5;
/// Mixxx: flat M3U8 playlists and a `mixxxdb.sqlite` (library data with cues, loops and BPM) in the pack.
pub const MIXXX: usize = 4;
/// VirtualDJ: flat M3U8 playlists and a `database.xml` (songs with cues, loops and grid) in the pack.
pub const VIRTUALDJ: usize = 3;

/// Whether the cues are read from the library for this export: with cues on, for every target that has a cue writer (the Traktor file, the rekordbox file, the Serato tags).
fn wants_cues(traktor: bool, rekordbox: bool, serato: bool, cues: bool) -> bool {
    cues && (traktor || rekordbox || serato)
}

/// A song's cues and loops as Traktor files them (read only). Only a cue whose position the library holds in milliseconds can be written; the grid's first beat is a
/// grid marker (TYPE 4) when no cue of that kind is kept.
fn cues_of(h: &LibraryHandle, uid: [u8; 16]) -> Vec<crate::export_nml::Cue> {
    use crate::export_nml::Cue;
    let mut out: Vec<Cue> = h.get_cues(uid).unwrap_or_default().iter().filter_map(cue_of).collect();
    if !out.iter().any(|c| c.kind == 4) {
        if let Ok(Some(g)) = h.get_grid(uid) {
            if let Some(ms) = g.first_ms.filter(|m| has_position(*m)) {
                out.push(Cue { name: "AutoGrid".into(), kind: 4, start_ms: ms, len_ms: 0.0, hotcue: -1 });
            }
        }
    }
    out
}

/// A millisecond position that can be written: a real, non-negative number.
fn has_position(ms: f64) -> bool {
    ms.is_finite() && ms >= 0.0
}

/// One library cue as an export cue (Q-41): a cue with no millisecond position (made in Crate, held in frames only) is not written to any copied file, so it
/// gives None here and is in no export count; a cue with a position is written as before.
fn cue_of(c: &combine_library::api::CueView) -> Option<crate::export_nml::Cue> {
    let kind = crate::export_nml::traktor_type(&c.kind)?;
    let start_ms = c.pos_ms.filter(|m| has_position(*m))?;
    Some(crate::export_nml::Cue { name: c.name.clone(), kind, start_ms, len_ms: c.len_ms.filter(|m| has_position(*m)).unwrap_or(0.0), hotcue: if kind == 4 { -1 } else { c.slot.unwrap_or(-1) } })
}

/// An export being written on a thread: the bytes copied so far and the result once it ends.
pub struct ExportJob {
    pub done: std::sync::Arc<AtomicU64>,
    pub total: u64,
    pub tracks_done: std::sync::Arc<AtomicU64>,
    pub tracks_total: u64,
    rx: Receiver<Result<Vec<Written>, String>>,
    pub result: Option<Result<Vec<Written>, String>>,
    started: std::time::Instant,
    speed_dir: std::path::PathBuf,
    dests: Vec<std::path::PathBuf>,
    logged: bool,
}

impl ExportJob {
    fn started_secs(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// True while the export still runs; takes its result when it ends.
    pub fn running(&mut self) -> bool {
        if self.result.is_none() {
            if let Ok(r) = self.rx.try_recv() {
                // the speed of this copy is kept for the Time row (only a real copy of some size counts)
                if r.is_ok() && !self.logged {
                    self.logged = true;
                    let bytes = self.done.load(std::sync::atomic::Ordering::Relaxed);
                    for d in &self.dests {
                        crate::export_speed::record(&self.speed_dir, d, bytes, self.started.elapsed().as_secs_f64());
                    }
                }
                self.result = Some(r);
            }
        }
        self.result.is_none()
    }
}

/// The songs of a library scope, with what a playlist file needs of each (read only).
fn library_tracks(h: &LibraryHandle, f: Filter) -> Vec<Track> {
    let mut out = Vec::new();
    let mut after = None;
    loop {
        let q = ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: f.clone(), columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Album, Column::Bpm, Column::Key, Column::Rating, Column::Length, Column::Path, Column::Comment, Column::Genre]) };
        let Ok(page) = h.list_page(q) else { break };
        out.extend(page.rows.iter().map(|r| Track {
            title: r.title.clone().unwrap_or_default(),
            artist: r.artist.clone().unwrap_or_default(),
            secs: r.length_s,
            path: r.path.clone().unwrap_or_default(),
            uid: Some(r.uid),
            bpm: r.bpm,
            key: r.key.clone().unwrap_or_default(),
            album: r.album.clone().unwrap_or_default(),
            genre: r.genre.clone().unwrap_or_default(),
            comment: r.comment.clone().unwrap_or_default(),
            rating: r.rating,
            cues: Vec::new(),
        }));
        match page.next {
            Some(n) => after = Some(n),
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::export_page::{ListRow, What};
    use super::*;

    fn gig(id: i64, name: &str, n: usize) -> GigRow {
        GigRow { id, title: format!("{name}, 6 Dec"), name: name.to_string(), lists: (0..n).map(|i| ListRow { id: id * 100 + i as i64, name: format!("List {}", i + 1), times: format!("{:02}:00–{:02}:30", 12 + i, 12 + i), uids: vec![[i as u8; 16]], paths: vec![format!("/m/{i}")], items: vec![] }).collect() }
    }

    #[test]
    fn the_preview_follows_the_format_and_the_pick() {
        let gigs = vec![gig(1, "Wedding", 9)];
        let mut w = What::default();
        // nothing picked: no preview
        assert_eq!(preview(0, &gigs, &w), None);
        for l in gigs[0].lists.iter().take(8) {
            w.gig_lists.insert(l.id);
        }
        let p = preview(0, &gigs, &w).unwrap();
        assert_eq!((p.title.as_str(), p.root.as_str(), p.kind, p.folder_glyph), ("How it will look in Traktor", "Wedding, 6 Dec", "a folder", "▾ ▣"));
        assert_eq!(p.shown.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["01 List 1", "02 List 2", "03 List 3"]);
        assert_eq!(p.more.as_deref(), Some("… 5 more numbered, timed playlists"));
        let s = preview(SERATO, &gigs, &w).unwrap();
        assert_eq!((s.kind, s.folder_glyph, s.more.as_deref()), ("a crate with sub-crates", "▾ ▤", Some("… 5 more numbered, timed sub-crates")));
        assert_eq!(preview(REKORDBOX, &gigs, &w).unwrap().title, "How it will look in rekordbox");
        // each line carries its times, and Mixxx shows the flat files that are written
        assert!(!p.shown[0].1.is_empty() && p.shown[0].1 == gigs[0].lists[0].times);
        assert_eq!(preview(VIRTUALDJ, &gigs, &w).unwrap().kind, "a flat list");
        let m = preview(MIXXX, &gigs, &w).unwrap();
        assert_eq!((m.root.as_str(), m.kind, m.shown[0].0.as_str()), ("Playlists", "flat, no folders", "Wedding, 6 Dec - 01 List 1"));
        // three or fewer: no "more" line; the numbers are the playlists' places in the gig
        let mut w2 = What::default();
        w2.gig_lists.insert(gigs[0].lists[4].id);
        let p2 = preview(0, &gigs, &w2).unwrap();
        assert_eq!((p2.shown[0].0.as_str(), p2.more), ("05 List 5", None));
    }

    #[test]
    fn every_target_with_a_cue_writer_reads_the_cues() {
        assert!(wants_cues(true, false, false, true) && wants_cues(false, true, false, true) && wants_cues(false, false, true, true));
        assert!(!wants_cues(false, false, false, true), "the other targets write no cues");
        assert!(!wants_cues(true, true, true, false), "cues off");
    }

    #[test]
    fn a_cue_with_no_millisecond_position_is_not_exported() {
        use combine_library::api::CueView;
        let cue = |kind: &str, slot: Option<i64>, pos_ms: Option<f64>| CueView { kind: kind.into(), slot, name: "c".into(), pos_frames: Some(44100), end_frames: None, pending: false, pos_ms, len_ms: None, unverified: false };
        // made in Crate: frames only, no milliseconds
        assert_eq!(cue_of(&cue("cue", Some(0), None)), None);
        // not a number, or before the start of the song
        assert_eq!(cue_of(&cue("cue", Some(0), Some(f64::NAN))), None);
        assert_eq!(cue_of(&cue("cue", Some(0), Some(-1.0))), None);
        // with a position: written as before
        let c = cue_of(&cue("cue", Some(2), Some(1500.0))).unwrap();
        assert_eq!((c.kind, c.start_ms, c.hotcue), (0, 1500.0, 2));
        assert_eq!(cue_of(&cue("loop", None, Some(2000.0))).unwrap().kind, 5);
        // a kind Traktor has no type for is not written either
        assert_eq!(cue_of(&cue("mystery", None, Some(5.0))), None);
    }

    #[test]
    fn what_reads_as_the_board_writes_it() {
        let gigs = vec![gig(1, "Wedding", 9), gig(2, "Club", 4)];
        let mut w = What::default();
        for l in gigs[0].lists.iter().take(8) {
            w.gig_lists.insert(l.id);
        }
        assert_eq!(what_text(&gigs, &w, 0, 0), "Wedding · 8 of 9 playlists");
        w.all = true;
        assert_eq!(what_text(&gigs, &w, 2, 1), "All music\nWedding · 8 of 9 playlists\n2 playlists\n1 smart playlist");
        assert_eq!(what_text(&gigs, &What::default(), 0, 0), "");
        assert_eq!((tracks_text(195, 7_730_941_132, true), tracks_text(195, 0, false)), ("195 · 7.2 GB".to_string(), "195 · collection file only".to_string()));
    }

    #[test]
    fn the_tally_counts_each_track_once_and_sums_the_files_that_exist() {
        let d = std::env::temp_dir().join(format!("crate-export-tally-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        std::fs::write(&a, vec![0u8; 1000]).unwrap();
        std::fs::write(&b, vec![0u8; 234]).unwrap();
        let mut m = HashMap::new();
        m.insert([1u8; 16], a.display().to_string());
        m.insert([2u8; 16], b.display().to_string());
        m.insert([3u8; 16], d.join("gone.wav").display().to_string());
        assert_eq!(tally(&m), (3, 1234));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn exporting_all_music_from_a_real_library_writes_a_list_of_every_song_and_changes_nothing_in_it() {
        let d = std::env::temp_dir().join(format!("crate-export-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        let (done, phase) = (AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let s = crate::import_run::write_import(&lib.handle, &lib.dir, &src, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let n = s.created;
        let before = lib.handle.status().unwrap().records;
        let w = run_export(&lib.handle, vec![], vec![], true, false, false, false, false, false, false, false, false, None, vec![d.join("out")], &done).unwrap();
        let list = std::fs::read_to_string(w[0].folder.join("Playlists").join("All music.m3u8")).unwrap();
        assert_eq!(list.lines().filter(|l| l.starts_with("#EXTINF")).count(), n, "one entry per song");
        assert_eq!(lib.handle.status().unwrap().records, before, "the library is unchanged");
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn run_export_with_tag_enriches_gig_tracks_and_writes_all_targets_safely() {
        use combine_library::api::ImportRecord;
        use combine_library::Role;

        let d = std::env::temp_dir().join(format!("crate-export-all6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (lib_dir, music, out) = (d.join("lib"), d.join("music"), d.join("out"));
        std::fs::create_dir_all(&music).unwrap();
        let mp3 = music.join("song.mp3");
        std::fs::write(&mp3, crate::export_tags::tests::mp3_bytes()).unwrap();
        let before = std::fs::read(&mp3).unwrap();

        let lib = crate::library::Library::open(&lib_dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![ImportRecord {
                    title: "Club Anthem".into(),
                    artist: "Artist X".into(),
                    album: "Night Album".into(),
                    genre: "Techno".into(),
                    comment: "Banger".into(),
                    bpm: Some(130.0),
                    key: "8A".into(),
                    length_s: Some(1.0),
                    path: mp3.display().to_string(),
                    ..Default::default()
                }],
            )
            .unwrap();
        let uid = lib.handle.find_by_path(&mp3.display().to_string()).unwrap().unwrap();
        let gig = GigOut {
            root: "Friday Gig".into(),
            lists: vec![(
                1,
                Plist {
                    name: "Peak".into(),
                    times: "23:00–01:00".into(),
                    tracks: vec![Track {
                        title: "Club Anthem".into(),
                        artist: "Artist X".into(),
                        path: mp3.display().to_string(),
                        uid: Some(uid),
                        ..Default::default()
                    }],
                },
            )],
        };
        let done = AtomicU64::new(0);
        // Export to Traktor with tag=true (copies + writes metadata into copies only)
        let w = run_export_with_tag(&lib.handle, vec![gig.clone()], vec![], false, true, true, true, false, false, false, false, false, None, true, vec![out.join("export-t")], &done).unwrap();
        assert_eq!(w[0].tagged, 1);
        assert!(w[0].folder.join("collection.nml").is_file());
        let nml = std::fs::read_to_string(w[0].folder.join("collection.nml")).unwrap();
        assert!(nml.contains("Night Album") && nml.contains("Techno"));

        // Export to rekordbox, Serato, VirtualDJ, Mixxx, Other
        let wr = run_export_with_tag(&lib.handle, vec![gig.clone()], vec![], false, true, false, true, false, false, false, false, true, None, true, vec![out.join("export-rb")], &done).unwrap();
        assert!(wr[0].folder.join("rekordbox.xml").is_file());
        let ws = run_export_with_tag(&lib.handle, vec![gig.clone()], vec![], false, true, false, true, false, false, false, true, false, None, true, vec![out.join("export-s")], &done).unwrap();
        assert!(ws[0].folder.join("_Serato_").join("Subcrates").join("Friday Gig.crate").is_file());
        let wv = run_export_with_tag(&lib.handle, vec![gig.clone()], vec![], false, true, false, true, true, true, false, false, false, None, true, vec![out.join("export-v")], &done).unwrap();
        assert!(wv[0].folder.join("database.xml").is_file());
        let wm = run_export_with_tag(&lib.handle, vec![gig.clone()], vec![], false, true, false, true, true, false, true, false, false, None, true, vec![out.join("export-m")], &done).unwrap();
        assert!(wm[0].folder.join("mixxxdb.sqlite").is_file());
        let wo = run_export_with_tag(&lib.handle, vec![gig], vec![], false, true, false, false, false, false, false, false, false, None, false, vec![out.join("export-o")], &done).unwrap();
        assert!(wo[0].folder.join("Friday Gig").join("01 Peak.m3u8").is_file());

        // Original audio file strictly untouched
        assert_eq!(std::fs::read(&mp3).unwrap(), before);
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn whole_library_export_preserves_playlist_names_artwork_tally_and_track_progress() {
        use combine_library::api::ImportRecord;
        use combine_library::Role;

        let d = std::env::temp_dir().join(format!("crate-export-whole-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (lib_dir, music, out) = (d.join("lib"), d.join("music"), d.join("out"));
        std::fs::create_dir_all(&music).unwrap();
        let wav1 = music.join("one.wav");
        let wav2 = music.join("two.wav");
        std::fs::write(&wav1, vec![1u8; 1024]).unwrap();
        std::fs::write(&wav2, vec![2u8; 2048]).unwrap();

        let lib = crate::library::Library::open(&lib_dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![
                    ImportRecord { title: "One".into(), artist: "A".into(), path: wav1.display().to_string(), ..Default::default() },
                    ImportRecord { title: "Two".into(), artist: "B".into(), path: wav2.display().to_string(), ..Default::default() },
                ],
            )
            .unwrap();
        let u1 = lib.handle.find_by_path(&wav1.display().to_string()).unwrap().unwrap();
        let u2 = lib.handle.find_by_path(&wav2.display().to_string()).unwrap().unwrap();
        let pl_id = lib.handle.create_playlist(Role::Prep, None, "Warm-up Grooves", combine_library::api::PlaylistKind::List, None).unwrap();
        lib.handle.add_playlist_items(Role::Prep, pl_id, vec![u1, u2]).unwrap();

        // Cache artwork for track 1 and verify tally_with_artwork
        let art_path = crate::extras::keep_image_bytes(&lib_dir, &u1, "png", &[0x89, b'P', b'N', b'G', 1, 2]).unwrap();
        crate::extras::set(&lib_dir, &u1, "image", &art_path.to_string_lossy()).unwrap();
        let picked = collect(&lib.handle, &Pick { all: true, ..Default::default() });
        let (t_cnt, b_cnt, art_cnt, art_b) = tally_with_artwork(&lib_dir, &picked);
        assert_eq!((t_cnt, b_cnt, art_cnt, art_b), (2, 3072, 1, 6));
        assert_eq!(artwork_text(art_cnt, art_b), format!("1 cover · {}", size_text(6)));

        // WholeLibrary export preserves playlist names ("All music" + "Warm-up Grooves") and updates track progress
        let done = AtomicU64::new(0);
        let tracks_done = AtomicU64::new(0);
        let w = run_export_with_progress(
            &lib.handle,
            vec![],
            vec![],
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
            false,
            false,
            false,
            vec![out],
            &done,
            Some(&tracks_done),
        )
        .unwrap();

        let pl_dir = w[0].folder.join("Playlists");
        assert!(pl_dir.join("All music.m3u8").is_file());
        assert!(pl_dir.join("Warm-up Grooves.m3u8").is_file());
        let pl_body = std::fs::read_to_string(pl_dir.join("Warm-up Grooves.m3u8")).unwrap();
        assert_eq!(pl_body.lines().filter(|l| l.starts_with("#EXTINF")).count(), 2);
        assert_eq!(tracks_done.load(std::sync::atomic::Ordering::Relaxed), 4);

        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn q41_counts_unportable_cues_without_millisecond_position() {
        use combine_library::api::ImportRecord;
        use combine_library::Role;

        let d = std::env::temp_dir().join(format!("crate-export-q41-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = crate::library::Library::open(&d).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![ImportRecord {
                    title: "One".into(),
                    artist: "A".into(),
                    path: "one.wav".into(),
                    ..Default::default()
                }],
            )
            .unwrap();
        let uid = lib.handle.find_by_path("one.wav").unwrap().unwrap();
        // Cue created in Crate without pos_ms (frame-only): count_unportable_cues surfaces it (Q-41)
        crate::cue_edit::write(
            &lib.handle,
            uid,
            crate::cue_edit::Edit::Put {
                slot: Some(0),
                kind: "cue".into(),
                name: "FrameCue".into(),
                pos_frames: 44_100,
                end_frames: None,
                colour: None,
            },
        )
        .unwrap();

        let mut picked = HashMap::new();
        picked.insert(uid, "one.wav".into());
        assert_eq!(count_unportable_cues(&lib.handle, &picked), 1);

        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }
}
