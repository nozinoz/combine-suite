//! Global section (FX units, recorders, the Master Control panel between them), the decks and the
//! mixer: channel strips and the crossfader row. Laid out after the reference pictures of the
//! original; the header and the master section's panels are in ui_master.rs.

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Stroke, Ui, pos2, vec2};

use crate::app::{App, GlobalPanel, MixerShown, deck_name, dimmed};
use crate::engine::{Engine, KEY_SHIFT_MAX, NDECKS, XfSide, eq_db, knob_db};
use crate::fx;
use crate::ui_deck::{DECKS_GAP, DeckSize, WINDOW_EDGE};
use crate::wave::draw_waveform;
use crate::widgets::*;

/// Width of the full mixer between two decks: two 123 px channels either side of a 2 px black
/// line (Traktor's Mixer layout, layouts/mixer.png 1796-2043).
const MIXER2_W: f32 = 248.0;
/// HV-290: a compact column's width and the largest knob radius (34 px knobs); HV-291: the width with the outer column hidden.
const MIX_COL_W: f32 = 44.0;
const MIX_KR: f32 = 17.0;
/// Traktor 4.4.1 captures of the 8 Mixer Layout combinations (3 Dec, traktor-research): EQ + Fader alone is 122 px wide (1859-1980),
/// Filter + Key + Gain + Cue + Balance alone 120 px (1860-1979, the slim channel), both 248 px.
const MIXER2_INNER_ONLY_W: f32 = 122.0;
const MIXER2_COMPACT_W: f32 = 120.0;
/// Global section: the panel selector column on each outer edge, and the width of each panel
/// (about 350 px for a single effect, review 3.V8; each panel sits flush against its edge).
const GLOBAL_SIDE_W: f32 = 29.0;
const FX_SINGLE_W: f32 = 390.0;
const FX_GROUP_W: f32 = 365.0;
const AUDIO_REC_W: f32 = 430.0;
const LOOP_REC_W: f32 = 361.0;
/// Cap height in the crossfader row knob labels.
const XF_LABEL_CAP: f32 = 7.0;
/// Kill button colour.
const KILL_RED: Color32 = Color32::from_rgb(210, 40, 30);

/// Colour of a lit FX assign button: its FX unit's mode colour (orange for Group and Single, the
/// Pattern Player's green, `FX_PATTERN_GREEN`). Review 2.V9.
fn fx_mode_color(mode: fx::FxMode) -> Color32 {
    match mode {
        fx::FxMode::Single | fx::FxMode::Group => FX_ORANGE,
        fx::FxMode::PatternPlayer => FX_PATTERN_GREEN,
    }
}

/// Where a knob's round LED sits: beside its label, 23 px right of and 22 px under the centre of a
/// 17.5 px knob (Traktor's mixer, layouts/mixer.png).
/// The LED of a knob in the compact mixer columns: under the knob's right shoulder, inside the 44 px column.
fn led_col(c: egui::Pos2, kr: f32) -> egui::Pos2 {
    pos2(c.x + MIX_COL_W * 0.5 - 5.0, c.y + kr + 6.0)
}
fn led_at(c: egui::Pos2, kr: f32) -> egui::Pos2 {
    pos2(c.x + kr + 5.5, c.y + kr + if kr >= 14.0 { 4.5 } else { 7.0 })
}
/// The full mixer's rows in Traktor's Mixer layout with a Full deck (274 px), y from the top of
/// the deck row: GAIN, FLTR, the FX assign boxes, the "FX" label, KEY, the headphone cue; the EQ
/// knobs and the fader top in the inner column. Centres of the outer and inner columns are 29.5
/// and 93.5 px from the mixer's outer edge.
const TK_KR: f32 = 17.5;
const TK_GAIN_Y: f32 = 25.65;
const TK_FLTR_Y: f32 = 80.65;
const TK_FX_Y: f32 = 126.0;
const TK_FX_LABEL_Y: f32 = 156.0;
const TK_KEY_Y: f32 = 192.65;
const TK_CUE_Y: f32 = 254.0;
const TK_PAN_Y: f32 = 298.15;
const TK_EQ_Y: [f32; 3] = [25.65, 80.65, 134.65];
const TK_FADER_Y: f32 = 175.0;
const TK_INNER_X: f32 = 93.5;
const TK_OUTER_X: f32 = 29.5;

/// A row of a channel's outer column in the full mixer.
#[derive(Clone, Copy, PartialEq)]
enum MixRow {
    Gain,
    Fltr,
    Fx,
    Key,
    Pan,
    Cue,
}
impl MixRow {
    /// Height of the row for knobs of radius `kr` (a knob and its label line, the FX assign
    /// buttons with their "FX" label, the headphone button).
    fn height(self, kr: f32) -> f32 {
        match self {
            MixRow::Fx => 28.0,
            MixRow::Cue => 20.0,
            _ => 2.0 * kr + 13.0,
        }
    }
}

/// Key knob value 0..1 for a key offset in semitones (centre = the original key).
fn key_knob(semis: f64) -> f32 {
    (0.5 + semis / (2.0 * KEY_SHIFT_MAX as f64)) as f32
}
fn knob_key(v: f32) -> f64 {
    (v as f64 - 0.5) * 2.0 * KEY_SHIFT_MAX as f64
}

impl App {
    /// Parallel layout: both decks' waveforms stacked full width above the decks (picture 31).
    pub fn parallel_waves(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let r = ui.max_rect();
        // one waveform row per stacked deck: 2 or 4 in the Parallel layout, else the decks whose
        // size is Parallel Slim / Parallel Full
        let decks = self.stacked_decks();
        let n = decks.len();
        if n == 0 {
            return;
        }
        // Traktor (picture 31): inside the 3 px window frame, a 1 px black line under the header,
        // #181818 rows 1 px apart (91 px each for two decks; the decks draw the 2 px line under); the
        // letter 5 px in, the waveform from 28 px
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
        let inner = r.shrink2(vec2(WINDOW_EDGE, 0.0));
        let h = ((r.height() - 1.0 - (n as f32 - 1.0)) / n as f32).floor();
        let time = ui.input(|i| i.time);
        for (i, &d) in decks.iter().enumerate() {
            let row = Rect::from_min_size(pos2(inner.left(), r.top() + 1.0 + i as f32 * (h + 1.0)), vec2(inner.width(), h));
            ui.painter().rect_filled(row, CornerRadius::ZERO, grey(24));
            label(ui, pos2(row.left() + 5.0, row.center().y - 3.5), Align2::LEFT_CENTER, deck_name(d), 15.0 / 0.693, grey(160));
            let wr = Rect::from_min_max(pos2(row.left() + 28.0, row.top()), row.max);
            let opts = self.wave_opts(d, self.size_of(d), &eng.decks[d], time, eng.master_beats_for(d));
            let dz = self.prefs.default_zoom;
            draw_waveform(ui, wr, 10 + d, &mut eng.decks[d], &opts, &mut self.dui.zoom[d], dz);
            if let Some(t) = eng.decks[d].track.as_ref() {
                let bpm = eng.decks[d].track_bpm().unwrap_or(t.bpm);
                let title = if t.artist.is_empty() { t.title.clone() } else { format!("{} — {}", t.artist, t.title) };
                let info = if bpm > 0.0 { format!("{title} · {bpm:.1} BPM") } else { title };
                let pill_w = (info.chars().count() as f32 * 5.8 + 14.0).min((wr.width() * 0.45).max(80.0));
                let pill = Rect::from_min_size(pos2(wr.left() + 4.0, wr.top() + 2.0), vec2(pill_w, 15.0));
                let p = ui.painter().with_clip_rect(pill);
                p.rect_filled(pill, CornerRadius::from(2.0), Color32::from_rgba_unmultiplied(14, 14, 16, 200));
                p.text(pos2(pill.left() + 5.0, pill.center().y), Align2::LEFT_CENTER, info, font(10.0), grey(220));
            }
        }
    }

    /// The global section (81 px, review 3.V5): the panel selector buttons sit on the outer edges,
    /// each panel is drawn flush against its edge, the Master Control panel is in the middle.
    pub fn fx_row(&mut self, ui: &mut Ui, eng: &mut Engine) {
        // Traktor: a 2 px black line under the header, then the global section on #181818
        let full = ui.max_rect();
        ui.painter().rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        let r = Rect::from_min_max(pos2(full.left(), full.top() + DECKS_GAP), full.max);
        ui.painter().rect_filled(r, CornerRadius::ZERO, DECK_BG);
        // the Master Control panel: 239 px (Traktor, layouts/mixer.png 1800-2038)
        let mid_w = 239.0;
        let side_w = GLOBAL_SIDE_W;
        let pad = 3.0;
        let h = r.height() - 2.0 * pad;
        let avail = (r.width() - mid_w - 8.0 - 2.0 * side_w) / 2.0;
        let mut edge = [r.left() + side_w, r.right() - side_w];
        // panel selector buttons, flush against the window edges: the FX unit and a recorder
        for side in 0..2 {
            let x = if side == 0 { r.left() } else { r.right() - side_w };
            let [a, b] = GlobalPanel::choices(side);
            // two buttons filling the section's height with a 2 px gap (Traktor: 39 and 40 px)
            let bh = ((r.height() - 2.0) / 2.0).floor();
            for (i, g) in [a, b].into_iter().enumerate() {
                let br = if i == 0 {
                    Rect::from_min_size(pos2(x, r.top()), vec2(side_w, bh))
                } else {
                    Rect::from_min_max(pos2(x, r.top() + bh + 2.0), pos2(x + side_w, r.bottom()))
                };
                let on = self.global[side] == g;
                let tip = match g {
                    GlobalPanel::Fx(_) => {
                        if side == 0 {
                            "Show FX Unit 1"
                        } else {
                            "Show FX Unit 2"
                        }
                    }
                    GlobalPanel::LoopRecorder => "Show the LOOP RECORDER",
                    GlobalPanel::AudioRecorder => "Show the AUDIO RECORDER",
                };
                let resp = ui.interact(br, ui.scope_id().with(("gsel", side, i)), egui::Sense::click());
                let fill = if on {
                    Color32::from_rgb(0xe8, 0xe8, 0xe8)
                } else if resp.hovered() {
                    DECK_BTN_HOVER
                } else {
                    DECK_BLOCK_BG
                };
                ui.painter().rect_filled(br, CornerRadius::from(1.0), fill);
                let ink = if on { Color32::from_rgb(0x14, 0x14, 0x14) } else { DECK_BTN_TEXT };
                let c = br.center();
                match g {
                    GlobalPanel::Fx(_) => label(ui, c, Align2::CENTER_CENTER, "FX", 10.0, ink),
                    GlobalPanel::LoopRecorder => {
                        // a loop: a capsule outline
                        ui.painter().rect_stroke(Rect::from_center_size(c, vec2(7.0, 15.0)), CornerRadius::same(4), Stroke::new(1.6, ink), egui::StrokeKind::Inside);
                    }
                    GlobalPanel::AudioRecorder => {
                        ui.painter().circle_stroke(c, 6.0, Stroke::new(1.5, ink));
                        ui.painter().circle_filled(c, 2.6, if on { Color32::from_rgb(190, 30, 30) } else { ink });
                    }
                }
                if resp.on_hover_text(tip).clicked() && !on {
                    self.global[side] = g;
                    self.save_settings(eng);
                }
            }
        }
        for side in 0..2 {
            // the width each panel needs; it sits against its outer edge, whatever room is left
            // stays empty
            let w = match self.global[side] {
                GlobalPanel::Fx(s) => {
                    let u = eng.fx.unit_for_side(s);
                    // (the Pattern Player is as wide as Single)
                    if eng.fx.units[u].mode == fx::FxMode::Group { FX_GROUP_W } else { FX_SINGLE_W }
                }
                GlobalPanel::AudioRecorder => AUDIO_REC_W,
                GlobalPanel::LoopRecorder => LOOP_REC_W,
            }
            .min(avail);
            // Traktor's panels start 2 px from the selector column (Extended capture: buttons 0-28,
            // panel from x 31); the LOOP RECORDER fills the section's whole height
            let x = if side == 0 { edge[0] + 2.0 } else { edge[1] - 2.0 - w };
            let full_h = self.global[side] == GlobalPanel::LoopRecorder;
            let fr = if full_h { Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())) } else { Rect::from_min_size(pos2(x, r.top() + pad), vec2(w, h)) };
            edge[side] = if side == 0 { fr.right() } else { fr.left() };
            // Preferences > Global Settings > Global Section: an FX unit or a recorder (pictures 15, 33)
            match self.global[side] {
                GlobalPanel::Fx(s) => {
                    let u = eng.fx.unit_for_side(s);
                    self.fx_panel(ui, fr, s, u, eng);
                }
                GlobalPanel::AudioRecorder => self.audio_recorder_panel(ui, fr, eng),
                GlobalPanel::LoopRecorder => self.loop_recorder_panel(ui, fr, eng),
            }
        }
        // Master Control panel (always shown, manual 694-695), centred between the two sides
        // 4 px from the top and bottom of the section, 120 px left of the middle
        let cx = r.center().x.round();
        let m = Rect::from_min_size(pos2(cx - 120.0, r.top() + 4.0), vec2(mid_w, r.height() - 8.0));
        self.master_panel(ui, m, eng);
        // 2 px black lines close the Master Control panel's section on both sides: 4 px clear of
        // it on the left, 5 px on the right (Mixer capture)
        for x in [m.left() - 6.0, m.right() + 5.0] {
            ui.painter().rect_filled(Rect::from_min_size(pos2(x, full.top()), vec2(2.0, full.height())), CornerRadius::ZERO, Color32::BLACK);
        }
        // Part 1 #6 / #10 & V2-057 HUD prep: context-collapsible hybrid toggles in the flanking trays
        // (kept clear of the Master box + visual parity region borders; WAVE mode stays untouched)
        let left_tray_w = (m.left() - 24.0) - (edge[0] + 4.0);
        if left_tray_w >= 54.0 {
            let bw = left_tray_w.min(82.0);
            let bx = m.left() - 24.0 - bw;
            let eh_open = self.hybrid_bar_expanded();
            let eh_act = self.hybrid_state_active();
            let bank_r = Rect::from_min_size(pos2(bx, r.top() + 12.0), vec2(bw, 19.0));
            let bank_lbl = if eh_open {
                "E-H \u{25be}"
            } else if eh_act {
                "E-H \u{25b8} \u{2022}"
            } else {
                "E-H \u{25b8}"
            };
            if hybrid_pill(ui, bank_r, "hud_bank_eh", bank_lbl, eh_open, eh_act, DECK_BLUE)
                .on_hover_text("Expand / collapse E-H hybrid bank, Inserts, PerfCap & Macro bar")
                .clicked()
            {
                self.toggle_hybrid_bar();
            }
            let wm = wave_mode();
            let w_short = match wm {
                WaveMode::Ultraviolet => "WAVE: UV",
                WaveMode::Infrared => "WAVE: IR",
                WaveMode::XRay => "WAVE: XRAY",
                WaveMode::Spectrum => "WAVE: SPEC",
                WaveMode::ThreeBand => "3-BAND",
            };
            let wave_r = Rect::from_min_size(pos2(bx, r.top() + 42.0), vec2(bw, 26.0));
            let wave_col = if wm == WaveMode::ThreeBand { Color32::from_rgb(0x00, 0x54, 0xD8) } else { DECK_BLUE };
            if flat(ui, wave_r, "hud_wave_mode", w_short, wm == WaveMode::ThreeBand, wave_col)
                .on_hover_text(format!("Waveform colour mode: {} (click to cycle)", wm.name()))
                .clicked()
            {
                let next = WaveMode::from_index((wm.index() + 1) % WAVE_MODES.len() as u8);
                set_wave_mode(next);
            }
        }
        let right_tray_w = (edge[1] - 4.0) - (m.right() + 24.0);
        if right_tray_w >= 54.0 {
            let bw = right_tray_w.min(84.0);
            let bx = m.right() + 24.0;
            let fill_open = self.fill_tray_expanded();
            let fill_act = self.fill_state_active();
            if !fill_open {
                let pill_r = Rect::from_min_size(pos2(bx, r.top() + 12.0), vec2(bw, 19.0));
                let lbl = if fill_act { "FILL \u{25b8} \u{2022}" } else { "FILL \u{25b8}" };
                if hybrid_pill(ui, pill_r, "hud_drum_fill_pill", lbl, false, fill_act, FX_ORANGE)
                    .on_hover_text("Expand Drum Fill & Buildup controls (FILL | BLD, division, density)")
                    .clicked()
                {
                    self.toggle_fill_tray();
                }
            } else {
                let box_r = Rect::from_min_size(pos2(bx, r.top() + 4.0), vec2(bw, (r.height() - 8.0).max(60.0)));
                self.fill_stack_controls(ui, box_r, true);
            }
        }
    }

    /// One FX unit in the global section (manual 817-862, review 3.V6, 3.V8): the unit number in
    /// its mode colour with a menu glyph (Single / Group / Save Snapshot, one dot = Single, three
    /// stacked = Group), D/W with ON / OFF under it, then one effect with its three knobs and
    /// buttons, or three stacked effect selectors with a knob and ON / OFF each.
    fn fx_panel(&mut self, ui: &mut Ui, fr: Rect, side: usize, u: usize, eng: &mut Engine) {
        ui.painter().rect_filled(fr, CornerRadius::from(2.0), grey(24));
        let on_col = Color32::from_rgb(170, 85, 0);
        let btn_col = Color32::from_rgb(190, 150, 30);
        let mode = eng.fx.units[u].mode;
        // unit number: opens the FX Unit Config menu
        let nr = sub(fr, 2.0, 2.0, 36.0, 26.0);
        let nresp = ui.interact(nr, ui.scope_id().with(("fxnum", side)), egui::Sense::click());
        let ncol = fx_mode_color(mode);
        let nbg = if nresp.hovered() { grey(40) } else { grey(24) };
        ui.painter().rect_filled(nr, CornerRadius::from(2.0), nbg);
        label(ui, pos2(nr.left() + 12.0, nr.center().y), Align2::CENTER_CENTER, format!("{}", u + 1), 15.0, ncol);
        // one dot Single, three Group, none for the Pattern Player
        let dots = match mode {
            fx::FxMode::Group => 3,
            fx::FxMode::Single => 1,
            fx::FxMode::PatternPlayer => 0,
        };
        for i in 0..dots {
            let y = if dots == 1 { nr.center().y } else { nr.center().y - 5.0 + i as f32 * 5.0 };
            ui.painter().circle_filled(pos2(nr.left() + 27.0, y), 1.6, ncol);
        }
        let mut save = false;
        let routing = eng.fx.units[u].routing;
        let has_snap = eng.fx.has_snapshot(u);
        egui::Popup::menu(&nresp.on_hover_text("FX Unit menu: mode, routing, snapshots")).show(|ui| {
            // Traktor's order: Group / Single / Pattern Player | Send / Insert / Post Fader | Save / Load Snapshot
            for m in [fx::FxMode::Group, fx::FxMode::Single, fx::FxMode::PatternPlayer] {
                if ui.selectable_label(mode == m, m.name()).clicked() {
                    eng.fx.set_mode(u, m);
                    save = true;
                    ui.close();
                }
            }
            ui.separator();
            ui.add_enabled_ui(false, |ui| ui.selectable_label(routing == fx::FxRouting::Send, "Send")).inner.on_disabled_hover_text(
                "Send needs an external mixer with a multi-channel sound card (Mixing Mode: External); not scheduled for a release yet",
            );
            for r in [fx::FxRouting::Insert, fx::FxRouting::PostFader] {
                let tip = if r == fx::FxRouting::Insert { "Before the channel filter" } else { "After the channel fader: still heard with the fader down" };
                if ui.selectable_label(routing == r, r.name()).on_hover_text(tip).clicked() {
                    eng.fx.units[u].routing = r;
                    save = true;
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Save Snapshot").on_hover_text("Keep these settings; they come back the next time this effect is picked").clicked() {
                eng.fx.save_snapshot(u);
                self.message = format!("FX {}: snapshot saved.", u + 1);
                save = true;
                ui.close();
            }
            if ui
                .add_enabled(has_snap, egui::Button::new("Load Snapshot"))
                .on_hover_text("Put back the settings saved with Save Snapshot")
                .on_disabled_hover_text("No snapshot saved for this effect yet")
                .clicked()
            {
                if eng.fx.load_snapshot(u) {
                    self.message = format!("FX {}: snapshot loaded.", u + 1);
                }
                ui.close();
            }
        });
        // channels using this unit and its routing (Preferences > Effects), under the number
        let decks: Vec<&str> = (0..NDECKS).filter(|&d| eng.decks[d].fx[u]).map(deck_name).collect();
        let txt = if decks.is_empty() { "-".to_string() } else { decks.join(" ") };
        let tr = sub(fr, 0.0, 28.0, 38.0, 24.0);
        let pt = ui.painter().with_clip_rect(tr);
        pt.text(pos2(tr.center().x, tr.top() + 6.0), Align2::CENTER_CENTER, txt, font(9.0), if decks.is_empty() { TEXT_DIM } else { TEXT });
        let rname = match eng.fx.units[u].routing {
            fx::FxRouting::PostFader => "POST",
            fx::FxRouting::Send => "SEND",
            fx::FxRouting::Insert => "INSERT",
        };
        pt.text(pos2(tr.center().x, tr.top() + 17.0), Align2::CENTER_CENTER, rname, font(7.5), grey(110));
        // with 4 FX Units, 1 and 3 share the left panel, 2 and 4 the right (manual 4891)
        if eng.fx.four {
            for (i, unit) in [side, side + 2].into_iter().enumerate() {
                let br = sub(fr, 4.0 + i as f32 * 16.0, 55.0, 14.0, 13.0);
                if flat(ui, br, &format!("fxshow{side}_{i}"), &format!("{}", unit + 1), u == unit, Color32::from_rgb(110, 60, 10))
                    .on_hover_text(format!("Show FX Unit {}", unit + 1))
                    .clicked()
                {
                    eng.fx.shown[side] = unit;
                }
            }
        }
        if mode == fx::FxMode::PatternPlayer {
            save |= self.pattern_panel(ui, fr, side, u, eng);
            if save {
                self.save_settings(eng);
            }
            return;
        }
        // D/W (D/RNG for the LFO filters), with the unit's OFF / ON under it
        let kind0 = eng.fx.units[u].kinds[0];
        let unit_on = eng.fx.units[u].on;
        let kc = if unit_on { FX_ORANGE } else { grey(120) };
        let dw_label = if mode == fx::FxMode::Single { kind0.info().dw } else { "D/W" };
        let unit = &mut eng.fx.units[u];
        knob(ui, pos2(fr.left() + 54.0, fr.top() + 25.0), 11.0, &format!("fxdw{side}"), &mut unit.dw, 0.5, dw_label, kc, false)
            .on_hover_text(format!("{dw_label} {:.0} %", unit.dw * 100.0));
        let onr = sub(fr, 40.0, 53.0, 30.0, 15.0);
        if flat(ui, onr, &format!("fxon{side}"), if unit_on { "ON" } else { "OFF" }, unit_on, on_col).on_hover_text("FX On: switch the effect on and off").clicked() {
            unit.on = !unit.on;
        }
        let x0 = fr.left() + 78.0;
        let mut pick: Option<(usize, fx::FxKind)> = None;
        let presel = eng.fx.presel.clone();
        let selector = |ui: &mut Ui, rect: Rect, id: (usize, usize), cur: fx::FxKind, pick: &mut Option<(usize, fx::FxKind)>| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            egui::ComboBox::from_id_salt(("fxsel", id.0, id.1)).width(rect.width() - 6.0).selected_text(cur.name()).show_ui(&mut child, |ui| {
                let list: Vec<fx::FxKind> = if presel.is_empty() { fx::ALL_FX.to_vec() } else { presel.clone() };
                // "No effect" first: it empties the slot
                for k in std::iter::once(fx::FxKind::NoEffect).chain(list) {
                    if ui.selectable_label(k == cur, k.name()).on_hover_text(k.info().hint).clicked() {
                        *pick = Some((id.1, k));
                    }
                }
                if !fx::UNAVAILABLE_FX.is_empty() {
                    ui.separator();
                    for name in fx::UNAVAILABLE_FX {
                        ui.add_enabled_ui(false, |ui| ui.selectable_label(false, name))
                            .inner
                            .on_disabled_hover_text("This effect is not available yet");
                    }
                }
            });
        };
        match mode {
            fx::FxMode::Single => {
                selector(ui, Rect::from_min_size(pos2(x0, fr.top() + 4.0), vec2(140.0, 20.0)), (side, 0), kind0, &mut pick);
                let info = kind0.info();
                let hr = Rect::from_min_size(pos2(x0 + 2.0, fr.top() + 30.0), vec2(140.0, 12.0));
                ui.painter().with_clip_rect(hr).text(hr.left_center(), Align2::LEFT_CENTER, info.hint, font(8.5), TEXT_DIM);
                // RST: the effect's parameters back to their defaults
                let rst = Rect::from_min_size(pos2(x0, fr.top() + 53.0), vec2(34.0, 15.0));
                if flat(ui, rst, &format!("fxrst{side}"), "RST", false, on_col).on_hover_text("Reset this effect's knobs and buttons to their defaults").clicked() {
                    eng.fx.reset(u);
                }
                let def = eng.fx.defaults(kind0);
                let unit = &mut eng.fx.units[u];
                for i in 0..3 {
                    let cx = x0 + 162.0 + i as f32 * 58.0;
                    let name = kind0.knob_label(i, &unit.b);
                    if !name.is_empty() {
                        let b = unit.b;
                        let resp = knob(ui, pos2(cx, fr.top() + 25.0), 11.0, &format!("fxk{side}_{i}"), &mut unit.k[i], def.k[i], name, kc, kind0.knob_bipolar(i, &b));
                        let val = kind0.knob_value(i, unit.k[i], &b).unwrap_or_else(|| format!("{:.0} %", unit.k[i] * 100.0));
                        resp.on_hover_text(format!("{name}: {val}"));
                    }
                    let bname = info.buttons[i];
                    if !bname.is_empty() {
                        let br = Rect::from_center_size(pos2(cx, fr.top() + 60.0), vec2(50.0, 15.0));
                        let momentary = kind0.momentary(i);
                        let lit = unit.b[i] && !momentary;
                        if flat(ui, br, &format!("fxb{side}_{i}"), bname, lit, btn_col).clicked() {
                            if momentary {
                                unit.lfo_reset();
                            } else {
                                unit.b[i] = !unit.b[i];
                            }
                        }
                    }
                }
            }
            fx::FxMode::PatternPlayer => {}
            fx::FxMode::Group => {
                // three stacked selectors, then a knob with an OFF / ON button under it for each
                for s in 0..3 {
                    let kind = eng.fx.units[u].kinds[s];
                    selector(ui, Rect::from_min_size(pos2(x0, fr.top() + 3.0 + s as f32 * 24.0), vec2(112.0, 20.0)), (side, s), kind, &mut pick);
                    let def = eng.fx.defaults(kind);
                    let unit = &mut eng.fx.units[u];
                    let gk = kind.info().group_knob;
                    let kname = kind.info().knobs[gk];
                    let col = if unit_on && unit.slot_on[s] { FX_ORANGE } else { grey(120) };
                    let cx = x0 + 112.0 + 28.0 + s as f32 * 58.0;
                    if kind != fx::FxKind::NoEffect {
                        let short: String = kind.name().chars().take(9).collect();
                        knob(ui, pos2(cx, fr.top() + 25.0), 11.0, &format!("fxa{side}_{s}"), &mut unit.amount[s], def.amount, &short, col, kind.group_bipolar())
                            .on_hover_text(format!("{} amount (works like {kname}); double-click for the default", kind.name()));
                    }
                    let br = Rect::from_center_size(pos2(cx, fr.top() + 60.0), vec2(50.0, 15.0));
                    if flat(ui, br, &format!("fxso{side}_{s}"), if unit.slot_on[s] { "ON" } else { "OFF" }, unit.slot_on[s], btn_col).on_hover_text("Effect On").clicked() {
                        unit.slot_on[s] = !unit.slot_on[s];
                    }
                }
            }
        }
        if let Some((slot, k)) = pick {
            eng.fx.select(u, slot, k);
            save = true;
        }
        if save {
            self.save_settings(eng);
        }
    }

    /// A unit in Pattern Player mode (rc.41, manual 864-905): Volume and PLAY / STOP where Single
    /// and Group have D/W and ON; the kit and the sample (previous / next) on top, the pattern grid
    /// (16 steps, click to switch one, the play marker on the step playing) under them, and the
    /// Pattern, Pitch and Decay knobs with DUCK under Decay. Returns true when a setting that is
    /// kept (kit, sample, a step, ducking) changed.
    fn pattern_panel(&mut self, ui: &mut Ui, fr: Rect, side: usize, u: usize, eng: &mut Engine) -> bool {
        use crate::pattern::{KITS, NPATTERNS, NSTEPS, SAMPLE_NAMES};
        let mut changed = false;
        let beat = eng.fx_clock;
        let marker = eng.fx.units[u].pp.step_at(beat);
        let p = &mut eng.fx.units[u].pp;
        if p.playing {
            ui.ctx().request_repaint();
        }
        let green = FX_PATTERN_GREEN;
        let dim_green = Color32::from_rgb(0x00, 0x6e, 0x4a);
        let kc = if p.playing { green } else { grey(120) };
        knob(ui, pos2(fr.left() + 54.0, fr.top() + 25.0), 11.0, &format!("ppvol{side}"), &mut p.volume, 0.7, "VOL", kc, false)
            .on_hover_text(format!("Volume {:.0} %: the sample's level, and the ducking depth", p.volume * 100.0));
        let onr = sub(fr, 40.0, 53.0, 30.0, 15.0);
        let play = flat(ui, onr, &format!("ppplay{side}"), if p.playing { "STOP" } else { "PLAY" }, p.playing, dim_green)
            .on_hover_text("Play / Stop: the pattern starts on step 1, on the beat of the master clock nearest to the press")
            .clicked();
        let x0 = fr.left() + 78.0;
        // kit
        let kit_r = Rect::from_min_size(pos2(x0, fr.top() + 4.0), vec2(56.0, 20.0));
        {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(kit_r));
            egui::ComboBox::from_id_salt(("ppkit", side)).width(50.0).selected_text(KITS[p.kit as usize % KITS.len()]).show_ui(&mut child, |ui| {
                for (i, k) in KITS.iter().enumerate() {
                    if ui.selectable_label(p.kit as usize == i, *k).on_hover_text("TR-808 samples by Michael Fischer, CC0 1.0").clicked() {
                        p.kit = i as u8;
                        changed = true;
                    }
                }
            });
        }
        // sample: previous, its name, next
        let prev = Rect::from_min_size(pos2(x0 + 60.0, fr.top() + 5.0), vec2(14.0, 18.0));
        if flat(ui, prev, &format!("ppprev{side}"), "<", false, dim_green).on_hover_text("Previous sample").clicked() {
            p.step_sample(-1);
            changed = true;
        }
        let nr = Rect::from_min_size(pos2(x0 + 76.0, fr.top() + 5.0), vec2(62.0, 18.0));
        ui.painter().rect_filled(nr, CornerRadius::from(1.0), grey(34));
        label(ui, nr.center(), Align2::CENTER_CENTER, SAMPLE_NAMES[p.sample as usize % SAMPLE_NAMES.len()], 9.0, TEXT);
        let next = Rect::from_min_size(pos2(x0 + 140.0, fr.top() + 5.0), vec2(14.0, 18.0));
        if flat(ui, next, &format!("ppnext{side}"), ">", false, dim_green).on_hover_text("Next sample").clicked() {
            p.step_sample(1);
            changed = true;
        }
        // the pattern grid: 16 squares in four groups of four, the play marker on the step playing
        for i in 0..NSTEPS {
            let x = x0 + i as f32 * 9.0 + (i / 4) as f32 * 2.0;
            let cell = Rect::from_min_size(pos2(x, fr.top() + 32.0), vec2(8.0, 16.0));
            let resp = ui.interact(cell, ui.scope_id().with(("ppstep", side, i)), egui::Sense::click());
            let on = p.step_on(i);
            let fill = match (on, marker == Some(i)) {
                (true, true) => Color32::WHITE,
                (true, false) => green,
                (false, true) => grey(110),
                (false, false) if resp.hovered() => grey(60),
                (false, false) => grey(40),
            };
            ui.painter().rect_filled(cell, CornerRadius::from(1.0), fill);
            if resp.on_hover_text(format!("Step {}: click to switch it on or off", i + 1)).clicked() {
                p.toggle_step(i);
                changed = true;
            }
        }
        let info = format!("Pattern {} / {NPATTERNS}{}", p.pattern + 1, if p.customized() { " (edited)" } else { "" });
        label(ui, pos2(x0, fr.top() + 60.0), Align2::LEFT_CENTER, info, 8.5, TEXT_DIM);
        // Pattern (kept between frames as a float so a slow drag still moves it), Pitch, Decay
        let pid = ui.scope_id().with(("pppat", side));
        let held: Option<f32> = ui.data(|d| d.get_temp(pid));
        let mut pv = held.filter(|v| (v * (NPATTERNS - 1) as f32).round() as u8 == p.pattern).unwrap_or(p.pattern_knob());
        let cx = |i: usize| x0 + 162.0 + i as f32 * 58.0;
        knob(ui, pos2(cx(0), fr.top() + 25.0), 11.0, &format!("pppatk{side}"), &mut pv, 0.0, "PATTERN", kc, false)
            .on_hover_text("Pattern: the sound's patterns, from the calmest to the busiest");
        ui.data_mut(|d| d.insert_temp(pid, pv));
        p.set_pattern_knob(pv);
        knob(ui, pos2(cx(1), fr.top() + 25.0), 11.0, &format!("pppit{side}"), &mut p.pitch, 0.5, "PITCH", kc, true)
            .on_hover_text(format!("Pitch {:+.1} semitones (no time stretch: up is shorter)", p.semis()));
        knob(ui, pos2(cx(2), fr.top() + 25.0), 11.0, &format!("ppdec{side}"), &mut p.decay, 1.0, "DECAY", kc, false)
            .on_hover_text(format!("Decay {:.0} % of the sample; ducking release {:.0} ms", p.decay * 100.0, (0.2 + 0.3 * p.decay) * 1000.0));
        label(ui, pos2(cx(1), fr.top() + 60.0), Align2::CENTER_CENTER, format!("{:+.1} st", p.semis()), 8.5, TEXT_DIM);
        let duck = Rect::from_center_size(pos2(cx(2), fr.top() + 60.0), vec2(50.0, 15.0));
        if flat(ui, duck, &format!("ppduck{side}"), "DUCK", p.ducking, dim_green)
            .on_hover_text("Ducking: the deck under this unit dips at each hit (depth: Volume, release: Decay)")
            .clicked()
        {
            p.ducking = !p.ducking;
            changed = true;
        }
        if play {
            eng.fx.pp_play(u, beat);
        }
        changed
    }

    /// Mixer FX of a channel (manual 2197-2226): the On LED in the effect's colour, a label that
    /// opens the drop-down (Filter + the four slots), and the amount knob.
    fn mixer_fx(&mut self, ui: &mut Ui, d: usize, knob_c: egui::Pos2, kr: f32, led_c: egui::Pos2, label_r: Rect, eng: &mut Engine) {
        let kind = eng.fx.mixer_kind(eng.decks[d].mfx_sel);
        let slots = eng.fx.mixer_slots;
        let [r, g, b] = kind.color();
        let col = Color32::from_rgb(r, g, b);
        let deck = &mut eng.decks[d];
        let kc = if deck.mfx_on { col } else { KNOB_ARC };
        let (title, tip) = if kind == fx::MixerFxKind::Filter {
            ("Filter knob".to_string(), "Left: cut the highs. Right: cut the lows. Double-click to reset.")
        } else {
            (format!("{} knob", kind.name()), "Turn away from the centre for more. Double-click to reset.")
        };
        let pct = (deck.filter - 0.5) * 200.0;
        knob(ui, knob_c, kr, &format!("flt{d}"), &mut deck.filter, 0.5, "", kc, true).knob_tip(&title, tip, format!("{} {pct:+.0} %", kind.short()));
        if led(ui, led_c, &format!("mfxon{d}"), deck.mfx_on, col).tip("Mixer FX on", "Switches this channel's Mixer FX on and off.").clicked() {
            deck.mfx_on = !deck.mfx_on;
        }
        let lresp = ui.interact(label_r, ui.scope_id().with(("mfxl", d)), egui::Sense::click());
        // Traktor: a #323232 box with a small chevron, then the name in light grey (caps 7 px)
        ui.painter().rect_filled(label_r, CornerRadius::ZERO, if lresp.hovered() { grey(0x46) } else { grey(0x32) });
        let tc = grey(0xc2);
        let ay = label_r.center().y;
        let ax = label_r.left() + 5.0;
        ui.painter().add(egui::Shape::line(vec![pos2(ax - 2.5, ay - 1.2), pos2(ax, ay + 1.3), pos2(ax + 2.5, ay - 1.2)], Stroke::new(1.0, grey(0x96))));
        ui.painter().text(pos2(label_r.left() + 10.0, ay - 0.5), Align2::LEFT_CENTER, kind.short(), font(7.0 / 0.693), tc);
        egui::Popup::menu(&lresp.tip("Mixer FX", "Chooses the effect the channel's FX knob controls.")).show(|ui| {
            for sel in 0..5 {
                let k = if sel == 0 { fx::MixerFxKind::Filter } else { slots[sel - 1] };
                if ui.selectable_label(deck.mfx_sel == sel, k.name()).clicked() {
                    deck.mfx_sel = sel;
                }
            }
        });
    }

    /// Crossfader bar under the decks (manual 1582-1596): auto-fade and step buttons, the
    /// crossfader assign buttons, the crossfader, the headphone knobs and the AUX knob.
    /// `active` false (External mixing, as Traktor Pro 4 draws it): the crossfader's empty slot,
    /// no auto-fade or step buttons and no curve knob, AUX and the headphone knobs dimmed; the
    /// A B / C D assign stays.
    pub fn xfader_row(&mut self, ui: &mut Ui, eng: &mut Engine, active: bool) {
        // Traktor (layouts/mixer.png 437-480): a 42 px #181818 row, then a 2 px black line
        let full = ui.max_rect();
        let r = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - DECKS_GAP));
        ui.painter().rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        ui.painter().rect_filled(r, CornerRadius::ZERO, grey(24));
        let cx = r.center().x.round();
        // the track's 4 px black line runs 456-459 in the row starting at 437
        let cy = r.top() + 21.0;
        // a 156 px track and a 10x32 handle (widgets::hfader)
        let xr = Rect::from_min_max(pos2(cx - 78.0, cy - 16.0), pos2(cx + 78.0, cy + 16.0));
        if active {
            let mut xf = eng.xfader;
            if hfader(ui, xr, "xfader", &mut xf, 0.0).on_hover_text("Crossfader (double-click to centre)").dragged() {
                eng.xf_target = None;
            }
            eng.xfader = xf;
        } else {
            hfader_slot(ui, xr);
        }
        // crossfader assign: a 2x2 "A B / C D" grid on each side of the crossfader (caps 9 px,
        // letters 17 px apart, A/B centred 8 px above the track and C/D 6 px below); a channel's
        // letter is lit #448bf6 on the side it is assigned to (review 2.V5)
        let (cw, chh) = (17.0, 14.0);
        for (side, want) in [(0usize, XfSide::Left), (1, XfSide::Right)] {
            // letter centres: the left A 111.5 px before the middle, the right A 93.5 after it
            let ax = if side == 0 { cx - 111.5 } else { cx + 93.5 };
            for d in 0..NDECKS.min(4) {
                let c = pos2(ax + (d % 2) as f32 * cw, cy + if d < 2 { -8.0 } else { 6.0 });
                let br = Rect::from_center_size(c, vec2(cw, chh));
                let on = eng.decks[d].xf_side == want;
                let resp = ui.interact(br, ui.scope_id().with(format!("xfa{side}_{d}")), egui::Sense::click());
                let col = if on {
                    lit_fill(DECK_BLUE, resp.hovered())
                } else if resp.hovered() {
                    Color32::WHITE
                } else {
                    grey(0xa0)
                };
                // no channel letters in the mixer (HV-290): a small square, lit on the side the channel is assigned to
                ui.painter().rect_filled(Rect::from_center_size(c, vec2(9.0, 9.0)), CornerRadius::from(2.0), col);
                let tip = format!("Assigns channel {} to the {} side of the crossfader.", deck_name(d), if side == 0 { "left" } else { "right" });
                if resp.tip("Crossfader assign", &tip).clicked() {
                    eng.decks[d].xf_side = if on { XfSide::Thru } else { want };
                    self.save_settings(eng);
                }
            }
        }
        if !active {
            dimmed(ui, false, |ui| self.xfader_row_knobs(ui, eng, r, cy));
            return;
        }
        // auto-fade and step: plain #a0a0a0 chevrons, their tips 190 and 185 (auto-fade) and
        // 150 px (step) from the middle
        // Traktor 4.4.1 (mixer-ticks captures): 9 px tall; the step chevrons are 5 px wide with their tips 148 px from the middle, the auto-fade ones 6 px wide
        let chev = |ui: &mut Ui, tip_x: f32, dir: f32, id: &str| -> egui::Response {
            let depth = 4.0;
            let hr = Rect::from_center_size(pos2(tip_x - dir * 3.0, cy), vec2(14.0, 22.0));
            let resp = ui.interact(hr, ui.scope_id().with(id), egui::Sense::click());
            let col = if resp.hovered() { Color32::WHITE } else { grey(0xa0) };
            // measured on the Traktor capture (rows 454-462): the tip sits at the middle of a pixel row, 4.0 px each way, stroke 1.5
            let cy = cy + 0.5;
            let pts = vec![pos2(tip_x - dir * depth, cy - 4.0), pos2(tip_x, cy), pos2(tip_x - dir * depth, cy + 4.0)];
            ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5, col)));
            resp
        };
        let secs = eng.auto_fade_secs;
        let fl = chev(ui, cx - 190.0, -1.0, "afl");
        let fl2 = chev(ui, cx - 185.0, -1.0, "afl2");
        if fl.union(fl2).on_hover_text(format!("Auto-fade to the left side ({secs:.1} s)")).clicked() {
            eng.start_auto_fade(false);
        }
        if chev(ui, cx - 148.5, -1.0, "xsl").on_hover_text("Move the crossfader a step to the left").clicked() {
            eng.xf_target = None;
            eng.xfader = (eng.xfader - 0.1).max(-1.0);
        }
        if chev(ui, cx + 148.0, 1.0, "xsr").on_hover_text("Move the crossfader a step to the right").clicked() {
            eng.xf_target = None;
            eng.xfader = (eng.xfader + 0.1).min(1.0);
        }
        let fr2 = chev(ui, cx + 183.0, 1.0, "afr2");
        let fr = chev(ui, cx + 188.0, 1.0, "afr");
        if fr.union(fr2).on_hover_text(format!("Auto-fade to the right side ({secs:.1} s)")).clicked() {
            eng.start_auto_fade(true);
        }
        self.xfader_row_knobs(ui, eng, r, cy);
    }

    /// AUX at the left of the crossfader row; the headphone icon, MIX and VOL at the right
    /// (Traktor: knobs 29 px across, centred 1 px above the track; labels 7 px caps in #808080).
    fn xfader_row_knobs(&mut self, ui: &mut Ui, eng: &mut Engine, r: Rect, cy: f32) {
        let ky = cy - 1.0;
        let lfs = XF_LABEL_CAP / 0.693;
        let phones_on = eng.routing != crate::engine::Routing::Off;
        let pc = if phones_on { DECK_BLUE } else { grey(100) };
        // VOL centred at 3782.5 and MIX at 3716 in a 3840 px window
        let vx = r.right() - 57.5;
        knob(ui, pos2(vx, ky), 14.5, "cuevol", &mut eng.cue_vol, 0.6, "", pc, false).value_tip(format!("Headphone volume {:.0} %", eng.cue_vol * 100.0));
        label(ui, pos2(vx + 22.5, ky), Align2::LEFT_CENTER, "VOL", lfs, grey(0x80));
        let mx = r.right() - 124.0;
        knob(ui, pos2(mx, ky), 14.5, "cuemix", &mut eng.cue_mix, 0.5, "", pc, true)
            .value_tip(format!("Headphone mix: cue {:.0} % / main {:.0} %", (1.0 - eng.cue_mix) * 100.0, eng.cue_mix * 100.0));
        label(ui, pos2(mx + 22.0, ky), Align2::LEFT_CENTER, "MIX", lfs, grey(0x80));
        draw_icon(ui, pos2(r.right() - 157.0, ky), 5.0, "phones", if phones_on { grey(0x87) } else { grey(0x5c) });
        // AUX: the Input Aux level in the main mix (manual 1526-1527, 5407-5412), centred at 27.5
        let aux_on = self.aux_connected();
        let ax = r.left() + 27.5;
        let ac = if aux_on { DECK_BLUE } else { grey(100) };
        knob(ui, pos2(ax, ky), 14.5, "auxvol", &mut eng.aux_vol, 0.0, "", ac, false).value_tip(if aux_on {
            format!("AUX {:+.1} dB", knob_db(eng.aux_vol))
        } else {
            "AUX: connect an input in Preferences > Input Routing".to_string()
        });
        label(ui, pos2(ax + 22.5, ky), Align2::LEFT_CENTER, "AUX", lfs, if aux_on { TEXT } else { grey(0x80) });
    }

    pub fn decks_area(&mut self, ui: &mut Ui, eng: &mut Engine) {
        for dr in self.lib.ui.deck_rects.iter_mut() {
            *dr = None;
        }
        self.decks_area_inner(ui, eng);
        self.deck_drag_drop(ui, eng);
        self.deck_warnings(ui);
        if self.dui.save {
            self.dui.save = false;
            self.save_settings(eng);
        }
    }

    /// Duplicate Deck by dragging a deck header onto another deck (manual 6729-6732).
    fn deck_drag_drop(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let Some(from) = self.dui.drag_from else { return };
        let ptr = ui.input(|i| i.pointer.hover_pos());
        if let Some(p) = ptr {
            let t = format!("Deck {}", deck_name(from));
            let pr = Rect::from_min_size(p + vec2(12.0, 8.0), vec2(60.0, 18.0));
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("deckdrag")));
            painter.rect_filled(pr, CornerRadius::from(2.0), SELECT_BLUE);
            painter.text(pr.center(), Align2::CENTER_CENTER, t, font(11.0), Color32::WHITE);
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if let Some(p) = ptr {
                if let Some(to) = (0..NDECKS).find(|&t| t != from && self.lib.ui.deck_rects[t].map(|r| r.contains(p)).unwrap_or(false)) {
                    self.duplicate_deck(from, to, eng);
                }
            }
            self.dui.drag_from = None;
        }
    }

    fn decks_area_inner(&mut self, ui: &mut Ui, eng: &mut Engine) {
        // Traktor draws 2 px black lines between the decks and the mixer, and above and below
        // them, inside the 3 px black frame of its window
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, Color32::BLACK);
        let g = DECKS_GAP;
        let full_r = ui.max_rect().shrink2(vec2(WINDOW_EDGE - g, 0.0));
        let want_eh = self.hybrid_bar_expanded();
        let fx_shown = self.prefs.show_global && !self.mx.browser_max;
        let want_fill_bar = !want_eh && !fx_shown && self.fill_tray_expanded();
        let strip_h = self.hybrid_strip_h();
        let eh_h = if strip_h > 0.0 && full_r.height() >= strip_h + 120.0 { strip_h } else { 0.0 };
        let r = Rect::from_min_size(full_r.min, vec2(full_r.width(), (full_r.height() - eh_h).max(60.0)));
        if eh_h > 0.0 {
            let eh_r = Rect::from_min_size(pos2(full_r.left() + g, r.bottom()), vec2(full_r.width() - 2.0 * g, eh_h - g));
            if want_eh {
                self.eh_hybrid_bar(ui, eh_r, eng, !fx_shown && self.fill_tray_expanded());
            } else if want_fill_bar {
                self.fill_inline_bar(ui, eh_r);
            }
        }
        if !self.layout.has_mixer() || self.mixer_shown(eng).no_channels() {
            // no mixer: the decks side by side across the window, one (Preparation, picture 32)
            // or two (Browser, Essential, picture 27); also a mixer layout whose Mixer Layout has
            // no channel controls left (Preferences > Mixer, e.g. with an external mixer)
            let n = self.shown_decks();
            if n == 4 {
                // four decks: A and B above C and D, the rows sized by the two deck sizes
                let w = (r.width() - 3.0 * g) / 2.0;
                let h = r.height() - 3.0 * g;
                let (h0, h1) = (crate::ui_deck::deck_height(self.size_of(0), !self.wave_stacked(0)), crate::ui_deck::deck_height(self.size_of(2), !self.wave_stacked(2)));
                let ht = (h0 * h / (h0 + h1).max(1.0)).round();
                // HV-156 (layout): an Extra large Loop Deck (A, B) takes the slot below it whole in this layout too: that deck is not drawn
                let xls = [0, 1].map(|d| eng.decks[d].loopdeck && self.mx.lview[d].size == crate::loopdeck::LoopSize::Large);
                for d in 0..4 {
                    let (col, row) = (d % 2, d / 2);
                    if row == 1 && xls[col] {
                        continue;
                    }
                    let top = r.top() + g + if row == 0 { 0.0 } else { ht + g };
                    let dh = if row == 0 && xls[col] { h + g } else if row == 0 { ht } else { h - ht };
                    let dr = Rect::from_min_size(pos2(r.left() + g + col as f32 * (w + g), top), vec2(w, dh));
                    self.deck(ui, dr, d, eng);
                }
                return;
            }
            let w = (r.width() - (n as f32 + 1.0) * g) / n as f32;
            for d in 0..n {
                let dr = Rect::from_min_size(pos2(r.left() + g + d as f32 * (w + g), r.top() + g), vec2(w, r.height() - 2.0 * g));
                self.deck(ui, dr, d, eng);
            }
            return;
        }
        if self.shown_decks() == 1 {
            // one deck: deck A across the window, no mixer channels (as Traktor draws it)
            let dr = Rect::from_min_size(pos2(r.left() + g, r.top() + g), vec2(r.width() - 2.0 * g, r.height() - 2.0 * g));
            self.deck(ui, dr, 0, eng);
            return;
        }
        if !self.four_decks {
            // two decks around the full mixer (reference picture 2)
            let mixer_w = self.mixer2_width(eng);
            let deck_w = (r.width() - mixer_w - 4.0 * g) / 2.0;
            let h = r.height() - 2.0 * g;
            let left = Rect::from_min_size(pos2(r.left() + g, r.top() + g), vec2(deck_w, h));
            let mix = Rect::from_min_size(pos2(left.right() + g, left.top()), vec2(mixer_w, h));
            let right = Rect::from_min_size(pos2(mix.right() + g, left.top()), vec2(deck_w, h));
            self.deck(ui, left, 0, eng);
            self.deck(ui, right, 1, eng);
            if self.mixer_shown(eng).inner_column() {
                self.full_mixer(ui, mix, eng);
            } else {
                // Filter + Key + Gain + Cue + Balance alone: Traktor draws the slim channel pair, 120 px (the Extended layout's mixer)
                let half = (mixer_w - 2.0) / 2.0;
                self.strip(ui, Rect::from_min_size(mix.min, vec2(half, mix.height())), 0, eng);
                self.strip(ui, Rect::from_min_size(pos2(mix.center().x + 1.0, mix.top()), vec2(half, mix.height())), 1, eng);
                ui.painter().rect_filled(Rect::from_min_size(pos2(mix.center().x - 1.0, mix.top()), vec2(2.0, mix.height())), CornerRadius::ZERO, Color32::BLACK);
            }
            return;
        }
        let mixer_w = self.mixer2_width(eng);
        let deck_w = (r.width() - mixer_w - 4.0 * g) / 2.0;
        let h = r.height() - 2.0 * g;
        let left = Rect::from_min_size(pos2(r.left() + g, r.top() + g), vec2(deck_w, h));
        let mix = Rect::from_min_size(pos2(left.right() + g, left.top()), vec2(mixer_w, h));
        let right = Rect::from_min_size(pos2(mix.right() + g, left.top()), vec2(deck_w, h));
        if self.four_decks {
            // deck rows sized by the deck sizes of A & B and C & D
            let (h0, h1) = (crate::ui_deck::deck_height(self.size_of(0), !self.wave_stacked(0)), crate::ui_deck::deck_height(self.size_of(2), !self.wave_stacked(2)));
            let ht = (h0 * (h - g) / (h0 + h1).max(1.0)).round();
            let dtop = |c: Rect| Rect::from_min_size(c.min, vec2(c.width(), ht));
            let dbot = |c: Rect| Rect::from_min_size(pos2(c.left(), c.top() + ht + g), vec2(c.width(), h - ht - g));
            // HV-156 (sizes): an Extra large Loop Deck (A, B) takes its column whole; the deck below it is not drawn
            let xl = |d: usize| eng.decks[d].loopdeck && self.mx.lview[d].size == crate::loopdeck::LoopSize::Large;
            let (xl0, xl1) = (xl(0), xl(1));
            let col = |c: Rect| Rect::from_min_size(c.min, vec2(c.width(), h));
            if xl0 {
                self.deck(ui, col(left), 0, eng);
            } else {
                self.deck(ui, dtop(left), 0, eng);
                self.deck(ui, dbot(left), 2, eng);
            }
            if xl1 {
                self.deck(ui, col(right), 1, eng);
            } else {
                self.deck(ui, dtop(right), 1, eng);
                self.deck(ui, dbot(right), 3, eng);
            }
            let top_mix = dtop(mix);
            let bot_mix = dbot(mix);
            if self.mixer_shown(eng).inner_column() {
                self.full_mixer_pair(ui, top_mix, [0, 1], eng);
                self.full_mixer_pair(ui, bot_mix, [2, 3], eng);
            } else {
                let half = (mixer_w - 2.0) / 2.0;
                for (row_mix, [dl, dr]) in [(top_mix, [0, 1]), (bot_mix, [2, 3])] {
                    self.strip(ui, Rect::from_min_size(row_mix.min, vec2(half, row_mix.height())), dl, eng);
                    self.strip(ui, Rect::from_min_size(pos2(row_mix.center().x + 1.0, row_mix.top()), vec2(half, row_mix.height())), dr, eng);
                    ui.painter().rect_filled(Rect::from_min_size(pos2(row_mix.center().x - 1.0, row_mix.top()), vec2(2.0, row_mix.height())), CornerRadius::ZERO, Color32::BLACK);
                }
            }
        }
    }

    /// True when any E-H hybrid synth, plugin insert, PerfCapture, or macro script state is active.
    pub fn hybrid_state_active(&self) -> bool {
        use crate::v2_engine_bridge::MacroScriptRuntime;
        self.deck_bank_eh
            || self.v2_runtime.eh_slots.iter().any(|s| s.active)
            || self.v2_runtime.plugins.chain_enabled
            || self.v2_runtime.perf.recording
            || !self.v2_runtime.scripts.loaded_scripts().is_empty()
    }

    /// True when Drum Fill or Buildup is currently active.
    pub fn fill_state_active(&self) -> bool {
        self.drum_fill_on
            || self
                .v2_runtime
                .shared
                .buildup_active
                .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the E-H / Inserts / PerfCap / Macro bar is currently expanded.
    pub fn hybrid_bar_expanded(&self) -> bool {
        !self.hybrid_collapsed && (self.hybrid_bar_open || self.hybrid_state_active())
    }

    /// Whether the Drum Fill / Buildup controls are currently expanded.
    pub fn fill_tray_expanded(&self) -> bool {
        !self.fill_collapsed && (self.fill_tray_open || self.fill_state_active())
    }

    /// Single-click toggle for the E-H hybrid bar.
    pub fn toggle_hybrid_bar(&mut self) {
        if self.hybrid_bar_expanded() {
            self.hybrid_bar_open = false;
            self.hybrid_collapsed = true;
            if !self.v2_runtime.eh_slots.iter().any(|s| s.active) {
                self.deck_bank_eh = false;
            }
        } else {
            self.hybrid_collapsed = false;
            self.hybrid_bar_open = true;
            self.deck_bank_eh = true;
        }
    }

    /// Single-click toggle for the Drum Fill / Buildup tray.
    pub fn toggle_fill_tray(&mut self) {
        if self.fill_tray_expanded() {
            self.fill_tray_open = false;
            self.fill_collapsed = true;
        } else {
            self.fill_collapsed = false;
            self.fill_tray_open = true;
        }
    }

    /// Extra vertical height reserved at the bottom of `decks_area` when a collapsible hybrid strip is expanded.
    pub fn hybrid_strip_h(&self) -> f32 {
        let fx_shown = self.prefs.show_global && !self.mx.browser_max;
        if self.hybrid_bar_expanded() {
            68.0
        } else if !fx_shown && self.fill_tray_expanded() {
            30.0
        } else {
            0.0
        }
    }

    fn fill_density_slider(&mut self, ui: &mut Ui, dens_r: Rect) {
        let dresp = ui.interact(dens_r, ui.scope_id().with("hud_fill_dens"), egui::Sense::click_and_drag());
        if dresp.clicked() || dresp.dragged() {
            if let Some(pp) = dresp.interact_pointer_pos() {
                self.drum_fill_density = ((pp.x - dens_r.left()) / dens_r.width().max(1.0)).clamp(0.0, 1.0);
            }
        }
        ui.painter().rect_filled(dens_r, CornerRadius::from(1.0), grey(34));
        let fill_px = dens_r.width() * self.drum_fill_density.clamp(0.0, 1.0);
        ui.painter().rect_filled(
            Rect::from_min_size(dens_r.min, vec2(fill_px, dens_r.height())),
            CornerRadius::from(1.0),
            if self.drum_fill_on { FX_ORANGE } else { grey(90) },
        );
        label(
            ui,
            dens_r.center(),
            Align2::CENTER_CENTER,
            format!("DENS {:.0}%", self.drum_fill_density * 100.0),
            8.5,
            Color32::WHITE,
        );
        dresp.on_hover_text("Drum Fill density (click or drag)");
    }

    fn fill_stack_controls(&mut self, ui: &mut Ui, box_r: Rect, show_header: bool) {
        let bw = box_r.width();
        let bx = box_r.left();
        let mut y = box_r.top();
        if show_header {
            let hdr_r = Rect::from_min_size(pos2(bx, y), vec2(bw, 15.0));
            if hybrid_pill(ui, hdr_r, "hud_drum_fill_collapse", "FILL \u{25be}", true, self.fill_state_active(), FX_ORANGE)
                .on_hover_text("Collapse Drum Fill & Buildup controls")
                .clicked()
            {
                self.toggle_fill_tray();
            }
            y += 17.0;
        }
        let fill_h = if show_header { 20.0 } else { 19.0 };
        let fill_w = ((bw - 2.0) * 0.56).floor();
        let bld_w = bw - fill_w - 2.0;
        let fill_r = Rect::from_min_size(pos2(bx, y), vec2(fill_w, fill_h));
        if flat(ui, fill_r, "hud_drum_fill", "FILL", self.drum_fill_on, FX_ORANGE)
            .on_hover_text("Beat-locked Drum Fill trigger")
            .clicked()
        {
            self.drum_fill_on = !self.drum_fill_on;
        }
        let bld_active = self.v2_runtime.shared.buildup_active.load(std::sync::atomic::Ordering::Relaxed);
        let bld_r = Rect::from_min_size(pos2(fill_r.right() + 2.0, y), vec2(bld_w, fill_h));
        if flat(ui, bld_r, "hud_drum_bld", "BLD", bld_active, KILL_RED)
            .on_hover_text("Arm / cancel phrase-locked Drum Fill buildup sweep + drop crash")
            .clicked()
        {
            self.v2_runtime.shared.trigger_drum_fill_buildup();
        }
        let y_div = y + fill_h + 2.0;
        let divs = ["1/4", "1/8", "1/16", "1/32"];
        let div_r = Rect::from_min_size(pos2(bx, y_div), vec2(bw, 16.0));
        if flat(
            ui,
            div_r,
            "hud_fill_div",
            divs[(self.drum_fill_div as usize).min(3)],
            self.drum_fill_on,
            Color32::from_rgb(0xB4, 0x64, 0x00),
        )
        .on_hover_text("Drum Fill roll division (click to cycle 1/4 .. 1/32)")
        .clicked()
        {
            self.drum_fill_div = (self.drum_fill_div + 1) % 4;
        }
        let dens_r = Rect::from_min_size(pos2(bx, y_div + 18.0), vec2(bw, 14.0));
        self.fill_density_slider(ui, dens_r);
    }

    fn fill_inline_bar(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, CornerRadius::from(2.0), grey(22));
        ui.painter().rect_stroke(r, CornerRadius::from(2.0), Stroke::new(1.0, grey(52)), egui::StrokeKind::Inside);
        let cy = r.center().y;
        let pill_r = Rect::from_min_size(pos2(r.left() + 6.0, cy - 9.5), vec2(58.0, 19.0));
        if hybrid_pill(ui, pill_r, "inline_fill_collapse", "FILL \u{25be}", true, self.fill_state_active(), FX_ORANGE)
            .on_hover_text("Collapse Drum Fill & Buildup bar")
            .clicked()
        {
            self.toggle_fill_tray();
        }
        let fill_r = Rect::from_min_size(pos2(pill_r.right() + 6.0, cy - 9.5), vec2(48.0, 19.0));
        if flat(ui, fill_r, "hud_drum_fill", "FILL", self.drum_fill_on, FX_ORANGE)
            .on_hover_text("Beat-locked Drum Fill trigger")
            .clicked()
        {
            self.drum_fill_on = !self.drum_fill_on;
        }
        let bld_active = self.v2_runtime.shared.buildup_active.load(std::sync::atomic::Ordering::Relaxed);
        let bld_r = Rect::from_min_size(pos2(fill_r.right() + 4.0, cy - 9.5), vec2(44.0, 19.0));
        if flat(ui, bld_r, "hud_drum_bld", "BLD", bld_active, KILL_RED)
            .on_hover_text("Arm / cancel phrase-locked Drum Fill buildup sweep + drop crash")
            .clicked()
        {
            self.v2_runtime.shared.trigger_drum_fill_buildup();
        }
        let divs = ["1/4", "1/8", "1/16", "1/32"];
        let div_r = Rect::from_min_size(pos2(bld_r.right() + 6.0, cy - 9.5), vec2(48.0, 19.0));
        if flat(
            ui,
            div_r,
            "hud_fill_div",
            divs[(self.drum_fill_div as usize).min(3)],
            self.drum_fill_on,
            Color32::from_rgb(0xB4, 0x64, 0x00),
        )
        .on_hover_text("Drum Fill roll division (click to cycle 1/4 .. 1/32)")
        .clicked()
        {
            self.drum_fill_div = (self.drum_fill_div + 1) % 4;
        }
        let dens_w = (r.right() - 8.0 - (div_r.right() + 8.0)).clamp(70.0, 160.0);
        let dens_r = Rect::from_min_size(pos2(div_r.right() + 8.0, cy - 8.0), vec2(dens_w, 16.0));
        self.fill_density_slider(ui, dens_r);
    }

    /// DECKS v2.1.0 8-Deck Hybrid Bank (E-H Synth / StemRemix / LiveInput) + Plugin Inserts + PerfCapture + Macro Script bar.
    fn eh_hybrid_bar(&mut self, ui: &mut Ui, r: Rect, eng: &mut Engine, inline_fill: bool) {
        use crate::v2_engine_bridge::{EH_DECKS, MacroScriptRuntime, SynthOscMode, deck_kind_label, next_deck_kind};

        ui.painter().rect_filled(r, CornerRadius::from(2.0), grey(22));
        ui.painter().rect_stroke(r, CornerRadius::from(2.0), Stroke::new(1.0, grey(52)), egui::StrokeKind::Inside);

        let side_w = 312.0_f32.min((r.width() * 0.34).floor());
        let fill_col_w = if inline_fill { 96.0 } else { 0.0 };
        let fill_gap = if inline_fill { 4.0 } else { 0.0 };
        let slots_w = (r.width() - side_w - fill_col_w - fill_gap - 8.0).max(200.0);
        let card_w = ((slots_w - 15.0) / EH_DECKS as f32).floor();
        let names = ["DECK E", "DECK F", "DECK G", "DECK H"];

        for idx in 0..EH_DECKS {
            let cr = Rect::from_min_size(
                pos2(r.left() + 4.0 + idx as f32 * (card_w + 4.0), r.top() + 3.0),
                vec2(card_w, r.height() - 6.0),
            );
            let slot = &mut self.v2_runtime.eh_slots[idx];
            ui.painter().rect_filled(cr, CornerRadius::from(2.0), grey(30));
            ui.painter().rect_stroke(
                cr,
                CornerRadius::from(2.0),
                Stroke::new(1.0, if slot.active { DECK_BLUE } else { grey(58) }),
                egui::StrokeKind::Inside,
            );
            label(ui, pos2(cr.left() + 6.0, cr.top() + 10.0), Align2::LEFT_CENTER, names[idx], 9.5, Color32::WHITE);
            let kind_r = Rect::from_min_size(pos2(cr.left() + 52.0, cr.top() + 3.0), vec2(52.0, 15.0));
            if flat(ui, kind_r, &format!("eh_kind_{idx}"), deck_kind_label(slot.kind), slot.active, Color32::from_rgb(0x00, 0x54, 0xD8)).clicked() {
                slot.kind = next_deck_kind(slot.kind);
            }
            let play_r = Rect::from_min_size(pos2(cr.right() - 48.0, cr.top() + 3.0), vec2(44.0, 15.0));
            if flat(ui, play_r, &format!("eh_play_{idx}"), if slot.active { "LIVE" } else { "MUTE" }, slot.active, FX_ORANGE).clicked() {
                slot.active = !slot.active;
            }
            let osc_r = Rect::from_min_size(pos2(cr.left() + 6.0, cr.top() + 23.0), vec2(48.0, 16.0));
            if flat(ui, osc_r, &format!("eh_osc_{idx}"), slot.osc_mode.label(), slot.active, grey(85)).clicked() {
                slot.osc_mode = SynthOscMode::from_u8(slot.osc_mode as u8 + 1);
            }
            let freq_r = Rect::from_min_size(pos2(osc_r.right() + 6.0, cr.top() + 23.0), vec2((cr.width() - 66.0).max(40.0), 16.0));
            ui.painter().rect_filled(freq_r, CornerRadius::from(1.0), grey(18));
            let frac = ((slot.freq_hz - 40.0) / 400.0).clamp(0.0, 1.0);
            ui.painter().rect_filled(
                Rect::from_min_size(freq_r.min, vec2(freq_r.width() * frac, freq_r.height())),
                CornerRadius::from(1.0),
                if slot.active { DECK_BLUE } else { grey(70) },
            );
            let fresp = ui.interact(freq_r, ui.scope_id().with(("eh_freq", idx)), egui::Sense::click_and_drag());
            if fresp.clicked() || fresp.dragged() {
                if let Some(pp) = fresp.interact_pointer_pos() {
                    let t = ((pp.x - freq_r.left()) / freq_r.width().max(1.0)).clamp(0.0, 1.0);
                    slot.freq_hz = 40.0 + t * 400.0;
                }
            }
            label(
                ui,
                pos2(cr.left() + 6.0, cr.bottom() - 8.0),
                Align2::LEFT_CENTER,
                format!("{:.0} Hz  G {:.0}%", slot.freq_hz, slot.gain * 100.0),
                8.5,
                grey(190),
            );
        }

        if inline_fill {
            let fr = Rect::from_min_size(
                pos2(r.right() - side_w - fill_col_w - 6.0, r.top() + 3.0),
                vec2(fill_col_w, r.height() - 6.0),
            );
            self.fill_stack_controls(ui, fr, false);
        }

        // Right control strip: Plugin Inserts, PerfCapture, Macro Scripts, collapse pill, Door TCP status.
        let sr = Rect::from_min_size(pos2(r.right() - side_w - 2.0, r.top() + 3.0), vec2(side_w, r.height() - 6.0));
        ui.painter().rect_filled(sr, CornerRadius::from(2.0), grey(26));
        let hide_w = 42.0;
        let plug_r = Rect::from_min_size(pos2(sr.left() + 4.0, sr.top() + 4.0), vec2(44.0, 18.0));
        let plug_resp = flat(ui, plug_r, "v2_plugin_chain", "INS", self.v2_runtime.plugins.chain_enabled, DECK_BLUE)
            .on_hover_text("Toggle master/deck VST3 & CLAP insert chain (right-click opens Rack)");
        if plug_resp.clicked() {
            self.v2_runtime.plugins.chain_enabled = !self.v2_runtime.plugins.chain_enabled;
        }
        if plug_resp.secondary_clicked() {
            self.plugin_rack_open = !self.plugin_rack_open;
        }
        let rack_r = Rect::from_min_size(pos2(plug_r.right() + 2.0, sr.top() + 4.0), vec2(34.0, 18.0));
        if flat(ui, rack_r, "v2_plugin_rack", "RACK", self.plugin_rack_open, DECK_BLUE)
            .on_hover_text("Open VST3 / CLAP Plugin Insert Rack & native HWND editors")
            .clicked()
        {
            self.plugin_rack_open = !self.plugin_rack_open;
        }
        let perf_r = Rect::from_min_size(pos2(rack_r.right() + 4.0, sr.top() + 4.0), vec2(66.0, 18.0));
        if flat(ui, perf_r, "v2_perf_rec", if self.v2_runtime.perf.recording { "REC MIX" } else { "PERF CAP" }, self.v2_runtime.perf.recording, KILL_RED).clicked() {
            if self.v2_runtime.perf.recording {
                self.v2_runtime.perf.stop_recording();
                self.message = format!("Captured {} performance events.", self.v2_runtime.perf.script.events.len());
            } else {
                let (active_decks, playing, faders) = self.perf_snapshot_arrays(eng);
                self.v2_runtime.perf.start_recording(eng.out_sr as u32, active_decks, playing, faders, eng.master_vol);
            }
        }
        let save_r = Rect::from_min_size(pos2(perf_r.right() + 2.0, sr.top() + 4.0), vec2(74.0, 18.0));
        let has_perf = !self.v2_runtime.perf.script.events.is_empty();
        if flat(ui, save_r, "v2_perf_save", "SAVE PERF", has_perf, DECK_BLUE)
            .on_hover_text("Save captured PerfCapture session as JSON")
            .clicked()
        {
            if has_perf {
                self.want_perf_save = true;
            } else {
                self.message = "No PerfCapture events recorded yet.".to_string();
            }
        }
        let mac_w = (sr.right() - save_r.right() - hide_w - 12.0).max(40.0);
        let mac_r = Rect::from_min_size(pos2(save_r.right() + 4.0, sr.top() + 4.0), vec2(mac_w, 18.0));
        let sc_cnt = self.v2_runtime.scripts.loaded_scripts().len();
        if flat(ui, mac_r, "v2_macro_reload", &format!("MACRO ({sc_cnt})"), sc_cnt > 0, FX_PATTERN_GREEN).clicked() {
            let dir = crate::library::data_dir().join("scripts");
            let n = self.v2_runtime.scripts.reload_dir(&dir).unwrap_or(0);
            for cmd in self.v2_runtime.scripts.dispatch_trigger("eh_macro", 1.0) {
                self.apply_script_command(cmd, eng);
            }
            self.message = format!("Loaded {n} macro script(s) from scripts/.");
        }
        let hide_r = Rect::from_min_size(pos2(sr.right() - hide_w - 4.0, sr.top() + 4.0), vec2(hide_w, 18.0));
        if hybrid_pill(ui, hide_r, "v2_hybrid_hide", "E-H \u{25be}", true, self.hybrid_state_active(), DECK_BLUE)
            .on_hover_text("Collapse E-H hybrid bar")
            .clicked()
        {
            self.toggle_hybrid_bar();
        }
        let svc_txt = match self.v2_runtime.service.tcp_addr() {
            Some(a) => format!("DOOR TCP {a}"),
            None => match self.v2_runtime.attach_client.as_ref() {
                Some(c) if c.is_connected() => format!("ATTACH {} (LIVE)", c.addr()),
                Some(c) => format!("ATTACH {} (WAIT)", c.addr()),
                None => format!("DOOR LOCAL | {} SLOTS", self.v2_runtime.plugins.summaries().len()),
            },
        };
        label(ui, pos2(sr.left() + 6.0, sr.top() + 33.0), Align2::LEFT_CENTER, svc_txt, 8.5, grey(185));
        let peak = f32::from_bits(self.v2_runtime.shared.hybrid_peak_bits.load(std::sync::atomic::Ordering::Relaxed));
        let rolls = self.v2_runtime.shared.roll_hits_triggered.load(std::sync::atomic::Ordering::Relaxed);
        label(
            ui,
            pos2(sr.left() + 6.0, sr.bottom() - 9.0),
            Align2::LEFT_CENTER,
            format!("E-H PK {:.2}  ROLLS {}  EV {}", peak, rolls, self.v2_runtime.perf.script.events.len()),
            8.5,
            grey(165),
        );
    }

    /// Floating VST3 / CLAP plugin insert rack window for scanning bundles, attaching to Master/Decks,
    /// bypassing, and opening/closing native Win64 HWND editor windows.
    pub(crate) fn plugin_rack_window(&mut self, ctx: &egui::Context) {
        if !self.plugin_rack_open {
            return;
        }
        use crate::v2_engine_bridge::PluginTarget;
        let mut open = self.plugin_rack_open;
        egui::Window::new("VST3 / CLAP Plugin Insert Rack")
            .open(&mut open)
            .resizable(true)
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let targets = [
                        PluginTarget::Master,
                        PluginTarget::Deck(0),
                        PluginTarget::Deck(1),
                        PluginTarget::Deck(2),
                        PluginTarget::Deck(3),
                    ];
                    for t in targets {
                        let sel = self.v2_runtime.plugins.selected_target == t;
                        if ui.selectable_label(sel, t.label()).clicked() {
                            self.v2_runtime.plugins.selected_target = t;
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut self.v2_runtime.plugins.chain_enabled, "Chain On");
                    if ui.button("Scan VST3/CLAP").clicked() {
                        let n = self.v2_runtime.plugins.scan_directories();
                        self.message = format!("Discovered {n} VST3/CLAP bundle(s).");
                    }
                });
                if let Some(err) = &self.v2_runtime.plugins.last_error {
                    ui.colored_label(Color32::from_rgb(230, 90, 80), err);
                }
                ui.separator();
                let target = self.v2_runtime.plugins.selected_target;
                let slots = self.v2_runtime.plugins.target_summaries(target);
                ui.label(format!("{} Insert Slots ({}):", target.label(), slots.len()));
                for s in slots {
                    ui.horizontal(|ui| {
                        let mut active = !s.bypassed;
                        if ui.checkbox(&mut active, "").changed() {
                            self.v2_runtime.plugins.set_target_slot_bypass(target, s.slot_idx, !active);
                        }
                        ui.label(format!("#{} {} [{:?}]", s.slot_idx + 1, s.name, s.format));
                        if s.bundle_path.is_some() {
                            let ed_lbl = if s.editor_open { "Close UI" } else { "Open UI" };
                            if ui.button(ed_lbl).clicked() {
                                if s.editor_open {
                                    self.v2_runtime.plugins.close_editor(target, s.slot_idx);
                                } else if let Err(e) = self.v2_runtime.plugins.open_editor_for_slot(target, s.slot_idx, None, true) {
                                    self.v2_runtime.plugins.last_error = Some(format!("Native editor unavailable: {e:?}"));
                                }
                            }
                            if ui.button("Detach").clicked() {
                                self.v2_runtime.plugins.detach_slot(target, s.slot_idx);
                            }
                        }
                    });
                }
                ui.separator();
                let disc_len = self.v2_runtime.plugins.discovered.len();
                ui.label(format!("Discovered Bundles ({disc_len}):"));
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    let mut attach_idx = None;
                    for (i, b) in self.v2_runtime.plugins.discovered.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button("Attach").clicked() {
                                attach_idx = Some(i);
                            }
                            ui.label(format!("{} ({:?})", b.name, b.format));
                        });
                    }
                    if let Some(i) = attach_idx {
                        match self.v2_runtime.plugins.attach_discovered_to_slot(target, i) {
                            Ok(sum) => self.message = format!("Attached {} to {}.", sum.name, target.label()),
                            Err(e) => self.message = format!("Plugin attach failed: {e:?}"),
                        }
                    }
                });
            });
        self.plugin_rack_open = open;
    }

    /// Deck Header Warnings (Preferences > Global Settings): shown in the deck's header for a
    /// few seconds, besides the status bar.
    fn deck_warnings(&self, ui: &Ui) {
        if !self.prefs.header_warnings {
            return;
        }
        for d in 0..NDECKS {
            let (Some((text, _)), Some(r)) = (&self.mx.deck_warn[d], self.lib.ui.deck_rects[d]) else { continue };
            let wr = Rect::from_min_size(r.min + vec2(6.0, 4.0), vec2((r.width() - 60.0).max(80.0), 18.0));
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with(("dwarn", d))));
            p.rect_filled(wr, CornerRadius::from(2.0), Color32::from_rgb(150, 30, 20));
            p.with_clip_rect(wr).text(pos2(wr.left() + 6.0, wr.center().y), Align2::LEFT_CENTER, text, font(11.0), Color32::WHITE);
        }
    }

    /// EQ bands of a channel, top to bottom: (name, knob, kill). Xone has a fourth (MID LO).
    fn eq_bands(four: bool) -> Vec<(&'static str, usize)> {
        // index 0-2 = deck.eq / deck.kill, 3 = the mid-low band
        if four { vec![("HI", 0), ("MID", 1), ("M.LO", 3), ("LOW", 2)] } else { vec![("HI", 0), ("MID", 1), ("LO", 2)] }
    }

    /// One EQ knob with its kill LED (manual 1564-1566).
    #[allow(clippy::too_many_arguments)]
    fn eq_knob(&mut self, ui: &mut Ui, d: usize, band: (&str, usize), c: egui::Pos2, kr: f32, kill_c: egui::Pos2, eng: &mut Engine) {
        let et = eng.eq_type;
        let deck = &mut eng.decks[d];
        let (name, b) = band;
        let (v, k) = if b == 3 { (&mut deck.eq_midlow, &mut deck.kill_midlow) } else { (&mut deck.eq[b], &mut deck.kill[b]) };
        let col = if *k { KILL_RED } else { KNOB_ARC };
        let text = if *k { "killed".to_string() } else { format!("{:+.1} dB", eq_db(et, *v)) };
        knob(ui, c, kr, &format!("eq{d}_{b}"), v, 0.5, name, col, true).knob_tip(&format!("{name} knob"), "Adjusts this frequency band. Double-click to reset.", text);
        if led(ui, kill_c, &format!("kill{d}_{b}"), *k, KILL_RED).tip(&format!("{name} kill"), "Takes the band out completely.").clicked() {
            *k = !*k;
        }
    }

    /// The Key knob of a channel with its key lock LED (manual 1573-1574, 2390-2406; review 2.V3).
    fn key_controls(&mut self, ui: &mut Ui, d: usize, c: egui::Pos2, kr: f32, eng: &mut Engine) {
        let deck = &mut eng.decks[d];
        let on = deck.keylock;
        if led(ui, led_at(c, kr), &format!("mkl{d}"), on, DECK_BLUE)
            .tip("Key lock", "Locks the key heard now, also after a tempo change; the Key knob then fine-tunes it.")
            .clicked()
        {
            deck.keylock_preserve();
        }
        let mut v = key_knob(deck.key_total());
        let before = v;
        let kc = if on { DECK_BLUE } else { KNOB_ARC };
        knob(ui, c, kr, &format!("mkey{d}"), &mut v, 0.5, "KEY", kc, true).knob_tip(
            "Key knob",
            "Shifts the key of the track in semitones. Double-click to reset.",
            format!("{:+.2} st", knob_key(v)),
        );
        if v != before {
            // turning the Key knob locks the key first (estimated, as the semitone buttons)
            if !deck.keylock {
                deck.keylock = true;
            }
            deck.set_key_total(knob_key(v));
        }
    }

    /// GAIN knob with the auto-gain LED (manual 1558-1561): a click on the LED hides the knob
    /// and the channel keeps its auto-gain. Without `knob_on` (External mixing without
    /// Enable EQ + GAIN) only the auto-gain value is drawn: the knob would do nothing.
    #[allow(clippy::too_many_arguments)]
    fn gain_controls(&mut self, ui: &mut Ui, d: usize, c: egui::Pos2, kr: f32, led_c: egui::Pos2, knob_on: bool, eng: &mut Engine) {
        let deck = &mut eng.decks[d];
        if !knob_on {
            let ag = deck.auto_gain_db.map(|g| format!("{g:+.1}")).unwrap_or_else(|| "AUTO".into());
            label(ui, c, Align2::CENTER_CENTER, ag, 9.0, TEXT_DIM);
            return;
        }
        let auto = deck.auto_gain_db.is_some();
        if led(ui, led_c, &format!("gview{d}"), auto, DECK_BLUE)
            .tip("Auto gain", "Lit while the channel's auto-gain is on. A click shows or hides the GAIN knob; hidden, the channel keeps its auto-gain.")
            .clicked()
        {
            deck.gain_view = !deck.gain_view;
            if !deck.gain_view {
                deck.gain = crate::mixer::gain_knob_for_db(deck.auto_gain_db.unwrap_or(0.0));
            }
        }
        if deck.gain_view {
            knob(ui, c, kr, &format!("gain{d}"), &mut deck.gain, 0.5, "GAIN", KNOB_ARC, true).knob_tip(
                "Gain knob",
                "Adjusts the channel's input level. Double-click to reset.",
                format!("{:+.1} dB", knob_db(deck.gain)),
            );
        } else {
            let ag = deck.auto_gain_db.map(|g| format!("{g:+.1}")).unwrap_or_else(|| "AUTO".into());
            label(ui, c, Align2::CENTER_CENTER, ag, 9.0, TEXT_DIM);
        }
    }

    /// What the mixer draws now: layout, mixing mode and Preferences > Mixer (see MixerShown).
    pub fn mixer_shown(&self, eng: &Engine) -> MixerShown {
        MixerShown::new(self.layout, eng.mixing, &eng.ext, &self.prefs)
    }

    /// Width of the two-deck mixer: the compact one (Extended, or External without EQ) has the
    /// outer columns only.
    pub fn mixer2_width(&self, eng: &Engine) -> f32 {
        mixer2_w(&self.mixer_shown(eng))
    }

    /// The full two-channel mixer between decks A and B (reference picture 2): for each channel
    /// an outer column (gain, Mixer FX, FX assign, Key knob, PAN, headphone cue) and an inner
    /// column (EQ, volume fader with ticks); a dotted level meter runs between the columns. The
    /// crossfader assign is in the crossfader row. The Extended layout, External mixing and Mixer
    /// Layout in Preferences > Mixer leave out the controls that are not wanted or would do
    /// nothing (MixerShown); without EQ and fader the inner column goes.
    fn full_mixer(&mut self, ui: &mut Ui, m: Rect, eng: &mut Engine) {
        self.full_mixer_pair(ui, m, [0, 1], eng);
    }

    fn full_mixer_pair(&mut self, ui: &mut Ui, m: Rect, decks: [usize; 2], eng: &mut Engine) {
        let prev_clip = ui.clip_rect();
        ui.set_clip_rect(m.intersect(prev_clip));
        ui.painter().rect_filled(m, CornerRadius::ZERO, grey(24));
        // the two channels are parted by a 2 px black line, as the decks are
        let mid = m.center().x.round();
        ui.painter().rect_filled(Rect::from_min_max(pos2(mid - 1.0, m.top()), pos2(mid + 1.0, m.bottom())), CornerRadius::ZERO, Color32::BLACK);
        let sh = self.mixer_shown(eng);
        let inner = sh.inner_column();
        // Traktor 4.4.1: with only EQ + Fader ticked the 122 px mixer is the middle of the full one (same absolute columns)
        let outer_on = sh.outer_col();
        let m = if outer_on { m } else { Rect::from_center_size(m.center(), vec2(MIXER2_W, m.height())) };
        let col_w = m.width() / 4.0;
        let h = m.height();
        let nunits = eng.fx.count();
        let four = eng.eq_type.four_band();
        let fx_cols: Vec<Color32> = (0..nunits).map(|u| fx_mode_color(eng.fx.units[u].mode)).collect();
        for (side, &d) in decks.iter().enumerate() {
            let (outer_x, inner_x) = if side == 0 { (m.left(), m.left() + col_w) } else { (m.right() - col_w, m.right() - 2.0 * col_w) };
            let mut ocx = outer_x + col_w * 0.5;
            let mut icx = inner_x + col_w * 0.5;
            // outer column: rows top to bottom, knobs as big as the height allows (35 px at most)
            let mut rows: Vec<MixRow> = Vec::new();
            if sh.gain_knob {
                rows.push(MixRow::Gain);
            }
            if outer_on {
                if sh.filter {
                    rows.push(MixRow::Fltr);
                }
                rows.push(MixRow::Fx);
                if sh.key {
                    rows.push(MixRow::Key);
                }
            }
            let fixed = MixRow::Fx.height(0.0) + if sh.cue { MixRow::Cue.height(0.0) } else { 0.0 };
            let kr_for = |nk: usize| -> f32 {
                let n = nk.max(1) as f32;
                (((h - 8.0 - fixed - 13.0 * n - 2.0 * (n + 2.0)) / (2.0 * n)).clamp(6.0, 17.0)).min(col_w * 0.5 - 12.0)
            };
            let nk = rows.iter().filter(|r| !matches!(r, MixRow::Fx)).count();
            // PAN: only with the Advanced deck size open (manual 1579-1580), and when it fits
            // HV-064: Traktor's Parallel mixer is 233 px tall and shows neither PAN nor the headphone
            // cue; its rows are the Mixer layout's at the same places
            let parallel_short = self.layout == crate::app::Layout::Parallel && h < 274.0 && h >= 200.0;
            let in_parallel = self.layout == crate::app::Layout::Parallel;
            // HV-290: Traktor's standard channel (below) keeps its rows and gets PAN under the headphone button when the mixer is tall enough
            // the Traktor column positions hold for every tick combination (mixer_tk_cols)
            let tk_pos = mixer_tk_cols(four, nunits, h, parallel_short);
            let std_pan = outer_on && !parallel_short && (!in_parallel || h >= TK_PAN_Y + TK_KR + 12.0) && sh.pan(if self.four_decks { self.size_of(d) == DeckSize::Advanced } else { true }) && sh.cue && h >= 320.0 && tk_pos;
            if sh.cue && !parallel_short && outer_on {
                rows.push(MixRow::Cue);
            }
            if !std_pan && !parallel_short && !tk_pos && outer_on && sh.pan(self.size_of(d) == DeckSize::Advanced) && (!in_parallel || h >= 328.0) && kr_for(nk + 1) >= 9.0 {
                let mut test_rows = rows.clone();
                test_rows.push(MixRow::Pan);
                let test_kr = kr_for(test_rows.iter().filter(|r| !matches!(r, MixRow::Fx | MixRow::Cue)).count());
                let test_used: f32 = test_rows.iter().map(|r| r.height(test_kr)).sum();
                if test_used <= h - 10.0 {
                    rows.push(MixRow::Pan);
                }
            }
            // Traktor's own rows for the standard channel (Mixer layout, a Full deck or taller)
            let tk = tk_pos;
            if tk {
                // Traktor's two channels are not mirror images (Mixer capture): B's columns sit 1 px
                // and 5 px nearer the right edge than A's are to the left edge
                ocx = if side == 0 { m.left() + TK_OUTER_X } else { m.right() - TK_OUTER_X - 1.0 };
                icx = if side == 0 { m.left() + TK_INNER_X } else { m.right() - TK_INNER_X - 5.0 };
            }
            let kr = if tk { TK_KR } else { kr_for(rows.iter().filter(|r| !matches!(r, MixRow::Fx | MixRow::Cue)).count()) };
            let used: f32 = rows.iter().map(|r| r.height(kr)).sum();
            let gap = ((h - 8.0 - used) / (rows.len() as f32 + 1.0)).clamp(0.0, 12.0);
            let mut y = m.top() + 4.0 + gap;
            for row in rows.iter().copied() {
                if tk {
                    // y so that the knob centres (y + kr + 1) and the boxes land on Traktor's rows
                    y = m.top()
                        + match row {
                            MixRow::Gain => TK_GAIN_Y - kr - 1.0,
                            MixRow::Fltr => TK_FLTR_Y - kr - 1.0,
                            MixRow::Fx => TK_FX_Y,
                            MixRow::Key => TK_KEY_Y - kr - 1.0,
                            _ => TK_CUE_Y - 10.0,
                        };
                }
                let c = pos2(ocx, y + kr + 1.0);
                match row {
                    MixRow::Gain => dimmed(ui, sh.gain_on, |ui| self.gain_controls(ui, d, c, kr, led_at(c, kr), sh.gain_knob, eng)),
                    MixRow::Fltr => {
                        // Mixer FX: knob, LED, and the label with the drop-down under the knob
                        // Traktor: a 40x11 box from 22.5 px left of the centre, under the knob
                        let lab_r = if tk {
                            Rect::from_min_size(pos2(ocx - 22.5, c.y + kr), vec2(40.0, 11.0))
                        } else {
                            Rect::from_center_size(pos2(ocx, c.y + kr + 7.0), vec2(col_w - 6.0, 11.0))
                        };
                        dimmed(ui, sh.filter_on, |ui| self.mixer_fx(ui, d, c, kr, led_at(c, kr), lab_r, eng));
                    }
                    MixRow::Fx => {
                        // FX Unit assign buttons: 2, or 4 with 4 FX Units (manual 4892)
                        let deck = &mut eng.decks[d];
                        // Traktor: two 21x18 #323232 boxes 2 px apart, from 22.5 px left of the centre
                        let (bw, bh, bg) = if tk { (21.0, 18.0, 2.0) } else { (((col_w - 6.0) / nunits as f32 - 1.0).min(22.0), 16.0, 1.0) };
                        let x0 = if tk { ocx - 22.5 } else { ocx - ((bw + 1.0) * nunits as f32 - 1.0) * 0.5 };
                        for u in 0..nunits {
                            let br = Rect::from_min_size(pos2(x0 + u as f32 * (bw + bg), y), vec2(bw, bh));
                            let fxb = if tk {
                                lit_box_ex(ui, br, &format!("fxa{d}_{u}"), &format!("{}", u + 1), deck.fx[u], fx_cols[u], 10.4 / 0.693, grey(0x32), grey(0xa0), -2.0)
                            } else {
                                lit_box(ui, br, &format!("fxa{d}_{u}"), &format!("{}", u + 1), deck.fx[u], fx_cols[u], 11.0)
                            };
                            if fxb
                                .tip(&format!("FX unit {}", u + 1), "Sends this channel through the FX unit.")
                                .clicked()
                            {
                                deck.fx[u] = !deck.fx[u];
                            }
                        }
                        if tk {
                            label(ui, pos2(ocx, m.top() + TK_FX_LABEL_Y), Align2::CENTER_CENTER, "FX", 9.0 / 0.693, DECK_TEXT);
                        } else {
                            label(ui, pos2(ocx, y + 22.0), Align2::CENTER_CENTER, "FX", 9.0, DECK_TEXT);
                        }
                    }
                    MixRow::Key => self.key_controls(ui, d, c, kr, eng),
                    MixRow::Pan => dimmed(ui, sh.pan_on, |ui| {
                        let deck = &mut eng.decks[d];
                        knob(ui, c, kr, &format!("pan{d}"), &mut deck.pan, 0.5, "PAN", KNOB_ARC, true).knob_tip(
                            "Balance knob",
                            "Moves the channel between the left and the right output. Double-click to reset.",
                            format!("{:+.0}", (deck.pan - 0.5) * 200.0),
                        );
                    }),
                    MixRow::Cue => dimmed(ui, true, |ui| {
                        let deck = &mut eng.decks[d];
                        let cue_r = Rect::from_center_size(pos2(ocx, y + 10.0), vec2((col_w - 16.0).min(40.0), 18.0));
                        if icon_toggle(ui, cue_r, &format!("pfl{d}"), "phones", deck.cue_phones, DECK_BLUE)
                            .tip("Headphone cue", "Listen to this channel in the headphones.")
                            .clicked()
                        {
                            deck.cue_phones = !deck.cue_phones;
                        }
                    }),
                }
                y += row.height(kr) + gap;
            }
            if std_pan && tk {
                // PAN under the headphone button (the slim channel's place: 298 px down, 2 px right)
                dimmed(ui, sh.pan_on, |ui| {
                    let deck = &mut eng.decks[d];
                    knob(ui, pos2(ocx + 2.0, m.top() + TK_PAN_Y), TK_KR, &format!("pan{d}"), &mut deck.pan, 0.5, "PAN", KNOB_ARC, true).knob_tip(
                        "Balance knob",
                        "Moves the channel between the left and the right output. Double-click to reset.",
                        format!("{:+.0}", (deck.pan - 0.5) * 200.0),
                    );
                });
            }
            // inner column: EQ knobs with kill LEDs, then the fader with its ticks
            if inner {
                let mut fader_top = m.top() + 8.0;
                if sh.eq {
                    let bands = Self::eq_bands(four);
                    let n = bands.len() as f32;
                    let kr_in = if tk { TK_KR } else { ((h - 8.0 - 84.0 - 15.0 * n) / (2.0 * n)).clamp(6.0, 17.0).min(col_w * 0.5 - 12.0) };
                    let mut ey = m.top() + 6.0;
                    for (bi, band) in bands.into_iter().enumerate() {
                        let c = if tk { pos2(icx, m.top() + TK_EQ_Y[bi.min(2)]) } else { pos2(icx, ey + kr_in + 1.0) };
                        // Traktor's kill LEDs of the EQ knobs sit 1 px (A) and 2 px (B) nearer the knob than the outer ones, and A's 1 px lower (MIX-050, checked against the capture)
                        let led_c = if tk { led_at(c, kr_in) - vec2(if side == 0 { 1.0 } else { 2.0 }, if side == 0 { -1.0 } else { 0.0 }) } else { led_at(c, kr_in) };
                        dimmed(ui, sh.eq_on, |ui| self.eq_knob(ui, d, band, c, kr_in, led_c, eng));
                        ey += 2.0 * kr_in + 15.0;
                    }
                    fader_top = if tk { m.top() + TK_FADER_Y } else { ey + 2.0 };
                }
                if sh.fader {
                    let deck = &mut eng.decks[d];
                    // Traktor's fader runs 93 px from the left edge on A and 94 px from the right edge on B
                    let fcx = if tk { if side == 0 { m.left() + 93.0 } else { m.right() - 94.0 } } else { icx };
                    let fr = Rect::from_min_max(pos2(fcx - 16.0, fader_top), pos2(fcx + 16.0, if tk { m.bottom() - 7.0 } else { m.bottom() - 6.0 }));
                    // External mixing: the scale without a handle, as Traktor Pro 4
                    if sh.fader_on {
                        let resp = if tk {
                            vfader_traktor(ui, fr, fcx, &format!("vol{d}"), &mut deck.volume, 1.0, DECK_BLUE)
                        } else {
                            vfader_w(ui, fr, &format!("vol{d}"), &mut deck.volume, 1.0, DECK_BLUE, 32.0)
                        };
                        resp.tip("Channel fader", "Sets the channel's volume. Double-click to reset.");
                    } else {
                        vfader_scale(ui, fr);
                    }
                    // the dotted level meter between the channel's columns
                    // Traktor: 66 px from the mixer's outer edge, along the EQ (1-165)
                    let (bx, my) = if tk {
                        (if side == 0 { m.left() + 66.0 } else { m.right() - 66.0 }, (m.top() + 1.0, m.top() + 165.0))
                    } else {
                        (if side == 0 { inner_x } else { outer_x }, (m.top() + 8.0, m.bottom() - 8.0))
                    };
                    meter(ui, Rect::from_min_max(pos2(bx - 3.0, my.0), pos2(bx + 3.0, my.1)), deck.meter);
                }
            }
        }
        ui.set_clip_rect(prev_clip);
    }

    /// The two-channel mixer with the outer column hidden (HV-291), drawn in compact columns (HV-290: Traktor's order,
    /// mirrored pairs). Each channel has an outer column (GAIN, Mixer FX, FX assign, KEY, headphone cue,
    /// PAN) and an inner column (EQ, then the volume fader with a thin 16-segment meter beside it), each
    /// MIX_COL_W wide. With the outer column hidden (HV-291) GAIN moves to the top of the inner column.
    /// The crossfader assign is in the crossfader row. The Extended layout, External mixing and Mixer
    /// Layout in Preferences > Mixer leave out the controls that are not wanted or would do nothing
    /// (MixerShown); without EQ and fader the inner column goes. Channels carry no A/B/C/D letters.
    #[allow(dead_code)]
    fn full_mixer_compact(&mut self, ui: &mut Ui, m: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(m, CornerRadius::ZERO, grey(24));
        // the two channels are parted by a 2 px black line, as the decks are
        let mid = m.center().x.round();
        ui.painter().rect_filled(Rect::from_min_max(pos2(mid - 1.0, m.top()), pos2(mid + 1.0, m.bottom())), CornerRadius::ZERO, Color32::BLACK);
        let sh = self.mixer_shown(eng);
        let inner = sh.inner_column();
        let outer = sh.outer_col();
        let cols = inner as usize + outer as usize;
        let col_w = if inner { MIX_COL_W } else { m.width() / 2.0 };
        let lane = m.width() / 2.0 - cols as f32 * col_w;
        let h = m.height();
        let nunits = eng.fx.count();
        let four = eng.eq_type.four_band();
        let fx_cols: Vec<Color32> = (0..nunits).map(|u| fx_mode_color(eng.fx.units[u].mode)).collect();
        for d in 0..2 {
            // mirrored: channel B's columns run from the right edge inwards
            let (edge, dir) = if d == 0 { (m.left(), 1.0) } else { (m.right(), -1.0) };
            let ocx = edge + dir * col_w * 0.5;
            let icx = edge + dir * col_w * if outer { 1.5 } else { 0.5 };
            let bx = edge + dir * (cols as f32 * col_w + lane * 0.5);
            // outer column: rows top to bottom, knobs as big as the height allows (34 px at most)
            if outer {
                let mut rows: Vec<MixRow> = Vec::new();
                if sh.gain_knob {
                    rows.push(MixRow::Gain);
                }
                if sh.filter {
                    rows.push(MixRow::Fltr);
                }
                rows.push(MixRow::Fx);
                if sh.key {
                    rows.push(MixRow::Key);
                }
                let fixed = MixRow::Fx.height(0.0) + if sh.cue { MixRow::Cue.height(0.0) } else { 0.0 };
                let kr_for = |nk: usize| -> f32 {
                    let n = nk.max(1) as f32;
                    (((h - 8.0 - fixed - 13.0 * n - 2.0 * (n + 2.0)) / (2.0 * n)).clamp(6.0, MIX_KR)).min(col_w * 0.5 - 5.0)
                };
                let nk = rows.iter().filter(|r| !matches!(r, MixRow::Fx)).count();
                // PAN: only with the Advanced deck size open (manual 1579-1580), and when it fits
                // HV-064: Traktor's Parallel mixer is 233 px tall and shows neither PAN nor the headphone cue
                let parallel_short = self.layout == crate::app::Layout::Parallel && h < 274.0 && h >= 200.0;
                let pan = !parallel_short && sh.pan(true) && kr_for(nk + 1) >= 9.0; // HV-290: PAN at the foot of the outer column, with any deck size
                if sh.cue && !parallel_short {
                    rows.push(MixRow::Cue);
                }
                if pan {
                    rows.push(MixRow::Pan);
                }
                let kr = kr_for(rows.iter().filter(|r| !matches!(r, MixRow::Fx | MixRow::Cue)).count());
                let used: f32 = rows.iter().map(|r| r.height(kr)).sum();
                let gap = ((h - 8.0 - used) / (rows.len() as f32 + 1.0)).clamp(0.0, 12.0);
                let mut y = m.top() + 4.0 + gap;
                for row in rows.iter().copied() {
                    let c = pos2(ocx, y + kr + 1.0);
                    match row {
                        MixRow::Gain => dimmed(ui, sh.gain_on, |ui| self.gain_controls(ui, d, c, kr, led_col(c, kr), sh.gain_knob, eng)),
                        MixRow::Fltr => {
                            // Mixer FX: knob, LED, and the label with the drop-down under the knob
                            let lab_r = Rect::from_center_size(pos2(ocx, c.y + kr + 7.0), vec2(col_w - 6.0, 11.0));
                            dimmed(ui, sh.filter_on, |ui| self.mixer_fx(ui, d, c, kr, led_col(c, kr), lab_r, eng));
                        }
                        MixRow::Fx => {
                            // FX Unit assign buttons: 2, or 4 with 4 FX Units (manual 4892)
                            let deck = &mut eng.decks[d];
                            let (bw, bh, bg) = (((col_w - 6.0) / nunits as f32 - 1.0).min(22.0), 16.0, 1.0);
                            let x0 = ocx - ((bw + bg) * nunits as f32 - bg) * 0.5;
                            for u in 0..nunits {
                                let br = Rect::from_min_size(pos2(x0 + u as f32 * (bw + bg), y), vec2(bw, bh));
                                if lit_box(ui, br, &format!("fxa{d}_{u}"), &format!("{}", u + 1), deck.fx[u], fx_cols[u], 11.0)
                                    .tip(&format!("FX unit {}", u + 1), "Sends this channel through the FX unit.")
                                    .clicked()
                                {
                                    deck.fx[u] = !deck.fx[u];
                                }
                            }
                            label(ui, pos2(ocx, y + 22.0), Align2::CENTER_CENTER, "FX", 9.0, DECK_TEXT);
                        }
                        MixRow::Key => self.key_controls(ui, d, c, kr, eng),
                        MixRow::Pan => dimmed(ui, sh.pan_on, |ui| {
                            let deck = &mut eng.decks[d];
                            knob(ui, c, kr, &format!("pan{d}"), &mut deck.pan, 0.5, "PAN", KNOB_ARC, true).knob_tip(
                                "Balance knob",
                                "Moves the channel between the left and the right output. Double-click to reset.",
                                format!("{:+.0}", (deck.pan - 0.5) * 200.0),
                            );
                        }),
                        MixRow::Cue => dimmed(ui, true, |ui| {
                            let deck = &mut eng.decks[d];
                            let cue_r = Rect::from_center_size(pos2(ocx, y + 10.0), vec2((col_w - 16.0).min(40.0), 18.0));
                            if icon_toggle(ui, cue_r, &format!("pfl{d}"), "phones", deck.cue_phones, DECK_BLUE)
                                .tip("Headphone cue", "Listen to this channel in the headphones.")
                                .clicked()
                            {
                                deck.cue_phones = !deck.cue_phones;
                            }
                        }),
                    }
                    y += row.height(kr) + gap;
                }
            }
            // inner column: (GAIN when the outer column is hidden), EQ knobs with kill LEDs, then the fader
            if inner {
                let mut fader_top = m.top() + 8.0;
                let gain_in = !outer && sh.gain_knob;
                let bands = if sh.eq { Self::eq_bands(four) } else { Default::default() };
                let n = (bands.len() + gain_in as usize) as f32;
                if n > 0.0 {
                    let kr_in = ((h - 8.0 - 84.0 - 15.0 * n) / (2.0 * n)).clamp(6.0, MIX_KR).min(col_w * 0.5 - 5.0);
                    let mut ey = m.top() + 6.0;
                    if gain_in {
                        let c = pos2(icx, ey + kr_in + 1.0);
                        dimmed(ui, sh.gain_on, |ui| self.gain_controls(ui, d, c, kr_in, led_col(c, kr_in), sh.gain_knob, eng));
                        ey += 2.0 * kr_in + 15.0;
                    }
                    for band in bands {
                        let c = pos2(icx, ey + kr_in + 1.0);
                        dimmed(ui, sh.eq_on, |ui| self.eq_knob(ui, d, band, c, kr_in, led_col(c, kr_in), eng));
                        ey += 2.0 * kr_in + 15.0;
                    }
                    fader_top = ey + 2.0;
                }
                if sh.fader {
                    let deck = &mut eng.decks[d];
                    let fr = Rect::from_min_max(pos2(icx - 16.0, fader_top), pos2(icx + 16.0, m.bottom() - 6.0));
                    // External mixing: the scale without a handle, as Traktor Pro 4
                    if sh.fader_on {
                        vfader_w(ui, fr, &format!("vol{d}"), &mut deck.volume, 1.0, DECK_BLUE, 32.0).tip("Channel fader", "Sets the channel's volume. Double-click to reset.");
                    } else {
                        vfader_scale(ui, fr);
                    }
                    // the thin 16-segment level meter beside the fader
                    meter16(ui, Rect::from_min_max(pos2(bx - 3.0, fr.top()), pos2(bx + 3.0, fr.bottom())), deck.meter);
                }
            }
        }
    }

    /// One slim mixer channel (4 decks): GAIN, EQ with kill LEDs, Mixer FX, KEY, (PAN), fader with
    /// meter, FX assign and the headphone cue; each only as far as MixerShown allows (the
    /// Extended layout has no EQ and fader; External mixing no fader, meter or cue).
    fn strip(&mut self, ui: &mut Ui, s: Rect, d: usize, eng: &mut Engine) {
        ui.painter().rect_filled(s, CornerRadius::ZERO, grey(24));
        let nunits = eng.fx.count();
        let sh = self.mixer_shown(eng);
        let four = eng.eq_type.four_band();
        let adv = self.size_of(d) == DeckSize::Advanced;
        let fx_cols: Vec<Color32> = (0..nunits).map(|u| fx_mode_color(eng.fx.units[u].mode)).collect();
        if !sh.eq && !sh.fader && sh.gain_knob && sh.filter && sh.key && nunits == 2 && s.height() >= 274.0 {
            self.strip_traktor(ui, s, d, adv, &fx_cols, eng);
            return;
        }
        // knob places: GAIN, the EQ bands, FLTR, KEY, and PAN when it fits
        let mut items: Vec<&str> = Vec::new();
        if sh.gain_knob {
            items.push("GAIN");
        }
        if sh.eq {
            items.extend(Self::eq_bands(four).iter().map(|b| b.0));
        }
        if sh.filter {
            items.push("FLTR");
        }
        if sh.key {
            items.push("KEY");
        }
        let base = items.len().max(1);
        let rows_h = s.height() - 38.0;
        let fits_pan = sh.pan(adv) && rows_h / (base + 1) as f32 >= 17.0;
        if fits_pan {
            items.push("PAN");
        }
        let spacing = (rows_h / items.len().max(1) as f32).min(60.0);
        // beside the fader the knobs stay slim; without it they take the column
        let cap = if sh.fader { 8.0 } else { (s.width() * 0.5 - 10.0).min(17.0) };
        let kr = ((spacing - 12.0) * 0.5).clamp(5.0, cap);
        let kx = if sh.fader { s.left() + 10.0 } else { s.center().x - 4.0 };
        let bands = Self::eq_bands(four);
        for (i, name) in items.iter().enumerate() {
            let cy = s.top() + 4.0 + kr + spacing * i as f32;
            let c = pos2(kx, cy);
            let lc = led_at(c, kr);
            match *name {
                "GAIN" => dimmed(ui, sh.gain_on, |ui| self.gain_controls(ui, d, c, kr, lc, sh.gain_knob, eng)),
                "FLTR" => {
                    // Mixer FX in its place: knob, LED at its right, label under it
                    let lab_r = Rect::from_center_size(pos2(kx, cy + kr + 6.0), vec2(28.0, 10.0));
                    dimmed(ui, sh.filter_on, |ui| self.mixer_fx(ui, d, c, kr, lc, lab_r, eng));
                }
                "KEY" => self.key_controls(ui, d, c, kr, eng),
                "PAN" => dimmed(ui, sh.pan_on, |ui| {
                    let deck = &mut eng.decks[d];
                    knob(ui, c, kr, &format!("pan{d}"), &mut deck.pan, 0.5, "PAN", KNOB_ARC, true).knob_tip(
                        "Balance knob",
                        "Moves the channel between the left and the right output. Double-click to reset.",
                        format!("{:+.0}", (deck.pan - 0.5) * 200.0),
                    );
                }),
                _ => {
                    if let Some(&band) = bands.iter().find(|b| b.0 == *name) {
                        dimmed(ui, sh.eq_on, |ui| self.eq_knob(ui, d, band, c, kr, lc, eng));
                    }
                }
            }
        }
        let deck = &mut eng.decks[d];
        if sh.fader {
            let fr = Rect::from_min_max(pos2(s.left() + 34.0, s.top() + 6.0), pos2(s.right() - 1.0, s.bottom() - 40.0));
            let hw = fr.width().min(32.0);
            if sh.fader_on {
                vfader_w(ui, fr, &format!("vol{d}"), &mut deck.volume, 1.0, DECK_BLUE, hw).tip("Channel fader", "Sets the channel's volume. Double-click to reset.");
            } else {
                vfader_scale(ui, fr);
            }
            meter(ui, Rect::from_min_max(pos2(s.left() + 28.0, fr.top()), pos2(s.left() + 32.0, fr.bottom())), deck.meter);
        }
        // FX assign, then the headphone cue
        let yb = s.bottom() - 36.0;
        let bw = if nunits > 2 { (s.width() - 8.0) / nunits as f32 - 1.0 } else { 14.0 };
        for u in 0..nunits {
            let br = Rect::from_min_size(pos2(s.left() + 4.0 + u as f32 * (bw + 1.0 + if nunits > 2 { 0.0 } else { 1.0 }), yb), vec2(bw, 14.0));
            if lit_box(ui, br, &format!("fxa{d}_{u}"), &format!("{}", u + 1), deck.fx[u], fx_cols[u], 9.5)
                .tip(&format!("FX unit {}", u + 1), "Sends this channel through the FX unit.")
                .clicked()
            {
                deck.fx[u] = !deck.fx[u];
            }
        }
        if sh.cue {
            let cue_r = Rect::from_min_size(pos2(s.left() + 4.0, yb + 17.0), vec2(s.width() - 8.0, 17.0));
            dimmed(ui, true, |ui| {
                if icon_toggle(ui, cue_r, &format!("pfl{d}"), "phones", deck.cue_phones, DECK_BLUE)
                    .tip("Headphone cue", "Listen to this channel in the headphones.")
                    .clicked()
                {
                    deck.cue_phones = !deck.cue_phones;
                }
            });
        }
    }

    /// The slim channel of Traktor's Extended layout (02-main-4decks-loaded.png 1860-1918): the
    /// full mixer's outer column on Traktor's rows (GAIN, FLTR, FX 1 2, KEY, the headphone cue),
    /// then PAN under the cue with the Advanced deck size.
    fn strip_traktor(&mut self, ui: &mut Ui, s: Rect, d: usize, adv: bool, fx_cols: &[Color32], eng: &mut Engine) {
        let sh = self.mixer_shown(eng);
        // Traktor's right channels (B, D) have their controls 1 px nearer the channel's left edge
        // (Extended capture: knobs 29.5 px in on A and C, 28.5 px on B and D)
        let cx = s.left() + TK_OUTER_X - if d % 2 == 1 { 1.0 } else { 0.0 };
        let kr = TK_KR;
        let at = |y: f32| pos2(cx, s.top() + y);
        let c = at(TK_GAIN_Y);
        dimmed(ui, sh.gain_on, |ui| self.gain_controls(ui, d, c, kr, led_at(c, kr), sh.gain_knob, eng));
        let c = at(TK_FLTR_Y);
        let lab_r = Rect::from_min_size(pos2(cx - 22.5, c.y + kr), vec2(40.0, 11.0));
        dimmed(ui, sh.filter_on, |ui| self.mixer_fx(ui, d, c, kr, led_at(c, kr), lab_r, eng));
        {
            let deck = &mut eng.decks[d];
            for u in 0..2 {
                let br = Rect::from_min_size(pos2(cx - 22.5 + u as f32 * 23.0, s.top() + TK_FX_Y), vec2(21.0, 18.0));
                if lit_box_ex(ui, br, &format!("fxa{d}_{u}"), &format!("{}", u + 1), deck.fx[u], fx_cols[u], 10.4 / 0.693, grey(0x32), grey(0xa0), -2.0)
                    .tip(&format!("FX unit {}", u + 1), "Sends this channel through the FX unit.")
                    .clicked()
                {
                    deck.fx[u] = !deck.fx[u];
                }
            }
        }
        label(ui, at(TK_FX_LABEL_Y), Align2::CENTER_CENTER, "FX", 9.0 / 0.693, DECK_TEXT);
        self.key_controls(ui, d, at(TK_KEY_Y), kr, eng);
        if sh.cue {
            let cue_r = Rect::from_center_size(at(TK_CUE_Y), vec2(40.0, 18.0));
            let deck = &mut eng.decks[d];
            if icon_toggle(ui, cue_r, &format!("pfl{d}"), "phones", deck.cue_phones, DECK_BLUE)
                .tip("Headphone cue", "Listen to this channel in the headphones.")
                .clicked()
            {
                deck.cue_phones = !deck.cue_phones;
            }
        }
        // PAN: a 17.5 px knob like the others, centred 298 px down and 2 px right of the column (Extended capture)
        if sh.pan(adv) && s.height() >= 320.0 && self.layout != crate::app::Layout::Parallel {
            let deck = &mut eng.decks[d];
            dimmed(ui, sh.pan_on, |ui| {
                // Traktor's PAN label sits 4 px nearer the knob here than the other labels do (trace-audit MIX-006)
                crate::widgets::KNOB_LABEL_DY.with(|v| v.set(-4.0));
                knob(ui, at(TK_PAN_Y) + vec2(2.0, 0.0), TK_KR, &format!("pan{d}"), &mut deck.pan, 0.5, "PAN", KNOB_ARC, true).knob_tip(
                    "Balance knob",
                    "Moves the channel between the left and the right output. Double-click to reset.",
                    format!("{:+.0}", (deck.pan - 0.5) * 200.0),
                );
                crate::widgets::KNOB_LABEL_DY.with(|v| v.set(0.0));
            });
        }
    }
}

/// Slim single-click context-collapse toggle pill used for secondary hybrid strips (`E-H`, `FILL`).
pub(crate) fn hybrid_pill(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    label_txt: &str,
    expanded: bool,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), egui::Sense::click());
    let p = ui.painter();
    let (fill, stroke_col, tc) = if active {
        let tc = if crate::darkbooth::active() { text_on(accent) } else { Color32::WHITE };
        (lit_fill(accent, resp.hovered()), accent, tc)
    } else if expanded {
        let fill = if resp.hovered() { grey(54) } else { grey(42) };
        (fill, grey(86), TEXT)
    } else {
        let fill = if resp.hovered() { grey(44) } else { grey(30) };
        let tc = if resp.hovered() { TEXT } else { grey(160) };
        (fill, grey(58), tc)
    };
    p.rect_filled(rect, CornerRadius::from(3.0), fill);
    p.rect_stroke(rect, CornerRadius::from(3.0), Stroke::new(1.0, stroke_col), egui::StrokeKind::Inside);
    let size = (rect.height() * 0.54).clamp(8.0, 11.5);
    p.text(rect.center(), Align2::CENTER_CENTER, label_txt, font(size), tc);
    resp
}

/// The two-deck mixer column is as wide as Traktor 4.4.1 draws it for the ticked groups (measured per combination, 3 Dec).
/// No channel controls at all (both groups unticked) draws no column; the caller checks `no_channels` before asking.
fn mixer2_w(sh: &crate::app::MixerShown) -> f32 {
    match (sh.inner_column(), sh.outer_col()) {
        (true, true) => MIXER2_W,
        (true, false) => MIXER2_INNER_ONLY_W,
        _ => MIXER2_COMPACT_W,
    }
}

/// Whether the mixer uses Traktor's own column positions: the same for every tick combination, it depends on the screen only.
fn mixer_tk_cols(four_band: bool, fx_units: usize, h: f32, parallel_short: bool) -> bool {
    !four_band && fx_units == 2 && (h >= 274.0 || parallel_short)
}

#[cfg(test)]
mod mixer_width_tests {
    use super::*;
    use crate::app::{Layout, MixerShown, Prefs};
    use crate::outputs::{ExtOptions, MixingMode};

    /// Every tick combination of Preferences > Mixer > Mixer Layout, internal and External mixing, every layout with a mixer:
    /// a drawn mixer column is as wide as Traktor 4.4.1 draws it (248 both groups, 122 EQ + Fader alone, 120 the other group alone); only "no channel controls" has no column.
    #[test]
    fn the_mixer_width_follows_the_ticked_groups_like_traktor() {
        let mut drawn = 0;
        for bits in 0..16u8 {
            for mixing in [MixingMode::Internal, MixingMode::External] {
                for layout in [Layout::Mixer, Layout::Parallel, Layout::Extended] {
                    let mut p = Prefs::default();
                    (p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader, p.mixer_outer) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
                    let sh = MixerShown::new(layout, mixing, &ExtOptions::default(), &p);
                    if sh.no_channels() {
                        continue;
                    }
                    drawn += 1;
                    let want = match (sh.inner_column(), sh.outer_col()) { (true, true) => 248.0, (true, false) => 122.0, _ => 120.0 };
                    assert_eq!(mixer2_w(&sh), want, "{bits:04b} {mixing:?} {layout:?}");
                    assert_eq!((bits & 1 != 0, bits & 2 != 0), (sh.inner_column(), sh.outer_col()), "the width follows the two groups");
                    // the column positions come from the screen alone, never from a tick
                    for (four, units, h, par) in [(false, 2, 300.0, false), (true, 2, 300.0, false), (false, 4, 300.0, false), (false, 2, 233.0, true), (false, 2, 233.0, false)] {
                        assert_eq!(mixer_tk_cols(four, units, h, par), !four && units == 2 && (h >= 274.0 || par));
                    }
                }
            }
        }
        assert!(drawn >= 72, "{drawn}");
    }

    #[test]
    fn context_collapsible_hybrid_bars_stay_collapsed_by_default_and_expand_when_active() {
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx);
        let mut app = crate::app::App::new(&cc, Some(std::path::PathBuf::from("headless.png")), false);

        // Standard 2-deck, 4-deck, Parallel, and Vinyl views stay collapsed with 0 extra strip height.
        for (layout, decks) in [
            ("Mixer", 2u8),
            ("Extended", 4u8),
            ("Parallel", 2u8),
            ("Parallel", 4u8),
            ("Vinyl", 2u8),
        ] {
            let base_h = {
                crate::app::ShotOpts { layout: Some(layout.into()), decks: Some(decks), ..Default::default() }.apply(&mut app);
                assert!(!app.hybrid_bar_expanded(), "{layout} {decks}d should collapse E-H bar by default");
                assert!(!app.fill_tray_expanded(), "{layout} {decks}d should collapse Fill tray by default");
                assert_eq!(app.hybrid_strip_h(), 0.0, "{layout} {decks}d should reserve 0px extra height");
                app.decks_panel_h()
            };
            // Single click expands and collapses cleanly.
            app.toggle_hybrid_bar();
            assert!(app.hybrid_bar_expanded());
            assert_eq!(app.hybrid_strip_h(), 68.0);
            assert_eq!(app.decks_panel_h(), base_h + 68.0);
            app.toggle_hybrid_bar();
            assert!(!app.hybrid_bar_expanded());
            assert_eq!(app.decks_panel_h(), base_h);
        }

        // `--decks 8` auto-expands E-H hybrid bar.
        crate::app::ShotOpts { layout: Some("Extended".into()), decks: Some(8), ..Default::default() }.apply(&mut app);
        assert!(app.deck_bank_eh);
        assert!(app.hybrid_bar_expanded());
        assert_eq!(app.hybrid_strip_h(), 68.0);

        // Reset back to 2-deck Mixer, then verify Inserts / PerfCap / Macro / Fill states auto-expand.
        crate::app::ShotOpts { layout: Some("Mixer".into()), decks: Some(2), ..Default::default() }.apply(&mut app);
        assert!(!app.hybrid_bar_expanded());

        app.v2_runtime.plugins.chain_enabled = true;
        assert!(app.hybrid_bar_expanded());
        app.v2_runtime.plugins.chain_enabled = false;
        assert!(!app.hybrid_bar_expanded());

        app.v2_runtime.perf.recording = true;
        assert!(app.hybrid_bar_expanded());
        app.v2_runtime.perf.recording = false;
        assert!(!app.hybrid_bar_expanded());

        app.drum_fill_on = true;
        assert!(app.fill_tray_expanded());
        app.drum_fill_on = false;
        assert!(!app.fill_tray_expanded());

        // Parallel inline Fill strip adds 30px only when expanded in non-global layout.
        crate::app::ShotOpts { layout: Some("Parallel".into()), decks: Some(2), ..Default::default() }.apply(&mut app);
        assert_eq!(app.hybrid_strip_h(), 0.0);
        app.toggle_fill_tray();
        assert!(app.fill_tray_expanded());
        assert_eq!(app.hybrid_strip_h(), 30.0);
        app.toggle_fill_tray();
        assert_eq!(app.hybrid_strip_h(), 0.0);
    }
}
