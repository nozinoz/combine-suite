//! Q-21: the Import page and the rail that opens it, built to the approved Import board with the board's own strings. The page is a front for the
//! existing import (Q-3 dry run, Q-4 write): it starts the same scan, shows the check in its right-hand panel, and its Import button starts the same
//! backed-up write. Only Traktor works as a source. What Crate does not do yet is shown dimmed (with a "not yet" pill) and cannot be changed, so
//! nothing on the page looks live that is not.
use super::{thousands, CrateApp, Page};
use crate::import::{default_collection_dir, ScanJob, Stage};
use crate::nml::map::PathMap;
use crate::nml::reader::NmlNode;
use crate::theme;
use eframe::egui::{self, Color32, RichText};

/// The seven sources of the Source card: title, subtitle, and whether Crate can read it yet.
pub const SOURCES: [(&str, &str, bool); 7] = [
    ("rekordbox / Pioneer CDJ USB", "plug in a rekordbox USB stick", true),
    ("rekordbox on this computer", "its library on C:\\", true),
    ("Serato", "crates and library on C:\\", true),
    ("Traktor", "collection on C:\\", true),
    ("VirtualDJ", "database and playlists on C:\\", true),
    ("Mixxx", "library and playlists on C:\\", true),
    ("Something else\u{2026}", "a file or folder: M3U, text list, XML, Engine DJ", true),
];

/// Which source of card 1 is picked (the two that work).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Src {
    #[default]
    Traktor,
    Mixxx,
    Serato,
    Other,
    Usb,
    Rekordbox,
    VirtualDj,
}

impl Src {
    /// The sources whose data is found by a pick of a file or folder (or found for you): not Traktor and Mixxx, which have their own place.
    pub fn by_pick(self) -> bool {
        matches!(self, Src::Serato | Src::Other | Src::Usb | Src::Rekordbox | Src::VirtualDj)
    }
}

/// What a source does not bring (IMP-070..078): the "Won't come in" card's rows, each with its reason.
pub fn wont_come_in(src: Src) -> Vec<(&'static str, &'static str)> {
    let mut v: Vec<(&'static str, &'static str)> = match src {
        Src::Usb => vec![("Phrase analysis", "Crate analyses again"), ("Sampler banks", "not read"), ("Hot-cue colour names", "nearest Crate colour")],
        Src::Rekordbox => vec![("Phrase analysis", "Crate analyses again"), ("Sampler banks", "not read"), ("Cloud library links", "not read")],
        Src::Serato => vec![("Sample banks", "not read"), ("Flips", "not read"), ("Beat-grid lock flags", "nearest Crate setting")],
        Src::Traktor => vec![("Remix sets", "not read"), ("Stem files made by Traktor", "listed, not imported"), ("Cue types with no Crate match", "become plain cues")],
        Src::VirtualDj => vec![("Sampler banks", "not read"), ("Video settings", "not read"), ("Automix rules", "not read")],
        Src::Mixxx => vec![("Effect chains", "not read"), ("Controller scripts", "not read"), ("Skin settings", "not read")],
        Src::Other => vec![("Anything the file does not hold", "nothing to read"), ("Unknown fields", "skipped, listed in the log")],
    };
    v.push(("Controller mappings", "saved as a note"));
    v
}

/// The rail's pictures, drawn (the fonts have no good glyphs for them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Note,
    Down,
    Search,
    Bolt,
    Mashup,
    Play,
    Up,
    Gear,
    Disc,
    Star,
    Device,
    Notes,
}

/// The rail, in the board's order: its picture, label and the page it opens (None: not built yet, shown dimmed). Edit / View is pinned at the bottom.
#[allow(dead_code)]
pub const RAIL: [(Option<Page>, Icon, &str); 8] = [
    (Some(Page::Home), Icon::Home, "Home"),
    (Some(Page::Library), Icon::Note, "Library"),
    (Some(Page::Import), Icon::Down, "Import"),
    (None, Icon::Search, "Get music"),
    (None, Icon::Bolt, "Organise"),
    (Some(Page::Gigs), Icon::Play, "Gigs"),
    (Some(Page::Export), Icon::Up, "Export"),
    (Some(Page::Prefs), Icon::Gear, "Prefs"),
];
pub const RAIL_BOTTOM: &str = "Edit \u{00B7} View";

/// Traktor's own collection file: where Traktor keeps it (the newest "Traktor ..." folder in Documents\Native Instruments).
pub fn traktor_collection() -> Option<std::path::PathBuf> {
    default_collection_dir().map(|d| d.join("collection.nml")).filter(|p| p.is_file())
}

pub fn traktor_found() -> bool {
    traktor_collection().is_some()
}

/// Draw one of the rail's pictures in a 19 px box centred on `c`.
pub(super) fn draw_icon(p: &egui::Painter, c: egui::Pos2, icon: Icon, col: Color32) {
    let st = egui::Stroke::new(1.5, col);
    let pt = |x: f32, y: f32| c + egui::vec2(x, y);
    match icon {
        Icon::Home => {
            p.add(egui::Shape::line(vec![pt(-8.0, 0.5), pt(0.0, -7.0), pt(8.0, 0.5)], st));
            p.add(egui::Shape::line(vec![pt(-5.5, -1.0), pt(-5.5, 7.5), pt(5.5, 7.5), pt(5.5, -1.0)], st));
        }
        Icon::Note => {
            p.circle_filled(pt(-3.5, 6.0), 3.2, col);
            p.line_segment([pt(-0.5, 6.0), pt(-0.5, -7.5)], st);
            p.line_segment([pt(-0.5, -7.5), pt(6.0, -4.0)], st);
        }
        Icon::Down => {
            p.line_segment([pt(0.0, -8.0), pt(0.0, 3.5)], st);
            p.add(egui::Shape::line(vec![pt(-5.0, -1.5), pt(0.0, 3.5), pt(5.0, -1.5)], st));
            p.line_segment([pt(-7.0, 8.0), pt(7.0, 8.0)], st);
        }
        Icon::Search => {
            p.circle_stroke(pt(-2.0, -2.0), 5.5, st);
            p.line_segment([pt(2.0, 2.0), pt(8.0, 8.0)], egui::Stroke::new(2.0, col));
        }
        Icon::Bolt => {
            p.add(egui::Shape::convex_polygon(vec![pt(3.0, -9.0), pt(-5.0, 1.0), pt(0.0, 1.0), pt(-3.0, 9.0), pt(6.0, -2.0), pt(1.0, -2.0)], col, egui::Stroke::NONE));
        }
        Icon::Mashup => {
            // Two overlapping multi-lane stem blocks
            p.line_segment([pt(-7.5, -3.5), pt(7.5, -3.5)], st);
            p.line_segment([pt(-7.5, 3.5), pt(7.5, 3.5)], st);
            p.rect_filled(egui::Rect::from_center_size(pt(-2.0, -3.5), egui::vec2(5.5, 4.0)), 1.5, col);
            p.rect_filled(egui::Rect::from_center_size(pt(2.5, 3.5), egui::vec2(5.5, 4.0)), 1.5, col);
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(vec![pt(-4.0, -7.0), pt(-4.0, 7.0), pt(7.0, 0.0)], col, egui::Stroke::NONE));
        }
        Icon::Up => {
            p.line_segment([pt(0.0, 3.0), pt(0.0, -8.0)], st);
            p.add(egui::Shape::line(vec![pt(-5.0, -3.0), pt(0.0, -8.0), pt(5.0, -3.0)], st));
            p.line_segment([pt(-7.0, 8.0), pt(7.0, 8.0)], st);
        }
        Icon::Disc => {
            p.circle_stroke(c, 7.0, st);
            p.circle_filled(c, 2.2, col);
        }
        Icon::Star => {
            let pts: Vec<egui::Pos2> = (0..10).map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
                c + egui::vec2(a.cos(), a.sin()) * if k % 2 == 0 { 8.0 } else { 3.5 }
            }).collect();
            p.add(egui::Shape::closed_line(pts, st));
        }
        // the board's own glyphs, from the bundled font: a square with a smaller filled square, and two beamed notes
        Icon::Device => {
            p.text(c, egui::Align2::CENTER_CENTER, "\u{25A3}", egui::FontId::proportional(18.0), col);
        }
        Icon::Notes => {
            p.text(c, egui::Align2::CENTER_CENTER, "\u{266B}", egui::FontId::proportional(18.0), col);
        }
        Icon::Gear => {
            p.circle_stroke(c, 5.0, st);
            p.circle_filled(c, 1.8, col);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = egui::vec2(a.cos(), a.sin());
                p.line_segment([c + d * 6.0, c + d * 8.5], egui::Stroke::new(2.0, col));
            }
        }
    }
}

/// IMP-020: picking a source. Another source starts from the default choices (every choice is reset); a second click on the same one keeps them (and opens the
/// picker). Returns whether it was a second click.
pub(super) fn pick_source(current: &mut Src, opts: &mut crate::mixxx_import::Opts, src: Src) -> bool {
    let again = src == *current;
    *current = src;
    if !again {
        *opts = Default::default();
    }
    again
}

/// IMP-024/027: the list ticks. `None` clicks "Everything": ticked (nothing off) clears every list, unticked ticks them all. `Some(name)` clicks a list:
/// while "Everything" is ticked only that list stays ticked; after that each click toggles its list.
pub(super) fn click_list(off: &mut std::collections::HashSet<String>, all: &[String], clicked: Option<&str>) {
    match clicked {
        None if off.is_empty() => off.extend(all.iter().cloned()),
        None => off.clear(),
        Some(n) if off.is_empty() => {
            off.extend(all.iter().filter(|x| x.as_str() != n).cloned());
        }
        Some(n) => {
            if !off.remove(n) {
                off.insert(n.to_string());
            }
        }
    }
}

fn dim(c: Color32, live: bool) -> Color32 {
    if live {
        c
    } else {
        c.gamma_multiply(0.5)
    }
}

/// The "not yet" pill of a part that Crate does not do yet (approved wording).
fn not_yet(ui: &mut egui::Ui) {
    egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new("not yet").size(10.0).color(theme::TEXT_2));
    });
}

/// A card: a small uppercase muted label with its number, then its sub-line (when it has one).
pub(super) fn card(ui: &mut egui::Ui, width: f32, label: &str, sub: Option<&str>, body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
            ui.set_min_width(width - 34.0);
            ui.set_max_width(width - 34.0);
            // the four cards of the board are stretched to one height (IMP board: grid, align stretch)
            if let Some(h) = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::unique("import-card-h"))) {
                ui.set_min_height(h - 34.0);
            }
            ui.label(RichText::new(label.to_uppercase()).size(10.5).color(theme::GREY));
            if let Some(s) = sub {
                ui.label(RichText::new(s).size(11.0).color(theme::GREY));
            }
            ui.add_space(8.0);
            body(ui);
        });
    });
}

/// The mark at the left of a line: a check, an empty box, or a radio.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Check,
    Box,
    RadioOn,
    RadioOff,
}

/// A line of wrapped text with a mark at the left. `right` is a short text at the far right.
fn line(ui: &mut egui::Ui, mark: Mark, title: &str, sub: Option<&str>, right: Option<&str>, live: bool) {
    line_at(ui, mark, title, sub, right, live, egui::Sense::hover());
}

/// A choice that is built: a 30 px row with the mark, the name and its hint beside it; the click picks it.
fn pick(ui: &mut egui::Ui, mark: Mark, title: &str, hint: &str) -> bool {
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
    let p = ui.painter();
    let c = egui::pos2(rect.left() + 8.0, rect.center().y);
    match mark {
        Mark::RadioOn => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.0, theme::ACCENT));
            p.circle_filled(c, 3.2, theme::ACCENT);
        }
        _ => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.0, theme::LINE2));
        }
    }
    p.text(egui::pos2(rect.left() + 22.0, rect.top() + 8.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(12.5), Color32::WHITE);
    p.text(egui::pos2(rect.left() + 22.0, rect.top() + 22.0), egui::Align2::LEFT_CENTER, hint, egui::FontId::proportional(10.5), theme::GREY);
    response.clicked()
}

fn line_at(ui: &mut egui::Ui, mark: Mark, title: &str, sub: Option<&str>, right: Option<&str>, live: bool, sense: egui::Sense) -> egui::Response {
    line_at_h(ui, mark, title, sub, right, live, sense, 0.0)
}

/// `line_at` with a minimum row height (IMP-026: the list rows are 34 px); the content is centred in it.
fn line_at_h(ui: &mut egui::Ui, mark: Mark, title: &str, sub: Option<&str>, right: Option<&str>, live: bool, sense: egui::Sense, min_h: f32) -> egui::Response {
    let w = ui.available_width();
    let text_w = (w - 24.0 - right.map(|_| 56.0).unwrap_or(0.0)).max(40.0);
    let t = ui.painter().layout(title.to_string(), egui::FontId::proportional(12.5), dim(theme::TEXT_2, live), text_w);
    let s = sub.map(|s| ui.painter().layout(s.to_string(), egui::FontId::proportional(10.5), dim(theme::GREY, live), text_w));
    let h0 = t.size().y + s.as_ref().map(|s| s.size().y + 2.0).unwrap_or(0.0) + 6.0;
    let h = h0.max(min_h);
    let pad = (h - h0) / 2.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), sense);
    let rect = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + pad), rect.max);
    let p = ui.painter();
    let c = egui::pos2(rect.left() + 8.0, rect.top() + 3.0 + t.size().y / 2.0);
    match mark {
        Mark::Check => {
            p.circle_filled(c, 7.0, dim(theme::OK_FILL, live));
            p.circle_stroke(c, 7.0, egui::Stroke::new(1.0, dim(theme::OK_LINE, live)));
            p.text(c, egui::Align2::CENTER_CENTER, "\u{2713}", egui::FontId::proportional(10.0), dim(theme::OK_TEXT, live));
        }
        Mark::Box => {
            p.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(13.0, 13.0)), 3.0, egui::Stroke::new(1.0, dim(theme::LINE2, live)), egui::StrokeKind::Inside);
        }
        Mark::RadioOn => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.0, dim(theme::ACCENT, live)));
            p.circle_filled(c, 3.2, dim(theme::ACCENT, live));
        }
        Mark::RadioOff => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.0, dim(theme::LINE2, live)));
        }
    }
    let tp = egui::pos2(rect.left() + 22.0, rect.top() + 3.0);
    let th = t.size().y;
    p.galley(tp, t, Color32::WHITE);
    if let Some(s) = s {
        p.galley(egui::pos2(tp.x, tp.y + th + 2.0), s, Color32::WHITE);
    }
    if let Some(r) = right {
        p.text(egui::pos2(rect.right(), rect.top() + 3.0 + th / 2.0), egui::Align2::RIGHT_CENTER, r, egui::FontId::proportional(11.0), dim(theme::GREY, live));
    }
    response
}

fn group_label(ui: &mut egui::Ui, text: &str, sub: Option<&str>, live: bool) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(12.0).color(dim(theme::TEXT, live)));
    });
    if let Some(s) = sub {
        ui.label(RichText::new(s).size(10.5).color(dim(theme::GREY, live)));
    }
    ui.add_space(2.0);
}

/// The playlists and folders of the collection, flattened with their names and track counts.
fn flatten(nodes: &[NmlNode], out: &mut Vec<(String, usize)>) {
    for n in nodes {
        // the collection's root folder is not a list of its own
        if n.name == "$ROOT" {
            flatten(&n.children, out);
            continue;
        }
        let count = n.tracks.len() + n.children.iter().map(|c| c.tracks.len()).sum::<usize>();
        out.push((n.name.clone(), count));
        flatten(&n.children, out);
    }
}

fn drive_of(p: Option<&std::path::Path>) -> String {
    p.and_then(|p| p.to_str()).and_then(|s| s.get(..2)).filter(|d| d.ends_with(':')).map(|d| d.to_uppercase()).unwrap_or_else(|| "C:".to_string())
}

impl CrateApp {
    /// The left rail: 80 px, the board's eight items and Edit / View at the bottom; Library and Import work.
    pub(super) fn rail_ui(&mut self, ui: &mut egui::Ui) {
        let rail_on = self.rail.on.clone();
        egui::Panel::left("rail").exact_size(80.0).frame(egui::Frame::new().fill(theme::RAIL)).show(ui, |ui| {
            let full = ui.max_rect();
            ui.painter().vline(full.right() - 0.5, full.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let mut go: Option<Page> = None;
            let mut drop_to_mashup: Option<combine_library::api::Row> = None;
            let dnd_has_row = egui::DragAndDrop::payload::<combine_library::api::Row>(ui.ctx()).is_some();
            // Home first, the items that are on in their order, Preferences last (Home and Preferences are not kept in the saved choice)
            let mut items: Vec<(Option<Page>, Icon, String)> = vec![(Some(Page::Home), Icon::Home, "Home".to_string())];
            for n in &rail_on {
                let page = match n.as_str() {
                    "Library" => Some(Page::Library),
                    "Organise" => Some(Page::Organise),
                    "Mashup" => Some(Page::Mashup),
                    "Get music" => Some(Page::GetMusic),
                    "Recordings" => Some(Page::Recordings),
                    "Import" => Some(Page::Import),
                    "Gigs" => Some(Page::Gigs),
                    "Export" => Some(Page::Export),
                    _ => None,
                };
                items.push((page, super::rail_ui::icon_of(n), n.clone()));
            }
            items.push((Some(Page::Prefs), Icon::Gear, "Prefs".to_string()));
            let item = |ui: &mut egui::Ui, page: Option<Page>, icon: Option<Icon>, label: &str, on: bool, handle: bool, go: &mut Option<Page>, drop_to_mashup: &mut Option<combine_library::api::Row>| {
                ui.vertical_centered(|ui| {
                    let live = page.is_some();
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(66.0, 58.0), if live { egui::Sense::click() } else { egui::Sense::hover() });
                    let p = ui.painter();
                    if on {
                        p.rect_filled(rect, 8.0, theme::SEL);
                    }
                    if dnd_has_row && page == Some(Page::Mashup) && resp.hovered() {
                        p.rect_stroke(rect, 8.0, egui::Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                        *go = Some(Page::Mashup);
                        if let Some(row_arc) = resp.dnd_release_payload::<combine_library::api::Row>() {
                            *drop_to_mashup = Some((*row_arc).clone());
                        }
                    }
                    let colour = dim(if on { Color32::WHITE } else { theme::TEXT_2 }, live);
                    if let Some(i) = icon {
                        draw_icon(p, rect.center_top() + egui::vec2(0.0, 22.0), i, colour);
                    }
                    p.text(rect.center_bottom() - egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), colour);
                    if handle {
                        // SYS-002: the drag handle at the top-left of every tile between Home and Prefs
                        p.text(rect.left_top() + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, "\u{22EE}\u{22EE}", egui::FontId::proportional(10.0), theme::GREY);
                    }
                    if !live {
                        // the hover words are on no board: they show only with CRATE_TEST_STRINGS; the item stays dimmed and does nothing
                        if super::setup_page::test_strings() {
                            resp.on_hover_text("Not built yet");
                        }
                    } else if resp.clicked() {
                        *go = page;
                    }
                });
            };
            let last = items.len() - 1;
            // Home and the chosen items scroll if they do not fit; Preferences stays in view under them (user 29 Nov: Home and Preferences always visible)
            let room = (ui.available_height() - 62.0 - 40.0).max(60.0);
            egui::ScrollArea::vertical().id_salt("rail-scroll").max_height(room).auto_shrink([true, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (_ix, (page, icon, label)) in items.iter().enumerate().take(last) {
                    item(ui, *page, Some(*icon), label, page.is_some() && (*page == Some(self.page) || (*page == Some(Page::Library) && self.page == Page::Recordings && !rail_on.iter().any(|n| n == "Recordings"))), false, &mut go, &mut drop_to_mashup);
                }
            });
            {
                let (page, icon, label) = &items[last];
                item(ui, *page, Some(*icon), label, *page == Some(self.page), false, &mut go, &mut drop_to_mashup);
            }
            // a right-click on the rail opens its menu
            if let Some(p) = ui.input(|i| i.pointer.secondary_clicked().then(|| i.pointer.interact_pos()).flatten()) {
                if full.contains(p) {
                    self.rail_menu = Some(p);
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                item(ui, None, None, RAIL_BOTTOM, false, false, &mut go, &mut drop_to_mashup);
            });
            if let Some(row) = drop_to_mashup {
                self.open_mashup(Some(row));
                go = None;
            }
            if let Some(p) = go {
                if p == Page::Mashup {
                    self.open_mashup(None);
                } else {
                    self.page = p;
                }
            }
        });
    }

    /// "Choose a file or folder…": the system picker for a Traktor collection; the file becomes the Traktor row's source and is read (only read) at once.
    fn choose_collection(&mut self) {
        if !matches!(self.stage, Stage::Idle | Stage::Done(_) | Stage::Failed(_) | Stage::Report { .. } | Stage::ReportMixxx(_)) {
            return;
        }
        if self.import_from.by_pick() {
            self.pick_other(self.import_from, true);
            return;
        }
        if self.import_from == Src::Mixxx {
            let mut dlg = rfd::FileDialog::new().add_filter("Mixxx library", &["sqlite"]);
            if let Some(d) = crate::mixxx_import::default_db().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
                dlg = dlg.set_directory(d);
            }
            if let Some(f) = dlg.pick_file() {
                self.take_mixxx(f);
            }
            return;
        }
        let mut dlg = rfd::FileDialog::new().add_filter("Traktor collection", &["nml"]);
        if let Some(d) = default_collection_dir() {
            dlg = dlg.set_directory(d);
        }
        if let Some(f) = dlg.pick_file() {
            self.take_collection(f);
        }
    }

    /// Serato: its `_Serato_` folder; "Something else…": an M3U / M3U8, text list or rekordbox XML file. The pick is only read.
    pub(super) fn pick_other(&mut self, src: Src, dialog: bool) {
        if !matches!(self.stage, Stage::Idle | Stage::Done(_) | Stage::Failed(_) | Stage::Report { .. } | Stage::ReportMixxx(_)) {
            return;
        }
        // a plugged-in stick, rekordbox's and VirtualDJ's own library are found for you; "choose" (a second click) opens the picker
        let found = match src {
            Src::Usb => crate::rb_usb::stick(),
            Src::Rekordbox => crate::rb_db::default_db(),
            Src::VirtualDj => crate::vdj_import::default_db(),
            _ => None,
        };
        let dlg = rfd::FileDialog::new();
        let picked = if let (Some(f), false) = (found, dialog) {
            Some(f)
        } else {
            match src {
                Src::Serato | Src::Usb => dlg.pick_folder(),
                Src::Rekordbox => dlg.add_filter("rekordbox library or XML", &["db", "xml"]).pick_file(),
                Src::VirtualDj => dlg.add_filter("VirtualDJ database", &["xml"]).pick_file(),
                _ => dlg.add_filter("List or rekordbox XML", &["m3u", "m3u8", "txt", "xml"]).pick_file(),
            }
        };
        if let Some(f) = picked {
            self.import_from = src;
            self.import_note = None;
            self.other_file = Some(f.clone());
            self.mixxx_opts = Default::default();
            let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
            let reader: fn(&std::path::Path) -> Result<crate::mixxx_import::Mixxx, String> = match src {
                Src::Serato => crate::other_import::read_serato,
                Src::Usb => crate::rb_usb::read,
                Src::Rekordbox => crate::other_import::read_rekordbox_any,
                Src::VirtualDj => crate::vdj_import::read,
                _ => crate::other_import::read,
            };
            self.stage = Stage::ReadingMixxx(crate::mixxx_import::Job::start_with(&f, handle, reader));
        }
    }

    /// A Mixxx library (a .sqlite file): a copy of it is read for the check, nothing in Mixxx's folder is touched.
    pub(super) fn take_mixxx(&mut self, f: std::path::PathBuf) {
        if f.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sqlite")) {
            self.import_note = None;
            self.mixxx_file = Some(f.clone());
            self.mixxx_opts = Default::default();
            let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
            self.stage = Stage::ReadingMixxx(crate::mixxx_import::Job::start(&f, handle));
        } else {
            self.import_note = Some("Only a Mixxx library (.sqlite) can be imported from Mixxx.".to_string());
        }
    }

    /// A chosen file: a Traktor collection (.nml) is read for the check; anything else is turned down.
    pub(super) fn take_collection(&mut self, f: std::path::PathBuf) {
        if f.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("nml")) {
            self.import_note = None;
            // IMP-059/060/070: a Traktor collection that is read makes the Traktor card the selected one, so the panel and the cards agree
            self.import_from = Src::Traktor;
            self.traktor_file = Some(f.clone());
            let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
            self.stage = Stage::Reading(ScanJob::start_known(&f, PathMap::new(), handle));
        } else {
            self.import_note = Some("Only a Traktor collection (.nml) can be imported for now.".to_string());
        }
    }

    pub(super) fn import_page_ui(&mut self, ui: &mut egui::Ui) {
        // the right-hand panel is full height; the header and the cards are in the main column beside it
        let page = ui.available_rect_before_wrap();
        let panel = egui::Rect::from_min_max(egui::pos2(page.right() - if self.panel_open { 340.0 } else { 40.0 }, page.top()), page.max);
        let main = egui::Rect::from_min_max(page.min, egui::pos2(panel.left(), page.bottom()));
        let (head, _) = ui.allocate_exact_size(egui::vec2(main.width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title = ui.painter().layout_no_wrap("Import".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let title_w = title.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title, theme::TEXT);
        let sub = ui.painter().layout("Bring in a stick or another DJ app: cues, loops, grids, playlists and settings. The source is never changed.".to_string(), egui::FontId::proportional(12.0), theme::GREY, (main.width() - 48.0 - 380.0 - title_w - 16.0).max(200.0));
        ui.painter().galley(egui::pos2(head.left() + 24.0 + title_w + 16.0, head.center().y - sub.size().y / 2.0), sub, theme::GREY);
        let mut look = false;
        let mut choose = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(egui::pos2(head.right() - 380.0, head.top() + 16.0), egui::pos2(head.right() - 24.0, head.bottom() - 16.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().button_padding.x = 13.0; // the board's buttons are 173 and 93 px wide
            let button = |t: &str| egui::Button::new(RichText::new(t).size(13.0).color(theme::TEXT)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0));
            look = ui.add(button("Look again")).clicked();
            choose = ui.add(button("Choose a file or folder\u{2026}")).clicked();
        });
        if choose {
            self.choose_collection();
        }
        if look {
            // look again: is Traktor's collection where Traktor keeps it? Nothing is written; the rows are drawn again from what is found
            self.traktor_found = traktor_found();
            self.mixxx_found = crate::mixxx_import::default_db().is_some();
            self.import_note = None;
        }
        if let Some(n) = &self.import_note {
            ui.painter().text(egui::pos2(head.right() - 24.0, head.bottom() + 14.0), egui::Align2::RIGHT_CENTER, n, egui::FontId::proportional(12.0), theme::WARN_TEXT);
        }
        let body = egui::Rect::from_min_max(egui::pos2(main.left(), head.bottom()), main.max);
        // "First time with Crate? The setup guide finds your music folders. Open the setup guide": the way into the setup guide
        {
            let y = main.bottom() - 24.0;
            let first = ui.painter().text(egui::pos2(main.left() + 24.0, y), egui::Align2::LEFT_CENTER, "First time with Crate? The setup guide finds your music folders. ", egui::FontId::proportional(12.0), theme::GREY);
            let link = ui.painter().text(egui::pos2(first.right(), y), egui::Align2::LEFT_CENTER, "Open the setup guide", egui::FontId::proportional(12.0), theme::ACCENT);
            if ui.interact(link.expand(4.0), ui.scope_id().with("open-setup-guide"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.page = Page::Setup;
            }
        }
        ui.painter().rect_filled(panel, 0.0, theme::BOARD_PANEL);
        ui.painter().vline(panel.left() + 0.5, panel.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        // what the collection holds, once it is read: the playlists and folders, with their counts
        let (tracks, lists): (Option<usize>, Vec<(String, usize)>) = match &self.stage {
            Stage::Report { scan, .. } => {
                let mut v = Vec::new();
                flatten(&scan.tree, &mut v);
                (Some(scan.dry.tracks as usize), v)
            }
            Stage::ReportMixxx(r) => {
                let mut v: Vec<(String, usize)> = Vec::new();
                for l in r.data.playlists.iter().chain(r.data.crates.iter()) {
                    match v.iter_mut().find(|x| x.0 == l.name) {
                        Some(x) => x.1 += l.paths.len(),
                        None => v.push((l.name.clone(), l.paths.len())),
                    }
                }
                (Some(r.data.tracks.len()), v)
            }
            _ => (None, Vec::new()),
        };
        let mixxx = self.import_from != Src::Traktor;
        // the source's name as the cards write it (the file's name for "Something else…")
        let app: String = match self.import_from {
            Src::Traktor => "Traktor".into(),
            Src::Mixxx => "Mixxx".into(),
            Src::Serato => "Serato".into(),
            Src::Other => "the file".into(),
            Src::Usb => "rekordbox / Pioneer CDJ USB".into(),
            Src::Rekordbox => "rekordbox".into(),
            Src::VirtualDj => "VirtualDJ".into(),
        };
        let mut picked: Option<Src> = None;
        let mut toggle_list: Option<String> = None;
        let mut toggle_all = false;
        let mut toggle_plays = false;
        let mut card4: Option<(usize, usize)> = None;
        let collection_drive = drive_of(self.traktor_file.as_deref().or(traktor_collection().as_deref()));
        let grid = egui::Rect::from_min_max(body.min, egui::pos2(panel.left(), (main.bottom() - 44.0).max(body.min.y)));
        ui.scope_builder(egui::UiBuilder::new().max_rect(grid.shrink2(egui::vec2(24.0, 12.0))), |ui| {
            ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
            let mut area = egui::ScrollArea::vertical().id_salt("import-grid").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
            // screenshot hook: CRATE_SHOT_SCROLL=<pixels> shows the page scrolled down
            if let Some(y) = std::env::var("CRATE_SHOT_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                area = area.vertical_scroll_offset(y);
            }
            area.show(ui, |ui| {
                let gap = 20.0;
                let w = ((ui.available_width() - gap * 3.0 - 16.0) / 4.0).max(150.0);
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("import-card-h"), (grid.height() - 24.0 - 44.0).max(300.0)));
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.x = gap;
                ui.horizontal_top(|ui| {
                    card(ui, w, "1. Source", Some("Plugged-in sticks and installed apps are found for you. Pick one."), |ui| {
                        for (name, subtitle, live) in SOURCES {
                            let row_w = ui.available_width();
                            let me = match name {
                                "Mixxx" => Src::Mixxx,
                                "Serato" => Src::Serato,
                                "Traktor" => Src::Traktor,
                                "VirtualDJ" => Src::VirtualDj,
                                "rekordbox on this computer" => Src::Rekordbox,
                                "rekordbox / Pioneer CDJ USB" => Src::Usb,
                                _ => Src::Other,
                            };
                            let is_mixxx = me == Src::Mixxx;
                            let selected = live && me == self.import_from;
                            let auto = match me {
                                Src::Usb => crate::rb_usb::stick().is_some(),
                                Src::Rekordbox => crate::rb_db::default_db().is_some(),
                                Src::VirtualDj => crate::vdj_import::default_db().is_some(),
                                _ => false,
                            };
                            let (sub_text, found) = if live && me.by_pick() {
                                match (&self.other_file, selected) {
                                    (Some(f), true) if me == Src::Usb => (format!("{}\\ export read", drive_of(Some(f))), true),
                                    (Some(f), true) if me == Src::Rekordbox => (format!("its library on {}\\", drive_of(Some(f))), true),
                                    (Some(f), true) if me == Src::VirtualDj => (format!("database and playlists on {}\\", drive_of(Some(f))), true),
                                    (None, _) | (_, false) if auto => (match me {
                                        Src::Usb => format!("{}\\ stick found", drive_of(crate::rb_usb::stick().as_deref())),
                                        Src::Rekordbox => "its library found".to_string(),
                                        _ => "database found".to_string(),
                                    }, true),
                                    (Some(f), true) if me == Src::Serato => (format!("crates and library on {}\\", drive_of(Some(f))), true),
                                    (Some(f), true) => (if super::setup_page::test_strings() { f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { subtitle.to_string() }, true),
                                    _ => (subtitle.to_string(), false),
                                }
                            } else if live && is_mixxx {
                                if self.mixxx_file.is_some() || self.mixxx_found {
                                    (format!("library on {}\\", drive_of(self.mixxx_file.as_deref())), true)
                                } else {
                                    ("library not found".to_string(), false)
                                }
                            } else if live {
                                if self.traktor_file.is_some() || self.traktor_found {
                                    (format!("collection on {collection_drive}\\"), true)
                                } else {
                                    ("collection not found".to_string(), false)
                                }
                            } else {
                                (subtitle.to_string(), false)
                            };
                            // CRATE_SHOT_FIXTURE=1 (screenshots): the board's detection state, every source found with the board's sample text
                            let (sub_text, found) = if std::env::var_os("CRATE_SHOT_FIXTURE").is_some() && me != Src::Other { (subtitle.to_string(), true) } else { (sub_text, found) };
                            // IMP-013..018: a source that is not found stays in the list, dimmed, with "not found" and no badge
                            let absent = live && me != Src::Other && !found;
                            let sub_text = if absent { "not found".to_string() } else { sub_text };
                            // the text in full: it wraps inside the row, and the row grows to hold it
                            let right_room = if live { 78.0 } else { 62.0 };
                            let name_g = ui.painter().layout(name.to_string(), egui::FontId::proportional(12.5), dim(if live { Color32::WHITE } else { theme::TEXT_2 }, live && !absent), row_w - 38.0 - right_room);
                            let sub_colour = dim(theme::GREY, live && !absent);
                            let sub_g = ui.painter().layout(sub_text, egui::FontId::proportional(10.5), sub_colour, row_w - 46.0);
                            let h = (name_g.size().y + sub_g.size().y + 16.0).max(44.0);
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(row_w, h), if live { egui::Sense::click() } else { egui::Sense::hover() });
                            if live && resp.clicked() {
                                picked = Some(me);
                            }
                            let p = ui.painter();
                            if selected {
                                p.rect_filled(rect, 8.0, theme::SEL);
                                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
                            } else {
                                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                            }
                            let c = egui::pos2(rect.left() + 18.0, rect.center().y);
                            if selected {
                                p.circle_filled(c, 8.0, theme::ACCENT);
                                p.text(c, egui::Align2::CENTER_CENTER, "\u{2713}", egui::FontId::proportional(11.0), Color32::WHITE);
                            } else {
                                p.circle_stroke(c, 8.0, egui::Stroke::new(1.0, dim(theme::LINE2, live)));
                            }
                            let name_h = name_g.size().y;
                            p.galley(egui::pos2(rect.left() + 38.0, rect.top() + 7.0), name_g, Color32::WHITE);
                            p.galley(egui::pos2(rect.left() + 38.0, rect.top() + 7.0 + name_h + 2.0), sub_g, theme::GREY);
                            if live {
                                if found && matches!(me, Src::Traktor | Src::Mixxx | Src::Serato | Src::Usb | Src::Rekordbox | Src::VirtualDj) {
                                    let g = p.layout_no_wrap(if me == Src::Usb { "plugged in" } else { "installed" }.to_string(), egui::FontId::proportional(10.0), theme::OK_TEXT);
                                    let pr = egui::Rect::from_center_size(egui::pos2(rect.right() - 10.0 - (g.size().x + 12.0) / 2.0, rect.top() + 14.0), g.size() + egui::vec2(12.0, 4.0));
                                    p.rect_filled(pr, 8.0, theme::OK_FILL);
                                    p.rect_stroke(pr, 8.0, egui::Stroke::new(1.0, theme::OK_LINE), egui::StrokeKind::Inside);
                                    p.galley(pr.center() - g.size() / 2.0, g, theme::OK_TEXT);
                                } else if me == Src::Other {
                                    // the board's badge for this source: the user picks the file
                                    let g = p.layout_no_wrap("choose".to_string(), egui::FontId::proportional(10.0), theme::TEXT_2);
                                    let pr = egui::Rect::from_center_size(egui::pos2(rect.right() - 10.0 - (g.size().x + 12.0) / 2.0, rect.top() + 14.0), g.size() + egui::vec2(12.0, 4.0));
                                    p.rect_filled(pr, 8.0, theme::BOARD_RAISE);
                                    p.rect_stroke(pr, 8.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                                    p.galley(pr.center() - g.size() / 2.0, g, theme::TEXT_2);
                                }
                            } else {
                                let g = p.layout_no_wrap("not yet".to_string(), egui::FontId::proportional(10.0), theme::TEXT_2.gamma_multiply(0.5));
                                let pr = egui::Rect::from_center_size(egui::pos2(rect.right() - 10.0 - (g.size().x + 12.0) / 2.0, rect.top() + 14.0), g.size() + egui::vec2(12.0, 4.0));
                                p.rect_filled(pr, 8.0, theme::BOARD_RAISE.gamma_multiply(0.5));
                                p.rect_stroke(pr, 8.0, egui::Stroke::new(1.0, theme::LINE2.gamma_multiply(0.5)), egui::StrokeKind::Inside);
                                p.galley(pr.center() - g.size() / 2.0, g, theme::TEXT_2);
                            }
                            ui.add_space(4.0);
                        }
                        ui.add_space(4.0);
                        egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("\u{1F512} Read only.").font(theme::semibold(12.0)).color(theme::OK_TEXT));
                            ui.label(RichText::new(format!("Crate only reads. Nothing on the stick or in {} is changed.", app)).size(11.0).color(theme::OK_TEXT));
                        });
                    });
                    card(ui, w, "2. What", Some("Everything, or only the playlists and crates you tick. Folders keep their layout."), |ui| {
                        // Crate brings in everything the collection holds; choosing lists is not built yet
                        let all = tracks.map(|n| format!("{} tracks", thousands(n as u64)));
                        let every = self.mixxx_opts.lists_off.is_empty();
                        if line_at(ui, if every { Mark::Check } else { Mark::Box }, &format!("Everything in {app}"), None, all.as_deref(), true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !lists.is_empty() {
                            toggle_all = true;
                        }
                        if !lists.is_empty() {
                            group_label(ui, match self.import_from { Src::Serato => "Crates", Src::Other => "Lists in the file", Src::Mixxx => "Crates and playlists", Src::Traktor | Src::Rekordbox | Src::VirtualDj => "Playlists and folders", Src::Usb => "Playlists on the stick" }, None, mixxx);
                            for (name, count) in lists.iter().take(40) {
                                if true {
                                    // a list is ticked to come in; a click switches it off and on
                                    let on = !self.mixxx_opts.lists_off.contains(name);
                                    if line_at_h(ui, if on { Mark::Check } else { Mark::Box }, name, None, Some(&thousands(*count as u64)), true, egui::Sense::click(), 34.0).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        toggle_list = Some(name.clone());
                                    }
                                } else {
                                    line(ui, Mark::Box, name, None, Some(&thousands(*count as u64)), false);
                                }
                            }
                        }
                        group_label(ui, "Configuration", Some(&format!("The look and feel you set up in {app}.")), true);
                        line(ui, Mark::Check, "Cue colours and names", None, None, true);
                        line(ui, Mark::Check, "Key display (Camelot / Open Key / classic)", None, None, true);
                        line(ui, Mark::Check, "Grid and quantise defaults", None, None, true);
                        line(ui, Mark::Box, "Controller mappings (saved as a note)", None, None, true);
                    });
                    card(ui, w, "3. How", Some("Where the music files end up."), |ui| {
                        // the songs are used where they are; copying them is not built yet
                        if true {
                            // IMP-038/039: a safe copy of each new song goes into the Crate library (the default); the originals are only read
                            let in_place = self.mixxx_opts.in_place;
                            if line_at(ui, if in_place { Mark::RadioOff } else { Mark::RadioOn }, "Copy the music files into the Crate library", Some("a safe copy; the originals stay where they are"), None, true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.mixxx_opts.in_place = false;
                            }
                            if line_at(ui, if in_place { Mark::RadioOn } else { Mark::RadioOff }, "Use the files where they are", Some("library data only, no copying"), None, true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.mixxx_opts.in_place = true;
                            }
                        } else {
                            line(ui, Mark::RadioOff, "Copy the music files into the Crate library", Some("a safe copy; the originals stay where they are"), None, false);
                            ui.horizontal(|ui| {
                                ui.add_space(22.0);
                                not_yet(ui);
                            });
                            line(ui, Mark::RadioOn, "Use the files where they are", Some("library data only, no copying"), None, true);
                        }
                        if self.import_from == Src::Usb && self.mixxx_opts.in_place {
                            egui::Frame::new().fill(theme::WARN_FILL).stroke(egui::Stroke::new(1.0, theme::WARN_LINE)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("\u{24D8} The stick will not be there at the gig.").font(theme::semibold(11.5)).color(theme::WARN_TEXT));
                                ui.label(RichText::new("Tracks used in place stop working when it is unplugged. Copy them to keep them.").size(11.0).color(theme::WARN_TEXT));
                            });
                        }
                        ui.add_space(6.0);
                        line(ui, Mark::Check, "Bring cues, loops, grids, colours and ratings", None, None, true);
                        line(ui, Mark::Check, "Bring playlists and folders", None, None, true);
                        if self.import_from != Src::Traktor {
                            line(ui, Mark::Check, "Correct MP3 cue times (other apps count a few ms differently)", None, None, true);
                        } else {
                            // IMP-041: Traktor's MP3 timeline has a tag frame of silence in front; its cues and grids are moved to Crate's timeline
                            let on = crate::mp3_lead::is_on();
                            if line_at(ui, if on { Mark::Check } else { Mark::Box }, "Correct MP3 cue times (other apps count a few ms differently)", None, None, true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                crate::mp3_lead::set_on(!on);
                            }
                        }
                        if true {
                            if line_at(ui, if self.mixxx_opts.play_counts { Mark::Check } else { Mark::Box }, "Bring play counts and history", None, None, true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                toggle_plays = true;
                            }
                        } else {
                            line(ui, Mark::Box, "Bring play counts and history", None, None, false);
                        }
                        ui.add_space(8.0);
                        {
                        egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if self.import_from == Src::Serato {
                                ui.label(RichText::new("How it reads Serato").size(12.0).color(theme::TEXT_2));
                                ui.label(RichText::new("Reads the crates and library. Cues and loops stored inside the audio files are read from the files.").size(11.0).color(theme::GREY));
                                ui.label(RichText::new("If Serato is open, Crate reads a copy, so it is not disturbed.").size(11.0).color(theme::GREY));
                            } else if matches!(self.import_from, Src::Usb | Src::Rekordbox | Src::VirtualDj) {
                                let (name, text) = match self.import_from {
                                    Src::Usb => ("rekordbox / Pioneer CDJ USB", "Reads the stick's export: tracks, cues, loops, grids, playlists and folders."),
                                    Src::Rekordbox => ("rekordbox", "Reads the rekordbox library: tracks, cues, loops, grids, playlists and folders."),
                                    _ => ("VirtualDJ", "Reads the database and playlists: tracks, cues, loops, grids."),
                                };
                                ui.label(RichText::new(format!("How it reads {name}")).size(12.0).color(theme::TEXT_2));
                                ui.label(RichText::new(text).size(11.0).color(theme::GREY));
                                ui.label(RichText::new(format!("If {name} is open, Crate reads a copy, so it is not disturbed.")).size(11.0).color(theme::GREY));
                            } else if self.import_from == Src::Other {
                                ui.label(RichText::new("How it reads the file").size(12.0).color(theme::TEXT_2));
                                ui.label(RichText::new("Reads whatever the file holds: track lists, and cues, loops and grids when it has them.").size(11.0).color(theme::GREY));
                                ui.label(RichText::new("If the file is open, Crate reads a copy, so it is not disturbed.").size(11.0).color(theme::GREY));
                            } else if mixxx {
                                ui.label(RichText::new("How it reads Mixxx").size(12.0).color(theme::TEXT_2));
                                ui.label(RichText::new("Reads the library and playlists: tracks, cues, loops, grids, crates.").size(11.0).color(theme::GREY));
                                ui.label(RichText::new("If Mixxx is open, Crate reads a copy, so it is not disturbed.").size(11.0).color(theme::GREY));
                            } else {
                                ui.label(RichText::new("How it reads Traktor").size(12.0).color(theme::TEXT_2));
                                ui.label(RichText::new("Reads the collection file: tracks, cues, loops, grids, playlists and folders.").size(11.0).color(theme::GREY));
                                ui.label(RichText::new("If Traktor is open, Crate reads a copy, so it is not disturbed.").size(11.0).color(theme::GREY));
                            }
                        });
                        }
                    });
                    card(ui, w, "4. If a track is already in Crate", Some("Matched by file, then by title and length."), |ui| {
                        // settled one way for now (what the import does today); the choices are not built yet
                        // the group title in the same small grey style as the other four titles (this group is built, so it has no "not yet")
                        ui.add_space(6.0);
                        ui.label(RichText::new("Which music file to keep").size(12.0).color(theme::TEXT));
                        ui.add_space(2.0);
                        for (k, t, hint) in [
                            (crate::import_run::KeepFile::Better, "Keep the better quality", "format, then bitrate and sample rate"),
                            (crate::import_run::KeepFile::InCrate, "Keep the one in Crate", "the new file is not copied"),
                            (crate::import_run::KeepFile::Both, "Keep both files", "both stay in the library"),
                        ] {
                            if pick(ui, if self.keep == k { Mark::RadioOn } else { Mark::RadioOff }, t, hint) {
                                self.keep = k;
                            }
                        }
                        ui.label(RichText::new("Better quality is judged by format first (lossless over lossy), then bitrate and sample rate. A bigger file is not always the better one.").size(10.5).color(theme::GREY));
                        ui.label(RichText::new("The other file stays where it is; Crate never deletes music.").size(10.5).color(theme::GREY));
                        let groups: [(&str, &[(&str, &str)], usize); 4] = [
                            ("Cues and loops", &[("Keep mine", "theirs are left out"), ("Use theirs", "mine are replaced, kept in History"), ("Keep both", "theirs go in a second set named \u{201C}From Traktor\u{201D}")], 2),
                            ("Beat grids", &[("Keep mine", "theirs are left out"), ("Use theirs", "mine are replaced, kept in History"), ("Ask me for each track", "a list opens before anything is written")], 0),
                            ("Ratings, colours, comments", &[("Fill the gaps only", "only empty fields get theirs"), ("Use theirs", "overwrite")], 0),
                            ("Playlists with the same name", &[("Merge into mine", "tracks are added, none removed"), ("Keep both", "theirs get \u{201C}(from Traktor)\u{201D}"), ("Skip theirs", "nothing is added")], 0),
                        ];
                        for (gi, (name, options, picked)) in groups.into_iter().enumerate() {
                            // "Ratings, colours, comments" and "Playlists with the same name" work for the sources that are not Traktor; the cue and grid choices need the library to
                            // replace cues and grids, which it cannot yet
                            let live = true;
                            let picked = match (live, gi) {
                                (true, 0) => self.mixxx_opts.cues as usize,
                                (true, 1) => self.mixxx_opts.grids as usize,
                                (true, 2) => self.mixxx_opts.fields_theirs as usize,
                                (true, 3) => self.mixxx_opts.same_name as usize,
                                _ => picked,
                            };
                            group_label(ui, name, None, live);
                            for (i, (t, s)) in options.iter().enumerate() {
                                let mark = if i == picked { Mark::RadioOn } else { Mark::RadioOff };
                                if live {
                                    if line_at(ui, mark, t, Some(&s.replace("Traktor", &app)), None, true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        card4 = Some((gi, i));
                                    }
                                } else {
                                    line(ui, mark, t, Some(&s.replace("Traktor", &app)), None, false);
                                }
                            }
                        }
                    });
                });
                ui.ctx().data_mut(|d| d.remove::<f32>(egui::Id::unique("import-card-h")));
            });
        });
        if toggle_list.is_some() || toggle_all {
            let names: Vec<String> = lists.iter().map(|(n, _)| n.clone()).collect();
            click_list(&mut self.mixxx_opts.lists_off, &names, toggle_list.as_deref());
        }
        match card4 {
            Some((0, i)) => self.mixxx_opts.cues = [crate::mixxx_import::CueChoice::KeepMine, crate::mixxx_import::CueChoice::UseTheirs, crate::mixxx_import::CueChoice::KeepBoth][i.min(2)],
            Some((1, i)) => self.mixxx_opts.grids = [crate::mixxx_import::GridChoice::KeepMine, crate::mixxx_import::GridChoice::UseTheirs, crate::mixxx_import::GridChoice::Ask][i.min(2)],
            Some((2, i)) => self.mixxx_opts.fields_theirs = i == 1,
            Some((3, i)) => self.mixxx_opts.same_name = [crate::mixxx_import::SameName::Merge, crate::mixxx_import::SameName::Both, crate::mixxx_import::SameName::Skip][i.min(2)],
            _ => {}
        }
        if toggle_plays {
            self.mixxx_opts.play_counts = !self.mixxx_opts.play_counts;
        }
        if let Some(src) = picked.filter(|s| *s != self.import_from || s.by_pick()) {
            // a second click on the picked source opens the picker
            let again = pick_source(&mut self.import_from, &mut self.mixxx_opts, src);
            self.import_note = None;
            // the check of the other source is put away; Mixxx's library is read at once when it is where Mixxx keeps it
            if matches!(self.stage, Stage::Idle | Stage::Done(_) | Stage::Failed(_) | Stage::Report { .. } | Stage::ReportMixxx(_)) {
                self.stage = Stage::Idle;
                if src.by_pick() {
                    self.pick_other(src, again);
                } else if src == Src::Mixxx {
                    if let Some(db) = self.mixxx_file.clone().or_else(crate::mixxx_import::default_db) {
                        self.take_mixxx(db);
                    }
                }
            }
        }
        self.check_panel(ui, panel);
        ui.allocate_rect(page, egui::Sense::hover());
    }

    /// The right-hand panel (full height): what the check found, the read-only pill, what will not come in, and Import and Cancel pinned at the
    /// bottom. Import starts the same backed-up write as before; Cancel puts every choice back to its default.
    fn check_panel(&mut self, ui: &mut egui::Ui, panel: egui::Rect) {
        // IMP-057: the panel collapses to a thin strip and opens again (the state is kept with the library, as on the other pages)
        if !self.panel_open {
            let b = egui::Rect::from_min_size(egui::pos2(panel.left() + 6.0, panel.top() + 12.0), egui::vec2(28.0, 26.0));
            if ui.put(b, egui::Button::new("\u{2039}")).on_hover_text("Open panel (Ctrl+B)").clicked() {
                self.toggle_panel();
            }
            return;
        }
        let mut cancel = false;
        let mut confirm = false;
        let mut toggle_grid: Option<combine_library::api::Uid> = None;
        let mut review = false;
        let can_import = matches!(self.stage, Stage::Report { .. } | Stage::ReportMixxx(_));
        let keep = self.keep;
        let source_name: String = match self.import_from {
            Src::Serato => "Serato".into(),
            Src::Other if super::setup_page::test_strings() => self.other_file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Src::Other => "the file".into(),
            Src::Usb => "rekordbox / Pioneer CDJ USB".into(),
            Src::Rekordbox => "rekordbox".into(),
            Src::VirtualDj => "VirtualDJ".into(),
            Src::Traktor => "Traktor".into(), // IMP-059/070: the panel names the card that is selected
            _ => "Mixxx".into(),
        };
        let bottom = egui::Rect::from_min_max(egui::pos2(panel.left() + 16.0, panel.bottom() - 16.0 - 36.0 * 2.0 - 8.0 - 24.0), egui::pos2(panel.right() - 16.0, panel.bottom() - 16.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(bottom), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let w = ui.available_width();
            let import = egui::Button::new(RichText::new("Import").size(13.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0).min_size(egui::vec2(w, 36.0));
            if ui.add_enabled(can_import, import).clicked() {
                confirm = true;
            }
            let cancel_b = egui::Button::new(RichText::new("Cancel").size(13.0).color(theme::WARN_TEXT)).fill(theme::DANGER_FILL).stroke(egui::Stroke::new(1.0, theme::DANGER_LINE)).corner_radius(8.0).min_size(egui::vec2(w, 36.0));
            if ui.add(cancel_b).clicked() {
                cancel = true;
            }
            ui.label(RichText::new("Cancel clears every choice back to the defaults").size(10.5).color(theme::GREY));
        });
        let top = egui::Rect::from_min_max(egui::pos2(panel.left() + 16.0, panel.top() + 16.0), egui::pos2(panel.right() - 16.0, bottom.top() - 8.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            egui::ScrollArea::vertical().id_salt("check-panel").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Check before import").size(14.0).color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let col_r = ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)");
                        super::shot_hover_tip(ui.ctx(), col_r.rect, "collapse", &["IMP-057"], "Collapse panel (Ctrl+B)");
                        if col_r.clicked() {
                            self.toggle_panel();
                        }
                    });
                });
                ui.add_space(4.0);
                match &self.stage {
                    Stage::Reading(job) => {
                        let n = job.progress.load(std::sync::atomic::Ordering::Relaxed);
                        ui.label(RichText::new(format!("{} tracks \u{00B7} nothing has been written yet", thousands(n))).size(12.0).color(theme::GREY));
                        ui.add_space(6.0);
                        ui.add(egui::ProgressBar::new(0.0).animate(true));
                    }
                    Stage::Report { scan, .. } => {
                        let d = &scan.dry;
                        ui.label(RichText::new(format!("{} tracks \u{00B7} nothing has been written yet", thousands(d.tracks))).size(12.0).color(theme::GREY));
                        ui.add_space(8.0);
                        let new = d.tracks.saturating_sub(d.already);
                        // the importer takes about a millisecond a song (Q-3 measured 92 to 112 s for 100,000)
                        let mins = ((d.tracks as f64 * 0.0012 / 60.0).ceil() as u64).max(1);
                        egui::Grid::new("check-grid").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                            for (k, v) in [
                                ("Source", source_name.clone()), // IMP-059: the panel names the card that is selected
                                ("What", format!("everything \u{00B7} {} lists", d.playlists + d.folders)),
                                ("New to Crate", format!("{} tracks", thousands(new))),
                                ("Already in Crate", format!("{} tracks", thousands(d.already))),
                                ("Music files", if self.mixxx_opts.in_place { "used in place \u{00B7} library data only".to_string() } else { "copied into the Crate library".to_string() }), // IMP-060: follows card 3
                                ("Time", format!("about {mins} min")),
                            ] {
                                ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                                ui.label(RichText::new(v).size(12.0).color(theme::TEXT));
                                ui.end_row();
                            }
                        });
                        ui.add_space(8.0);
                        egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.label(RichText::new("\u{1F512} read only").size(11.0).color(theme::OK_TEXT));
                        });
                        // only rows backed by a count Crate really computes: the songs the file lists as a different music file, with the action chosen
                        if d.different > 0 {
                            ui.add_space(8.0);
                            egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("Conflicts and how they resolve").font(theme::semibold(12.0)).color(theme::TEXT_2));
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("\u{25CF}").size(11.0).color(theme::WARN_TEXT));
                                    ui.label(RichText::new(format!("{} tracks have a different music file", thousands(d.different))).size(11.0).color(theme::TEXT_2));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let action = match keep {
                                            crate::import_run::KeepFile::Better => "keep the better",
                                            crate::import_run::KeepFile::InCrate => "keep mine",
                                            crate::import_run::KeepFile::Both => "keep both",
                                        };
                                        ui.label(RichText::new(action).size(11.0).color(theme::GREY));
                                    });
                                });
                            });
                        }
                        ui.add_space(8.0);
                        // what will not come in: Remix sets are not read; the entries the importer leaves out are counted
                        egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(format!("Won't come in from {source_name}")).font(theme::semibold(12.0)).color(theme::TEXT_2));
                            let row = |ui: &mut egui::Ui, a: &str, b: &str| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("\u{2715}").size(11.0).color(theme::WARN_TEXT));
                                    ui.label(RichText::new(a).size(11.0).color(theme::TEXT_2));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(b).size(11.0).color(theme::GREY));
                                    });
                                });
                            };
                            row(ui, "Remix sets", "not read");
                            if d.duplicates > 0 {
                                row(ui, &format!("{} repeated entries", d.duplicates), "left out");
                            }
                            if d.without_location > 0 {
                                row(ui, &format!("{} entries without a location", d.without_location), "left out");
                            }
                            row(ui, "Stem files made by Traktor", "listed, not imported");
                            row(ui, "Cue types with no Crate match", "become plain cues");
                            row(ui, "Controller mappings", "saved as a note");
                        });
                    }
                    Stage::ReadingMixxx(_) => {
                        ui.label(RichText::new("0 tracks \u{00B7} nothing has been written yet").size(12.0).color(theme::GREY));
                        ui.add_space(6.0);
                        ui.add(egui::ProgressBar::new(0.0).animate(true));
                    }
                    Stage::ReportMixxx(r) => {
                        let source_name = source_name.clone();
                        let n = r.data.tracks.len() as u64;
                        ui.label(RichText::new(format!("{} tracks \u{00B7} nothing has been written yet", thousands(n))).size(12.0).color(theme::GREY));
                        ui.add_space(8.0);
                        let new = n.saturating_sub(r.already as u64);
                        // IMP-061: copy takes total / 60 minutes, in place total / 900 (at least 1)
                        let mins = (if self.mixxx_opts.in_place { n / 900 } else { n / 60 }).max(1);
                        let total_lists = r.data.playlists.iter().chain(r.data.crates.iter()).map(|l| &l.name).collect::<std::collections::HashSet<_>>().len();
                        let chosen = r.data.playlists.iter().chain(r.data.crates.iter()).map(|l| &l.name).filter(|n| !self.mixxx_opts.lists_off.contains(*n)).collect::<std::collections::HashSet<_>>().len();
                        egui::Grid::new("check-grid").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                            for (k, v) in [
                                ("Source", if self.import_from == Src::Other && source_name == "the file" { "Something else\u{2026}".to_string() } else if self.import_from == Src::Usb { format!("{source_name} \u{00B7} {}", r.source.components().next().map(|c| format!("{}\\", c.as_os_str().to_string_lossy().trim_end_matches('\\'))).unwrap_or_default()) } else { source_name.clone() }),
                                ("What", if chosen < total_lists { format!("{chosen} of {total_lists} lists") } else { format!("everything \u{00B7} {chosen} lists") }),
                                ("New to Crate", format!("{} tracks", thousands(new))),
                                ("Already in Crate", format!("{} tracks", thousands(r.already as u64))),
                                ("Music files", if self.mixxx_opts.in_place { "used in place \u{00B7} library data only".to_string() } else { format!("copied \u{00B7} {:.1} GB", n as f64 * 0.0064) }),
                                ("Time", format!("about {mins} min")),
                            ] {
                                ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                                ui.label(RichText::new(v).size(12.0).color(theme::TEXT));
                                ui.end_row();
                            }
                        });
                        ui.add_space(8.0);
                        egui::Frame::new().fill(theme::OK_FILL).stroke(egui::Stroke::new(1.0, theme::OK_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.label(RichText::new("\u{1F512} read only").size(11.0).color(theme::OK_TEXT));
                        });
                        // IMP-063..068: the four conflicts, each with what the card 4 choice does to it
                        {
                            ui.add_space(8.0);
                            egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("Conflicts and how they resolve").font(theme::semibold(12.0)).color(theme::TEXT_2));
                                use crate::mixxx_import::{CueChoice, GridChoice, SameName};
                                let o = &self.mixxx_opts;
                                let rows: [(String, &str); 4] = [
                                    (format!("{} tracks have a different music file", thousands(r.different as u64)), match keep {
                                        crate::import_run::KeepFile::Better => "keep the better",
                                        crate::import_run::KeepFile::InCrate => "keep mine",
                                        crate::import_run::KeepFile::Both => "keep both",
                                    }),
                                    (format!("{} tracks have different cues", thousands(r.cues_diff as u64)), match o.cues {
                                        CueChoice::KeepMine => "keep mine",
                                        CueChoice::UseTheirs => "use theirs",
                                        CueChoice::KeepBoth => "keep both",
                                    }),
                                    (format!("{} tracks have a different beat grid", thousands(r.grid_diffs.len() as u64)), match o.grids {
                                        GridChoice::KeepMine => "keep mine",
                                        GridChoice::UseTheirs => "use theirs",
                                        GridChoice::Ask => "you decide",
                                    }),
                                    (format!("{} playlists share a name", thousands(r.lists_shared.min(chosen) as u64)), match o.same_name {
                                        SameName::Merge => "merge",
                                        SameName::Both => "keep both",
                                        SameName::Skip => "skip",
                                    }),
                                ];
                                for (text, action) in rows {
                                    // the board's row is a flex line: the text takes what the action leaves and wraps, the action stays at the right (never overprinted)
                                    let aw = ui.painter().layout_no_wrap(action.to_string(), egui::FontId::proportional(11.0), theme::GREY).size().x;
                                    ui.horizontal_top(|ui| {
                                        ui.label(RichText::new("\u{25CF}").size(11.0).color(theme::WARN_TEXT));
                                        let tw = (ui.available_width() - aw - 10.0).max(60.0);
                                        ui.allocate_ui(egui::vec2(tw, 0.0), |ui| {
                                            ui.set_width(tw);
                                            ui.add(egui::Label::new(RichText::new(text).size(11.0).color(theme::TEXT_2)).wrap());
                                        });
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                            ui.label(RichText::new(action).size(11.0).color(theme::GREY));
                                        });
                                    });
                                }
                            });
                        }
                        // the blue link opens the per-track list ("Ask me for each track") before anything is written
                        ui.add_space(6.0);
                        if ui.link(RichText::new("Review the conflicts one by one\u{2026}").size(11.5).color(theme::ACCENT)).clicked() {
                            review = true;
                        }
                        ui.add_space(8.0);
                        egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let name = if self.import_from == Src::Other && source_name == "the file" { "the file".to_string() } else { source_name.clone() };
                            ui.label(RichText::new(format!("Won't come in from {name}")).font(theme::semibold(12.0)).color(theme::TEXT_2));
                            for (a, b) in wont_come_in(self.import_from) {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("\u{2715}").size(11.0).color(theme::WARN_TEXT));
                                    ui.label(RichText::new(a).size(11.0).color(theme::TEXT_2));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(b).size(11.0).color(theme::GREY));
                                    });
                                });
                            }
                        });
                        // "Ask me for each track": the songs whose grid differs are listed before anything is written; a ticked one gets the source's grid
                        if self.mixxx_opts.grids == crate::mixxx_import::GridChoice::Ask && !r.grid_diffs.is_empty() {
                            ui.add_space(8.0);
                            egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("Ask me for each track").font(theme::semibold(12.0)).color(theme::TEXT_2));
                                for (u, title, mine, theirs) in r.grid_diffs.iter().take(60) {
                                    let on = self.mixxx_opts.grid_pick.contains(u);
                                    if line_at(ui, if on { Mark::Check } else { Mark::Box }, title, None, Some(&format!("{mine} \u{2192} {theirs}")), true, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        toggle_grid = Some(*u);
                                    }
                                }
                            });
                        }
                    }
                    Stage::Importing(run) => {
                        let done = run.done.load(std::sync::atomic::Ordering::Relaxed);
                        ui.label(RichText::new(run.phase.lock().map(|p| p.clone()).unwrap_or_default()).size(12.0).color(theme::TEXT_2));
                        ui.add(egui::ProgressBar::new(if run.total > 0 { done as f32 / run.total as f32 } else { 0.0 }).text(format!("{done} of {} songs", run.total)));
                    }
                    Stage::Done(msg) | Stage::Failed(msg) => {
                        ui.label(RichText::new(msg.as_str()).size(12.0).color(theme::TEXT_2));
                    }
                    Stage::Idle => {
                        ui.label(RichText::new("0 tracks \u{00B7} nothing has been written yet").size(12.0).color(theme::GREY));
                    }
                }
            });
        });
        if review {
            self.mixxx_opts.grids = crate::mixxx_import::GridChoice::Ask;
        }
        if let Some(u) = toggle_grid {
            if !self.mixxx_opts.grid_pick.remove(&u) {
                self.mixxx_opts.grid_pick.insert(u);
            }
        }
        if cancel {
            // back to the defaults: no file chosen, no check; an import already writing finishes first
            if !matches!(self.stage, Stage::Importing(_)) {
                self.stage = Stage::Idle;
            }
            self.import_from = Src::Usb;
            self.traktor_file = None;
            self.mixxx_file = None;
            self.other_file = None;
            self.mixxx_opts = Default::default();
            self.import_note = None;
            self.keep = Default::default();
        } else if confirm {
            // the backup comes first inside the write (an import whose backup failed writes nothing)
            if let (Ok(lib), Stage::Report { .. }) = (&self.library, &self.stage) {
                if let Stage::Report { scan, map, source, .. } = std::mem::replace(&mut self.stage, Stage::Idle) {
                    self.stage = Stage::Importing(crate::mixxx_import::start_traktor(lib.handle.clone(), lib.dir.clone(), source, scan.dry.tracks, map, self.keep, crate::mixxx_import::Opts { source_name: "Traktor".to_string(), ..self.mixxx_opts.clone() }));
                }
            } else if let (Ok(lib), Stage::ReportMixxx(_)) = (&self.library, &self.stage) {
                if let Stage::ReportMixxx(r) = std::mem::replace(&mut self.stage, Stage::Idle) {
                    let r = *r;
                    self.stage = Stage::Importing(crate::mixxx_import::start_import(lib.handle.clone(), lib.dir.clone(), r.source, r.data, self.keep, crate::mixxx_import::Opts { source_name: if self.import_from == Src::Other { "the file".to_string() } else { source_name.clone() }, ..self.mixxx_opts.clone() }));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// IMP-020: picking another source starts from the default choices: nothing extra, copy not in place, every list on, fill the gaps only, keep both cue sets, keep my grids.
    #[test]
    fn imp_020_picking_a_source_starts_from_the_default_choices() {
        let o = crate::mixxx_import::Opts::default();
        assert!(!o.play_counts && !o.in_place && !o.fields_theirs);
        assert!(o.lists_off.is_empty() && o.grid_pick.is_empty());
        assert_eq!(o.cues, crate::mixxx_import::CueChoice::KeepBoth);
        assert_eq!(o.grids, crate::mixxx_import::GridChoice::KeepMine);
    }

    /// IMP-020: the pick action itself: changed choices are reset when another source is picked, and kept on a second click of the same one.
    #[test]
    fn imp_020_picking_another_source_resets_changed_choices() {
        use super::{pick_source, Src};
        let mut opts = crate::mixxx_import::Opts::default();
        let mut cur = Src::Serato;
        opts.play_counts = true;
        opts.in_place = true;
        opts.fields_theirs = true;
        opts.lists_off.insert("Warm-up".to_string());
        opts.cues = crate::mixxx_import::CueChoice::UseTheirs;
        assert!(pick_source(&mut cur, &mut opts, Src::Serato), "a second click on the same source");
        assert!(opts.play_counts && opts.in_place && opts.lists_off.len() == 1, "kept");
        assert!(!pick_source(&mut cur, &mut opts, Src::Rekordbox));
        assert_eq!(cur, Src::Rekordbox);
        assert!(!opts.play_counts && !opts.in_place && !opts.fields_theirs && opts.lists_off.is_empty());
        assert_eq!(opts.cues, crate::mixxx_import::CueChoice::KeepBoth);
    }

    #[test]
    fn imp_024_027_everything_and_list_ticks() {
        let all: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        let mut off = std::collections::HashSet::new();
        super::click_list(&mut off, &all, None); // untick Everything: every list off
        assert_eq!(off.len(), 3);
        super::click_list(&mut off, &all, None); // tick it again: every list on
        assert!(off.is_empty());
        super::click_list(&mut off, &all, Some("B")); // a list click while Everything is ticked: only that list stays
        assert!(!off.contains("B") && off.contains("A") && off.contains("C"));
        super::click_list(&mut off, &all, Some("A")); // further clicks toggle each row
        assert!(!off.contains("A"));
        super::click_list(&mut off, &all, Some("B"));
        assert!(off.contains("B"));
    }

    use super::*;

    #[test]
    fn the_page_lists_the_seven_sources_in_order_and_all_of_them_work() {
        let names: Vec<&str> = SOURCES.iter().map(|s| s.0).collect();
        assert_eq!(names, ["rekordbox / Pioneer CDJ USB", "rekordbox on this computer", "Serato", "Traktor", "VirtualDJ", "Mixxx", "Something else\u{2026}"]);
        // every source of the board works: a stick, rekordbox, Serato, Traktor, VirtualDJ, Mixxx and a file
        assert_eq!(SOURCES.iter().filter(|s| s.2).count(), 7);
        // the rail: the board's eight items in order, only Library, Import, Gigs, Export and Prefs work
        assert_eq!(RAIL.iter().map(|r| r.2).collect::<Vec<_>>(), ["Home", "Library", "Import", "Get music", "Organise", "Gigs", "Export", "Prefs"]);
        assert_eq!(RAIL.iter().filter(|r| r.0.is_some()).map(|r| r.2).collect::<Vec<_>>(), ["Home", "Library", "Import", "Gigs", "Export", "Prefs"]);
    }

    #[test]
    fn the_check_counts_the_songs_the_library_already_has_and_writes_nothing() {
        use std::sync::atomic::AtomicU64;
        use std::sync::Mutex;
        let dir = std::env::temp_dir().join(format!("crate-import-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        let handle = lib.handle.clone();
        let known = |q: &str| handle.find_by_path(q).ok().flatten().is_some();
        let progress = AtomicU64::new(0);
        // an empty library: nothing is known yet
        let before = crate::import::scan_file_with(&nml, &PathMap::new(), &progress, Some(&known), None).unwrap();
        assert_eq!((before.dry.tracks, before.dry.already), (267, 0));
        assert_eq!(handle.status().unwrap().records, 0, "the check wrote nothing");
        // after the import every song is known
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        let after = crate::import::scan_file_with(&nml, &PathMap::new(), &progress, Some(&known), None).unwrap();
        assert_eq!(after.dry.already, after.dry.tracks, "all {} songs are already in Crate", after.dry.tracks);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
