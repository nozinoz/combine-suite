//! HV-172: Preferences tidy-up. Collapsible panels with a one-line summary when closed, a record of what each page
//! holds (for the search box and the "changed" marks), and a highlight for a setting the search jumped to.
//!
//! The Preferences pages keep Traktor's look and order. Each section heading of a page becomes a panel (`panel`): the same
//! title with a small arrow; closed, it shows a grey one-line summary of its current values. Open and closed states are
//! remembered per user (`Prefs::panels`). Nothing is removed and every setting keeps working: the panels only fold what is
//! already there.
//!
//! The page code draws on the UI thread only, so the state lives in a thread-local, like `ui_settings`' other helpers.

use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};

use crate::ui_settings::{PAGES, fs, row_h, vs};
use crate::widgets::{font, grey};

const ACCENT: Color32 = Color32::from_rgb(0x44, 0x8b, 0xf6);
/// How long the highlight on a found setting stays, seconds.
const HIGHLIGHT_SECS: f64 = 4.0;

/// One setting as the pages draw it: where it is and what it is called (the search index).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub page: usize,
    pub panel_key: String,
    pub panel: String,
    pub label: String,
    /// Other words that belong to the setting (the texts of its check boxes).
    pub extra: String,
}

/// One panel as the pages draw it: the summary and whether any value in it differs from the default.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelInfo {
    pub page: usize,
    pub key: String,
    pub title: String,
    pub summary: String,
    pub changed: bool,
}

struct Target {
    page: usize,
    label: String,
    until: f64,
    scrolled: bool,
}

#[derive(Default)]
struct Tidy {
    /// The states the user set (panel key -> open); a panel not in here is as its page says.
    explicit: HashMap<String, bool>,
    dirty: bool,
    page: usize,
    seen: HashMap<String, u32>,
    panel_key: String,
    panel_title: String,
    row: Option<(String, String)>,
    collecting: bool,
    items: Vec<Item>,
    panels: Vec<PanelInfo>,
    target: Option<Target>,
    expand: Option<(usize, bool)>,
    /// What each closed panel says (built each frame by `prefs_summary`), and how many settings each panel holds.
    summaries: HashMap<String, (String, bool)>,
    counts: HashMap<String, usize>,
    synced: Option<String>,
}

thread_local! {
    static TIDY: RefCell<Tidy> = RefCell::new(Tidy::default());
}

fn with<R>(f: impl FnOnce(&mut Tidy) -> R) -> R {
    TIDY.with(|t| f(&mut t.borrow_mut()))
}

fn clean(s: &str) -> String {
    s.replace(['|', '=', '\t', '\n'], " ")
}

/// The summaries for this frame (key -> (text, changed)).
pub fn set_summaries(s: HashMap<String, (String, bool)>) {
    with(|t| t.summaries = s)
}

/// The settings counted in each panel by the last collect pass (what a panel with no summary says).
pub fn set_counts(c: HashMap<String, usize>) {
    with(|t| t.counts = c)
}

/// Takes the saved states `s` if they are not the ones already in use (Preferences were imported or reset).
pub fn load_if_new(s: &str) {
    let same = with(|t| t.synced.as_deref() == Some(s));
    if !same {
        load(s);
        mark_synced(s);
    }
}

/// `s` is what the settings hold now.
pub fn mark_synced(s: &str) {
    with(|t| t.synced = Some(s.to_string()))
}

/// The saved states: `key=1|key=0|...` (only the panels the user opened or closed).
pub fn save() -> String {
    with(|t| {
        let mut v: Vec<_> = t.explicit.iter().map(|(k, o)| format!("{}={}", clean(k), if *o { 1 } else { 0 })).collect();
        v.sort();
        v.join("|")
    })
}

/// Takes the saved states from `s` (as `save` wrote them), replacing the current ones.
pub fn load(s: &str) {
    with(|t| {
        t.explicit.clear();
        for part in s.split('|') {
            if let Some((k, v)) = part.rsplit_once('=') {
                if !k.is_empty() {
                    t.explicit.insert(k.to_string(), v == "1");
                }
            }
        }
        t.dirty = false;
    })
}

/// True once after a panel was opened or closed (the caller then saves).
pub fn take_dirty() -> bool {
    with(|t| std::mem::replace(&mut t.dirty, false))
}

/// A page starts: panels of the same title on one page get distinct keys.
pub fn begin_page(page: usize) {
    with(|t| {
        t.page = page;
        t.seen.clear();
        t.panel_key.clear();
        t.panel_title.clear();
        t.row = None;
    })
}

/// "Expand all" / "Collapse all" for one page: applied to its panels as they are drawn next.
pub fn expand_all(page: usize, open: bool) {
    with(|t| t.expand = Some((page, open)))
}

/// The page is done: a pending expand/collapse for it has been applied.
pub fn end_page() {
    with(|t| {
        // not in a collect pass: that one draws every page only to record it and would eat the request before the page is shown
        if !t.collecting && t.expand.is_some_and(|(p, _)| p == t.page) {
            t.expand = None;
        }
    })
}

/// Opens the panel `key` (a search result's panel).
pub fn open_panel(key: &str) {
    with(|t| {
        t.explicit.insert(key.to_string(), true);
        t.dirty = true;
    })
}

/// The setting the search jumped to: highlighted and scrolled into view on its page.
pub fn set_target(page: usize, label: &str) {
    with(|t| t.target = Some(Target { page, label: label.to_string(), until: 0.0, scrolled: false }))
}

// ---- the collect pass -------------------------------------------------------------------------------------------

/// Starts a pass that draws pages only to record what they hold.
pub fn begin_collect() {
    with(|t| {
        t.collecting = true;
        t.items.clear();
        t.panels.clear();
    })
}

pub fn end_collect() -> (Vec<Item>, Vec<PanelInfo>) {
    with(|t| {
        t.collecting = false;
        t.row = None;
        (std::mem::take(&mut t.items), std::mem::take(&mut t.panels))
    })
}

/// Whether a collect pass is running (pages then draw every panel's content).
pub fn collecting() -> bool {
    with(|t| t.collecting)
}

// ---- called by the row and check box helpers ----------------------------------------------------------------------

/// A labelled row starts (its check boxes add their texts to it).
pub fn row_begin(label: &str) {
    with(|t| t.row = Some((label.to_string(), String::new())));
}

/// A check box text inside a row: another word the setting can be found by.
pub fn row_word(text: &str) {
    with(|t| {
        if let Some((_, extra)) = t.row.as_mut() {
            if !extra.is_empty() {
                extra.push(' ');
            }
            extra.push_str(text);
        }
    })
}

/// A check box that is not inside a row is a setting of its own.
pub fn lone_check(ui: &Ui, text: &str, rect: Rect) {
    let inside = with(|t| t.row.is_some());
    if inside {
        row_word(text);
    } else {
        note(ui, text, "", rect);
    }
}

/// A row is done: record it, and highlight it if the search jumped here.
pub fn row_end(ui: &Ui, rect: Rect) {
    let Some((label, extra)) = with(|t| t.row.take()) else { return };
    // a row with no label of its own (its check boxes carry the words) is found by those words
    if label.trim().is_empty() {
        if !extra.trim().is_empty() {
            note(ui, &extra, "", rect);
        }
        return;
    }
    note(ui, &label, &extra, rect);
}

fn note(ui: &Ui, label: &str, extra: &str, rect: Rect) {
    let hit = with(|t| {
        if t.collecting {
            let item = Item { page: t.page, panel_key: t.panel_key.clone(), panel: t.panel_title.clone(), label: label.to_string(), extra: extra.to_string() };
            t.items.push(item);
            return false;
        }
        let page = t.page;
        let Some(tg) = t.target.as_mut() else { return false };
        if tg.page != page || !tg.label.eq_ignore_ascii_case(label) {
            return false;
        }
        let now = ui.input(|i| i.time);
        if tg.until == 0.0 {
            tg.until = now + HIGHLIGHT_SECS;
        }
        if now > tg.until {
            return false;
        }
        let first = !tg.scrolled;
        tg.scrolled = true;
        if first {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        true
    });
    if hit {
        let r = rect.expand(2.0);
        ui.painter().rect_filled(r, CornerRadius::from(2.0), ACCENT.gamma_multiply(0.18));
        ui.painter().rect_stroke(r, CornerRadius::from(2.0), egui::Stroke::new(1.5, ACCENT), egui::StrokeKind::Outside);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

// ---- the panel -------------------------------------------------------------------------------------------------

/// A page section as a panel: the section's title with an arrow; closed, a one-line summary of its values. Returns
/// whether the body is to be drawn. `changed`: a value in it differs from the default (a dot on the closed panel).
/// `default_open`: how it starts (everyday sections open, one-time set-up and rarely changed ones closed).
pub fn panel(ui: &mut Ui, title: &str, default_open: bool) -> bool {
    panel_eye(ui, title, None, default_open)
}

/// `panel` with the eye icon after the title (the section is saved in each layout), `eye` its hover text.
pub fn panel_eye(ui: &mut Ui, title: &str, eye: Option<&str>, default_open: bool) -> bool {
    let (key, collecting, forced) = with(|t| {
        let n = t.seen.entry(title.to_string()).or_insert(0);
        *n += 1;
        let page = PAGES.get(t.page).copied().unwrap_or("");
        let key = if *n > 1 { format!("{page}/{title}#{n}") } else { format!("{page}/{title}") };
        t.panel_key = key.clone();
        t.panel_title = title.to_string();
        t.row = None;
        let forced = t.expand.filter(|(p, _)| *p == t.page).map(|(_, o)| o);
        if let Some(o) = forced {
            if !t.collecting && t.explicit.get(&key) != Some(&o) {
                t.explicit.insert(key.clone(), o);
                t.dirty = true;
            }
        }
        if t.collecting {
            let (summary, changed) = t.summaries.get(&key).cloned().unwrap_or_default();
            let info = PanelInfo { page: t.page, key: key.clone(), title: title.to_string(), summary, changed };
            t.panels.push(info);
        }
        (key, t.collecting, forced)
    });
    if collecting {
        return true;
    }
    let open = forced.unwrap_or_else(|| with(|t| t.explicit.get(&key).copied().unwrap_or(default_open)));
    let (summary, changed) = with(|t| match t.summaries.get(&key) {
        Some(s) => s.clone(),
        None => (t.counts.get(&key).map(|n| if *n == 1 { "1 setting".to_string() } else { format!("{n} settings") }).unwrap_or_default(), false),
    });
    let k = crate::ui_settings::scale();
    // HV-264: a little less space above each section than the 1.1.0 look (8 -> 5)
    ui.add_space(5.0 * vs());
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h()), Sense::click());
    let resp = resp.on_hover_text(if open { "Click to close this section" } else { "Click to open this section" });
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, CornerRadius::ZERO, grey(46));
    }
    // the arrow: down when open, right when closed
    let c = pos2(r.left() + 8.0 * k, r.center().y);
    let a = 4.0 * k;
    let pts = if open { vec![c + vec2(-a, -a * 0.5), c + vec2(a, -a * 0.5), c + vec2(0.0, a * 0.6)] } else { vec![c + vec2(-a * 0.5, -a), c + vec2(a * 0.6, 0.0), c + vec2(-a * 0.5, a)] };
    p.add(egui::Shape::convex_polygon(pts, grey(190), egui::Stroke::NONE));
    let tx = r.left() + 18.0 * k;
    let galley = p.layout_no_wrap(title.to_string(), font(fs(11.5)), Color32::WHITE);
    let tw = galley.size().x;
    p.galley(pos2(tx, r.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    let mut after = tx + tw;
    if let Some(tip) = eye {
        // the original's eye icon: the section is saved in each layout
        let c = pos2(after + 14.0 * k, r.center().y);
        let n = 14;
        let mut pts = Vec::new();
        for s in [-1.0f32, 1.0] {
            for i in 0..=n {
                let t = if s < 0.0 { i as f32 / n as f32 } else { 1.0 - i as f32 / n as f32 };
                let x = -1.0 + 2.0 * t;
                pts.push(pos2(c.x + x * 7.0 * k, c.y + s * (1.0 - x * x) * 3.6 * k));
            }
        }
        p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.2, grey(175))));
        p.circle_filled(c, 2.2 * k, grey(175));
        ui.interact(Rect::from_center_size(c, vec2(20.0 * k, 14.0 * k)), resp.id.with("eye"), Sense::hover()).on_hover_text(tip);
        after = c.x + 9.0 * k;
    }
    let p = ui.painter();
    if !open {
        let mut x = after + 10.0 * k;
        if changed {
            p.circle_filled(pos2(x + 2.5, r.center().y), 2.5 * k.max(1.0), ACCENT);
            x += 10.0 * k;
        }
        if !summary.is_empty() {
            let clip = Rect::from_min_max(pos2(x, r.top()), r.right_bottom());
            let g = p.with_clip_rect(clip.intersect(p.clip_rect()));
            g.text(pos2(x, r.center().y), Align2::LEFT_CENTER, summary, font(fs(10.5)), grey(140));
        }
    }
    ui.add_space(2.0 * vs());
    if resp.clicked() {
        with(|t| {
            t.explicit.insert(key, !open);
            t.dirty = true;
        });
        return !open;
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_save_and_load_round_trip_and_ignore_junk() {
        load("");
        with(|t| {
            t.explicit.insert("Audio Setup/Latency".into(), false);
            t.explicit.insert("Mixer/Crossfader".into(), true);
        });
        let s = save();
        assert_eq!(s, "Audio Setup/Latency=0|Mixer/Crossfader=1");
        load("junk|=1|Mixer/Crossfader=1");
        assert_eq!(save(), "Mixer/Crossfader=1");
        load(&s);
        assert_eq!(save(), s);
        assert!(!take_dirty(), "loading is not a change");
        load("");
    }
}
