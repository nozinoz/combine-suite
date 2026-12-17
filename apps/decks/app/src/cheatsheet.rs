//! HV-136: the cheat-sheet overlay: what the keys and the X1 MK1's controls do right now, built from the live mappings
//! and shown while a key is held. Names are the unit's own: buttons, knobs, encoders and their push buttons (the X1 MK1
//! has no jog wheel).

use eframe::egui::{self, Align2, Color32, FontId, RichText};

use crate::keyboard::{Io, Mapping, Target};
use crate::x1::{self, Layer, LAYERS};

/// One block of the sheet: a title and its lines (what you press, what it does).
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

fn deck_name(d: usize) -> &'static str {
    ["A", "B", "C", "D"][d.min(3)]
}

/// The keyboard (or a MIDI device's) rows that have a key, by the group the control belongs to.
pub fn keyboard_sections(map: &Mapping) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for a in map.rows.iter().filter(|a| a.io == Io::In) {
        let Some(combo) = a.key.as_ref() else { continue };
        let (name, group, _, _) = a.ctl.info();
        let key = match a.target {
            Target::Deck(d) => format!("{}  (deck {})", combo.text(), deck_name(d)),
            _ => combo.text(),
        };
        match out.iter_mut().find(|s| s.title == group) {
            Some(s) => s.rows.push((key, name)),
            None => out.push(Section { title: group.to_string(), rows: vec![(key, name)] }),
        }
    }
    out
}

/// The X1 MK1's controls, one block for each half: the control as printed on the unit, and what it does in each layer
/// (SHIFT and HOTCUE are the unit's two layer buttons).
pub fn x1_sections(map: &x1::Mapping) -> Vec<Section> {
    let mut out = Vec::new();
    for side in [x1::LEFT, x1::RIGHT] {
        let mut rows = Vec::new();
        for c in x1::all_controls().into_iter().filter(|c| c.side() == side) {
            let mut parts: Vec<String> = Vec::new();
            for l in LAYERS {
                let job = map.get(c, l);
                if job == x1::Job::Nothing {
                    continue;
                }
                let text = job.name();
                // a layer that does the same as the one before it is not listed twice
                if parts.last().is_some_and(|p| p.ends_with(&text)) {
                    continue;
                }
                parts.push(if l == Layer::Normal { text } else { format!("{}: {}", l.name(), text) });
            }
            if !parts.is_empty() {
                rows.push((c.label(), parts.join("   ")));
            }
        }
        out.push(Section { title: format!("Controller, {} half", if side == x1::LEFT { "left" } else { "right" }), rows });
    }
    // the layer buttons are in the middle of the unit, not on a half
    let mut mid = Vec::new();
    for c in x1::all_controls().into_iter().filter(|c| matches!(c, x1::Control::Button(x1::Button::Shift | x1::Button::Hotcue))) {
        let job = map.get(c, Layer::Normal);
        if job != x1::Job::Nothing {
            mid.push((c.label(), job.name()));
        }
    }
    if !mid.is_empty() {
        out.push(Section { title: "Controller, layer buttons".into(), rows: mid });
    }
    out
}

/// Draws the sheet over the window (not clickable: it is shown while a key is held).
pub fn show(ctx: &egui::Context, keyboard: &[Section], x1_units: &[Section]) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("hv_cheat_sheet")).order(egui::Order::Foreground).interactable(false).anchor(Align2::CENTER_TOP, egui::vec2(0.0, 40.0)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(Color32::from_rgb(12, 12, 12)).inner_margin(14.0).show(ui, |ui| {
            ui.set_max_width((screen.width() - 80.0).max(400.0));
            ui.label(RichText::new("Cheat sheet (held)").font(FontId::proportional(16.0)).strong());
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                for (i, side) in [keyboard, x1_units].iter().enumerate() {
                    for s in side.iter() {
                        cols[i].label(RichText::new(&s.title).strong().color(Color32::from_rgb(0xe0, 0xe0, 0xe0)));
                        for (k, what) in &s.rows {
                            cols[i].label(RichText::new(format!("{k}   {what}")).font(FontId::monospace(12.0)));
                        }
                        cols[i].add_space(6.0);
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_sheet_lists_each_key_with_its_deck() {
        let s = keyboard_sections(&Mapping::default_keyboard());
        let all: Vec<&(String, String)> = s.iter().flat_map(|s| s.rows.iter()).collect();
        assert!(all.iter().any(|(k, w)| k.starts_with("Q  (deck A)") && w.contains("Play")), "{all:?}");
        assert!(all.iter().any(|(k, _)| k.contains("(deck B)")));
        assert!(s.iter().any(|s| s.title == "Track Deck") && s.len() >= 2);
    }

    #[test]
    fn the_x1_sheet_follows_the_live_mapping_and_names_the_units_own_controls() {
        let mut m = x1::Mapping::traktor_default();
        let s = x1_sections(&m);
        assert!(s.len() >= 2);
        let left = &s[0];
        let cue = left.rows.iter().find(|(c, _)| c == "CUE").expect("the CUE button is listed");
        assert!(cue.1.contains("Cue") && cue.1.contains("SHIFT:"), "{cue:?}");
        // a changed mapping is what the sheet says
        let c = x1::all_controls().into_iter().find(|c| c.label() == "CUE" && c.side() == x1::LEFT).unwrap();
        m.set(c, Layer::Normal, x1::Job::Sync);
        let again = x1_sections(&m);
        assert!(again[0].rows.iter().any(|(c, w)| c == "CUE" && w.starts_with("Sync")), "{:?}", again[0].rows);
        // the unit's own words: buttons, knobs and encoders; no jog wheel, no hardware brand names
        let text: String = s.iter().flat_map(|s| s.rows.iter().map(|(a, b)| format!("{a} {b}")).chain(std::iter::once(s.title.clone()))).collect::<Vec<_>>().join("\n").to_lowercase();
        assert!(!text.contains("jog"), "the X1 MK1 has no jog wheel");
        assert!(text.contains("browse") && text.contains("loop") && text.contains("knob"), "encoders and knobs are listed");
        for banned in ["db2", "xone", "allen", "x1", "kontrol"] {
            assert!(!text.contains(banned), "{banned}");
        }
    }
}
