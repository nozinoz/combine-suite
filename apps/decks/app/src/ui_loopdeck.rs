//! HV-156: the Loop Deck (phase 1): the Loop Recorder tool hosted in a deck slot. A deck of this flavour has no track: its sound is
//! its own recorder's loop, which goes through the deck's channel strip (EQ, filter, fader, routing) like any deck's. The global Loop
//! Recorder stays alongside it. This file holds the flavour switch and the deck's panel; the recorder is looprec.rs.

use eframe::egui::{self, Align2, CornerRadius, Rect, Ui, pos2, vec2};

use crate::app::{App, deck_name};
use crate::engine::Engine;
use crate::widgets::*;

/// `peaks` (0..1) drawn as a mirrored waveform across `rect`, one line per pixel column.
fn draw_peaks(ui: &Ui, rect: Rect, peaks: &[f32], color: egui::Color32) {
    if peaks.is_empty() || rect.width() < 1.0 {
        return;
    }
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 1.0;
    let cols = rect.width().floor().max(1.0) as usize;
    for c in 0..cols {
        let p = peaks[(c * peaks.len() / cols).min(peaks.len() - 1)];
        let x = rect.left() + c as f32 + 0.5;
        ui.painter().line_segment([pos2(x, mid - half * p), pos2(x, mid + half * p)], egui::Stroke::new(1.0, color));
    }
}

/// The first of `options` (longest first) that fits `space` points at font size 10, or none: a hint is never drawn over its neighbours.
fn fit_hint(ui: &Ui, options: &[String], space: f32) -> Option<String> {
    let widths: Vec<f32> = options.iter().map(|t| ui.painter().layout_no_wrap(t.clone(), egui::FontId::proportional(10.0), DECK_TEXT).size().x).collect();
    crate::loopdeck::pick_hint(&widths, space).map(|i| options[i].clone())
}

/// `draw_peaks` with the columns folded once per loop, stretch and width (`key` = loop, peaks generation, bucket range) and kept: a loop that has not changed is
/// not folded again on every frame.
fn draw_peaks_cached(ui: &Ui, cache: &mut std::collections::HashMap<(usize, u32, usize, usize, u32), Vec<f32>>, key: (usize, u32, usize, usize), rect: Rect, peaks: &[f32], color: egui::Color32) {
    if peaks.is_empty() || rect.width() < 1.0 {
        return;
    }
    let cols = rect.width().floor().max(1.0) as u32;
    if cache.len() > 256 {
        cache.clear();
    }
    let c = cache.entry((key.0, key.1, key.2, key.3, cols)).or_insert_with(|| crate::loopdeck::columns_of(peaks, cols as usize));
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 1.0;
    for (i, &p) in c.iter().enumerate() {
        let x = rect.left() + i as f32 + 0.5;
        ui.painter().line_segment([pos2(x, mid - half * p), pos2(x, mid + half * p)], egui::Stroke::new(1.0, color));
    }
}

/// The room the row's state text has beside the progress bar.
const LBL_W: f32 = 100.0;

/// `text` cut with an ellipsis so that it fits `max_w` px at font size `size`.
fn fit_text(ui: &Ui, text: &str, size: f32, max_w: f32) -> String {
    let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), egui::FontId::proportional(size), DECK_TEXT).size().x;
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t = chars.iter().collect::<String>() + "…";
        if width(&t) <= max_w {
            return t;
        }
    }
    "…".to_string()
}

/// The source button of one loop: Main -> Deck A..D (not this deck) -> Ext (External mixing only) -> Main.
#[allow(clippy::too_many_arguments)]
fn cycle_lane_source(lane: &mut crate::loopdeck::Lane, d: usize, k: usize, ext_mixing: bool, any_playing: bool, ops: &mut Vec<(usize, crate::rt::LaneOp, u32)>, restart_audio: &mut bool, note: &mut Option<&'static str>) {
    use crate::looprec::Source;
    use crate::loopdeck::{ExtSwitch, LaneSrc};
    use crate::rt::LaneOp;
    let cur = match lane.src_deck {
        Some(o) => LaneSrc::Deck(o),
        None if lane.rec.source == Source::Ext => LaneSrc::Ext,
        None => LaneSrc::Main,
    };
    let mut next = crate::loopdeck::next_lane_src(cur, d, ext_mixing, crate::engine::NDECKS);
    if next == LaneSrc::Ext {
        match crate::loopdeck::ext_switch(crate::recorder::capture_input().is_some(), any_playing) {
            ExtSwitch::Ready => {}
            ExtSwitch::Restart => *restart_audio = true,
            ExtSwitch::Refuse => {
                *note = Some(crate::loopdeck::EXT_REFUSAL);
                next = LaneSrc::Main;
            }
        }
    }
    match next {
        LaneSrc::Deck(o) => {
            lane.src_deck = Some(o);
            ops.push((k, LaneOp::SrcDeck(Some(o)), 0));
        }
        LaneSrc::Main => {
            lane.src_deck = None;
            lane.rec.source = Source::Main;
            ops.push((k, LaneOp::SrcDeck(None), 0));
            ops.push((k, LaneOp::Source(Source::Main), 0));
        }
        LaneSrc::Ext => {
            lane.src_deck = None;
            lane.rec.source = Source::Ext;
            ops.push((k, LaneOp::SrcDeck(None), 0));
            ops.push((k, LaneOp::Source(Source::Ext), 0));
        }
    }
}

impl App {
    /// The deck's loop length (4, 8, 16, 32 beats), from its top strip: rows with nothing recorded and no length of their own follow it.
    pub fn set_loop_deck_length(&mut self, d: usize, n: u32, eng: &mut Engine) {
        let Some(ld) = eng.loopdecks[d].as_mut() else { return };
        for k in ld.set_length(n) {
            self.link.lane_op(d, k, crate::rt::LaneOp::Size(n), n);
        }
    }
}

impl App {
    /// Deck d becomes a Loop Deck: its track is unloaded, as a Remix Deck's is.
    pub fn enter_loop_deck(&mut self, d: usize, eng: &mut Engine) {
        if self.prefs.remix_flavor[d] {
            eng.decks[d].rmx.stop_all();
            eng.decks[d].rmx.on = false;
            self.prefs.remix_flavor[d] = false;
        }
        self.set_flavor(d, false, eng);
        let deck = &mut eng.decks[d];
        deck.eject();
        deck.loopdeck = true;
        // HV-230 stage 2: the deck's saved key lock switch, applied ONCE here (not every frame: the audio side switches a deck off by itself and a
        // per-frame copy of the saved state turned it straight back on)
        deck.loop_keylock = self.prefs.loop_keylock[d];
        deck.loop_keylock_hand = false;
        // SYNC on, Beat Sync (the preference): the loops sit on the Master Clock as before; SYNC off frees them
        deck.sync = true;
        // the loops: the mirror's own (their state comes back from the audio side) and, through the link, the audio side's
        eng.loopdecks[d] = Some(Box::new(crate::loopdeck::LoopDeck::new(eng.out_sr)));
        self.prefs.loop_flavor[d] = true;
        crate::health::event("deck_flavor", &format!("deck {}: Loop Deck", deck_name(d)));
        self.save_settings(eng);
    }

    /// HV-230 stage 2: the Loop Deck's key lock, once a frame: the automatic switch is said, a switch turned on past the limit warns. NOTHING here writes the
    /// deck's key lock or the saved setting: after the audio side's automatic switch (count limit or guard) the key lock stays off until a REAL press
    /// (`press_loop_keylock`), and the settings keep the USER'S choice, not the guard's state.
    pub fn loop_keylock_frame(&mut self, d: usize, eng: &mut Engine) {
        if eng.loops_kl_auto != self.seen_kl_auto {
            self.seen_kl_auto = eng.loops_kl_auto;
            let names: Vec<String> = (0..crate::engine::NDECKS).filter(|i| eng.loops_kl_auto_decks >> i & 1 == 1).map(|i| deck_name(i).to_string()).collect();
            self.message = format!("Key lock turned off for Loop Deck {}: too many loops for the computer to keep their pitch. Press the key lock note on the deck to turn it on again.", names.join(" and "));
        }
        if eng.decks[d].loop_keylock != self.kl_prev[d] {
            if eng.decks[d].loop_keylock {
                let n = eng.loopdecks[d].as_ref().map_or(0, |l| l.lanes.iter().filter(|x| x.rec.playing).count());
                if n > eng.loop_kl_limit as usize {
                    self.message = format!("Key lock is on for {n} loops, more than the {} the computer is set to keep: the audio may break up.", eng.loop_kl_limit);
                }
            }
            self.kl_prev[d] = eng.decks[d].loop_keylock;
        }
        if std::mem::take(&mut self.kl_save) {
            self.save_settings(eng);
        }
    }

    /// HV-230 stage 2: a REAL press of a Loop Deck's key lock note (a click on the screen): the user's switch, which always wins, and the user's
    /// choice is what the settings keep.
    pub fn press_loop_keylock(&mut self, d: usize, deck: &mut crate::engine::Deck) {
        deck.loop_keylock = !deck.loop_keylock;
        deck.loop_keylock_hand = deck.loop_keylock;
        self.prefs.loop_keylock[d] = deck.loop_keylock;
        self.kl_save = true;
    }

    /// Deck d leaves the Loop Deck flavour: its loop stops.
    pub fn leave_loop_deck(&mut self, d: usize, eng: &mut Engine) {
        eng.decks[d].loopdeck = false;
        if let Some(p) = crate::loopdeck::xl_partner(d) {
            eng.decks[p].covered = false;
        }
        eng.decks[d].playing = false;
        eng.loopdecks[d] = None;
        self.prefs.loop_flavor[d] = false;
    }

    /// The deck's waveform area: the Loop Deck's layer view: four loops, one row each, with their own buttons, size, source, level and mute.
    pub fn loop_panel(&mut self, ui: &mut Ui, r: Rect, d: usize, eng: &mut Engine) {
        use crate::loopdeck::LANES;
        use crate::looprec::{SIZES, Source, State};
        use crate::rt::LaneOp;
        use crate::loopdeck::recording_size;
        ui.painter().rect_filled(r, CornerRadius::ZERO, WAVE_BG);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        let (bpm, sr) = (eng.master_bpm(), eng.out_sr);
        // the tempo the header shows: the deck's own (see `deck_tempo`)
        let deck_bpm = match eng.loopdecks[d].as_ref() {
            Some(l) => crate::loopdeck::deck_tempo(eng.decks[d].sync, bpm, &l.lanes.iter().filter(|x| x.rec.state != crate::looprec::State::Empty && x.rec.len > 0).map(|x| (x.rec.playing, x.rec.beats * 60.0 * sr as f64 / x.rec.len as f64, x.rec.beats)).collect::<Vec<_>>()),
            None => bpm,
        };
        // HV-142 / HV-156: when the armed loops grow (a loop armed, or a bigger size), the memory notice looks again: what all the
        // decks hold, the loops included, over 60 % of the computer's RAM says so
        let loops = crate::app::loops_held_bytes(eng);
        if loops > self.loop_mem_seen {
            if let Some(n) = crate::memguard::load_notice(crate::app::decks_held_bytes(eng), crate::sys::total_ram_bytes()) {
                crate::health::event("memory_notice", &format!("Loop Deck {}: loops hold {:.1} MB: {n}", deck_name(d), loops as f64 / 1e6));
                self.message = format!("Loop Deck {}: {n}", deck_name(d));
            }
        }
        self.loop_mem_seen = loops;
        // a narrow deck keeps the essentials; the source and the level need room (a wide deck)
        let wide = r.width() >= 520.0;
        let armed = eng.loopdecks[d].as_ref().map_or(0, |l| l.bytes());
        // the master clock's tempo and key, and where the shared playhead is in the cycle (bar x of y)
        let master_key = eng.master_deck.and_then(|m| eng.decks[m].track.as_ref().and_then(|t| t.key)).map(|k| format!("  key {}", crate::track::key_label(k))).unwrap_or_default();
        let bar_txt = eng.loopdecks[d].as_ref().and_then(|l| l.playhead().map(|p| format!("  bar {} of {}", (p / 4.0) as u32 + 1, (l.cycle() / 4).max(1)))).unwrap_or_default();
        let xl_now = self.mx.lview[d].size == crate::loopdeck::LoopSize::Large;
        let head = if let (true, Some(l)) = (xl_now, eng.loopdecks[d].as_ref()) {
            format!("LOOP DECK  {}   one cycle = {} beats   loops hold {:.1} MB", deck_name(d), l.cycle(), armed as f64 / 1e6)
        } else if eng.loopdecks[d].is_some() {
            format!("LOOP DECK  {}   {deck_bpm:.1} bpm{master_key}{bar_txt}   loops hold {:.1} MB", deck_name(d), armed as f64 / 1e6)
        } else {
            format!("LOOP DECK  {}", deck_name(d))
        };
        let head_clip = Rect::from_min_max(r.left_top(), pos2((r.right() - 124.0).max(r.left() + 40.0), r.top() + 14.0));
        ui.painter().with_clip_rect(head_clip).text(pos2(r.left() + 6.0, r.top() + 2.0), Align2::LEFT_TOP, head, egui::FontId::proportional(10.0), DECK_FOCUS);
        let top = r.top() + 15.0;
        let mut ops: Vec<(usize, LaneOp, u32)> = Vec::new();
        // HV-156 (iv): the Ext choice exists in External mixing only; switching the input on never glitches a playing deck
        let ext_mixing = eng.mixing == crate::outputs::MixingMode::External;
        let any_playing = eng.decks.iter().any(|x| x.playing) || eng.loopdecks.iter().flatten().any(|l| l.active());
        let mut restart_audio = false;
        let mut list_pick: Option<usize> = None;
        let mut note: Option<&str> = None;
        let lower_h = crate::loopdeck::xl_partner(d).map_or(0.0, |p| self.mx.slot_h[p]);
        let xl_room = self.mx.lview[d].size == crate::loopdeck::LoopSize::Large || crate::loopdeck::large_fits(r.height(), lower_h);
        // the deck below counts as playing when it plays, is a live input, or has a loop playing
        let lower_playing = |p: usize| eng.decks[p].playing || eng.decks[p].live || eng.loopdecks[p].as_ref().is_some_and(|l| l.lanes.iter().any(|x| x.rec.state != crate::looprec::State::Empty && x.rec.playing));
        let xl_ok = crate::loopdeck::xl_partner(d).is_some_and(|p| crate::loopdeck::xl_allowed(d, false, lower_playing(p)));
        let large_block = crate::loopdeck::xl_partner(d).and_then(|p| crate::loopdeck::large_blocker(&deck_name(p), lower_playing(p)));
        let eng_keys: [Option<u8>; crate::engine::NDECKS] = std::array::from_fn(|o| eng.decks[o].track.as_ref().and_then(|t| t.key));
        let nomix = !self.layout.has_mixer() || self.mixer_shown(eng).no_channels();
        let lay = if nomix { "no channel strips" } else if self.four_decks { "channel strips, 4 decks" } else { "channel strips, 2 decks" };
        self.loop_keylock_frame(d, eng);
        let Some(ld) = eng.loopdecks[d].as_mut() else { return };
        let (ld_len, set_len) = (ld.length, ld.size_set);
        let mut size_hand: Vec<usize> = Vec::new();
        let mut view = std::mem::take(&mut self.mx.lview[d]);
        {
            // HV-156 (layout): the panel's room in the health log, one line per change of size, layout or window
            let sc = ui.ctx().content_rect();
            let line = format!("Loop Deck {} {}: panel {:.0} x {:.0}, window {:.0} x {:.0}, layout {lay}, decks shown {}, slots A-D {:.0} {:.0} {:.0} {:.0}, rows fill: mini {:?} small {:?} large {:?}", deck_name(d), view.size.name(), r.width(), r.height(), sc.width(), sc.height(), self.shown_decks(), self.mx.slot_h[0], self.mx.slot_h[1], self.mx.slot_h[2], self.mx.slot_h[3], crate::loopdeck::mini_row(r.height() - 17.0).map(|x| x.round()), crate::loopdeck::small_rows(r.height() - 17.0, crate::loopdeck::dims::SMALL_BTN, 0.0).map(|x| x.0.round()), crate::loopdeck::large_rows(crate::loopdeck::large_avail(r.height(), self.mx.slot_h[crate::loopdeck::xl_partner(d).unwrap_or(d)])).map(|x| x.round()));
            if view.logged != line {
                crate::health::event("loop_panel", &line);
                view.logged = line;
            }
        }
        // the deck's loop length (4, 8, 16, 32 beats): a click goes to the next; rows with nothing recorded and no length of their own follow it
        // the size of this deck's panel: Small, Medium, Large (the loops are the same at every size)
        let widths = [32.0f32, 38.0, 38.0];
        let mut bx = r.right() - 6.0 - (widths.iter().sum::<f32>() + 2.0 * 2.0);
        for (i, sz) in crate::loopdeck::LoopSize::ALL.iter().enumerate() {
            let br = Rect::from_min_size(pos2(bx, r.top() + 1.0), vec2(widths[i], 13.0));
            bx += widths[i] + 2.0;
            if *sz == crate::loopdeck::LoopSize::Large && crate::loopdeck::xl_partner(d).is_none() {
                continue;
            }
            let tip = if *sz == crate::loopdeck::LoopSize::Large { "Large: a timeline over this deck and the one below it (that deck must be empty)".to_string() } else { format!("{} rows", sz.name()) };
            let grey = |ui: &mut Ui, why: &str| -> bool {
                ui.painter().rect_filled(br, CornerRadius::from(1.0), DECK_BLOCK_BG);
                ui.painter().text(br.center(), Align2::CENTER_CENTER, sz.short(), egui::FontId::proportional(9.5), DECK_EMPTY_CUE.gamma_multiply(2.0));
                ui.interact(br, ui.scope_id().with(format!("ld{d}_sz{i}")), egui::Sense::click()).on_hover_text(why.to_string()).clicked()
            };
            if *sz == crate::loopdeck::LoopSize::Large {
                if let Some(why) = &large_block {
                    // a click on it says why, in the status line
                    if grey(ui, why) {
                        self.message = why.clone();
                    }
                    continue;
                }
            }
            // (where no deck sits below, choosing Large switches the screen to the four-deck layout: the height is checked there)
            if *sz == crate::loopdeck::LoopSize::Large && self.shown_decks() == 4 && !xl_room {
                if grey(ui, "Large needs two deck slots tall enough for eight rows of 50 and the ruler: this window is too short") {
                    self.message = "Large needs two deck slots tall enough for eight rows of 50 and the ruler: this window is too short".to_string();
                }
                continue;
            }
            if *sz == crate::loopdeck::LoopSize::Small && crate::loopdeck::small_rows(r.bottom() - 2.0 - (r.top() + 15.0), crate::loopdeck::dims::SMALL_BTN, if crate::loopdeck::small_block_layout(r.width(), wide).two_lines { crate::loopdeck::dims::SMALL_BTN + 4.0 } else { 0.0 }).is_none() {
                if grey(ui, "Small needs a taller panel: eight rows of 16 and the selected row's block do not fit here") {
                    self.message = "Small needs a taller panel: eight rows of 16 and the selected row's block do not fit here".to_string();
                }
                continue;
            }
            if deck_btn(ui, br, &format!("ld{d}_sz{i}"), sz.short(), view.size == *sz, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text(tip).clicked() {
                if *sz == crate::loopdeck::LoopSize::Large && !xl_ok {
                    note = Some("Large needs the deck below to be empty and stopped");
                } else {
                    if *sz == crate::loopdeck::LoopSize::Large && self.shown_decks() != 4 {
                        self.mx.layout_req = Some(true);
                    }
                    view.size = *sz;
                }
            }
        }
        let xl = view.size == crate::loopdeck::LoopSize::Large;
        let top = top;
        use crate::loopdeck::LoopSize;
        // a short panel: Large falls back to Small, Small to Mini (the choice is kept), their buttons greyed with the reason
        let stored_size = view.size;
        let xl_short = view.size == LoopSize::Large && crate::loopdeck::large_rows(r.bottom() - 2.0 - top).is_none();
        if xl_short {
            view.size = LoopSize::Mini;
        }
        let large_short = crate::loopdeck::small_rows(r.bottom() - 2.0 - top, crate::loopdeck::dims::SMALL_BTN, if crate::loopdeck::small_block_layout(r.width(), wide).two_lines { crate::loopdeck::dims::SMALL_BTN + 4.0 } else { 0.0 }).is_none();
        if view.size == LoopSize::Small && large_short {
            view.size = LoopSize::Mini;
        }
        let (cycle, playhead) = (ld.cycle(), ld.playhead());
        let lane_l = r.left() + 18.0;
        let lane_r = r.right() - 6.0;
        if false {
            // the beat ruler for one cycle
            let ru = Rect::from_min_max(pos2(lane_l, top - 14.0), pos2(lane_r, top - 1.0));
            ui.painter().rect_filled(ru, CornerRadius::ZERO, DECK_EMPTY_CUE);
            let pxb = ru.width() / cycle as f32;
            for b in 0..cycle {
                let tx = ru.left() + b as f32 * pxb;
                if pxb >= 3.0 || b % 4 == 0 {
                    ui.painter().line_segment([pos2(tx, ru.bottom() - if b % 4 == 0 { 7.0 } else { 3.0 }), pos2(tx, ru.bottom())], egui::Stroke::new(1.0, DECK_TEXT));
                }
                if b % 4 == 0 && pxb * 4.0 >= 22.0 {
                    ui.painter().text(pos2(tx + 2.0, ru.top()), Align2::LEFT_TOP, format!("{}", b + 1), egui::FontId::proportional(8.5), DECK_TEXT);
                }
            }
        }
        let hs = crate::loopdeck::row_heights(view.size, view.selected, r.bottom() - top - 2.0);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if ui.input(|i| i.key_pressed(egui::Key::F2)) && pointer.is_some_and(|p| r.contains(p)) {
            view.renaming = Some(view.selected);
        }
        let name_w_full = (r.width() - (6.0 + 12.0 + 30.0 + 36.0 + 32.0 + 28.0 + if wide { 68.0 } else { 0.0 } + LBL_W + 36.0)).clamp(40.0, 170.0);

        // ---- Small (the approved design): one line of 18 per loop; buttons and dial 15; UNDO, DEL, LIST and the source appear on hover or on the selected row
        // a panel below the Mini floor says so instead of drawing nothing
        let skip_rows = crate::loopdeck::mini_row(r.bottom() - 2.0 - top).is_none() && view.size != LoopSize::Large;
        if skip_rows {
            ui.painter().text(pos2(r.center().x, (top + 14.0).min(r.center().y.max(top + 10.0))), Align2::CENTER_CENTER, "Loop Deck needs a taller deck panel: change the layout", egui::FontId::proportional(11.0), DECK_TEXT);
        }
        if matches!(view.size, LoopSize::Mini | LoopSize::Small) && !skip_rows {
            let large = view.size == LoopSize::Small;
            use crate::loopdeck::dims;
            let blk = crate::loopdeck::small_block_layout(r.width(), wide);
            let line_extra = if large && blk.two_lines { dims::SMALL_BTN + 4.0 } else { 0.0 };
            let avail = r.bottom() - 2.0 - top;
            let (rh, strip_h) = if large { crate::loopdeck::small_rows(avail, dims::SMALL_BTN, line_extra).unwrap_or((dims::SMALL_ROW_MIN, dims::SMALL_STRIP_MIN)) } else { (crate::loopdeck::mini_row(avail).unwrap_or(dims::MINI_ROW_MIN), 0.0) };
            // the buttons, the dial and the text scale down with the row only when they would not fit
            let bs = (rh - 3.0).clamp(12.0, if large { dims::SMALL_BTN } else { dims::MINI_BTN });
            let gap = 6.0f32;
            let (name_font, meta_font) = if large { (dims::SMALL_NAME_FONT.min(rh * 0.62), dims::SMALL_META_FONT.min(rh * 0.55)) } else { (dims::MINI_NAME_FONT.min(rh * 0.62), dims::MINI_META_FONT.min(rh * 0.55)) };
            // a short panel leaves the strip out and its block buttons are smaller
            let bsb = if strip_h > 0.0 { dims::SMALL_BTN } else { dims::SMALL_BTN_SHORT };
            let sel_extra = 4.0 + strip_h + 4.0 + bsb + 4.0 + line_extra;
            let fill = egui::Color32::from_rgb(0x26, 0x26, 0x26);
            let fill2 = egui::Color32::from_rgb(0x37, 0x37, 0x37);
            let (ink, dim) = (egui::Color32::from_rgb(0xe2, 0xe2, 0xe2), egui::Color32::from_rgb(0x8a, 0x8a, 0x8a));
            let mut y = top;
            for k in 0..LANES {
                let h = rh;
                let row_r = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h));
                let hovered = pointer.is_some_and(|p| row_r.contains(p));
                let selected = view.selected == k;
                let b = crate::loopdeck::small_budget(r.width(), wide, (hovered || selected) && !large);
                let id = |n: &str| format!("ld{d}_{k}_{n}");
                if ui.interact(row_r, ui.scope_id().with(id("row")), egui::Sense::click()).clicked() {
                    view.selected = k;
                }
                if selected {
                    ui.painter().rect_filled(Rect::from_min_size(row_r.min, vec2(row_r.width(), h + if large { sel_extra } else { 0.0 })), CornerRadius::from(2.0), DECK_EMPTY_CUE.gamma_multiply(0.45));
                }
                let lane = &mut ld.lanes[k];
                let (state, playing, overdub) = (lane.rec.state, lane.rec.playing, lane.rec.overdub);
                let (rsize, rbeats, rlen, has_undo, has_redo, pend, progress) = (lane.rec.size, lane.rec.beats, lane.rec.len, lane.rec.has_undo, lane.rec.has_redo, lane.rec.pend, lane.rec.progress());
                let has_kept = lane.rec.has_kept;
                let ym = y + h * 0.5;
                let btn = |x: f32, w: f32| Rect::from_min_size(pos2(x, ym - bs * 0.5), vec2(w, bs));
                let mut touched = false;
                // the number
                ui.painter().text(pos2(r.left() + 6.0, ym), Align2::LEFT_CENTER, format!("{}", k + 1), egui::FontId::proportional(11.0), DECK_FOCUS);
                let left = r.left() + 6.0 + 12.0 + gap;
                // from the right edge inwards: state, progress, M, dial, PLAY, REC
                let mut rx = r.right() - 6.0;
                let empty = state == State::Empty;
                let (label, label_c) = match (state, overdub) {
                    _ if pend == 3 => ("loading at next bar", egui::Color32::from_rgb(0xf0, 0xc0, 0x40)),
                    _ if pend == 1 => ("starts on the beat", DECK_TEXT),
                    _ if pend == 2 => ("stops on the beat", DECK_TEXT),
                    (State::Empty, _) => ("", dim),
                    (State::Armed, _) => ("armed", egui::Color32::from_rgb(0xff, 0x6b, 0x6b)),
                    (State::Recording, _) => ("recording", egui::Color32::from_rgb(0xff, 0x6b, 0x6b)),
                    (State::Ready, true) => ("overdub", egui::Color32::from_rgb(0xff, 0x6b, 0x6b)),
                    (State::Ready, false) if playing => ("playing", LOOP_GREEN),
                    (State::Ready, false) => ("stopped", DECK_TEXT),
                };
                if !empty {
                    if b.state {
                        ui.painter().text(pos2(rx, ym), Align2::RIGHT_CENTER, label, egui::FontId::proportional(10.0), label_c);
                        rx -= 98.0 + gap;
                    }
                    if b.progress {
                        let bar = Rect::from_min_max(pos2(rx - 48.0, ym - 2.5), pos2(rx, ym + 2.5));
                        ui.painter().rect_filled(bar, CornerRadius::ZERO, DECK_EMPTY_CUE);
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * if playing || state != State::Ready { progress.clamp(0.0, 1.0) } else { 0.0 }, bar.height())), CornerRadius::ZERO, LOOP_GREEN);
                        rx -= 48.0 + gap;
                    }
                    let mr = btn(rx - bs, bs);
                    if deck_btn(ui, mr, &id("mute"), "M", lane.mute, DeckBtn::Text, PLAY_RED, 9.5).on_hover_text("Mute this loop").clicked() {
                        lane.mute = !lane.mute;
                        ops.push((k, LaneOp::Mute(lane.mute), 0));
                        touched = true;
                    }
                    rx -= bs + gap;
                    if wide && b.dial {
                        let dr = btn(rx - bs.min(if large { dims::SMALL_DIAL } else { bs }), bs.min(if large { dims::SMALL_DIAL } else { bs }));
                        if let Some(v) = crate::ui_loopicons::dial(ui, dr, &id("vol"), lane.level, DECK_BLUE, "Volume of this loop (drag up or down; Shift for fine)") {
                            lane.level = v;
                            ops.push((k, LaneOp::Level(v), 0));
                            touched = true;
                        }
                        rx -= bs + gap;
                    }
                    let pr = btn(rx - bs, bs);
                    let (pi, pc) = if playing { (crate::ui_loopicons::Icon::Stop, GREEN) } else { (crate::ui_loopicons::Icon::Play, egui::Color32::WHITE) };
                    if crate::ui_loopicons::icon_btn(ui, pr, &id("play"), pi, pc, fill, DECK_BTN_HOVER).on_hover_text(if playing { "Stop this loop on the beat (Shift: at once)" } else { "Start this loop on the beat (Shift: at once)" }).clicked() {
                        let instant = ui.input(|i| i.modifiers.shift);
                        ops.push((k, LaneOp::Trigger { instant }, rsize));
                        touched = true;
                    }
                    rx -= bs + gap;
                }
                // REC
                let rec_on = matches!(state, State::Recording | State::Armed) || overdub;
                let rr = btn(rx - bs, bs);
                if crate::ui_loopicons::icon_btn(ui, rr, &id("rec"), crate::ui_loopicons::Icon::Rec, if rec_on { PLAY_RED } else { egui::Color32::WHITE }, fill, DECK_BTN_HOVER).on_hover_text("Record this loop; on a recorded loop: overdub on / off").clicked() {
                    let n = if empty { crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize)) } else { rsize };
                    if n != rsize {
                        ops.push((k, LaneOp::Size(n), n));
                    }
                    ops.push((k, LaneOp::Record { bpm, sr }, n));
                    touched = true;
                }
                rx -= bs + gap;
                if empty {
                    // LIST sits after REC on an empty row; the hint to its left
                    let lr2 = Rect::from_min_size(pos2(rx - 28.0, ym - bs * 0.5), vec2(28.0, bs));
                    if deck_btn(ui, lr2, &id("list"), "LIST", false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                        list_pick = Some(k);
                        touched = true;
                    }
                    rx -= 28.0 + gap;
                    if has_kept {
                        // the loop deleted from this row can come back: UNDO is lit until the row is used again
                        if crate::ui_loopicons::icon_btn(ui, btn(rx - bs, bs), &id("undo_del"), crate::ui_loopicons::Icon::Undo, LOOP_GREEN, fill, DECK_BTN_HOVER).on_hover_text("Bring back the loop deleted from this row").clicked() {
                            view.names[k] = std::mem::take(&mut view.kept_names[k]);
                            ops.push((k, LaneOp::UndoRedo, rsize));
                            touched = true;
                        }
                        rx -= bs + 3.0;
                    }
                    let n = crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize));
                    if hovered || selected {
                        // this loop's own length (the next recording's), a click goes to the next of 4, 8, 16, 32
                        let lb = Rect::from_min_size(pos2(rx - 28.0, ym - 7.0), vec2(28.0, 14.0));
                        if deck_btn(ui, lb, &id("len"), &format!("{n}b"), false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Length of the next recording on this loop, in beats (this loop only)").clicked() {
                            let i = SIZES.iter().position(|&s| s == n).unwrap_or(0);
                            let nn = SIZES[(i + 1) % SIZES.len()];
                            lane.rec.size = nn;
                            size_hand.push(k);
                            ops.push((k, LaneOp::Size(nn), nn));
                            touched = true;
                        }
                        rx -= 28.0 + gap;
                    }
                    if let Some(t) = fit_hint(ui, &[format!("REC records {n} beats"), format!("REC {n}b")], rx - (left + 40.0)) {
                        ui.painter().text(pos2(rx, ym), Align2::RIGHT_CENTER, t, egui::FontId::proportional(10.0), dim);
                    }
                    ui.painter().text(pos2(left, ym), Align2::LEFT_CENTER, "empty", egui::FontId::proportional(11.0), dim);
                } else {
                    // the editing controls: only on hover or on the selected row
                    if (hovered || selected) && b.edit && !large {
                        if wide && b.src {
                            let src_name = match lane.src_deck {
                                Some(o) => format!("Deck {}", deck_name(o)),
                                None => lane.rec.source.name().to_string(),
                            };
                            let sr_r = Rect::from_min_size(pos2(rx - 54.0, ym - bs * 0.5), vec2(54.0, bs));
                            if deck_btn(ui, sr_r, &id("src"), &src_name, false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("What this loop records: the main mix, one deck's own sound, or (External mixing) the sound card's input").clicked() {
                                touched = true;
                                cycle_lane_source(lane, d, k, ext_mixing, any_playing, &mut ops, &mut restart_audio, &mut note);
                            }
                            rx -= 54.0 + 3.0;
                        }
                        let lr = btn(rx - bs, bs);
                        if crate::ui_loopicons::icon_btn(ui, lr, &id("list"), crate::ui_loopicons::Icon::List, egui::Color32::WHITE, fill2, DECK_BTN_HOVER).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                            list_pick = Some(k);
                            touched = true;
                        }
                        rx -= bs + 3.0;
                        let dr2 = btn(rx - bs, bs);
                        if crate::ui_loopicons::icon_btn(ui, dr2, &id("del"), crate::ui_loopicons::Icon::Bin, egui::Color32::from_rgb(0xff, 0x6b, 0x6b), fill2, DECK_BTN_HOVER).on_hover_text("Delete this loop").clicked() {
                            view.kept_names[k] = std::mem::take(&mut view.names[k]);
                    ops.push((k, LaneOp::Delete, rsize));
                            touched = true;
                        }
                        rx -= bs + 3.0;
                        let ur = btn(rx - bs, bs);
                        let undo_tip = if has_redo && !has_undo { "Redo this loop's last overdub" } else { "Undo this loop's last overdub" };
                        if crate::ui_loopicons::icon_btn(ui, ur, &id("undo"), crate::ui_loopicons::Icon::Undo, egui::Color32::WHITE, fill2, DECK_BTN_HOVER).on_hover_text(undo_tip).clicked() && (has_undo || has_redo) {
                            ops.push((k, LaneOp::UndoRedo, rsize));
                            touched = true;
                        }
                        rx -= bs + gap;
                    }
                    // the length badge, the key and tempo, then the name takes the rest
                    let bpm_of = crate::loopdeck::loop_grid_bpm(rbeats, rlen, sr as f64);
                    let key_txt = crate::loopdeck::loop_key_text(lane.src_deck.and_then(|o| eng_keys[o]));
                    let beats_txt = if rbeats.fract() == 0.0 { format!("{}b", rbeats as u32) } else { format!("{rbeats:.1}b") };
                    let lbadge = Rect::from_min_size(pos2(rx - 28.0, ym - 7.0), vec2(28.0, 14.0));
                    ui.painter().rect_filled(lbadge, CornerRadius::from(1.0), fill);
                    ui.painter().text(lbadge.center(), Align2::CENTER_CENTER, beats_txt, egui::FontId::proportional(10.0), ink);
                    rx -= 28.0 + gap;
                    if b.meta {
                        ui.painter().text(pos2(rx - 50.0, ym), Align2::LEFT_CENTER, crate::loopdeck::loop_meta_text(&key_txt, bpm_of), egui::FontId::proportional(meta_font), DECK_TEXT);
                        ui.interact(Rect::from_min_size(pos2(rx - 50.0, y), vec2(50.0, h)), ui.scope_id().with(id("meta")), egui::Sense::hover()).on_hover_text("key of the loop's source deck, and the tempo of the loop's grid");
                        rx -= 50.0 + gap;
                    }
                    // the name: the widest cell, cut with an ellipsis; single click selects, double-click or F2 renames
                    let name_w = (rx - left).max(20.0);
                    let name_r = Rect::from_min_size(pos2(left, y + 1.0), vec2(name_w, h - 2.0));
                    let full = view.name_of(k);
                    if view.renaming == Some(k) {
                        let resp = ui.put(name_r, egui::TextEdit::singleline(&mut view.names[k]).font(egui::FontId::proportional(11.0)));
                        resp.request_focus();
                        if resp.lost_focus() {
                            view.renaming = None;
                        }
                    } else {
                        let shown = fit_text(ui, &full, name_font, name_w - 2.0);
                        ui.painter().text(pos2(left, ym), Align2::LEFT_CENTER, shown, egui::FontId::proportional(name_font), ink);
                        let nr = ui.interact(name_r, ui.scope_id().with(id("name")), egui::Sense::click());
                        if nr.clicked() {
                            touched = true;
                        }
                        if nr.double_clicked() {
                            view.renaming = Some(k);
                        }
                        nr.on_hover_text(format!("{full}  (double-click or F2 to rename)"));
                    }
                }

                // Large: the selected row opens its block: the waveform strip (with the playhead), then UNDO, DEL, LIST, the length, the source and where it started
                if large && selected {
                    let xs = r.left() + 6.0 + 18.0;
                    let strip = Rect::from_min_size(pos2(xs, y + h + 4.0), vec2((r.right() - 6.0 - xs).max(20.0), strip_h));
                    if strip_h > 0.0 {
                    ui.painter().rect_filled(strip, CornerRadius::ZERO, egui::Color32::from_rgb(0x0c, 0x0c, 0x0c));
                    }
                    if strip_h <= 0.0 {
                    } else if !empty {
                        draw_peaks_cached(ui, &mut view.col_cache, (k, view.peaks_gen[k], 0, view.peaks[k].len()), strip.shrink2(vec2(1.0, 0.0)), &view.peaks[k], LOOP_GREEN.gamma_multiply(0.8));
                        let px = strip.left() + strip.width() * progress.clamp(0.0, 1.0);
                        ui.painter().line_segment([pos2(px, strip.top()), pos2(px, strip.bottom())], egui::Stroke::new(2.0, egui::Color32::WHITE));
                    } else {
                        ui.painter().text(strip.center(), Align2::CENTER_CENTER, format!("REC records {} beats, starting on the bar", crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize))), egui::FontId::proportional(10.0), dim);
                    }
                    let cy = strip.bottom() + 4.0 + bsb * 0.5;
                    let cy2 = cy + bsb + 4.0;
                    let mut bx = xs;
                    let tb = |x: f32, w: f32, yc: f32| Rect::from_min_size(pos2(x, yc - bsb * 0.5), vec2(w, bsb));
                    if deck_btn(ui, tb(bx, 40.0, cy), &id("b_undo"), if has_redo && !has_undo { "REDO" } else { "UNDO" }, empty && has_kept, DeckBtn::Text, LOOP_GREEN, 9.5).on_hover_text("Undo / redo this loop's last overdub; on an empty row: bring back the loop deleted from it").clicked() && (has_undo || has_redo || has_kept) {
                        if empty && has_kept {
                            view.names[k] = std::mem::take(&mut view.kept_names[k]);
                        }
                        ops.push((k, LaneOp::UndoRedo, rsize));
                    }
                    bx += 44.0;
                    if deck_btn(ui, tb(bx, 32.0, cy), &id("b_del"), "DEL", false, DeckBtn::Text, egui::Color32::from_rgb(0xff, 0x6b, 0x6b), 9.5).on_hover_text("Delete this loop").clicked() {
                        view.kept_names[k] = std::mem::take(&mut view.names[k]);
                    ops.push((k, LaneOp::Delete, rsize));
                    }
                    bx += 36.0;
                    if deck_btn(ui, tb(bx, 32.0, cy), &id("b_list"), "LIST", false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                        list_pick = Some(k);
                    }
                    bx += 40.0;
                    if blk.length {
                        ui.painter().text(pos2(bx, cy), Align2::LEFT_CENTER, "Length", egui::FontId::proportional(10.0), DECK_TEXT);
                        bx += 38.0;
                        for n in crate::loopdeck::DECK_LENGTHS {
                            if deck_btn(ui, tb(bx, 22.0, cy), &id(&format!("b_len{n}")), &format!("{n}"), rsize == n, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Length of this loop's next recording, in beats (this loop only)").clicked() {
                                lane.rec.size = n;
                                size_hand.push(k);
                                ops.push((k, LaneOp::Size(n), n));
                            }
                            bx += 24.0;
                        }
                    }
                    // the source and where it started: on the same line when they fit, else on a second line
                    let (sy, mut sx) = if blk.two_lines { (cy2, xs) } else { (cy, bx + 8.0) };
                    if blk.source {
                        ui.painter().text(pos2(sx, sy), Align2::LEFT_CENTER, "Source", egui::FontId::proportional(10.0), DECK_TEXT);
                        sx += 40.0;
                        let src_name = match lane.src_deck {
                            Some(o) => format!("Deck {}", deck_name(o)),
                            None => lane.rec.source.name().to_string(),
                        };
                        if deck_btn(ui, tb(sx, 54.0, sy), &id("b_src"), &src_name, false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("What this loop records: the main mix, one deck's own sound, or (External mixing) the sound card's input").clicked() {
                            cycle_lane_source(lane, d, k, ext_mixing, any_playing, &mut ops, &mut restart_audio, &mut note);
                        }
                    }
                    if !empty && blk.started {
                        let bar_n = ((lane.rec.anchor / 4.0).floor() as i64).rem_euclid((cycle / 4).max(1) as i64) + 1;
                        ui.painter().text(pos2(r.right() - 6.0, sy), Align2::RIGHT_CENTER, format!("started on bar {bar_n}"), egui::FontId::proportional(10.0), DECK_TEXT);
                    }
                    y += sel_extra;
                }
                if touched {
                    view.selected = k;
                }
                y += h;
            }
        }

        // ---- Extra large (the approved design): a timeline over two deck slots: a beat ruler for one cycle, one shared playhead, each row a grid: left 176 | lane | right 204
        if let Some(p) = crate::loopdeck::xl_partner(d) {
            eng.decks[p].covered = view.size == LoopSize::Large;
        }
        // HV-230: a deck started without SYNC while loops play did not take the tempo master: said once a session
        if eng.loops_kept_clock != self.seen_kept_clock {
            if self.seen_kept_clock == 0 {
                self.message = "Loops are playing: a deck started with SYNC off keeps its own tempo and the Master Clock keeps the loops' tempo. Press MASTER on the deck to make it the tempo master.".to_string();
            }
            self.seen_kept_clock = eng.loops_kept_clock;
        }
        if view.size == LoopSize::Large {
            // a deck covered by Large keeps its track but cannot play (not from the X1, the keyboard, autoplay or a command)
            if let Some(p) = crate::loopdeck::xl_partner(d) {
                // (backstop: the engine already refuses the start before any audio; this says why)
                let refused = std::mem::take(&mut eng.decks[p].start_refused);
                if refused || crate::loopdeck::cover_guard(view.size, eng.decks[p].playing) {
                    eng.decks[p].playing = false;
                    self.message = format!("Deck {} is covered by the Large Loop Deck and cannot play.", deck_name(p));
                }
            }
            let (ruler_h, gap_c) = (crate::loopdeck::dims::LARGE_RULER, 8.0f32);
            let avail = r.bottom() - 2.0 - top;
            let h = ((avail - ruler_h) / LANES as f32).clamp(crate::loopdeck::dims::LARGE_ROW_MIN, crate::loopdeck::dims::LARGE_ROW_MAX);
            // the buttons and dials scale down with the row only when they would not fit; the labels go first
            let btn_h = (h * 0.34).clamp(12.0, crate::loopdeck::dims::LARGE_BTN);
            let knob = (h - 6.0 - btn_h - 5.0 - 3.0).clamp(12.0, crate::loopdeck::dims::LARGE_KNOB);
            let big = h >= 6.0 + btn_h + 5.0 + knob + 10.0;
            let (lx, rx0) = (r.left() + 6.0, r.right() - 6.0);
            let (left_w, right_w) = (crate::loopdeck::dims::LARGE_LEFT, crate::loopdeck::dims::LARGE_RIGHT);
            let lane_l = lx + left_w + gap_c;
            let lane_w = (rx0 - right_w - gap_c - lane_l).max(40.0);
            let fill = egui::Color32::from_rgb(0x26, 0x26, 0x26);
            let (ink, dim) = (egui::Color32::from_rgb(0xe2, 0xe2, 0xe2), egui::Color32::from_rgb(0x8a, 0x8a, 0x8a));
            let red = egui::Color32::from_rgb(0xff, 0x6b, 0x6b);
            // the beat ruler: one cell per beat, a bar start taller and brighter
            let pxb = lane_w / cycle as f32;
            for bt in 0..cycle {
                let x = lane_l + bt as f32 * pxb;
                let bar = bt % 4 == 0;
                let (hh, line) = if bar { (14.0, DECK_TEXT) } else { (10.0, DECK_EMPTY_CUE) };
                ui.painter().line_segment([pos2(x, top + ruler_h), pos2(x, top + ruler_h - hh)], egui::Stroke::new(1.0, line));
                if (bar && pxb * 4.0 >= 22.0) || pxb >= 14.0 {
                    ui.painter().text(pos2(x + 2.0, top + ruler_h - hh), Align2::LEFT_TOP, format!("{}", bt + 1), egui::FontId::proportional(8.5), if bar { ink } else { dim });
                }
            }
            let rows_top = top + ruler_h;
            for k in 0..LANES {
                let y = rows_top + k as f32 * h;
                let row_r = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h));
                let selected = view.selected == k;
                let id = |n: &str| format!("ld{d}_{k}_{n}");
                if ui.interact(row_r, ui.scope_id().with(id("row")), egui::Sense::click()).clicked() {
                    view.selected = k;
                }
                if selected {
                    ui.painter().rect_filled(row_r, CornerRadius::ZERO, DECK_EMPTY_CUE.gamma_multiply(0.45));
                }
                ui.painter().hline(row_r.x_range(), y, egui::Stroke::new(1.0, egui::Color32::from_rgb(0x1c, 0x1c, 0x1c)));
                let lane = &mut ld.lanes[k];
                let (state, playing, overdub) = (lane.rec.state, lane.rec.playing, lane.rec.overdub);
                let (rsize, rbeats, rlen, has_undo, has_redo, progress) = (lane.rec.size, lane.rec.beats, lane.rec.len, lane.rec.has_undo, lane.rec.has_redo, lane.rec.progress());
                let has_kept = lane.rec.has_kept;
                let (anchor, ts, te) = (lane.rec.anchor, lane.rec.trim_s, lane.rec.trim_e);
                let room = lane.rec.trim_room();
                let empty = state == State::Empty;
                let mut touched = false;
                let lane_h = (h - 12.0).min(crate::loopdeck::dims::LARGE_LANE);
                let lane_r = Rect::from_min_size(pos2(lane_l, y + (h - lane_h) * 0.5), vec2(lane_w, lane_h));
                // ---- left: number and name, key, tempo and length, where it started and its source
                ui.painter().text(pos2(lx, y + h * 0.24), Align2::LEFT_CENTER, format!("{}", k + 1), egui::FontId::proportional(12.0), DECK_FOCUS);
                let name_r = Rect::from_min_size(pos2(lx + 18.0, y + h * 0.24 - 8.0), vec2(left_w - 18.0, 16.0));
                let full = view.name_of(k);
                if empty {
                    ui.painter().text(pos2(lx + 18.0, y + h * 0.24), Align2::LEFT_CENTER, "empty", egui::FontId::proportional(11.0), dim);
                } else if view.renaming == Some(k) {
                    let resp = ui.put(name_r, egui::TextEdit::singleline(&mut view.names[k]).font(egui::FontId::proportional(11.0)));
                    resp.request_focus();
                    if resp.lost_focus() {
                        view.renaming = None;
                    }
                } else {
                    let shown = fit_text(ui, &full, 11.0, left_w - 20.0);
                    ui.painter().text(pos2(lx + 18.0, y + h * 0.24), Align2::LEFT_CENTER, shown, egui::FontId::proportional(11.0), ink);
                    let nr = ui.interact(name_r, ui.scope_id().with(id("name")), egui::Sense::click());
                    if nr.clicked() {
                        touched = true;
                    }
                    if nr.double_clicked() {
                        view.renaming = Some(k);
                    }
                    nr.on_hover_text(format!("{full}  (double-click or F2 to rename)"));
                }
                if !empty {
                    let bpm_of = crate::loopdeck::loop_grid_bpm(rbeats, rlen, sr as f64);
                    let key_txt = crate::loopdeck::loop_key_text(lane.src_deck.and_then(|o| eng_keys[o]));
                    let reps = (cycle as f64 / rbeats.max(1.0)).floor() as u32;
                    let beats_txt = if rbeats.fract() == 0.0 { format!("{}", rbeats as u32) } else { format!("{rbeats:.1}") };
                    let l2 = format!("{} BPM \u{b7} {beats_txt} beats{}", crate::loopdeck::loop_meta_text(&key_txt, bpm_of), if reps > 1 { format!(" \u{d7}{reps}") } else { String::new() });
                    ui.painter().text(pos2(lx + 18.0, y + h * 0.52), Align2::LEFT_CENTER, fit_text(ui, &l2, 10.0, left_w - 20.0), egui::FontId::proportional(10.0), DECK_TEXT);
                    let bar_n = ((anchor / 4.0).floor() as i64).rem_euclid((cycle / 4).max(1) as i64) + 1;
                    let src_name = match lane.src_deck {
                        Some(o) => format!("Deck {}", deck_name(o)),
                        None => lane.rec.source.name().to_string(),
                    };
                    ui.painter().text(pos2(lx + 18.0, y + h * 0.80), Align2::LEFT_CENTER, fit_text(ui, &format!("from bar {bar_n} \u{b7} source {src_name}"), 10.0, left_w - 20.0), egui::FontId::proportional(10.0), dim);
                }
                // ---- the lane: the loop's waveform at its true length from its real start, the repeats dimmed, trimmed parts darkened, the start and end markers
                if empty {
                    let n = crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize));
                    ui.painter().rect_stroke(lane_r, CornerRadius::ZERO, egui::Stroke::new(1.0, DECK_EMPTY_CUE), egui::StrokeKind::Inside);
                    ui.painter().text(lane_r.center(), Align2::CENTER_CENTER, format!("REC records {n} beats, starting on the bar"), egui::FontId::proportional(10.0), dim);
                } else {
                    ui.painter().rect_filled(lane_r, CornerRadius::ZERO, egui::Color32::from_rgb(0x0c, 0x0c, 0x0c));
                    if matches!(state, State::Recording | State::Armed) {
                        // a recording fills red up to where it is against the cycle
                        let w = lane_w * (progress.clamp(0.0, 1.0) * rsize as f32 / cycle as f32).min(1.0);
                        ui.painter().rect_filled(Rect::from_min_size(lane_r.min, vec2(w, lane_h)), CornerRadius::ZERO, red.gamma_multiply(0.6));
                    } else {
                        let base = if lane.mute { DECK_TEXT.gamma_multiply(0.4) } else if !playing { LOOP_GREEN.gamma_multiply(0.55) } else { LOOP_GREEN };
                        let (tsf, tef) = (ts as f32 / 16.0 / rbeats.max(1.0) as f32, te as f32 / 16.0 / rbeats.max(1.0) as f32);
                        for (a, b, p0, p1, rep) in crate::loopdeck::placed_spans(cycle, rbeats.round() as u32, anchor) {
                            let seg = Rect::from_min_max(pos2(lane_l + lane_w * a, lane_r.top()), pos2(lane_l + lane_w * b, lane_r.bottom()));
                            let pk = &view.peaks[k];
                            let (i0, i1) = ((p0 * pk.len() as f32) as usize, ((p1 * pk.len() as f32) as usize).min(pk.len()));
                            draw_peaks_cached(ui, &mut view.col_cache, (k, view.peaks_gen[k], i0, i1), seg, if i0 < i1 { &pk[i0..i1] } else { &[] }, if rep { base.gamma_multiply(0.4) } else { base });
                            // the trimmed parts of this stretch, darkened
                            let dark = egui::Color32::from_rgba_unmultiplied(0x0c, 0x0c, 0x0c, 190);
                            let px = |p: f32| seg.left() + seg.width() * ((p - p0) / (p1 - p0).max(1e-6)).clamp(0.0, 1.0);
                            if tsf > p0 {
                                ui.painter().rect_filled(Rect::from_min_max(seg.left_top(), pos2(px(tsf.min(p1)), seg.bottom())), CornerRadius::ZERO, dark);
                            }
                            if 1.0 - tef < p1 {
                                ui.painter().rect_filled(Rect::from_min_max(pos2(px((1.0 - tef).max(p0)), seg.top()), seg.right_bottom()), CornerRadius::ZERO, dark);
                            }
                        }
                    }
                    // a bar line at each bar
                    for bt in (4..cycle).step_by(4) {
                        let x = lane_l + lane_w * bt as f32 / cycle as f32;
                        ui.painter().line_segment([pos2(x, lane_r.top()), pos2(x, lane_r.bottom())], egui::Stroke::new(1.0, DECK_EMPTY_CUE));
                    }
                    // the markers: where the loop starts and ends in the cycle, moved by the trims; drag one to trim
                    let start_beats = anchor.rem_euclid(rbeats.max(1.0));
                    let (mx0, mx1) = ((start_beats as f32 + ts as f32 / 16.0) / cycle as f32, ((start_beats + rbeats) as f32 - te as f32 / 16.0) / cycle as f32);
                    let mut new_trim: Option<(u16, u16)> = None;
                    for (is_start, mx) in [(true, mx0), (false, mx1.min(0.995))] {
                        let x = lane_l + lane_w * mx;
                        ui.painter().rect_filled(Rect::from_min_max(pos2(x - 1.0, lane_r.top()), pos2(x + 1.0, lane_r.bottom())), CornerRadius::ZERO, DECK_FOCUS);
                        let hit = Rect::from_min_max(pos2(x - 6.0, lane_r.top()), pos2(x + 6.0, lane_r.bottom()));
                        let resp = ui.interact(hit, ui.scope_id().with(id(if is_start { "mk_s" } else { "mk_e" })), egui::Sense::drag()).on_hover_text(if is_start { "Loop start: drag to trim the start (a sixteenth of a beat a step)" } else { "Loop end: drag to trim the end (a sixteenth of a beat a step)" });
                        if resp.dragged() {
                            if let Some(p) = resp.interact_pointer_pos() {
                                let at = (p.x - lane_l) / lane_w * cycle as f32;
                                new_trim = Some(crate::loopdeck::marker_trim(is_start, at, start_beats as f32, rbeats as f32, room, ts, te));
                            }
                        }
                    }
                    if let Some((s2, e2)) = new_trim {
                        if (s2, e2) != (ts, te) {
                            ops.push((k, LaneOp::Trim { start: s2, end: e2 }, 0));
                            touched = true;
                        }
                    }
                }
                // ---- right: line 1 the text buttons, line 2 the dials, MUTE and the state
                let rx = rx0 - right_w;
                let b1 = y + 6.0 + btn_h * 0.5;
                let tb = |x: f32, w: f32, yc: f32, hh: f32| Rect::from_min_size(pos2(x, yc - hh * 0.5), vec2(w, hh));
                let rec_on = matches!(state, State::Recording | State::Armed) || overdub;
                let n_new = crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize));
                let mut bx = rx;
                if deck_btn(ui, tb(bx, 31.0, b1, btn_h), &id("rec"), "REC", rec_on, DeckBtn::Text, PLAY_RED, 9.5).on_hover_text("Record this loop; on a recorded loop: overdub on / off").clicked() {
                    let n = if empty { n_new } else { rsize };
                    if n != rsize {
                        ops.push((k, LaneOp::Size(n), n));
                    }
                    ops.push((k, LaneOp::Record { bpm, sr }, n));
                    touched = true;
                }
                bx += 34.0;
                if empty {
                    if deck_btn(ui, tb(bx, 31.0, b1, btn_h), &id("list"), "LIST", false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                        list_pick = Some(k);
                        touched = true;
                    }
                    if has_kept {
                        if deck_btn(ui, tb(bx + 34.0, 37.0, b1, btn_h), &id("undo_del"), "UNDO", true, DeckBtn::Text, LOOP_GREEN, 9.5).on_hover_text("Bring back the loop deleted from this row").clicked() {
                            view.names[k] = std::mem::take(&mut view.kept_names[k]);
                            ops.push((k, LaneOp::UndoRedo, rsize));
                            touched = true;
                        }
                    }
                } else {
                    if deck_btn(ui, tb(bx, 37.0, b1, btn_h), &id("play"), if playing { "STOP" } else { "PLAY" }, playing, DeckBtn::Text, GREEN, 9.5).on_hover_text("Start or stop this loop on the beat (Shift: at once)").clicked() {
                        let instant = ui.input(|i| i.modifiers.shift);
                        ops.push((k, LaneOp::Trigger { instant }, rsize));
                        touched = true;
                    }
                    bx += 40.0;
                    if deck_btn(ui, tb(bx, 37.0, b1, btn_h), &id("undo"), if has_redo && !has_undo { "REDO" } else { "UNDO" }, false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Undo / redo this loop's last overdub").clicked() && (has_undo || has_redo) {
                        ops.push((k, LaneOp::UndoRedo, rsize));
                        touched = true;
                    }
                    bx += 40.0;
                    if deck_btn(ui, tb(bx, 29.0, b1, btn_h), &id("del"), "DEL", false, DeckBtn::Text, red, 9.5).on_hover_text("Delete this loop").clicked() {
                        view.kept_names[k] = std::mem::take(&mut view.names[k]);
                    ops.push((k, LaneOp::Delete, rsize));
                        touched = true;
                    }
                    bx += 32.0;
                    if deck_btn(ui, tb(bx, 31.0, b1, btn_h), &id("list"), "LIST", false, DeckBtn::Text, DECK_BLUE, 9.5).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                        list_pick = Some(k);
                        touched = true;
                    }
                    // line 2: the three dials (VOL, START, END), MUTE and the state
                    let b2 = b1 + btn_h * 0.5 + 5.0 + knob * 0.5;
                    let dial_x = |i: f32| rx + 16.0 + i * 36.0;
                    let label = |ui: &Ui, i: f32, t: &str| {
                        if big {
                            ui.painter().text(pos2(dial_x(i), b2 + knob * 0.5 + 5.0), Align2::CENTER_CENTER, t, egui::FontId::proportional(8.5), DECK_TEXT);
                        }
                    };
                    if wide {
                        if let Some(v) = crate::ui_loopicons::dial(ui, tb(dial_x(0.0) - knob * 0.5, knob, b2, knob), &id("vol"), lane.level, DECK_BLUE, &format!("Volume {:.0} % (drag up or down; Shift for fine)", lane.level * 100.0)) {
                            lane.level = v;
                            ops.push((k, LaneOp::Level(v), 0));
                            touched = true;
                        }
                        label(ui, 0.0, "VOL");
                    }
                    let orange = DECK_FOCUS;
                    let shift = ui.input(|i| i.modifiers.shift);
                    let tf = |t: u16| if room > 0 { t as f32 / room as f32 } else { 0.0 };
                    if let Some(st) = crate::ui_loopicons::step_dial(ui, tb(dial_x(1.0) - knob * 0.5, knob, b2, knob), &id("trim_s"), tf(ts), orange, &format!("Loop start: {:.2} beats in. Click = one beat later, right-click = one beat back (Shift: a sixteenth); the part before it plays as silence", ts as f32 / 16.0)) {
                        ops.push((k, LaneOp::Trim { start: crate::loopdeck::trim_step(ts, st, shift, room), end: te }, 0));
                        touched = true;
                    }
                    label(ui, 1.0, "START");
                    if let Some(st) = crate::ui_loopicons::step_dial(ui, tb(dial_x(2.0) - knob * 0.5, knob, b2, knob), &id("trim_e"), tf(te), orange, &format!("Loop end: {:.2} beats off the end. Click = one beat earlier, right-click = one beat back (Shift: a sixteenth); the part after it plays as silence", te as f32 / 16.0)) {
                        ops.push((k, LaneOp::Trim { start: ts, end: crate::loopdeck::trim_step(te, st, shift, room) }, 0));
                        touched = true;
                    }
                    label(ui, 2.0, "END");
                    if deck_btn(ui, tb(rx + 110.0, 30.0, b2, 14.0), &id("mute"), "MUTE", lane.mute, DeckBtn::Text, PLAY_RED, 9.0).on_hover_text("Mute this loop").clicked() {
                        lane.mute = !lane.mute;
                        ops.push((k, LaneOp::Mute(lane.mute), 0));
                        touched = true;
                    }
                    let (st_txt, st_c) = match (state, overdub) {
                        (State::Armed, _) => ("armed", red),
                        (State::Recording, _) => ("recording", red),
                        (State::Ready, true) => ("overdub", red),
                        (State::Ready, false) if lane.rec.pend == 3 => ("next bar", egui::Color32::from_rgb(0xf0, 0xc0, 0x40)),
                        (State::Ready, false) if playing => ("playing", LOOP_GREEN),
                        _ => ("stopped", DECK_TEXT),
                    };
                    ui.painter().text(pos2(rx0, b2), Align2::RIGHT_CENTER, st_txt, egui::FontId::proportional(10.0), st_c);
                }
                if touched {
                    view.selected = k;
                }
            }
            // the one shared playhead through the ruler and all the rows
            if let Some(p) = playhead {
                let px = lane_l + lane_w * (p as f32 / cycle as f32);
                ui.painter().line_segment([pos2(px, top), pos2(px, rows_top + LANES as f32 * h)], egui::Stroke::new(2.0, egui::Color32::WHITE));
            }
        }
        let mut y = top;
        for k in 0..0 {
            let h = hs[k];
            let row_r = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h));
            let hovered = pointer.is_some_and(|p| row_r.contains(p));
            let selected = view.selected == k;
            let lh = match view.size {
                LoopSize::Mini => h,
                LoopSize::Small if selected => h * 19.0 / 65.0,
                LoopSize::Large => h / 3.0,
                LoopSize::Small => h,
            };
            let id = |n: &str| format!("ld{d}_{k}_{n}");
            // the row itself (under its buttons): a click selects it
            if ui.interact(row_r, ui.scope_id().with(id("row")), egui::Sense::click()).clicked() {
                view.selected = k;
            }
            if selected && view.size != LoopSize::Mini {
                ui.painter().rect_filled(row_r.shrink2(vec2(2.0, 0.0)), CornerRadius::ZERO, DECK_EMPTY_CUE.gamma_multiply(0.45));
            }
            let lane = &mut ld.lanes[k];
            let (state, playing, overdub) = (lane.rec.state, lane.rec.playing, lane.rec.overdub);
            let (rsize, rbeats, has_undo, has_redo, pend, progress) = (lane.rec.size, lane.rec.beats, lane.rec.has_undo, lane.rec.has_redo, lane.rec.pend, lane.rec.progress());
            let lane_anchor = lane.rec.anchor;
            let bh = (lh - 3.0).max(8.0);
            let ym = y + lh * 0.5;
            let mut x = r.left() + 6.0;
            let mut touched = false;
            // the loop's number, its name (the widest cell, cut with an ellipsis, the whole name in a tooltip), its length in beats
            ui.painter().text(pos2(x, ym), Align2::LEFT_CENTER, format!("{}", k + 1), egui::FontId::proportional(11.0), DECK_TEXT);
            x += 12.0;
            let name_r = Rect::from_min_size(pos2(x, y + 1.0), vec2(name_w_full, bh));
            let full = view.name_of(k);
            if view.renaming == Some(k) {
                let resp = ui.put(name_r, egui::TextEdit::singleline(&mut view.names[k]).font(egui::FontId::proportional(10.0)));
                resp.request_focus();
                if resp.lost_focus() {
                    view.renaming = None;
                }
            } else {
                let shown = fit_text(ui, &full, 10.0, name_w_full - 4.0);
                let ink = if state == State::Empty { DECK_TEXT.gamma_multiply(0.55) } else { DECK_TEXT };
                ui.painter().text(pos2(x + 2.0, ym), Align2::LEFT_CENTER, shown, egui::FontId::proportional(10.0), ink);
                let nr = ui.interact(name_r, ui.scope_id().with(id("name")), egui::Sense::click());
                if nr.double_clicked() {
                    view.renaming = Some(k);
                    touched = true;
                }
                nr.on_hover_text(format!("{full}  (double-click or F2 to rename)"));
            }
            x += name_w_full + 2.0;
            let beats = if state == State::Empty { rsize as f64 } else { rbeats };
            let btxt = if beats.fract() == 0.0 { format!("{}b", beats as u32) } else { format!("{beats:.1}b") };
            ui.painter().text(pos2(x, ym), Align2::LEFT_CENTER, btxt, egui::FontId::proportional(9.5), DECK_TEXT);
            x += 30.0;
            // REC (a dot) / PLAY
            let rec_on = matches!(state, State::Recording | State::Armed) || overdub;
            let rr = Rect::from_min_size(pos2(x, y + 1.0), vec2(32.0, bh));
            if deck_btn(ui, rr, &id("rec"), "REC", rec_on, DeckBtn::Text, PLAY_RED, 10.0).on_hover_text("Record this loop; on a recorded loop: overdub on / off").clicked() {
                // a new recording takes the deck's length (or the row's own): a recorded loop keeps its length
                let n = if state == State::Empty { crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize)) } else { rsize };
                if n != rsize {
                    ops.push((k, LaneOp::Size(n), n));
                }
                ops.push((k, LaneOp::Record { bpm, sr }, n));
                touched = true;
            }
            x += 34.0;
            let xlw = if xl { 40.0 } else { 30.0 };
            let pr = Rect::from_min_size(pos2(x, y + 1.0), vec2(xlw, bh));
            let play_txt = if xl { if playing { "STOP" } else { "PLAY" } } else if playing { "||" } else { ">" };
            if deck_btn(ui, pr, &id("play"), play_txt, playing, DeckBtn::Text, GREEN, 10.0).on_hover_text("Start or stop this loop on the beat (Shift: at once)").clicked() {
                // unshifted: starts or stops the loop ON BEAT; shifted: at once (as a queue press would)
                let instant = ui.input(|i| i.modifiers.shift);
                ops.push((k, LaneOp::Trigger { instant }, rsize));
                touched = true;
            }
            x += xlw + 2.0;
            // the loop's own level and mute
            if wide {
                let lr_ = Rect::from_min_size(pos2(x, y + 1.0), vec2(64.0, bh));
                let mut lvl = lane.level;
                if ui.put(lr_, egui::Slider::new(&mut lvl, 0.0..=1.0).show_value(false)).changed() {
                    lane.level = lvl;
                    ops.push((k, LaneOp::Level(lvl), 0));
                    touched = true;
                }
                x += 68.0;
            }
            let mw = if xl { 40.0 } else { 24.0 };
            let mr = Rect::from_min_size(pos2(x, y + 1.0), vec2(mw, bh));
            if deck_btn(ui, mr, &id("mute"), if xl { "MUTE" } else { "M" }, lane.mute, DeckBtn::Text, PLAY_RED, 10.0).on_hover_text("Mute this loop").clicked() {
                lane.mute = !lane.mute;
                ops.push((k, LaneOp::Mute(lane.mute), 0));
                touched = true;
            }
            x += mw + 4.0;
            // where the editing controls (UNDO, DEL, LIST, length, source) sit: Small: in place of the bar, on hover or on the selected
            // row; Medium: a second line; Large: under the selected row's strip
            let edit_at: Option<(f32, f32)> = match view.size {
                LoopSize::Mini if hovered || selected => Some((x, y + 1.0)),
                LoopSize::Mini => None,
                LoopSize::Small if selected => Some((r.left() + 18.0, y + lh + 22.0)),
                LoopSize::Small => None,
                LoopSize::Large => Some((r.left() + 18.0, y + lh + 1.0)),
            };
            // the state and how far through the loop it is
            let label = match (state, overdub) {
                _ if pend == 3 => "loading at next bar",
                _ if pend == 1 => "starts on the beat",
                _ if pend == 2 => "stops on the beat",
                (State::Empty, _) => "empty",
                (State::Armed, _) => "armed",
                (State::Recording, _) => "recording",
                (State::Ready, true) => "overdub",
                (State::Ready, false) if playing => "playing",
                (State::Ready, false) => "stopped",
            };
            let bar_right = (r.right() - LBL_W - 6.0).max(x + 16.0);
            if !(view.size == LoopSize::Mini && edit_at.is_some()) {
                let bar = Rect::from_min_max(pos2(x, ym - 3.0), pos2(bar_right, ym + 3.0));
                ui.painter().rect_filled(bar, CornerRadius::ZERO, DECK_EMPTY_CUE);
                if state != State::Empty {
                    let w = bar.width() * progress.clamp(0.0, 1.0);
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(w, bar.height())), CornerRadius::ZERO, if overdub { PLAY_RED } else { LOOP_GREEN });
                }
                ui.painter().text(pos2(bar.right() + 6.0, ym), Align2::LEFT_CENTER, label, egui::FontId::proportional(9.5), DECK_TEXT);
            }
            // Large: the selected row opens its strip: a tick on each beat of the loop and the play position
            if view.size == LoopSize::Small && selected && h > lh + 8.0 {
                let strip = Rect::from_min_max(pos2(r.left() + 18.0, y + lh + 2.0), pos2(r.right() - 6.0, y + lh + 19.0));
                ui.painter().rect_filled(strip, CornerRadius::ZERO, WAVE_BG);
                if state != State::Empty {
                    let nb = beats.max(1.0);
                    let step = if strip.width() / nb as f32 >= 4.0 { 1.0 } else { 4.0 };
                    let mut b = 0.0;
                    while b < nb {
                        let tx = strip.left() + strip.width() * (b / nb) as f32;
                        ui.painter().line_segment([pos2(tx, strip.top()), pos2(tx, strip.bottom())], egui::Stroke::new(1.0, DECK_EMPTY_CUE));
                        b += step;
                    }
                    draw_peaks(ui, strip, &view.peaks[k], LOOP_GREEN.gamma_multiply(0.7));
                    let px = strip.left() + strip.width() * progress.clamp(0.0, 1.0);
                    ui.painter().line_segment([pos2(px, strip.top()), pos2(px, strip.bottom())], egui::Stroke::new(1.5, if overdub { PLAY_RED } else { LOOP_GREEN }));
                } else {
                    let n = crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize));
                    ui.painter().text(strip.center(), Align2::CENTER_CENTER, format!("REC records {n} beats, starting on the bar"), egui::FontId::proportional(9.5), DECK_TEXT.gamma_multiply(0.7));
                }
            }
            if xl {
                let lane_r_ = Rect::from_min_max(pos2(lane_l, y + 2.0 * lh + 1.0), pos2(lane_r, y + h - 1.0));
                ui.painter().rect_filled(lane_r_, CornerRadius::ZERO, WAVE_BG);
                match state {
                    State::Empty => {
                        let n = crate::loopdeck::recording_size(ld_len, set_len[k].then_some(rsize));
                        ui.painter().text(lane_r_.center(), Align2::CENTER_CENTER, format!("REC records {n} beats, starting on the bar"), egui::FontId::proportional(9.5), DECK_TEXT.gamma_multiply(0.7));
                    }
                    State::Recording | State::Armed => {
                        // a recording fills up to its own position against the cycle
                        let w = lane_r_.width() * (progress.clamp(0.0, 1.0) * rsize as f32 / cycle as f32).min(1.0);
                        ui.painter().rect_filled(Rect::from_min_size(lane_r_.min, vec2(w, lane_r_.height())), CornerRadius::ZERO, PLAY_RED.gamma_multiply(0.6));
                    }
                    State::Ready => {
                        // the loop at its true length against the cycle: repeats dimmed
                        for (a, b, p0, p1, rep) in crate::loopdeck::placed_spans(cycle, beats.round() as u32, lane_anchor) {
                            let seg = Rect::from_min_max(pos2(lane_r_.left() + lane_r_.width() * a, lane_r_.top()), pos2(lane_r_.left() + lane_r_.width() * b, lane_r_.bottom()));
                            let pk = &view.peaks[k];
                            let (i0, i1) = ((p0 * pk.len() as f32) as usize, ((p1 * pk.len() as f32) as usize).min(pk.len()));
                            let col = if lane.mute { DECK_TEXT.gamma_multiply(0.4) } else { LOOP_GREEN };
                            draw_peaks(ui, seg, if i0 < i1 { &pk[i0..i1] } else { &[] }, if rep { col.gamma_multiply(0.4) } else { col });
                            ui.painter().line_segment([seg.left_top(), seg.left_bottom()], egui::Stroke::new(1.0, DECK_EMPTY_CUE));
                        }
                    }
                }
            }
            if let Some((ex, ey)) = edit_at {
                let mut x = ex;
                let ur = Rect::from_min_size(pos2(x, ey), vec2(40.0, bh));
                let undo_name = if has_redo && !has_undo { "REDO" } else { "UNDO" };
                if deck_btn(ui, ur, &id("undo"), undo_name, false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Undo / redo this loop's last overdub").clicked() && (has_undo || has_redo) {
                    ops.push((k, LaneOp::UndoRedo, rsize));
                    touched = true;
                }
                x += 42.0;
                let dr = Rect::from_min_size(pos2(x, ey), vec2(32.0, bh));
                if deck_btn(ui, dr, &id("del"), "DEL", false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Delete this loop").clicked() {
                    view.kept_names[k] = std::mem::take(&mut view.names[k]);
                    ops.push((k, LaneOp::Delete, rsize));
                    touched = true;
                }
                x += 36.0;
                // LIST: pick a stored loop for this loop (the Recorded loops window, in pick mode)
                let lr2 = Rect::from_min_size(pos2(x, ey), vec2(32.0, bh));
                if deck_btn(ui, lr2, &id("list"), "LIST", false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Bring a recorded loop from the list into this loop").clicked() {
                    list_pick = Some(k);
                    touched = true;
                }
                x += 36.0;
                // length (beats) and source: each a click that goes to the next choice
                let sz = Rect::from_min_size(pos2(x, ey), vec2(30.0, bh));
                if deck_btn(ui, sz, &id("size"), &format!("{rsize}"), false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Length of the next recording, in beats (this loop only)").clicked() {
                    let i = SIZES.iter().position(|&n| n == rsize).unwrap_or(0);
                    let n = SIZES[(i + 1) % SIZES.len()];
                    lane.rec.size = n;
                    size_hand.push(k);
                    ops.push((k, LaneOp::Size(n), n));
                    touched = true;
                }
                x += 32.0;
                if wide {
                    let src_name = match lane.src_deck {
                        Some(o) => format!("Deck {}", deck_name(o)),
                        None => lane.rec.source.name().to_string(),
                    };
                    let sr_r = Rect::from_min_size(pos2(x, ey), vec2(54.0, bh));
                    if deck_btn(ui, sr_r, &id("src"), &src_name, false, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("What this loop records: the main mix, one deck's own sound, or (External mixing) the sound card's input").clicked() {
                        touched = true;
                        // Main -> Deck A..D (not this deck) -> Ext (External mixing only) -> Main
                        use crate::loopdeck::{ExtSwitch, LaneSrc};
                        let cur = match lane.src_deck {
                            Some(o) => LaneSrc::Deck(o),
                            None if lane.rec.source == Source::Ext => LaneSrc::Ext,
                            None => LaneSrc::Main,
                        };
                        let mut next = crate::loopdeck::next_lane_src(cur, d, ext_mixing, crate::engine::NDECKS);
                        if next == LaneSrc::Ext {
                            match crate::loopdeck::ext_switch(crate::recorder::capture_input().is_some(), any_playing) {
                                ExtSwitch::Ready => {}
                                ExtSwitch::Restart => restart_audio = true,
                                ExtSwitch::Refuse => {
                                    note = Some(crate::loopdeck::EXT_REFUSAL);
                                    next = LaneSrc::Main;
                                }
                            }
                        }
                        match next {
                            LaneSrc::Deck(o) => {
                                lane.src_deck = Some(o);
                                ops.push((k, LaneOp::SrcDeck(Some(o)), 0));
                            }
                            LaneSrc::Main => {
                                lane.src_deck = None;
                                lane.rec.source = Source::Main;
                                ops.push((k, LaneOp::SrcDeck(None), 0));
                                ops.push((k, LaneOp::Source(Source::Main), 0));
                            }
                            LaneSrc::Ext => {
                                lane.src_deck = None;
                                lane.rec.source = Source::Ext;
                                ops.push((k, LaneOp::SrcDeck(None), 0));
                                ops.push((k, LaneOp::Source(Source::Ext), 0));
                            }
                        }
                    }
                }
            }
            if touched {
                view.selected = k;
            }
            y += h;
        }
        if let Some(ld) = eng.loopdecks[d].as_mut() {
            for k in size_hand {
                ld.size_set[k] = true;
            }
        }
        if false {
            if let Some(p) = playhead {
                let px = lane_l + (lane_r - lane_l) * (p as f32 / cycle as f32);
                ui.painter().line_segment([pos2(px, top - 14.0), pos2(px, y)], egui::Stroke::new(1.5, egui::Color32::WHITE));
            }
        }
        view.size = stored_size;
        self.mx.lview[d] = view;
        for (k, op, size) in ops {
            // (the row last touched is the row an X1 loop pick goes into)
            if matches!(op, LaneOp::Record { .. } | LaneOp::Trigger { .. } | LaneOp::UndoRedo | LaneOp::Delete) {
                self.mx.loops.touch(d, k);
            }
            self.link.lane_op(d, k, op, size);
        }
        if let Some(k) = list_pick {
            self.mx.loops.pick = Some((d, k));
            self.mx.loops.open = true;
        }
        // the input pair is opened with the sound card: once, when Ext is chosen and it is not open (nothing plays), as for the Loop Recorder
        if restart_audio {
            self.restart_audio = true;
        }
        if let Some(n) = note {
            self.message = n.to_string();
        }
    }
}

impl App {
    /// The deck's top-strip line in Extra large: the sync mode, the deck's tempo, the key and where the shared playhead is in the cycle.
    pub fn loop_info_text(&self, d: usize, eng: &Engine) -> String {
        let sr = eng.out_sr;
        let Some(l) = eng.loopdecks[d].as_ref() else { return String::new() };
        let mode = if !eng.decks[d].sync { "SYNC off" } else if eng.beat_sync { "Beat Sync" } else { "Tempo Sync" };
        let loops: Vec<(bool, f64, f64)> = l.lanes.iter().filter(|x| x.rec.state != crate::looprec::State::Empty && x.rec.len > 0).map(|x| (x.rec.playing, x.rec.beats * 60.0 * sr as f64 / x.rec.len as f64, x.rec.beats)).collect();
        let bpm = crate::loopdeck::deck_tempo(eng.decks[d].sync, eng.master_bpm(), &loops);
        let key_deck = eng.master_deck.filter(|&m| eng.decks[m].track.is_some()).or_else(|| (0..crate::engine::NDECKS).find(|&i| eng.decks[i].playing && eng.decks[i].track.as_ref().is_some_and(|t| t.key.is_some())));
        let key = key_deck.and_then(|m| eng.decks[m].track.as_ref().and_then(|t| t.key)).map(|k| format!("   key {}", crate::track::key_label(k))).unwrap_or_default();
        let bar = l.playhead().map(|p| format!("   bar {} of {}", (p / 4.0) as u32 + 1, (l.cycle() / 4).max(1))).unwrap_or_default();
        format!("{mode}   {bpm:.1} bpm{key}{bar}")
    }
}

impl App {
    /// HV-156 (layout): Large needs two stacked slots. From a layout that shows fewer decks the screen goes to the four-deck Extended layout, in one action,
    /// and stays there when Large is left (the user's ruling, 24 Nov). Nothing audible changes: only the screen is rearranged. One function, for the
    /// Pattern Deck's large view later as well.
    pub fn ensure_layout_for_large(&mut self) -> crate::loopdeck::LayoutChange {
        let change = crate::loopdeck::layout_for_large(self.shown_decks());
        if change == crate::loopdeck::LayoutChange::ToFourDeckExtended {
            self.set_screen_layout(crate::app::Layout::Extended);
            self.prefs.decks = 4;
            self.sync_decks();
            self.message = "Switched to the 4-deck layout for the Large Loop Deck".to_string();
            crate::health::event("layout_for_large", "the screen went to the four-deck Extended layout for a Large Loop Deck");
        }
        change
    }
}
