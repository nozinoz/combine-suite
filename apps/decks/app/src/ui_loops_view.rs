//! The Loops view of the library browser (Track Collection > Loops): every stored loop as a row with name, length (beats), BPM, KEY, date
//! and source. Click selects, double-click loads (into the picked Loop Deck row, else the Loop Recorder), F2 or a click on the selected name
//! renames inline through `LoopStore::rename` (the one copy of the name, so the Recorded loops window and the pick list show the same), the
//! header sorts (a loop with no key is always last), and the key is lit by the rule the song list uses (`coll::key_highlighted` with the
//! reference deck's key, drawn in `widgets::key_color`). "Find keys" works out the key of the stored loops that have none, once, on demand,
//! on a worker thread (a heavy job: off by default, it says how many loops and how long first). Loops are Harvesta data; no music file is touched.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Ui, pos2, vec2};

use crate::app::{App, deck_name};
use crate::collection as coll;
use crate::engine::{Engine, NDECKS};
use crate::loop_store::{LoopInfo, LoopStore};
use crate::ui_loop_list::{ago, ListAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LvCol {
    Name,
    Beats,
    Bpm,
    Key,
    #[default]
    Date,
    Source,
}

/// A running or finished "Find keys" job (shared with its worker thread).
#[derive(Clone)]
pub struct FindJob {
    pub total: usize,
    pub done: Arc<AtomicUsize>,
    pub found: Arc<AtomicUsize>,
    pub finished: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct LvState {
    pub sel: Option<String>,
    /// the sort: column and ascending (the default is the date, newest first)
    pub sort: Option<(LvCol, bool)>,
    pub renaming: Option<(String, String)>,
    /// the rename box was just opened: its first frame takes the focus and selects all the text, so typing replaces the name
    pub rename_fresh: bool,
    /// "Find keys" was pressed: the count and the estimate are shown, waiting for the second click
    pub find_confirm: bool,
    pub find: Option<FindJob>,
}

/// Loops that could get a key from "Find keys": usable, no key yet, and long enough for the rule (12 s).
pub fn eligible(items: &[LoopInfo]) -> Vec<&LoopInfo> {
    items.iter().filter(|i| i.error.is_none() && i.key.is_none() && i.seconds() >= crate::keyhybrid::LOOP_KEY_MIN_SECONDS).collect()
}

/// A rough time for `n` loops: about a tenth of a second each (the audio is read, the key found, the manifest written).
pub fn estimate_text(n: usize) -> String {
    let s = (n as f64 * 0.1).ceil() as u64;
    if s < 60 { format!("about {} s", s.max(1)) } else { format!("about {} min", s.div_ceil(60)) }
}

/// Order the rows. A loop with no key goes last in either direction when sorting by key.
pub fn sort_items(items: &mut [LoopInfo], col: LvCol, asc: bool) {
    use std::cmp::Ordering as O;
    let keyrank = |k: Option<u8>| k.map(|k| { let (n, minor) = crate::track::open_key_number(k); (n, minor) });
    items.sort_by(|a, b| {
        let o = match col {
            LvCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            LvCol::Beats => a.beats.cmp(&b.beats),
            LvCol::Bpm => a.bpm.partial_cmp(&b.bpm).unwrap_or(O::Equal),
            LvCol::Date => a.created_ms.cmp(&b.created_ms),
            LvCol::Source => a.source.cmp(&b.source),
            LvCol::Key => {
                return match (keyrank(a.key), keyrank(b.key)) {
                    (None, None) => O::Equal,
                    (None, Some(_)) => O::Greater,
                    (Some(_), None) => O::Less,
                    (Some(x), Some(y)) => if asc { x.cmp(&y) } else { y.cmp(&x) },
                };
            }
        };
        if asc { o } else { o.reverse() }
    });
}

/// The key colour rule of the song list, for a loop's key.
pub fn key_lit(mode: u8, key: Option<u8>, reference: Option<u8>) -> bool {
    key.is_some_and(|k| coll::key_highlighted(mode, k, reference))
}

/// The worker's body: find the key of every eligible loop and write it. Music files are never touched; returns how many got a key.
pub fn find_keys_in(store: &LoopStore, ids: &[String], done: &AtomicUsize, found: &AtomicUsize) -> usize {
    for id in ids {
        if let Ok(l) = store.load(id) {
            let flat: Vec<f32> = l.samples.iter().flat_map(|f| [f[0], f[1]]).collect();
            if let Some((k, c)) = crate::keyhybrid::detect_loop_key(&flat, l.info.sample_rate) {
                if store.set_key(id, Some(k), Some(c)).is_ok() {
                    found.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    found.load(Ordering::Relaxed)
}

/// The status line under the Loops view: the loop count and the size they take of the limit, as the Recorded loops window says it.
pub fn loops_footer(n: usize, bytes: u64, limit: u64) -> String {
    format!("{n} {}, {} of {}", if n == 1 { "loop" } else { "loops" }, crate::ui_loop_list::mb(bytes), crate::ui_loop_list::mb(limit))
}

/// The loop of a Loop Deck a double-click goes into: the row last touched, else the first empty row, else row 1 (the X1 LOAD rule).
pub fn lane_target(touched: Option<u8>, first_empty: Option<usize>) -> usize {
    touched.map(|k| (k as usize).min(crate::loopdeck::LANES - 1)).or(first_empty).unwrap_or(0)
}

/// The edit box of an inline rename. On its first frame it takes the focus and selects ALL the text, so typing replaces the old name.
pub fn rename_box(ui: &mut Ui, rect: Rect, id: egui::Id, text: &mut String, fresh: bool) -> egui::Response {
    if fresh {
        let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
        st.store(ui.ctx(), id);
        ui.memory_mut(|m| m.request_focus(id));
    }
    ui.put(rect, egui::TextEdit::singleline(text).id(id).desired_width(rect.width()))
}

const ROW_H: f32 = 20.0;
const HEAD: f32 = 20.0;

impl App {
    pub(crate) fn loops_view(&mut self, ui: &mut Ui, rect: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(0x18, 0x18, 0x18));
        let mut items = self.mx.loops.items();
        let (scol, sasc) = self.mx.loops.lv.sort.unwrap_or((LvCol::Date, false));
        sort_items(&mut items, scol, sasc);
        // the key highlight reference, as in the song list
        let ref_deck = if self.lib.prefs.key_ref_focus { self.lib.focus_deck } else { eng.master_deck.unwrap_or(self.lib.focus_deck) };
        let rd = &eng.decks[ref_deck.min(NDECKS - 1)];
        let ref_key = crate::ui_browser::locked_key(rd.track.as_ref().and_then(|t| t.key), rd.keylock_active(rd.speed()), rd.key_total());
        let hl = self.lib.prefs.key_highlight;
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);

        // ---- the strip: Find keys and the pick note
        let strip = Rect::from_min_size(rect.min, vec2(rect.width(), 24.0));
        let mut sc = ui.new_child(egui::UiBuilder::new().max_rect(strip.shrink2(vec2(6.0, 2.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let elig: Vec<String> = eligible(&items).iter().map(|i| i.id.clone()).collect();
        if let Some(job) = self.mx.loops.lv.find.clone() {
            let (d, t) = (job.done.load(Ordering::Relaxed), job.total);
            if job.finished.load(Ordering::Relaxed) {
                sc.label(format!("Find keys: done, {} of {} loops got a key", job.found.load(Ordering::Relaxed), t));
                if sc.small_button("OK").clicked() {
                    self.mx.loops.lv.find = None;
                    self.mx.loops.refresh_now();
                }
            } else {
                sc.label(format!("Finding keys... {d} of {t}"));
                sc.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
        } else if self.mx.loops.lv.find_confirm {
            sc.label(format!("{} loops without a key and 12 s or longer; {}. Nothing else is changed.", elig.len(), estimate_text(elig.len())));
            // HV-139 (hold): a hot processor waits; "Start now" is the user's override
            let hot = crate::heatguard::hold_heavy();
            if hot {
                sc.label(egui::RichText::new(format!("Waiting for the processor to cool{}", crate::heatguard::hold_temp().map_or(String::new(), |t| format!(" ({t} C)")))).color(Color32::from_rgb(230, 150, 60)));
            }
            if !elig.is_empty() && sc.small_button(if hot { "Start now" } else { "Start" }).clicked() {
                if let Some(store) = self.mx.loops.store() {
                    let (done, found, finished) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
                    let job = FindJob { total: elig.len(), done: done.clone(), found: found.clone(), finished: finished.clone() };
                    let ids = elig.clone();
                    std::thread::Builder::new()
                        .name("find-keys".into())
                        .spawn(move || {
                            find_keys_in(&store, &ids, &done, &found);
                            finished.store(true, Ordering::Relaxed);
                        })
                        .ok();
                    self.mx.loops.lv.find = Some(job);
                }
                self.mx.loops.lv.find_confirm = false;
            }
            if sc.small_button("Cancel").clicked() {
                self.mx.loops.lv.find_confirm = false;
            }
        } else if sc.small_button("Find keys...").on_hover_text("One time, on demand: work out the key of the stored loops that have none (it shows the count and the time first)").clicked() {
            self.mx.loops.lv.find_confirm = true;
        }
        if let Some((d, k)) = self.mx.loops.pick {
            sc.label(egui::RichText::new(format!("Double-click a loop for Loop Deck {}, loop {}", deck_name(d), k + 1)).color(Color32::from_rgb(120, 200, 120)));
        }

        // ---- the header
        let top = rect.top() + 24.0;
        let cols: [(LvCol, &str, f32); 6] = [(LvCol::Name, "NAME", 0.0), (LvCol::Beats, "BEATS", 0.42), (LvCol::Bpm, "BPM", 0.52), (LvCol::Key, "KEY", 0.62), (LvCol::Date, "DATE", 0.72), (LvCol::Source, "SOURCE", 0.86)];
        let xs = |f: f32| rect.left() + 6.0 + (rect.width() - 12.0) * f;
        let head = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), HEAD));
        ui.painter().rect_filled(head, CornerRadius::ZERO, Color32::from_gray(38));
        for (c, name, f) in cols {
            let cr = Rect::from_min_max(pos2(xs(f), top), pos2(xs(f) + 60.0, top + HEAD));
            let resp = ui.interact(cr, ui.scope_id().with(("lvhead", name)), Sense::click());
            let on = scol == c;
            ui.painter().text(pos2(xs(f), top + HEAD / 2.0), Align2::LEFT_CENTER, if on { format!("{name} {}", if sasc { "^" } else { "v" }) } else { name.to_string() }, FontId::proportional(11.0), if on { Color32::WHITE } else { Color32::from_gray(170) });
            if resp.clicked() {
                self.mx.loops.lv.sort = Some(if on { (c, !sasc) } else { (c, true) });
            }
        }

        // ---- the rows
        let body = Rect::from_min_max(pos2(rect.left(), top + HEAD), rect.max);
        if items.is_empty() {
            ui.painter().text(pos2(body.left() + 10.0, body.top() + 14.0), Align2::LEFT_CENTER, "No loops yet. Every loop the Loop Recorder records is kept here.", FontId::proportional(12.0), Color32::from_gray(140));
        }
        let mut loads: Vec<String> = Vec::new();
        let f2 = ui.input(|i| i.key_pressed(egui::Key::F2));
        let mut bodyui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        egui::ScrollArea::vertical().id_salt("loops-view").auto_shrink([false, false]).show(&mut bodyui, |ui| {
            for it in &items {
                let (rr, resp) = ui.allocate_exact_size(vec2(rect.width(), ROW_H), Sense::click());
                let sel = self.mx.loops.lv.sel.as_deref() == Some(it.id.as_str());
                if sel {
                    ui.painter().rect_filled(rr, CornerRadius::ZERO, Color32::from_rgb(40, 62, 92));
                } else if resp.hovered() {
                    ui.painter().rect_filled(rr, CornerRadius::ZERO, Color32::from_gray(30));
                }
                let usable = it.error.is_none();
                let tc = if usable { Color32::from_gray(215) } else { Color32::from_gray(110) };
                let cy = rr.center().y;
                let fid = FontId::proportional(12.0);
                let renaming_here = matches!(&self.mx.loops.lv.renaming, Some((id, _)) if *id == it.id);
                if renaming_here {
                    let nr = Rect::from_min_max(pos2(xs(0.0), rr.top()), pos2(xs(0.40), rr.bottom()));
                    let mut done_rename = false;
                    let store = self.mx.loops.store();
                    let fresh = std::mem::take(&mut self.mx.loops.lv.rename_fresh);
                    if let Some((id, text)) = &mut self.mx.loops.lv.renaming {
                        let eid = ui.scope_id().with(("lvrename", id.as_str()));
                        let r = rename_box(ui, nr, eid, text, fresh);
                        let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                        if esc {
                            done_rename = true;
                        } else if r.lost_focus() && !fresh {
                            if enter {
                                if let Some(s) = &store {
                                    if let Err(e) = s.rename(id, text) {
                                        self.mx.loops.message = Some(e);
                                    }
                                }
                                self.mx.loops.refresh_now();
                            }
                            done_rename = true;
                        }
                    }
                    if done_rename {
                        self.mx.loops.lv.renaming = None;
                    }
                } else {
                    ui.painter().with_clip_rect(Rect::from_min_max(pos2(xs(0.0), rr.top()), pos2(xs(0.41), rr.bottom()))).text(pos2(xs(0.0), cy), Align2::LEFT_CENTER, &it.name, fid.clone(), tc);
                }
                if usable {
                    ui.painter().text(pos2(xs(0.42), cy), Align2::LEFT_CENTER, it.beats.to_string(), fid.clone(), tc);
                    ui.painter().text(pos2(xs(0.52), cy), Align2::LEFT_CENTER, if it.bpm > 0.0 { format!("{:.1}", it.bpm) } else { "-".into() }, fid.clone(), tc);
                    match it.key {
                        Some(k) => {
                            let col = if key_lit(hl, it.key, ref_key) { crate::widgets::key_color(k) } else { tc };
                            ui.painter().text(pos2(xs(0.62), cy), Align2::LEFT_CENTER, crate::track::key_label(k), fid.clone(), col);
                        }
                        None => {
                            ui.painter().text(pos2(xs(0.62), cy), Align2::LEFT_CENTER, "-", fid.clone(), Color32::from_gray(90));
                        }
                    }
                    ui.painter().text(pos2(xs(0.72), cy), Align2::LEFT_CENTER, ago(now_ms, it.created_ms), fid.clone(), Color32::from_gray(150));
                    ui.painter().text(pos2(xs(0.86), cy), Align2::LEFT_CENTER, &it.source, fid.clone(), Color32::from_gray(150));
                } else if let Some(e) = &it.error {
                    ui.painter().text(pos2(xs(0.42), cy), Align2::LEFT_CENTER, e, FontId::proportional(11.0), Color32::from_rgb(230, 150, 60));
                }
                if resp.clicked() && !renaming_here {
                    // a click on the name of the loop that is selected already edits it (as a rename in the song list)
                    let on_name = resp.interact_pointer_pos().is_some_and(|p| p.x < xs(0.41));
                    if sel && on_name && usable {
                        self.mx.loops.lv.renaming = Some((it.id.clone(), it.name.clone()));
                        self.mx.loops.lv.rename_fresh = true;
                    }
                    self.mx.loops.lv.sel = Some(it.id.clone());
                }
                if resp.double_clicked() && usable {
                    self.mx.loops.lv.sel = Some(it.id.clone());
                    self.mx.loops.lv.renaming = None;
                    loads.push(it.id.clone());
                }
                if sel && f2 && usable && self.mx.loops.lv.renaming.is_none() {
                    self.mx.loops.lv.renaming = Some((it.id.clone(), it.name.clone()));
                    self.mx.loops.lv.rename_fresh = true;
                }
            }
        });
        for id in loads {
            // double-click: into the loop of the shown Loop Deck (the X1 LOAD rule); into the Loop Recorder only when no Loop Deck is open;
            // a pick opened from a Loop Deck row (the strip above) keeps its own row
            match if self.mx.loops.pick.is_some() { None } else { self.shown_loop_deck(eng) } {
                Some(d) => {
                    let first_empty = eng.loopdecks[d].as_ref().and_then(|ld| ld.lanes.iter().position(|l| l.rec.state == crate::looprec::State::Empty));
                    let k = lane_target(self.mx.loops.touched[d], first_empty);
                    self.load_stored_loop_to_lane(&id, d, k, eng);
                }
                None => self.on_list_action(ListAction::Load(id), eng),
            }
        }
    }

    /// The Loop Deck that is shown: the focus deck when it is one, else the first deck in Loop Deck mode.
    fn shown_loop_deck(&self, eng: &Engine) -> Option<usize> {
        let is = |d: usize| d < NDECKS && eng.decks[d].loopdeck && eng.loopdecks[d].is_some();
        if is(self.lib.focus_deck) { Some(self.lib.focus_deck) } else { (0..NDECKS).find(|&d| is(d)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, key: Option<u8>, created: u64, frames: u64) -> LoopInfo {
        LoopInfo { id: name.into(), name: name.into(), created_ms: created, beats: 8, bpm: 125.0, source: "Main".into(), sample_rate: 1000, frames, bytes: 0, key, key_conf: None, error: None }
    }

    #[test]
    fn sorting_by_key_puts_loops_without_a_key_last_in_both_directions() {
        let mut v = vec![info("none", None, 1, 20_000), info("b", Some(5), 2, 20_000), info("a", Some(0), 3, 20_000)];
        sort_items(&mut v, LvCol::Key, true);
        assert_eq!(v.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a", "b", "none"]);
        sort_items(&mut v, LvCol::Key, false);
        assert_eq!(v.last().unwrap().name, "none");
        assert_eq!(v[0].name, "b");
        sort_items(&mut v, LvCol::Date, false);
        assert_eq!(v[0].name, "a", "newest first");
        sort_items(&mut v, LvCol::Name, true);
        assert_eq!(v[0].name, "a");
    }

    #[test]
    fn the_loop_key_is_lit_by_the_song_rule() {
        for mode in 0..4u8 {
            for k in 0..24u8 {
                for r in [None, Some(0u8), Some(7), Some(13)] {
                    assert_eq!(key_lit(mode, Some(k), r), coll::key_highlighted(mode, k, r), "mode {mode} key {k} ref {r:?}");
                }
            }
        }
        assert!(!key_lit(1, None, Some(3)), "a loop with no key is never lit");
    }

    #[test]
    fn only_usable_keyless_loops_of_twelve_seconds_or_more_are_offered_to_find_keys() {
        let mut broken = info("broken", None, 1, 20_000);
        broken.error = Some("x".into());
        let v = vec![info("long", None, 1, 13_000), info("short", None, 2, 11_000), info("has", Some(3), 3, 13_000), broken];
        assert_eq!(eligible(&v).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["long"]);
        assert_eq!(estimate_text(30), "about 3 s");
        assert_eq!(estimate_text(1200), "about 2 min");
    }

    #[test]
    fn find_keys_runs_over_the_stored_loops_and_leaves_the_rest_alone() {
        let d = std::env::temp_dir().join(format!("hv_lv_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = LoopStore::open(&d, crate::loop_store::DEFAULT_LIMIT).unwrap();
        let sr = 8000u32;
        let id = s.keep(&crate::loop_store::NewLoop { samples: vec![[0.0, 0.0]; sr as usize * 13], sample_rate: sr, bpm: 100.0, beats: 8, source: "Main".into(), ..Default::default() }).unwrap();
        let (done, found) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let n = find_keys_in(&s, &[id.clone(), "gone".into()], &done, &found);
        assert_eq!((n, done.load(Ordering::Relaxed)), (0, 2), "silence gets no key; a missing loop is skipped; both are counted done");
        assert_eq!(s.list()[0].key, None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_footer_counts_loops_and_their_size() {
        assert_eq!(loops_footer(12, 2 << 20, 2 << 30), "12 loops, 2 MB of 2.0 GB");
        assert_eq!(loops_footer(1, 0, 2 << 30), "1 loop, 0 MB of 2.0 GB");
        assert_eq!(loops_footer(0, 0, 2 << 30), "0 loops, 0 MB of 2.0 GB");
    }

    #[test]
    fn a_double_click_goes_to_the_touched_row_else_the_first_empty_else_row_one() {
        assert_eq!(lane_target(Some(5), Some(1)), 5);
        assert_eq!(lane_target(None, Some(2)), 2);
        assert_eq!(lane_target(None, None), 0);
        assert_eq!(lane_target(Some(200), None), crate::loopdeck::LANES - 1);
    }

    #[test]
    fn typing_in_a_fresh_rename_box_replaces_the_old_name() {
        let ctx = egui::Context::default();
        let mut text = String::from("Loop 3");
        let id = egui::Id::new("t");
        let mut frame = |text: &mut String, fresh: bool, events: Vec<egui::Event>| {
            let raw = egui::RawInput { events, focused: true, ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                let r = ui.max_rect();
                rename_box(ui, Rect::from_min_size(r.min, vec2(200.0, 20.0)), id, text, fresh);
            });
        };
        frame(&mut text, true, vec![]);
        frame(&mut text, false, vec![egui::Event::Text("Morning".into())]);
        assert_eq!(text, "Morning", "all of the old name was selected, so the typed text replaced it");
    }
}
