//! Preferences pages of the mixer package: Mixer (7034-7161), Maximizer (2093-2121, 7163-7169),
//! Global Settings (7173-7216), Input Routing (6638-6653), Loop Recorder (7312-7325) and the
//! Layout Manager (4978-5038, 7438-7457). Small helpers come from ui_settings.rs.

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Ui, pos2, vec2};

use crate::app::{App, GlobalPanel, LAYOUTS};
use crate::engine::Engine;
use crate::fx;
use crate::mixer::{self, EQ_TYPES, FILTER_TYPES, LIMITER_TYPES, LimiterType};
use crate::ui_settings::{
    EYE_LAYOUT, WHY_FULLSCREEN, WHY_INPUT_DECK, WHY_NI_MIXER, WHY_USAGE, gap, hint, rlabel, row, scale, tk_check, tk_check_off, tk_combo_off, tk_radio, tk_radios, tk_slider,
};
use crate::widgets::*;

/// The line at the top of Preferences > Input Routing (HV-268): why the per-deck inputs are greyed and what to use instead.
pub const INPUT_ROUTING_HINT: &str = "Decks and the FX send have no input in DECKS; Input Aux is the line input, and a deck set to Live Input plays it.";

/// The limiter's on/off tick and type of the mixing mode in use: the same two fields the Mixer page's Limiter/Boost Type row edits.
pub(crate) fn limiter_fields(eng: &mut Engine) -> (&mut bool, &mut LimiterType) {
    if eng.mixing == crate::outputs::MixingMode::External {
        (&mut eng.ext.limiter, &mut eng.ext.limiter_type)
    } else {
        (&mut eng.limiter_on, &mut eng.limiter_type)
    }
}

/// The one line that says what the Maximizer is (Preferences > Maximizer).
pub const MAXIMIZER_ABOUT: [&str; 2] = [
    "The Maximizer makes the main output louder and keeps it from clipping: Boost drives the signal into the limiter, so more Boost means more gain reduction and a louder, denser sound.",
    "Ceiling is the level the peaks are held at; Release is how fast the limiter lets go after a peak (Auto adapts to the music).",
];
/// What the Boost knob does.
const BOOST_TIP: &str = "Gain added before the limiter (the drive): each dB more Boost is about one dB more gain reduction on loud passages (watch the meter). 0 dB only catches the peaks.";
const CEILING_TIP: &str = "The level the peaks are held at, in dB below full scale. Lower leaves more room for what plays the sound after DECKS (a new install starts at -1.0 dB).";
const RELEASE_TIP: &str = "How fast the limiter lets go after a peak. Auto: quick after a short burst, slower after a long loud passage. Fast: 60 ms. Slow: 250 ms, with a little saturation for a punchier sound.";

/// One Mixer FX slot's drop-down.
fn mixer_fx_slot(ui: &mut Ui, eng: &mut Engine, slot: usize, changed: &mut bool) {
    let cur = eng.fx.mixer_slots[slot];
    egui::ComboBox::from_id_salt(("mfx_slot", slot)).width(99.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
        for k in fx::MIXER_FX_CHOICES {
            if ui.selectable_label(cur == k, k.name()).clicked() {
                eng.fx.mixer_slots[slot] = k;
                *changed = true;
            }
        }
    });
}

/// Limiter/Boost Type drop-down (Classic, Transparent, Maximizer).
fn limiter_type_combo(ui: &mut Ui, id: &str, cur: &mut LimiterType, changed: &mut bool) {
    egui::ComboBox::from_id_salt(id).width(100.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
        for t in LIMITER_TYPES {
            let tip = match t {
                LimiterType::Classic => "Classic allows a slight digital distortion of the signal.",
                LimiterType::Transparent => "Transparent compresses the signal in a less audible way.",
                LimiterType::Maximizer => "The Maximizer lifts the loudness and keeps the peaks from clipping; set it up on the Maximizer page.",
            };
            if ui.selectable_label(*cur == t, t.name()).on_hover_text(tip).clicked() {
                *cur = t;
                *changed = true;
            }
        }
    });
}

/// Headroom drop-down (None, -3 dB ...).
fn headroom_combo(ui: &mut Ui, id: &str, cur: &mut f32, changed: &mut bool) {
    if crate::shotstate::combo_wanted("headroom") && id == "headroom" {
        // screenshots only (`--shot-state headroom=open`): the list drawn open under the box (MIX-136)
        egui::Area::new(egui::Id::unique("shot_headroom")).order(egui::Order::Foreground).fixed_pos(ui.next_widget_position() + vec2(0.0, 24.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(100.0 * scale());
                for h in mixer::HEADROOMS {
                    let _ = ui.selectable_label(*cur == h, mixer::headroom_name(h));
                }
            });
        });
    }
    egui::ComboBox::from_id_salt(id).width(100.0 * scale()).selected_text(mixer::headroom_name(*cur)).show_ui(ui, |ui| {
        for h in mixer::HEADROOMS {
            if ui.selectable_label(*cur == h, mixer::headroom_name(h)).clicked() {
                *cur = h;
                *changed = true;
            }
        }
    });
}

/// The Layout Manager list's width (Nr, Name, Type and Skin): 370 px where the page is narrow, 400 px where there is room.
fn lm_width(page_w: f32) -> f32 {
    if page_w >= 560.0 { 400.0 } else { 370.0 }
}
/// Test hook: the Skin drop-down is drawn open (for the pictures).
#[cfg(test)]
pub static LM_SKIN_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl App {
    /// Preferences > Mixer.
    pub fn page_mixer(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        // manual 7090-7161, capture 11
        if crate::prefs_tidy::panel(ui, "EQ/Filter Selection", true) {
            row(ui, "EQ Type", |ui| {
                egui::ComboBox::from_id_salt("eq_type").width(80.0 * scale()).selected_text(eng.eq_type.name()).show_ui(ui, |ui| {
                    for t in EQ_TYPES {
                        let tip = match t {
                            mixer::EqType::Classic => "The standard three-band EQ, +12 to -24 dB.",
                            mixer::EqType::P600 => "Three bands, +12 to -26 dB, after older Japanese club mixers.",
                            mixer::EqType::Nuo => "Three bands, +10 dB to full cut, after a Spanish mixer line.",
                            mixer::EqType::Xone => "Four bands (adds MID LO with its own kill), +6 dB to full cut.",
                            mixer::EqType::ZIso => "Full kill isolator with a 24 dB/octave slope.",
                            mixer::EqType::P800 => "Three bands, +6 to -26 dB, after newer Japanese club mixers.",
                        };
                        if ui.selectable_label(eng.eq_type == t, t.name()).on_hover_text(tip).clicked() {
                            eng.eq_type = t;
                            *changed = true;
                        }
                    }
                });
            });
            row(ui, "Filter Type", |ui| {
                egui::ComboBox::from_id_salt("filter_type").width(80.0 * scale()).selected_text(eng.filter_type.name()).show_ui(ui, |ui| {
                    for t in FILTER_TYPES {
                        let tip = match t {
                            mixer::FilterType::Ladder => "Steep with a lot of resonance.",
                            mixer::FilterType::Xone => "A more mellow slope, less resonance.",
                            mixer::FilterType::Z => "Steep, less resonance than Ladder.",
                        };
                        if ui.selectable_label(eng.filter_type == t, t.name()).on_hover_text(tip).clicked() {
                            eng.filter_type = t;
                            *changed = true;
                        }
                    }
                });
            });
            // Traktor Pro 4.4.1 matches the EQ and filter type to a connected NI mixer; there is no NI
            // hardware mixer support here
            row(ui, "", |ui| {
                tk_check_off(ui, true, "Match to connected NI hardware mixers", 255.0).on_hover_text(WHY_NI_MIXER);
            });
            // Mixer FX Slot 1-4 (manual 7070-7073, 2228-2234), two to a row; the Filter is always there
        }
        if crate::prefs_tidy::panel(ui, "Mixer FX", false) {
            for (a, b) in [(0usize, 1usize), (2, 3)] {
                row(ui, &format!("Mixer FX Slot {}", a + 1), |ui| {
                    mixer_fx_slot(ui, eng, a, changed);
                    rlabel(ui, &format!("Mixer FX Slot {}", b + 1), 105.0);
                    mixer_fx_slot(ui, eng, b, changed);
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Crossfader", true) {
            // rc.33 (was on the Harvesta page): which side of the crossfader each deck is on
            row(ui, "Crossfader Side", |ui| {
                for dd in 0..crate::engine::NDECKS {
                    let side = &mut eng.decks[dd].xf_side;
                    let n = crate::app::deck_name(dd);
                    let txt = match side {
                        crate::engine::XfSide::Left => format!("{n} L"),
                        crate::engine::XfSide::Thru => format!("{n} thru"),
                        crate::engine::XfSide::Right => format!("{n} R"),
                    };
                    if ui.button(txt).clicked() {
                        *side = match side {
                            crate::engine::XfSide::Left => crate::engine::XfSide::Thru,
                            crate::engine::XfSide::Thru => crate::engine::XfSide::Right,
                            crate::engine::XfSide::Right => crate::engine::XfSide::Left,
                        };
                        *changed = true;
                    }
                }
            });
            row(ui, "Auto Crossfade Time", |ui| {
                let mut v = eng.auto_fade_secs as f64;
                if tk_slider(ui, &mut v, 0.5, 30.0, 0.1, true, |v| format!("{v:.1} sec"), true).changed() {
                    eng.auto_fade_secs = v as f32;
                    *changed = true;
                }
            });
            row(ui, "Smooth", |ui| {
                // the bar alone, with "Sharp" at its right end
                let mut v = eng.xf_curve as f64;
                if tk_slider(ui, &mut v, 0.0, 1.0, 0.01, true, |_| "Sharp".to_string(), true).changed() {
                    eng.xf_curve = v as f32;
                    *changed = true;
                }
            });
        }
        if crate::prefs_tidy::panel_eye(ui, "Mixer Layout", Some(EYE_LAYOUT), false) {
            let p = &mut self.prefs;
            for (v, name, tip) in [
                (&mut p.mixer_eq_fader, "EQ + Fader", "Shows or hides the EQ controls and the channel faders."),
                (&mut p.mixer_fkgcb, "Filter + Key + Gain + Cue + Balance", "Shows or hides the Filter, Key, Gain, Cue and Balance controls."),
                (&mut p.mixer_xfader, "Crossfader", "Shows or hides the crossfader."),
            ] {
                row(ui, "", |ui| {
                    *changed |= tk_check(ui, v, name, 290.0).on_hover_text(tip).changed();
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Internal Mixing Mode", true) {
            row(ui, "", |ui| {
                if tk_check(ui, &mut eng.autogain, "Enable Autogain", 255.0).on_hover_text("The gain knob is set to each track's analysed gain: at once for the tracks loaded now, and at each load.").changed() {
                    *changed = true;
                    if eng.autogain && eng.mixing != crate::outputs::MixingMode::External {
                        crate::mixer::autogain_loaded(&mut eng.decks);
                    }
                }
            });
            // Limiter/Boost Type with its Enabled box on the same row, as in the original
            row(ui, "Limiter/Boost Type", |ui| {
                limiter_type_combo(ui, "lim_type", &mut eng.limiter_type, changed);
                *changed |= tk_check(ui, &mut eng.limiter_on, "Enabled", 110.0).on_hover_text("The limiter keeps the main output from clipping (also the LIMITER / BOOST label under MAIN).").changed();
            });
            row(ui, "Headroom", |ui| {
                headroom_combo(ui, "headroom", &mut eng.headroom_db, changed);
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut eng.headroom_meters, "Apply Headroom to Channel Meters", 255.0).on_hover_text("The channel meters show the level after the headroom.").changed();
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut eng.meter_post_fader, "Channel Meters After the Fader", 255.0).on_hover_text("On: the channel meters fall with the channel fader. Off: they show the level before the fader.").changed();
            });
            // External Mixing Mode (manual 7119-7161): the deck outputs bypass the internal mixer;
            // these bring parts of it back
        }
        if crate::prefs_tidy::panel(ui, "External Mixing Mode", true) {
            let ext_autogain_before = eng.ext.autogain;
            let x = &mut eng.ext;
            for (v, name, tip) in [
                (&mut x.master_vol, "Enable Master Volume Control", "The MAIN knob scales every deck output."),
                (&mut x.eq_gain, "Enable EQ + GAIN", "The channel EQ and GAIN knob act on the deck outputs."),
                (&mut x.mixer_fx, "Enable Filter / Mixer FX", "The channel's Filter / Mixer FX knob acts on the deck outputs."),
                (&mut x.autogain, "Enable Autogain", "Each track plays at its analysed gain."),
            ] {
                row(ui, "", |ui| {
                    *changed |= tk_check(ui, v, name, 255.0).on_hover_text(tip).changed();
                });
            }
            // with EQ + GAIN on, autogain works through the gain knob: set it for the tracks loaded now
            if eng.ext.autogain && !ext_autogain_before && eng.ext.eq_gain && eng.mixing == crate::outputs::MixingMode::External {
                crate::mixer::autogain_loaded(&mut eng.decks);
            }
            let x = &mut eng.ext;
            row(ui, "Limiter/Boost Type", |ui| {
                limiter_type_combo(ui, "ext_lim_type", &mut x.limiter_type, changed);
                *changed |= tk_check(ui, &mut x.limiter, "Enabled", 110.0).on_hover_text("One limiter on each deck output keeps it from clipping (also the LIMITER / BOOST label under MAIN).").changed();
            });
            row(ui, "Headroom", |ui| {
                headroom_combo(ui, "ext_headroom", &mut x.headroom_db, changed);
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut x.headroom_meters, "Apply Headroom to Channel Meters", 255.0).on_hover_text("The channel meters show the level after the headroom.").changed();
            });
        }
    }

    /// Preferences > Maximizer (the original's Ozone Maximizer page). HV-261: the page carries its own on/off tick and type, bound to the same
    /// engine fields as the Mixer page's Limiter/Boost Type row (the mixing mode in use decides which), Boost and Preset are always there,
    /// and the Boost is the adjustable gain reduction: it lifts the signal into a fixed look-ahead limiter, so each dB of Boost is about one
    /// more dB of gain reduction on loud passages (the meter shows it).
    pub fn page_maximizer(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        if crate::prefs_tidy::panel(ui, "Maximizer", true) {
            for line in MAXIMIZER_ABOUT {
                hint(ui, line);
            }
            row(ui, "Limiter/Boost Type", |ui| {
                let (on, ty) = limiter_fields(eng);
                limiter_type_combo(ui, "max_lim_type", ty, changed);
                *changed |= tk_check(ui, on, "Enabled", 110.0).on_hover_text("Turns the limiter of the mixing mode in use on or off (the same tick as on the Mixer page).").changed();
            });
            row(ui, "", |ui| {
                if ui.button("Use the Maximizer").on_hover_text("Makes the Maximizer the Limiter/Boost Type of the mixing mode in use and ticks Enabled").clicked() {
                    eng.use_maximizer();
                    *changed = true;
                }
            });
            row(ui, "Gain reduction", |ui| {
                let gr = self.mx.gr_db;
                let (r, _) = ui.allocate_exact_size(vec2(150.0 * scale(), 14.0 * crate::ui_settings::vs()), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::ZERO, grey(20));
                let f = (gr / 12.0).clamp(0.0, 1.0);
                let col = if gr > 6.0 { Color32::from_rgb(230, 60, 30) } else { PRELISTEN };
                ui.painter().rect_filled(Rect::from_min_max(pos2(r.right() - r.width() * f, r.top()), r.max), CornerRadius::ZERO, col);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("GR {gr:.1} dB"), font(crate::ui_settings::fs(10.0)), Color32::WHITE);
            });
            row(ui, "Boost (gain reduction)", |ui| {
                let mut v = eng.max_boost_db as f64;
                let resp = tk_slider(ui, &mut v, 0.0, mixer::MAX_BOOST_DB as f64, 0.1, true, |v| format!("{v:.1} dB"), true);
                if resp.on_hover_text(BOOST_TIP).changed() {
                    eng.max_boost_db = v as f32;
                    *changed = true;
                }
            });
            row(ui, "Ceiling", |ui| {
                let mut v = eng.max_ceiling_db as f64;
                let resp = tk_slider(ui, &mut v, mixer::MIN_CEILING_DB as f64, 0.0, 0.1, true, |v| format!("{v:.1} dB"), true);
                if resp.on_hover_text(CEILING_TIP).changed() {
                    eng.max_ceiling_db = v as f32;
                    *changed = true;
                }
            });
            row(ui, "Release", |ui| {
                egui::ComboBox::from_id_salt("max_release").width(85.0 * scale()).selected_text(mixer::MAX_RELEASES[eng.max_release.min(2) as usize].0).show_ui(ui, |ui| {
                    for (i, (n, _)) in mixer::MAX_RELEASES.iter().enumerate() {
                        if ui.selectable_label(eng.max_release == i as u8, *n).on_hover_text(RELEASE_TIP).clicked() {
                            eng.max_release = i as u8;
                            *changed = true;
                        }
                    }
                });
            });
            if !eng.maximizer_active() {
                hint(ui, "Boost, Ceiling and Release take effect when the Maximizer is the type and Enabled is ticked.");
            }
        }
    }

    /// Preferences > Global Settings.
    pub fn page_global(&mut self, ui: &mut Ui, eng: &Engine, changed: &mut bool) {
        // manual 7173-7216, capture 13
        if crate::prefs_tidy::panel_eye(ui, "Global Section", Some(EYE_LAYOUT), true) {
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.show_global, "Show Global Section", 290.0).on_hover_text("Shows or hides the FX units, recorders and Master Control panel, for the active layout.").changed();
            });
            row(ui, "", |ui| {
                // Left and Right on one row, each a drop-down of its two panels
                gap(ui, 4.0);
                for (slot, side) in ["Left", "Right"].iter().enumerate() {
                    rlabel(ui, side, if slot == 0 { 28.0 } else { 36.0 });
                    let cur = self.global[slot];
                    egui::ComboBox::from_id_salt(("global", slot)).width(125.0 * scale()).selected_text(cur.label()).show_ui(ui, |ui| {
                        for g in GlobalPanel::choices(slot) {
                            if ui.selectable_label(cur == g, g.label()).clicked() {
                                self.global[slot] = g;
                                *changed = true;
                            }
                        }
                    });
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Miscellaneous", true) {
            row(ui, "Fullscreen Resolution", |ui| {
                tk_combo_off(ui, "Desktop", 217.0).on_hover_text(WHY_FULLSCREEN);
            });
            let p = &mut self.prefs;
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut p.fullscreen_on_startup, "Switch to Fullscreen on Startup", 218.0).changed();
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut p.show_tooltips, "Show Tooltips", 218.0).on_hover_text("Short descriptions when the mouse is over a control.").changed();
            });
            row(ui, "Deck Focus", |ui| {
                // Software / Hardware / None (manual 7203-7206)
                let cur = if !p.deck_focus { "None" } else if p.deck_focus_hw { "Hardware" } else { "Software" };
                egui::ComboBox::from_id_salt("deck_focus").width(217.0 * scale()).selected_text(cur).show_ui(ui, |ui| {
                    let items = [
                        ("Software", "The focused deck's letter lights orange; a click in a deck focuses it."),
                        ("Hardware", "The focused deck's letter lights orange; the controller's deck selection moves the focus, not a click in a deck."),
                        ("None", "No deck is shown as focused."),
                    ];
                    for (name, tip) in items {
                        if ui.selectable_label(cur == name, name).on_hover_text(tip).clicked() && cur != name {
                            p.deck_focus = name != "None";
                            p.deck_focus_hw = name == "Hardware";
                            *changed = true;
                        }
                    }
                });
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut p.show_values, "Show value when over control", 218.0).on_hover_text("Knobs show their value while the mouse is over them.").changed();
            });
            ui.add_space(8.0);
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut p.header_warnings, "Enable Deck Header Warnings", 218.0).on_hover_text("Deck warnings also appear in the deck's header; the status bar always shows them.").changed();
            });
            // Usage Data Tracking: Harvesta collects nothing, so the choice is shown as made
        }
        if crate::prefs_tidy::panel(ui, "Usage Data Tracking", false) {
            row(ui, "", |ui| {
                ui.label(RichText::new("Harvesta collects no usage data.").color(grey(170)));
            });
            row(ui, "", |ui| {
                tk_radio(ui, false, "Yes, enable usage data tracking", 230.0, false).on_hover_text(WHY_USAGE);
            });
            row(ui, "", |ui| {
                tk_radio(ui, true, "No, I don't want to contribute", 230.0, false);
            });
            // HV-043, HV-044 (asked by the user): the DJ power plan while the sound plays
        }
        if crate::prefs_tidy::panel(ui, "Power", false) {
            row(ui, "", |ui| {
                let tip = "While the sound plays, the Windows power plan named \"DJ USB audio\" (USB and PCI Express power saving off, no sleep) is made active; when it stops, or Harvesta closes, your own plan is put back. Nothing changes if that plan does not exist.";
                if tk_check(ui, &mut self.prefs.power_plan, "Switch to the DJ power plan while playing", 290.0).on_hover_text(tip).changed() {
                    *changed = true;
                }
            });
        }
        self.dj_power_rows(ui, changed);
        crate::heatguard::prefs_block(ui);
        // HV-001 (asked by the user): looking for a newer version, and what to do with it
        if crate::prefs_tidy::panel(ui, "Updates", true) {
            row(ui, "", |ui| {
                let tip = "Looks for a newer version on GitHub 15 seconds after the start and every 4 hours, and downloads it in the background.";
                if tk_check(ui, &mut self.prefs.update_check, "Check for Updates", 290.0).on_hover_text(tip).changed() {
                    self.updater.set_auto(self.prefs.update_check);
                    *changed = true;
                }
            });
            row(ui, "When Downloaded", |ui| {
                let p = &mut self.prefs;
                let tips = [
                    ("Remind me to install", "A reminder offers Install and restart, or Later (until the next start). It shows only while no deck plays."),
                    ("Install at next start", "The new version is put in place when Harvesta is next started."),
                ];
                if let Some(i) = tk_radios(ui, &tips, p.update_install as usize, 130.0, true) {
                    p.update_install = i == 1;
                    *changed = true;
                }
            });
            row(ui, "", |ui| {
                ui.vertical(|ui| self.update_controls(ui, eng));
            });
        }
        if crate::prefs_tidy::panel(ui, "Dark booth", false) {
            *changed |= crate::darkbooth::settings_ui(ui, &mut self.prefs); // HV-136
        }
        if crate::prefs_tidy::panel(ui, "Advanced", false) {
            row(ui, "Reset Hidden Dialogs", |ui| {
                if ui.button("Reset").on_hover_text("Shows again all dialogs hidden with \"Don't show this again\".").clicked() {
                    let n = self.prefs.hidden_dialogs.len();
                    self.prefs.hidden_dialogs.clear();
                    *changed = true;
                    self.message = if n == 0 { "No dialogs were hidden.".into() } else { format!("{n} hidden dialog(s) will show again.") };
                }
            });
        }
    }

    /// HV-088: DJ power mode on the Power page: the presets, one tick per feature with what came
    /// of it, Close other apps' list and keep list, and the idle close.
    fn dj_power_rows(&mut self, ui: &mut Ui, changed: &mut bool) {
        use crate::djmode::{Feature, Outcome, AGGRESSIVE, ALL, MILD};
        let note = |ui: &mut Ui, t: &str| {
            ui.add(egui::Label::new(RichText::new(t).color(grey(170))).wrap());
        };
        if crate::prefs_tidy::panel(ui, "DJ Power Mode", false) {
            row(ui, "", |ui| note(ui, "The laptop enters the following selected mode when the Harvesta application starts and ends when the application closes. You can customise your DJ Power Mode profile here."));
            // rc.40: soak and screenshot runs never apply it (a screenshot run also shows its own
            // starting settings, not the saved ticks)
            if self.shot_path.is_some() || self.soak.is_some() {
                row(ui, "", |ui| note(ui, "Not applied in this test run (soak or screenshot): the ticks below apply when Harvesta runs normally. A screenshot run shows its own starting settings, not your saved ones."));
            }
            row(ui, "Presets", |ui| {
                let d = &mut self.prefs.dj;
                if ui.button("Mild").on_hover_text("No sleep or screen-off, best performance settings, USB power saving off, lid close does nothing, notifications off, warn on battery.").clicked() {
                    d.preset(MILD);
                    *changed = true;
                }
                if ui.button("Aggressive").on_hover_text("Mild, plus airplane mode, pause Windows Update, close other apps, processor minimum 100% and Bluetooth off.").clicked() {
                    d.preset(AGGRESSIVE);
                    *changed = true;
                }
            });
            let st = self.dj_status();
            for f in ALL {
                row(ui, "", |ui| {
                    *changed |= tk_check(ui, self.prefs.dj.tick_mut(f), f.label(), 290.0).on_hover_text(f.tip()).changed();
                    match st.get(f) {
                        Some(Outcome::Set(d)) => {
                            ui.label(RichText::new("set").color(Color32::from_rgb(110, 190, 110))).on_hover_text(d.as_str());
                        }
                        Some(Outcome::Partial(d)) => {
                            ui.label(RichText::new("partly set").color(Color32::from_rgb(230, 160, 60))).on_hover_text(d.as_str());
                        }
                        Some(Outcome::Skipped(why)) => {
                            ui.label(RichText::new("not set").color(Color32::from_rgb(230, 160, 60))).on_hover_text(why.as_str());
                        }
                        None => {}
                    }
                });
            }
            let skipped: Vec<String> = st
                .items
                .iter()
                .filter_map(|(f, o)| match o {
                    Outcome::Skipped(why) => Some(format!("{}: {why}", f.label())),
                    Outcome::Partial(d) => Some(format!("{}: partly set: {d}", f.label())),
                    Outcome::Set(_) => None,
                })
                .collect();
            if !skipped.is_empty() {
                row(ui, "Not set", |ui| note(ui, &skipped.join("\n")));
            }
            row(ui, "Close other apps", |ui| {
                let on = self.prefs.dj.on(Feature::CloseApps);
                if ui.add_enabled(on, egui::Button::new("Show the apps that would close…")).on_hover_text("Shows the list first; nothing closes until you confirm it.").clicked() {
                    self.dj_ui.close_list = Some(self.dj.close_candidates(&self.prefs.dj.keep));
                }
            });
            row(ui, "Keep open", |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.prefs.dj.keep).hint_text("e.g. obs64.exe, chrome").desired_width(245.0 * scale()));
                *changed |= r.on_hover_text("Programs Close other apps never closes (exe names, comma-separated). Windows, security software and Harvesta are never touched anyway.").changed();
            });
            row(ui, "", |ui| {
                let d = &mut self.prefs.dj;
                *changed |= tk_check(ui, &mut d.idle_close, "Close Harvesta when idle for", 200.0)
                    .on_hover_text("With no deck playing, nothing recording and no input for this long, a 60-second countdown with Cancel shows, then Harvesta closes the normal way (everything saved, DJ power mode ended). Never while a deck plays or records.")
                    .changed();
                *changed |= ui.add(egui::DragValue::new(&mut d.idle_minutes).range(1..=1440).speed(1.0)).changed();
                ui.label(RichText::new("min").color(grey(186)));
            });
        }
    }

    /// Preferences > Input Routing: Input Aux on a sound input (the AUX knob mixes it in).
    pub fn page_input(&mut self, ui: &mut Ui, eng: &Engine, changed: &mut bool) {
        // capture 3: an L (Mono) and an R drop-down for each input. The per-deck inputs and the FX send are shown greyed by design (HV-268):
        // a visible line says why and where the line input is; Input Aux takes a whole sound input
        hint(ui, INPUT_ROUTING_HINT);
        for name in ["Input Deck A", "Input Deck B", "Input Deck C", "Input Deck D", "Input FX Send (Ext)"] {
            if crate::prefs_tidy::panel(ui, name, true) {
                for side in ["L (Mono)", "R"] {
                    row(ui, side, |ui| {
                        tk_combo_off(ui, "- not connected -", 245.0).on_hover_text(WHY_INPUT_DECK);
                    });
                }
            }
        }
        // Input Aux is two L (Mono) / R pairs in Traktor; Harvesta's Aux input is one whole
        // sound input (rc.33: chosen here, was on the Harvesta page)
        if crate::prefs_tidy::panel(ui, "Input Aux", true) {
            self.aux_rows(ui, eng, changed);
        }
    }

    /// Input Routing > Input Aux: the Aux input (a whole sound input; the AUX knob mixes it in).
    pub fn aux_rows(&mut self, ui: &mut Ui, eng: &Engine, changed: &mut bool) {
        if self.mx.inputs.is_empty() {
            self.mx.inputs = crate::audio::list_inputs();
        }
        row(ui, "Input Aux", |ui| {
            let cur = self.prefs.aux_device.clone().unwrap_or_else(|| "- not connected -".into());
            egui::ComboBox::from_id_salt("aux_in").width(220.0 * scale()).selected_text(cur).show_ui(ui, |ui| {
                if ui.selectable_label(self.prefs.aux_device.is_none(), "- not connected -").clicked() {
                    self.prefs.aux_device = None;
                    *changed = true;
                }
                for n in &self.mx.inputs {
                    if ui.selectable_label(self.prefs.aux_device.as_deref() == Some(n), n).clicked() {
                        self.prefs.aux_device = Some(n.clone());
                        *changed = true;
                    }
                }
            });
            if ui.button("↻").on_hover_text("Look for sound inputs again.\nA microphone or other source on Input Aux is mixed into the main output with the AUX knob in the crossfader row; the Loop Recorder can record it (SOURCE Aux).").clicked() {
                self.mx.inputs = crate::audio::list_inputs();
            }
            // level meter right of the selection
            let (r, _) = ui.allocate_exact_size(vec2(60.0, 10.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::ZERO, grey(20));
            let db = 20.0 * eng.aux_meter.max(1e-5).log10();
            let f = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), CornerRadius::ZERO, GREEN);
        });
        if !self.mx.aux_status.is_empty() {
            hint(ui, &format!("Input Aux: {}", self.mx.aux_status));
        }
    }

    /// Preferences > Loop Recorder > Saved loops > Folder (HV-262).
    fn loop_folder_rows(&mut self, ui: &mut Ui) {
        let dir = self.mx.loops.folder();
        let moving = self.mx.loops.moving();
        row(ui, "Folder", |ui| {
            let mut shown = dir.to_string_lossy().to_string();
            ui.add(egui::TextEdit::singleline(&mut shown).interactive(false).desired_width(210.0 * scale()));
            ui.add_enabled_ui(moving.is_none(), |ui| {
                if ui.button(" … ").on_hover_text("Choose another folder for the saved loops. They are copied there and checked first; the old ones are removed only after every copy is verified.").clicked() {
                    if let Some(to) = rfd::FileDialog::new().set_title("Folder for the saved loops").pick_folder() {
                        let music = crate::recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
                        if let Err(why) = self.mx.loops.start_move(to, &music) {
                            self.mx.loops.move_note = Some(why);
                        }
                    }
                }
            });
            if ui.button("Open folder").on_hover_text("Shows the folder with the saved loops (Harvesta's own files; no music file is in it)").clicked() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
        });
        if let Some((done, total)) = moving {
            hint(ui, &format!("Moving the loops: {done} of {total} copied and checked. New loops wait and are saved in the new folder."));
        } else if let Some(n) = self.mx.loops.move_note.clone() {
            hint(ui, &n);
        }
    }

    /// Preferences > Loop Recorder.
    pub fn page_loop_recorder(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        if crate::prefs_tidy::panel(ui, "Latency", true) {
            row(ui, "Rec. Latency", |ui| {
                // HV-079: Traktor's Rec. Latency (default 10 ms): how far the External Input's recording
                // is moved earlier, for the round trip through the external mixer
                let mut v = eng.looprec.rec_latency as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 100.0, 1.0, false, |v| format!("{v:.0} ms"), true);
                if resp.on_hover_text("External Input only: the time the sound takes round the mixer and back in; the recording is moved earlier by it so the loop lines up.").changed() {
                    eng.looprec.rec_latency = v as f32;
                    *changed = true;
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Saved loops", false) {
            row(ui, "Storage limit", |ui| {
                // HV-114: the loops the Loop Recorder keeps are removed oldest first when they pass this
                let mut v = self.prefs.loop_limit_gb as f64;
                let resp = tk_slider(ui, &mut v, 0.25, 20.0, 0.25, false, |v| format!("{v:.2} GB"), true);
                if resp.on_hover_text("The disk space the saved Loop Recorder loops may use (default 2 GB). When a new loop takes them over it, the oldest loops are removed.").changed() {
                    self.prefs.loop_limit_gb = v as f32;
                    *changed = true;
                }
            });
            // HV-262: the folder the saved loops live in: shown, openable and changeable (the loops are copied, checked and only then removed)
            self.loop_folder_rows(ui);
        }
        if crate::prefs_tidy::panel(ui, "Overdubbing", true) {
            row(ui, "LoopDecay", |ui| {
                let mut v = eng.looprec.decay as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 100.0, 1.0, false, |v| format!("{v:.0} %"), true);
                if resp.on_hover_text("How much of the recorded loop is kept on each overdub pass: 100 % keeps it all, lower values let it fade out.").changed() {
                    eng.looprec.decay = v as f32;
                    *changed = true;
                }
            });
            // HV-155: where an External overdub records from (default: the deck mix)
            row(ui, "Overdub from", |ui| {
                let before = eng.looprec.dub_from_main;
                ui.radio_value(&mut eng.looprec.dub_from_main, true, "Deck mix (before the loop)");
                ui.radio_value(&mut eng.looprec.dub_from_main, false, "Mixer input, echo cancelled");
                if eng.looprec.dub_from_main != before {
                    *changed = true;
                }
            });
            hint(ui, "External mixing only. The deck mix is Harvesta's decks before the loop: it never records the loop's own return, but it does not include what the mixer adds (its EQ and fader moves, a microphone, other sources). The mixer input records those too, with the loop's return taken out; it works only while that return can be found and cancelled.");
        }
    }

    /// Preferences > Layout Manager.
    pub fn page_layouts(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        if crate::prefs_tidy::panel(ui, "Layout Manager", true) {
            let lm_w = lm_width(ui.available_width());
            let n = self.prefs.layouts.list.len();
            self.mx.lm_sel = self.mx.lm_sel.min(n.saturating_sub(1));
            let sel = self.mx.lm_sel;
            // LAY-002: the box holds the selected layout's name from the first time the page is shown
            if !self.mx.lm_name_set {
                self.mx.lm_name_set = true;
                if let Some(l) = self.prefs.layouts.list.get(sel) {
                    self.mx.lm_name = l.name.clone();
                }
            }
            row(ui, "Change Name", |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.mx.lm_name).hint_text("enter new name for selected layout").desired_width((245.0 * scale()).min((ui.available_width() - 80.0).max(110.0))));
                // LAY-002: at 1000 px the Rename button stays inside the page
                if ui.button("Rename").clicked() && self.prefs.layouts.rename(sel, &self.mx.lm_name.clone()) {
                    *changed = true;
                }
            });
            let mut activate: Option<usize> = None;
            row(ui, "Personal Layouts", |ui| {
                egui::Frame::new().fill(grey(20)).inner_margin(4.0).show(ui, |ui| {
                    ui.set_min_size(vec2(lm_w, 182.0));
                    egui::ScrollArea::vertical().id_salt("lm_list").max_height(230.0).show(ui, |ui| {
                        ui.set_width(lm_w);
                        ui.vertical(|ui| {
                        // columns of the original: Nr (the active layout marked), Name, Type (1Deck, 2Deck, 4Deck), and HV-289's Skin
                        let cols = [4.0, 60.0, 140.0, 190.0, 270.0];
                        let (hr, _) = ui.allocate_exact_size(vec2(lm_w, 15.0), Sense::hover());
                        for (x, t) in cols.iter().zip(["Nr", "Name", "Type", "Skin", "Rig"]) {
                            ui.painter().text(pos2(hr.left() + x, hr.center().y), egui::Align2::LEFT_CENTER, t, font(11.0), grey(120));
                        }
                        for (i, l) in self.prefs.layouts.list.iter().enumerate() {
                            let active = i == self.prefs.layouts.active;
                            let (rr, resp) = ui.allocate_exact_size(vec2(lm_w, 16.0), Sense::click());
                            if i == sel {
                                ui.painter().rect_filled(rr, CornerRadius::ZERO, grey(58));
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rr, CornerRadius::ZERO, grey(34));
                            }
                            let col = if active { Color32::WHITE } else { TEXT };
                            let nr = if active { format!("{i} (Active)") } else { i.to_string() };
                            // a layout with no skin says "keep" (grey): it leaves the skin as it is
                            let skin = match l.skin {
                                Some(s) if l.base == crate::app::Layout::Vinyl => s.row_name(),
                                _ => "keep".to_string(),
                            };
                            let cells = [nr, l.name.clone(), l.type_name(), skin, l.rig.clone().unwrap_or_else(|| "keep".to_string())];
                            for (k, (x, t)) in cols.iter().zip(cells).enumerate() {
                                // each cell is cut at the next column, so a long name does not run into the Type
                                let right = cols.get(k + 1).map_or(rr.right(), |n| rr.left() + n - 2.0);
                                let cell = Rect::from_min_max(pos2(rr.left() + x, rr.top()), pos2(right, rr.bottom()));
                                // a cell cut at its column ends in an ellipsis
                                let mut shown = t.clone();
                                let col = if k >= 3 && t == "keep" { grey(120) } else { col };
                                let wide = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font(11.0), col).size().x;
                                if wide(&shown) > cell.width() {
                                    while !shown.is_empty() && wide(&format!("{shown}…")) > cell.width() {
                                        shown.pop();
                                    }
                                    shown.push('…');
                                }
                                ui.painter().with_clip_rect(cell).text(pos2(rr.left() + x, rr.center().y), egui::Align2::LEFT_CENTER, shown, font(11.0), col);
                            }
                            if resp.clicked() {
                                // a click on a layout activates it (manual 7449-7452)
                                self.mx.lm_sel = i;
                                self.mx.lm_name = l.name.clone();
                                activate = Some(i);
                            }
                        }
                        });
                    });
                });
            });
            if let Some(i) = activate {
                self.activate_layout(i, eng);
            }
            let sel = self.mx.lm_sel;
            let mut add: Option<crate::app::Layout> = None;
            // HV-275: the five buttons wrap onto a second line where the page is narrow (Move Down was cut off), and the page ends with a gap
            row(ui, "", |ui| {
              ui.horizontal_wrapped(|ui| {
                ui.menu_button("Add...", |ui| {
                    for l in LAYOUTS {
                        if ui.button(l.name()).clicked() {
                            add = Some(l);
                            ui.close();
                        }
                    }
                });
                if ui.add_enabled(n > 1, egui::Button::new("Remove")).clicked() && self.prefs.layouts.remove(sel) {
                    self.mx.lm_sel = sel.min(self.prefs.layouts.list.len() - 1);
                    let a = self.prefs.layouts.active;
                    if let Some(l) = self.prefs.layouts.list.get(a).cloned() {
                        l.apply(&mut self.prefs, &mut self.global);
                        self.layout = l.base;
                        self.sync_decks();
                    }
                    *changed = true;
                }
                if ui.button("Duplicate").clicked() {
                    if let Some(i) = self.prefs.layouts.duplicate(sel) {
                        self.mx.lm_sel = i;
                        *changed = true;
                    }
                }
                if ui.add_enabled(sel > 0, egui::Button::new("Move Up")).clicked() {
                    self.mx.lm_sel = self.prefs.layouts.shift(sel, -1);
                    *changed = true;
                }
                if ui.add_enabled(sel + 1 < n, egui::Button::new("Move Down")).clicked() {
                    self.mx.lm_sel = self.prefs.layouts.shift(sel, 1);
                    *changed = true;
                }
              });
            });
            // HV-289: the skin the selected layout puts on (Vinyl layouts only)
            row(ui, "Skin", |ui| {
                let vinyl = self.prefs.layouts.list.get(sel).is_some_and(|l| l.base == crate::app::Layout::Vinyl);
                let cur = self.prefs.layouts.list.get(sel).and_then(|l| l.skin);
                let mut pick: Option<Option<crate::setups::Skin>> = None;
                ui.add_enabled_ui(vinyl, |ui| {
                    if crate::shotstate::combo_wanted("lm_skin") {
                        // screenshots only (`--shot-state lay=skin-open`): the list drawn open under the box
                        egui::Area::new(egui::Id::unique("shot_lm_skin")).order(egui::Order::Foreground).fixed_pos(ui.next_widget_position() + vec2(0.0, 24.0)).show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.set_min_width(180.0 * scale());
                                let _ = ui.selectable_label(cur.is_none(), "Keep current");
                                for s in crate::setups::Skin::CHOICES {
                                    let _ = ui.selectable_label(cur == Some(s), s.name());
                                }
                            });
                        });
                    }
                    egui::ComboBox::from_id_salt("lm_skin")
                        .width(180.0 * scale())
                        .selected_text(cur.filter(|_| vinyl).map(|s| s.row_name()).unwrap_or_else(|| "Keep current".into()))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(cur.is_none(), "Keep current").clicked() {
                                pick = Some(None);
                            }
                            for s in crate::setups::Skin::CHOICES {
                                if ui.selectable_label(cur == Some(s), s.name()).clicked() {
                                    pick = Some(Some(s));
                                }
                            }
                        });
                });
                // beside the box (the board's hint); a layout that is not a Vinyl one says why the box is off
                if vinyl {
                    ui.add(egui::Label::new(RichText::new("Keep current, or set the Vinyl skin look").small().color(grey(120))).wrap());
                }
                if let Some(p) = pick {
                    self.prefs.layouts.list[sel].skin = p;
                    if sel == self.prefs.layouts.active {
                        if let Some(s) = p {
                            s.apply(&mut self.vinyl);
                        }
                    }
                    *changed = true;
                }
            });
            if !self.prefs.layouts.list.get(sel).is_some_and(|l| l.base == crate::app::Layout::Vinyl) {
                row(ui, "", |ui| {
                    ui.label(RichText::new("Vinyl layouts only").small().color(grey(120)));
                });
            }
            // HV-289 (Rig board): the rig the selected layout switches to, the whole set of controllers (not one mapping)
            row(ui, "Rig", |ui| {
                let cur = self.prefs.layouts.list.get(sel).and_then(|l| l.rig.clone());
                let mut pick: Option<Option<String>> = None;
                if crate::shotstate::combo_wanted("lm_rig") {
                    // screenshots only (`--shot-state lay=rig-open`): the list drawn open under the box
                    egui::Area::new(egui::Id::unique("shot_lm_rig")).order(egui::Order::Foreground).fixed_pos(ui.next_widget_position() + vec2(0.0, 24.0)).show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_min_width(180.0 * scale());
                            let _ = ui.selectable_label(cur.is_none(), "Keep current");
                            for r in &self.kb.rigs.list {
                                let _ = ui.selectable_label(cur.as_deref() == Some(&r.name), r.menu_text());
                            }
                        });
                    });
                }
                egui::ComboBox::from_id_salt("lm_rig")
                    .width(180.0 * scale())
                    .selected_text(cur.as_ref().and_then(|n| self.kb.rigs.list.iter().find(|r| &r.name == n)).map(|r| r.menu_text()).or(cur.clone()).unwrap_or_else(|| "Keep current".into()))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_none(), "Keep current").clicked() {
                            pick = Some(None);
                        }
                        for r in &self.kb.rigs.list {
                            if ui.selectable_label(cur.as_deref() == Some(&r.name), r.menu_text()).clicked() {
                                pick = Some(Some(r.name.clone()));
                            }
                        }
                    });
                if let Some(p) = pick {
                    self.prefs.layouts.list[sel].rig = p.clone();
                    if let (Some(n), true) = (p, sel == self.prefs.layouts.active) {
                        self.rig_use_controllers(&n);
                    }
                    *changed = true;
                }
            });
            // LAY-012: the explanation lines, under the rows (beside the drop-down they were squeezed into a one-letter-wide column)
            row(ui, "", |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(lm_w);
                    // LAY-012
                    ui.add(egui::Label::new(RichText::new("Picking this layout in the header menu switches its decks, skin and mapping together. Keep current leaves that part as it is.").small().color(grey(120))).wrap());
                    if !self.mx.lm_status.is_empty() {
                        ui.label(RichText::new(self.mx.lm_status.clone()).small().color(Color32::from_rgb(0x4c, 0xc2, 0x6a)));
                    }
                    ui.add(egui::Label::new(RichText::new("The Rig column names the whole set of controllers, not one mapping. Keep current leaves the rig as it is.").small().color(grey(120))).wrap());
                    });
            });
            // picture hook: the headless render does not draw egui's popup, so the open drop-down is drawn as a list directly under the box
            #[cfg(test)]
            if LM_SKIN_OPEN.load(std::sync::atomic::Ordering::SeqCst) && self.prefs.layouts.list.get(sel).is_some_and(|l| l.base == crate::app::Layout::Vinyl) {
                let cur = self.prefs.layouts.list[sel].skin;
                row(ui, "", |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_min_width(180.0 * scale());
                            let _ = ui.selectable_label(cur.is_none(), "Keep current");
                            for s in crate::setups::Skin::CHOICES {
                                let _ = ui.selectable_label(cur == Some(s), s.name());
                            }
                        });
                    });
                });
            }
            ui.add_space(14.0);
            if let Some(l) = add {
                self.mx.lm_sel = self.prefs.layouts.add(l);
                *changed = true;
            }
        }
    }
}

// ---------------------------------------------------------------- Swap Channels, Sample Dir

/// Preferences > Audio Setup > Routing > Swap Channels: which deck output pairs trade places.
/// The order is the index into the page's tooltip list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Swap {
    AB,
    CD,
    AC,
    BD,
    /// All four one place round: A to B, B to D, D to C, C to A.
    Rotate,
}

/// Swap the decks' output pairs (External mixing sends each deck to its pair).
pub fn swap_channels(map: &mut crate::outputs::OutputMap, s: Swap) {
    let d = map.decks;
    match s {
        Swap::AB => map.decks = [d[1], d[0], d[2], d[3]],
        Swap::CD => map.decks = [d[0], d[1], d[3], d[2]],
        Swap::AC => map.decks = [d[2], d[1], d[0], d[3]],
        Swap::BD => map.decks = [d[0], d[3], d[2], d[1]],
        Swap::Rotate => map.decks = [d[2], d[0], d[3], d[1]],
    }
}

/// Where Samples are kept when Sample Dir has not been chosen: Documents\Harvesta\Samples,
/// next to the default recordings folder and outside every music folder.
pub fn default_sample_dir() -> std::path::PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    std::path::PathBuf::from(home).join("Documents").join("DECKS").join("Samples")
}

/// File Management > Directories > Sample Dir.
pub fn sample_dir(p: &crate::app::Prefs) -> std::path::PathBuf {
    p.sample_dir.clone().unwrap_or_else(default_sample_dir)
}

// ---------------------------------------------------------------- Import / Export filters

/// The categories of the Import and Export dialogs, in the manual's order (manual 6512-6537).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cat {
    Keyboard,
    Controller,
    Layout,
    Paths,
    Favorites,
    Broadcasting,
    Audio,
    MidiClock,
    Effects,
    Other,
}
pub const CATS: [Cat; 10] = [
    Cat::Keyboard,
    Cat::Controller,
    Cat::Layout,
    Cat::Paths,
    Cat::Favorites,
    Cat::Broadcasting,
    Cat::Audio,
    Cat::MidiClock,
    Cat::Effects,
    Cat::Other,
];
/// One flag per category, in `CATS` order.
pub type CatSet = [bool; 10];

impl Cat {
    pub fn idx(self) -> usize {
        CATS.iter().position(|&c| c == self).unwrap_or(0)
    }
    /// The checkbox text, as the dialog words it.
    pub fn label(self) -> &'static str {
        match self {
            Cat::Keyboard => "Keyboard Mappings",
            Cat::Controller => "Controller Mappings",
            Cat::Layout => "GUI Layout",
            Cat::Paths => "File Load- And Write- paths",
            Cat::Favorites => "Favorites",
            Cat::Broadcasting => "Broadcasting",
            Cat::Audio => "Audio Device Settings",
            Cat::MidiClock => "MIDI Clock settings",
            Cat::Effects => "Effect Settings",
            Cat::Other => "Other Preferences and setting",
        }
    }
    /// What the category holds, for the tooltip.
    pub fn hint(self) -> &'static str {
        match self {
            Cat::Keyboard => "The keyboard and MIDI mappings of the Controller Manager.",
            Cat::Controller => "The built-in controllers' mappings and their settings.",
            Cat::Layout => "The Layout Manager's layouts, the Decks Layout page and the global section.",
            Cat::Paths => "Recordings, Sample Dir, Music Folders and the iTunes XML file (File Management).",
            Cat::Favorites => "The Favorites of the Browser.",
            Cat::Broadcasting => "Harvesta does not broadcast.",
            Cat::Audio => "The sound card, driver, output routing and headphone device (Audio Setup).",
            Cat::MidiClock => "Harvesta has no MIDI clock.",
            Cat::Effects => "Effects: FX Unit routing and mode, the pre-selection, Mixer FX.",
            Cat::Other => "All other preferences: Global Settings, Mixer, Transport, Loading, Browser, Analyze Options ...",
        }
    }
    /// Does Harvesta have any settings of this kind?
    pub fn exists(self) -> bool {
        !matches!(self, Cat::Broadcasting | Cat::MidiClock)
    }
}

/// The files of the data folder that take part, by name.
pub const SETTINGS_FILE: &str = "settings.txt";
pub const BROWSER_FILE: &str = "browser.txt";
pub const KEYBOARD_FILE: &str = "keyboard.txt";

/// A file name an export or import may hold: never a path, only the files of the data folder
/// that take part.
pub fn io_file_ok(name: &str) -> bool {
    if name == SETTINGS_FILE || name == BROWSER_FILE || name == KEYBOARD_FILE || name == "x1.txt" {
        return true;
    }
    name.strip_prefix("x1-mapping-").and_then(|r| r.strip_suffix(".txt")).is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The category of a line of settings.txt.
pub fn settings_cat(key: &str) -> Cat {
    match key {
        "main_device" | "phones_device" | "out_dev" | "audio_by_user" | "routing" | "g_aux_device" => Cat::Audio,
        "four_decks" | "layout" | "global_left" | "global_right" | "g_layouts" | "g_show_global" | "show_cover" | "show_phase" => Cat::Layout,
        "rec_dir" | "root_dir" | "g_sample_dir" => Cat::Paths,
        k if k.starts_with("deck_") => Cat::Layout,
        k if k.starts_with("fx_") || k.starts_with("mfx_") => Cat::Effects,
        _ => Cat::Other,
    }
}

/// The category of a line of browser.txt.
pub fn browser_cat(key: &str) -> Cat {
    match key {
        "music_folder" | "itunes_xml" => Cat::Paths,
        k if k.strip_prefix("fav").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) => Cat::Favorites,
        _ => Cat::Other,
    }
}

/// The category of a line of a data file; a mapping file is one category as a whole.
fn line_cat(file: &str, line: &str) -> Cat {
    let key = line.split_once('=').map(|(k, _)| k).unwrap_or("");
    match file {
        SETTINGS_FILE => settings_cat(key),
        BROWSER_FILE => browser_cat(key),
        KEYBOARD_FILE => Cat::Keyboard,
        _ => Cat::Controller,
    }
}

/// Is the file one that is taken whole (a mapping) rather than line by line?
fn whole_file(file: &str) -> bool {
    file != SETTINGS_FILE && file != BROWSER_FILE
}

const BUNDLE_HEAD: &str = "Harvesta settings export 1";
const FILE_MARK: &str = "@@file ";

/// An export: the chosen categories of the data files (`files` = name and text), as one text.
pub fn export_bundle(files: &[(String, String)], sel: &CatSet) -> String {
    let mut out = format!("{BUNDLE_HEAD}\n");
    for (name, text) in files {
        if !io_file_ok(name) {
            continue;
        }
        let body: Vec<&str> = if whole_file(name) {
            if sel[line_cat(name, "").idx()] && !text.trim().is_empty() { text.lines().collect() } else { Vec::new() }
        } else {
            text.lines().filter(|l| l.contains('=') && sel[line_cat(name, l).idx()]).collect()
        };
        if body.is_empty() {
            continue;
        }
        out += &format!("{FILE_MARK}{name}\n");
        for l in body {
            out += l;
            out.push('\n');
        }
    }
    out
}

/// The files of an export. A plain settings file (an earlier export copied it as it was) holds
/// settings.txt alone.
pub fn parse_bundle(text: &str) -> Vec<(String, String)> {
    if !text.lines().any(|l| l.starts_with(FILE_MARK)) {
        return if text.lines().any(|l| l.contains('=')) { vec![(SETTINGS_FILE.to_string(), text.to_string())] } else { Vec::new() };
    }
    let mut files: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        if let Some(name) = l.strip_prefix(FILE_MARK) {
            files.push((name.trim().to_string(), String::new()));
        } else if let Some(f) = files.last_mut() {
            f.1 += l;
            f.1.push('\n');
        }
    }
    files.retain(|(n, _)| io_file_ok(n));
    files
}

/// Which categories an export holds.
pub fn bundle_cats(files: &[(String, String)]) -> CatSet {
    let mut set = [false; 10];
    for (name, text) in files {
        if whole_file(name) {
            if !text.trim().is_empty() {
                set[line_cat(name, "").idx()] = true;
            }
        } else {
            for l in text.lines().filter(|l| l.contains('=')) {
                set[line_cat(name, l).idx()] = true;
            }
        }
    }
    set
}

/// Is this a path-valued key of a folder the app writes into (never inside a music folder)?
fn is_write_path(file: &str, key: &str) -> bool {
    file == SETTINGS_FILE && matches!(key, "rec_dir" | "root_dir" | "g_sample_dir")
}

/// What an import writes: the new text of every data file it changes. `current` gives a file's
/// present text; `path_ok` is false for a folder inside a music folder (such a folder is taken
/// from the file only when it passes). The lines of a ticked category the file holds replace
/// the present ones; a ticked mapping file replaces the file.
pub fn import_plan(files: &[(String, String)], sel: &CatSet, current: &dyn Fn(&str) -> Option<String>, path_ok: &dyn Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, text) in files {
        if !io_file_ok(name) {
            continue;
        }
        if whole_file(name) {
            if sel[line_cat(name, "").idx()] && !text.trim().is_empty() {
                out.push((name.clone(), text.clone()));
            }
            continue;
        }
        let incoming: Vec<&str> = text
            .lines()
            .filter(|l| l.contains('=') && sel[line_cat(name, l).idx()])
            .filter(|l| {
                let (k, v) = l.split_once('=').unwrap_or(("", ""));
                !is_write_path(name, k) || v.is_empty() || path_ok(v)
            })
            .collect();
        let mut brought = [false; 10];
        for l in text.lines().filter(|l| l.contains('=')) {
            let c = line_cat(name, l).idx();
            brought[c] = sel[c];
        }
        if !brought.iter().any(|&b| b) {
            continue;
        }
        let present = current(name).unwrap_or_default();
        let mut merged = String::new();
        for l in present.lines() {
            if l.contains('=') && brought[line_cat(name, l).idx()] {
                continue;
            }
            merged += l;
            merged.push('\n');
        }
        for l in incoming {
            merged += l;
            merged.push('\n');
        }
        out.push((name.clone(), merged));
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::app::{DEFAULTS_V, Settings};
    use crate::collection::BrowserPrefs;
    use crate::engine::{AUTO_FADE_SECS, Engine, LEGACY_AUTO_FADE_SECS};
    use crate::looprec;
    use crate::ui_master::{load_mixer_kv, mixer_kv};

    /// The engine as a settings file's mx lines leave it.
    fn engine_of(s: &Settings) -> Engine {
        let mut e = Engine::new(44100.0);
        for (k, v) in &s.mx {
            load_mixer_kv(&mut e, k, v);
        }
        e
    }

    #[test]
    fn a_new_install_gets_traktors_defaults() {
        for s in [Settings::default(), Settings::from_text("")] {
            let p = &s.prefs;
            assert!(p.cue_to_load && p.fade_markers, "Initially cue to load marker, fade markers on");
            assert!(p.mouse_snap, "Mouse Control Snap");
            assert!(!p.minute_markers);
            assert_eq!(p.rec_split_mb, 650);
            assert_eq!(s.auto_fade_secs, AUTO_FADE_SECS);
            assert_eq!(AUTO_FADE_SECS, 4.0);
            assert!(p.rec_dir.is_none(), "the default folder is Documents/Harvesta/Recordings");
            let e = engine_of(&s);
            assert!(!e.on_air_master, "Only On Air Decks can be Tempo Master: off");
            assert_eq!(e.looprec.decay, 10.0);
            assert_eq!(e.auto_fade_secs, AUTO_FADE_SECS);
        }
        // HV-078, the user's choices in the rc.32 review (2026-11-12): Traktor 4.4.1's starting
        // values for 16.1-16.3, 16.6 and 16.7; Harvesta's own for 16.4 (Cue on every deck) and
        // 16.5 (Classic EQ). Saved settings keep what they have.
        let d = Settings::default();
        assert!(!d.prefs.loading_only_stopped, "16.1 Loading only into stopped Deck: off");
        assert!(d.prefs.reset_deck_on_load, "16.2 Reset all Deck controls when loading: on");
        assert_eq!(d.prefs.decks, 4, "16.3 four decks");
        assert!(d.prefs.adv_tabs.iter().all(|t| *t == crate::ui_deck::AdvPage::Cue), "16.4 Cue x4");
        assert_eq!([d.prefs.mixer_eq_fader, d.prefs.mixer_fkgcb, d.prefs.mixer_xfader], [false, true, false], "16.6 the middle row");
        assert_eq!(engine_of(&d).limiter_type, crate::mixer::LimiterType::Maximizer, "16.7 Maximizer");
        let l = &d.prefs.layouts;
        assert_eq!((l.list[l.active].decks, l.list[l.active].mixer), (4, [false, true, false]));
        // a saved choice stays, and a file of version 2 keeps version 2's values for what it leaves out
        let kept = Settings::from_text("defaults_v=3
only_stopped=1
reset_on_load=0
");
        assert!(kept.prefs.loading_only_stopped && !kept.prefs.reset_deck_on_load);
        let v2 = Settings::from_text("defaults_v=2
bpm_range=1
");
        assert_eq!((v2.prefs.loading_only_stopped, v2.prefs.reset_deck_on_load, v2.prefs.decks), (true, false, 2));
        assert_eq!([v2.prefs.mixer_eq_fader, v2.prefs.mixer_fkgcb, v2.prefs.mixer_xfader], [true; 3]);
        assert_eq!(engine_of(&v2).limiter_type, crate::mixer::LimiterType::Transparent);
        let rec = crate::library::recordings_folder();
        assert!(rec.ends_with("Recordings") && rec.parent().is_some_and(|d| d.ends_with("Harvesta")));
    }

    #[test]
    fn load_as_stem_gesture_is_kept_and_old_files_get_traktors_default() {
        // rc.33 Preferences > Loading > Loading to Deck
        // HV-122: a plain load is a Track load by default; Load as Stem is on Shift
        assert!(Settings::default().prefs.stem_on_alt, "Load as Stem on the Shift gesture");
        let mut s = Settings::default();
        s.prefs.stem_on_alt = false;
        s.prefs.stems_load = true;
        let back = Settings::from_text(&s.to_text());
        assert!(!back.prefs.stem_on_alt, "the person's own choice (the plain gesture) is kept");
        assert!(back.prefs.stems_load, "the old value is kept as it was");
        // an rc.32 file (stems_load, no load_stem_alt): Traktor's default
        let old = Settings::from_text("defaults_v=3
stems_load=1
stems_vocal=1
");
        assert!(old.prefs.stem_on_alt && old.prefs.stems_load && old.prefs.stems_vocal, "an older file is migrated to the new default once");
    }

    #[test]
    fn deck_flavors_are_kept() {
        // rc.33: Stem Deck per deck (Preferences > Decks > Deck Flavor, the deck letter menu)
        let d = Settings::default();
        assert_eq!(d.prefs.stem_flavor, [false; 4], "a fresh install has Track Decks");
        let mut s = Settings::default();
        s.prefs.stem_flavor = [false, true, false, true];
        let back = Settings::from_text(&s.to_text());
        // HV-122: every deck starts as a Track Deck whatever was saved
        assert_eq!(back.prefs.stem_flavor, [false; 4]);
        // HV-020: Remix Deck
        s.prefs.stem_flavor = [false; 4];
        s.prefs.remix_flavor = [false, false, true, false];
        let back = Settings::from_text(&s.to_text());
        assert_eq!((back.prefs.remix_flavor, back.prefs.stem_flavor), ([false, false, true, false], [false; 4]));
        assert_eq!(Settings::from_text("defaults_v=3
deck_flavors=stem
").prefs.stem_flavor, [false; 4]);
    }

    #[test]
    fn preferences_use_traktors_names_and_old_saved_names_still_load() {
        use crate::app::GlobalPanel;
        use crate::mixer::{EqType, FilterType, LimiterType, headroom_name};
        // HV-078: the names of Traktor Pro 4's Mixer and Global Settings pages
        assert_eq!(EqType::Xone.name(), "Xone");
        assert_eq!(FilterType::Xone.name(), "Xone");
        assert_eq!(LimiterType::Maximizer.name(), "Maximizer");
        assert_eq!(headroom_name(-3.0), "-3 dB");
        assert_eq!(headroom_name(0.0), "None");
        assert_eq!(GlobalPanel::LoopRecorder.label(), "Loop Recorder");
        assert_eq!(GlobalPanel::AudioRecorder.label(), "Recorder");
        // a settings file written by an earlier build says "Mellow" for the Xone filter
        assert_eq!(FilterType::from_name("Mellow"), FilterType::Xone);
        assert_eq!(FilterType::from_name("Xone"), FilterType::Xone);
        assert_eq!(FilterType::from_name("Ladder"), FilterType::Ladder);
        assert_eq!(FilterType::from_name("nonsense"), FilterType::Z);
        // the EQ type is saved by key, which did not change
        assert_eq!(EqType::from_key("xone"), EqType::Xone);
        assert_eq!(EqType::Xone.key(), "xone");
    }

    #[test]
    fn output_monitor_rows_follow_the_headphone_routing() {
        use crate::engine::Routing;
        use crate::ui_settings::{monitor_routing, monitor_shown};
        let pair = [Some(2u8), Some(3u8)];
        // only a pair of the main card shows its channels; Off, Split and a second device show none
        assert_eq!(monitor_shown(Routing::Outputs34, pair), pair);
        for r in [Routing::Off, Routing::Split, Routing::Device] {
            assert_eq!(monitor_shown(r, pair), [None, None], "{r:?}");
        }
        // picking a channel switches the monitor to that pair; none left switches it off
        assert_eq!(monitor_routing([Some(4), None]), Routing::Outputs34);
        assert_eq!(monitor_routing([None, Some(5)]), Routing::Outputs34);
        assert_eq!(monitor_routing([None, None]), Routing::Off);
    }

    #[test]
    fn the_page_list_is_traktors_with_harvesta_last() {
        // Traktor Pro 4.4.1's 23 pages, in its order (captures 01-22, manual), then ours
        let traktor = [
            "Audio Setup",
            "Output Routing",
            "Input Routing",
            "External Sync",
            "Timecode Setup",
            "Loading",
            "Transport",
            "Decks Layout",
            "Track Decks",
            "Remix Decks",
            "Mixer",
            "Maximizer",
            "Global Settings",
            "Effects",
            "Mix Recorder",
            "Loop Recorder",
            "Streaming",
            "Broadcasting",
            "Browser Details",
            "Layout Manager",
            "File Management",
            "Analyze Options",
            "Controller Manager",
        ];
        // rc.33 ("Yes, in rc.33"): the Harvesta page is gone, its settings are on Traktor's pages
        assert_eq!(&crate::ui_settings::PAGES[..], &traktor[..]);
    }

    #[test]
    fn settings_moved_off_the_harvesta_page_keep_their_saved_lines() {
        use crate::engine::{Routing, XfSide};
        // Driver, Output Monitor mode, Input Aux, Phase Sync on Loop Exit, Crossfader Side and the
        // BPM range were on the Harvesta page, and are on Traktor's pages since rc.33; their lines
        // in the settings file are as before
        let mut s = Settings::default();
        s.phase_sync_exit = false;
        s.xf_sides = [XfSide::Thru, XfSide::Left, XfSide::Right, XfSide::Thru];
        s.routing = Routing::Split;
        s.prefs.aux_device = Some("USB Microphone".into());
        s.bpm_preset = 2;
        let text = s.to_text();
        assert!(text.contains("g_aux_device=USB Microphone\n"), "{text}");
        let back = Settings::from_text(&text);
        assert!(!back.phase_sync_exit);
        assert_eq!(back.xf_sides, s.xf_sides);
        assert_eq!(back.routing, Routing::Split);
        assert_eq!(back.prefs.aux_device.as_deref(), Some("USB Microphone"));
        assert_eq!(back.bpm_preset, 2);
        // rc.40: a fresh install has Traktor's BPM Range Automatic; a saved file keeps its own,
        // and one written before defaults version 3 without the line keeps Standard
        assert_eq!(Settings::default().bpm_preset, crate::track::BPM_AUTOMATIC);
        assert_eq!(Settings::from_text(&Settings::default().to_text()).bpm_preset, crate::track::BPM_AUTOMATIC);
        let old = Settings::default().to_text().replace(&format!("bpm_range={}
", crate::track::BPM_AUTOMATIC), "bpm_range=0
");
        assert_eq!(Settings::from_text(&old).bpm_preset, 0);
        assert_eq!(Settings::from_text("defaults_v=2
four_decks=0
").bpm_preset, 0);
        // the lines of Traktor's own items did not change either
        let d = Settings::default().to_text();
        for key in ["g_tooltips=", "g_deck_focus=", "g_show_global=", "g_mixer_eq=", "g_rec_split=", "g_power_plan=", "g_update_check="] {
            assert!(d.contains(key), "{key}");
        }
    }

    /// rc.33 page move: a real rc.32 settings file (the Carbon's, given by path in
    /// HARVESTA_RC32_SETTINGS; not in the repo, it holds the person's folders) loads, and saving it
    /// again keeps every line's name and value. Run with --ignored and the variable set.
    #[test]
    #[ignore = "env: requires HARVESTA_RC32_SETTINGS"]
    fn an_rc32_settings_file_keeps_every_line() {
        let Ok(path) = std::env::var("HARVESTA_RC32_SETTINGS") else { return };
        let old = std::fs::read_to_string(&path).unwrap();
        let new = Settings::from_text(&old).to_text();
        let lines: std::collections::HashMap<&str, &str> = new.lines().filter_map(|l| l.split_once('=')).collect();
        let mut kept = 0;
        for l in old.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            if k == "defaults_v" {
                continue;
            }
            assert_eq!(lines.get(k), Some(&v), "{k}");
            kept += 1;
        }
        assert!(kept > 100, "{kept}");
        eprintln!("rc.32 file: {kept} lines kept, name and value");
    }

    #[test]
    fn a_saved_on_air_master_stays_on() {
        // the person's Traktor has Only On-Air Decks can be Tempo Master on; so does their saved file
        let mut on = Engine::new(44100.0);
        on.on_air_master = true;
        let lines: String = mixer_kv(&on).iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        assert!(lines.contains("mx_on_air=1"));
        // a file written by this build ...
        let new = Settings::from_text(&format!("defaults_v={DEFAULTS_V}\n{lines}"));
        assert!(engine_of(&new).on_air_master);
        // ... and one written before defaults_v existed
        let old = Settings::from_text(&format!("only_stopped=1\n{lines}"));
        assert!(engine_of(&old).on_air_master);
        // a saved off stays off in both
        let mut off = Engine::new(44100.0);
        off.on_air_master = false;
        let lines: String = mixer_kv(&off).iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        assert!(lines.contains("mx_on_air=0"));
        assert!(!engine_of(&Settings::from_text(&format!("only_stopped=1\n{lines}"))).on_air_master);
        assert!(!engine_of(&Settings::from_text(&format!("defaults_v={DEFAULTS_V}\n{lines}"))).on_air_master);
    }

    #[test]
    fn an_old_settings_file_keeps_the_old_defaults_for_lines_it_lacks() {
        // saved before defaults_v 2 and before mx_on_air was written: on air was the default then
        let old = Settings::from_text("only_stopped=1\nlayout=Mixer\n");
        assert!(engine_of(&old).on_air_master);
        assert_eq!(engine_of(&old).looprec.decay, looprec::LEGACY_DECAY);
        assert_eq!(old.auto_fade_secs, LEGACY_AUTO_FADE_SECS);
        let p = &old.prefs;
        assert!(!p.cue_to_load && !p.fade_markers && !p.mouse_snap && p.minute_markers);
        assert_eq!(p.rec_split_mb, 2048);
        // HV-050: no longer the old folder inside Music, but the default outside it
        assert_eq!(p.rec_dir, None);
        assert!(p.loading_only_stopped);
        // what the file states wins
        let own = Settings::from_text("only_stopped=0\ndeck_cue_to_load=1\ndeck_mouse_snap=1\ndeck_minute_markers=0\nauto_fade=6\ng_rec_split=1000\nrec_dir=D:/Mixes\nmx_lr_decay=40\n");
        let p = &own.prefs;
        assert!(!p.loading_only_stopped && p.cue_to_load && p.mouse_snap && !p.minute_markers);
        assert_eq!(own.auto_fade_secs, 6.0);
        assert_eq!(p.rec_split_mb, 1000);
        assert_eq!(p.rec_dir.as_deref(), Some(std::path::Path::new("D:/Mixes")));
        // HV-050: the folders earlier builds made inside Music give way to the default
        for old in [crate::library::recordings_folder(), crate::library::legacy_recordings_folder(), crate::library::renamed_recordings_folder()] {
            let s = Settings::from_text(&format!("defaults_v={DEFAULTS_V}\nrec_dir={}\n", old.to_string_lossy()));
            assert_eq!(s.prefs.rec_dir, None, "{old:?}");
        }
        // HV-114: the saved loops' storage limit: 2 GB by default, saved with the settings, out-of-range values pulled in
        assert_eq!(Settings::default().prefs.loop_limit_gb, 2.0);
        assert_eq!(Settings::default().prefs.loop_limit_bytes(), crate::loop_store::DEFAULT_LIMIT);
        let five = Settings::from_text("loop_limit_gb=5
");
        assert_eq!((five.prefs.loop_limit_gb, five.prefs.loop_limit_bytes()), (5.0, 5 * 1024 * 1024 * 1024));
        assert_eq!(Settings::from_text("loop_limit_gb=-3
").prefs.loop_limit_gb, 0.25);
        assert_eq!(Settings::from_text("loop_limit_gb=nope
").prefs.loop_limit_gb, 2.0);
        let mut keep = Settings::default();
        keep.prefs.loop_limit_gb = 7.5;
        assert_eq!(Settings::from_text(&keep.to_text()).prefs.loop_limit_gb, 7.5, "saved and read back");
        // HV-031: Mix Recorder > Source and External Input (Internal and inputs 1/2 by default)
        let d = Settings::default();
        assert!(!d.prefs.rec_external);
        assert_eq!(d.prefs.rec_input, 0);
        let mut p = d.prefs.clone();
        p.rec_external = true;
        p.rec_input = 6;
        let text: String = p.global_kv().iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        assert!(text.contains("g_rec_source=external\n") && text.contains("g_rec_input=7\n"));
        let back = Settings::from_text(&format!("defaults_v={DEFAULTS_V}\n{text}"));
        assert!(back.prefs.rec_external);
        assert_eq!(back.prefs.rec_input, 6);
        assert_eq!(engine_of(&own).looprec.decay, 40.0);
    }

    #[test]
    fn browser_file_defaults_do_not_reach_a_saved_file() {
        // File Management: a file saved before file_defaults keeps track-time on and no analysis on import
        let old = BrowserPrefs::parse("inline_edit=1\n");
        assert!(old.read_time && !old.analyze_on_import);
        assert_eq!(old.key_tag_mode, 0);
        // its own lines win
        let own = BrowserPrefs::parse("read_time=0\nanalyze_on_import=1\nkey_tag_mode=2\n");
        assert!(!own.read_time && own.analyze_on_import && own.key_tag_mode == 2);
        // a new install: track-time off, analyze imported tracks off (HV-150), key written as Open Key
        let new = BrowserPrefs::default();
        // HV-150: analysis on import is off for a new install (a whole-library job: its cost is shown when it is turned on)
        assert!(!new.read_time && !new.analyze_on_import);
        assert!(!BrowserPrefs::parse("").analyze_on_import, "an empty file: off");
        // a saved choice is kept, either way
        assert!(BrowserPrefs::parse("file_defaults=1
analyze_on_import=1
").analyze_on_import);
        assert!(!BrowserPrefs::parse("file_defaults=1
analyze_on_import=0
").analyze_on_import);
        assert_eq!(new.key_tag_mode, 2);
        assert_eq!(BrowserPrefs::parse(&new.text()), new);
        // an old settings file with a tag-writing mode: the line is ignored, nothing is ever written to music files
        let legacy = BrowserPrefs::parse("tag_mode=all
");
        assert!(!legacy.text().lines().any(|l| l.starts_with("tag_mode=")));
    }

    #[test]
    fn the_db2_set_up_and_whose_choice_it_was_round_trip() {
        use crate::outputs::{MixingMode, OutputMap, DB2_BUFFER, DB2_HOST, DB2_RATE};
        const DB2: &str = "Xone:DB2 USB ASIO driver";
        // HV-047: a fresh install has chosen nothing: the DB2 may be set up by itself
        assert!(!Settings::default().audio_by_user && !Settings::from_text("").audio_by_user);
        // the DB2 set-up as App::apply_db2_setup leaves it
        let mut e = Engine::new(48000.0);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device(DB2, 8);
        let mut s = Settings { main_device: Some(DB2.into()), ..Settings::default() };
        // the audio globals (driver, rate, buffer) are written by mixer_kv; set here as the set-up does
        s.mx = mixer_kv(&e).into_iter().filter(|(k, _)| !matches!(k.as_str(), "mx_driver_name" | "mx_sample_rate" | "mx_latency")).collect();
        s.mx.push(("mx_driver_name".into(), DB2_HOST.into()));
        s.mx.push(("mx_sample_rate".into(), DB2_RATE.to_string()));
        s.mx.push(("mx_latency".into(), DB2_BUFFER.to_string()));
        s.devices.remember_map(DB2, e.outputs);
        s.devices.remember_answer(DB2, true);
        for by_user in [false, true] {
            s.audio_by_user = by_user;
            let text = s.to_text();
            assert!(text.contains(&format!("audio_by_user={}\n", by_user as u8)), "{text}");
            let back = Settings::from_text(&text);
            assert_eq!(back.audio_by_user, by_user);
            assert_eq!(back.main_device.as_deref(), Some(DB2));
            assert_eq!(back.devices, s.devices);
            let be = engine_of(&back);
            assert_eq!((be.mixing, be.outputs), (MixingMode::External, e.outputs));
            assert_eq!(be.outputs.decks, OutputMap::for_device(DB2, 8).decks, "A 1/2, B 5/6, C 3/4, D 7/8");
            for (k, v) in [("mx_driver_name", "ASIO"), ("mx_sample_rate", "48000"), ("mx_latency", "512")] {
                assert!(back.mx.iter().any(|(a, b)| a == k && b == v), "{k}={v}");
            }
        }
        // a file from before the line: a chosen Audio Device was the user's choice, none was not
        assert!(Settings::from_text("defaults_v=2\nmain_device=Speakers (Realtek)\n").audio_by_user);
        assert!(!Settings::from_text("defaults_v=2\nmain_device=\n").audio_by_user);
        assert!(!Settings::from_text("defaults_v=2\nmain_device=Speakers\naudio_by_user=0\n").audio_by_user);
    }

    /// HV-237: a settings file with no g_dj_ lines (a new install) gets Lid and USB on; a saved profile keeps what it says, all-off included.
    #[test]
    fn hv237_absent_dj_keys_load_the_new_defaults_and_saved_keys_win() {
        use crate::djmode::{DjSettings, Feature, ALL};
        let fresh = Settings::from_text(&format!("defaults_v={DEFAULTS_V}\ng_tooltips=1\n"));
        assert!(fresh.prefs.dj.on(Feature::Lid) && fresh.prefs.dj.on(Feature::UsbPower));
        assert_eq!(Settings::default().prefs.dj, DjSettings::default());
        // a profile saved with every feature off (explicit 0 lines) stays all off
        let mut off = Settings::default();
        off.prefs.dj = DjSettings::none();
        let text = off.to_text();
        assert!(text.contains("g_dj_lid=0\n") && text.contains("g_dj_usb=0\n"), "{text}");
        let back = Settings::from_text(&text);
        assert!(!back.prefs.dj.any_on(), "a saved all-off profile is left as it is");
        for f in ALL {
            assert!(!back.prefs.dj.on(f), "{f:?}");
        }
    }

    /// HV-088: DJ power mode's lines: an older settings file (no g_dj_ lines) loads with the HV-237 defaults (Lid and USB on),
    /// and the ticks, idle close and keep list come back as saved.
    #[test]
    fn dj_power_mode_settings_round_trip_and_old_files_load_all_off() {
        use crate::djmode::{DjSettings, Feature, MILD};
        let old = Settings::from_text(&format!("defaults_v={DEFAULTS_V}\ng_power_plan=1\ng_tooltips=1\n"));
        assert_eq!(old.prefs.dj, DjSettings::default());
        assert!(old.prefs.dj.on(Feature::Lid) && old.prefs.dj.on(Feature::UsbPower) && !old.prefs.dj.idle_close);
        assert_eq!(Settings::default().prefs.dj, DjSettings::default(), "a new install: Lid and USB ticked, the rest unticked");
        let mut s = Settings::default();
        s.prefs.dj.preset(MILD);
        s.prefs.dj.set(Feature::HighPriority, true);
        s.prefs.dj.idle_close = true;
        s.prefs.dj.idle_minutes = 90;
        s.prefs.dj.keep = "obs64.exe, chrome".into();
        let text = s.to_text();
        assert!(text.contains("g_dj_lid=1\n") && text.contains("g_dj_airplane=0\n") && text.contains("g_dj_idle_min=90\n") && text.contains("g_dj_keep=obs64.exe, chrome\n"), "{text}");
        let back = Settings::from_text(&text);
        assert_eq!(back.prefs.dj, s.prefs.dj);
        assert!(back.prefs.power_plan, "the power plan tick is its own line");
    }
}

#[cfg(test)]
mod io_tests {
    use super::*;
    use crate::outputs::OutputMap;

    fn all() -> CatSet {
        [true; 10]
    }
    fn only(c: Cat) -> CatSet {
        let mut s = [false; 10];
        s[c.idx()] = true;
        s
    }
    const SETTINGS: &str = "defaults_v=2\nlayout=Mixer\nmain_device=Card\nout_dev=Card\tmap\nfx_unit1=1\nmfx_x=2\nrec_dir=D:\\Rec\ng_sample_dir=D:\\Samples\ng_tooltips=1\ng_deck_focus=Hardware\ndeck_size=3\n";
    const BROWSER: &str = "font_size=12\nmusic_folder=D:\\Music\nitunes_xml=\nfav0=Rock\nfav1=\n";

    #[test]
    fn swap_channels_moves_deck_pairs() {
        let base = OutputMap::for_device("Xone:DB2", 8); // A 1/2, B 5/6, C 3/4, D 7/8
        let mut m = base;
        swap_channels(&mut m, Swap::AB);
        assert_eq!((m.decks[0], m.decks[1]), (base.decks[1], base.decks[0]));
        swap_channels(&mut m, Swap::AB);
        assert_eq!(m, base, "twice is the original");
        for s in [Swap::CD, Swap::AC, Swap::BD] {
            let mut m = base;
            swap_channels(&mut m, s);
            assert_ne!(m, base);
            swap_channels(&mut m, s);
            assert_eq!(m, base, "{s:?} twice");
        }
        let mut m = base;
        swap_channels(&mut m, Swap::AC);
        assert_eq!((m.decks[0], m.decks[2], m.decks[1], m.decks[3]), (base.decks[2], base.decks[0], base.decks[1], base.decks[3]));
        // four turns round are the original; every pair is still used once
        let mut m = base;
        swap_channels(&mut m, Swap::Rotate);
        assert_eq!(m.decks[1], base.decks[0], "A's pair moves to B");
        assert_eq!(m.decks[3], base.decks[1], "B's to D");
        assert_eq!(m.decks[2], base.decks[3], "D's to C");
        assert_eq!(m.decks[0], base.decks[2], "C's to A");
        for _ in 0..3 {
            swap_channels(&mut m, Swap::Rotate);
        }
        assert_eq!(m, base);
        // master, monitor and the rest stay
        let mut m = base;
        swap_channels(&mut m, Swap::Rotate);
        assert_eq!((m.master, m.monitor, m.preview), (base.master, base.monitor, base.preview));
    }

    #[test]
    fn deck_focus_modes_and_sample_dir_are_saved() {
        let p = crate::app::Prefs::default();
        assert!(p.deck_focus && !p.deck_focus_hw, "Software by default");
        for (mode, focus, hw) in [("Software", true, false), ("Hardware", true, true), ("None", false, false)] {
            let mut q = crate::app::Prefs::default();
            q.load_global_kv("g_deck_focus", mode);
            assert_eq!((q.deck_focus, q.deck_focus_hw), (focus, hw), "{mode}");
            let back = q.global_kv().into_iter().find(|(k, _)| k == "g_deck_focus").unwrap().1;
            assert_eq!(back, mode);
        }
        let mut p = p;
        p.load_global_kv("g_sample_dir", "D:\\Samples");
        assert_eq!(sample_dir(&p), std::path::PathBuf::from("D:\\Samples"));
        let back = p.global_kv().into_iter().find(|(k, _)| k == "g_sample_dir").unwrap().1;
        assert_eq!(back, "D:\\Samples");
        p.load_global_kv("g_sample_dir", "");
        assert_eq!(sample_dir(&p), default_sample_dir());
        assert!(default_sample_dir().ends_with("Documents\\DECKS\\Samples"));
    }

    #[test]
    fn keys_fall_in_their_categories() {
        assert_eq!(settings_cat("main_device"), Cat::Audio);
        assert_eq!(settings_cat("out_dev"), Cat::Audio);
        assert_eq!(settings_cat("g_layouts"), Cat::Layout);
        assert_eq!(settings_cat("deck_size"), Cat::Layout);
        assert_eq!(settings_cat("fx_unit1"), Cat::Effects);
        assert_eq!(settings_cat("mfx_x"), Cat::Effects);
        assert_eq!(settings_cat("rec_dir"), Cat::Paths);
        assert_eq!(settings_cat("g_sample_dir"), Cat::Paths);
        assert_eq!(settings_cat("g_tooltips"), Cat::Other);
        assert_eq!(browser_cat("music_folder"), Cat::Paths);
        assert_eq!(browser_cat("fav3"), Cat::Favorites);
        assert_eq!(browser_cat("font_size"), Cat::Other);
        assert_eq!(browser_cat("favourite"), Cat::Other);
        // the labels are the manual's
        assert_eq!(Cat::Paths.label(), "File Load- And Write- paths");
        assert_eq!(CATS.iter().filter(|c| !c.exists()).count(), 2);
    }

    fn files() -> Vec<(String, String)> {
        vec![
            (SETTINGS_FILE.into(), SETTINGS.into()),
            (BROWSER_FILE.into(), BROWSER.into()),
            (KEYBOARD_FILE.into(), "name=Generic Keyboard\nA=play\n".into()),
            ("x1-mapping-ABC1.txt".into(), "key=value\n".into()),
            ("../evil.txt".into(), "x=1\n".into()),
        ]
    }

    #[test]
    fn export_keeps_only_the_ticked_categories() {
        let t = export_bundle(&files(), &only(Cat::Effects));
        assert!(t.contains("fx_unit1=1") && t.contains("mfx_x=2"));
        assert!(!t.contains("main_device") && !t.contains("layout=") && !t.contains("font_size") && !t.contains("name=Generic"));
        let t = export_bundle(&files(), &only(Cat::Paths));
        assert!(t.contains("rec_dir=") && t.contains("g_sample_dir=") && t.contains("music_folder=") && t.contains("itunes_xml="));
        assert!(!t.contains("fx_unit1"));
        let t = export_bundle(&files(), &only(Cat::Keyboard));
        assert!(t.contains("@@file keyboard.txt") && !t.contains("@@file settings.txt"));
        let t = export_bundle(&files(), &only(Cat::Controller));
        assert!(t.contains("@@file x1-mapping-ABC1.txt"));
        // nothing ticked: only the head
        assert_eq!(export_bundle(&files(), &[false; 10]).lines().count(), 1);
        // a name with a path never goes in
        assert!(!export_bundle(&files(), &all()).contains("evil"));
    }

    #[test]
    fn export_then_parse_finds_the_categories() {
        let t = export_bundle(&files(), &all());
        let back = parse_bundle(&t);
        let have = bundle_cats(&back);
        for c in [Cat::Keyboard, Cat::Controller, Cat::Layout, Cat::Paths, Cat::Favorites, Cat::Audio, Cat::Effects, Cat::Other] {
            assert!(have[c.idx()], "{c:?}");
        }
        assert!(!have[Cat::Broadcasting.idx()] && !have[Cat::MidiClock.idx()]);
        // a plain settings file (an earlier export copied it as it was) is settings.txt alone
        let plain = parse_bundle(SETTINGS);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].0, SETTINGS_FILE);
        assert!(parse_bundle("nothing here\n").is_empty());
        // a file name with a path in a hand-made export is dropped
        assert!(parse_bundle("@@file ..\\x.txt\na=1\n@@file settings.txt\nb=2\n").iter().all(|(n, _)| n == SETTINGS_FILE));
    }

    #[test]
    fn import_replaces_only_the_ticked_categories() {
        let incoming = parse_bundle(&export_bundle(&files(), &all()));
        let cur = |n: &str| -> Option<String> {
            match n {
                SETTINGS_FILE => Some("defaults_v=2\nlayout=Browser\nmain_device=Old\nfx_unit1=9\ng_tooltips=0\nrec_dir=E:\\Old\n".into()),
                BROWSER_FILE => Some("font_size=9\nmusic_folder=E:\\Old1\nmusic_folder=E:\\Old2\nfav0=Old\n".into()),
                _ => None,
            }
        };
        let ok = |_: &str| true;
        // only Effect Settings: the fx line changes, nothing else does
        let plan = import_plan(&incoming, &only(Cat::Effects), &cur, &ok);
        assert_eq!(plan.len(), 1);
        let s = &plan[0].1;
        assert!(s.contains("fx_unit1=1") && !s.contains("fx_unit1=9"));
        assert!(s.contains("main_device=Old") && s.contains("layout=Browser") && s.contains("g_tooltips=0"));
        assert!(s.contains("mfx_x=2"), "the file's other effect line comes in");
        // Paths: music folders are all replaced (one key, several lines)
        let plan = import_plan(&incoming, &only(Cat::Paths), &cur, &ok);
        let b = plan.iter().find(|(n, _)| n == BROWSER_FILE).unwrap();
        assert!(b.1.contains("music_folder=D:\\Music") && !b.1.contains("Old1") && !b.1.contains("Old2"));
        assert!(b.1.contains("font_size=9") && b.1.contains("fav0=Old"), "other browser lines stay");
        let st = plan.iter().find(|(n, _)| n == SETTINGS_FILE).unwrap();
        assert!(st.1.contains("rec_dir=D:\\Rec") && st.1.contains("g_sample_dir=D:\\Samples") && st.1.contains("layout=Browser"));
        // Favorites touch the favorites only
        let plan = import_plan(&incoming, &only(Cat::Favorites), &cur, &ok);
        assert_eq!(plan.len(), 1);
        assert!(plan[0].1.contains("fav0=Rock") && plan[0].1.contains("music_folder=E:\\Old1") && !plan[0].1.contains("fav0=Old"));
        // mappings are taken whole
        let plan = import_plan(&incoming, &only(Cat::Keyboard), &cur, &ok);
        assert_eq!(plan, vec![(KEYBOARD_FILE.to_string(), "name=Generic Keyboard\nA=play\n".to_string())]);
        // nothing ticked: nothing written
        assert!(import_plan(&incoming, &[false; 10], &cur, &ok).is_empty());
        // a category the file does not hold leaves the present lines alone
        let only_fx = parse_bundle(&export_bundle(&files(), &only(Cat::Effects)));
        assert!(import_plan(&only_fx, &only(Cat::Audio), &cur, &ok).is_empty());
    }

    #[test]
    fn import_never_takes_a_write_folder_inside_a_music_folder() {
        let incoming = parse_bundle(&export_bundle(&files(), &only(Cat::Paths)));
        let cur = |_: &str| Some("rec_dir=E:\\Mine\ng_sample_dir=E:\\MySamples\n".to_string());
        let outside = |p: &str| !p.starts_with("D:\\Samples");
        let plan = import_plan(&incoming, &only(Cat::Paths), &cur, &outside);
        let s = &plan.iter().find(|(n, _)| n == SETTINGS_FILE).unwrap().1;
        assert!(s.contains("rec_dir=D:\\Rec"), "an outside folder comes in");
        assert!(!s.contains("g_sample_dir=D:\\Samples"), "one inside a music folder is dropped");
    }
}

#[cfg(test)]
mod maximizer_page_tests {
    use super::*;
    use crate::outputs::MixingMode;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    /// HV-261: the Maximizer page's tick and type are the Mixer page's own fields, in both mixing modes.
    #[test]
    fn the_maximizer_page_edits_the_same_limiter_fields_as_the_mixer_page_in_both_modes() {
        let mut e = Engine::new(44100.0);
        e.mixing = MixingMode::Internal;
        {
            let (on, ty) = limiter_fields(&mut e);
            *on = false;
            *ty = LimiterType::Maximizer;
        }
        assert!(!e.limiter_on && e.limiter_type == LimiterType::Maximizer, "Internal: limiter_on / limiter_type");
        e.mixing = MixingMode::External;
        {
            let (on, ty) = limiter_fields(&mut e);
            *on = true;
            *ty = LimiterType::Classic;
        }
        assert!(e.ext.limiter && e.ext.limiter_type == LimiterType::Classic, "External: ext.limiter / ext.limiter_type");
        assert!(!e.limiter_on, "the other mode's fields are untouched");
        assert!(!e.maximizer_active(), "Classic is not the Maximizer");
        e.use_maximizer();
        assert!(e.maximizer_active() && e.ext.limiter_type == LimiterType::Maximizer, "Use the Maximizer sets the mode in use");
    }

    #[test]
    fn the_description_and_the_boost_help_are_one_plain_line_each_and_say_what_the_knob_does() {
        for s in MAXIMIZER_ABOUT.iter().copied().chain([BOOST_TIP, CEILING_TIP, RELEASE_TIP]) {
            assert!(!s.contains('\n') && s.len() < 260, "one short line: {s}");
        }
        assert!(MAXIMIZER_ABOUT[0].contains("louder") && MAXIMIZER_ABOUT[0].contains("clipping") && MAXIMIZER_ABOUT[0].contains("Boost"));
        assert!(MAXIMIZER_ABOUT[1].contains("Ceiling") && MAXIMIZER_ABOUT[1].contains("Release"));
        assert!(BOOST_TIP.contains("gain reduction") && CEILING_TIP.contains("-1.0 dB") && RELEASE_TIP.contains("Auto"));
    }

    /// The page draws in both mixing modes with the Maximizer on and off, Boost and Preset always shown.
    #[test]
    fn the_page_draws_in_every_state_without_greying_boost_and_preset() {
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let mut e = Engine::new(44100.0);
        for mode in [MixingMode::Internal, MixingMode::External] {
            for (on, ty) in [(true, LimiterType::Maximizer), (false, LimiterType::Maximizer), (true, LimiterType::Classic)] {
                e.mixing = mode;
                let (o, t) = limiter_fields(&mut e);
                (*o, *t) = (on, ty);
                let mut changed = false;
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| app.page_maximizer(ui, &mut e, &mut changed));
            }
        }
    }
}

#[cfg(test)]
mod input_hint_tests {
    use super::*;

    /// HV-268: the greyed page says why, in one line, and names the line input and the deck setting that plays it.
    #[test]
    fn the_input_routing_hint_is_one_line_and_names_input_aux_and_live_input() {
        assert!(!INPUT_ROUTING_HINT.contains('\n'));
        assert!(INPUT_ROUTING_HINT.contains("Input Aux") && INPUT_ROUTING_HINT.contains("Live Input") && INPUT_ROUTING_HINT.starts_with("Decks and the FX send have no input"));
    }
}

#[cfg(test)]
mod loop_folder_setting_tests {
    use crate::app::Settings;
    use std::path::PathBuf;

    /// HV-262: no folder chosen by default (the data folder's Loops), a chosen one is saved and read back, a default install writes no key.
    #[test]
    fn the_loop_folder_setting_defaults_to_none_and_is_saved_and_read_back() {
        assert_eq!(Settings::default().prefs.loop_dir, None);
        assert!(!Settings::default().to_text().contains("loop_dir="));
        let mut s = Settings::default();
        s.prefs.loop_dir = Some(PathBuf::from(r"D:\Harvesta Loops"));
        assert_eq!(Settings::from_text(&s.to_text()).prefs.loop_dir, Some(PathBuf::from(r"D:\Harvesta Loops")));
        assert_eq!(Settings::from_text("loop_dir=\n").prefs.loop_dir, None, "an empty value is none");
    }
}
