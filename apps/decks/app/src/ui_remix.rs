//! HV-020: the Remix Deck on screen and its loading. The deck's waveform area shows the Sample
//! Grid: four slot columns, each with its volume, mute and filter on top and four cells of the
//! page shown (4 pages of 16 cells). A click on a cell plays it on the next quantise boundary
//! (and starts the deck: Auto-Enable Deck Play), Shift+click stops the slot; the cell's
//! right-click menu loads a sample, captures a deck's loop into it, sets its Play Mode and Sync,
//! or clears it. Samples and Remix Sets are decoded on a thread of their own (`poll_remix` puts
//! them on the deck when they arrive).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::{App, deck_name};
use crate::engine::{Deck, Engine, LOOP_SIZES, NDECKS};
use crate::remix::{self, Cell, NCELLS, NSLOTS, PlayMode, QUANT_BEATS, QUANT_NAMES, RemixSet};
use crate::widgets::*;

/// A deck's flavour (Traktor's Deck Flavor Selector).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flavor {
    Track,
    Remix,
    Stem,
    Live,
    /// HV-156: the Loop Recorder tool hosted in a deck slot (ui_loopdeck.rs).
    Loop,
}

/// Cells shown per slot (one page).
pub const PAGE_CELLS: usize = 4;
pub const NPAGES: usize = NCELLS / PAGE_CELLS;

/// Slot colours (Traktor's slot heads are coloured per slot; **estimated** colours).
pub const SLOT_COLORS: [Color32; NSLOTS] = [
    Color32::from_rgb(0xe8, 0x6e, 0x28),
    Color32::from_rgb(0x44, 0x8b, 0xf6),
    Color32::from_rgb(0x14, 0xc3, 0x0d),
    Color32::from_rgb(0xd0, 0x4c, 0xd8),
];

enum Job {
    /// A sample for deck, slot, cell.
    Cell(usize, usize, usize, Receiver<Result<Cell, String>>),
    /// A Remix Set for a deck.
    Set(usize, Receiver<Result<(RemixSet, Vec<String>), String>>),
}

/// The user interface's Remix Deck state.
#[derive(Default)]
pub struct RemixUi {
    jobs: Vec<Job>,
    /// Loop Recorder captures on their way: tag, deck, slot, cell, beats, rate.
    grabs: Vec<(u64, usize, usize, usize, f64, f32)>,
    next_tag: u64,
    pub page: [usize; NDECKS],
    /// Flavour changes asked for by the menus (carried out in `poll_remix`).
    pub flavor_req: Vec<(usize, Flavor)>,
}

impl App {
    /// The flavour of deck d, as the preferences have it.
    pub fn deck_flavor(&self, d: usize) -> Flavor {
        if self.prefs.remix_flavor[d] {
            Flavor::Remix
        } else if self.prefs.live_flavor[d] {
            Flavor::Live
        } else if self.prefs.loop_flavor[d] {
            Flavor::Loop
        } else if self.prefs.stem_flavor[d] {
            Flavor::Stem
        } else {
            Flavor::Track
        }
    }

    /// Deck d becomes a Remix Deck (its track is unloaded) or leaves it (its cells stop). Track
    /// and Stem Deck go on through `set_flavor` (stems).
    pub fn set_deck_flavor(&mut self, d: usize, f: Flavor, eng: &mut Engine) {
        if d >= NDECKS || self.deck_flavor(d) == f {
            return;
        }
        // HV-156 (the user: a deck that is playing is never swapped out): it has to be stopped first
        if f == Flavor::Loop {
            if let Some(why) = crate::loopdeck::convert_blocker(&deck_name(d), eng.decks[d].playing) {
                self.message = why;
                return;
            }
        }
        if self.prefs.live_flavor[d] {
            eng.decks[d].live = false;
            self.prefs.live_flavor[d] = false;
        }
        if self.prefs.loop_flavor[d] {
            self.leave_loop_deck(d, eng);
        }
        if f == Flavor::Loop {
            // HV-156: a release build does not offer the Loop Deck (the test script and a saved flavour cannot bring it back either)
            if crate::build_info::loop_deck_offered() {
                self.enter_loop_deck(d, eng);
            }
            return;
        }
        if f == Flavor::Remix || f == Flavor::Live {
            if self.prefs.remix_flavor[d] {
                eng.decks[d].rmx.stop_all();
                eng.decks[d].rmx.on = false;
                self.prefs.remix_flavor[d] = false;
            }
            self.set_flavor(d, false, eng);
            let deck = &mut eng.decks[d];
            deck.eject();
            if f == Flavor::Remix {
                deck.rmx.on = true;
                self.prefs.remix_flavor[d] = true;
            } else {
                deck.live = true;
                self.prefs.live_flavor[d] = true;
                // one Live Input deck takes the input (the first, as the engine does)
                if let Some(o) = (0..NDECKS).find(|&o| o != d && self.prefs.live_flavor[o]) {
                    self.message = format!("Deck {} is a Live Input deck too: the input plays on the first one", deck_name(o));
                }
            }
            crate::health::event("deck_flavor", &format!("deck {}: {}", deck_name(d), if f == Flavor::Remix { "Remix Deck" } else { "Live Input" }));
            self.save_settings(eng);
            return;
        }
        if self.prefs.remix_flavor[d] {
            let deck = &mut eng.decks[d];
            deck.rmx.stop_all();
            deck.playing = false;
            deck.rmx.on = false;
            self.prefs.remix_flavor[d] = false;
            if f == Flavor::Track {
                crate::health::event("deck_flavor", &format!("deck {}: Track Deck", deck_name(d)));
                self.save_settings(eng);
            }
        }
        if f == Flavor::Stem || f == Flavor::Track {
            self.set_flavor(d, f == Flavor::Stem, eng);
        }
    }

    /// Once per frame: flavour changes, the decks' Remix flag kept to the preferences, and
    /// samples or sets that finished loading.
    pub fn poll_remix(&mut self, eng: &mut Engine) {
        // the stem menus' requests (Track / Stem Deck) end a Remix Deck first
        let asked: Vec<usize> = self.flavor_req.iter().map(|r| r.0).collect();
        for d in asked {
            if d < NDECKS && self.prefs.live_flavor[d] {
                eng.decks[d].live = false;
                self.prefs.live_flavor[d] = false;
            }
            if d < NDECKS && self.prefs.loop_flavor[d] {
                self.leave_loop_deck(d, eng);
            }
            if d < NDECKS && self.prefs.remix_flavor[d] {
                let deck = &mut eng.decks[d];
                deck.rmx.stop_all();
                deck.playing = false;
                deck.rmx.on = false;
                self.prefs.remix_flavor[d] = false;
            }
        }
        for (d, f) in std::mem::take(&mut self.rmx_ui.flavor_req) {
            self.set_deck_flavor(d, f, eng);
        }
        for d in 0..NDECKS {
            if eng.decks[d].rmx.on != self.prefs.remix_flavor[d] {
                eng.decks[d].rmx.on = self.prefs.remix_flavor[d];
            }
            if eng.decks[d].live != self.prefs.live_flavor[d] {
                eng.decks[d].live = self.prefs.live_flavor[d];
            }
            if eng.decks[d].loopdeck != self.prefs.loop_flavor[d] {
                eng.decks[d].loopdeck = self.prefs.loop_flavor[d];
            }
            // a Loop Deck restored from the saved flavours has its loops made now (on this thread)
            if self.prefs.loop_flavor[d] && eng.loopdecks[d].is_none() {
                eng.loopdecks[d] = Some(Box::new(crate::loopdeck::LoopDeck::new(eng.out_sr)));
            }
            // a track put on a Remix, Live Input or Loop deck some other way (a session restored at
            // start): unloaded, or it could become tempo master with a playhead that never moves
            if (self.prefs.remix_flavor[d] || self.prefs.live_flavor[d] || self.prefs.loop_flavor[d]) && eng.decks[d].track.is_some() {
                let keep = eng.decks[d].playing && self.prefs.remix_flavor[d];
                eng.decks[d].eject();
                eng.decks[d].playing = keep;
            }
        }
        for (tag, buf) in self.link.take_grabs() {
            if let Some((d, k)) = crate::loopdeck::peaks_tag_of(tag) {
                // HV-156 (sizes): a loop's picture, reduced here from the audio side's copy
                self.mx.lview[d].peaks[k] = crate::loopdeck::peaks_of(&buf, crate::loopdeck::PEAK_N);
                self.mx.lview[d].peaks_gen[k] += 1;
                continue;
            }
            if tag >= crate::ui_master::LOOP_SAVE_TAG {
                // a finished loop for the loop store (HV-114), not a Remix capture
                self.mx.saved_bufs.push((tag, buf));
                continue;
            }
            let Some(k) = self.rmx_ui.grabs.iter().position(|g| g.0 == tag) else { continue };
            let (_, d, s, c, beats, sr) = self.rmx_ui.grabs.remove(k);
            if buf.len() < 2 {
                self.message = "The Loop Recorder has no loop to capture".into();
                continue;
            }
            let data: Vec<f32> = buf.iter().flat_map(|x| [x[0], x[1]]).collect();
            let mut cell = Cell::new("Loop Recorder".into(), None, sr, data, None);
            cell.beats = beats;
            cell.mode = PlayMode::Loop;
            crate::health::event("remix_capture", &format!("Loop Recorder into deck {} slot {} cell {}: {beats} beats", deck_name(d), s + 1, c + 1));
            let set = eng.decks[d].remix.as_deref().cloned().unwrap_or_default();
            eng.decks[d].remix = Some(Arc::new(set.with_cell(s, c, Some(Arc::new(cell)))));
        }
        let jobs = std::mem::take(&mut self.rmx_ui.jobs);
        for j in jobs {
            match j {
                Job::Cell(d, s, c, rx) => match rx.try_recv() {
                    Ok(Ok(cell)) => {
                        let set = eng.decks[d].remix.as_deref().cloned().unwrap_or_default();
                        crate::health::event("remix_load", &format!("deck {} slot {} cell {}: {} ({} beats)", deck_name(d), s + 1, c + 1, cell.name, cell.beats));
                        eng.decks[d].remix = Some(Arc::new(set.with_cell(s, c, Some(Arc::new(cell)))));
                    }
                    Ok(Err(e)) => {
                        self.message = format!("Remix Deck {}: the sample could not be read: {e}", deck_name(d));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => self.rmx_ui.jobs.push(Job::Cell(d, s, c, rx)),
                    Err(_) => {}
                },
                Job::Set(d, rx) => match rx.try_recv() {
                    Ok(Ok((set, bad))) => {
                        let n = set.cells.iter().flatten().filter(|c| c.is_some()).count();
                        crate::health::event("remix_load", &format!("deck {}: Remix Set {} ({n} samples, {} unreadable)", deck_name(d), set.name, bad.len()));
                        self.message = if bad.is_empty() {
                            format!("Remix Set {} loaded on deck {} ({n} samples)", set.name, deck_name(d))
                        } else {
                            format!("Remix Set {} on deck {}: {n} samples loaded, {} could not be read", set.name, deck_name(d), bad.len())
                        };
                        eng.decks[d].rmx.stop_all();
                        eng.decks[d].remix = Some(Arc::new(set));
                        self.rmx_ui.page[d] = 0;
                    }
                    Ok(Err(e)) => self.message = format!("Remix Set: {e}"),
                    Err(std::sync::mpsc::TryRecvError::Empty) => self.rmx_ui.jobs.push(Job::Set(d, rx)),
                    Err(_) => {}
                },
            }
        }
    }

    /// Decode a sample file into deck d's cell (s, c), on a thread.
    pub fn remix_load_file(&mut self, d: usize, s: usize, c: usize, path: PathBuf) {
        let (tx, rx) = channel();
        let ok = std::thread::Builder::new()
            .name("remix sample".into())
            .spawn(move || {
                crate::sys::load_thread_priority();
                let _ = tx.send(remix::load_cell(&path));
            })
            .is_ok();
        if ok {
            self.rmx_ui.jobs.push(Job::Cell(d, s, c, rx));
        }
    }

    /// Load a Remix Set (.trak, or a Traktor Pak by its content) onto deck d, on a thread.
    pub fn remix_load_set(&mut self, d: usize, path: PathBuf) {
        let (tx, rx) = channel();
        let ok = std::thread::Builder::new()
            .name("remix set".into())
            .spawn(move || {
                crate::sys::load_thread_priority();
                let _ = tx.send(remix::load_any_set(&path));
            })
            .is_ok();
        if ok {
            self.rmx_ui.jobs.push(Job::Set(d, rx));
        }
    }

    /// A browser entry loaded onto a Remix Deck: a Remix Set's file loads the set, any other
    /// file goes into the first free cell (slot 1 first). Returns whether the deck took it.
    pub fn remix_load_entry(&mut self, d: usize, idx: usize, eng: &Engine) -> bool {
        let Some(path) = self.entries.get(idx).and_then(|e| e.path.clone()) else {
            self.message = "Only files can be loaded into a Remix Deck".into();
            return true;
        };
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("trak")) || remix::file_is_pak(&path) {
            self.remix_load_set(d, path);
            return true;
        }
        let set = eng.decks[d].remix.as_deref();
        let free = (0..NSLOTS).find_map(|s| set.map_or(Some(0), |x| x.free_cell(s)).map(|c| (s, c)));
        match free {
            Some((s, c)) => self.remix_load_file(d, s, c, path),
            None => self.message = format!("Remix Deck {} is full", deck_name(d)),
        }
        true
    }

    /// Capture deck `src`'s loop (or, with no loop on, the loop size from its playhead, as
    /// Traktor) into deck d's cell (s, c).
    pub fn remix_capture(&mut self, d: usize, s: usize, c: usize, src: usize, eng: &mut Engine) {
        let sd = &eng.decks[src];
        let Some(t) = sd.track.clone() else {
            self.message = format!("Deck {} has no track to capture", deck_name(src));
            return;
        };
        let bl = sd.beat_len().max(1.0);
        let (a, b) = if sd.loop_on && sd.loop_out > sd.loop_in {
            (sd.loop_in, sd.loop_out)
        } else {
            let beats = LOOP_SIZES[sd.loop_idx.min(LOOP_SIZES.len() - 1)];
            (sd.pos, sd.pos + beats * bl)
        };
        let beats = ((b - a) / bl * 64.0).round() / 64.0;
        let name = format!("{} ({})", t.title, deck_name(src));
        match remix::capture(&t, a, b, beats, name) {
            Some(cell) => {
                crate::health::event("remix_capture", &format!("deck {} into deck {} slot {} cell {}: {beats} beats", deck_name(src), deck_name(d), s + 1, c + 1));
                let set = eng.decks[d].remix.as_deref().cloned().unwrap_or_default();
                eng.decks[d].remix = Some(Arc::new(set.with_cell(s, c, Some(Arc::new(cell)))));
            }
            None => self.message = format!("Deck {}: nothing to capture there", deck_name(src)),
        }
    }

    /// HV-114: a stored loop dropped on deck d's cell (s, c): it becomes a looping cell of its beats, at its own tempo (the
    /// cell's Sync, as for any cell, follows the master).
    pub fn remix_drop_loop(&mut self, d: usize, s: usize, c: usize, id: &str, eng: &mut Engine) {
        let Some(store) = self.mx.loops.store() else { return };
        match store.load(id) {
            Ok(l) => {
                let cell = cell_from_loop(&l);
                crate::health::event("remix_capture", &format!("stored loop {} into deck {} slot {} cell {}: {} beats", l.info.name, deck_name(d), s + 1, c + 1, l.info.beats));
                let set = eng.decks[d].remix.as_deref().cloned().unwrap_or_default();
                eng.decks[d].remix = Some(Arc::new(set.with_cell(s, c, Some(Arc::new(cell)))));
            }
            Err(e) => self.message = format!("The loop could not be loaded: {e}"),
        }
    }

    /// Capture the Loop Recorder's loop into deck d's cell (s, c): the audio thread copies it
    /// into a buffer made here (`Cmd::LoopGrab`); `poll_remix` puts it in the cell.
    pub fn remix_capture_looprec(&mut self, d: usize, s: usize, c: usize, eng: &Engine) {
        let lr = &eng.looprec;
        if lr.state != crate::looprec::State::Ready || lr.len < 2 {
            self.message = "The Loop Recorder has no loop to capture".into();
            return;
        }
        self.rmx_ui.next_tag += 1;
        let tag = self.rmx_ui.next_tag;
        self.rmx_ui.grabs.push((tag, d, s, c, lr.size as f64, eng.out_sr));
        self.link.send(crate::rt::Cmd::LoopGrab(Box::new(vec![[0.0; 2]; lr.len]), tag));
    }

    /// The Sample Grid in deck d's waveform area.
    pub fn remix_panel(&mut self, ui: &mut Ui, r: Rect, d: usize, eng: &mut Engine) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, WAVE_BG);
        let shift = ui.input(|i| i.modifiers.shift);
        let blink = (ui.input(|i| i.time) * 4.0).fract() < 0.5;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        // ---- the top line: set name, quantise, page, Load Set, Capture
        let th = 14.0f32.min(r.height() * 0.25);
        let top = Rect::from_min_size(r.min, vec2(r.width(), th));
        let set_name = eng.decks[d].remix.as_ref().map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Remix Set".into());
        ui.painter().text(pos2(top.left() + 4.0, top.center().y), Align2::LEFT_CENTER, set_name, egui::FontId::proportional(9.0), DECK_TEXT);
        let mut x = top.right();
        let mut btn = |ui: &mut Ui, w: f32, id: &str, label: &str, on: bool, tip: &str| -> egui::Response {
            x -= w + 2.0;
            let br = Rect::from_min_size(pos2(x, top.top() + 1.0), vec2(w, th - 2.0));
            let resp = ui.interact(br, ui.scope_id().with((id, d)), Sense::click());
            let fill = if on { DECK_BLUE } else if resp.hovered() { DECK_BTN_HOVER } else { DECK_BLOCK_BG };
            ui.painter().rect_filled(br, CornerRadius::from(1.0), fill);
            ui.painter().text(br.center(), Align2::CENTER_CENTER, label, egui::FontId::proportional(8.5), if on { Color32::WHITE } else { DECK_BTN_TEXT });
            resp.on_hover_text(tip)
        };
        let load = btn(ui, 46.0, "rmx_load", "Load Set", false, "Load a Remix Set (.trak)");
        if load.clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title("Load a Remix Set").add_filter("Remix Set", &["trak"]).pick_file() {
                self.remix_load_set(d, p);
            }
        }
        // HV-058: a Traktor Pak (its extension is not known: any file, checked by its content)
        let pak = btn(ui, 44.0, "rmx_pak", "Load Pak", false, "Load a Traktor Pak (a Remix Set package)");
        if pak.clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title("Load a Traktor Pak").add_filter("Traktor Pak (any file)", &["*"]).pick_file() {
                if remix::file_is_pak(&p) {
                    self.remix_load_set(d, p);
                } else {
                    self.message = format!("{} is not a Traktor Pak", p.display());
                }
            }
        }
        for p in (0..NPAGES).rev() {
            if btn(ui, 12.0, &format!("rmx_pg{p}"), &format!("{}", p + 1), self.rmx_ui.page[d] == p, "Page: cells 1-4, 5-8, 9-12, 13-16").clicked() {
                self.rmx_ui.page[d] = p;
            }
        }
        let ctl = &mut eng.decks[d].rmx;
        let qi = ctl.quant_idx as usize;
        let qr = btn(ui, 34.0, "rmx_qv", QUANT_NAMES[qi.min(QUANT_NAMES.len() - 1)], false, "Quantize size (click: larger, right-click: smaller)");
        if qr.clicked() {
            ctl.quant_idx = ((qi + 1) % QUANT_BEATS.len()) as u8;
        }
        if qr.secondary_clicked() {
            ctl.quant_idx = ((qi + QUANT_BEATS.len() - 1) % QUANT_BEATS.len()) as u8;
        }
        if btn(ui, 12.0, "rmx_q", "Q", ctl.quant, "Quantize: cells start on the next boundary of the master clock").clicked() {
            ctl.quant = !ctl.quant;
        }
        // ---- the slots
        let body = Rect::from_min_max(pos2(r.left(), top.bottom() + 1.0), r.max);
        let sw = body.width() / NSLOTS as f32;
        let hh = (body.height() * 0.22).clamp(12.0, 22.0);
        let ch = ((body.height() - hh) / PAGE_CELLS as f32).max(6.0);
        let page = self.rmx_ui.page[d];
        let mut want_file: Option<(usize, usize)> = None;
        let mut want_capture: Option<(usize, usize, usize)> = None;
        let mut want_lr: Option<(usize, usize)> = None;
        let mut want_drop: Option<(usize, usize, String)> = None;
        for s in 0..NSLOTS {
            let col = Rect::from_min_size(pos2(body.left() + sw * s as f32, body.top()), vec2(sw - 2.0, body.height()));
            let scol = SLOT_COLORS[s];
            let deck: &mut Deck = &mut eng.decks[d];
            // the slot head: number, Volume knob, Mute, Filter on and knob
            let head = Rect::from_min_size(col.min, vec2(col.width(), hh));
            ui.painter().rect_filled(head, CornerRadius::ZERO, DECK_ROW_BG);
            ui.painter().text(pos2(head.left() + 3.0, head.center().y), Align2::LEFT_CENTER, format!("{}", s + 1), egui::FontId::proportional(9.0), scol);
            let kr = (hh * 0.36).clamp(4.0, 7.0);
            let cy = head.center().y;
            let sc = &mut deck.rmx.slot[s];
            let vx = head.left() + 14.0 + kr;
            knob(ui, pos2(vx, cy), kr, &format!("rmv{d}_{s}"), &mut sc.volume, 0.8, "", Color32::WHITE, false);
            let mr = Rect::from_center_size(pos2(vx + kr + 9.0, cy), vec2(12.0, hh - 4.0));
            let mresp = ui.interact(mr, ui.scope_id().with(("rmm", d, s)), Sense::click());
            ui.painter().rect_filled(mr, CornerRadius::from(1.0), if sc.mute { PLAY_RED } else if mresp.hovered() { DECK_BTN_HOVER } else { DECK_BLOCK_BG });
            ui.painter().text(mr.center(), Align2::CENTER_CENTER, "M", egui::FontId::proportional(8.0), if sc.mute { Color32::WHITE } else { DECK_BTN_TEXT });
            if mresp.on_hover_text("Mute the slot").clicked() {
                sc.mute = !sc.mute;
            }
            let fx0 = mr.right() + 6.0;
            let fdot = Rect::from_center_size(pos2(fx0, cy), vec2(10.0, 10.0));
            let fresp = ui.interact(fdot, ui.scope_id().with(("rmf", d, s)), Sense::click());
            ui.painter().circle_filled(fdot.center(), 3.0, if sc.filter_on { DECK_BLUE } else if fresp.hovered() { grey(0x70) } else { grey(0x4a) });
            if fresp.on_hover_text("Slot filter on/off").clicked() {
                sc.filter_on = !sc.filter_on;
            }
            if fx0 + 2.0 * kr + 8.0 < head.right() {
                knob(ui, pos2(fx0 + kr + 6.0, cy), kr, &format!("rmfk{d}_{s}"), &mut sc.filter, 0.5, "", if sc.filter_on { DECK_BLUE } else { grey(0x60) }, true);
            }
            // the cells of this page
            let st = deck.rmx_st[s];
            for k in 0..PAGE_CELLS {
                let c = page * PAGE_CELLS + k;
                let cr = Rect::from_min_size(pos2(col.left(), head.bottom() + 1.0 + ch * k as f32), vec2(col.width(), ch - 1.0));
                let cell = deck.remix.as_ref().and_then(|x| x.cell(s, c).cloned());
                let resp = ui.interact(cr, ui.scope_id().with(("rmc", d, s, c)), Sense::click());
                let playing = st.playing == c as i8;
                let pending = st.pending == c as i8;
                let fill = match (&cell, playing, pending) {
                    (None, _, _) => DECK_EMPTY_CUE,
                    (Some(_), true, _) => scol,
                    (Some(_), _, true) if blink => scol.gamma_multiply(0.7),
                    (Some(_), _, _) => scol.gamma_multiply(0.28),
                };
                ui.painter().rect_filled(cr, CornerRadius::from(1.0), fill);
                if resp.hovered() {
                    ui.painter().rect_stroke(cr, CornerRadius::from(1.0), Stroke::new(1.0, grey(0x90)), StrokeKind::Inside);
                }
                if let Some(cell) = &cell {
                    if playing {
                        let px = cr.left() + cr.width() * st.progress.clamp(0.0, 1.0);
                        ui.painter().rect_filled(Rect::from_min_max(pos2(cr.left(), cr.bottom() - 2.0), pos2(px, cr.bottom())), CornerRadius::ZERO, Color32::WHITE);
                    }
                    let ink = if playing { text_on(fill) } else { DECK_TEXT };
                    let mark = if cell.mode == PlayMode::OneShot { ">" } else { "" };
                    let txt = format!("{mark}{}", cell.name);
                    ui.painter().with_clip_rect(cr.shrink(2.0)).text(pos2(cr.left() + 3.0, cr.center().y), Align2::LEFT_CENTER, txt, egui::FontId::proportional(8.5), ink);
                }
                let tip = match &cell {
                    Some(x) => format!("{}: {} beats, {:.1} BPM, {}{}. Click: play (on the next quantise), Shift+click: stop the slot, right-click: options", x.name, x.beats, x.bpm(), if x.mode == PlayMode::Loop { "Loop" } else { "One-Shot" }, if x.sync { ", synced" } else { "" }),
                    None => "Empty cell. Right-click: load a sample or capture a deck's loop".into(),
                };
                let resp = resp.on_hover_text(tip);
                // HV-114: a stored loop dragged from the loops list onto the cell
                if let Some(drag) = resp.dnd_release_payload::<crate::ui_loop_list::LoopDrag>() {
                    want_drop = Some((s, c, drag.0.clone()));
                }
                if resp.clicked() {
                    if shift {
                        deck.rmx.stop(s);
                    } else if cell.is_some() {
                        // Auto-Enable Deck Play on Sample Trigger (manual 7003-7007); a covered deck triggers nothing
                        deck.remix_trigger(s, c);
                    }
                }
                resp.context_menu(|ui| {
                    if ui.button("Load sample...").clicked() {
                        want_file = Some((s, c));
                        ui.close();
                    }
                    if ui.button("Capture the Loop Recorder").clicked() {
                        want_lr = Some((s, c));
                        ui.close();
                    }
                    ui.menu_button("Capture from deck", |ui| {
                        for src in 0..NDECKS {
                            if src != d && ui.button(format!("Deck {}", deck_name(src))).clicked() {
                                want_capture = Some((s, c, src));
                                ui.close();
                            }
                        }
                    });
                    if let Some(x) = &cell {
                        ui.separator();
                        let lp = x.mode == PlayMode::Loop;
                        if ui.selectable_label(lp, "Play Mode: Loop").clicked() && !lp {
                            set_cell(deck, s, c, x.with(PlayMode::Loop, x.sync));
                        }
                        if ui.selectable_label(!lp, "Play Mode: One-Shot").clicked() && lp {
                            set_cell(deck, s, c, x.with(PlayMode::OneShot, x.sync));
                        }
                        if ui.selectable_label(x.sync, "Sync").clicked() {
                            set_cell(deck, s, c, x.with(x.mode, !x.sync));
                        }
                        ui.menu_button("Length (beats)", |ui| {
                            for b in [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0] {
                                if ui.selectable_label((x.beats - b).abs() < 1e-9, format!("{b}")).clicked() {
                                    let mut n = x.with(x.mode, x.sync);
                                    n.beats = b;
                                    set_cell(deck, s, c, n);
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Clear cell").clicked() {
                            if st.playing == c as i8 {
                                deck.rmx.stop(s);
                            }
                            let set = deck.remix.as_deref().cloned().unwrap_or_default();
                            deck.remix = Some(Arc::new(set.with_cell(s, c, None)));
                            ui.close();
                        }
                    }
                });
            }
        }
        if let Some((s, c)) = want_file {
            if let Some(p) = rfd::FileDialog::new().set_title("Load a sample into the cell").add_filter("Audio", &["wav", "aif", "aiff", "mp3", "flac", "ogg", "m4a"]).pick_file() {
                self.remix_load_file(d, s, c, p);
            }
        }
        if let Some((s, c, src)) = want_capture {
            self.remix_capture(d, s, c, src, eng);
        }
        if let Some((s, c)) = want_lr {
            self.remix_capture_looprec(d, s, c, eng);
        }
        if let Some((s, c, id)) = want_drop {
            self.remix_drop_loop(d, s, c, &id, eng);
        }
    }
}

impl App {
    /// A Live Input deck's waveform area: where its sound comes from and its level.
    pub fn live_panel(&mut self, ui: &mut Ui, r: Rect, d: usize, eng: &mut Engine) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, WAVE_BG);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        let first = (0..NDECKS).find(|&o| self.prefs.live_flavor[o]) == Some(d);
        let src = match (&self.prefs.aux_device, self.aux_connected()) {
            (Some(n), true) => format!("Input: {n} (Input Aux)"),
            (Some(n), false) => format!("Input: {n} is not connected"),
            (None, _) => "No input chosen: Preferences > Input Routing > Input Aux".into(),
        };
        let line = if first { src } else { "Another deck is the Live Input deck: the input plays there".into() };
        ui.painter().text(pos2(r.left() + 6.0, r.top() + 4.0), Align2::LEFT_TOP, "LIVE INPUT", egui::FontId::proportional(11.0), DECK_FOCUS);
        ui.painter().text(pos2(r.left() + 6.0, r.top() + 20.0), Align2::LEFT_TOP, line, egui::FontId::proportional(9.5), DECK_TEXT);
        // the input level (the aux meter, 0..1)
        let lv = if first { eng.aux_meter.clamp(0.0, 1.0) } else { 0.0 };
        let mr = Rect::from_min_size(pos2(r.left() + 6.0, (r.bottom() - 10.0).max(r.top() + 34.0)), vec2((r.width() - 12.0).max(10.0), 5.0));
        if mr.bottom() <= r.bottom() {
            ui.painter().rect_filled(mr, CornerRadius::ZERO, DECK_EMPTY_CUE);
            let w = mr.width() * lv.sqrt();
            ui.painter().rect_filled(Rect::from_min_size(mr.min, vec2(w, mr.height())), CornerRadius::ZERO, if lv > 0.9 { PLAY_RED } else { GREEN });
        }
    }
}

fn set_cell(deck: &mut Deck, s: usize, c: usize, cell: Cell) {
    let set = deck.remix.as_deref().cloned().unwrap_or_default();
    deck.remix = Some(Arc::new(set.with_cell(s, c, Some(Arc::new(cell)))));
}

/// HV-114: a Remix Deck cell from a stored loop: its audio at its own rate, as many beats as it was recorded with, looping.
pub fn cell_from_loop(l: &crate::loop_store::LoadedLoop) -> Cell {
    let data: Vec<f32> = l.samples.iter().flat_map(|x| [x[0], x[1]]).collect();
    let mut cell = Cell::new(l.info.name.clone(), None, l.info.sample_rate as f32, data, None);
    cell.beats = l.info.beats as f64;
    cell.mode = PlayMode::Loop;
    cell
}

#[cfg(test)]
mod loop_drop_tests {
    use super::*;
    use crate::loop_store::{LoadedLoop, LoopInfo};

    #[test]
    fn a_stored_loop_becomes_a_looping_cell_of_its_beats() {
        let l = LoadedLoop {
            info: LoopInfo { id: "a".into(), name: "Loop 3".into(), created_ms: 0, beats: 4, bpm: 120.0, source: "Main".into(), sample_rate: 1000, frames: 2000, bytes: 0, key: None, key_conf: None, error: None },
            samples: vec![[0.25, -0.25]; 2000],
        };
        let cell = cell_from_loop(&l);
        assert_eq!((cell.name.as_str(), cell.beats, cell.mode), ("Loop 3", 4.0, PlayMode::Loop));
        assert!((cell.bpm() - 120.0).abs() < 1e-6, "4 beats in 2 s: {}", cell.bpm());
    }
}
