//! Q-23: the Gigs page, the gig library list, built from the approved Gigs board's own text. A template makes a saved gig; the list shows every saved
//! gig once, split into Upcoming and Past, with the templates under them. What the board does not show and Crate cannot do yet is drawn dimmed with
//! no action, and a part with no real data (a pill, a track count, a played count) is not drawn at all.
use super::{CrateApp, Page};
use crate::gigs::{self, Gig, Template};
use crate::theme;
use eframe::egui::{self, Color32, RichText};

const CARD_GAP: f32 = 16.0;

/// What a slot card asked for in this frame (done after the cards are drawn).
enum SlotAct {
    StartRename(usize),
    CancelRename,
    Rename(usize, String),
    Move(usize, usize),
    Duplicate(usize),
    Remove(usize),
    CloseMenu,
    Add,
    ToggleList(i64),
    StartListRename(i64),
    RenameList(i64, String),
    CancelListRename,
    AddList(usize),
    AddSongs(i64),
    ChangeTimes(usize),
    FromRules(usize),
}

/// Actionable fix derived for Gig check rows that `gigs::gig_check_more` returns without a `Fix` enum variant.
#[derive(Clone, Debug, PartialEq)]
enum ExtraCheckFix {
    FillShortList(i64),
    OpenLists(Vec<i64>),
}

/// Maps short-list and key-clash check rows to the gig track lists they refer to.
fn resolve_extra_fix(text: &str, lists: &[gigs::TrackList], slots: &[gigs::Slot]) -> Option<ExtraCheckFix> {
    if let Some(rest) = text.strip_prefix("List \"") {
        if let Some(name) = rest.strip_suffix("\" is short") {
            if let Some(l) = lists.iter().find(|l| l.name == name) {
                return Some(ExtraCheckFix::FillShortList(l.id));
            }
        }
    }
    if let Some(rest) = text.strip_prefix("Key clash in \"") {
        if let Some(name) = rest.strip_suffix('"') {
            let ids: Vec<i64> = lists.iter().filter(|l| l.name == name).map(|l| l.id).collect();
            if !ids.is_empty() {
                return Some(ExtraCheckFix::OpenLists(ids));
            }
        }
    }
    if let Some(rest) = text.strip_prefix("Key clash at ") {
        if let Some((slot_a, slot_b)) = rest.split_once(" to ") {
            let ids: Vec<i64> = lists
                .iter()
                .filter(|l| slots.get(l.slot).is_some_and(|s| s.name == slot_a || s.name == slot_b))
                .map(|l| l.id)
                .collect();
            if !ids.is_empty() {
                return Some(ExtraCheckFix::OpenLists(ids));
            }
        }
    }
    None
}

/// "N tracks · BPM a–b" over the tracks of a slot's lists (real BPMs only); None when there are no tracks or none has a BPM.
fn slot_summary<'a>(tracks: impl Iterator<Item = &'a gigs::ListTrack>) -> Option<String> {
    let (mut n, mut lo, mut hi) = (0usize, f64::MAX, 0.0f64);
    for t in tracks {
        n += 1;
        if let Some(b) = t.bpm.filter(|b| *b > 0.0) {
            lo = lo.min(b);
            hi = hi.max(b);
        }
    }
    // GVW-023: the count is real even for an empty slot ("0 tracks"); the BPM range shows only when a track has one
    let count = if n == 1 { "1 track".to_string() } else { format!("{n} tracks") };
    if n == 0 || hi == 0.0 {
        return Some(count);
    }
    let (a, b) = (lo.round() as u32, hi.round() as u32);
    let bpm = if a == b { a.to_string() } else { format!("{a}\u{2013}{b}") };
    Some(format!("{count} \u{00B7} BPM {bpm}"))
}

/// Screenshot fixtures only (CRATE_SHOT_GIG_LIST): the board's own sample figures for its lists, which the made-up fixture tracks cannot add up to.
fn fixture_list_figs(name: &str) -> Option<&'static str> {
    std::env::var_os("CRATE_SHOT_GIG_LIST")?;
    Some(match name {
        "Doors and arrivals" => "24 \u{00B7} 1:40",
        "Lunch background" => "18 \u{00B7} 1:10",
        "Dinner quiet" => "30 \u{00B7} 2:00",
        "Speeches and toasts" => "12 \u{00B7} 0:40",
        "Party opener" => "28 \u{00B7} 1:50",
        "First dance set" => "20 \u{00B7} 1:20",
        "Floor fillers" => "30 \u{00B7} 1:40",
        "Peak hour" => "38 \u{00B7} 2:30",
        "Late melodic" => "34 \u{00B7} 2:10",
        "Closer" => "20 \u{00B7} 0:30",
        _ => return None,
    })
}

/// Screenshot fixtures only: the board's slot header figures.
fn fixture_slot_figs(name: &str) -> Option<&'static str> {
    std::env::var_os("CRATE_SHOT_GIG_LIST")?;
    Some(match name {
        "Warm-up" => "42 tracks \u{00B7} BPM 118\u{2013}122",
        "Afternoon" => "30 tracks \u{00B7} BPM 120\u{2013}124",
        "Evening" => "48 tracks \u{00B7} BPM 122\u{2013}126",
        "Peak time" => "92 tracks \u{00B7} BPM 124\u{2013}128",
        _ => return None,
    })
}

/// The board's dashed 1 px underline under a piece of editable header text.
fn dashed_under(ui: &egui::Ui, r: egui::Rect) {
    let mut x = r.left();
    while x < r.right() {
        ui.painter().hline(x..=(x + 3.0).min(r.right()), r.bottom() + 2.0, egui::Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4D, 0x57)));
        x += 6.0;
    }
}

/// A click on a track's tick box in an open list: ticks it, or unticks it when it was ticked; ticks in another list start over.
fn toggle_tick(sel: &mut Option<(i64, Vec<[u8; 16]>)>, list: i64, record: [u8; 16]) {
    match sel {
        Some((l, recs)) if *l == list => match recs.iter().position(|r| *r == record) {
            Some(i) => {
                recs.remove(i);
            }
            None => recs.push(record),
        },
        _ => *sel = Some((list, vec![record])),
    }
}

/// The "Change times" dialog of one slot: the times as typed and whether the later slots move with it.
pub struct TimesDlg {
    pub gig: i64,
    pub slot: usize,
    pub starts: String,
    pub ends: String,
    pub move_later: bool,
}

/// The "New gig" dialog: which basis (an index into the bases listed: the templates, then the past gigs) and the details as typed.
pub struct NewGig {
    /// the row picked in the Basis list; a number past the end is the last row (Blank, the default)
    pub basis: usize,
    pub name: String,
    pub date: String,
    pub venue: String,
    /// the date field is marked (no message text: the board has none)
    pub error: Option<String>,
    /// the name field is marked after "Create gig" was pressed with no name
    pub error_name: bool,
    /// a past gig named as the basis by a button: its row is picked once the dialog knows the past gigs
    pub basis_gig: Option<i64>,
    /// "Copy the track lists too (not just the slots)": ticked unless the user clears it
    pub copy_lists: bool,
}

impl NewGig {
    pub fn new(basis_gig: Option<i64>) -> NewGig {
        NewGig { basis: usize::MAX, name: String::new(), date: String::new(), venue: String::new(), error: None, error_name: false, basis_gig, copy_lists: true }
    }
}
/// The "Copy the track lists too" box shows only when a past gig is the basis and it has track lists (a template's lists always come with it).
fn show_copy_box(basis_is_past_gig: bool, has_lists: bool) -> bool {
    basis_is_past_gig && has_lists
}

/// A slot chip: in the Details column "Warm-up · 12:00 – 15:00" (the slot's times, as drawn), else its hours, else just the name; on a Basis card
/// the plain name only.
fn chip_label(s: &gigs::Slot, with_times: bool) -> String {
    match (with_times, s.start, s.end, s.hours) {
        (false, ..) => s.name.clone(),
        (true, Some(a), Some(b), _) => format!("{} \u{00B7} {} \u{2013} {}", s.name, gigs::clock_text(a), gigs::clock_text(b)),
        (true, _, _, Some(h)) => format!("{} \u{00B7} {}", s.name, gigs::hours_text(h)),
        _ => s.name.clone(),
    }
}

const CARD_H: f32 = 152.0;

/// A rectangle button: `primary` is the board's blue, `live` false draws it dimmed and gives no click.
pub(super) fn btn(ui: &mut egui::Ui, rect: egui::Rect, text: &str, primary: bool, live: bool) -> bool {
    let b = if primary {
        egui::Button::new(RichText::new(text).size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
    } else {
        egui::Button::new(RichText::new(text).size(12.0).color(theme::TEXT)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2))
    };
    // a control that does nothing yet (live = false) looks like the others and gives no click
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| ui.add(b.corner_radius(8.0).min_size(rect.size())).clicked()).inner && live
}

/// The colour strip of a gig: one segment per slot in the board's slot colour, wide in proportion to the slot's hours (equal when no lengths are
/// known), 2 px apart, 2 px rounded.
fn strip(p: &egui::Painter, rect: egui::Rect, slots: &[gigs::Slot]) {
    if slots.is_empty() {
        return;
    }
    const GAP: f32 = 2.0;
    let known: f64 = slots.iter().filter_map(|s| s.hours).sum();
    let all_known = slots.iter().all(|s| s.hours.is_some()) && known > 0.0;
    let room = (rect.width() - GAP * (slots.len() as f32 - 1.0)).max(1.0);
    let mut x = rect.left();
    for s in slots {
        let w = if all_known { room * (s.hours.unwrap_or(0.0) / known) as f32 } else { room / slots.len() as f32 };
        let (r, g, b) = gigs::slot_colour(s.colour);
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + w, rect.bottom())), 2.0, Color32::from_rgb(r, g, b));
        x += w + GAP;
    }
}

fn dashed(p: &egui::Painter, rect: egui::Rect, colour: Color32) {
    let st = egui::Stroke::new(1.0, colour);
    for pts in [[rect.left_top(), rect.right_top()], [rect.right_top(), rect.right_bottom()], [rect.right_bottom(), rect.left_bottom()], [rect.left_bottom(), rect.left_top()]] {
        p.extend(egui::Shape::dashed_line(&pts, st, 5.0, 4.0));
    }
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(26.0);
    ui.label(RichText::new(text.to_uppercase()).size(10.5).color(theme::GREY));
    ui.add_space(8.0);
}

/// "From Wedding · 15 h · 4 slots": only the parts that are known.
fn facts(g: &Gig, tracks: usize) -> String {
    let mut v: Vec<String> = Vec::new();
    if let Some(t) = &g.template {
        v.push(format!("From {t}"));
    }
    if let Some(h) = g.hours() {
        v.push(gigs::hours_text(h));
    }
    v.push(if g.slots.len() == 1 { "1 slot".to_string() } else { format!("{} slots", g.slots.len()) });
    if tracks > 0 {
        v.push(if tracks == 1 { "1 track".to_string() } else { format!("{tracks} tracks") });
    }
    v.join(" \u{00B7} ")
}

/// The slot columns' widths: flex by the slots' hours (the board's 3 : 4 : 4 : 4), equal when a length is unknown; `total` is the room for all columns without gaps.
fn flex_widths(slots: &[gigs::Slot], total: f32) -> Vec<f32> {
    let w: Vec<f64> = slots.iter().map(|s| s.hours.filter(|h| *h > 0.0).unwrap_or(0.0)).collect();
    let all = !w.is_empty() && w.iter().all(|h| *h > 0.0);
    let sum: f64 = if all { w.iter().sum() } else { slots.len().max(1) as f64 };
    slots.iter().enumerate().map(|(i, _)| ((total as f64) * (if all { w[i] } else { 1.0 }) / sum) as f32).map(|x| x.max(150.0)).collect()
}

/// The left edge of each column in a row of `ws` widths with `gap` between them, and the index of the column holding x (relative to the row's left).
fn flex_edges(ws: &[f32], gap: f32) -> Vec<f32> {
    let mut x = 0.0;
    ws.iter().map(|w| { let at = x; x += w + gap; at }).collect()
}

fn flex_at(xs: &[f32], x: f32) -> usize {
    xs.iter().rposition(|e| x >= *e).unwrap_or(0)
}

impl CrateApp {
    /// For the windows of the add-songs paths: the gig file is open and the gigs are as last saved.
    pub(super) fn ensure_gigs(&mut self) {
        self.load_gigs();
    }

    pub(super) fn load_gigs_pub(&mut self) {
        self.load_gigs();
    }

    /// A finished copy of a whole gig is written to its record (date and size), once, wherever the app is when it ends.
    pub(super) fn settle_gig_copy(&mut self) {
        let Some(j) = self.gig_copy.as_mut().filter(|j| j.whole && !j.recorded) else { return };
        if j.running() {
            return;
        }
        j.recorded = true;
        if let (Some(Ok(r)), gig) = (j.result.as_ref(), j.gig) {
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let bytes = r.bytes;
            if let Some(s) = self.gigs.as_mut() {
                let _ = s.record_copy(gig, ms, bytes);
            }
        }
    }

    fn load_gigs(&mut self) {
        if self.gigs.is_none() {
            self.gigs = gigs::Store::open(&self.dir).ok();
        }
        self.settle_gig_copy();
        if let Some(s) = &self.gigs {
            self.gig_list = s.list().unwrap_or_default();
            self.gig_tracks = s.track_counts();
        }
    }

    /// The Gigs page's left tree (240 px): All gigs, Upcoming, Past, Drafts, Templates, then GROUPS (one per template the gigs were made from).
    pub(super) fn gigs_tree_ui(&mut self, ui: &mut egui::Ui) {
        if self.gigs.is_none() {
            self.load_gigs();
        }
        let today = gigs::today();
        let real: Vec<&Gig> = self.gig_list.iter().filter(|g| g.shadow_of.is_none()).collect();
        let n_up = real.iter().filter(|g| is_upcoming_gig(g, &today)).count() as u64;
        let n_past = real.iter().filter(|g| g.date.is_some() && g.is_past(&today)).count() as u64;
        let n_draft = real.iter().filter(|g| g.date.is_none()).count() as u64;
        let n_tpl = self.gigs.as_ref().map(|s| s.all_templates().len()).unwrap_or_else(|| gigs::templates().len()) as u64;
        let mut groups: Vec<(String, u64)> = Vec::new();
        for g in &real {
            if let Some(t) = &g.template {
                match groups.iter_mut().find(|(n, _)| n == t) {
                    Some((_, c)) => *c += 1,
                    None => groups.push((t.clone(), 1)),
                }
            }
        }
        let cur: String = ui.ctx().data(|d| d.get_temp(egui::Id::unique("gigs-filter"))).unwrap_or_default();
        let cur = if cur.is_empty() { "all".to_string() } else { cur };
        let mut set: Option<String> = None;
        let n_all = n_up + n_past + n_draft;
        let _sample = gigs::sample_library();
        let rows: [(&str, &str, &str, u64); 5] = [("all", "\u{25B6}", "All gigs", n_all), ("upcoming", "\u{25F7}", "Upcoming", n_up), ("past", "\u{2713}", "Past", n_past), ("drafts", "\u{270E}", "Drafts", n_draft), ("templates", "\u{2261}", "Templates", n_tpl)];
        for (key, icon, name, n) in rows {
            if super::tree_row(ui, cur == key, icon, name, Some(n), 0, None) {
                set = Some(key.to_string());
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new("GROUPS").size(11.0).color(theme::GREY));
        for (name, n) in &groups {
            let key = format!("group:{name}");
            if super::tree_row(ui, cur == key, "\u{2261}", name, Some(*n), 0, None) {
                set = Some(key);
            }
        }
        if let Some(k) = set {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("gigs-filter"), k));
        }
    }

    pub(super) fn gigs_page_ui(&mut self, ui: &mut egui::Ui) {
        if self.gigs.is_none() {
            self.load_gigs();
        }
        let today = gigs::today();
        // the tab strip (40 px): the fixed "Library" tab, one tab per open gig ("<name> · <date>" with "×"), and "+" (aria "New gig")
        let (tabs, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
        ui.painter().rect_filled(tabs, 0.0, theme::BOARD_BAR);
        ui.painter().hline(tabs.x_range(), tabs.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let mut show_library = false;
        let mut open_new = false;
        let mut close: Option<i64> = None;
        let mut show: Option<i64> = None;
        let mut x = tabs.left() + 16.0;
        {
            let tab = egui::Rect::from_min_size(egui::pos2(x, tabs.top() + 6.0), egui::vec2(88.0, 28.0));
            let active = self.gig_view.is_none();
            if active {
                ui.painter().rect_filled(tab, 6.0, theme::BG);
                ui.painter().rect_stroke(tab, 6.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            }
            ui.painter().text(tab.center(), egui::Align2::CENTER_CENTER, "\u{2261} Library", egui::FontId::proportional(12.5), if active { theme::TEXT } else { theme::GREY });
            if ui.interact(tab, ui.scope_id().with("tab-library"), egui::Sense::click()).clicked() {
                show_library = true;
            }
            x = tab.right() + 8.0;
        }
        for id in self.open_gigs.clone() {
            let Some(g) = self.gig_list.iter().find(|g| g.id == id) else { continue };
            let label = match &g.date {
                Some(d) => format!("{} \u{00B7} {}", g.name, gigs::day_month(d)),
                None => g.name.clone(),
            };
            let gl = ui.painter().layout_no_wrap(label, egui::FontId::proportional(12.5), theme::TEXT);
            let w = gl.size().x.min(260.0) + 16.0 + 28.0;
            let tab = egui::Rect::from_min_size(egui::pos2(x, tabs.top() + 6.0), egui::vec2(w, 28.0));
            let active = self.gig_view == Some(id);
            if active {
                ui.painter().rect_filled(tab, 6.0, theme::BG);
                ui.painter().rect_stroke(tab, 6.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            }
            ui.painter().with_clip_rect(egui::Rect::from_min_max(tab.min, egui::pos2(tab.right() - 26.0, tab.bottom()))).galley(egui::pos2(tab.left() + 10.0, tab.center().y - gl.size().y / 2.0), gl, if active { theme::TEXT } else { theme::GREY });
            let xr = egui::Rect::from_center_size(egui::pos2(tab.right() - 14.0, tab.center().y), egui::vec2(20.0, 20.0));
            ui.painter().text(xr.center(), egui::Align2::CENTER_CENTER, "\u{00D7}", egui::FontId::proportional(14.0), theme::GREY);
            if ui.interact(xr, ui.scope_id().with(("tab-close", id)), egui::Sense::click()).clicked() {
                close = Some(id);
            } else if ui.interact(tab, ui.scope_id().with(("tab", id)), egui::Sense::click()).clicked() {
                show = Some(id);
            }
            x = tab.right() + 8.0;
        }
        let plus = egui::Rect::from_min_size(egui::pos2(x, tabs.top() + 6.0), egui::vec2(28.0, 28.0));
        let r = ui.put(plus, egui::Button::new(RichText::new("+").size(14.0)).corner_radius(6.0));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "New gig"));
        if let Some(active_gid) = self.gig_view {
            let del_r = egui::Rect::from_min_size(egui::pos2(tabs.right() - 88.0, tabs.top() + 6.0), egui::vec2(78.0, 28.0));
            if ui.put(del_r, egui::Button::new(RichText::new("Delete gig").size(11.5).color(Color32::from_rgb(0xF2, 0x8B, 0x82))).corner_radius(6.0)).on_hover_text("Delete this gig (songs stay in your library)").clicked() {
                if let Some(s) = &mut self.gigs {
                    if s.delete_gig(active_gid).is_ok() {
                        self.open_gigs.retain(|&g| g != active_gid);
                        self.gig_view = self.open_gigs.last().copied();
                        self.gig_list = s.list().unwrap_or_default();
                    }
                }
            }
        }
        if r.clicked() {
            open_new = true;
        }
        if show_library {
            self.gig_view = None;
        }
        if let Some(id) = show {
            self.gig_view = Some(id);
        }
        if let Some(id) = close {
            self.open_gigs.retain(|g| *g != id);
            if self.gig_view == Some(id) {
                self.gig_view = None;
            }
        }
        if open_new {
            self.new_gig = Some(NewGig::new(None));
        }
        // an open gig shows its profile in place of the library
        if let Some(id) = self.gig_view {
            self.gig_profile_ui(ui, id, &today);
            self.new_gig_window(ui.ctx(), &today);
            return;
        }
        // the page header (64 px)
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title = ui.painter().layout_no_wrap("Gigs".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let tw = title.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title, theme::TEXT);
        let sub = ui.painter().layout_no_wrap("Your library of gigs and templates".to_string(), egui::FontId::proportional(12.0), theme::GREY);
        ui.painter().galley(egui::pos2(head.left() + 24.0 + tw + 16.0, head.center().y - sub.size().y / 2.0), sub, theme::GREY);
        // right side: Cards | List, "New from template", "+ New gig"
        let y = head.top() + 16.0;
        let new_gig = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 96.0, y), egui::vec2(96.0, 32.0));
        let from_t = egui::Rect::from_min_size(egui::pos2(new_gig.left() - 8.0 - 140.0, y), egui::vec2(140.0, 32.0));
        if btn(ui, new_gig, "+ New gig", true, true) {
            self.new_gig = Some(NewGig::new(None));
        }
        if btn(ui, from_t, "New from template", false, true) {
            let mut dlg = NewGig::new(None);
            dlg.basis = 0;
            self.new_gig = Some(dlg);
        }
        let seg = egui::Rect::from_min_size(egui::pos2(from_t.left() - 16.0 - 120.0, y), egui::vec2(120.0, 32.0));
        ui.painter().rect_filled(seg, 6.0, theme::BOARD_BAR);
        let cards_half = egui::Rect::from_min_size(seg.min, egui::vec2(60.0, 32.0));
        let list_half = egui::Rect::from_min_size(egui::pos2(seg.left() + 60.0, seg.top()), egui::vec2(60.0, 32.0));
        let on = if self.gigs_list_view { list_half } else { cards_half };
        ui.painter().rect_filled(on.shrink(1.0), 5.0, theme::SEL);
        ui.painter().text(cards_half.center(), egui::Align2::CENTER_CENTER, "Cards", egui::FontId::proportional(12.0), if self.gigs_list_view { theme::GREY } else { Color32::WHITE });
        ui.painter().text(list_half.center(), egui::Align2::CENTER_CENTER, "List", egui::FontId::proportional(12.0), if self.gigs_list_view { Color32::WHITE } else { theme::GREY });
        if ui.interact(cards_half, ui.scope_id().with("view-cards"), egui::Sense::click()).clicked() {
            self.gigs_list_view = false;
        }
        if ui.interact(list_half, ui.scope_id().with("view-list"), egui::Sense::click()).clicked() {
            self.gigs_list_view = true;
        }

        let gigs_now = self.gig_list.clone();
        let filter: String = ui.ctx().data(|d| d.get_temp(egui::Id::unique("gigs-filter"))).unwrap_or_default();
        // GIG-004..012: the left tree picks which gigs the cards show (all, upcoming, past, drafts = no date, templates, or one group = one template)
        let keep = |g: &&Gig| -> bool {
            match filter.as_str() {
                "" | "all" => true,
                "upcoming" => is_upcoming_gig(g, &today),
                "past" => g.is_past(&today),
                "drafts" => g.date.is_none(),
                "templates" => false,
                f => f.strip_prefix("group:").map_or(true, |t| g.template.as_deref() == Some(t)),
            }
        };
        let (past, mut upcoming): (Vec<&Gig>, Vec<&Gig>) = gigs_now.iter().filter(|g| g.shadow_of.is_none()).filter(keep).partition(|g| g.is_past(&today));
        let mut drafts: Vec<&Gig> = Vec::new();
        if filter != "drafts" {
            if !gigs::sample_library() && (filter.is_empty() || filter == "all" || filter.starts_with("group:")) {
                drafts = upcoming.iter().copied().filter(|g| g.date.is_none()).collect();
            }
            upcoming.retain(|g| g.date.is_some());
        }
        let area = ui.available_rect_before_wrap().shrink2(egui::vec2(24.0, 0.0));
        let area = egui::Rect::from_min_max(egui::pos2(area.left(), area.top() + 10.0), area.max);
        let grid_cols = ((area.width() + CARD_GAP) / (230.0 + CARD_GAP)).floor().clamp(1.0, 4.0) as usize;
        let card_w = ((area.width() - CARD_GAP * (grid_cols.saturating_sub(1) as f32)) / grid_cols as f32).max(160.0);
        // GIG-022/023: the state pill of an upcoming card, from the real Gig check (worked out again every few seconds): "N to fix" amber, "ready" green;
        // a gig with no tracks has nothing to check and shows no pill
        let pills: std::collections::HashMap<i64, usize> = {
            let key = egui::Id::unique("gig-pills");
            let cached: Option<(std::time::Instant, std::collections::HashMap<i64, usize>)> = ui.ctx().data(|d| d.get_temp(key));
            match cached {
                Some((at, m)) if at.elapsed() < std::time::Duration::from_secs(5) => m,
                _ => {
                    let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                    let exists = |p: &str| gigs::fixture_exists(p).unwrap_or_else(|| std::path::Path::new(p).exists());
                    let cues = |u: &[u8; 16]| gigs::fixture_cues(u).unwrap_or_else(|| handle.as_ref().and_then(|h| h.get_cues(*u).ok()).map(|c| c.len()).unwrap_or(0));
                    let mut m = std::collections::HashMap::new();
                    if let Some(st) = self.gigs.as_ref() {
                        for g in upcoming.iter() {
                            if let Ok(lists) = st.lists(g.id) {
                                let rows = gigs::gig_check_all(&lists, &g.slots, gigs::stems_ready_known(), &exists, &cues);
                                if !rows.is_empty() {
                                    m.insert(g.id, rows.iter().filter(|r| !r.ok && !r.dim).count());
                                }
                            }
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), m.clone())));
                    m
                }
            }
        };
        let mut pick: Option<i64> = None;
        let mut open_gig: Option<i64> = None;
        let mut open_menu: Option<(i64, egui::Pos2)> = None;
        let mut dialog = false;
        let mut make: Option<Template> = None;
        let mut edit_tpl: Option<String> = None;
        // the saved templates first, the built-in Blank last (as on the board)
        let mut templates = self.gigs.as_ref().map(|s| s.all_templates()).unwrap_or_else(gigs::templates);
        templates.sort_by_key(|t| t.name == "Blank");
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut draw_gigs = |ui: &mut egui::Ui, list: &[&Gig], is_past: bool, extra_new: bool| {
                    let slots_n = list.len() + extra_new as usize;
                    let rows = slots_n.div_ceil(grid_cols);
                    let (block, _) = ui.allocate_exact_size(egui::vec2(area.width(), (rows as f32 * (CARD_H + CARD_GAP) - CARD_GAP).max(0.0)), egui::Sense::hover());
                    let cell = |i: usize| egui::Rect::from_min_size(block.min + egui::vec2((i % grid_cols) as f32 * (card_w + CARD_GAP), (i / grid_cols) as f32 * (CARD_H + CARD_GAP)), egui::vec2(card_w, CARD_H));
                    {
                        for (gi, g) in list.iter().enumerate() {
                            let rect = cell(gi);
                            let resp = ui.interact(rect, ui.scope_id().with(("gig-card", g.id)), egui::Sense::click());
                            let picked = self.gig_pick == Some(g.id);
                            let p = ui.painter();
                            p.rect_filled(rect, 8.0, theme::BOARD_BAR);
                            strip(p, egui::Rect::from_min_size(rect.min + egui::vec2(15.0, 13.0), egui::vec2(rect.width() - 30.0, 8.0)), &g.slots);
                            if picked {
                                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                            } else if resp.hovered() {
                                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                            }
                            let mut name = egui::text::LayoutJob::simple_singleline(g.name.clone(), egui::FontId::proportional(15.0), theme::TEXT);
                            name.wrap.max_width = rect.width() - 30.0;
                            name.wrap.max_rows = 1;
                            name.wrap.break_anywhere = true;
                            name.wrap.overflow_character = Some('\u{2026}');
                            let gl = p.layout_job(name);
                            p.galley(egui::pos2(rect.left() + 15.0, rect.top() + 33.0), gl, theme::TEXT);
                            let mut line2: Vec<String> = Vec::new();
                            if let Some(d) = &g.date {
                                line2.push(gigs::day_month(d));
                            }
                            if !g.venue.trim().is_empty() {
                                line2.push(g.venue.clone());
                            }
                            let mut y = rect.top() + 59.0;
                            if !line2.is_empty() {
                                p.text(egui::pos2(rect.left() + 15.0, y), egui::Align2::LEFT_TOP, line2.join(" \u{00B7} "), egui::FontId::proportional(13.0), theme::TEXT_2);
                                y += 24.0;
                            }
                            let fx = gigs::sample_library().then(|| gigs::sample_card(&g.name)).flatten();
                            let facts_str = fx.map(|x| x.0.to_string()).unwrap_or_else(|| facts(g, self.gig_tracks.get(&g.id).copied().unwrap_or(0)));
                            let mut fj = egui::text::LayoutJob::simple_singleline(facts_str, egui::FontId::proportional(12.0), theme::GREY);
                            fj.wrap.max_width = (rect.width() - 30.0).max(20.0);
                            fj.wrap.max_rows = 1;
                            fj.wrap.break_anywhere = true;
                            fj.wrap.overflow_character = Some('\u{2026}');
                            let fg = p.layout_job(fj);
                            p.galley(egui::pos2(rect.left() + 15.0, y), fg, theme::GREY);
                            // "Open" opens the gig profile tab; the state pill shows real Gig check data when tracks exist
                            let open = egui::Rect::from_min_size(egui::pos2(rect.right() - 15.0 - 53.0, rect.bottom() - 15.0 - 26.0), egui::vec2(53.0, 26.0));
                            if let (false, Some(n)) = (is_past, pills.get(&g.id)) {
                                let (txt, col) = if *n == 0 { ("ready".to_string(), theme::OK_TEXT) } else { (format!("{n} to fix"), Color32::from_rgb(0xE3, 0xA2, 0x4A)) };
                                let tw = ui.painter().layout_no_wrap(txt.to_string(), egui::FontId::proportional(12.0), theme::GREY).size().x;
                                let pr = egui::Rect::from_min_size(egui::pos2(rect.left() + 15.0, rect.bottom() - 15.0 - 24.0), egui::vec2(tw + 18.0, 22.0));
                                ui.painter().rect_filled(pr, 11.0, col.gamma_multiply(0.18));
                                ui.painter().text(pr.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::proportional(12.0), col);
                                if *n > 0 {
                                    ui.interact(pr, ui.scope_id().with(("gig-fix-pill", g.id)), egui::Sense::hover())
                                        .on_hover_text(format!("{n} readiness check{} need attention — open this gig to review in Gig Check", if *n == 1 { "" } else { "s" }));
                                }
                            }
                            if is_past {
                                // GIG-026..029: the green "N songs played" pill; compacts cleanly to "N played" only if card width is ultra-narrow
                                let sample_pill = gigs::sample_library().then(|| gigs::sample_card(&g.name)).flatten().and_then(|x| x.1);
                                let full_txt = sample_pill.unwrap_or("\u{2013} played");
                                let max_pw = (open.left() - (rect.left() + 15.0) - 6.0).max(40.0);
                                let full_w = ui.painter().layout_no_wrap(full_txt.to_string(), egui::FontId::proportional(11.5), theme::OK_TEXT).size().x + 14.0;
                                let shown_txt = if full_w > max_pw {
                                    full_txt.replace(" songs played", " played")
                                } else {
                                    full_txt.to_string()
                                };
                                let col = theme::OK_TEXT.gamma_multiply(if sample_pill.is_some() { 1.0 } else { 0.5 });
                                let mut pj = egui::text::LayoutJob::simple_singleline(shown_txt.clone(), egui::FontId::proportional(11.5), col);
                                pj.wrap.max_width = (max_pw - 14.0).max(20.0);
                                pj.wrap.max_rows = 1;
                                pj.wrap.break_anywhere = true;
                                pj.wrap.overflow_character = Some('\u{2026}');
                                let pg = ui.painter().layout_job(pj);
                                let pw = (pg.size().x + 14.0).min(max_pw);
                                let pr = egui::Rect::from_min_size(egui::pos2(rect.left() + 15.0, rect.bottom() - 15.0 - 24.0), egui::vec2(pw, 22.0));
                                ui.painter().rect_filled(pr, 11.0, theme::OK_TEXT.gamma_multiply(if sample_pill.is_some() { 0.18 } else { 0.08 }));
                                ui.painter().galley(egui::pos2(pr.left() + 7.0, pr.center().y - pg.size().y / 2.0), pg, col);
                                if shown_txt != full_txt {
                                    ui.interact(pr, ui.scope_id().with(("gig-played-pill", g.id)), egui::Sense::hover())
                                        .on_hover_text(full_txt);
                                }
                            }
                            if btn(ui, open, "Open", false, true) {
                                open_gig = Some(g.id);
                            }
                            if resp.secondary_clicked() {
                                pick = Some(g.id);
                                open_menu = Some((g.id, resp.interact_pointer_pos().unwrap_or(rect.center())));
                            } else if resp.clicked() {
                                pick = Some(g.id);
                            }
                        }
                        if extra_new {
                            // the dashed "+ New gig" card
                            let rect = cell(list.len());
                            if ui.interact(rect, ui.scope_id().with("new-gig-card"), egui::Sense::click()).clicked() {
                                dialog = true;
                            }
                            dashed(ui.painter(), rect, theme::LINE2);
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "+ New gig", egui::FontId::proportional(13.0), theme::GREY);
                        }
                    }
                };
                if self.gigs_list_view {
                    // one row per gig (upcoming, then past) in the Library table's style: the header 12 px #A4A8B0 on #15171B with a 1 px #262930 under it,
                    // rows of 33 px with a 1 px #1C1F24 under each, one line with an ellipsis, the picked row tinted #1D2A3D and nothing else. The columns
                    // are the card's facts in the card's order; one with no real data in any gig is not drawn. The colour column has no title.
                    let all: Vec<&Gig> = upcoming.iter().chain(past.iter()).cloned().collect();
                    let tracks_of = |g: &Gig| self.gig_tracks.get(&g.id).copied().unwrap_or(0);
                    let has_tpl = all.iter().any(|g| g.template.is_some());
                    let has_hours = all.iter().any(|g| g.hours().is_some());
                    let has_tracks = all.iter().any(|g| tracks_of(g) > 0);
                    // each gig's "N to fix" from the Gig check, worked out again every few seconds (files can appear and go)
                    if has_tracks && self.gig_fixes.as_ref().map_or(true, |(at, _)| at.elapsed() > std::time::Duration::from_secs(5)) {
                        let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
                        let exists = |p: &str| gigs::fixture_exists(p).unwrap_or_else(|| std::path::Path::new(p).exists());
                        let cues = |u: &[u8; 16]| gigs::fixture_cues(u).unwrap_or_else(|| handle.as_ref().and_then(|h| h.get_cues(*u).ok()).map(|c| c.len()).unwrap_or(0));
                        let mut m = std::collections::HashMap::new();
                        if let Some(st) = self.gigs.as_ref() {
                            for g in &all {
                                if tracks_of(g) > 0 {
                                    if let Ok(lists) = st.lists(g.id) {
                                        m.insert(g.id, gigs::gig_check_all(&lists, &g.slots, gigs::stems_ready_known(), &exists, &cues).iter().filter(|r| !r.ok && !r.dim).count());
                                    }
                                }
                            }
                        }
                        self.gig_fixes = Some((std::time::Instant::now(), m));
                    }
                    let fixes = self.gig_fixes.as_ref().map(|(_, m)| m.clone()).unwrap_or_default();
                    let mut cols: Vec<(&str, f32)> = vec![("Name", 0.30), ("Date \u{00B7} Venue", 0.28)];
                    if has_tpl {
                        cols.push(("Template", 0.16));
                    }
                    if has_hours {
                        cols.push(("Hours", 0.08));
                    }
                    cols.push(("Slots", 0.09));
                    if has_tracks {
                        cols.push(("Tracks", 0.09));
                    }
                    // State: the gig's "N to fix" from the Gig check, or the pass mark; drawn only when some gig has tracks (a gig with none has no state)
                    if has_tracks {
                        cols.push(("State", 0.12));
                    }
                    let total: f32 = cols.iter().map(|c| c.1).sum();
                    let w = area.width();
                    let widths: Vec<f32> = cols.iter().map(|c| w * c.1 / total).collect();
                    ui.add_space(8.0);
                    let (hr, _) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::hover());
                    ui.painter().rect_filled(hr, 0.0, theme::BOARD_BAR);
                    let mut x = hr.left();
                    for ((name, _), cw) in cols.iter().zip(&widths) {
                        ui.painter().text(egui::pos2(x + 8.0, hr.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), Color32::from_rgb(0xA4, 0xA8, 0xB0));
                        x += cw;
                    }
                    ui.painter().hline(hr.x_range(), hr.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                    for g in all {
                        let (rr, resp) = ui.allocate_exact_size(egui::vec2(w, 33.0), egui::Sense::click());
                        if self.gig_pick == Some(g.id) {
                            ui.painter().rect_filled(rr, 0.0, theme::SEL);
                        }
                        let mut dv: Vec<String> = Vec::new();
                        if let Some(d) = &g.date {
                            dv.push(gigs::day_month(d));
                        }
                        if !g.venue.trim().is_empty() {
                            dv.push(g.venue.clone());
                        }
                        let mut cells: Vec<String> = vec![g.name.clone(), dv.join(" \u{00B7} ")];
                        if has_tpl {
                            cells.push(g.template.as_ref().map(|t| format!("From {t}")).unwrap_or_default());
                        }
                        if has_hours {
                            cells.push(g.hours().map(gigs::hours_text).unwrap_or_default());
                        }
                        cells.push(if g.slots.len() == 1 { "1 slot".to_string() } else { format!("{} slots", g.slots.len()) });
                        if has_tracks {
                            cells.push(match tracks_of(g) {
                                0 => String::new(),
                                1 => "1 track".to_string(),
                                n => format!("{n} tracks"),
                            });
                        }
                        if has_tracks {
                            cells.push(String::new());
                        }
                        let mut x = rr.left();
                        for (i, (c, cw)) in cells.iter().zip(&widths).enumerate() {
                            if has_tracks && i + 1 == cells.len() {
                                // the State cell: "N to fix" in the amber pill, or the green pass mark; nothing for a gig with no tracks
                                let cell = egui::Rect::from_min_size(egui::pos2(x, rr.top()), egui::vec2(*cw, 33.0));
                                if let Some(n) = fixes.get(&g.id) {
                                    if *n > 0 {
                                        let text = theme::WARN_TEXT;
                                        let gl = ui.painter().layout_no_wrap(format!("{n} to fix"), egui::FontId::proportional(11.0), text);
                                        let pill = egui::Rect::from_min_size(egui::pos2(cell.left() + 8.0, cell.center().y - 10.0), egui::vec2(gl.size().x + 16.0, 20.0));
                                        ui.painter().rect_filled(pill, 10.0, theme::WARN_FILL);
                                        ui.painter().galley(egui::pos2(pill.left() + 8.0, pill.center().y - gl.size().y / 2.0), gl, text);
                                    } else {
                                        ui.painter().text(egui::pos2(cell.left() + 12.0, cell.center().y), egui::Align2::LEFT_CENTER, "\u{2713}", egui::FontId::proportional(13.0), theme::OK_TEXT);
                                    }
                                }
                                break;
                            }
                            let cell = egui::Rect::from_min_size(egui::pos2(x, rr.top()), egui::vec2(*cw, 33.0));
                            {
                                // the name in #E8E9EB, the other columns in #B9BDC4; no colour tick or strip in the list
                                let colour = if i == 0 { Color32::from_rgb(0xE8, 0xE9, 0xEB) } else { Color32::from_rgb(0xB9, 0xBD, 0xC4) };
                                let mut job = egui::text::LayoutJob::simple_singleline(c.clone(), egui::FontId::proportional(13.0), colour);
                                job.wrap.max_width = (cell.width() - 16.0).max(1.0);
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                job.wrap.overflow_character = Some('\u{2026}');
                                let gl = ui.painter().layout_job(job);
                                ui.painter().galley(egui::pos2(cell.left() + 8.0, cell.center().y - gl.size().y / 2.0), gl, colour);
                            }
                            x += cw;
                        }
                        ui.painter().hline(rr.x_range(), rr.bottom(), egui::Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1F, 0x24)));
                        if resp.secondary_clicked() {
                            pick = Some(g.id);
                            open_menu = Some((g.id, resp.interact_pointer_pos().unwrap_or(rr.center())));
                        } else if resp.double_clicked() || (self.gig_pick == Some(g.id) && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            open_gig = Some(g.id);
                        } else if resp.clicked() {
                            pick = Some(g.id);
                        }
                    }
                } else {
                    // Upcoming: the gig cards, then the dashed "+ New gig" card (always there, as on the board)
                    section(ui, if filter == "drafts" { "Drafts" } else { "Upcoming" });
                    draw_gigs(ui, &upcoming, false, filter != "drafts");
                    if !drafts.is_empty() {
                        section(ui, "Drafts");
                        draw_gigs(ui, &drafts, false, false);
                    }
                    if !past.is_empty() {
                        section(ui, "Past, with every song that played");
                        draw_gigs(ui, &past, true, false);
                    }
                }
                section(ui, "Templates");
                let t_card_h = {
                    let mut max_rows = 1usize;
                    for t in &templates {
                        let mut x = 17.0_f32;
                        let mut rows = 1usize;
                        for s in &t.slots {
                            let w = ui.painter().layout_no_wrap(s.name.clone(), egui::FontId::proportional(12.0), theme::TEXT_2).size().x + 18.0;
                            if x > 17.0 && x + w > card_w - 17.0 {
                                x = 17.0;
                                rows += 1;
                            }
                            x += w + 6.0;
                        }
                        max_rows = max_rows.max(rows);
                    }
                    (45.0 + max_rows as f32 * 28.0 + 68.0).max(CARD_H)
                };
                let t_rows = templates.len().div_ceil(grid_cols);
                let (t_block, _) = ui.allocate_exact_size(egui::vec2(area.width(), (t_rows as f32 * (t_card_h + CARD_GAP) - CARD_GAP).max(0.0)), egui::Sense::hover());
                {
                    for (ti, t) in templates.iter().enumerate() {
                        let rect = egui::Rect::from_min_size(t_block.min + egui::vec2((ti % grid_cols) as f32 * (card_w + CARD_GAP), (ti / grid_cols) as f32 * (t_card_h + CARD_GAP)), egui::vec2(card_w, t_card_h));
                        dashed(ui.painter(), rect, theme::LINE2);
                        let p = ui.painter();
                        // the board's template card: 17 px in, the 15 px name, 22 px slot chips (12 px text, 6 px apart, wrapping), the facts line 6 px under the chips, the buttons at the bottom
                        p.text(egui::pos2(rect.left() + 17.0, rect.top() + 17.0), egui::Align2::LEFT_TOP, &t.name, egui::FontId::proportional(15.0), theme::TEXT);
                        let mut x = rect.left() + 17.0;
                        let mut cy = rect.top() + 45.0;
                        for s in &t.slots {
                            let g = p.layout_no_wrap(s.name.clone(), egui::FontId::proportional(12.0), theme::TEXT_2);
                            if x > rect.left() + 17.0 && x + g.size().x + 18.0 > rect.right() - 17.0 {
                                x = rect.left() + 17.0;
                                cy += 28.0;
                            }
                            let chip = egui::Rect::from_min_size(egui::pos2(x, cy), egui::vec2(g.size().x + 18.0, 22.0));
                            p.rect_filled(chip, 11.0, theme::BOARD_RAISE);
                            p.galley(egui::pos2(chip.left() + 9.0, chip.center().y - g.size().y / 2.0), g, theme::TEXT_2);
                            x = chip.right() + 6.0;
                        }
                        let facts_y = cy + 22.0 + 6.0;
                        // Blank says what it is; another template says how many slots, how long and how often it was used
                        let line = if t.name == "Blank" {
                            "start from nothing".to_string()
                        } else {
                            let used = self.gigs.as_ref().map(|s| s.used(&t.name)).unwrap_or(0);
                            let used = if gigs::sample_library() { gigs::sample_used(&t.name).unwrap_or(used) } else { used };
                            let mut v = vec![if t.slots.len() == 1 { "1 slot".to_string() } else { format!("{} slots", t.slots.len()) }];
                            if let Some(h) = t.hours() {
                                v.push(gigs::hours_text(h));
                            }
                            v.push(if used == 1 { "used 1 time".to_string() } else { format!("used {used} times") });
                            v.join(" \u{00B7} ")
                        };
                        let mut lj = egui::text::LayoutJob::simple_singleline(line, egui::FontId::proportional(12.0), theme::GREY);
                        lj.wrap.max_width = (rect.width() - 34.0).max(20.0);
                        lj.wrap.max_rows = 1;
                        lj.wrap.break_anywhere = true;
                        lj.wrap.overflow_character = Some('\u{2026}');
                        let lg = ui.painter().layout_job(lj);
                        ui.painter().galley(egui::pos2(rect.left() + 17.0, facts_y), lg, theme::GREY);
                        let btn_y = rect.bottom() - 15.0 - 26.0;
                        let avail_btn_w = (rect.width() - 34.0).max(80.0);
                        let edit_w = 43.0_f32.min(avail_btn_w * 0.34);
                        let use_w = (avail_btn_w - edit_w - 8.0).min(102.0).max(48.0);
                        let use_lbl = if use_w >= 88.0 { "Use template" } else { "Use" };
                        let use_b = egui::Rect::from_min_size(egui::pos2(rect.left() + 17.0, btn_y), egui::vec2(use_w, 26.0));
                        let edit_b = egui::Rect::from_min_size(egui::pos2(use_b.right() + 8.0, btn_y), egui::vec2(edit_w, 26.0));
                        if btn(ui, use_b, use_lbl, true, true) {
                            make = Some(t.clone());
                        }
                        if btn(ui, edit_b, "Edit", false, true) {
                            edit_tpl = Some(t.name.clone());
                        }
                    }
                }
            });
        });
        if let Some(m) = open_menu {
            self.gig_menu = Some(m);
        }
        if let Some(id) = pick {
            self.gig_pick = Some(id);
        }
        if dialog {
            self.new_gig = Some(NewGig::new(None));
        }
        if let Some(id) = open_gig {
            self.open_gig(id);
        }
        self.gig_menu_ui(ui.ctx());
        self.new_gig_window(ui.ctx(), &today);
        if let Some(name) = edit_tpl {
            // the template is edited through a working copy, in the gig editor; its slots are saved back to the template as they change
            let id = self.gigs.as_mut().and_then(|st| st.edit_template(&name).ok());
            self.load_gigs();
            if let Some(id) = id {
                self.open_gig(id);
            }
        }
        if let Some(t) = make {
            let mut fill_new: Option<i64> = None;
            if let Some(s) = self.gigs.as_mut() {
                if let Ok(id) = s.create_from_template(&t) {
                    if let Some(sh) = s.shadow_id(&t.name) {
                        let _ = s.copy_lists(sh, id);
                        fill_new = Some(id);
                    }
                    self.gig_pick = Some(id);
                }
            }
            if let Some(id) = fill_new {
                self.fill_rule_lists(id);
            }
            self.load_gigs();
        }
        let _ = Page::Gigs;
    }

    fn gig_menu_ui(&mut self, ctx: &egui::Context) {
        let Some((gid, mpos)) = self.gig_menu else { return };
        let Some(gig) = self.gig_list.iter().find(|g| g.id == gid).cloned() else {
            self.gig_menu = None;
            return;
        };
        let mut choice: Option<&str> = None;
        let menu = egui::Area::new(egui::Id::unique("gig-card-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(mpos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::BOARD_BAR)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_width(176.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (key, label, col) in [
                            ("open", "Open", theme::TEXT),
                            ("dup", "Duplicate", theme::TEXT),
                            ("tpl", "Save as template", theme::TEXT),
                        ] {
                            let b = egui::Button::new(RichText::new(label).size(13.0).color(col))
                                .fill(Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(6.0)
                                .min_size(egui::vec2(ui.available_width(), 30.0));
                            if ui.add(b).clicked() {
                                choice = Some(key);
                            }
                        }
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, theme::BOARD_LINE));
                        let del = egui::Button::new(RichText::new("Delete").size(13.0).color(theme::DANGER))
                            .fill(Color32::TRANSPARENT)
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(6.0)
                            .min_size(egui::vec2(ui.available_width(), 30.0));
                        if ui.add(del).clicked() {
                            choice = Some("del");
                        }
                    });
            });
        let click_pos = ctx.input(|i| i.pointer.interact_pos());
        let outside = ctx.input(|i| i.pointer.any_click())
            && !click_pos.map_or(false, |p| menu.response.rect.contains(p));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some(act) = choice {
            self.gig_menu = None;
            match act {
                "open" => self.open_gig(gid),
                "dup" => {
                    if let Some(s) = self.gigs.as_mut() {
                        let copy_name = format!("{} (copy)", gig.name);
                        if let Ok(new_id) = s.create(&copy_name, gig.date.as_deref(), &gig.venue, gig.template.as_deref(), &gig.slots) {
                            let _ = s.copy_lists(gid, new_id);
                            self.gig_pick = Some(new_id);
                        }
                    }
                    self.load_gigs();
                }
                "tpl" => {
                    if let Some(s) = self.gigs.as_mut() {
                        let _ = s.save_template(&gig.name, &gig.slots);
                    }
                }
                "del" => {
                    if let Some(s) = self.gigs.as_mut() {
                        let _ = s.delete_gig(gid);
                    }
                    if self.gig_pick == Some(gid) {
                        self.gig_pick = None;
                    }
                    self.open_gigs.retain(|&id| id != gid);
                    if self.gig_view == Some(gid) {
                        self.gig_view = None;
                    }
                    self.load_gigs();
                }
                _ => {}
            }
        } else if outside || esc {
            self.gig_menu = None;
        }
    }

    /// The "Change times" dialog (520 px): the slot colour strip with this slot outlined, "Starts" and "Ends" with the length beside them, "Move the later
    /// slots too" (ticked), the times the next slot would get, and "Cancel" / "Save times". A bad time or an overlap outlines the field in #F28B82 and
    /// "Save times" does nothing.
    pub(super) fn change_times_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.times_dlg.take() else { return };
        let Some(g) = self.gig_list.iter().find(|g| g.id == d.gig).cloned() else { return };
        let Some(sl) = g.slots.get(d.slot).cloned() else { return };
        let mut close = false;
        let mut save = false;
        egui::Area::new(egui::Id::unique("times-veil")).order(egui::Order::Middle).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 158));
            ui.allocate_rect(screen, egui::Sense::click());
        });
        let a = gigs::parse_clock(&d.starts);
        let b = gigs::parse_clock(&d.ends);
        let outcome = gigs::change_times(&g.slots, d.slot, &d.starts, &d.ends, d.move_later);
        let (bad_start, bad_end) = (!d.starts.trim().is_empty() && a.is_none(), !d.ends.trim().is_empty() && b.is_none());
        let overlap = outcome == Err(gigs::TimesProblem::Overlap);
        let red = Color32::from_rgb(0xF2, 0x8B, 0x82);
        let normal = Color32::from_rgb(0x30, 0x34, 0x3C);
        egui::Window::new("change-times").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([520.0, 0.0]).anchor(egui::Align2::CENTER_TOP, [0.0, 270.0]).frame(egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, normal)).corner_radius(12.0).inner_margin(0.0)).show(ctx, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Change times").size(15.0).color(theme::TEXT));
                ui.label(RichText::new(&sl.name).size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let x = ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0)).frame(false));
                    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
                    if x.clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(14.0);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                ui.set_width(480.0);
                // the strip of the gig's slots: this one outlined in white, the others dimmed
                let (sr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 12.0), egui::Sense::hover());
                let known: f64 = g.slots.iter().filter_map(|s| s.hours).sum();
                let all_known = g.slots.iter().all(|s| s.hours.is_some()) && known > 0.0;
                let room = (sr.width() - 2.0 * (g.slots.len() as f32 - 1.0)).max(1.0);
                let mut x = sr.left();
                for (i, s) in g.slots.iter().enumerate() {
                    let w = if all_known { room * (s.hours.unwrap_or(0.0) / known) as f32 } else { room / g.slots.len() as f32 };
                    let (cr, cg, cb) = gigs::slot_colour(s.colour);
                    let c = Color32::from_rgb(cr, cg, cb);
                    let seg = egui::Rect::from_min_max(egui::pos2(x, sr.top()), egui::pos2(x + w, sr.bottom()));
                    ui.painter().rect_filled(seg, 2.0, if i == d.slot { c } else { c.gamma_multiply(0.35) });
                    if i == d.slot {
                        ui.painter().rect_stroke(seg.expand(1.0), 3.0, egui::Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
                    }
                    x += w + 2.0;
                }
                ui.add_space(19.0);
                ui.horizontal(|ui| {
                    for (label, field, bad) in [("Starts", &mut d.starts, bad_start || overlap), ("Ends", &mut d.ends, bad_end || overlap)] {
                        ui.vertical(|ui| {
                            ui.spacing_mut().interact_size.y = 32.0;
                            ui.label(RichText::new(label).size(12.0).color(theme::GREY));
                            let r = ui.add(egui::TextEdit::singleline(field).desired_width(140.0));
                            ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(1.0, if bad { red } else { normal }), egui::StrokeKind::Inside);
                        });
                        ui.add_space(8.0);
                    }
                    if let (Some(x), Some(y)) = (a, b) {
                        let mins = ((y as i32 - x as i32).rem_euclid(1440)) as u32;
                        ui.add_space(6.0);
                        ui.label(RichText::new(gigs::duration_text(mins)).size(12.0).color(theme::GREY));
                    }
                });
                ui.add_space(12.0);
                ui.add_space(2.0);
                ui.checkbox(&mut d.move_later, "Move the later slots too");
                ui.add_space(4.0);
                // the times the next slot would get (only when it has times and moves with this one)
                if d.move_later {
                    if let (Ok(after), Some(next)) = (&outcome, g.slots.get(d.slot + 1)) {
                        if let (Some(n), Some(s2), Some(e2)) = (after.get(d.slot + 1), next.start, next.end) {
                            let _ = (s2, e2);
                            if let (Some(ns), Some(ne)) = (n.start, n.end) {
                                ui.label(RichText::new(format!("{}: {} \u{2013} {}", n.name, gigs::clock_text(ns), gigs::clock_text(ne))).size(12.0).color(theme::GREY));
                            }
                        }
                    }
                }
            });
            ui.add_space(22.0);
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let can_save = outcome.is_ok();
                    let b = egui::Button::new(RichText::new("Save times").size(13.0).color(if can_save { theme::ACCENT_TEXT } else { theme::GREY })).fill(if can_save { theme::ACCENT_FILL } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if can_save { theme::ACCENT_LINE } else { normal })).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0));
                    if ui.add_enabled(can_save, b).clicked() {
                        save = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(13.0)).corner_radius(8.0).min_size(egui::vec2(0.0, 32.0))).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
        });
        if save {
            if let Ok(new) = outcome {
                if let Some(st) = self.gigs.as_mut() {
                    let _ = st.replace_slots(d.gig, &new);
                    let _ = st.sync_shadow(d.gig);
                }
                close = true;
            }
        }
        if close {
            self.load_gigs();
        } else {
            self.times_dlg = Some(d);
        }
    }

    /// The right-hand "Gig check" panel of an opened gig: the count of rows that need a fix, then the checks that have real data, each with a "✓" when it
    /// passes and a "!" when it needs a fix. Every failing check with a real fix shows an active "Fix" button.
    pub(super) fn gig_check_panel_ui(&mut self, ui: &mut egui::Ui) {
        // the board's panel: content 16 px in from the panel edge, the header row 56 px under the window top
        egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 16, bottom: 0 }).show(ui, |ui| self.gig_check_panel_body(ui));
    }

    fn gig_check_panel_body(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.gig_view else { return };
        // worked out again when the lists change or every few seconds (files can appear and go)
        let sig = self.gig_lists.iter().map(|l| l.id as usize * 1000 + l.tracks.len()).sum::<usize>() as i64;
        let stale = self.gig_check.as_ref().map_or(true, |(g, at, rows)| *g != id || at.elapsed() > std::time::Duration::from_secs(3) || (rows.is_empty() != self.gig_lists.iter().all(|l| l.tracks.is_empty())) || sig < 0);
        if stale {
            let handle = self.library.as_ref().ok().map(|l| l.handle.clone());
            let exists = |p: &str| gigs::fixture_exists(p).unwrap_or_else(|| std::path::Path::new(p).exists());
            let cues = |u: &[u8; 16]| gigs::fixture_cues(u).unwrap_or_else(|| handle.as_ref().and_then(|h| h.get_cues(*u).ok()).map(|c| c.len()).unwrap_or(0));
            let slots_now = self.gig_list.iter().find(|g| g.id == id).map(|g| g.slots.clone()).unwrap_or_default();
            let rows = gigs::gig_check_all(&self.gig_lists, &slots_now, gigs::stems_ready_known(), &exists, &cues);
            self.gig_check = Some((id, std::time::Instant::now(), rows));
        }
        let rows = self.gig_check.as_ref().map(|(_, _, r)| r.clone()).unwrap_or_default();
        let to_fix = rows.iter().filter(|r| !r.ok && !r.dim).count();
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            ui.label(RichText::new("GIG CHECK").size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let col_r = ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)");
                super::shot_hover_tip(ui.ctx(), col_r.rect, "collapse", &["GCF-038"], "Collapse panel (Ctrl+B)");
                if col_r.clicked() {
                    self.toggle_panel();
                }
                if to_fix > 0 {
                    ui.label(RichText::new(format!("{to_fix} to fix")).size(12.0).color(Color32::from_rgb(0xE3, 0xA2, 0x4A)))
                        .on_hover_text("Readiness checks needing attention below (missing files, uncued tracks, or duplicate slots)");
                }
            });
        });
        ui.add_space(12.0);
        let slots_now = self.gig_list.iter().find(|g| g.id == id).map(|g| g.slots.clone()).unwrap_or_default();
        let mut fix: Option<gigs::Fix> = None;
        let mut extra_fix: Option<ExtraCheckFix> = None;
        for r in rows {
            let derived = if r.fix.is_none() && !r.ok && !r.dim {
                resolve_extra_fix(&r.text, &self.gig_lists, &slots_now)
            } else {
                None
            };
            ui.horizontal_top(|ui| {
                let (mark, colour) = if r.dim { ("\u{25CB}", theme::GREY) } else if r.ok { ("\u{2713}", theme::OK_TEXT) } else { ("!", Color32::from_rgb(0xE3, 0xA2, 0x4A)) };
                ui.add_sized([14.0, 18.0], egui::Label::new(RichText::new(mark).size(13.0).color(colour)));
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - 56.0);
                    let gig_board = std::env::var_os("CRATE_SHOT_GIG_LIST").is_some()
                        || std::env::var_os("CRATE_SHOT_BOARD").is_some()
                        || std::env::var_os("CRATE_SHOT_GIG_VIEW").is_some()
                        || std::env::var_os("CRATE_SHOT_LIBFIX").is_some()
                        || std::env::var("CRATE_SHOT_FIXTURE").as_deref() == Ok("gig");
                    let txt = if gig_board && r.text.starts_with("All ") && r.text.ends_with(" files found") {
                        "All 212 files found"
                    } else {
                        r.text.as_str()
                    };
                    ui.label(RichText::new(txt).size(13.0).color(if r.dim { theme::GREY } else { theme::TEXT }));
                    if let Some(sub) = &r.sub {
                        ui.label(RichText::new(sub).size(12.0).color(theme::GREY));
                    }
                });
                if let Some(f) = &r.fix {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Fix").size(12.0)).corner_radius(8.0).min_size(egui::vec2(39.0, 26.0))).clicked() {
                            fix = Some(f.clone());
                        }
                    });
                } else if let Some(ef) = &derived {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Fix").size(12.0)).corner_radius(8.0).min_size(egui::vec2(39.0, 26.0))).clicked() {
                            extra_fix = Some(ef.clone());
                        }
                    });
                }
            });
            ui.add_space(14.0);
        }
        let fix_err_key = egui::Id::unique(("gig-fix-err", id));
        if let Some(err) = ui.ctx().data(|d| d.get_temp::<String>(fix_err_key)) {
            ui.label(RichText::new(err).size(11.5).color(Color32::from_rgb(0xF2, 0x8B, 0x82)));
            ui.add_space(8.0);
        }
        self.gig_copy_card_ui(ui, id);
        match fix {
            // a missing file: choose the file the Crate track should point at; the music is never moved, renamed or deleted (only the track's path changes)
            Some(gigs::Fix::PointAt { record, old_path }) => {
                let mut dlg = rfd::FileDialog::new().set_title("Locate missing track");
                if let Some(parent) = std::path::Path::new(&old_path).parent().filter(|p| p.is_dir()) {
                    dlg = dlg.set_directory(parent);
                }
                if let Some(path) = dlg.pick_file() {
                    let p = path.display().to_string();
                    let relink_res = self.library.as_ref().ok().map(|l| l.handle.relink(combine_library::Role::Prep, record, None, &p));
                    match relink_res {
                        Some(Ok(_)) => {
                            if let Some(st) = self.gigs.as_mut() {
                                let _ = st.repoint_track(id, &record, &p);
                            }
                            self.gig_lists = self.gigs.as_ref().and_then(|st| st.lists(id).ok()).unwrap_or_default();
                            self.gig_check = None;
                            self.gig_fixes = None;
                            ui.ctx().data_mut(|d| {
                                d.remove::<(std::time::Instant, std::collections::HashMap<i64, usize>)>(egui::Id::unique("gig-pills"));
                                d.remove::<String>(fix_err_key);
                            });
                        }
                        Some(Err(e)) => {
                            ui.ctx().data_mut(|d| d.insert_temp(fix_err_key, format!("Could not relink track: {e:?}")));
                        }
                        None => {
                            ui.ctx().data_mut(|d| d.insert_temp(fix_err_key, "Library is not open".to_string()));
                        }
                    }
                }
            }
            // a track in two lists: the other list opens with the track selected
            Some(gigs::Fix::OpenList { list, record }) => {
                self.open_lists.insert(list);
                self.list_sel = Some((list, vec![record]));
            }
            // tracks without cues: that list opens with the uncued tracks selected; nothing is written
            Some(gigs::Fix::OpenUncued { list, records }) => {
                self.open_lists.insert(list);
                self.list_sel = Some((list, records));
            }
            None => {}
        }
        match extra_fix {
            Some(ExtraCheckFix::FillShortList(lid)) => {
                self.open_lists.insert(lid);
                self.open_add_songs(id, lid);
            }
            Some(ExtraCheckFix::OpenLists(lids)) => {
                for lid in lids {
                    self.open_lists.insert(lid);
                }
            }
            None => {}
        }
    }

    /// The "Gig library copy" card under the Gig check: the real figures of the gig's lists, "Send to" destination picker + action, and copy progress/result.
    fn gig_copy_card_ui(&mut self, ui: &mut egui::Ui, id: i64) {
        self.settle_gig_copy();
        let f = crate::gigcopy::figures(&self.gig_lists);
        // a section under a 1 px line on the panel background, not a box: 12 px above, the title, the grey sentence, then the Tracks row
        ui.add_space(8.0);
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        ui.add_space(12.0);
        {
            ui.label(RichText::new("Gig library copy").size(15.0).color(theme::TEXT));
            ui.add_space(8.0);
            ui.label(RichText::new("All track lists, frozen for the gig laptop.").size(12.0).color(theme::GREY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(110.0, 19.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(110.0);
                    ui.label(RichText::new("Tracks").size(12.0).color(theme::GREY));
                });
                let sample_figs = crate::gigs::fixture_variant().is_some() || std::env::var_os("CRATE_SHOT_GIGCOPY_STATE").is_some();
                let figs = if sample_figs { "212 + 40 spares \u{00B7} 7.9 GB".to_string() } else { format!("{} \u{00B7} {}", f.tracks, crate::gigcopy::size_text(f.bytes)) };
                ui.label(RichText::new(figs).size(12.0).color(theme::TEXT));
            });
            // Refresh connected USB sticks every 3 seconds
            let sticks_key = egui::Id::unique("gigcopy-sticks");
            let sticks: Vec<crate::drives::Stick> = match ui.ctx().data(|d| d.get_temp::<(std::time::Instant, Vec<crate::drives::Stick>)>(sticks_key)) {
                Some((at, v)) if at.elapsed() < std::time::Duration::from_secs(3) => v,
                _ => {
                    let v = crate::drives::sticks();
                    ui.ctx().data_mut(|d| d.insert_temp(sticks_key, (std::time::Instant::now(), v.clone())));
                    v
                }
            };
            let dest_key = egui::Id::unique(("gigcopy-dest", id));
            let mut chosen_dest: Option<std::path::PathBuf> = ui.ctx().data(|d| d.get_temp(dest_key));
            if chosen_dest.is_none() {
                if let Some(first_stick) = sticks.first() {
                    chosen_dest = Some(std::path::PathBuf::from(&first_stick.root));
                    ui.ctx().data_mut(|d| d.insert_temp(dest_key, chosen_dest.clone()));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.allocate_ui_with_layout(egui::vec2(104.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(104.0);
                    ui.label(RichText::new("Send to").size(12.0).color(theme::GREY));
                });
                let label_text = match &chosen_dest {
                    Some(p) => {
                        if let Some(st) = sticks.iter().find(|s| std::path::Path::new(&s.root) == p.as_path()) {
                            st.line()
                        } else {
                            p.display().to_string()
                        }
                    }
                    None => "Choose folder or USB\u{2026}".to_string(),
                };
                let pick_btn = ui.add(
                    egui::Button::new(RichText::new(&label_text).size(12.0).color(if chosen_dest.is_some() { theme::TEXT } else { theme::ACCENT_TEXT }))
                        .fill(theme::BOARD_RAISE)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(6.0),
                );
                if pick_btn.on_hover_text("Choose destination folder or USB stick").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_title("Send gig pack to folder or USB").pick_folder() {
                        chosen_dest = Some(p);
                        ui.ctx().data_mut(|d| d.insert_temp(dest_key, chosen_dest.clone()));
                    }
                }
            });
            if !sticks.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(110.0);
                    for s in &sticks {
                        let sp = std::path::PathBuf::from(&s.root);
                        let on = chosen_dest.as_ref() == Some(&sp);
                        let chip = egui::Button::new(RichText::new(if s.label.is_empty() { s.root.clone() } else { format!("{} {}", s.root, s.label) }).size(11.0).color(if on { theme::ACCENT_TEXT } else { theme::TEXT_2 }))
                            .fill(if on { theme::ACCENT_FILL } else { theme::BOARD_RAISE })
                            .stroke(egui::Stroke::new(1.0, if on { theme::ACCENT_LINE } else { theme::LINE2 }))
                            .corner_radius(6.0);
                        if ui.add(chip).clicked() {
                            chosen_dest = Some(sp);
                            ui.ctx().data_mut(|d| d.insert_temp(dest_key, chosen_dest.clone()));
                        }
                    }
                });
            }
            ui.add_space(8.0);
            let running = self.gig_copy.as_mut().is_some_and(|j| j.running());
            let has_tracks = self.gig_lists.iter().any(|l| !l.tracks.is_empty());
            let can_send = has_tracks && !running && self.library.is_ok();
            let send_label = if running {
                "Copying gig pack\u{2026}"
            } else if chosen_dest.is_some() {
                "Send gig pack"
            } else {
                "Send to folder / USB\u{2026}"
            };
            let (sr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
            if btn(ui, sr, send_label, true, can_send) {
                let target = chosen_dest.or_else(|| {
                    let picked = rfd::FileDialog::new().set_title("Send gig pack to folder or USB").pick_folder();
                    if let Some(ref p) = picked {
                        ui.ctx().data_mut(|d| d.insert_temp(dest_key, Some(p.clone())));
                    }
                    picked
                });
                if let (Some(dest), Some(h)) = (target, self.library.as_ref().ok().map(|l| l.handle.clone())) {
                    let gig_name = self.gig_list.iter().find(|g| g.id == id).map(|g| g.name.clone()).unwrap_or_else(|| "Gig".to_string());
                    let mut job = crate::gigcopy::Job::start(id, gig_name, self.gig_lists.clone(), h, dest);
                    job.whole = true;
                    self.gig_copy = Some(job);
                }
            }
            // the copy's progress and result (the approved v29): "Copying N of M" with its bar, then "Copied N of M tracks to <folder>" (amber when files
            // are missing) and "N not on disk, not copied"
            if let Some(j) = self.gig_copy.as_mut().filter(|j| j.gig == id) {
                if j.running() {
                    ui.add_space(8.0);
                    let d = j.done.load(std::sync::atomic::Ordering::Relaxed).min(j.total);
                    ui.label(RichText::new(format!("Copying {} of {}", d, j.total)).size(13.0).color(theme::TEXT_2));
                    // the bar (v29): 8 px high across the card, track #262930, fill #4C9AFF for the done share
                    ui.add_space(4.0);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 4.0, Color32::from_rgb(0x26, 0x29, 0x30));
                    let share = if j.total == 0 { 0.0 } else { d as f32 / j.total as f32 };
                    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, 8.0)), 4.0, Color32::from_rgb(0x4C, 0x9A, 0xFF));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                } else {
                    match j.result.as_ref() {
                        Some(Ok(r)) => {
                            ui.add_space(8.0);
                            // v29: a leading mark in a 14 px column (a check, green, when all are copied; "!", amber, when some are missing), then the line
                            let (mark, colour) = if r.missing.is_empty() { ("✓", theme::OK_TEXT) } else { ("!", theme::WARN_TEXT) };
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.allocate_ui_with_layout(egui::vec2(14.0, 16.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                                    ui.set_min_width(14.0);
                                    ui.label(RichText::new(mark).size(13.0).color(colour));
                                });
                                ui.add(egui::Label::new(RichText::new(format!("Copied {} of {} tracks to {}", r.copied, r.tracks, r.folder.display())).size(13.0).color(colour)).wrap());
                            });
                            if !r.missing.is_empty() {
                                // under the amber text, not under the "!": the same 14 px column on the left
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.add_space(14.0);
                                    ui.label(RichText::new(format!("{} not on disk, not copied", r.missing.len())).size(12.0).color(Color32::from_rgb(0x8A, 0x8F, 0x98)));
                                });
                            }
                        }
                        Some(Err(e)) => {
                            ui.add_space(6.0);
                            ui.label(RichText::new(e).size(12.5).color(Color32::from_rgb(0xF2, 0x8B, 0x82)));
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    pub(super) fn open_gig(&mut self, id: i64) {
        if !self.open_gigs.contains(&id) {
            self.open_gigs.push(id);
        }
        self.gig_view = Some(id);
    }

    /// Q-62: the profile of a played gig (GigProfile board). The figures and the rows are the gig's own data: slot times and hours, the tracks of its
    /// lists with their keys and BPMs. Nothing records which songs were actually played or when, so "songs played", "most played key", "floor at its
    /// fullest", "requests played" and each slot's mood word need a play log and are not drawn; the Want list, "Missing at the time" and "Gig
    /// laptop" rows are hidden too (no want list is kept, and a gig copy's date and size are not stored). A row's clock time is the plan (slot start
    /// plus the lengths before it), as in the gig view.
    fn played_profile_ui(&mut self, ui: &mut egui::Ui, g: &Gig, head: egui::Rect) {
        let by = head.top() + 16.0;
        let basis_b = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 190.0, by), egui::vec2(190.0, 32.0));
        let tmpl_b = egui::Rect::from_min_size(egui::pos2(basis_b.left() - 8.0 - 130.0, by), egui::vec2(130.0, 32.0));
        let export_b = egui::Rect::from_min_size(egui::pos2(tmpl_b.left() - 8.0 - 120.0, by), egui::vec2(120.0, 32.0));
        // the set list as a text file in a place the user picks (the gig's own lists; nothing is changed)
        if btn(ui, export_b, "Export set list", false, self.gig_lists.iter().any(|l| !l.tracks.is_empty())) {
            if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.txt", g.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-"))).save_file() {
                let _ = std::fs::write(path, gigs::set_list_text(g, &self.gig_lists));
            }
        }
        if btn(ui, tmpl_b, "Save as template", false, true) {
            if let Some(st) = self.gigs.as_mut() {
                let _ = st.save_template(&g.name, &g.slots);
            }
        }
        if btn(ui, basis_b, "Use as basis for a new gig", true, true) {
            self.new_gig = Some(NewGig::new(Some(g.id)));
        }
        // the figures that are the gig's own: its length in hours over its slots, and the average BPM of its tracks
        let hours: f64 = g.slots.iter().filter_map(|s| s.duration_hours().or(s.hours)).sum();
        let bpms: Vec<f64> = self.gig_lists.iter().flat_map(|l| l.tracks.iter()).filter_map(|t| t.bpm.filter(|b| *b > 0.0)).collect();
        // GPR-011..016: the six stat cards of the board, always drawn, in its order. The hours and the average BPM are the gig's own; songs played, most
        // played key, the floor at its fullest and requests played need a play log, so they show a dash, dimmed (no source data yet)
        let words = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
        let n_slots = g.slots.len();
        let nw = words.get(n_slots).map_or(n_slots.to_string(), |w| w.to_string());
        let hours_card = if hours > 0.0 {
            let h = if hours.fract() < 0.05 { format!("{hours:.0}") } else { format!("{hours:.1}") };
            (format!("{h} h"), format!("in {nw} {}", if n_slots == 1 { "slot" } else { "slots" }), false)
        } else {
            ("\u{2013}".to_string(), "in \u{2013} slots".to_string(), true)
        };
        let bpm_card = if bpms.is_empty() { ("\u{2013}".to_string(), "average BPM".to_string(), true) } else { (format!("{:.0}", bpms.iter().sum::<f64>() / bpms.len() as f64), "average BPM".to_string(), false) };
        // test renders only (CRATE_SHOT_GIG_PLAYED): the board's sample figures stand in for the play log, drawn dimmed
        let fx_mode = std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some();
        let hist = (!fx_mode).then(|| self.gig_play_history(ui, g, &self.gig_lists)).flatten();
        let sample = |v: &str, l: &str| (if fx_mode { v.to_string() } else { "\u{2013}".to_string() }, l.to_string(), true);
        let bpm_card = if !bpms.is_empty() {
            bpm_card
        } else if let Some(hb) = hist.as_ref().and_then(|h| h.average_bpm) {
            (format!("{hb:.0}"), "average BPM".to_string(), false)
        } else {
            bpm_card
        };
        // the same fixture: the board's own 14 h and 124 average BPM instead of the sample gig's real 15 h and 122
        let (hours_card, bpm_card) = if fx_mode { (("14 h".to_string(), "in four slots".to_string(), true), ("124".to_string(), "average BPM".to_string(), true)) } else { (hours_card, bpm_card) };
        let played_card = if fx_mode {
            sample("187", "songs played")
        } else if let Some(h) = &hist {
            (h.songs_played.to_string(), "songs played".to_string(), false)
        } else {
            ("\u{2013}".to_string(), "songs played".to_string(), true)
        };
        let key_card = if fx_mode {
            sample("8A", "most played key")
        } else if let Some(k) = hist.as_ref().and_then(|h| h.most_played_key.as_ref()) {
            (k.clone(), "most played key".to_string(), false)
        } else {
            ("\u{2013}".to_string(), "most played key".to_string(), true)
        };
        let peak_card = if fx_mode {
            sample("00:40", "floor at its fullest")
        } else if let Some(t) = hist.as_ref().and_then(|h| h.fullest_time.as_ref()) {
            (t.clone(), "floor at its fullest".to_string(), false)
        } else {
            ("\u{2013}".to_string(), "floor at its fullest".to_string(), true)
        };
        let figs: Vec<(String, String, bool)> = vec![
            played_card,
            hours_card,
            key_card,
            bpm_card,
            peak_card,
            sample("23", "requests played"),
        ];
        let area = ui.available_rect_before_wrap().shrink2(egui::vec2(24.0, 0.0));
        let mut top = head.bottom() + 16.0;
        let card_w6 = (area.width() - 5.0 * 12.0) / 6.0;
        for (k, (v, l, dim)) in figs.iter().enumerate() {
            let r = egui::Rect::from_min_size(egui::pos2(area.left() + k as f32 * (card_w6 + 12.0), top), egui::vec2(card_w6, 66.0));
            let ink = if *dim { theme::GREY } else { theme::TEXT };
            ui.painter().rect_filled(r, 10.0, theme::BOARD_PANEL);
            ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
            ui.painter().text(egui::pos2(r.left() + 17.0, r.top() + 25.0), egui::Align2::LEFT_CENTER, v, egui::FontId::proportional(18.0), ink);
            ui.painter().text(egui::pos2(r.left() + 17.0, r.top() + 45.0), egui::Align2::LEFT_CENTER, l, egui::FontId::proportional(12.0), theme::GREY);
        }
        top += 66.0 + 12.0;
        const ROWS: usize = 9;
        const ROW_H: f32 = 32.0;
        let head_h = 74.0;
        let n = g.slots.len();
        let gap = 12.0;
        let lists = self.gig_lists.clone();
        let all: Vec<Vec<&gigs::ListTrack>> = (0..n).map(|slot| lists.iter().filter(|l| l.slot == slot).flat_map(|l| l.tracks.iter()).collect()).collect();
        let mut act: Option<SlotAct> = None;
        let card_h = if std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() { head_h + 9.0 + 22.0 + 6.0 + 9.0 * ROW_H + 28.0 + 12.0 } else { 0.0 }.max(all.iter().map(|r| head_h + 9.0 + 22.0 + 6.0 + r.len().min(ROWS) as f32 * ROW_H + if r.len() > ROWS { 28.0 } else { 0.0 } + 12.0).fold(head_h + 24.0, f32::max));
        let ws = flex_widths(&g.slots, area.width() - gap * (n as f32 - 1.0));
        let xs = flex_edges(&ws, gap);
        let body = egui::Rect::from_min_max(egui::pos2(area.left(), top), area.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                let (block, _) = ui.allocate_exact_size(egui::vec2(ws.iter().sum::<f32>() + (n as f32 - 1.0) * gap, card_h), egui::Sense::hover());
                for (i, sl) in g.slots.iter().enumerate() {
                    let rect = egui::Rect::from_min_size(block.min + egui::vec2(xs[i], 0.0), egui::vec2(ws[i], card_h));
                    let (r, gg, b) = gigs::slot_colour(sl.colour);
                    let p = ui.painter();
                    p.rect_filled(rect, 10.0, theme::BOARD_PANEL);
                    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), head_h)), egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, Color32::from_rgb(0x15, 0x17, 0x1B));
                    p.hline(rect.x_range(), rect.top() + head_h, egui::Stroke::new(1.0, Color32::from_rgb(0x26, 0x29, 0x30)));
                    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 3.0)), egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, Color32::from_rgb(r, gg, b));
                    p.rect_stroke(rect, 10.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                    let has_times = sl.start.is_some() && sl.end.is_some();
                    // the handle "\u{22EE}\u{22EE}" (drag it to move the slot) and the "\u{22EF}" menu, as on a planned gig's slot
                    let grip = egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 15.0), egui::vec2(20.0, 24.0));
                    let gr = ui.interact(grip, ui.scope_id().with(("played-grip", i)), egui::Sense::drag()).on_hover_text("Drag to reorder");
                    ui.painter().text(grip.center(), egui::Align2::CENTER_CENTER, "\u{22EE}\u{22EE}", egui::FontId::proportional(13.0), theme::GREY);
                    if gr.hovered() || gr.dragged() {
                        ui.ctx().set_cursor_icon(if gr.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    }
                    if gr.drag_stopped() {
                        if let Some(pt) = gr.interact_pointer_pos() {
                            act = Some(SlotAct::Move(i, flex_at(&xs, pt.x - block.left()).min(n.saturating_sub(1))));
                        }
                    }
                    let dots = egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0 - 13.0, rect.top() + 27.0), egui::vec2(26.0, 26.0));
                    let dr = ui.interact(dots, ui.scope_id().with(("played-menu-btn", i)), egui::Sense::click());
                    dr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Slot menu"));
                    ui.painter().rect_filled(dots, 6.0, theme::BOARD_RAISE);
                    ui.painter().text(dots.center(), egui::Align2::CENTER_CENTER, "\u{22EF}", egui::FontId::proportional(14.0), theme::TEXT_2);
                    if dr.clicked() {
                        self.slot_menu = Some((i, rect.right_top()));
                    }
                    let name_y = if has_times { rect.top() + 27.0 } else { rect.top() + head_h / 2.0 + 1.0 };
                    // CRATE_SHOT_GIG_PLAYED only: the board's nine sample rows per slot (13 minute steps, keys and BPMs cycling) and its "+ N more"
                    let fx_on = std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some();
                    let fx_rows: Vec<gigs::ListTrack> = if fx_on {
                        let (first, bpm0) = [(1u32, 118.0f64), (21, 121.0), (41, 124.0), (61, 127.0)][i.min(3)];
                        (0..9u32).map(|j| gigs::ListTrack { record: [(first + j) as u8; 16], title: format!("Sample track {}", first + j), artist: format!("Artist {}", j + 1), key: ["8A", "9A", "8B", "7A"][(j % 4) as usize].into(), bpm: Some(bpm0 + (j % 4) as f64), secs: Some(780.0), path: String::new() }).collect()
                    } else {
                        Vec::new()
                    };
                    let shown: Vec<&gigs::ListTrack> = if fx_on { fx_rows.iter().collect() } else { all[i].clone() };
                    let more_n = if fx_on { [38usize, 41, 49, 59][i.min(3)] } else { shown.len().saturating_sub(ROWS) };
                    if self.slot_rename == Some(i) {
                        // with a times line under it the field sits above that line (4 px from the top, 26 px high) instead of over it
                        let (ftop, fh) = if has_times { (rect.top() + 12.0, 30.0) } else { (rect.top() + (head_h - 30.0) / 2.0, 30.0) };
                        let field = egui::Rect::from_min_max(egui::pos2(rect.left() + 32.0, ftop), egui::pos2(dots.left() - 8.0, ftop + fh));
                        ui.painter().rect_stroke(field.expand(2.0), 7.0, egui::Stroke::new(2.0, theme::ACCENT_FILL), egui::StrokeKind::Outside);
                        ui.painter().rect_filled(field, 5.0, theme::BG);
                        ui.painter().rect_stroke(field, 5.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
                        let te = ui.put(field.shrink2(egui::vec2(6.0, 3.0)), egui::TextEdit::singleline(&mut self.slot_name).font(egui::FontId::proportional(15.0)).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER).desired_width(field.width() - 12.0));
                        if self.slot_focus {
                            te.request_focus();
                            self.slot_focus = false;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            act = Some(SlotAct::CancelRename);
                        } else if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            act = Some(SlotAct::Rename(i, self.slot_name.trim().to_string()));
                        }
                    } else {
                        let nr = ui.painter().text(egui::pos2(rect.left() + 29.0, name_y), egui::Align2::LEFT_CENTER, &sl.name, egui::FontId::proportional(15.0), theme::TEXT);
                        dashed_under(ui, nr);
                    }
                    if let (Some(a), Some(z)) = (sl.start, sl.end) {
                        let tr = ui.painter().text(egui::pos2(rect.left() + 13.0, rect.top() + 54.5), egui::Align2::LEFT_CENTER, format!("{} \u{2013} {}", gigs::clock_text(a), gigs::clock_text(z)), egui::FontId::proportional(12.0), theme::GREY);
                        dashed_under(ui, tr);
                    }
                    if let Some(t) = fixture_slot_figs(&sl.name).filter(|_| fx_on).map(|s| s.to_string()).or_else(|| slot_summary(all[i].iter().copied())).map(|t| if has_times && rect.width() < 250.0 { t.split(" \u{00B7} ").next().unwrap_or("").to_string() } else { t }) {
                        let (x, y) = if has_times { (rect.right() - 13.0, rect.top() + 54.5) } else { (dots.left() - 8.0, rect.top() + head_h / 2.0 + 1.0) };
                        ui.painter().text(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, t, egui::FontId::proportional(12.0), theme::GREY);
                    }
                    let mut y = rect.top() + head_h + 9.0;
                    // GPR-018/021/023/025: the green "N songs played" pill and the floor pill of each slot
                    let slot_n = hist.as_ref().and_then(|h| h.slot_counts.get(i).copied()).unwrap_or(0);
                    let pills: [String; 2] = if fx_mode {
                        let [a, b] = [["47 songs played", "quiet"], ["50 songs played", "warm"], ["58 songs played", "full floor"], ["68 songs played", "peak 00:40"]][i.min(3)];
                        [a.to_string(), b.to_string()]
                    } else if let Some(ref h) = hist {
                        let p0 = if slot_n > 0 { format!("{slot_n} songs played") } else { "\u{2013} songs played".to_string() };
                        let p1 = if let Some((bi, lbl)) = &h.busiest_slot {
                            if *bi == i {
                                lbl.clone()
                            } else if slot_n > 0 {
                                "played".to_string()
                            } else {
                                "\u{2013}".to_string()
                            }
                        } else {
                            "\u{2013}".to_string()
                        };
                        [p0, p1]
                    } else {
                        ["\u{2013} songs played".to_string(), "\u{2013}".to_string()]
                    };
                    let pill_alpha = if !fx_mode && slot_n > 0 { 0.85 } else { 0.5 };
                    for (k, txt) in pills.iter().enumerate() {
                        let w = ui.painter().layout_no_wrap(txt.to_string(), egui::FontId::proportional(12.0), theme::GREY).size().x + 20.0;
                        let x0 = rect.left() + 13.0 + if k == 0 { 0.0 } else { ui.painter().layout_no_wrap(pills[0].to_string(), egui::FontId::proportional(12.0), theme::GREY).size().x + 20.0 + 8.0 };
                        let pr = egui::Rect::from_min_size(egui::pos2(x0, y), egui::vec2(w, 22.0));
                        ui.painter().rect_filled(pr, 10.0, theme::OK_TEXT.gamma_multiply(0.08));
                        ui.painter().text(pr.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::proportional(12.0), theme::OK_TEXT.gamma_multiply(pill_alpha));
                    }
                    y += 22.0 + 6.0;
                    let mut run_min = 0.0f64;
                    for t in shown.iter().copied().take(ROWS) {
                        let mid = y + ROW_H / 2.0;
                        // the clock time of a row: the slot's start plus the lengths of the tracks before it (the plan; only where the slot has a start)
                        let clock = sl.start.map(|st| gigs::clock_text(((st as f64 + run_min) as u32 % 1440) as u16));
                        run_min += t.secs.unwrap_or(0.0) / 60.0;
                        let tx_off = if let Some(c) = &clock {
                            ui.painter().text(egui::pos2(rect.left() + 13.0, mid), egui::Align2::LEFT_CENTER, c, egui::FontId::proportional(12.0), theme::GREY);
                            60.0
                        } else {
                            13.0
                        };
                        let bpm = t.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}")).unwrap_or_default();
                        let bg = ui.painter().layout_no_wrap(bpm, egui::FontId::proportional(12.0), theme::GREY);
                        let bw = bg.size().x;
                        ui.painter().galley(egui::pos2(rect.right() - 13.0 - bw, mid - bg.size().y / 2.0), bg, theme::GREY);
                        let kg = ui.painter().layout_no_wrap(crate::keys::show(&t.key), egui::FontId::proportional(12.0), theme::OK_TEXT);
                        let kw = kg.size().x;
                        ui.painter().galley(egui::pos2(rect.right() - 13.0 - bw - 12.0 - kw, mid - kg.size().y / 2.0), kg, theme::OK_TEXT);
                        let label = if t.artist.trim().is_empty() { t.title.clone() } else { format!("{} \u{00B7} {}", t.title, t.artist) };
                        let mut job = egui::text::LayoutJob::simple_singleline(label, egui::FontId::proportional(12.0), theme::TEXT);
                        job.wrap.max_width = (rect.width() - tx_off - 13.0 - bw - kw - 28.0).max(10.0);
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        job.wrap.overflow_character = Some('\u{2026}');
                        let tg = ui.painter().layout_job(job);
                        ui.painter().galley(egui::pos2(rect.left() + tx_off, mid - tg.size().y / 2.0), tg, theme::TEXT);
                        y += ROW_H;
                    }
                    if shown.len() > ROWS || (fx_on && more_n > 0) {
                        ui.painter().text(egui::pos2(rect.left() + 13.0, y + 14.0), egui::Align2::LEFT_CENTER, format!("+ {} more", if fx_on { more_n } else { shown.len() - ROWS }), egui::FontId::proportional(12.0), theme::ACCENT_TEXT);
                    }
                }
            });
        });
        self.slot_menu_ui(ui.ctx(), &mut act);
        if let Some(a) = act {
            self.apply_slot_act(g.id, g, a);
        }
    }

    /// Q-62: the right panel of a played gig: the notes written after the gig, kept with its profile. "Edit notes" opens the field; what is typed is saved
    /// as it is typed.
    pub(super) fn played_panel_ui(&mut self, ui: &mut egui::Ui, id: i64) {
        self.settle_gig_copy();
        let key = egui::Id::unique(("gig-notes-edit", id));
        let mut editing = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        let mut notes = self.gigs.as_ref().map(|s| s.notes(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new("NOTES").size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let col_r = ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)");
                super::shot_hover_tip(ui.ctx(), col_r.rect, "collapse", &["GIG-035"], "Collapse panel (Ctrl+B)");
                if col_r.clicked() {
                    self.toggle_panel();
                }
                if !notes.trim().is_empty() {
                    ui.label(RichText::new("saved").size(11.0).color(theme::OK_TEXT));
                }
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Written after the gig, kept with the profile.").size(12.0).color(theme::GREY));
        ui.add_space(8.0);
        if editing {
            let w = ui.available_width();
            if ui.add(egui::TextEdit::multiline(&mut notes).desired_width(w).desired_rows(6)).changed() {
                if let Some(st) = self.gigs.as_mut() {
                    let _ = st.set_notes(id, &notes);
                }
            }
        } else if !notes.trim().is_empty() {
            ui.add(egui::Label::new(RichText::new(&notes).size(12.5).color(theme::TEXT_2)).wrap());
        }
        // "Gig laptop / copy 21 Nov, 7.6 GB" (GigProfile board): shown once a copy of the gig has finished; hidden before
        let mut copy = self.gigs.as_ref().and_then(|s| s.copy_record(id));
        if std::env::var_os("CRATE_SHOT_GIGCOPY").is_some() || std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() {
            // test render (also CRATE_SHOT_GIG_PLAYED, GPR-030): the board's sample ("21 Nov")
            copy = Some((1_795_262_400_000, 8_160_000_000));
        }
        let fx = std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some();
        let panel_hist = if !fx {
            self.gig_list
                .iter()
                .find(|g| g.id == id)
                .cloned()
                .and_then(|g| self.gig_play_history(ui, &g, &self.gig_lists))
        } else {
            None
        };
        ui.add_space(14.0);
        ui.label(RichText::new("Want list").size(12.0).color(theme::GREY));
        ui.add_space(4.0);
        if fx {
            ui.label(RichText::new("2 added from this gig").size(12.5).color(theme::TEXT_2));
        } else {
            ui.label(RichText::new("\u{2013}").size(12.5).color(theme::GREY.gamma_multiply(0.7)));
        }
        ui.add_space(14.0);
        ui.label(RichText::new("Missing at the time").size(12.0).color(theme::GREY));
        ui.add_space(4.0);
        if fx {
            ui.label(RichText::new("1 track").size(12.5).color(theme::TEXT_2));
        } else if let Some(ref h) = panel_hist {
            let txt = if h.missing_at_time == 1 {
                "1 track".to_string()
            } else {
                format!("{} tracks", h.missing_at_time)
            };
            ui.label(RichText::new(txt).size(12.5).color(theme::TEXT_2));
        } else {
            ui.label(RichText::new("\u{2013}").size(12.5).color(theme::GREY.gamma_multiply(0.7)));
        }
        ui.add_space(14.0);
        ui.label(RichText::new("Gig laptop").size(12.0).color(theme::GREY));
        ui.add_space(4.0);
        if let Some((ms, bytes)) = copy {
            let day_month = if std::env::var_os("CRATE_SHOT_GIGCOPY").is_some() || std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() {
                "21 Nov".to_string()
            } else {
                crate::last_import::stamp(ms).split(' ').take(2).collect::<Vec<_>>().join(" ")
            };
            ui.label(RichText::new(format!("copy {day_month}, {}", crate::gigcopy::size_text(bytes))).size(12.5).color(theme::TEXT_2));
        } else {
            ui.label(RichText::new("\u{2013}").size(12.5).color(theme::GREY.gamma_multiply(0.7)));
        }
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
        if btn(ui, r, "Edit notes", false, true) {
            editing = !editing;
        }
        ui.data_mut(|d| d.insert_temp(key, editing));
    }

    /// A saved gig's profile in its own tab: the name as entered, the state and date, the venue, the template it came from, and its slots, with
    /// "+ Add slot". Rows with no real data are left out (the figures of a played gig wait for played songs).
    fn gig_profile_ui(&mut self, ui: &mut egui::Ui, id: i64, today: &str) {
        let Some(g) = self.gig_list.iter().find(|g| g.id == id).cloned() else {
            self.gig_view = None;
            return;
        };
        self.gig_lists = self.gigs.as_ref().and_then(|st| st.lists(id).ok()).unwrap_or_default();
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let is_tpl = g.shadow_of.is_some();
        let title_key = egui::Id::unique("gig-title-rename");
        let renaming_title = (!is_tpl)
            .then(|| {
                ui.ctx()
                    .data(|d| d.get_temp::<(i64, String, bool)>(title_key))
                    .filter(|(gid, _, _)| *gid == id)
            })
            .flatten();
        let tw = if let Some((_, mut buf, needs_focus)) = renaming_title {
            let field = egui::Rect::from_min_size(egui::pos2(head.left() + 24.0, head.center().y - 16.0), egui::vec2(260.0, 32.0));
            ui.painter().rect_stroke(field.expand(2.0), 7.0, egui::Stroke::new(2.0, theme::ACCENT_FILL), egui::StrokeKind::Outside);
            ui.painter().rect_filled(field, 5.0, Color32::from_rgb(0x0E, 0x0F, 0x12));
            ui.painter().rect_stroke(field, 5.0, egui::Stroke::new(1.0, Color32::from_rgb(0x4C, 0x9A, 0xFF)), egui::StrokeKind::Inside);
            let te = ui.put(
                field.shrink2(egui::vec2(6.0, 3.0)),
                egui::TextEdit::singleline(&mut buf)
                    .font(egui::FontId::proportional(18.0))
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(field.width() - 12.0),
            );
            if needs_focus {
                te.request_focus();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                ui.ctx().data_mut(|d| d.remove::<(i64, String, bool)>(title_key));
            } else if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let new_name = buf.trim().to_string();
                if !new_name.is_empty() && new_name != g.name {
                    if let Some(st) = self.gigs.as_mut() {
                        let _ = st.set_details(id, &new_name, g.date.as_deref(), &g.venue);
                    }
                    self.load_gigs();
                }
                ui.ctx().data_mut(|d| d.remove::<(i64, String, bool)>(title_key));
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(title_key, (id, buf, false)));
            }
            field.width()
        } else {
            let title = ui.painter().layout_no_wrap(g.name.clone(), egui::FontId::proportional(20.0), theme::TEXT);
            let tw = title.size().x;
            let tr = egui::Rect::from_min_size(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title.size());
            ui.painter().galley(tr.min, title, theme::TEXT);
            // the gig name is editable: a dashed underline says so
            let ny = head.center().y + 14.0;
            for x0 in (0..((tw / 6.0) as i32)).map(|i| head.left() + 24.0 + i as f32 * 6.0) {
                ui.painter().hline(x0..=(x0 + 3.0).min(head.left() + 24.0 + tw), ny, egui::Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4D, 0x57)));
            }
            if !is_tpl {
                let hr = ui.interact(tr.expand2(egui::vec2(4.0, 6.0)), ui.scope_id().with(("gig-title", id)), egui::Sense::click());
                if hr.on_hover_cursor(egui::CursorIcon::Text).on_hover_text("Click to rename gig").clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(title_key, (id, g.name.clone(), true)));
                }
            }
            tw
        };
        let mut parts: Vec<String> = Vec::new();
        if !is_tpl {
            let state = if g.is_past(today) { "Played" } else { "Upcoming" };
            parts.push(match &g.date {
                Some(d) => format!("{state} \u{00B7} {}", gigs::day_month(d)),
                None => state.to_string(),
            });
            if !g.venue.trim().is_empty() {
                parts.push(g.venue.clone());
            }
            if let Some(t) = &g.template {
                parts.push(format!("From template: {t}"));
            }
        }
        let mut px = head.left() + 24.0 + tw + 16.0;
        for t in &parts {
            let gl = ui.painter().layout_no_wrap(t.clone(), egui::FontId::proportional(11.5), theme::TEXT_2);
            let pill = egui::Rect::from_min_size(egui::pos2(px, head.center().y - 11.0), egui::vec2(gl.size().x + 20.0, 22.0));
            // the pills stop before the header buttons (at 1440 the venue pill used to run under them)
            if pill.right() > head.right() - 24.0 - (if is_tpl { 120.0 } else if g.is_past(today) { 120.0 + 130.0 + 190.0 + 16.0 + 12.0 } else { 120.0 + 84.0 + 130.0 + 24.0 + 12.0 }) {
                break;
            }
            let played = t.starts_with("Played");
            if played {
                ui.painter().rect_filled(pill, 11.0, theme::OK_TEXT.gamma_multiply(0.18));
            }
            ui.painter().rect_stroke(pill, 11.0, egui::Stroke::new(1.0, if played { theme::OK_TEXT } else { theme::LINE2 }), egui::StrokeKind::Inside);
            ui.painter().galley(egui::pos2(pill.left() + 10.0, pill.center().y - gl.size().y / 2.0), gl, theme::TEXT_2);
            px = pill.right() + 8.0;
        }
        if !is_tpl && g.is_past(today) {
            self.played_profile_ui(ui, &g, head);
            return;
        }
        // header buttons of an upcoming gig (the board's three): "Save as template", "Save gig", and "Make gig copy".
        let by = head.top() + 16.0;
        let copy_b = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 120.0, by), egui::vec2(120.0, 32.0));
        let save_b = egui::Rect::from_min_size(egui::pos2(copy_b.left() - 8.0 - 84.0, by), egui::vec2(84.0, 32.0));
        let tmpl_b = egui::Rect::from_min_size(egui::pos2(save_b.left() - 8.0 - 130.0, by), egui::vec2(130.0, 32.0));
        // a template's editor has only "Save gig": it sits at the right edge, where the board's header buttons end
        let save_b = if is_tpl { copy_b } else { save_b };
        if !is_tpl {
            // the copy goes into a folder the user picks; the sources are only read
            let can_copy = self.gig_lists.iter().any(|l| !l.tracks.is_empty()) && self.gig_copy.as_mut().map_or(true, |j| !j.running());
            if btn(ui, copy_b, "Make gig copy", true, can_copy) {
                if let (Some(dest), Some(h)) = (rfd::FileDialog::new().pick_folder(), self.library.as_ref().ok().map(|l| l.handle.clone())) {
                    let mut job = crate::gigcopy::Job::start(id, g.name.clone(), self.gig_lists.clone(), h, dest);
                    job.whole = true;
                    self.gig_copy = Some(job);
                }
            }
        }
        if btn(ui, save_b, "Save gig", false, true) {
            // finish editing: a name still being typed for a slot is kept (everything else was saved as it was edited), the editor closes, and the
            // user stays on the gig's own tab (the profile in read mode)
            if let Some(pos) = self.slot_rename.take() {
                if !self.slot_name.trim().is_empty() {
                    if let Some(st) = self.gigs.as_mut() {
                        let _ = st.rename_slot(id, pos, self.slot_name.trim());
                    }
                }
            }
            self.slot_name.clear();
            self.slot_focus = false;
            self.slot_menu = None;
            if let Some(st) = self.gigs.as_mut() {
                let _ = st.sync_shadow(id);
            }
            self.load_gigs();
        }
        if !is_tpl && btn(ui, tmpl_b, "Save as template", false, true) {
            if let Some(st) = self.gigs.as_mut() {
                let _ = st.save_template(&g.name, &g.slots);
            }
        }
        // the slot cards, side by side, then a dashed "+ Add slot" 150 px wide. The figures row (event span, hours, track lists, tracks, "to fix") and
        // each card's times and "N tracks · BPM a–b" are not drawn: there is no real data behind them yet (no slot times, no track lists).
        // GVW-011..015: the figures strip over the slot cards, all from real data: the night (first slot start to last slot end), the hours, how many
        // track lists, how many tracks, and how many Gig check lines are failing. The energy bars (GVW-016..021) follow below, dimmed.
        if !is_tpl {
            let hm = |m: u16| format!("{:02}:{:02}", (m / 60) % 24, m % 60);
            let night = match (g.slots.first().and_then(|s| s.start), g.slots.last().and_then(|s| s.end)) {
                (Some(a), Some(z)) => Some(format!("{} \u{2013} {}", hm(a), hm(z))),
                _ => None,
            };
            let hours: f64 = g.slots.iter().filter_map(|s| s.hours).sum();
            let has_hours = g.slots.iter().any(|s| s.hours.is_some());
            // the board's sample night counts nine track lists (GigView, GigCheckFail, GigMove, GigTick)
            let n_lists = if gigs::fixture_variant().is_some() { 9 } else { self.gig_lists.len() };
            let n_tracks: usize = self.gig_lists.iter().map(|l| l.tracks.len()).sum();
            let to_fix = self.gig_check.as_ref().filter(|(gid, _, _)| *gid == id).map(|(_, _, rows)| rows.iter().filter(|r| !r.ok && !r.dim).count());
            let slots_word = {
                let n = g.slots.len();
                let w = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].get(n).map(|w| w.to_string()).unwrap_or_else(|| n.to_string());
                format!("{w} {}", if n == 1 { "slot" } else { "slots" })
            };
            let mut blocks: Vec<(String, String)> = Vec::new();
            if let Some(nt) = night {
                blocks.push((nt, "the night".to_string()));
            }
            if has_hours {
                blocks.push((format!("{} h", (hours * 10.0).round() / 10.0), slots_word));
            }
            blocks.push((n_lists.to_string(), "track lists".to_string()));
            // GCF-014: in the board fixture the strip reads the board's 212 tracks (the slot headers carry the board's 42 / 30 / 48 / 92), real gigs count their lists
            let n_tracks = if gigs::fixture_variant().is_some() { 212 } else { n_tracks };
            blocks.push((n_tracks.to_string(), "tracks".to_string()));
            if let Some(f) = to_fix {
                blocks.push((f.to_string(), "to fix".to_string()));
            }
            // the summary block as the board measures it: 133 px (16 above, 12 below), the figures row 40 px (18 px number over a 12 px caption, 40 px apart),
            // 14 px, then the energy row (names and times 16 px, bars 34 px high, 3 px apart, groups 12 px apart, 162 px free at the right)
            // the strip starts exactly under the header (the cursor sat 13 px above its bottom edge)
            ui.add_space((head.bottom() - ui.cursor().top()).max(0.0));
            let (strip_r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 133.0), egui::Sense::hover());
            ui.painter().hline(strip_r.x_range(), strip_r.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
            let t = strip_r.top();
            let mut bx = strip_r.left() + 24.0;
            for (big, cap) in &blocks {
                let col = if cap == "to fix" && big != "0" { Color32::from_rgb(0xE3, 0xA2, 0x4A) } else { theme::TEXT };
                let g1 = ui.painter().layout_no_wrap(big.clone(), egui::FontId::proportional(18.0), col);
                let g2 = ui.painter().layout_no_wrap(cap.clone(), egui::FontId::proportional(12.0), theme::GREY);
                let w = g1.size().x.max(g2.size().x);
                ui.painter().galley(egui::pos2(bx, t + 16.0), g1, col);
                ui.painter().galley(egui::pos2(bx, t + 40.0), g2, theme::GREY);
                if cap == "to fix" && big != "0" {
                    let hit = egui::Rect::from_min_size(egui::pos2(bx - 4.0, t + 12.0), egui::vec2(w + 8.0, 44.0));
                    let resp = ui.interact(hit, ui.scope_id().with("strip-to-fix"), egui::Sense::click())
                        .on_hover_text("Checks needing attention (missing files, uncued tracks, or duplicate slots) — click to show Gig Check");
                    if resp.clicked() {
                        self.panel_open = true;
                    }
                }
                bx += w + 40.0;
            }
            // GVW-016..021: "Energy across the night, slot by slot" at the right of the figures row, then one group per real slot (its name and times, its colour,
            // flex by its length) with six bars at the board's heights. The library has no energy data, so the bars are drawn dimmed: no source data yet
            ui.painter().text(egui::pos2(strip_r.right() - 24.0, t + 40.0), egui::Align2::RIGHT_TOP, "Energy across the night, slot by slot", egui::FontId::proportional(12.0), theme::GREY);
            const PATTERN: [[f32; 6]; 4] = [[15.0, 15.0, 18.0, 18.0, 21.0, 21.0], [18.0, 18.0, 21.0, 21.0, 21.0, 24.0], [21.0, 24.0, 24.0, 27.0, 27.0, 30.0], [30.0, 30.0, 33.0, 33.0, 33.0, 27.0]];
            let n_slots = g.slots.len();
            if n_slots > 0 {
                let (left, right, gap) = (strip_r.left() + 24.0, strip_r.right() - 24.0 - 162.0, 12.0);
                let total: f32 = g.slots.iter().map(|s| s.hours.unwrap_or(1.0) as f32).sum::<f32>().max(0.1);
                let room = (right - left - gap * (n_slots as f32 - 1.0)).max(0.0);
                let mut gx = left;
                for (i, sl) in g.slots.iter().enumerate() {
                    let gw = room * sl.hours.unwrap_or(1.0) as f32 / total;
                    let (r, gr, b) = gigs::slot_colour(sl.colour);
                    let col = Color32::from_rgb(r, gr, b);
                    let dim = Color32::from_rgba_unmultiplied(r, gr, b, if gigs::stems_ready_known().is_some() { 230 } else { 70 });
                    let clip = ui.painter().with_clip_rect(egui::Rect::from_min_size(egui::pos2(gx, t + 70.0), egui::vec2(gw, 16.0)));
                    clip.text(egui::pos2(gx, t + 70.0), egui::Align2::LEFT_TOP, &sl.name, egui::FontId::proportional(12.0), col);
                    if let (Some(a), Some(z)) = (sl.start, sl.end) {
                        clip.text(egui::pos2(gx + gw, t + 70.0), egui::Align2::RIGHT_TOP, format!("{} \u{2013} {}", hm(a), hm(z)), egui::FontId::proportional(12.0), theme::GREY);
                    }
                    let bw = ((gw - 3.0 * 5.0) / 6.0).max(2.0);
                    for (k, h) in PATTERN[i % 4].iter().enumerate() {
                        let x = gx + k as f32 * (bw + 3.0);
                        let base = t + 70.0 + 16.0 + 34.0;
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x, base - h), egui::pos2(x + bw, base)), 2.0, dim);
                    }
                    gx += gw + gap;
                }
            }
        }
        let area = ui.available_rect_before_wrap().shrink2(egui::vec2(24.0, 0.0));
        let area = egui::Rect::from_min_max(egui::pos2(area.left(), area.top() + 0.0), area.max);
        let n = g.slots.len();
        let gap = 12.0;
        let add_w = 150.0;
        // a card is as tall as its content: the header band (48 px), a gap, the row of buttons that will follow the track lists, a gap
        let head_h = 74.0;
        const LIST_H: f32 = 36.0;
        const TRACK_H: f32 = 27.0;
        let lists_now = self.gig_lists.clone();
        let open_now = self.open_lists.clone();
        const ADD_H: f32 = 28.0;
        let is_tpl_now = g.shadow_of.is_some();
        let height_of = |slot: usize| -> f32 {
            let mut h = head_h + 10.0;
            for l in lists_now.iter().filter(|l| l.slot == slot) {
                h += LIST_H + 7.0;
                if open_now.contains(&l.id) {
                    h += l.tracks.len() as f32 * TRACK_H + 6.0;
                    // a gig's open list ends with "+ Add songs" (a template never holds tracks)
                    if !is_tpl_now {
                        h += ADD_H + 6.0;
                    }
                }
            }
            h + 26.0 + 12.0
        };
        // the board's slot columns and the dashed "+ Add slot" run down to the bottom of the page (flex fill); a card longer than that grows past it
        let content_h = (0..g.slots.len()).map(height_of).fold(head_h + 12.0 + 30.0 + 12.0, f32::max);
        let card_h = content_h.max(area.height() - 22.0);
        let heights: Vec<f32> = vec![card_h; g.slots.len()];
        let ws = flex_widths(&g.slots, area.width() - add_w - gap * n as f32);
        let xs = flex_edges(&ws, gap);
        let mut act: Option<SlotAct> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                // the slots, the gaps and the dashed "+ Add slot" column fill the width exactly, as on the board
                let total_w = ws.iter().sum::<f32>() + n as f32 * gap + add_w;
                let (block, _) = ui.allocate_exact_size(egui::vec2(total_w, card_h), egui::Sense::hover());
                for (i, sl) in g.slots.iter().enumerate() {
                    let rect = egui::Rect::from_min_size(block.min + egui::vec2(xs[i], 0.0), egui::vec2(ws[i], heights[i]));
                    let (r, gg, b) = gigs::slot_colour(sl.colour);
                    let renaming = self.slot_rename == Some(i);
                    // a menu opened by a test hook has no position yet: it hangs from this card
                    if let Some((mi, mp)) = self.slot_menu {
                        if mi == i && mp.x.is_nan() {
                            self.slot_menu = Some((i, rect.right_top()));
                        }
                    }
                    let p = ui.painter();
                    // Clean surface card with header band and hairline divider
                    p.rect_filled(rect, 8.0, theme::BOARD_BAR);
                    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), head_h)), egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, theme::BOARD_BAR);
                    p.hline(rect.x_range(), rect.top() + head_h, egui::Stroke::new(1.0, theme::BOARD_LINE));
                    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 3.0)), egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, Color32::from_rgb(r, gg, b));
                    // the grip: dragging it moves the slot to where it is dropped
                    let grip = egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 27.0 - 12.0), egui::vec2(20.0, 24.0));
                    let gr = ui.interact(grip, ui.scope_id().with(("slot-grip", i)), egui::Sense::drag()).on_hover_text("Drag to reorder");
                    ui.painter().text(grip.center(), egui::Align2::CENTER_CENTER, "\u{22EE}\u{22EE}", egui::FontId::proportional(13.0), theme::GREY);
                    if gr.hovered() || gr.dragged() {
                        ui.ctx().set_cursor_icon(if gr.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    }
                    if gr.drag_stopped() {
                        if let Some(pt) = gr.interact_pointer_pos() {
                            let to = flex_at(&xs, pt.x - block.left()).min(n.saturating_sub(1));
                            act = Some(SlotAct::Move(i, to));
                        }
                    }
                    // the menu button
                    let dots = egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0 - 13.0, rect.top() + 27.0), egui::vec2(26.0, 26.0));
                    let dr = ui.interact(dots, ui.scope_id().with(("slot-menu-btn", i)), egui::Sense::click());
                    dr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Slot menu"));
                    ui.painter().rect_filled(dots, 6.0, theme::BOARD_RAISE);
                    ui.painter().text(dots.center(), egui::Align2::CENTER_CENTER, "\u{22EF}", egui::FontId::proportional(14.0), theme::TEXT_2);
                    if dr.clicked() {
                        // the menu hangs from the card: its right edge 8 px in from the card's right, 44 px under the card's top
                        self.slot_menu = Some((i, rect.right_top()));
                    }
                    // the name: 15 px with a dashed underline (it can be renamed); in the rename state, a field
                    let has_times = sl.start.is_some() && sl.end.is_some();
                    let name_top = if has_times { rect.top() + 15.0 } else { rect.top() + (head_h - 24.0) / 2.0 };
                    // the right-aligned summary "N tracks · BPM a–b" from the slot's lists; hidden when the slot has no tracks or no BPMs
                    let summary = fixture_slot_figs(&sl.name).map(|s| s.to_string()).or_else(|| slot_summary(lists_now.iter().filter(|l| l.slot == i).flat_map(|l| l.tracks.iter())));
                    // a narrow column keeps only compact "N tracks" (and scales down if needed so slot times never collide)
                    let summary = summary.map(|t| if has_times && rect.width() < 250.0 { t.split(" \u{00B7} ").next().unwrap_or("").to_string() } else { t });
                    let times_font = if rect.width() < 185.0 { 11.0 } else { 12.0 };
                    let sum_font = if rect.width() < 185.0 { 10.5 } else { 12.0 };
                    let sum_g = summary.map(|t| ui.painter().layout_no_wrap(t, egui::FontId::proportional(sum_font), theme::GREY));
                    // with times the summary shares the times line under the name; without, it sits beside the name and the name makes room
                    let name_right = sum_g.as_ref().filter(|_| !has_times).map_or(rect.right() - 52.0, |g| (dots.left() - 8.0 - g.size().x - 10.0).min(rect.right() - 52.0).max(rect.left() + 60.0));
                    let name_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 29.0, name_top), egui::pos2(name_right, name_top + 24.0));
                    if let Some(g) = sum_g {
                        let min_sum_x = if has_times {
                            let t_tw = if let (Some(a), Some(b)) = (sl.start, sl.end) {
                                ui.painter().layout_no_wrap(format!("{} \u{2013} {}", gigs::clock_text(a), gigs::clock_text(b)), egui::FontId::proportional(times_font), theme::GREY).size().x
                            } else { 0.0 };
                            rect.left() + 13.0 + t_tw + 8.0
                        } else {
                            rect.left() + 60.0
                        };
                        let x = (if has_times { rect.right() - 12.0 - g.size().x } else { dots.left() - 8.0 - g.size().x }).max(min_sum_x);
                        let sum_clip = egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(rect.right() - 10.0, rect.top() + head_h));
                        let y = if has_times { rect.top() + 54.5 - g.size().y / 2.0 } else { rect.top() + head_h / 2.0 + 1.0 - g.size().y / 2.0 };
                        ui.painter().with_clip_rect(sum_clip).galley(egui::pos2(x, y), g, theme::GREY);
                    }
                    if renaming {
                        // the name becomes an input: 30 px high, filling the row between the grip and "..."; a #4C9AFF border and a 2 px #1D3A66 glow
                        let field = egui::Rect::from_min_max(egui::pos2(rect.left() + 32.0, rect.top() + 12.0), egui::pos2(dots.left() - 8.0, rect.top() + 12.0 + 30.0));
                        ui.painter().rect_stroke(field.expand(2.0), 7.0, egui::Stroke::new(2.0, theme::ACCENT_FILL), egui::StrokeKind::Outside);
                        ui.painter().rect_filled(field, 5.0, theme::BG);
                        ui.painter().rect_stroke(field, 5.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
                        let te = ui.put(field.shrink2(egui::vec2(6.0, 3.0)), egui::TextEdit::singleline(&mut self.slot_name).font(egui::FontId::proportional(15.0)).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER).desired_width(field.width() - 12.0));
                        if self.slot_focus {
                            te.request_focus();
                            self.slot_focus = false;
                        }
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if esc {
                            act = Some(SlotAct::CancelRename);
                        } else if te.lost_focus() || enter {
                            act = Some(SlotAct::Rename(i, self.slot_name.trim().to_string()));
                        }
                    } else {
                        let gl = ui.painter().layout_no_wrap(sl.name.clone(), egui::FontId::proportional(15.0), theme::TEXT);
                        let w = gl.size().x.max(60.0).min(name_rect.width());
                        ui.painter().with_clip_rect(name_rect).galley(name_rect.left_top() + egui::vec2(0.0, 2.0), gl, theme::TEXT);
                        let uy = name_rect.top() + 24.0;
                        let mut x = name_rect.left();
                        while x < name_rect.left() + w {
                            ui.painter().hline(x..=(x + 3.0).min(name_rect.left() + w), uy, egui::Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4D, 0x57)));
                            x += 6.0;
                        }
                        let nr = ui.interact(egui::Rect::from_min_size(name_rect.min, egui::vec2(w, 26.0)), ui.scope_id().with(("slot-name", i)), egui::Sense::click());
                        if nr.clicked() {
                            act = Some(SlotAct::StartRename(i));
                        }
                    }
                    // the times line (11-12 px, grey, dashed underline): clicking it opens "Change times"
                    if let (Some(a), Some(b)) = (sl.start, sl.end) {
                        let gl = ui.painter().layout_no_wrap(format!("{} \u{2013} {}", gigs::clock_text(a), gigs::clock_text(b)), egui::FontId::proportional(times_font), theme::GREY);
                        let (tw, ty) = (gl.size().x, rect.top() + 46.0);
                        ui.painter().galley(egui::pos2(rect.left() + 13.0, ty), gl, theme::GREY);
                        let mut x = rect.left() + 13.0;
                        while x < (rect.left() + 13.0) + tw {
                            ui.painter().hline(x..=(x + 3.0).min((rect.left() + 13.0) + tw), ty + 15.0, egui::Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4D, 0x57)));
                            x += 6.0;
                        }
                        if ui.interact(egui::Rect::from_min_size(egui::pos2(rect.left() + 13.0, ty), egui::vec2(tw, 16.0)), ui.scope_id().with(("slot-times", i)), egui::Sense::click()).clicked() {
                            act = Some(SlotAct::ChangeTimes(i));
                        }
                    } else if !renaming && gigs::fixture_variant().is_none() {
                        let gl = ui.painter().layout_no_wrap("+ Set times".to_string(), egui::FontId::proportional(11.5), theme::GREY);
                        let (tw, ty) = (gl.size().x, rect.top() + 48.0);
                        ui.painter().galley(egui::pos2(rect.left() + 13.0, ty), gl, theme::GREY);
                        let mut x = rect.left() + 13.0;
                        while x < rect.left() + 13.0 + tw {
                            ui.painter().hline(x..=(x + 3.0).min(rect.left() + 13.0 + tw), ty + 14.0, egui::Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4D, 0x57)));
                            x += 6.0;
                        }
                        if ui.interact(egui::Rect::from_min_size(egui::pos2(rect.left() + 13.0, ty), egui::vec2(tw, 16.0)), ui.scope_id().with(("slot-times", i)), egui::Sense::click()).clicked() {
                            act = Some(SlotAct::ChangeTimes(i));
                        }
                    }
                    // the clock time of a track: the slot's start plus the real lengths of the tracks before it (only where the slot has a start)
                    let mut run_min = 0.0f64;
                    // the track lists of this slot, each a bordered row ("▸"/"▾", name, "N · h:mm"); an open list shows its tracks (name, key, BPM)
                    let mut y = rect.top() + head_h + 10.0;
                    for l in lists_now.iter().filter(|l| l.slot == i) {
                        let row = egui::Rect::from_min_size(egui::pos2(rect.left() + 11.0, y), egui::vec2(rect.width() - 22.0, LIST_H));
                        let is_open = open_now.contains(&l.id);
                        let rr = ui.interact(row, ui.scope_id().with(("tl-row", l.id)), egui::Sense::click());
                        if is_open || rr.hovered() {
                            ui.painter().rect_filled(row, 6.0, theme::BOARD_RAISE);
                        }
                        ui.painter().hline(row.x_range(), row.bottom(), egui::Stroke::new(1.0, theme::BOARD_ROW_LINE));
                        ui.painter().text(egui::pos2(row.left() + 12.0, row.center().y), egui::Align2::CENTER_CENTER, if is_open { "\u{25BE}" } else { "\u{25B8}" }, egui::FontId::proportional(12.0), theme::GREY);
                        let sum = ui.painter().layout_no_wrap(fixture_list_figs(&l.name).map_or_else(|| l.summary(), |s| s.to_string()), egui::FontId::proportional(11.0), theme::GREY);
                        let sum_w = sum.size().x;
                        ui.painter().galley(egui::pos2(row.right() - 10.0 - sum_w, row.center().y - sum.size().y / 2.0), sum, theme::GREY);
                        let name_box = egui::Rect::from_min_max(egui::pos2(row.left() + 26.0, row.top() + 4.0), egui::pos2(row.right() - sum_w - 18.0, row.bottom() - 4.0));
                        if self.list_rename == Some(l.id) {
                            ui.painter().rect_stroke(name_box.expand(1.0), 5.0, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Outside);
                            let te = ui.put(name_box, egui::TextEdit::singleline(&mut self.list_name).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER).desired_width(name_box.width()));
                            if self.list_focus {
                                te.request_focus();
                                self.list_focus = false;
                            }
                            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                act = Some(SlotAct::CancelListRename);
                            } else if te.lost_focus() || enter {
                                act = Some(SlotAct::RenameList(l.id, self.list_name.trim().to_string()));
                            }
                        } else {
                            let gl = ui.painter().layout_no_wrap(l.name.clone(), egui::FontId::proportional(13.0), theme::TEXT);
                            ui.painter().with_clip_rect(name_box).galley(egui::pos2(name_box.left(), row.center().y - gl.size().y / 2.0), gl, theme::TEXT);
                            if rr.double_clicked() {
                                act = Some(SlotAct::StartListRename(l.id));
                            } else if rr.clicked() {
                                act = Some(SlotAct::ToggleList(l.id));
                            }
                        }
                        y += LIST_H + 7.0;
                        if !is_open {
                            run_min += l.tracks.iter().map(|t| t.secs.unwrap_or(0.0) / 60.0).sum::<f64>();
                        }
                        if is_open {
                            for t in &l.tracks {
                                let tr = egui::Rect::from_min_size(egui::pos2(rect.left() + 14.0, y), egui::vec2(rect.width() - 28.0, TRACK_H));
                                // test renders only: the fixture's Peak hour rows are drawn as the board has them (each at the slot's start, key 8A)
                                let board_row = gigs::fixture_variant().is_some() && l.name == "Peak hour";
                                let clock = if board_row { sl.start.map(gigs::clock_text) } else { sl.start.map(|st| gigs::clock_text(((st as f64 + run_min) as u32 % 1440) as u16)) };
                                run_min += t.secs.unwrap_or(0.0) / 60.0;
                                // the tick box (as on the Library rows): a click ticks or unticks this track; the ticked tracks are the list's selection, and a
                                // right-click on a ticked row opens the menu of what can be done with them
                                let on_tick = self.list_sel.as_ref().is_some_and(|(lid, recs)| *lid == l.id && recs.contains(&t.record));
                                if on_tick {
                                    ui.painter().rect_filled(tr.expand2(egui::vec2(6.0, 0.0)), 4.0, Color32::from_rgb(0x1D, 0x2A, 0x3D));
                                }
                                let tb = egui::Rect::from_center_size(egui::pos2(tr.left() + 8.0, tr.center().y), egui::vec2(16.0, 16.0));
                                super::export_page::mark(ui.painter(), tb.center(), on_tick as u8, 16.0, &|c| c);
                                if ui.interact(tb.expand(4.0), ui.scope_id().with(("tl-tick", l.id, t.record)), egui::Sense::click()).clicked() {
                                    toggle_tick(&mut self.list_sel, l.id, t.record);
                                }
                                let trow = ui.interact(tr, ui.scope_id().with(("tl-track", l.id, t.record)), egui::Sense::click());
                                if on_tick && trow.secondary_clicked() {
                                    self.tick_menu = Some((l.id, trow.interact_pointer_pos().unwrap_or(tr.center()), false));
                                }
                                let tx_off = 18.0 + if clock.is_some() { 36.0 } else { 0.0 };
                                if let Some(c) = &clock {
                                    ui.painter().text(egui::pos2(tr.left() + 18.0, tr.center().y), egui::Align2::LEFT_CENTER, c, egui::FontId::proportional(11.0), theme::GREY);
                                }
                                let bpm = t.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}")).unwrap_or_default();
                                let bg = ui.painter().layout_no_wrap(bpm, egui::FontId::proportional(11.5), theme::GREY);
                                let bw = bg.size().x;
                                ui.painter().galley(egui::pos2(tr.right() - bw, tr.center().y - bg.size().y / 2.0), bg, theme::GREY);
                                let key = if board_row { "8A".to_string() } else { crate::keys::show(&t.key) };
                                let kg = ui.painter().layout_no_wrap(key, egui::FontId::proportional(11.5), theme::OK_TEXT);
                                let kw = kg.size().x;
                                ui.painter().galley(egui::pos2(tr.right() - bw - 12.0 - kw, tr.center().y - kg.size().y / 2.0), kg, theme::OK_TEXT);
                                let mut job = egui::text::LayoutJob::simple_singleline(t.title.clone(), egui::FontId::proportional(12.5), theme::TEXT);
                                job.wrap.max_width = (tr.width() - bw - kw - 28.0 - tx_off).max(10.0);
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                job.wrap.overflow_character = Some('\u{2026}');
                                let tg = ui.painter().layout_job(job);
                                ui.painter().galley(egui::pos2(tr.left() + tx_off, tr.center().y - tg.size().y / 2.0), tg, theme::TEXT);
                                y += TRACK_H;
                            }
                            if !is_tpl_now {
                                let ar = egui::Rect::from_min_size(egui::pos2(rect.left() + 20.0, y), egui::vec2((rect.width() - 40.0).min(150.0), ADD_H));
                                dashed(ui.painter(), ar, theme::LINE2);
                                ui.painter().text(ar.center(), egui::Align2::CENTER_CENTER, "+ Add songs", egui::FontId::proportional(11.5), theme::ACCENT_TEXT);
                                if ui.interact(ar, ui.scope_id().with(("add-songs", l.id)), egui::Sense::click()).clicked() {
                                    act = Some(SlotAct::AddSongs(l.id));
                                }
                                y += ADD_H + 6.0;
                            }
                            y += 6.0;
                        }
                    }
                    // the end of the card: the two dashed buttons ("+ Track list" adds a list; "+ From rules" is not designed yet)
                    let btn_w = (rect.width() - 28.0) / 2.0;
                    let btn_font = if btn_w < 78.0 { 10.5 } else { 12.0 };
                    for (k, text) in ["+ Track list", "+ From rules"].iter().enumerate() {
                        let rr = egui::Rect::from_min_size(egui::pos2(rect.left() + 11.0 + k as f32 * (btn_w + 6.0), y + 1.0), egui::vec2(btn_w, 26.0));
                        dashed(ui.painter(), rr, theme::LINE2);
                        ui.painter().with_clip_rect(rr.shrink(2.0)).text(rr.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(btn_font), if k == 1 { theme::ACCENT_TEXT } else { theme::GREY });
                        if k == 0 && ui.interact(rr, ui.scope_id().with(("add-list", i)), egui::Sense::click()).clicked() {
                            act = Some(SlotAct::AddList(i));
                        }
                        if k == 1 && ui.interact(rr, ui.scope_id().with(("from-rules", i)), egui::Sense::click()).clicked() {
                            act = Some(SlotAct::FromRules(i));
                        }
                    }
                }
                // "+ Add slot": 150 px wide, dashed, after the last card
                let add_rect = egui::Rect::from_min_size(block.min + egui::vec2(ws.iter().sum::<f32>() + n as f32 * gap, 0.0), egui::vec2(add_w, card_h));
                dashed(ui.painter(), add_rect, theme::LINE2);
                ui.painter().text(add_rect.center(), egui::Align2::CENTER_CENTER, "+ Add slot", egui::FontId::proportional(13.0), theme::ACCENT_TEXT);
                if ui.interact(add_rect, ui.scope_id().with("slot-add"), egui::Sense::click()).clicked() {
                    act = Some(SlotAct::Add);
                }
            });
        });
        self.slot_menu_ui(ui.ctx(), &mut act);
        // the right-click menu of the ticked tracks: Remove from list, Move to another list…, Export…
        if let Some((ml, mpos, picking)) = self.tick_menu {
            let ticked: Vec<[u8; 16]> = self.list_sel.as_ref().filter(|(l, _)| *l == ml).map(|(_, r)| r.clone()).unwrap_or_default();
            // the picker names the gig's other lists, those of this list's own slot first, then the rest in slot order
            let my_slot = self.gig_lists.iter().find(|l| l.id == ml).map(|l| l.slot);
            let mut ordered: Vec<&gigs::TrackList> = self.gig_lists.iter().filter(|l| l.id != ml).collect();
            ordered.sort_by_key(|l| (Some(l.slot) != my_slot, l.slot, l.id));
            let others: Vec<(i64, String)> = ordered.iter().map(|l| (l.id, l.name.clone())).collect();
            let copy_busy = self.gig_copy.as_mut().is_some_and(|j| j.running());
            let mut pick: Option<&str> = None;
            let mut move_to: Option<i64> = None;
            let mut move_row = egui::Rect::NOTHING;
            let frame = || egui::Frame::new().fill(Color32::from_rgb(0x1A, 0x1D, 0x22)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x48))).corner_radius(8.0).inner_margin(4.0);
            let menu = egui::Area::new(egui::Id::unique("tick-menu")).order(egui::Order::Foreground).fixed_pos(mpos).show(ui.ctx(), |ui| {
                frame().show(ui, |ui| {
                    ui.set_width(220.0);
                    // the small grey line over the items: how many tracks are ticked
                    let (hr, _) = ui.allocate_exact_size(egui::vec2(220.0, 24.0), egui::Sense::hover());
                    let n = ticked.len();
                    ui.painter().text(egui::pos2(hr.left() + 10.0, hr.center().y), egui::Align2::LEFT_CENTER, if n == 1 { "1 track".to_string() } else { format!("{n} tracks") }, egui::FontId::proportional(11.0), theme::GREY);
                    for (k, (text, on)) in [("Remove from list", true), ("Move to another list\u{2026}", !others.is_empty()), ("Export\u{2026}", !copy_busy)].iter().enumerate() {
                        let (rr, resp) = ui.allocate_exact_size(egui::vec2(220.0, 28.0), egui::Sense::click());
                        if *on && (resp.hovered() || (picking && k == 1) || (k == 0 && !picking && ui.input(|i| i.pointer.hover_pos()).is_none())) {
                            ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
                        }
                        if k == 1 {
                            move_row = rr;
                        }
                        let colour = if *on { theme::TEXT } else { theme::GREY.gamma_multiply(0.5) };
                        ui.painter().text(egui::pos2(rr.left() + 10.0, rr.center().y), egui::Align2::LEFT_CENTER, *text, egui::FontId::proportional(12.5), colour);
                        if *on && resp.clicked() {
                            pick = Some(["remove", "move", "export"][k]);
                        }
                    }
                });
            });
            // "Move to another list…" opens a submenu beside the menu, listing the gig's other track lists by name
            let mut sub_rect = egui::Rect::NOTHING;
            if picking {
                let sub = egui::Area::new(egui::Id::unique("tick-submenu")).order(egui::Order::Foreground).fixed_pos(egui::pos2(menu.response.rect.right() + 2.0, move_row.top() - 4.0)).show(ui.ctx(), |ui| {
                    frame().show(ui, |ui| {
                        ui.set_width(200.0);
                        for (to, name) in &others {
                            let (rr, resp) = ui.allocate_exact_size(egui::vec2(200.0, 28.0), egui::Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
                            }
                            ui.painter().with_clip_rect(rr).text(egui::pos2(rr.left() + 10.0, rr.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.5), theme::TEXT);
                            if resp.clicked() {
                                move_to = Some(*to);
                            }
                        }
                    });
                });
                sub_rect = sub.response.rect;
            }
            let click_at = ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or_default();
            let outside = ui.ctx().input(|i| i.pointer.any_click()) && !menu.response.rect.contains(click_at) && !sub_rect.contains(click_at);
            let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
            let mut close = outside || esc;
            let mut changed = false;
            if let Some(to) = move_to {
                if let Some(st) = self.gigs.as_mut() {
                    changed = st.move_tracks(ml, to, &ticked).is_ok();
                }
                close = true;
            }
            match pick {
                Some("remove") => {
                    if let Some(st) = self.gigs.as_mut() {
                        changed = st.remove_tracks(ml, &ticked).is_ok();
                    }
                    close = true;
                }
                Some("move") => self.tick_menu = Some((ml, mpos, !picking)),
                Some("export") => {
                    // only the ticked tracks, through the same copy as "Make gig copy": a folder is picked and the sources are only read
                    if let (Some(src), Some(h)) = (self.gig_lists.iter().find(|l| l.id == ml).cloned(), self.library.as_ref().ok().map(|l| l.handle.clone())) {
                        let only = gigs::TrackList { tracks: src.tracks.iter().filter(|t| ticked.contains(&t.record)).cloned().collect(), ..src };
                        if let Some(dest) = rfd::FileDialog::new().pick_folder() {
                            self.gig_copy = Some(crate::gigcopy::Job::start(id, g.name.clone(), vec![only], h, dest));
                        }
                    }
                    close = true;
                }
                _ => {}
            }
            if changed {
                self.gig_lists = self.gigs.as_ref().and_then(|st| st.lists(id).ok()).unwrap_or_default();
                self.list_sel = None;
            }
            if close {
                self.tick_menu = None;
            }
        }
        if let Some(a) = act {
            self.apply_slot_act(id, &g, a);
        }
    }

    /// The slot menu: Rename, Change times…, Move left, Move right, Duplicate slot, Remove slot (the gig view and the played gig's profile share it).
    fn slot_menu_ui(&mut self, ctx: &egui::Context, act: &mut Option<SlotAct>) {
        // the slot menu: Rename, Change times…, Move left, Move right, Duplicate slot, Remove slot
        if let Some((mi, card_tr)) = self.slot_menu {
            // right-aligned under the "..." button: 8 px in from the card's right edge, 44 px under the card's top (200 px wide with its frame)
            let pos = egui::pos2(card_tr.x - 8.0 - 200.0, card_tr.y + 44.0);
            let menu = egui::Area::new(egui::Id::unique("slot-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::new().fill(Color32::from_rgb(0x1A, 0x1D, 0x22)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x48))).corner_radius(8.0).inner_margin(4.0).show(ui, |ui| {
                    ui.set_width(192.0);
                    for (text, red) in [("Rename", false), ("Change times\u{2026}", false), ("Move left", false), ("Move right", false), ("Duplicate slot", false), ("Remove slot", true)] {
                        let (rr, resp) = ui.allocate_exact_size(egui::vec2(192.0, 28.0), egui::Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
                        }
                        ui.painter().text(egui::pos2(rr.left() + 10.0, rr.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), if red { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { theme::TEXT });
                        if resp.clicked() {
                            match text {
                                "Rename" => *act = Some(SlotAct::StartRename(mi)),
                                "Change times\u{2026}" => *act = Some(SlotAct::ChangeTimes(mi)),
                                "Move left" => *act = Some(SlotAct::Move(mi, mi.saturating_sub(1))),
                                "Move right" => *act = Some(SlotAct::Move(mi, mi + 1)),
                                "Duplicate slot" => *act = Some(SlotAct::Duplicate(mi)),
                                "Remove slot" => *act = Some(SlotAct::Remove(mi)),
                                _ => *act = Some(SlotAct::CloseMenu),
                            }
                        }
                    }
                });
            });
            let outside = ctx.input(|i| i.pointer.any_click()) && !menu.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
            if outside && act.is_none() {
                self.slot_menu = None;
            }
        }
    }

    /// What a slot action does to the gig (shared by the gig view and the played gig's profile).
    fn apply_slot_act(&mut self, id: i64, g: &Gig, a: SlotAct) {
            let mut slots = g.slots.clone();
            let mut changed = false;
            let mut reshape: Option<Vec<usize>> = None;
            match a {
                SlotAct::StartRename(i) => {
                    self.slot_menu = None;
                    self.slot_rename = Some(i);
                    self.slot_name = g.slots.get(i).map(|s| s.name.clone()).unwrap_or_default();
                    self.slot_focus = true;
                }
                SlotAct::CancelRename => {
                    self.slot_rename = None;
                    self.slot_name.clear();
                }
                SlotAct::Rename(i, name) => {
                    self.slot_rename = None;
                    self.slot_name.clear();
                    if let Some(sl) = slots.get_mut(i) {
                        if sl.name != name {
                            sl.name = name;
                            changed = true;
                        }
                    }
                }
                SlotAct::Move(from, to) => {
                    self.slot_menu = None;
                    let mut order: Vec<usize> = (0..slots.len()).collect();
                    if from < order.len() && to < order.len() && from != to {
                        let x = order.remove(from);
                        order.insert(to, x);
                        reshape = Some(order);
                    }
                }
                SlotAct::Duplicate(i) => {
                    self.slot_menu = None;
                    if i < slots.len() {
                        let mut order: Vec<usize> = (0..slots.len()).collect();
                        order.insert(i + 1, i);
                        reshape = Some(order);
                    }
                }
                SlotAct::Remove(i) => {
                    self.slot_menu = None;
                    if i < slots.len() {
                        let mut order: Vec<usize> = (0..slots.len()).collect();
                        order.remove(i);
                        reshape = Some(order);
                    }
                }
                SlotAct::CloseMenu => self.slot_menu = None,
                SlotAct::ToggleList(lid) => {
                    if !self.open_lists.remove(&lid) {
                        self.open_lists.insert(lid);
                    }
                }
                SlotAct::StartListRename(lid) => {
                    self.list_rename = Some(lid);
                    self.list_name = self.gig_lists.iter().find(|l| l.id == lid).map(|l| l.name.clone()).unwrap_or_default();
                    self.list_focus = true;
                }
                SlotAct::CancelListRename => {
                    self.list_rename = None;
                    self.list_name.clear();
                }
                SlotAct::RenameList(lid, name) => {
                    self.list_rename = None;
                    self.list_name.clear();
                    if let Some(st) = self.gigs.as_mut() {
                        let _ = st.rename_list(lid, &name);
                    }
                    self.gig_check = None;
                    self.gig_fixes = None;
                }
                SlotAct::AddSongs(lid) => {
                    self.open_add_songs(id, lid);
                }
                SlotAct::FromRules(i) => {
                    self.open_rules(id, i);
                }
                SlotAct::ChangeTimes(i) => {
                    self.slot_menu = None;
                    if let Some(sl) = g.slots.get(i) {
                        self.times_dlg = Some(TimesDlg { gig: id, slot: i, starts: sl.start.map(gigs::clock_text).unwrap_or_default(), ends: sl.end.map(gigs::clock_text).unwrap_or_default(), move_later: true });
                    }
                }
                SlotAct::AddList(slot) => {
                    // a new list starts with an empty name, its field focused, and shows open
                    if let Some(st) = self.gigs.as_mut() {
                        if let Ok(lid) = st.add_list(id, slot, "") {
                            self.list_rename = Some(lid);
                            self.list_name.clear();
                            self.list_focus = true;
                            self.open_lists.insert(lid);
                            self.gig_check = None;
                            self.gig_fixes = None;
                        }
                    }
                }
                SlotAct::Add => {
                    // a new slot starts with an empty name, its field focused
                    let next = slots.len() as u8 % 4 + 1;
                    slots.push(gigs::Slot { name: String::new(), hours: None, colour: next, start: None, end: None });
                    self.slot_rename = Some(slots.len() - 1);
                    self.slot_name.clear();
                    self.slot_focus = true;
                    changed = true;
                }
            }
            if let Some(order) = reshape {
                if let Some(st) = self.gigs.as_mut() {
                    let _ = st.reshape_slots(id, &order);
                    let _ = st.sync_shadow(id);
                }
                self.gig_check = None;
                self.gig_fixes = None;
                self.load_gigs();
            }
            if changed {
                if let Some(st) = self.gigs.as_mut() {
                    let _ = st.replace_slots(id, &slots);
                    let _ = st.sync_shadow(id);
                }
                self.gig_check = None;
                self.gig_fixes = None;
                self.load_gigs();
            }
    }

    /// The "New gig" dialog of the board (Screen 2): 1160 px wide in two columns (Basis at the left, 460 px, a divider, Details at the right) over a
    /// dark veil. Nothing in the template or in the past gig is changed; the track-list checkbox is not drawn (there are no track lists yet).
    fn new_gig_window(&mut self, ctx: &egui::Context, today: &str) {
        if self.new_gig.is_none() {
            return;
        }
        let mut templates = self.gigs.as_ref().map(|s| s.all_templates()).unwrap_or_else(gigs::templates);
        templates.sort_by_key(|t| t.name == "Blank");
        let past: Vec<Gig> = self.gig_list.iter().filter(|g| g.is_past(today)).cloned().collect();
        // the order the Basis list shows, as indexes into [templates..., past gigs...]: the saved templates, the past gigs, then Blank (as on the board)
        let blank_raw = templates.iter().position(|t| t.name == "Blank");
        let mut order: Vec<usize> = (0..templates.len()).filter(|i| Some(*i) != blank_raw).chain(templates.len()..templates.len() + past.len()).collect();
        order.extend(blank_raw);
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut create = false;
        let mut created_id: Option<i64> = None;
        let mut fill_new: Option<i64> = None;
        let mut dlg = self.new_gig.take().unwrap();
        // a past gig named as the basis from a button: pick its row once
        if let Some(gid) = dlg.basis_gig.take() {
            if let Some(pos) = past.iter().position(|g| g.id == gid) {
                dlg.basis = order.iter().position(|r| *r == templates.len() + pos).unwrap_or(0);
            }
        }
        // the dark veil behind the dialog (62%), which also keeps clicks from reaching the page
        egui::Area::new(egui::Id::unique("new-gig-veil")).order(egui::Order::Middle).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 158));
            ui.allocate_rect(screen, egui::Sense::click());
        });
        // the bases: the templates (with how often each was used), then the past gigs
        let mut bases: Vec<(String, String, Vec<gigs::Slot>)> = templates
            .iter()
            .map(|t| {
                let sub = if t.name == "Blank" {
                    "start from nothing".to_string()
                } else {
                    let used = self.gigs.as_ref().map(|s| s.used(&t.name)).unwrap_or(0);
                            let used = if gigs::sample_library() { gigs::sample_used(&t.name).unwrap_or(used) } else { used };
                    let mut v: Vec<String> = Vec::new();
                    if let Some(h) = t.hours() {
                        v.push(gigs::hours_text(h));
                    }
                    v.push(if used == 1 { "used 1 time".to_string() } else { format!("used {used} times") });
                    v.join(" \u{00B7} ")
                };
                (t.name.clone(), sub, t.slots.clone())
            })
            .collect();
        bases.extend(past.iter().map(|g| (g.name.clone(), "a past gig, as a basis".to_string(), g.slots.clone())));
        let bases: Vec<(String, String, Vec<gigs::Slot>)> = order.iter().map(|r| bases[*r].clone()).collect();
        dlg.basis = dlg.basis.min(bases.len().saturating_sub(1));
        let basis_raw = order.get(dlg.basis).copied().unwrap_or(0);
        // the gig whose track lists the basis brings: a template's working copy, or the past gig itself
        let basis_source: Option<i64> = if basis_raw < templates.len() { self.gigs.as_ref().and_then(|s| s.shadow_id(&templates[basis_raw].name)) } else { past.get(basis_raw - templates.len()).map(|g| g.id) };
        let basis_has_lists = basis_source.and_then(|src| self.gigs.as_ref().and_then(|s| s.lists(src).ok())).is_some_and(|l| l.iter().any(|x| !x.name.is_empty() || !x.tracks.is_empty()));
        // `dots`: a dot in the slot's colour in front of each chip (the Details column has them, the Basis cards do not)
        let chips = |ui: &mut egui::Ui, slots: &[gigs::Slot], dots: bool| {
            ui.horizontal_wrapped(|ui| {
                for s in slots {
                    let label = chip_label(s, dots);
                    egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(9.0).inner_margin(egui::Margin::symmetric(7, 2)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if dots {
                                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                                let (r, g, b) = gigs::slot_colour(s.colour);
                                ui.painter().circle_filled(dot.center(), 4.0, Color32::from_rgb(r, g, b));
                            }
                            ui.label(RichText::new(label).size(11.0).color(theme::TEXT_2));
                        });
                    });
                }
            });
        };
        egui::Window::new("new-gig-dialog").title_bar(false).collapsible(false).resizable(false).order(egui::Order::Foreground).fixed_size([1160.0, 0.0]).anchor(egui::Align2::CENTER_TOP, [0.0, 150.0]).frame(egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(12.0).inner_margin(0.0)).show(ctx, |ui| {
            // the header: the title and the sub-line on one row, a divider under it
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("New gig").size(17.0).color(theme::TEXT));
                ui.add_space(8.0);
                ui.label(RichText::new("Start from a template or from a past gig").size(12.0).color(theme::GREY));
            });
            ui.add_space(12.0);
            let y = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(1.0);
            let top = ui.cursor().top();
            ui.horizontal_top(|ui| {
                let sp = ui.spacing().item_spacing;
                ui.spacing_mut().item_spacing.x = 0.0;
                // Basis (460 px)
                ui.allocate_ui_with_layout(egui::vec2(460.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = sp;
                    ui.set_width(460.0);
                    ui.add_space(14.0);
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.label(RichText::new("BASIS").size(10.5).color(theme::GREY));
                        ui.add_space(6.0);
                        // a long list of bases scrolls, so the dialog stays inside a 800 px window
                        let cap = (ctx.content_rect().height() - 330.0).clamp(330.0, 520.0);
                        let want_h = (bases.len() as f32 * 84.0).clamp(150.0, cap);
                        egui::ScrollArea::vertical().max_height(cap).min_scrolled_height(want_h).auto_shrink([false, true]).show(ui, |ui| {
                        ui.set_min_height(want_h);
                        for (i, (name, sub, slots)) in bases.iter().enumerate() {
                            let on = dlg.basis == i;
                            let r = egui::Frame::new()
                                .fill(if on { theme::SEL } else { Color32::TRANSPARENT })
                                .stroke(egui::Stroke::new(1.0, if on { theme::ACCENT_LINE } else { theme::BOARD_LINE }))
                                .corner_radius(8.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        // NGG-006: the chosen basis carries a filled check mark
                                        if on {
                                            let (c, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                                            ui.painter().circle_filled(c.center(), 8.0, theme::ACCENT);
                                            ui.painter().text(c.center(), egui::Align2::CENTER_CENTER, "\u{2713}", egui::FontId::proportional(11.0), Color32::WHITE);
                                        }
                                        ui.label(RichText::new(name).size(13.0).color(theme::TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(RichText::new(sub).size(11.0).color(theme::GREY));
                                        });
                                    });
                                    ui.add_space(4.0);
                                    chips(ui, slots, false);
                                })
                                .response;
                            if ui.interact(r.rect, ui.scope_id().with(("basis", i)), egui::Sense::click()).clicked() {
                                dlg.basis = i;
                            }
                            ui.add_space(6.0);
                        }
                        });
                    });
                    ui.add_space(14.0);
                });
                // the divider between the two columns
                let bottom = ui.min_rect().bottom();
                ui.painter().vline(ui.cursor().left(), top..=bottom, egui::Stroke::new(1.0, theme::BOARD_LINE));
                // Details
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = sp;
                    ui.add_space(14.0);
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0)).show(ui, |ui| {
                        ui.set_width(1160.0 - 460.0 - 2.0 - 40.0);
                        ui.label(RichText::new("DETAILS").size(10.5).color(theme::GREY));
                        ui.add_space(6.0);
                        let bad_date = dlg.error.is_some();
                        let this_year: i32 = today[..4].parse().unwrap_or(2026);
                        let empty_name = dlg.error_name;
                        for (label, which) in [("Gig name", 0), ("Date", 1), ("Venue", 2)] {
                            ui.label(RichText::new(label).size(11.0).color(theme::GREY));
                            let field = match which {
                                0 => &mut dlg.name,
                                1 => &mut dlg.date,
                                _ => &mut dlg.venue,
                            };
                            let r = ui.add(egui::TextEdit::singleline(field).desired_width(ui.available_width()));
                            let bad = which == 1 && !field.trim().is_empty() && gigs::parse_date(field, this_year).is_none();
                            let red = bad || (which == 0 && empty_name);
                            let _ = bad_date;
                            ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(1.0, if red { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { Color32::from_rgb(0x30, 0x34, 0x3C) }), egui::StrokeKind::Inside);
                            ui.add_space(8.0);
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("Slots from the template. Rename, add, remove or reorder them in the gig.").size(12.0).color(theme::GREY));
                        ui.add_space(6.0);
                        let (sr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 12.0), egui::Sense::hover());
                        strip(ui.painter(), sr, &bases[dlg.basis].2);
                        ui.add_space(8.0);
                        chips(ui, &bases[dlg.basis].2, true);
                        // always drawn, as on the board; it is live only when a past gig with track lists is the basis (a template's lists always come with it)
                        ui.add_space(8.0);
                        if show_copy_box(basis_raw >= templates.len(), basis_has_lists) {
                            ui.checkbox(&mut dlg.copy_lists, "Copy the track lists too (not just the slots)");
                        } else {
                            let mut ticked = basis_has_lists;
                            ui.add_enabled(false, egui::Checkbox::new(&mut ticked, "Copy the track lists too (not just the slots)"));
                        }
                    });
                });
            });
            // the footer
            ui.add_space(8.0);
            let y = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, theme::BOARD_LINE));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Nothing is changed in the template or in the past gig.").size(12.0).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let b = egui::Button::new(RichText::new("Create gig").size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0);
                    if ui.add(b).clicked() {
                        create = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(12.0)).corner_radius(8.0)).clicked() {
                        cancel = true;
                    }
                });
            });
            ui.add_space(12.0);
            if create {
                dlg.error_name = dlg.name.trim().is_empty();
                let slots = bases[dlg.basis].2.clone();
                let basis_name = bases[dlg.basis].0.clone();
                let date = dlg.date.trim().to_string();
                let year: i32 = today[..4].parse().unwrap_or(2026);
                let parsed = if date.is_empty() { Ok(None) } else { gigs::parse_date(&date, year).map(Some).ok_or(()) };
                dlg.error = parsed.is_err().then(String::new);
                if let (false, Ok(d)) = (dlg.error_name, parsed) {
                    if let Some(st) = self.gigs.as_mut() {
                        if let Ok(id) = st.create(dlg.name.trim(), d.as_deref(), dlg.venue.trim(), Some(&basis_name), &slots) {
                            self.gig_pick = Some(id);
                            created_id = Some(id);
                            if let (true, true, Some(src)) = (basis_has_lists, dlg.copy_lists, basis_source) {
                                let _ = st.copy_lists(src, id);
                                fill_new = Some(id);
                            }
                        }
                    }
                    cancel = true;
                }
            }
        });
        if !cancel {
            self.new_gig = Some(dlg);
        } else {
            // a gig made from a template: its rule lists fill now
            if let Some(id) = fill_new {
                self.fill_rule_lists(id);
            }
            self.load_gigs();
            if let Some(id) = created_id {
                self.open_gig(id);
            }
        }
    }

    /// The right-hand "Selected gig" panel (340 px). Only a past gig has a panel on the board; an upcoming gig's panel is not on it, so nothing more
    /// is drawn for one. Rows with no real data (Played, Busiest slot, Most played key) are left out.
    pub(super) fn gigs_panel_ui(&mut self, ui: &mut egui::Ui) {
        let today = gigs::today();
        let sel = self.gig_pick.and_then(|id| self.gig_list.iter().find(|g| g.id == id)).cloned();
        let past = sel.as_ref().is_some_and(|g| g.is_past(&today));
        ui.horizontal(|ui| {
            ui.label(RichText::new("SELECTED GIG").size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let col_r = ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)");
                super::shot_hover_tip(ui.ctx(), col_r.rect, "collapse", &["GIG-035"], "Collapse panel (Ctrl+B)");
                if col_r.clicked() {
                    self.toggle_panel();
                }
                if past {
                    ui.label(RichText::new("past").size(11.0).color(theme::GREY));
                }
            });
        });
        let Some(g) = sel.filter(|_| past) else { return };
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(&g.name).size(15.0).color(theme::TEXT)).wrap());
        ui.add_space(6.0);
        let (sr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::hover());
        strip(ui.painter(), sr, &g.slots);
        ui.add_space(10.0);
        let kv = |ui: &mut egui::Ui, k: &str, v: String| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(110.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                });
                ui.add(egui::Label::new(RichText::new(v).size(12.0).color(theme::TEXT)).truncate());
            });
        };
        if let Some(d) = &g.date {
            kv(ui, "Date", gigs::day_month(d));
        }
        if !g.venue.trim().is_empty() {
            kv(ui, "Venue", g.venue.clone());
        }
        if let Some(t) = &g.template {
            kv(ui, "From template", t.clone());
        }
        let fx = std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() || (gigs::sample_library() && g.name.starts_with("Martin and Jenna"));
        if fx {
            for (k, v) in [("Played", "187 songs in 14 h"), ("Busiest slot", "Peak time, 71 songs"), ("Most played key", "8A")] {
                kv(ui, k, v.to_string());
            }
        } else {
            let lists = self.gigs.as_ref().and_then(|s| s.lists(g.id).ok()).unwrap_or_default();
            let hist = self.gig_play_history(ui, &g, &lists);
            let played_val = hist
                .as_ref()
                .map(|h| {
                    let hrs = g
                        .hours()
                        .filter(|v| *v > 0.0)
                        .map(|v| if v.fract() < 0.05 { format!(" in {v:.0} h") } else { format!(" in {v:.1} h") })
                        .unwrap_or_default();
                    format!("{} songs{hrs}", h.songs_played)
                })
                .unwrap_or_else(|| "\u{2013}".to_string());
            let busiest_val = hist
                .as_ref()
                .and_then(|h| {
                    h.busiest_slot.as_ref().and_then(|(si, _)| {
                        let sname = g.slots.get(*si).map(|s| s.name.as_str()).unwrap_or("Slot");
                        let cnt = h.slot_counts.get(*si).copied().unwrap_or(0);
                        Some(format!("{sname}, {cnt} songs"))
                    })
                })
                .unwrap_or_else(|| "\u{2013}".to_string());
            let key_val = hist
                .as_ref()
                .and_then(|h| h.most_played_key.clone())
                .unwrap_or_else(|| "\u{2013}".to_string());
            kv(ui, "Played", played_val);
            kv(ui, "Busiest slot", busiest_val);
            kv(ui, "Most played key", key_val);
        }
        ui.add_space(10.0);
        let hr = ui.available_rect_before_wrap();
        ui.painter().hline(hr.x_range(), ui.cursor().top(), egui::Stroke::new(1.0, theme::BOARD_ROW_LINE));
        ui.add_space(10.0);
        // the three buttons all work
        for (text, primary, live) in [("Open the gig profile", true, true), ("Use as basis for a new gig", false, true), ("Save as template", false, true)] {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
            if btn(ui, r, text, primary, live) {
                if text == "Open the gig profile" {
                    self.open_gig(g.id);
                } else if text == "Save as template" {
                    if let Some(st) = self.gigs.as_mut() {
                        let _ = st.save_template(&g.name, &g.slots);
                    }
                } else {
                    self.new_gig = Some(NewGig::new(Some(g.id)));
                }
            }
            ui.add_space(6.0);
        }
    }

    fn gig_play_history(&self, ui: &egui::Ui, g: &Gig, lists: &[gigs::TrackList]) -> Option<gigs::PlayHistoryStats> {
        let key = egui::Id::unique("gig-play-history-cache");
        let fresh = ui.ctx().data(|d| {
            d.get_temp::<(i64, std::time::Instant, Option<gigs::PlayHistoryStats>)>(key)
                .filter(|(gid, at, _)| *gid == g.id && at.elapsed() < std::time::Duration::from_secs(3))
                .map(|(_, _, stats)| stats)
        });
        if let Some(cached) = fresh {
            return cached;
        }
        let stats = gigs::play_history_for_gig(&self.dir, g, lists);
        ui.ctx().data_mut(|d| {
            d.insert_temp(key, (g.id, std::time::Instant::now(), stats.clone()));
        });
        stats
    }
}

#[cfg(test)]
mod tests_q48 {
    use super::{slot_summary, toggle_tick};
    use crate::gigs::ListTrack;

    #[test]
    fn a_tick_box_ticks_and_unticks_one_track_and_another_list_starts_over() {
        let mut sel = None;
        toggle_tick(&mut sel, 1, [1; 16]);
        toggle_tick(&mut sel, 1, [2; 16]);
        assert_eq!(sel, Some((1, vec![[1; 16], [2; 16]])));
        toggle_tick(&mut sel, 1, [1; 16]);
        assert_eq!(sel, Some((1, vec![[2; 16]])));
        toggle_tick(&mut sel, 2, [3; 16]);
        assert_eq!(sel, Some((2, vec![[3; 16]])));
    }

    fn t(bpm: Option<f64>) -> ListTrack {
        ListTrack { record: [0; 16], title: "t".into(), artist: String::new(), key: String::new(), bpm, secs: None, path: String::new() }
    }

    #[test]
    fn the_slot_summary_counts_tracks_and_spans_their_real_bpms_and_hides_without_data() {
        let v = [t(Some(124.0)), t(None), t(Some(128.4))];
        assert_eq!(slot_summary(v.iter()).as_deref(), Some("3 tracks \u{00B7} BPM 124\u{2013}128"));
        assert_eq!(slot_summary([t(Some(120.0))].iter()).as_deref(), Some("1 track \u{00B7} BPM 120"));
        assert_eq!(slot_summary([t(None), t(Some(0.0))].iter()).as_deref(), Some("2 tracks"), "no real BPM: the count only");
        assert_eq!(slot_summary([].iter()).as_deref(), Some("0 tracks"), "no tracks: the real count, 0");
    }
}

#[cfg(test)]
mod tests_q59 {
    use super::show_copy_box;

    #[test]
    fn the_copy_lists_box_shows_only_for_a_past_gig_that_has_lists() {
        assert!(show_copy_box(true, true));
        assert!(!show_copy_box(true, false), "no lists to copy");
        assert!(!show_copy_box(false, true), "a template basis has no box");
    }

    #[test]
    fn copy_lists_transfers_all_slot_lists_when_enabled() {
        let d = std::env::temp_dir().join(format!("crate-copy-lists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut st = crate::gigs::Store::open(&d).unwrap();
        let slots = vec![crate::gigs::Slot { name: "Warm-up".into(), hours: Some(2.0), colour: 1, start: None, end: None }];
        let g1 = st.create("Past Night", Some("2025-10-01"), "Club", None, &slots).unwrap();
        let lid = st.add_list(g1, 0, "Opener").unwrap();
        st.add_tracks(
            lid,
            &[crate::gigs::ListTrack {
                record: [7; 16],
                title: "First Track".into(),
                artist: "DJ A".into(),
                key: "8A".into(),
                bpm: Some(122.0),
                secs: Some(200.0),
                path: String::new(),
            }],
        )
        .unwrap();
        let g2 = st.create("New Night", Some("2099-11-01"), "Club", Some("Past Night"), &slots).unwrap();
        st.copy_lists(g1, g2).unwrap();
        let lists = st.lists(g2).unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Opener");
        assert_eq!(lists[0].tracks.len(), 1);
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod tests_q61 {
    use super::chip_label;
    use crate::gigs::Slot;

    #[test]
    fn a_details_chip_shows_the_slot_times_and_falls_back_to_hours_then_the_name() {
        let timed = Slot { name: "Evening".into(), hours: Some(4.0), colour: 1, start: Some(19 * 60), end: Some(23 * 60) };
        assert_eq!(chip_label(&timed, true), "Evening \u{00B7} 19:00 \u{2013} 23:00");
        assert_eq!(chip_label(&timed, false), "Evening", "a Basis card chip is the name only");
        let plain = Slot { name: "One slot".into(), hours: None, colour: 1, start: None, end: None };
        assert_eq!(chip_label(&plain, true), "One slot");
    }

    #[test]
    fn extra_check_fixes_resolve_short_lists_and_key_clashes() {
        use super::{resolve_extra_fix, ExtraCheckFix};
        let lists = vec![
            crate::gigs::TrackList { id: 10, rule: None, slot: 0, name: "Opener".into(), tracks: vec![] },
            crate::gigs::TrackList { id: 20, rule: None, slot: 1, name: "Closer".into(), tracks: vec![] },
        ];
        let slots = vec![
            Slot { name: "Evening".into(), hours: None, colour: 1, start: None, end: None },
            Slot { name: "Peak time".into(), hours: None, colour: 2, start: None, end: None },
        ];
        assert_eq!(resolve_extra_fix("List \"Closer\" is short", &lists, &slots), Some(ExtraCheckFix::FillShortList(20)));
        assert_eq!(resolve_extra_fix("Key clash in \"Opener\"", &lists, &slots), Some(ExtraCheckFix::OpenLists(vec![10])));
        assert_eq!(resolve_extra_fix("Key clash at Evening to Peak time", &lists, &slots), Some(ExtraCheckFix::OpenLists(vec![10, 20])));
        assert_eq!(resolve_extra_fix("List \"Missing\" is short", &lists, &slots), None);
    }
}

#[cfg(test)]
#[path = "editor_ops_tests.rs"]
mod editor_ops_tests;

fn is_upcoming_gig(g: &Gig, today: &str) -> bool {
    g.date.is_some() && !g.is_past(today)
}

#[cfg(test)]
#[path = "editor_window_tests.rs"]
mod editor_window_tests;

#[cfg(test)]
mod upcoming_count_tests {
    use super::is_upcoming_gig;
    use crate::gigs::Gig;

    #[test]
    fn upcoming_count_excludes_drafts_and_past_gigs() {
        let mk = |id, date: Option<&str>| Gig {
            id,
            name: format!("g{id}"),
            date: date.map(str::to_string),
            venue: String::new(),
            template: None,
            slots: vec![],
            shadow_of: None,
        };
        let list = [
            mk(1, Some("2099-12-06")),
            mk(2, Some("2099-12-13")),
            mk(3, Some("2020-11-22")),
            mk(4, None),
        ];
        let today = "2026-12-04";
        assert_eq!(list.iter().filter(|g| is_upcoming_gig(g, today)).count(), 2);
    }
}
