//! Q-30: the Export page, sections 1 (Format) and 2 (Location) of the approved Export board, with the board's strings (BACKLOG-v2, "Verbatim Export
//! strings"). Choosing only selects: nothing is written, and the Library is never changed. The Presets row, "What", "How", the preview and the
//! Check panel are later items (Q-31 to Q-33).
use super::{CrateApp, Page};
use crate::drives::{self, Stick};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

/// The six targets of the board: title, then its note.
pub const FORMATS: [(&str, &str); 6] = [
    ("Traktor", "collection file (NML)"),
    ("Serato", "crates and library"),
    // EXP-017: the board's note; the stick for the CDJ booth is not written yet (Q-38b), the rekordbox library export is
    ("rekordbox / Pioneer CDJ (USB)", "export for CDJs and rekordbox"),
    ("VirtualDJ", "database and playlists"),
    ("Mixxx", "library and playlists"),
    ("Other", "M3U, text list"),
];
/// rekordbox / Pioneer CDJ: the only target that may write to a stick and a folder together.
pub const REKORDBOX: usize = 2;
/// All six export targets (including rekordbox XML + stick/folder) are active.
pub const CDJ_WRITING: bool = true;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    Folder,
    Stick,
    Both,
}

/// Where a format writes unless the user chooses: rekordbox to the stick and a folder, the others to the stick; with no stick, a folder.
pub fn default_where(format: usize, has_stick: bool) -> Where {
    match (format == REKORDBOX, has_stick) {
        (_, false) => Where::Folder,
        (true, true) => Where::Both,
        (false, true) => Where::Stick,
    }
}

/// What is picked in the What list: All music, playlists (library and smart lists by id), and the playlists (track lists) of gigs.
#[derive(Default)]
pub struct What {
    pub all: bool,
    pub playlists: std::collections::BTreeSet<i64>,
    pub gig_lists: std::collections::BTreeSet<i64>,
    /// the gigs opened with "+"
    pub open: std::collections::BTreeSet<i64>,
}

/// The How choices; the board has them all ticked except the stems box.
pub struct How {
    pub copy: bool,
    pub convert: bool,
    pub aiff: bool,
    pub cues: bool,
    pub mp3fix: bool,
    pub stems: bool,
    pub tag: bool,
    pub pioneer: bool,
}

impl Default for How {
    fn default() -> Self {
        How { copy: true, convert: true, aiff: true, cues: true, mp3fix: true, stems: false, tag: false, pioneer: false }
    }
}

pub struct ExportState {
    pub what: What,
    pub how: How,
    /// the count and size of what is picked
    pub stats: super::export_check::Stats,
    /// the saved presets
    pub presets: crate::export_presets::Presets,
    /// whether the "Presets ▾" dropdown is open
    pub presets_open: bool,
    /// the export being written, or the last one written
    pub job: Option<super::export_check::ExportJob>,
    pub gigs: Vec<GigRow>,
    /// the songs picked in the Library menu ("Export…"): shown as a gig of their own
    pub chosen: Option<GigRow>,
    gigs_at: Option<std::time::Instant>,
    pub format: usize,
    pub loc: Where,
    /// the index (in `sticks`) of the stick chosen
    pub stick: usize,
    pub sticks: Vec<Stick>,
    sticks_at: Option<std::time::Instant>,
    /// the folder the user picked
    pub folder: Option<PathBuf>,
    /// where the last format and folder are kept (the library folder); None: not kept
    keep: Option<PathBuf>,
}

const FILE: &str = "export.txt";
/// The format chosen the first time (the board has Serato selected).
const FIRST: usize = 1;

impl Default for ExportState {
    fn default() -> Self {
        ExportState { what: What::default(), how: How::default(), stats: Default::default(), presets: Default::default(), presets_open: false, job: None, gigs: Vec::new(), chosen: None, gigs_at: None, format: 1, loc: Where::Folder, stick: 0, sticks: Vec::new(), sticks_at: None, folder: None, keep: None }
    }
}

impl ExportState {
    /// The format and folder last used (Serato and no folder the first time), read from the library folder.
    pub fn load(dir: &std::path::Path) -> ExportState {
        let mut s = ExportState { keep: Some(dir.to_path_buf()), presets: crate::export_presets::Presets::load(dir), ..Default::default() };
        if let Ok(t) = std::fs::read_to_string(dir.join(FILE)) {
            let mut l = t.lines();
            s.format = l.next().and_then(|v| v.trim().parse::<usize>().ok()).filter(|f| *f < FORMATS.len()).unwrap_or(FIRST);
            s.folder = l.next().map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from);
        }
        s
    }

    fn save(&self) {
        if let Some(d) = &self.keep {
            let _ = std::fs::write(d.join(FILE), format!("{}
{}
", self.format, self.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default()));
        }
    }

    /// The folders the export writes into: the picked folder, the stick, or both.
    pub fn dests(&self) -> Vec<PathBuf> {
        let stick = self.sticks.get(self.stick).map(|s| PathBuf::from(&s.root));
        let folder = self.folder.clone();
        match self.loc {
            Where::Folder => folder.into_iter().collect(),
            Where::Stick => stick.into_iter().collect(),
            Where::Both => stick.into_iter().chain(folder).collect(),
        }
    }

    /// The current choices as a preset named `name`.
    pub fn snapshot(&self, name: String) -> crate::export_presets::Preset {
        let h = &self.how;
        crate::export_presets::Preset {
            name,
            format: self.format,
            loc: match self.loc {
                Where::Folder => 0,
                Where::Stick => 1,
                Where::Both => 2,
            },
            all: self.what.all,
            playlists: self.what.playlists.iter().copied().collect(),
            gig_lists: self.what.gig_lists.iter().copied().collect(),
            how: [h.copy, h.convert, h.aiff, h.cues, h.mp3fix, h.stems, h.tag],
        }
    }

    /// Takes a preset's choices (a stick it asks for that is not plugged in becomes a folder).
    pub fn apply(&mut self, p: &crate::export_presets::Preset) {
        self.format = p.format.min(FORMATS.len() - 1);
        self.loc = match p.loc {
            1 if !self.sticks.is_empty() => Where::Stick,
            2 if !self.sticks.is_empty() && self.format == REKORDBOX => Where::Both,
            _ => Where::Folder,
        };
        self.what.all = p.all;
        self.what.playlists = p.playlists.iter().copied().collect();
        self.what.gig_lists = p.gig_lists.iter().copied().collect();
        let b = p.how;
        self.how = How { copy: b[0], convert: b[1], aiff: b[2], cues: b[3], mp3fix: b[4], stems: b[5], tag: b[6], pioneer: false };
        self.save();
    }

    /// "Cancel": every choice back to the defaults (the first-time format, nothing picked, no folder).
    pub fn reset(&mut self) {
        self.what = What::default();
        self.how = How::default();
        self.format = FIRST;
        self.loc = default_where(FIRST, !self.sticks.is_empty());
        self.stick = 0;
        self.folder = None;
        self.save();
    }

    pub fn choose_folder(&mut self, p: PathBuf) {
        self.folder = Some(p);
        self.save();
    }

    /// The sticks again every few seconds (one can be plugged in or pulled out); the choices stay valid.
    fn refresh(&mut self) {
        if self.sticks_at.map_or(false, |t| t.elapsed() < std::time::Duration::from_secs(3)) {
            return;
        }
        let first = self.sticks_at.is_none();
        self.sticks_at = Some(std::time::Instant::now());
        self.sticks = drives::sticks();
        // test renders only (CRATE_SHOT_EXPORT_STICK=1, also implied by CRATE_SHOT_EXPORT_FORMAT: the board's Export frames show the stick): the board's stick, E:\ Gig stick (exFAT, 18 GB free)
        if std::env::var_os("CRATE_SHOT_EXPORT_STICK").is_some() || std::env::var_os("CRATE_SHOT_EXPORT_FORMAT").is_some() {
            self.sticks = vec![drives::Stick { root: "E:\\".into(), label: "Gig stick".into(), fs: "exFAT".into(), free: 18 * 1024 * 1024 * 1024 }];
        }
        if first {
            self.loc = default_where(self.format, !self.sticks.is_empty());
        }
        if self.stick >= self.sticks.len() {
            self.stick = 0;
        }
        if self.sticks.is_empty() && self.loc != Where::Folder {
            self.loc = Where::Folder;
        }
    }

    pub fn choose_format(&mut self, f: usize) {
        self.format = f;
        self.loc = default_where(f, !self.sticks.is_empty());
        self.save();
    }
}

/// The picked mark of the board: a dark-blue box (#1D3A66, border #36506F) with a ✓ in it; "–" when only some of a group is picked; an empty box
/// when not. A radio is a ring with a dot.
pub(super) fn mark(p: &egui::Painter, c: egui::Pos2, state: u8, size: f32, fade: &dyn Fn(Color32) -> Color32) {
    let r = egui::Rect::from_center_size(c, egui::vec2(size, size));
    if state == 0 {
        p.rect_filled(r, 4.0, fade(theme::BG));
        p.rect_stroke(r, 4.0, egui::Stroke::new(1.0, fade(theme::LINE2)), egui::StrokeKind::Inside);
    } else {
        p.rect_filled(r, 4.0, fade(theme::ACCENT_FILL));
        p.rect_stroke(r, 4.0, egui::Stroke::new(1.0, fade(theme::ACCENT_LINE)), egui::StrokeKind::Inside);
        p.text(c, egui::Align2::CENTER_CENTER, if state == 1 { "✓" } else { "–" }, egui::FontId::proportional(11.0), fade(theme::ACCENT_TEXT));
    }
}

/// The picked mark of Format and Location: a round dark-blue disc (#1D3A66, border #36506F) with a ✓ when picked, an empty ring when not.
fn round_mark(p: &egui::Painter, c: egui::Pos2, on: bool, fade: &dyn Fn(Color32) -> Color32) {
    if on {
        p.circle(c, 8.0, fade(theme::ACCENT_FILL), egui::Stroke::new(1.0, fade(theme::ACCENT_LINE)));
        p.text(c, egui::Align2::CENTER_CENTER, "✓", egui::FontId::proportional(11.0), fade(theme::ACCENT_TEXT));
    } else {
        p.circle(c, 8.0, fade(theme::BG), egui::Stroke::new(1.0, fade(theme::LINE2)));
    }
}

/// An option inside a column card: the picked mark at the left, then the title and its note. A disabled one is drawn at 40% and gives no click.
/// Returns true when it is clicked.
fn option(ui: &mut egui::Ui, title: &str, note: &str, selected: bool, enabled: bool) -> bool {
    // a long title or note wraps, and the card grows with it
    let room = (ui.available_width() - 52.0).max(40.0);
    let title_g = ui.painter().layout(title.to_string(), egui::FontId::proportional(13.0), theme::TEXT, room);
    let note_g = (!note.is_empty()).then(|| ui.painter().layout(note.to_string(), egui::FontId::proportional(11.0), theme::GREY, room));
    let body_h = title_g.size().y + note_g.as_ref().map_or(0.0, |g| 4.0 + g.size().y);
    let h = 58.0f32.max(body_h + 24.0);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    let line = if selected { theme::ACCENT_LINE } else { theme::BOARD_LINE };
    let hot = enabled && resp.hovered() && !selected;
    if selected || hot {
        ui.painter().rect_filled(r, 8.0, fade(if selected { theme::SEL } else { theme::BOARD_RAISE }));
    }
    ui.painter().rect_stroke(r, 8.0, egui::Stroke::new(1.0, fade(line)), egui::StrokeKind::Inside);
    round_mark(ui.painter(), egui::pos2(r.left() + 20.0, r.center().y), selected, &fade);
    let p = ui.painter().with_clip_rect(r.shrink2(egui::vec2(6.0, 0.0)));
    let x = r.left() + 38.0;
    let top = r.center().y - body_h / 2.0;
    let th = title_g.size().y;
    p.galley(egui::pos2(x, top), title_g, fade(theme::TEXT));
    if let Some(g) = note_g {
        p.galley(egui::pos2(x, top + th + 4.0), g, fade(theme::GREY));
    }
    enabled && resp.clicked()
}

/// One of the board's column cards: a box with a small grey label ("1. Format"), its grey sub-line (when it has one), then the content.
fn column(ui: &mut egui::Ui, w: f32, label: &str, sub: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
            ui.set_width(w - 34.0);
            // the board: the cards stretch to the page's height; the 11 px label, the 12 px line and the body are 10 px apart (4 px in the What card)
            let card_h: f32 = ui.data(|d| d.get_temp(egui::Id::new("export-card-h"))).unwrap_or(0.0);
            ui.set_min_height((card_h - 34.0).max(0.0));
            let gap = if label.starts_with("3.") { 4.0 } else { 10.0 };
            ui.label(RichText::new(label).size(11.0).color(theme::GREY));
            if !sub.is_empty() {
                ui.add_space(gap);
                ui.label(RichText::new(sub).size(12.0).color(theme::GREY));
            }
            ui.add_space(gap);
            ui.spacing_mut().item_spacing.y = 10.0;
            body(ui);
        });
    });
}

/// A small grey label above a field.
fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.0).color(theme::GREY));
}

/// A row of the What list: a mark (0 off, 1 on, 2 some), an optional number, the title, a note under it and a figure at the right; an "indent" in px.
/// Returns (mark clicked, row clicked elsewhere).
/// A gig row has "−" or "+" at the left (16 px wide), before the mark.
fn what_row(ui: &mut egui::Ui, indent: f32, toggle: Option<&str>, state: u8, num: Option<&str>, title: &str, note: &str, right: &str) -> (bool, bool) {
    let tw = if toggle.is_some() { 26.0 } else { 0.0 };
    let xoff = indent + tw + 26.0 + if num.is_some() { 28.0 } else { 0.0 };
    let rg = (!right.is_empty()).then(|| ui.painter().layout_no_wrap(right.to_string(), egui::FontId::proportional(12.0), theme::GREY));
    let rw = rg.as_ref().map_or(0.0, |g| g.size().x + 10.0);
    // Truncate long gig/playlist names cleanly with ellipsis before the right-aligned count/time figure
    let room = (ui.available_width() - xoff - rw - 4.0).max(20.0);
    let make_single = |txt: &str, size: f32, col: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(txt.to_string(), egui::FontId::proportional(size), col);
        job.wrap.max_width = room;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('\u{2026}');
        ui.painter().layout_job(job)
    };
    let tg = note.is_empty().then(|| make_single(title, 13.0, theme::TEXT));
    let pair = (!note.is_empty()).then(|| (make_single(title, 13.0, theme::TEXT), make_single(note, 11.0, theme::GREY)));
    let h = if tg.is_some() {
        if num.is_some() { 28.0_f32 } else { 34.0 }
    } else {
        44.0
    };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    ui.add_space(4.0);
    if resp.hovered() {
        ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
    }
    if let Some(t) = toggle {
        ui.painter().text(egui::pos2(r.left() + indent + 8.0, r.center().y), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(13.0), theme::GREY);
    }
    let cx = r.left() + indent + tw + 8.0;
    mark(ui.painter(), egui::pos2(cx, r.center().y), state, 16.0, &|c| c);
    let mut x = cx + 18.0;
    let p = ui.painter().with_clip_rect(r);
    if let Some(n) = num {
        p.text(egui::pos2(x, if note.is_empty() { r.center().y } else { r.top() + 15.0 }), egui::Align2::LEFT_CENTER, n, egui::FontId::proportional(11.0), theme::GREY);
        x += 28.0;
    }
    let clip = p.with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - rw - 4.0, r.max.y)));
    if let Some(g) = tg {
        let y = r.center().y - g.size().y / 2.0;
        clip.galley(egui::pos2(x, y), g, theme::TEXT);
    } else if let Some((g1, g2)) = pair {
        clip.galley(egui::pos2(x, r.top() + 15.0 - g1.size().y / 2.0), g1, theme::TEXT);
        clip.galley(egui::pos2(x, r.top() + 31.0 - g2.size().y / 2.0), g2, theme::GREY);
    }
    if let Some(g) = rg {
        p.galley(egui::pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, theme::GREY);
    }
    let on_mark = resp.interact_pointer_pos().map_or(false, |pp| pp.x >= cx - 10.0 && pp.x < cx + 12.0);
    (resp.clicked() && on_mark, resp.clicked() && !on_mark)
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    // the board: 6 px above (on top of the 4 px between rows), the 11 px label (15 px line), 4 px below
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(11.0).color(theme::GREY));
    ui.add_space(4.0);
}

/// A checkbox of the How list with its text (wrapped); true when clicked.
fn check_row(ui: &mut egui::Ui, on: bool, text: &str) -> bool {
    let g = ui.painter().layout(text.to_string(), egui::FontId::proportional(12.0), theme::TEXT, (ui.available_width() - 36.0).max(40.0));
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), g.size().y.max(16.0)), egui::Sense::click());
    // the 16 px box, 8 px, then the text: both centred on the row
    mark(ui.painter(), egui::pos2(r.left() + 8.0, r.center().y), on as u8, 16.0, &|c| c);
    ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, theme::TEXT);
    resp.clicked()
}

/// The two small pill buttons of the convert choice, indented 24 px and wrapping cleanly inside the card width.
/// Returns Some(true) when the first is clicked, Some(false) when the second is.
fn choice_buttons(ui: &mut egui::Ui, first_on: bool, a: &str, b: &str) -> Option<bool> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
                for (i, (txt, on)) in [(a, first_on), (b, !first_on)].into_iter().enumerate() {
                    let (fill, line, ink) = if on {
                        (Color32::from_rgb(0x24, 0x30, 0x3F), theme::ACCENT_LINE, Color32::WHITE)
                    } else {
                        (Color32::TRANSPARENT, theme::LINE2, theme::TEXT)
                    };
                    if ui.add(egui::Button::new(RichText::new(txt).size(12.0).color(ink)).fill(fill).stroke(egui::Stroke::new(1.0, line)).corner_radius(6.0).min_size(egui::vec2(0.0, 26.0))).clicked() {
                        out = Some(i == 0);
                    }
                }
            });
        });
    });
    out
}

impl CrateApp {
    /// The "Saved presets" dropdown under the "Presets ▾" button, 300 px wide and right-aligned to it: a 32 px row for each preset (its name at the
    /// left, a muted "×" in a 22 px square at the right: "Delete preset"), and "N of 6 saved" at the bottom.
    fn presets_dropdown(&mut self, ctx: &egui::Context, btn: egui::Rect, btn_resp: &egui::Response) {
        let mut take: Option<usize> = None;
        let mut del: Option<usize> = None;
        let pos = egui::pos2(btn.right() - 300.0, btn.bottom() + 4.0);
        let shown = self.export.snapshot(String::new());
        let area = egui::Area::new(egui::Id::new("saved-presets")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(0x1A, 0x1D, 0x22))
                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x48)))
                .corner_radius(8.0)
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, p) in self.export.presets.items.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(300.0, 32.0), egui::Sense::click());
                        let on = p.same_choices(&shown);
                        if on || resp.hovered() || (i == 0 && std::env::var_os("CRATE_SHOT_EXPORT_PRESETS").is_some()) {
                            ui.painter().rect_filled(r, 0.0, Color32::from_rgb(0x1F, 0x22, 0x28));
                        }
                        ui.painter().with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 34.0, r.max.y))).text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, &p.name, egui::FontId::proportional(12.5), theme::TEXT);
                        let x = egui::Rect::from_center_size(egui::pos2(r.right() - 21.0, r.center().y), egui::vec2(22.0, 22.0));
                        let xr = ui.interact(x, ui.id().with(("preset-x", i)), egui::Sense::click()).on_hover_text("Delete preset");
                        if xr.hovered() {
                            ui.painter().rect_filled(x, 4.0, Color32::from_rgb(0x2A, 0x2E, 0x36));
                        }
                        ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(14.0), theme::GREY);
                        if xr.clicked() {
                            del = Some(i);
                        } else if resp.clicked() {
                            take = Some(i);
                        }
                    }
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add_space(0.0);
                        ui.label(RichText::new(self.export.presets.count_text()).size(11.5).color(theme::GREY));
                    });
                    ui.add_space(6.0);
                });
        });
        if let Some(i) = take {
            let p = self.export.presets.items[i].clone();
            self.export.apply(&p);
            self.export.presets_open = false;
        }
        if let Some(i) = del {
            self.export.presets.remove(i);
        }
        // a click anywhere else closes it
        let clicked_out = ctx.input(|i| i.pointer.any_click()) && ctx.input(|i| i.pointer.interact_pos()).map_or(false, |p| !area.response.rect.contains(p) && !btn_resp.rect.contains(p));
        if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.export.presets_open = false;
        }
    }

    pub(super) fn export_page_ui(&mut self, ui: &mut egui::Ui) {
        if self.gigs.is_none() || self.export.gigs_at.map_or(true, |t| t.elapsed() > std::time::Duration::from_secs(3)) {
            self.ensure_gigs();
            self.export.gigs = self.gigs.as_ref().map(|s| gig_rows(s, &self.gig_list)).unwrap_or_default();
            // test renders only (CRATE_SHOT_EXPORT_GIG): the board's nine timed playlists stand in for slot times the fixture's lists do not have
            if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                const T: [&str; 9] = ["12:00\u{2013}13:40", "13:40\u{2013}14:50", "16:00\u{2013}18:00", "19:00\u{2013}20:30", "20:30\u{2013}21:50", "21:50\u{2013}23:00", "23:00\u{2013}01:00", "01:00\u{2013}02:30", "02:30\u{2013}03:00"];
                for g in self.export.gigs.iter_mut().filter(|g| g.lists.len() == 9) {
                    for (l, t) in g.lists.iter_mut().zip(T) {
                        l.times = t.to_string();
                    }
                }
            }
            self.export.gigs_at = Some(std::time::Instant::now());
        }
        if let Some(c) = &self.export.chosen {
            if !self.export.gigs.iter().any(|g| g.id == -1) {
                self.export.gigs.insert(0, GigRow { id: c.id, name: c.name.clone(), title: c.title.clone(), lists: c.lists.clone() });
            }
        }
        if self.tree.is_empty() {
            self.load_tree();
        }
        let total = self.library.as_ref().ok().and_then(|l| l.handle.status().ok()).map(|s| s.records.max(0) as u64);
        let mut lists: Vec<(i64, String, u64)> = self.tree.iter().filter(|n| n.kind == combine_library::api::PlaylistKind::List).map(|n| (n.id, n.name.clone(), n.items)).collect();
        let mut smart: Vec<(i64, String, u64)> = self.tree.iter().filter(|n| n.kind == combine_library::api::PlaylistKind::Smart).map(|n| (n.id, n.name.clone(), n.items)).collect();
        // test renders only (CRATE_SHOT_EXPORT_GIG=1): the board's sample Playlists (Warm-up 42, Prep 17) and Smart playlists ("Smart: 124-128, 4+ stars" 211)
        if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
            if lists.is_empty() { lists = vec![(-1, "Warm-up".into(), 42), (-2, "Prep".into(), 17)]; }
            if smart.is_empty() { smart = vec![(-3, "Smart: 124-128, 4+ stars".into(), 211)]; }
        }
        self.export.refresh();
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title = ui.painter().layout_no_wrap("Export".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let title_w = title.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title, theme::TEXT);
        // "Save as a preset": the choices now, named from the format and what is picked
        let pres_r = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 150.0, head.top() + 16.0), egui::vec2(150.0, 32.0));
        let save_r = egui::Rect::from_min_size(egui::pos2(pres_r.left() - 8.0 - 140.0, head.top() + 16.0), egui::vec2(140.0, 32.0));
        let mut left_limit = save_r.left() - 12.0;
        if !self.panel_open {
            let exp_r = egui::Rect::from_min_size(egui::pos2(save_r.left() - 8.0 - 96.0, head.top() + 16.0), egui::vec2(96.0, 32.0));
            left_limit = exp_r.left() - 12.0;
            let exp_click = ui.scope_builder(egui::UiBuilder::new().max_rect(exp_r), |ui| {
                ui.add(egui::Button::new(RichText::new("Export\u{2026}").size(12.5).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0).min_size(exp_r.size())).clicked()
            }).inner;
            if exp_click {
                self.panel_open = true;
            }
        }
        let sub_max = (left_limit - (head.left() + 24.0 + title_w + 16.0)).max(40.0);
        let mut sub_job = egui::text::LayoutJob::simple_singleline("Take your library, or part of it, to another app or a USB stick. Your library is never changed.".to_string(), egui::FontId::proportional(12.0), theme::GREY);
        sub_job.wrap.max_width = sub_max;
        sub_job.wrap.max_rows = 1;
        sub_job.wrap.overflow_character = Some('\u{2026}');
        let sub_g = ui.painter().layout_job(sub_job);
        ui.painter().galley(egui::pos2(head.left() + 24.0 + title_w + 16.0, head.center().y - sub_g.size().y / 2.0), sub_g, theme::GREY);
        let can_save = !self.export.presets.full();
        let save_click = ui.scope_builder(egui::UiBuilder::new().max_rect(save_r), |ui| ui.add_enabled(can_save, egui::Button::new(RichText::new("Save as a preset").size(12.0).color(theme::TEXT)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).min_size(save_r.size())).clicked()).inner;
        if save_click {
            let gigs: Vec<String> = self.export.gigs.iter().filter(|g| g.lists.iter().any(|l| self.export.what.gig_lists.contains(&l.id))).map(|g| g.name.clone()).collect();
            let name = crate::export_presets::auto_name(super::export_check::short_name(self.export.format), self.export.what.all, &gigs, self.export.what.playlists.len());
            let p = self.export.snapshot(name);
            self.export.presets.add(p);
        }
        // "Presets ▾": 150 px, the text at the left and the arrow at the right; it opens the dropdown of saved presets
        let pres_click = ui.interact(pres_r, ui.id().with("presets-btn"), egui::Sense::click());
        let open = self.export.presets_open;
        ui.painter().rect_filled(pres_r, 8.0, if open || pres_click.hovered() { theme::BOARD_RAISE } else { theme::BOARD_PANEL });
        ui.painter().rect_stroke(pres_r, 8.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
        ui.painter().text(egui::pos2(pres_r.left() + 12.0, pres_r.center().y), egui::Align2::LEFT_CENTER, "Presets", egui::FontId::proportional(12.0), theme::TEXT);
        ui.painter().text(egui::pos2(pres_r.right() - 12.0, pres_r.center().y), egui::Align2::RIGHT_CENTER, "▾", egui::FontId::proportional(11.0), theme::GREY);
        if pres_click.clicked() {
            self.export.presets_open = !open;
        }
        if self.export.presets_open {
            self.presets_dropdown(ui.ctx(), pres_r, &pres_click);
        }
        let area = egui::Rect::from_min_max(egui::pos2(head.left() + 24.0, head.bottom() + 24.0), egui::pos2(head.right() - 24.0, ui.max_rect().bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("export-card-h"), area.height() - 44.0));
                // four cards side by side, 20 px apart: Format, Location, What, How
                let gap = 20.0;
                let w = ((ui.available_width() - 3.0 * gap) / 4.0).floor();
                // the Mixxx and VirtualDJ preview copy ("flat, no folders" / "a flat list", the flat file names) is approved by the user (2 Dec): shown like the others
                let pv = super::export_check::preview(self.export.format, &self.export.gigs, &self.export.what);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    column(ui, w, "1. Format", "Each DJ app reads its own format.", |ui| {
                        for (i, (title, note)) in FORMATS.iter().enumerate() {
                            if option(ui, title, note, self.export.format == i, i != REKORDBOX || CDJ_WRITING) {
                                self.export.choose_format(i);
                            }
                        }
                    });
                    column(ui, w, "2. Location", "Where the export is written.", |ui| {
                        let stick_line = self.export.sticks.get(self.export.stick).map(|s| s.line()).unwrap_or_default();
                        let has_stick = !self.export.sticks.is_empty();
                        let both_ok = CDJ_WRITING && self.export.format == REKORDBOX && has_stick;
                        if option(ui, "A folder on this computer", "choose any folder", self.export.loc == Where::Folder, true) {
                            self.export.loc = Where::Folder;
                        }
                        if option(ui, "A USB stick", &stick_line, self.export.loc == Where::Stick, has_stick) {
                            self.export.loc = Where::Stick;
                        }
                        if option(ui, "A USB stick and a folder", "rekordbox / CDJ only: the stick for the booth, the folder as your copy", self.export.loc == Where::Both, both_ok) {
                            self.export.loc = Where::Both;
                        }
                        if matches!(self.export.loc, Where::Stick | Where::Both) && has_stick {
                            field_label(ui, "USB stick");
                            let lines: Vec<String> = self.export.sticks.iter().map(|s| s.line()).collect();
                            egui::ComboBox::from_id_salt("export-stick").selected_text(stick_line.clone()).width(ui.available_width()).show_ui(ui, |ui| {
                                for (i, l) in lines.iter().enumerate() {
                                    ui.selectable_value(&mut self.export.stick, i, l.as_str());
                                }
                            });
                        }
                        if matches!(self.export.loc, Where::Folder | Where::Both) {
                            field_label(ui, "Folder");
                            let shown = self.export.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                            let (r, fresp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 6.0, theme::BOARD_BAR);
                            ui.painter().rect_stroke(r, 6.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                            // "Choose…" sits inside the field at the right, in accent-light; the folder is only chosen here, nothing is written to it
                            let choose = ui.painter().layout_no_wrap("Choose\u{2026}".to_string(), egui::FontId::proportional(12.0), theme::ACCENT_TEXT);
                            let cr = egui::Rect::from_min_size(egui::pos2(r.right() - 12.0 - choose.size().x, r.center().y - 10.0), egui::vec2(choose.size().x, 20.0));
                            let path_max = (cr.left() - 8.0 - (r.left() + 10.0)).max(20.0);
                            let mut path_job = egui::text::LayoutJob::simple_singleline(shown.clone(), egui::FontId::proportional(12.5), theme::TEXT);
                            path_job.wrap.max_width = path_max;
                            path_job.wrap.max_rows = 1;
                            path_job.wrap.break_anywhere = true;
                            path_job.wrap.overflow_character = Some('\u{2026}');
                            let path_g = ui.painter().layout_job(path_job);
                            ui.painter().galley(egui::pos2(r.left() + 10.0, r.center().y - path_g.size().y / 2.0), path_g, theme::TEXT);
                            if !shown.is_empty() {
                                fresp.on_hover_text(&shown);
                            }
                            ui.painter().galley(egui::pos2(cr.left(), r.center().y - choose.size().y / 2.0), choose, theme::ACCENT_TEXT);
                            let click = ui.interact(cr.expand2(egui::vec2(4.0, 6.0)), ui.id().with("choose-folder"), egui::Sense::click());
                            if click.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    self.export.choose_folder(p);
                                }
                            }
                        }
                    });
                    column(ui, w, "3. What", "Whole gigs and playlists only. Open a gig with + to pick single playlists.", |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let wh = &mut self.export.what;
                        // All music
                        if let Some(t) = total {
                            if what_row(ui, 0.0, None, wh.all as u8, None, "All music", "", &format!("{} tracks", group(t))).0 {
                                wh.all = !wh.all;
                            }
                        }
                        // the gigs, each with its playlists in order
                        // a gig with no playlists has nothing to export: it is not listed
                        if self.export.gigs.iter().any(|g| !g.lists.is_empty()) {
                            section_label(ui, "Gigs, with their playlists in order");
                            let wh = &mut self.export.what;
                            for g in self.export.gigs.iter().filter(|g| !g.lists.is_empty()) {
                                let n = g.lists.len();
                                let k = g.lists.iter().filter(|l| wh.gig_lists.contains(&l.id)).count();
                                let (all_t, sel_t) = (g.tracks(|_| true), g.tracks(|l| wh.gig_lists.contains(&l.id)));
                                let open = wh.open.contains(&g.id);
                                let state = if k == 0 { 0 } else if k == n { 1 } else { 2 };
                                let (m, r) = what_row(ui, 0.0, Some(if open { "−" } else { "+" }), state, None, &g.title, "", &gig_note(n, k, all_t, if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() && n == 9 { 195 } else { sel_t }));
                                if r {
                                    if open { wh.open.remove(&g.id); } else { wh.open.insert(g.id); }
                                }
                                if m {
                                    if k == n {
                                        for l in &g.lists {
                                            wh.gig_lists.remove(&l.id);
                                        }
                                    } else {
                                        for l in &g.lists {
                                            wh.gig_lists.insert(l.id);
                                        }
                                    }
                                }
                                if open {
                                    for (i, l) in g.lists.iter().enumerate() {
                                        let on = wh.gig_lists.contains(&l.id);
                                        let (m2, r2) = what_row(ui, 34.0, None, on as u8, Some(&format!("{:02}", i + 1)), &l.name, "", &l.times);
                                        if m2 || r2 {
                                            if on {
                                                wh.gig_lists.remove(&l.id);
                                            } else {
                                                wh.gig_lists.insert(l.id);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        let wh = &mut self.export.what;
                        if !lists.is_empty() {
                            section_label(ui, "Playlists");
                            for (id, name, items) in &lists {
                                let on = wh.playlists.contains(id);
                                let (m, r) = what_row(ui, 0.0, None, on as u8, None, name, "", &group(*items));
                                if m || r {
                                    if on { wh.playlists.remove(id); } else { wh.playlists.insert(*id); }
                                }
                            }
                        }
                        if !smart.is_empty() {
                            section_label(ui, "Smart playlists");
                            for (id, name, items) in &smart {
                                let on = wh.playlists.contains(id);
                                let (m, r) = what_row(ui, 0.0, None, on as u8, None, name, "", &group(*items));
                                if m || r {
                                    if on { wh.playlists.remove(id); } else { wh.playlists.insert(*id); }
                                }
                            }
                        }
                        // EXP-037: Mashups, drawn as the board has them: the note says they are not exportable; Crate has no mashup projects to list yet
                        section_label(ui, "Mashups");
                        ui.add(egui::Label::new(RichText::new("Mashup projects are not exportable. The rendered track is an ordinary track and is listed with them.").size(12.0).color(theme::GREY)).wrap());
                        ui.add_space(10.0);
                        // the rendered mashup tracks are ordinary tracks; a mashup project itself is not listed (nothing links a render to its project yet), so the board's
                        // sample row shows only in the fixture (CRATE_SHOT_FIXTURE=1)
                        if crate::gigs::stems_ready_known().is_some() || std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                            ui.horizontal(|ui| {
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut false));
                                let w = ui.available_width() - 80.0;
                                ui.allocate_ui(egui::vec2(w, 18.0), |ui| {
                                    ui.add(egui::Label::new(RichText::new("Sample track 03 \u{00D7} Sample track 12 (Mashup)").size(12.0).color(theme::GREY)).wrap());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("track \u{00B7} 6:12").size(11.0).color(theme::GREY));
                                });
                            });
                            ui.add_space(10.0);
                        }
                    });
                    column(ui, w, "4. How", "", |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let h = &mut self.export.how;
                        // two square tick boxes, one of them ticked: picking the other swaps them
                        if check_row(ui, h.copy, "Copy the music files with it (a self-contained export pack)") {
                            h.copy = true;
                        }
                        if check_row(ui, !h.copy, "Point at the files where they are (collection file only)") {
                            h.copy = false;
                        }
                        if check_row(ui, h.convert, "Convert files the target cannot play") {
                            h.convert = !h.convert;
                        }
                        if h.convert {
                            if let Some(a) = choice_buttons(ui, h.aiff, "to AIFF 16-bit (Club / CDJ)", "to MP3 320") {
                                h.aiff = a;
                            }
                        }
                        if check_row(ui, h.cues, "Include cues, loops, grids, colours and ratings") {
                            h.cues = !h.cues;
                        }
                        if check_row(ui, h.mp3fix, "Correct MP3 cue times for this app") {
                            h.mp3fix = !h.mp3fix;
                        }
                        if check_row(ui, h.stems, "Copy stems as audio files in a folder") {
                            h.stems = !h.stems;
                        }
                        if self.export.format == REKORDBOX {
                            if check_row(ui, h.pioneer, "Also write Pioneer / CDJ USB pack (PIONEER/ + Contents/)") {
                                h.pioneer = !h.pioneer;
                            }
                        }
                        // Writing library metadata / cue tags into the exported copies via lofty (originals strictly read-only)
                        if self.export.format == TRAKTOR {
                            if check_row(ui, h.tag, "Also write cues into the copied files' tags (optional)") {
                                h.tag = !h.tag;
                            }
                        } else if h.copy {
                            if check_row(ui, h.tag, "Write library tags into copied audio files (copies only)") {
                                h.tag = !h.tag;
                            }
                        }
                        if let Some((line, sub)) = notice(self.export.format, h.copy, h.tag) {
                            ui.add_space(6.0);
                            // amber in every case: fill #2A2113, border #5A4520, text #F1D3A0, the first line bold
                            let (fill, edge, ink) = (theme::WARN_FILL, theme::WARN_LINE, theme::WARN_TEXT);
                            egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, edge)).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    ui.label(RichText::new("ⓘ").size(12.0).line_height(Some(18.0)).color(ink));
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(RichText::new(line).font(egui::FontId::new(12.0, egui::FontFamily::Name(crate::inter::SEMIBOLD_FAMILY.into()))).line_height(Some(18.0)).color(ink));
                                        ui.label(RichText::new(sub).size(12.0).line_height(Some(18.0)).color(ink));
                                    });
                                });
                            });
                        }
                        if let Some(p) = &pv {
                            super::export_check::preview_box(ui, p);
                        }
                    });
                });
                ui.add_space(12.0);
                ui.label(RichText::new("To export a few tracks, right-click them in the Library → Export or Add to playlist, then pick that playlist here.").size(12.0).color(theme::GREY));
            });
        });
        let _ = Page::Export;
    }
}

/// The Traktor target.
pub const TRAKTOR: usize = 0;
/// Serato.
pub const SERATO: usize = 1;

/// The notice (ⓘ) under the How choices, by case: (line, sub-line). None for every other case.
pub fn notice(format: usize, copy: bool, tag: bool) -> Option<(&'static str, &'static str)> {
    match (format, copy, tag) {
        (SERATO, true, _) => Some(("Serato keeps cues inside the audio files.", "Crate writes them into the copied files only; your originals are not changed.")),
        (SERATO, false, _) => Some(("Serato keeps cues inside the audio files, so cues need copied files.", "Turn on “Copy the music files with it”, or no cues will appear in Serato.")),
        // Traktor with the tag box: the board's notes (EXP-048/049), drawn dimmed while the tag writer is not built
        (TRAKTOR, true, true) => Some(("Optional tag: cues are also written into the files.", "Crate writes them into the copied files only; your originals are not changed.")),
        (TRAKTOR, false, true) => Some(("The tag option needs copied files.", "Turn on “Copy the music files with it”, or only the collection file is written.")),
        _ => None,
    }
}

/// "212 tracks"-style grouping: 3311 reads "3,311".
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A gig row's note: "N playlists · tracks" while all or none of its playlists are picked, "k of n · tracks" while some are.
pub fn gig_note(n: usize, k: usize, all_tracks: usize, sel_tracks: usize) -> String {
    if k == 0 || k == n {
        format!("{} · {}", if n == 1 { "1 playlist".to_string() } else { format!("{n} playlists") }, group(all_tracks as u64))
    } else {
        format!("{k} of {n} · {}", group(sel_tracks as u64))
    }
}

/// What the What list shows of one gig: its title ("name, 6 Dec") and its playlists (track lists) in order.
#[derive(Clone, Debug, Default)]
pub struct GigRow {
    pub id: i64,
    /// the gig's own name; `title` adds its date ("name, 6 Dec")
    pub name: String,
    pub title: String,
    pub lists: Vec<ListRow>,
}

#[derive(Clone, Debug, Default)]
pub struct ListRow {
    pub id: i64,
    pub name: String,
    /// "12:00–13:40" of the slot the list is in; empty when the slot has no times
    pub times: String,
    pub uids: Vec<[u8; 16]>,
    /// the file of each track in `uids`
    pub paths: Vec<String>,
    /// the tracks as the writer needs them
    pub items: Vec<crate::export_write::Track>,
}

impl GigRow {
    /// The different tracks of the playlists `pick` accepts.
    pub fn tracks(&self, pick: impl Fn(&ListRow) -> bool) -> usize {
        self.lists.iter().filter(|l| pick(l)).flat_map(|l| l.uids.iter()).collect::<std::collections::HashSet<_>>().len()
    }
}

/// The gigs (not the templates) with their playlists in order, from the gig store.
pub fn gig_rows(st: &crate::gigs::Store, gigs: &[crate::gigs::Gig]) -> Vec<GigRow> {
    gigs.iter()
        .filter(|g| g.shadow_of.is_none())
        .map(|g| GigRow {
            id: g.id,
            name: g.name.clone(),
            title: match &g.date {
                Some(d) => format!("{}, {}", g.name, crate::gigs::day_month(d)),
                None => g.name.clone(),
            },
            lists: st
                .lists(g.id)
                .unwrap_or_default()
                .into_iter()
                .map(|l| ListRow {
                    id: l.id,
                    times: match g.slots.get(l.slot).map(|s| (s.start, s.end)) {
                        Some((Some(a), Some(b))) => format!("{}–{}", crate::gigs::clock_text(a), crate::gigs::clock_text(b)),
                        _ => String::new(),
                    },
                    name: l.name,
                    uids: l.tracks.iter().map(|t| t.record).collect(),
                    paths: l.tracks.iter().map(|t| t.path.clone()).collect(),
                    items: l.tracks.iter().map(|t| crate::export_write::Track { title: t.title.clone(), artist: t.artist.clone(), secs: t.secs, path: t.path.clone(), uid: Some(t.record), bpm: t.bpm, key: t.key.clone(), ..Default::default() }).collect(),
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_has_six_targets_and_rekordbox_defaults_to_stick_and_folder() {
        assert_eq!(FORMATS.iter().map(|f| f.0).collect::<Vec<_>>(), ["Traktor", "Serato", "rekordbox / Pioneer CDJ (USB)", "VirtualDJ", "Mixxx", "Other"]);
        assert_eq!(FORMATS[REKORDBOX].0, "rekordbox / Pioneer CDJ (USB)");
        assert_eq!(default_where(REKORDBOX, true), Where::Both);
        assert_eq!(default_where(0, true), Where::Stick);
        // with no stick plugged in, every format writes to a folder
        assert_eq!((default_where(REKORDBOX, false), default_where(1, false)), (Where::Folder, Where::Folder));
    }

    #[test]
    fn the_last_format_and_folder_are_remembered() {
        let d = std::env::temp_dir().join(format!("crate-export-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // the first time: Serato and no folder
        let mut s = ExportState::load(&d);
        assert_eq!((s.format, s.folder.clone()), (FIRST, None));
        s.choose_format(4);
        s.choose_folder(PathBuf::from("D:/Exports"));
        let again = ExportState::load(&d);
        assert_eq!((again.format, again.folder), (4, Some(PathBuf::from("D:/Exports"))));
        // a damaged file falls back to the first-time choices
        std::fs::write(d.join(FILE), "99
").unwrap();
        assert_eq!(ExportState::load(&d).format, FIRST);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_target_is_selected_at_a_time_and_choosing_resets_the_location() {
        let mut s = ExportState::default();
        s.sticks = vec![Stick { root: "E:\\".into(), label: "Gig stick".into(), fs: "exFAT".into(), free: 18 << 30 }];
        s.choose_format(REKORDBOX);
        assert_eq!((s.format, s.loc), (REKORDBOX, Where::Both));
        s.choose_format(1);
        assert_eq!((s.format, s.loc), (1, Where::Stick));
    }

    #[test]
    fn the_notice_shows_only_in_its_case() {
        // Serato: the copy on or off
        assert_eq!(notice(SERATO, true, false).map(|n| n.0), Some("Serato keeps cues inside the audio files."));
        assert_eq!(notice(SERATO, false, false).map(|n| n.1), Some("Turn on “Copy the music files with it”, or no cues will appear in Serato."));
        // Traktor: no notice while the tag option is inert
        assert_eq!(notice(TRAKTOR, true, false), None);
        assert_eq!(notice(TRAKTOR, true, true).map(|n| n.0), Some("Optional tag: cues are also written into the files."));
        assert_eq!(notice(TRAKTOR, false, true).map(|n| n.0), Some("The tag option needs copied files."));
        // every other format: none
        for f in [2, 3, 4, 5] {
            assert_eq!((notice(f, true, true), notice(f, false, false)), (None, None));
        }
    }

    #[test]
    fn figures_read_as_the_board_writes_them() {
        assert_eq!((group(3311), group(212), group(88), group(1_000_000)), ("3,311".to_string(), "212".to_string(), "88".to_string(), "1,000,000".to_string()));
        assert_eq!(gig_note(9, 8, 195, 195), "8 of 9 · 195");
        assert_eq!(gig_note(4, 0, 88, 0), "4 playlists · 88");
        assert_eq!(gig_note(4, 4, 88, 88), "4 playlists · 88");
        assert_eq!(gig_note(1, 0, 5, 0), "1 playlist · 5");
    }

    #[test]
    fn a_gigs_playlists_list_in_order_with_the_times_of_their_slots_and_real_counts() {
        let d = std::env::temp_dir().join(format!("crate-export-what-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut st = crate::gigs::Store::open(&d).unwrap();
        let slots = vec![
            crate::gigs::Slot { name: "A".into(), hours: None, colour: 0, start: Some(720), end: Some(820) },
            crate::gigs::Slot { name: "B".into(), hours: None, colour: 1, start: None, end: None },
        ];
        let gid = st.create("Wedding", Some("2099-12-06"), "Hall", None, &slots).unwrap();
        let t = |n: u8| crate::gigs::ListTrack { record: [n; 16], title: format!("T{n}"), artist: String::new(), key: String::new(), bpm: None, secs: None, path: format!("/m/{n}") };
        let l1 = st.add_list(gid, 0, "Doors").unwrap();
        st.add_tracks(l1, &[t(1), t(2)]).unwrap();
        let l2 = st.add_list(gid, 1, "Party").unwrap();
        st.add_tracks(l2, &[t(2), t(3)]).unwrap();
        let rows = gig_rows(&st, &st.list().unwrap());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Wedding, 6 Dec");
        assert_eq!(rows[0].lists.iter().map(|l| (l.name.as_str(), l.times.as_str())).collect::<Vec<_>>(), [("Doors", "12:00–13:40"), ("Party", "")]);
        // a track in two playlists counts once
        assert_eq!((rows[0].tracks(|_| true), rows[0].tracks(|l| l.id == l1)), (3, 2));
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn how_starts_as_the_board_has_it() {
        let h = How::default();
        // all ticked (convert to AIFF) except the stems box and the optional tag box
        assert_eq!((h.copy, h.convert, h.aiff, h.cues, h.mp3fix, h.stems, h.tag), (true, true, true, true, true, false, false));
    }

    #[test]
    fn all_six_export_targets_are_enabled_and_presets_preserve_tag_option() {
        assert!(CDJ_WRITING);
        let mut s = ExportState::default();
        s.how.tag = true;
        let p = s.snapshot("Test".into());
        assert!(p.how[6]);
        let mut s2 = ExportState::default();
        s2.apply(&p);
        assert!(s2.how.tag);
        s2.how.stems = true;
        let p2 = s2.snapshot("Stems".into());
        assert!(p2.how[5]);
        let mut s3 = ExportState::default();
        s3.apply(&p2);
        assert!(s3.how.stems);
    }
}
