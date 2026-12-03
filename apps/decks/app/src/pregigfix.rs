//! HV-165: "Fix it for me" in the pre-gig check. The check (pregig.rs) marks the problems that live in Harvesta's own state: its
//! sound-card, sample-rate and buffer settings, and a controller's mapping. This file turns those into a plan the user reads first, applies it
//! only after a yes, remembers what was there before so it can be undone, and leaves everything else (Windows settings, DJ and Gig mode,
//! drivers, the Lenovo software, the music files) as the instructions the check already gives. `Change` has no variant that could touch
//! any of those: a fix can only set a value in `Own`.

use crate::audio::DevInfo;
use crate::keyboard::Mapping;
use crate::outputs::{MixingMode, OutputMap};
use crate::pregig::{Fixable, Item, Level};
use crate::rig::Card;

/// Harvesta's own state that a fix may change, as one snapshot: what is in force now, what a fix sets, what undo puts back.
#[derive(Clone, Debug)]
pub struct Own {
    pub driver: String,
    pub device: Option<String>,
    pub rate: u32,
    pub buffer: u32,
    pub mixing: MixingMode,
    pub outputs: OutputMap,
    pub maps: Vec<Mapping>,
}

impl Own {
    /// The parts that are plain values, for comparing (the mappings by name and count).
    pub fn key(&self) -> (String, Option<String>, u32, u32, MixingMode, OutputMap, Vec<String>) {
        (self.driver.clone(), self.device.clone(), self.rate, self.buffer, self.mixing, self.outputs, self.maps.iter().map(|m| m.name.clone()).collect())
    }
}

/// One change to `Own`.
#[derive(Clone, Debug)]
pub enum Change {
    /// Play on this sound card, on its driver, with the routing Harvesta suggests for it (what "Use this sound card" does).
    Card(Card),
    Rate(u32),
    Buffer(u32),
    /// The ready-made mapping of a known controller, on this MIDI input port; the port's other mappings are replaced.
    Mapping { controller: String, port: String },
}

/// What one fixable item would do: the item's title, one plain line per change, and the changes.
#[derive(Clone, Debug)]
pub struct Plan {
    pub title: String,
    pub lines: Vec<String>,
    pub changes: Vec<Change>,
}

/// What a plan needs to know besides the state: the sound cards Windows lists, and the MIDI output ports (a mapping's lights go there).
pub struct Facts<'a> {
    pub cards: &'a [DevInfo],
    pub midi_outs: &'a [String],
}

fn rate_text(r: u32) -> String {
    if r == 0 { "the driver's default".into() } else { format!("{r} Hz") }
}

fn buffer_text(b: u32) -> String {
    if b == 0 { "the driver's default".into() } else { format!("{b} frames") }
}

/// The sound card of this name (the ASIO one first when several drivers list it).
fn find_card(cards: &[DevInfo], pick: impl Fn(&DevInfo) -> bool) -> Option<Card> {
    let asio = |d: &&DevInfo| d.host.eq_ignore_ascii_case(crate::audio::ASIO);
    let c = cards.iter().filter(|d| pick(d)).find(asio).or_else(|| cards.iter().find(|d| pick(d)))?;
    Some(Card { host: c.host.clone(), name: c.name.clone(), outputs: c.outputs })
}

/// The sound card as it is now, for the "before" side of a line: the named card with its driver, else the driver's default device,
/// else (no driver either) "no sound card". HV-165 wording: a copy set to WASAPI no longer reads "no sound card".
pub fn card_before_text(own: &Own) -> String {
    match (own.device.as_deref().filter(|d| !d.is_empty()), own.driver.trim()) {
        (Some(d), "") => d.to_string(),
        (Some(d), drv) => format!("{d} on {drv}"),
        (None, "") => "no sound card".into(),
        (None, drv) => format!("{drv} default device"),
    }
}

/// The plan for each item the check marked fixable. Nothing is changed by planning: `own` is only read.
pub fn plan(items: &[Item], own: &Own, f: &Facts) -> Vec<Plan> {
    let mut v: Vec<Plan> = Vec::new();
    for i in items.iter().filter(|i| i.level == Level::Fix) {
        let Some(fx) = &i.fixable else { continue };
        let now = card_before_text(own);
        let one = match fx {
            Fixable::MixerCard => find_card(f.cards, |d| crate::db2::is_db2(&d.name)).map(|c| (vec![format!("Sound card: {now} \u{2192} {} (over {})", c.name, c.host)], vec![Change::Card(c)])),
            Fixable::RigCard(name) => find_card(f.cards, |d| d.name == *name).map(|c| (vec![format!("Sound card: {now} \u{2192} {} (over {})", c.name, c.host)], vec![Change::Card(c)])),
            Fixable::Rate(r) => Some((vec![format!("Sample rate: {} \u{2192} {}", rate_text(own.rate), rate_text(*r))], vec![Change::Rate(*r)])),
            Fixable::Buffer(b) => Some((vec![format!("Buffer: {} \u{2192} {}", buffer_text(own.buffer), buffer_text(*b))], vec![Change::Buffer(*b)])),
            Fixable::Mapping { controller, port } => Some((vec![format!("Mapping: add the ready-made mapping for {controller} on {port}")], vec![Change::Mapping { controller: controller.clone(), port: port.clone() }])),
        };
        if let Some((lines, changes)) = one {
            v.push(Plan { title: i.title.clone(), lines, changes });
        }
    }
    v
}

/// The state after one change (pure: the caller writes the result to the settings).
pub fn apply_change(own: &Own, c: &Change, f: &Facts) -> Own {
    let mut o = own.clone();
    match c {
        Change::Card(card) => {
            let p = crate::rig::plan_for(card);
            o.driver = card.host.clone();
            o.device = Some(card.name.clone());
            o.mixing = p.mixing;
            o.outputs = p.outputs;
            if crate::outputs::is_xone_db2(&card.name) {
                o.rate = crate::outputs::DB2_RATE;
                o.buffer = crate::outputs::DB2_BUFFER;
            }
        }
        Change::Rate(r) => o.rate = *r,
        Change::Buffer(b) => o.buffer = *b,
        Change::Mapping { controller, port } => {
            if let Some(build) = crate::rig::KNOWN.iter().find(|k| k.name == controller).and_then(|k| k.mapping) {
                let out = crate::rig::out_port_for(port, f.midi_outs).or_else(|| Some(port.clone()));
                let on_port = |m: &Mapping| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if p == port);
                o.maps.retain(|m| !on_port(m));
                o.maps.push(build(Some(port), out.as_deref()));
            }
        }
    }
    o
}

/// The state after every change of the plans, in order.
pub fn apply(own: &Own, plans: &[Plan], f: &Facts) -> Own {
    let mut o = own.clone();
    for p in plans {
        for c in &p.changes {
            o = apply_change(&o, c, f);
        }
    }
    o
}

/// A controller that is plugged in (a known one with a ready-made mapping) and has no mapping on its port: a fix is to add it.
pub fn mapping_items(found: &[crate::rig::Found], midi_ins: &[String], mapped_ports: &[String]) -> Vec<Item> {
    let mut v = Vec::new();
    for f in found.iter().filter(|f| f.known.kind == crate::rig::Kind::Controller) {
        let (Some(key), Some(_)) = (f.known.midi_name, f.known.mapping) else { continue };
        let Some(port) = midi_ins.iter().find(|p| p.to_ascii_lowercase().contains(key)) else { continue };
        if mapped_ports.iter().any(|m| m == port) {
            continue;
        }
        let name = format!("{} {}", f.known.maker, f.known.name);
        v.push(Item::fixable(
            &format!("Controller mapping ({name})"),
            format!("It is plugged in, but nothing maps its controls ({port})."),
            "Use its ready-made mapping (Help > Set Up Harvesta, Controllers).",
            Fixable::Mapping { controller: f.known.name.to_string(), port: port.clone() },
        ));
    }
    v
}

use crate::app::App;
use crate::engine::Engine;

impl App {
    /// Harvesta's own state a fix may change, as it is now.
    pub fn own_state(&self, eng: &Engine) -> Own {
        Own {
            driver: crate::audio::driver(),
            device: self.main_device.clone(),
            rate: crate::audio::preferred_rate(),
            buffer: crate::audio::preferred_buffer(),
            mixing: eng.mixing,
            outputs: eng.outputs,
            maps: self.kb.maps.clone(),
        }
    }

    /// Writes a state: only what differs from the one in force (the way the settings pages write it), then the sound restarts.
    pub fn set_own_state(&mut self, new: &Own, eng: &mut Engine) {
        let now = self.own_state(eng);
        let mut audio = false;
        if new.driver != now.driver {
            crate::audio::set_driver(&new.driver);
            self.default_device = crate::audio::default_output_label();
            self.refresh_devices();
            audio = true;
        }
        if new.device != now.device {
            self.main_device = new.device.clone();
            if let Some(n) = &new.device {
                self.dev_mem.remember_map(n, new.outputs);
                self.dev_mem.remember_answer(n, new.mixing == MixingMode::External);
            }
            self.routed_for = new.device.clone();
            audio = true;
        }
        if new.mixing != now.mixing || new.outputs != now.outputs {
            eng.mixing = new.mixing;
            eng.outputs = new.outputs;
            audio = true;
        }
        if new.rate != now.rate {
            crate::audio::set_preferred_rate(new.rate);
            audio = true;
        }
        if new.buffer != now.buffer {
            crate::audio::set_preferred_buffer(new.buffer);
            audio = true;
        }
        if format!("{:?}", new.maps) != format!("{:?}", now.maps) {
            self.kb.maps = new.maps.clone();
            self.kb.sel = self.kb.sel.min(self.kb.maps.len().saturating_sub(1));
            self.kb.save();
        }
        if audio {
            self.audio_by_user = true;
            self.restart_audio = true;
        }
        self.save_settings(eng);
    }

    /// The pieces a plan needs from the app: the sound cards and the MIDI output ports.
    pub fn fix_facts(&self) -> (Vec<DevInfo>, Vec<String>) {
        (self.cards_known(), self.kb.midi_outs.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(host: &str, name: &str, outputs: u16) -> DevInfo {
        DevInfo { host: host.into(), name: name.into(), outputs, rates: vec![48000], format: "I24".into(), buffer: None }
    }

    fn own() -> Own {
        Own { driver: "WASAPI".into(), device: Some("Speakers (Realtek(R) Audio)".into()), rate: 44100, buffer: 256, mixing: MixingMode::Internal, outputs: OutputMap::for_device("Speakers (Realtek(R) Audio)", 2), maps: Vec::new() }
    }

    fn facts<'a>(cards: &'a [DevInfo], outs: &'a [String]) -> Facts<'a> {
        Facts { cards, midi_outs: outs }
    }

    fn cards() -> Vec<DevInfo> {
        vec![dev("WASAPI", "Speakers (Realtek(R) Audio)", 2), dev("WASAPI", "Xone:DB2 USB ASIO driver", 2), dev("ASIO", "Xone:DB2 USB ASIO driver", 8)]
    }

    fn stream(device: &str, host: &str, rate: u32, buffer: u32) -> crate::pregig::StreamFacts {
        crate::pregig::StreamFacts { connected: true, device: device.into(), host: host.into(), channels: 8, rate, buffer, want_buffer: 0, moving: true, first_callback_ms: 40, banner: None, first_callback: None }
    }

    /// HV-165 wording: the "before" side shows the real previous state, never "no sound card" for a copy set to WASAPI.
    #[test]
    fn the_before_state_names_the_real_previous_card_or_driver() {
        let mut o = own();
        o.device = None;
        assert_eq!(card_before_text(&o), "WASAPI default device");
        let it = crate::pregig::stream_item(&stream("Speakers (Realtek(R) Audio)", "WASAPI", 44100, 256));
        let c = cards();
        let p = plan(&[it], &o, &facts(&c, &[]));
        assert!(p[0].lines[0].starts_with("Sound card: WASAPI default device \u{2192} "), "{}", p[0].lines[0]);
        assert_eq!(card_before_text(&own()), "Speakers (Realtek(R) Audio) on WASAPI");
        o.driver = String::new();
        assert_eq!(card_before_text(&o), "no sound card");
    }

    #[test]
    fn a_wrong_sound_card_is_fixed_by_choosing_the_mixer_on_its_asio_driver_and_undone() {
        let it = crate::pregig::stream_item(&stream("Speakers (Realtek(R) Audio)", "WASAPI", 44100, 256));
        assert_eq!(it.level, Level::Fix);
        assert_eq!(it.fixable, Some(Fixable::MixerCard));
        let c = cards();
        let before = own();
        let plans = plan(&[it], &before, &facts(&c, &[]));
        assert_eq!(plans.len(), 1);
        assert!(plans[0].lines[0].contains("Speakers") && plans[0].lines[0].contains("Xone:DB2 USB ASIO driver") && plans[0].lines[0].contains("ASIO"), "{:?}", plans[0].lines);
        // planning changed nothing
        assert_eq!(before.key(), own().key());
        let after = apply(&before, &plans, &facts(&c, &[]));
        assert_eq!((after.driver.as_str(), after.device.as_deref()), ("ASIO", Some("Xone:DB2 USB ASIO driver")));
        assert_eq!(after.mixing, MixingMode::External, "the mixer's card is played as an external mixer, as in Set Up Harvesta");
        assert_eq!((after.rate, after.buffer), (crate::outputs::DB2_RATE, crate::outputs::DB2_BUFFER));
        // undo is the snapshot from before
        assert_eq!(before.key(), own().key());
    }

    #[test]
    fn the_mixer_on_the_wrong_driver_is_moved_to_asio() {
        let it = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "WASAPI", 48000, 512));
        assert_eq!(it.fixable, Some(Fixable::MixerCard));
        let c = cards();
        let after = apply(&own(), &plan(&[it], &own(), &facts(&c, &[])), &facts(&c, &[]));
        assert_eq!(after.driver, "ASIO");
    }

    #[test]
    fn a_wrong_rate_and_a_wrong_buffer_are_fixed_with_the_gig_values() {
        let it = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "ASIO", 44100, 512));
        assert_eq!(it.fixable, Some(Fixable::Rate(48000)));
        let after = apply(&own(), &plan(&[it], &own(), &facts(&[], &[])), &facts(&[], &[]));
        assert_eq!(after.rate, 48000);
        let it = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "ASIO", 48000, 128));
        assert_eq!(it.fixable, Some(Fixable::Buffer(crate::pregig::GIG_BUFFER)));
        let p = plan(&[it], &own(), &facts(&[], &[]));
        assert!(p[0].lines[0].contains("256 frames") && p[0].lines[0].contains("512 frames"), "{:?}", p[0].lines);
        assert_eq!(apply(&own(), &p, &facts(&[], &[])).buffer, 512);
    }

    #[test]
    fn a_rig_that_plays_on_the_wrong_card_or_buffer_is_fixed_too() {
        let rig = crate::pregig::RigExpect { name: "Home".into(), card: "USB Audio Interface".into(), buffer: 128, devices: vec![], midi: vec![] };
        let it = crate::pregig::rig_stream_item(&stream("Speakers (Realtek(R) Audio)", "WASAPI", 48000, 256), &rig);
        assert_eq!(it.fixable, Some(Fixable::RigCard("USB Audio Interface".into())));
        let c = vec![dev("WASAPI", "USB Audio Interface", 4)];
        let after = apply(&own(), &plan(&[it], &own(), &facts(&c, &[])), &facts(&c, &[]));
        assert_eq!(after.device.as_deref(), Some("USB Audio Interface"));
        let it = crate::pregig::rig_stream_item(&stream("USB Audio Interface", "WASAPI", 48000, 256), &rig);
        assert_eq!(it.fixable, Some(Fixable::Buffer(128)));
    }

    #[test]
    fn a_card_that_is_not_listed_cannot_be_fixed_and_stays_as_instructions() {
        let it = crate::pregig::stream_item(&stream("Speakers (Realtek(R) Audio)", "WASAPI", 44100, 256));
        let c = vec![dev("WASAPI", "Speakers (Realtek(R) Audio)", 2)];
        assert!(plan(&[it.clone()], &own(), &facts(&c, &[])).is_empty(), "no mixer listed: nothing to choose");
        assert!(!it.fix.is_empty(), "the instructions are still there");
    }

    #[test]
    fn a_plugged_in_controller_without_a_mapping_gets_its_ready_made_mapping() {
        let known = crate::rig::KNOWN.iter().find(|k| k.kind == crate::rig::Kind::Controller && k.midi_name.is_some() && k.mapping.is_some());
        let Some(known) = known else { return };
        let found = vec![crate::rig::Found { known, count: 1, driver: crate::rig::Driver::NotNeeded }];
        let port = format!("{} MIDI", known.midi_name.unwrap());
        let items = mapping_items(&found, &[port.clone()], &[]);
        assert_eq!(items.len(), 1, "one controller, no mapping: one item");
        assert_eq!(items[0].level, Level::Fix);
        let before = own();
        let p = plan(&items, &before, &facts(&[], &[]));
        assert!(p[0].lines[0].contains(&port), "{:?}", p[0].lines);
        let after = apply(&before, &p, &facts(&[], &[]));
        assert_eq!(after.maps.len(), 1, "the mapping is added");
        assert_eq!(before.maps.len(), 0, "and the snapshot to undo to is untouched");
        // already mapped: nothing to fix
        assert!(mapping_items(&found, &[port.clone()], &[port]).is_empty());
        // not plugged in: nothing to fix
        assert!(mapping_items(&found, &[], &[]).is_empty());
    }

    #[test]
    fn windows_side_items_carry_no_fix_and_show_instructions_only() {
        let power = crate::devprobe::Power { plan: "Balanced".into(), plan_guid: "x".into(), overlay_guid: Some(crate::devprobe::OVERLAY_SAVER.into()), on_ac: false, usb_suspend: Some(1), sleep_s: Some(600), hibernate_s: None, screen_s: Some(300), lid: Some(1) };
        let items = crate::pregig::power_items(Some(&power), false);
        assert!(items.iter().any(|i| i.level == Level::Fix), "the power items do flag problems");
        for i in &items {
            assert!(i.fixable.is_none(), "{}: a Windows setting is never changed by Harvesta", i.title);
        }
        for i in [crate::pregig::db2_device_item(None, None, &[]), crate::pregig::x1_item("X", "A+C", None, None), crate::pregig::cpus_item(None), crate::pregig::awake_item(None)] {
            assert!(i.fixable.is_none(), "{}", i.title);
        }
        let plans = plan(&items, &own(), &facts(&cards(), &[]));
        assert!(plans.is_empty(), "nothing to plan for Windows settings");
        assert!(items.iter().filter(|i| i.level == Level::Fix).all(|i| !i.fix.is_empty()), "each still says what to do");
    }

    #[test]
    fn cancelling_at_the_preview_changes_nothing() {
        // the preview is `plan` alone: it never writes. Applying is a separate step the user confirms.
        let it = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "ASIO", 44100, 512));
        let state = own();
        let key = state.key();
        let _preview = plan(&[it], &state, &facts(&[], &[]));
        assert_eq!(state.key(), key);
    }

    /// Several fixable items are planned together and applied together, and nothing is changed by the planning.
    #[test]
    fn several_fixable_items_are_applied_together_and_the_state_before_is_the_undo() {
        let rate = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "ASIO", 44100, 512));
        let buf = crate::pregig::stream_item(&stream("Xone:DB2 USB ASIO driver", "ASIO", 48000, 128));
        let (before, c) = (own(), cards());
        let plans = plan(&[rate, buf], &before, &facts(&c, &[]));
        assert_eq!(plans.len(), 2, "one plan per fixable item");
        let key = before.key();
        let after = apply(&before, &plans, &facts(&c, &[]));
        assert_eq!((after.rate, after.buffer), (48000, crate::pregig::GIG_BUFFER));
        assert_eq!(before.key(), key, "the state before is untouched: it is what undo restores");
    }

    /// The ready-made-mapping test must have a controller to work on: if the known list loses its last one, this fails instead of the other test passing silently.
    #[test]
    fn a_known_controller_with_a_ready_made_mapping_exists_for_the_mapping_fix() {
        let known = crate::rig::KNOWN.iter().find(|k| k.kind == crate::rig::Kind::Controller && k.midi_name.is_some() && k.mapping.is_some());
        assert!(known.is_some(), "no known controller has a MIDI name and a ready-made mapping");
        let k = known.unwrap();
        let port = format!("{} MIDI", k.midi_name.unwrap());
        let found = vec![crate::rig::Found { known: k, count: 1, driver: crate::rig::Driver::NotNeeded }];
        let items = mapping_items(&found, &[port.clone()], &[]);
        assert_eq!(items.len(), 1);
        let after = apply(&own(), &plan(&items, &own(), &facts(&[], &[])), &facts(&[], &[]));
        assert_eq!(after.maps.len(), 1);
        // after the fix the controller has a mapping on its port: the check has nothing to fix
        assert!(mapping_items(&found, &[port.clone()], &[port]).is_empty());
    }

    /// After a fix the check, run again on the new state, no longer marks the item.
    #[test]
    fn the_check_run_again_on_the_fixed_state_has_nothing_left_to_fix() {
        let it = crate::pregig::stream_item(&stream("Speakers (Realtek(R) Audio)", "WASAPI", 44100, 256));
        assert_eq!(it.level, Level::Fix);
        let c = cards();
        let after = apply(&own(), &plan(&[it], &own(), &facts(&c, &[])), &facts(&c, &[]));
        let again = crate::pregig::stream_item(&stream(after.device.as_deref().unwrap(), &after.driver, after.rate, after.buffer));
        assert_ne!(again.level, Level::Fix, "{}: {}", again.title, again.detail);
        assert!(again.fixable.is_none());
    }
}
