//! The Kontrol X1 MK1 mapping editor (HV-048) and Preferences > Traktor X1, on the Controller
//! Manager page: a picture of the unit with each control's job in the four layers, lit as the
//! real unit is used; Learn (use a control on the unit or click it, then pick its job); clashes;
//! Import from Traktor's settings; Reset to Traktor's default. Mappings are saved per unit serial
//! in the app's data folder (x1.rs `save_mapping_to`).

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::keyboard::Ctl;
use crate::ui_controller::{X1Ui, with_x1};
use crate::widgets::*;
use crate::x1::{self, Button, Control, Job, Kind, LAYERS, Layer, LayerMode};

/// The picture's grid (4 columns, top to bottom as on the unit). The FX blocks' 2 x 2 order and
/// the SHIFT / HOTCUE place are from the manual's description: **to confirm on the units.**
const PICTURE: [[&str; 4]; 12] = [
    ["L.DW", "L.K1", "R.DW", "R.K1"],
    ["L.K2", "L.K3", "R.K2", "R.K3"],
    ["L.ON", "L.B1", "R.ON", "R.B1"],
    ["L.B2", "L.B3", "R.B2", "R.B3"],
    ["L.FX1", "L.FX2", "R.FX1", "R.FX2"],
    ["L.BROWSE", "L.LOAD", "R.BROWSE", "R.LOAD"],
    ["L.LOOP", "L.LOOPPUSH", "R.LOOP", "R.LOOPPUSH"],
    ["", "SHIFT", "HOTCUE", ""],
    ["L.IN", "L.OUT", "R.IN", "R.OUT"],
    ["L.BEATBACK", "L.BEATFWD", "R.BEATBACK", "R.BEATFWD"],
    ["L.CUE", "L.CUP", "R.CUE", "R.CUP"],
    ["L.PLAY", "L.SYNC", "R.PLAY", "R.SYNC"],
];
/// A little space after these rows (between the unit's sections).
const SECTION_AFTER: [usize; 5] = [1, 3, 4, 6, 7];
const CELL_H: f32 = 64.0;
const GAP: f32 = 4.0;
/// An encoder or knob that moved lights this long (**estimated**).
const MOVE_LIT: f64 = 0.25;
const LAYER_TAG: [&str; 4] = ["N", "S", "H", "HS"];

const RED: Color32 = Color32::from_rgb(230, 50, 40);
const LED_ORANGE: Color32 = Color32::from_rgb(255, 140, 30);

/// The X1 part of the Controller Manager.
pub fn x1_section(ui: &mut Ui) {
    let time = ui.input(|i| i.time);
    with_x1(|st| {
        st.ed.shown = true;
        let h = ui.available_height().max(200.0);
        let _sa = egui::ScrollArea::vertical().id_salt("x1_scroll").max_height(h).show(ui, |ui| {
            // HV-274: the same panels and rows as the other Preferences pages (labels unchanged)
            if crate::prefs_tidy::panel(ui, "Units", true) {
                units(ui, st);
            }
            if crate::prefs_tidy::panel(ui, "Mapping", true) {
                editor(ui, st, time);
            }
            if crate::prefs_tidy::panel(ui, "Controller preferences", true) {
                preferences(ui, st);
            }
        });
        #[cfg(test)]
        crate::ui_settings::note_extent("Controller Manager / Built-in controllers", _sa.content_size.x, _sa.inner_rect.width());
    });
}

/// The units found, their decks and state, with Reconnect and Test LEDs.
fn units(ui: &mut Ui, st: &mut X1Ui) {
    let found = st.shared.as_ref().map(|sh| sh.snapshot()).unwrap_or_default();
    if found.is_empty() {
        ui.label(RichText::new("No built-in controller found through its driver (it is looked for every second; Traktor must be closed).").small().color(TEXT_DIM));
    }
    for (serial, decks, state) in &found {
        let col = match state {
            x1::UnitState::Reading => DECK_LIME,
            x1::UnitState::Connected => PRELISTEN,
            x1::UnitState::Searching => TEXT_DIM,
            x1::UnitState::Error(_) => RED,
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Decks {}", x1::pair_name(*decks))).color(Color32::WHITE));
            ui.label(RichText::new(serial).monospace().color(grey(186)));
            ui.label(RichText::new(state.text()).color(col));
            if ui.small_button("Reconnect").on_hover_text("Close the unit's connection and open it again").clicked() {
                x1::request_reconnect(serial);
            }
            if ui.small_button("Test LEDs").on_hover_text("Light every LED of the unit for a second").clicked() {
                x1::led_test(serial);
            }
        });
    }
}

fn editor(ui: &mut Ui, st: &mut X1Ui, time: f64) {
    let serials = st.serials();
    if serials.is_empty() {
        ui.label(RichText::new("No unit known yet.").small().color(TEXT_DIM));
        return;
    }
    if !st.ed.unit.as_ref().is_some_and(|u| serials.iter().any(|s| s.eq_ignore_ascii_case(u))) {
        st.ed.unit = Some(serials[0].clone());
    }
    let serial = st.ed.unit.clone().unwrap_or_default();
    // the editor shows the layer the unit is in when that changes
    let live_layer = st.mapper(&serial).map(|m| m.layer());
    if live_layer.is_some() && live_layer != st.ed.live_layer {
        st.ed.layer = live_layer.unwrap_or_default();
    }
    st.ed.live_layer = live_layer;
    let connected = live_layer.is_some();
    let mut map = st.mapping(&serial).clone();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Unit").color(grey(186)));
        let label = |s: &str, st: &X1Ui| {
            let n = st.settings.units.iter().position(|u| u.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(s)));
            let d = st.settings.decks_for(s, &[]);
            format!("{s} ({}{})", n.map(|i| if i == 0 { "1st controller, " } else { "2nd controller, " }).unwrap_or(""), x1::pair_name(d))
        };
        let cur = label(&serial, st);
        let mut pick = None;
        egui::ComboBox::from_id_salt("x1_unit").width(220.0).selected_text(cur).show_ui(ui, |ui| {
            for s in &serials {
                if ui.selectable_label(s.eq_ignore_ascii_case(&serial), label(s, st)).clicked() {
                    pick = Some(s.clone());
                }
            }
        });
        if let Some(p) = pick {
            st.ed.unit = Some(p);
            st.ed.control = None;
        }
        let learn = ui
            .add_enabled(connected, egui::Button::selectable(st.ed.learn, "Learn"))
            .on_hover_text("Learn: use a control on the unit (hold SHIFT or switch HOTCUE on for those layers): it is selected here instead of doing its job. Then pick its job below.")
            .on_disabled_hover_text("The unit is not connected; click a control in the picture instead");
        if learn.clicked() {
            st.ed.learn = !st.ed.learn;
        }
        if ui.button("Reset to Traktor default").on_hover_text("Every control of this unit back to Traktor's default mapping, in all layers").clicked() {
            map = x1::Mapping::traktor_default();
            changed = true;
        }
        if ui.button("Import from Traktor...").on_hover_text("Read Traktor 3's Traktor Settings.tsi: the controller preferences and both units' mappings").clicked() {
            st.ed.want_import = true;
        }
    });
    if st.ed.learn {
        ui.label(RichText::new("Learn is on: use a control on the unit. It is selected below and does not do its job until Learn is off.").small().color(PRELISTEN));
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Layer").color(grey(186)));
        for l in LAYERS {
            ui.selectable_value(&mut st.ed.layer, l, l.name());
        }
        if let Some(l) = live_layer {
            ui.label(RichText::new(format!("(the unit is in {})", l.name())).small().color(TEXT_DIM));
        }
    });
    let clashes = map.clashes();
    picture(ui, st, &serial, &map, &clashes, time);
    // the selected control and its job
    if let Some(c) = st.ed.control {
        let layer = st.ed.layer;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(c.name()).strong().color(Color32::WHITE));
            ui.label(RichText::new(format!("in {}", layer.name())).color(grey(186)));
            let own = map.explicit(c, layer);
            let cur = map.get(c, layer);
            let shown = match (own, layer.fallback()) {
                (None, Some(f)) => format!("{} (as {})", cur.name(), f.name()),
                _ => cur.name(),
            };
            let mut pick: Option<Option<Job>> = None;
            egui::ComboBox::from_id_salt("x1_job").width(230.0).selected_text(shown).height(420.0).show_ui(ui, |ui| {
                if let Some(f) = layer.fallback() {
                    if ui.selectable_label(own.is_none(), format!("As in {}", f.name())).clicked() {
                        pick = Some(None);
                    }
                }
                let is_on = |j: Job| own == Some(j) || (own.is_none() && layer.fallback().is_none() && cur == j);
                let all = Job::choices(c.kind(), layer);
                for &j in all.iter().filter(|j| !matches!(j, Job::Command(_) | Job::DeckCommand(_))) {
                    if ui.selectable_label(is_on(j), j.name()).clicked() {
                        pick = Some(Some(j));
                    }
                }
                // the cue and grid commands (HV-020) and the browser commands (HV-054), folded
                // away below the deck and FX jobs, by their Controller Manager names
                let groups: [(&str, &str, fn(&Job) -> Option<Ctl>); 2] = [
                    ("Cue, grid and stem commands", "x1_job_deck", |j| if let Job::DeckCommand(k) = j { Some(*k) } else { None }),
                    ("Browser commands", "x1_job_browser", |j| if let Job::Command(k) = j { Some(*k) } else { None }),
                ];
                for (title, salt, of) in groups {
                    let list: Vec<(Job, Ctl)> = all.iter().filter_map(|j| of(j).map(|k| (*j, k))).collect();
                    if list.is_empty() {
                        continue;
                    }
                    let open = of(&cur).is_some();
                    egui::CollapsingHeader::new(title).id_salt(salt).default_open(open).show(ui, |ui| {
                        for (j, k) in list {
                            if ui.selectable_label(is_on(j), k.name()).clicked() {
                                pick = Some(Some(j));
                            }
                        }
                    });
                }
            });
            if let Some(p) = pick {
                match p {
                    Some(j) => map.set(c, layer, j),
                    None => map.inherit(c, layer),
                }
                changed = true;
                st.ed.learn = false;
            }
        });
    } else {
        ui.label(RichText::new("Click a control in the picture (or use Learn) to change its job.").small().color(TEXT_DIM));
    }
    if clashes.is_empty() {
        ui.label(RichText::new("No clashes.").small().color(TEXT_DIM));
    }
    for c in &clashes {
        ui.label(RichText::new(format!("Clash: {}", c.text())).small().color(RED));
    }
    if !st.ed.notes.is_empty() {
        egui::CollapsingHeader::new(RichText::new(format!("Last import: {} thing(s) Harvesta does differently", st.ed.notes.len())).small().color(PRELISTEN)).id_salt("x1_notes").show(ui, |ui| {
            for n in &st.ed.notes {
                ui.label(RichText::new(n).small().color(TEXT));
            }
        });
    }
    if changed {
        if let Err(e) = st.set_mapping(&serial, map) {
            ui.label(RichText::new(format!("Could not save the mapping: {e}")).small().color(RED));
        }
    }
}

/// The unit drawn as its grid of controls.
fn picture(ui: &mut Ui, st: &mut X1Ui, serial: &str, map: &x1::Mapping, clashes: &[x1::Clash], time: f64) {
    let w = ((ui.available_width().min(760.0) - 8.0 - 3.0 * GAP) / 4.0).max(100.0);
    let sections = SECTION_AFTER.len() as f32 * 6.0;
    let h = PICTURE.len() as f32 * (CELL_H + GAP) + sections + 8.0;
    let (frame, _) = ui.allocate_exact_size(vec2(4.0 * w + 3.0 * GAP + 8.0, h), Sense::hover());
    ui.painter().rect_filled(frame, CornerRadius::from(4.0), grey(16));
    let leds = st.shared.as_ref().and_then(|sh| sh.leds_of(serial));
    let live = st.live.get(serial);
    let layer = st.ed.layer;
    let mut clicked = None;
    let mut y = frame.top() + 4.0;
    for (row, cells) in PICTURE.iter().enumerate() {
        for (col, id) in cells.iter().enumerate() {
            let Some(c) = Control::from_id(id) else { continue };
            let r = Rect::from_min_size(pos2(frame.left() + 4.0 + col as f32 * (w + GAP), y), vec2(w, CELL_H));
            let resp = ui.interact(r, egui::Id::unique(("x1cell", *id)), Sense::click());
            if resp.clicked() {
                clicked = Some(c);
            }
            let down = live.is_some_and(|l| l.down.contains(&c) || l.moved.get(&c).is_some_and(|&t| time - t < MOVE_LIT));
            let knob = live.and_then(|l| l.knobs.get(&c).copied());
            let led = match c {
                Control::Button(b) => x1::button_led(b).and_then(|i| leds.map(|f| f[i])),
                _ => None,
            };
            let clash = clashes.iter().any(|k| k.involves(c, layer));
            cell(ui, r, c, map, layer, down, knob, led, st.ed.control == Some(c), clash, resp.hovered());
        }
        y += CELL_H + GAP;
        if SECTION_AFTER.contains(&row) {
            y += 6.0;
        }
    }
    if let Some(c) = clicked {
        st.ed.control = Some(c);
    }
    // the lights fade out without input
    if live.is_some_and(|l| l.moved.values().any(|&t| time - t < MOVE_LIT)) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
}

#[allow(clippy::too_many_arguments)]
fn cell(ui: &Ui, r: Rect, c: Control, map: &x1::Mapping, layer: Layer, down: bool, knob: Option<f32>, led: Option<u8>, selected: bool, clash: bool, hovered: bool) {
    let p = ui.painter().with_clip_rect(r);
    let fill = if down { Color32::from_rgb(70, 92, 30) } else if hovered { grey(40) } else { grey(30) };
    p.rect_filled(r, CornerRadius::from(3.0), fill);
    let (stroke_w, stroke_c) = if selected {
        (2.0, PRELISTEN)
    } else if clash {
        (1.5, RED)
    } else {
        (1.0, grey(62))
    };
    p.rect_stroke(r, CornerRadius::from(3.0), Stroke::new(stroke_w, stroke_c), StrokeKind::Inside);
    // the control: a circle for knobs and encoders, a key for buttons
    let ic = pos2(r.left() + 13.0, r.top() + 14.0);
    let lit = if down { DECK_LIME } else { grey(150) };
    match c.kind() {
        Kind::Knob | Kind::Encoder => {
            p.circle_stroke(ic, 8.0, Stroke::new(1.5, lit));
            let v = knob.unwrap_or(0.5);
            let a = (std::f32::consts::PI * (0.75 + 1.5 * v)) as f64;
            let tip = pos2(ic.x + 7.0 * a.cos() as f32, ic.y + 7.0 * a.sin() as f32);
            if c.kind() == Kind::Knob {
                p.line_segment([ic, tip], Stroke::new(1.5, lit));
            } else {
                p.circle_filled(ic, 2.0, lit);
            }
        }
        Kind::Button => {
            let k = Rect::from_center_size(ic, vec2(16.0, 11.0));
            p.rect_filled(k, CornerRadius::from(2.0), if down { DECK_LIME } else { grey(64) });
            if let Some(v) = led {
                let a = (v as f32 / 127.0).clamp(0.0, 1.0);
                p.circle_filled(pos2(r.right() - 7.0, r.top() + 7.0), 3.5, LED_ORANGE.gamma_multiply(0.15 + 0.85 * a));
            }
        }
    }
    let name = match c {
        Control::Button(Button::Shift | Button::Hotcue) => c.label(),
        _ => format!("{} {}", if c.side() == x1::LEFT { "L" } else { "R" }, c.label()),
    };
    p.text(pos2(r.left() + 25.0, r.top() + 4.0), Align2::LEFT_TOP, name, font(11.5), Color32::WHITE);
    // the job in each layer; the shown layer bright
    for (i, l) in LAYERS.iter().enumerate() {
        let own = map.explicit(c, *l);
        let job = map.get(c, *l);
        let key_here = map.get(c, Layer::Normal).is_key();
        let text = if key_here && *l != Layer::Normal {
            format!("{} (held)", map.get(c, Layer::Normal).name())
        } else if own.is_none() && l.fallback().is_some() {
            format!("= {}", job.name())
        } else {
            job.name()
        };
        let col = if *l == layer {
            Color32::WHITE
        } else if job == Job::Nothing || own.is_none() {
            grey(95)
        } else {
            grey(150)
        };
        let y = r.top() + 19.0 + i as f32 * 11.0;
        p.text(pos2(r.left() + 4.0, y), Align2::LEFT_TOP, LAYER_TAG[i], font(9.0), if *l == layer { PRELISTEN } else { grey(110) });
        p.text(pos2(r.left() + 20.0, y), Align2::LEFT_TOP, text, font(10.0), col);
    }
}

/// Preferences > Traktor X1 (Traktor 3.11.1's page).
fn preferences(ui: &mut Ui, st: &mut X1Ui) {
    let mut changed = false;
    let serial = st.ed.unit.clone();
    // Effect Knobs
    crate::ui_settings::row(ui, "Effect Knobs", |ui| {
        ui.vertical(|ui| {
        let Some(serial) = serial.clone() else { return };
        let custom = st.settings.calib_of(&serial) != x1::CALIB_NONE;
        ui.label(RichText::new(format!("Calibration of {serial}: {}", if custom { "recalibrated" } else { "standard" })).small().color(TEXT));
        let recal_here = st.ed.recal.as_deref() == Some(serial.as_str());
        let connected = st.mapper(&serial).is_some();
        if recal_here {
            if ui.button("Done").clicked() {
                if let Some(m) = st.mapper(&serial) {
                    let c = m.finish_recal();
                    st.settings.set_calib(&serial, c);
                    changed = true;
                }
                st.ed.recal = None;
            }
        } else if ui.add_enabled(connected, egui::Button::new("Recalibrate")).on_disabled_hover_text("The unit is not connected").clicked() {
            if let Some(m) = st.mapper(&serial) {
                m.start_recal();
            }
            st.ed.recal = Some(serial.clone());
        }
        if custom && !recal_here && ui.small_button("Standard").on_hover_text("Forget the recalibration").clicked() {
            st.settings.set_calib(&serial, x1::CALIB_NONE);
            if let Some(m) = st.mapper(&serial) {
                m.calib = x1::CALIB_NONE;
            }
            changed = true;
        }
        });
    });
    if st.ed.recal.is_some() {
        ui.label(RichText::new("Recalibrating: turn every knob of the unit fully left and fully right, then click Done.").small().color(PRELISTEN));
    }
    // HV-274: each group on a row of its own (the label column and one short group), so nothing runs off the page's right edge
    // LEDs
    crate::ui_settings::row(ui, "LEDs", |ui| {
        ui.label(RichText::new("On-State Brightness").small().color(TEXT));
        changed |= ui.add(egui::Slider::new(&mut st.settings.led_on, 0..=100).suffix(" %")).changed();
    });
    crate::ui_settings::row(ui, "", |ui| {
        ui.label(RichText::new("Off-State Brightness").small().color(TEXT));
        changed |= ui.add(egui::Slider::new(&mut st.settings.led_off, 0..=100).suffix(" %")).changed();
    });
    // Page/Layer Switches
    crate::ui_settings::row(ui, "Page/Layer Switches", |ui| {
        ui.label(RichText::new("Shift").small().color(TEXT));
        changed |= ui.radio_value(&mut st.settings.shift_mode, LayerMode::Hold, "Hold (Gate)").changed();
        changed |= ui.radio_value(&mut st.settings.shift_mode, LayerMode::Toggle, "Toggle").changed();
    });
    crate::ui_settings::row(ui, "", |ui| {
        ui.label(RichText::new("Hotcue").small().color(TEXT));
        changed |= ui.radio_value(&mut st.settings.hotcue_mode, LayerMode::Hold, "Hold (Gate)").changed();
        changed |= ui.radio_value(&mut st.settings.hotcue_mode, LayerMode::Toggle, "Toggle").changed();
    });
    crate::ui_settings::row(ui, "MIDI Mode", |ui| {
        let mut off = false;
        ui.add_enabled(false, egui::Checkbox::new(&mut off, "Enable MIDI mode via Shift+Hotcue")).on_disabled_hover_text("Harvesta drives this controller natively only; it has no MIDI mode for it");
    });
    // Default Setups
    for i in 0..2 {
        crate::ui_settings::row(ui, if i == 0 { "Default Setups" } else { "" }, |ui| {
            let who = st.settings.units[i].clone().unwrap_or_else(|| "-".into());
            ui.label(RichText::new(format!("{} controller ({who})", if i == 0 { "1st" } else { "2nd" })).small().color(TEXT));
            let pair = if i == 0 { &mut st.settings.first } else { &mut st.settings.second };
            egui::ComboBox::from_id_salt(("x1_pair", i)).width(56.0).selected_text(x1::pair_name(*pair)).show_ui(ui, |ui| {
                for p in x1::PAIR_CHOICES {
                    if ui.selectable_label(*pair == p, x1::pair_name(p)).clicked() {
                        *pair = p;
                        changed = true;
                    }
                }
            });
        });
    }
    crate::ui_settings::row(ui, "", |ui| {
        if ui.button("Restore").on_hover_text("1st controller A+C, 2nd controller B+D").clicked() {
            st.settings.restore_setups();
            changed = true;
        }
        if ui.button("Swap").on_hover_text("The two units change places: each drives the other's decks").clicked() {
            st.settings.swap_units();
            changed = true;
        }
    });
    // a unit not yet 1st or 2nd can be made one
    if let Some(serial) = serial {
        if !st.settings.units.iter().any(|u| u.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(&serial))) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{serial} is neither the 1st nor the 2nd controller.")).small().color(TEXT_DIM));
                for i in 0..2 {
                    if ui.small_button(format!("Make it the {}", if i == 0 { "1st" } else { "2nd" })).clicked() {
                        st.settings.units[i] = Some(serial.to_ascii_uppercase());
                        changed = true;
                    }
                }
            });
        }
    }
    if changed {
        st.save_settings();
    }
}
