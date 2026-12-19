//! HV-085: Controller Manager > Edit... > Export as Traktor .tsi: a Generic MIDI or Generic Keyboard
//! mapping written in Traktor's mapping format (the same chunks the importer in midi.rs reads: DIOM,
//! DEVS, DEVI, DDAT with DDPT ports, DDDC definitions and DDCB assignments). The layout was checked
//! by importing into Traktor 4.4.1 and exporting back (11 Nov 2026). Commands are
//! Traktor's own numbers (traktor_commands.rs); a row whose control Traktor has no command for is
//! left out and named.

use crate::keyboard::{Assign, Combo, Ctl, CtlType, Device, Io, Mapping, Mode, Target};
use eframe::egui::Key;
use crate::midi::{EncMode, MidiSrc, Port};
use crate::traktor_commands as tc;

fn frame(tag: &str, body: &[u8]) -> Vec<u8> {
    let mut v = tag.as_bytes().to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    v
}

fn ustr(s: &str) -> Vec<u8> {
    let mut v = (s.encode_utf16().count() as u32).to_be_bytes().to_vec();
    for u in s.encode_utf16() {
        v.extend(u.to_be_bytes());
    }
    v
}

fn counted(items: Vec<Vec<u8>>) -> Vec<u8> {
    let mut v = (items.len() as u32).to_be_bytes().to_vec();
    v.extend(items.concat());
    v
}

fn be(xs: &[u32]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_be_bytes()).collect()
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            s.push(if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// SetValueTo as the importer reads it: a whole number for lists and counts, a float otherwise.
fn value_bits(v: f32) -> u32 {
    if v >= 0.0 && v.fract() == 0.0 && v < 0x0080_0000 as f32 { v as u32 } else { v.to_bits() }
}

/// Traktor's command number for a row, and the interaction mode and value it needs when the
/// command stands for several controls (hotcue N, next / previous, up / down). None: Traktor has
/// no command for it.
pub fn command_for(a: &Assign) -> Option<(u32, Option<u32>, Option<f32>)> {
    use Ctl::*;
    Some(match a.ctl {
        // the hotcue's number as the value, counted from 0 ("HotCue 3" is 2), in the row's own
        // mode (Hold or Direct)
        Hotcue(n) => (2328, Some(if a.mode == Mode::Hold { 2 } else { 3 }), Some(n as f32)),
        DeleteHotcue(n) => (2331, Some(if a.mode == Mode::Hold { 2 } else { 3 }), Some(n as f32)),
        NextCue => (2306, Some(5), None),
        PrevCue => (2306, Some(6), None),
        SemitoneUp => (403, Some(5), None),
        SemitoneDown => (403, Some(6), None),
        TempoBendUp => (406, Some(5), None),
        TempoBendDown => (406, Some(6), None),
        // Deck Flavor Selector: Stem Deck is 2, Track Deck 0
        StemDeck if a.mode == Mode::Direct => (2302, None, Some(if a.value >= 0.5 { 2.0 } else { 0.0 })),
        StemDeck => (2302, None, None),
        // an Effect Selector's place along the FX Pre-Selection, as its list position
        FxEffect(_) if a.mode == Mode::Direct => (tc::TABLE.iter().find(|c| tc::simple_ctl(c.id) == Some(a.ctl))?.id, None, Some((a.value * (crate::fx::ALL_FX.len() - 1) as f32).round())),
        c => (tc::TABLE.iter().find(|t| tc::simple_ctl(t.id) == Some(c))?.id, None, None),
    })
}

fn mode_code(m: Mode) -> u32 {
    match m {
        Mode::Toggle => 1,
        Mode::Hold => 2,
        Mode::Direct => 3,
        Mode::Inc => 5,
        Mode::Dec => 6,
        Mode::Reset => 7,
    }
}

/// The settings after the two modifier conditions (fields 19-29) as Traktor writes them, checked
/// against its own exports and NI's shipped mappings (11 Nov 2026): the controller range (0..1),
/// the MIDI range (0..127) and the rest. Zeros here make an LED's range 0..0, so it never lights.
fn tail(ctype: u32) -> [u32; 11] {
    if ctype == 1 {
        // faders and knobs: float ranges (1.0) and a resolution of 1/16
        [2, 0, 2, 0x3F80_0000, 0, 127, 0, 1, 2, 0x3D80_0000, 0]
    } else {
        [1, 0, 1, 1, 0, 127, 0, 0, 1, 1, 0]
    }
}

/// One assignment (CMAI) for binding `idx`.
/// `key`: a computer-keyboard row. A key is always a button to Traktor, whatever the row's
/// Type of Controller says (a row on a fader or knob defaults to Fader / Knob, and Traktor reads
/// a keyboard row written as a fader as "set to 0": capture 15 Nov, F11 pulled deck A's fader
/// to the bottom).
fn cmai(idx: u32, a: &Assign, key: bool) -> Option<Vec<u8>> {
    let (cmd, mode, value) = command_for(a)?;
    let out = a.io == Io::Out;
    let ctype = if out {
        65535
    } else if key {
        0
    } else {
        match a.ctype {
            CtlType::FaderKnob => 1,
            CtlType::Encoder => 2,
            _ => 0,
        }
    };
    let mode = if out { 8 } else { mode.unwrap_or(mode_code(a.mode)) };
    let deck = match a.target {
        Target::Deck(d) => d as u32,
        Target::FxUnit(u) => u as u32,
        Target::DeviceTarget => 0xFFFF_FFFF,
        Target::Global => 0,
    };
    let modifier = a.ctl.kind() == crate::keyboard::Kind::Modifier;
    // a button's "Set to value" (field 9 says it is set; Traktor ignores field 11 without it): a
    // hotcue's number, a list place, a modifier's value, a Direct button's value
    let set = !out && ctype == 0 && (value.is_some() || modifier || a.mode == Mode::Direct);
    let value = if out { 0.0 } else { value.unwrap_or(if a.mode == Mode::Direct || modifier { a.value } else { 0.0 }) };
    // field 10 is 2 in Direct mode on a fader, a knob, or a button setting a continuous control,
    // as Traktor writes it (NI's Maschine MK2 template: a button on Seek Position is type 0,
    // mode 3, set 1, field 10 = 2, the value a float)
    let continuous = a.ctl.kind() == crate::keyboard::Kind::Continuous;
    let f10 = if mode == 3 && (ctype == 1 || (ctype == 0 && continuous)) { 2 } else { 1 };
    // a knob or fader's "set to value" is always a float (1.0 too); only list places, hotcue
    // numbers and modifier values are whole numbers (capture 15 Nov: a Volume row set to 1 written
    // as the integer 1 put the fader at the bottom)
    let raw = if a.ctl.kind() == crate::keyboard::Kind::Continuous { value.to_bits() } else { value_bits(value) };
    // field 6 is Soft Takeover (HV-106: set on 688 of 2542 fader and knob assignments across NI's
    // shipped Generic mappings, never on a button; only Direct faders and knobs have it)
    let soft = !out && ctype == 1 && mode == 3 && a.soft;
    let mut d = be(&[4, ctype, mode, deck, 0, a.invert as u32, soft as u32, 0x40A0_0000, 0, set as u32, f10, raw]);
    d.extend(ustr(&a.comment));
    let mut rest = [0u32; 17];
    for (k, c) in a.cond.iter().enumerate() {
        if let Some((m, v)) = c {
            rest[k * 3] = 2548 + *m as u32; // fields 13 / 16: the modifier
            rest[k * 3 + 2] = *v as u32; // fields 15 / 18: its value
        }
    }
    rest[6..].copy_from_slice(&tail(ctype));
    d.extend(be(&rest));
    let mut v = be(&[idx, out as u32, cmd]);
    v.extend(frame("CMAD", &d));
    Some(frame("CMAI", &v))
}

/// What an export did: the file's text and the rows left out, each with its reason.
pub struct Exported {
    pub text: String,
    pub left_out: Vec<String>,
}

/// The file around one device: DIOM > DEVS > DEVI (name) > DDAT with the ports (DDPT), the
/// definitions (DDDC) and the assignments with one binding per row (DDCB: CMAS, DCBM). Traktor 4.4.1
/// keeps only the first row of a binding number that several rows share, so each row gets its own.
fn device_file(entry: &str, device: &str, ports: (&str, &str), defs: Vec<Vec<u8>>, rows: Vec<(String, Vec<u8>)>) -> String {
    let bm: Vec<Vec<u8>> = rows.iter().enumerate().map(|(i, (name, _))| frame("DCBM", &[(i as u32 + 1).to_be_bytes().to_vec(), ustr(name)].concat())).collect();
    let maps: Vec<Vec<u8>> = rows.into_iter().map(|r| r.1).collect();
    let ddcb = [frame("CMAS", &counted(maps)), frame("DCBM", &counted(bm))].concat();
    let ddat = [frame("DDPT", &[ustr(ports.0), ustr(ports.1)].concat()), frame("DDDC", &frame("DDCI", &counted(defs))), frame("DDCB", &ddcb)].concat();
    let devi = frame("DEVI", &[ustr(device), frame("DDAT", &ddat)].concat());
    let diom = frame("DIOM", &[frame("DIOI", &1u32.to_be_bytes()), frame("DEVS", &counted(vec![devi]))].concat());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<NIXML><TraktorSettings><Entry Name=\"{entry}\" Type=\"3\" Value=\"{}\"></Entry></TraktorSettings></NIXML>\n",
        base64(&diom)
    )
}

/// A mapping as a Traktor mapping file (.tsi): a Generic MIDI device, or the Generic Keyboard.
pub fn export(m: &Mapping) -> Option<Exported> {
    match &m.device {
        Device::Midi { input, output } => Some(export_midi(m, input, output)),
        Device::Keyboard => Some(export_keyboard(m)),
    }
}

fn export_midi(m: &Mapping, input: &Port, output: &Port) -> Exported {
    let port = |p: &Port| match p {
        Port::All => "All Ports".to_string(),
        Port::None => "None".to_string(),
        Port::Name(n) => n.clone(),
    };
    // one definition per MIDI message, one binding per row
    let mut defs: Vec<(MidiSrc, EncMode)> = Vec::new();
    let mut rows = Vec::new();
    let mut left_out = Vec::new();
    for a in &m.rows {
        let Some(src) = a.midi else {
            left_out.push(format!("{}: no MIDI message (a keyboard key only)", a.ctl.name()));
            continue;
        };
        if !defs.iter().any(|(s, _)| *s == src) {
            defs.push((src, a.enc));
        }
        match cmai(rows.len() as u32 + 1, a, false) {
            Some(c) => rows.push((src.text(), c)),
            None => left_out.push(format!("{}: Traktor has no command for it", a.ctl.name())),
        }
    }
    let defs = defs
        .iter()
        .map(|(s, e)| {
            let mut d = ustr(&s.text());
            d.extend(be(&[5, 0, 0x3F80_0000, if *e == EncMode::E3F41 { 0 } else { 1 }, 0xFFFF_FFFF]));
            frame("DCDT", &d)
        })
        .collect();
    Exported { text: device_file("DeviceIO.Config.Controller", "Generic MIDI", (&port(input), &port(output)), defs, rows), left_out }
}

/// Traktor's name for a key, as its keyboard Learn writes it (Traktor 4.4.1, 11 Nov 2026: "A",
/// "1", "F5", "Space", ",", "Delete", "Up"/"Down"/"Left"/"Right"). None for a key whose name in
/// Traktor has not been checked: such a row is left out, not written under a guessed name.
pub fn traktor_key(k: Key) -> Option<String> {
    use Key::*;
    let name = k.name();
    Some(match k {
        ArrowUp => "Up".into(),
        ArrowDown => "Down".into(),
        ArrowLeft => "Left".into(),
        ArrowRight => "Right".into(),
        Space => "Space".into(),
        Delete => "Delete".into(),
        Comma => ",".into(),
        Num0 | Num1 | Num2 | Num3 | Num4 | Num5 | Num6 | Num7 | Num8 | Num9 => name.trim_start_matches("Num").into(),
        _ if name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase() => name.into(),
        _ if name.len() >= 2 && name.starts_with('F') && name[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => name.into(),
        _ => return None,
    })
}

/// A key with its modifiers as Traktor names it: Alt, Ctrl, Shift in that order ("Alt+Ctrl+A",
/// "Ctrl+Shift+Up", "Alt+Shift+Left").
pub fn traktor_combo(c: &Combo) -> Option<String> {
    let mut s = String::new();
    if c.alt {
        s += "Alt+";
    }
    if c.ctrl {
        s += "Ctrl+";
    }
    if c.shift {
        s += "Shift+";
    }
    Some(s + &traktor_key(c.key)?)
}

fn export_keyboard(m: &Mapping) -> Exported {
    let mut defs: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut left_out = Vec::new();
    for a in &m.rows {
        let Some(combo) = a.key else {
            left_out.push(format!("{}: no key", a.ctl.name()));
            continue;
        };
        let Some(name) = traktor_combo(&combo) else {
            left_out.push(format!("{} on {}: Traktor's name for this key has not been checked yet", a.ctl.name(), combo.text()));
            continue;
        };
        if !defs.contains(&name) {
            defs.push(name.clone());
        }
        match cmai(rows.len() as u32 + 1, a, true) {
            Some(c) => rows.push((name, c)),
            None => left_out.push(format!("{}: Traktor has no command for it", a.ctl.name())),
        }
    }
    // a key's definition: 1, 0, 1.0, 3, -1 (a MIDI message's starts 5 or 7)
    let defs = defs.iter().map(|n| frame("DCDT", &[ustr(n), be(&[1, 0, 0x3F80_0000, 3, 0xFFFF_FFFF])].concat())).collect();
    Exported { text: device_file("DeviceIO.Config.Keyboard", "Generic Keyboard", ("Keyboard", ""), defs, rows), left_out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::Kind;

    /// The rows as the importer gives them back, compared field by field.
    fn same(a: &Assign, b: &Assign) -> bool {
        a.ctl == b.ctl && a.io == b.io && a.target == b.target && a.midi == b.midi && a.cond == b.cond && a.comment == b.comment && a.invert == b.invert && a.soft == b.soft && (a.io == Io::Out || (a.mode == b.mode && a.ctype == b.ctype && (a.value - b.value).abs() < 1e-6 && (a.ctype != CtlType::Encoder || a.enc == b.enc)))
    }

    #[test]
    fn a_generic_midi_mapping_goes_out_as_tsi_and_comes_back_the_same() {
        // the guided set-up's whole mapping (SHIFT, shifted rows under M1, LED rows, an encoder)
        let at = crate::rig::shift_at();
        let mut learned: Vec<Option<MidiSrc>> = vec![None; crate::rig::GUIDE.len()];
        for (k, (_, ctl, _)) in crate::rig::GUIDE.iter().enumerate().take(at) {
            learned[k] = Some(if ctl.kind() == Kind::Continuous { MidiSrc::cc(0, k as u8) } else { MidiSrc::note(0, 40 + k as u8) });
        }
        learned[at] = Some(MidiSrc::note(1, 100));
        learned[at + 1] = learned[0];
        learned[at + 2] = Some(MidiSrc::note(1, 101));
        learned[at + 3] = Some(MidiSrc::note(1, 102));
        let mut m = crate::rig::guided_mapping("Pads", Some("Pads Out"), &learned);
        // HV-197: the guide's jog rows have no Traktor command, so a TSI cannot carry them (the export
        // says so by name); the round trip covers the rest
        m.rows.retain(|r| !matches!(r.ctl, Ctl::JogTurn | Ctl::JogTouch));
        // and rows the guide does not make: hotcues, next cue, a fader set by a button, an FX
        // unit knob, Device Target, a comment, an inverted fader, a second modifier condition
        let mut extra = |ctl: Ctl, src: MidiSrc, f: &dyn Fn(&mut Assign)| {
            let mut a = Assign::new(ctl);
            a.midi = Some(src);
            f(&mut a);
            m.rows.push(a);
        };
        extra(Ctl::Hotcue(4), MidiSrc::note(2, 1), &|a| {
            a.mode = Mode::Hold;
            a.target = Target::Deck(2);
        });
        extra(Ctl::NextCue, MidiSrc::note(2, 2), &|a| a.target = Target::DeviceTarget);
        extra(Ctl::Volume, MidiSrc::note(2, 3), &|a| {
            a.mode = Mode::Direct;
            a.ctype = CtlType::Button;
            a.value = 0.5;
            a.target = Target::Deck(3);
            a.comment = "half volume D".into();
        });
        extra(Ctl::FxKnob(1), MidiSrc::cc(2, 4), &|a| a.target = Target::FxUnit(1));
        extra(Ctl::Filter, MidiSrc::cc(2, 5), &|a| {
            a.invert = true;
            a.soft = true;
            a.target = Target::Deck(0);
            a.cond = [Some((0, 1)), Some((2, 3))];
        });
        extra(Ctl::LoopSize, MidiSrc::cc(2, 6), &|a| {
            a.ctype = CtlType::Encoder;
            a.enc = EncMode::E3F41;
            a.target = Target::Deck(1);
        });
        let ex = export(&m).expect("a MIDI mapping");
        assert!(ex.left_out.is_empty(), "{:?}", ex.left_out);
        let imp = crate::midi::import_tsi_midi(&ex.text);
        assert_eq!(imp.devices.len(), 1, "{:?}", imp.notes);
        let d = &imp.devices[0];
        assert!(d.unmapped.is_empty(), "{:?}", d.unmapped);
        assert_eq!((d.input.clone(), d.output.clone()), (Port::Name("Pads".into()), Port::Name("Pads Out".into())));
        assert_eq!(d.rows.len(), m.rows.len());
        for (a, (_, b)) in m.rows.iter().zip(&d.rows) {
            assert!(same(a, b), "\nout {a:?}\nback {b:?}");
        }
        // SHIFT held, shifted rows under M1 = 1, the LED rows
        let back = |c: Ctl, io: Io| d.rows.iter().map(|r| &r.1).find(|r| r.ctl == c && r.io == io).unwrap();
        assert_eq!(back(Ctl::Modifier(0), Io::In).mode, Mode::Hold);
        assert_eq!(back(Ctl::KeyLock, Io::In).cond[0], Some((0, 1)));
        assert_eq!(back(Ctl::PlayPause, Io::Out).midi, learned[0]);
        assert!(ex.text.starts_with("<?xml") && ex.text.contains("DeviceIO.Config.Controller"));
    }

    /// A row of the file as Traktor reads it: (binding number, its bound name, Out, command, the
    /// settings fields 0-11 then 13-29).
    type Raw = (u32, String, bool, u32, Vec<u32>);

    /// The rows of an exported file, read the way Traktor lays them out, and the definitions' names.
    fn raw_rows(text: &str, entry: &str) -> (String, Vec<Raw>, Vec<String>) {
        use crate::x1::{base64_decode, be32, tsi_chunks, tsi_string, tsi_value};
        let blob = base64_decode(tsi_value(text, entry).unwrap()).unwrap();
        let diom = tsi_chunks(&blob).into_iter().find(|c| c.0 == "DIOM").unwrap().1;
        let devs = tsi_chunks(diom).into_iter().find(|c| c.0 == "DEVS").unwrap().1;
        let devi = tsi_chunks(&devs[4..]).into_iter().find(|c| c.0 == "DEVI").unwrap().1;
        let (device, used) = tsi_string(devi).unwrap();
        let ddat = tsi_chunks(&devi[used..]).into_iter().find(|c| c.0 == "DDAT").unwrap().1;
        let (mut rows, mut names, mut defs) = (Vec::new(), std::collections::HashMap::new(), Vec::new());
        for (tag, body) in tsi_chunks(ddat) {
            if tag == "DDDC" {
                let ddci = tsi_chunks(body).into_iter().find(|c| c.0 == "DDCI").unwrap().1;
                for (_, d) in tsi_chunks(&ddci[4..]) {
                    defs.push(tsi_string(d).unwrap().0);
                }
            }
            if tag != "DDCB" {
                continue;
            }
            for (t, part) in tsi_chunks(body) {
                for (_, e) in tsi_chunks(&part[4..]) {
                    if t == "DCBM" {
                        let (n, _) = tsi_string(&e[4..]).unwrap();
                        assert!(names.insert(be32(e, 0).unwrap(), n).is_none(), "a binding number twice");
                    } else {
                        let cmad = tsi_chunks(&e[12..]).into_iter().find(|c| c.0 == "CMAD").unwrap().1;
                        let mut f: Vec<u32> = (0..12).map(|i| be32(cmad, i * 4).unwrap()).collect();
                        let (_, used) = tsi_string(&cmad[48..]).unwrap();
                        f.extend(cmad[48 + used..].chunks(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])));
                        rows.push((be32(e, 0).unwrap(), String::new(), be32(e, 4).unwrap() == 1, be32(e, 8).unwrap(), f));
                    }
                }
            }
        }
        for r in &mut rows {
            r.1 = names.get(&r.0).cloned().unwrap_or_default();
        }
        (device, rows, defs)
    }

    #[test]
    fn the_file_is_laid_out_as_traktor_keeps_it() {
        // what Traktor 4.4.1 dropped or reset on 11 Nov 2026: rows sharing a binding number (all LED
        // rows, a shifted row on SHIFT's button), hotcue / modifier values without the "set" flag,
        // hotcues counted from 1, LED ranges of 0..0
        let mut m = Mapping::generic_midi();
        let mut row = |ctl: Ctl, io: Io, src: MidiSrc, f: &dyn Fn(&mut Assign)| {
            let mut a = if io == Io::Out { Assign::out(ctl) } else { Assign::new(ctl) };
            a.midi = Some(src);
            a.target = Target::Deck(0);
            f(&mut a);
            m.rows.push(a);
        };
        row(Ctl::PlayPause, Io::In, MidiSrc::note(0, 60), &|a| a.cond[0] = Some((0, 0)));
        row(Ctl::PlayPause, Io::Out, MidiSrc::note(0, 60), &|_| {});
        row(Ctl::KeyLock, Io::In, MidiSrc::note(0, 60), &|a| a.cond[0] = Some((0, 1)));
        row(Ctl::Modifier(0), Io::In, MidiSrc::note(1, 100), &|a| {
            a.mode = Mode::Hold;
            a.value = 1.0;
            a.target = Target::Global;
        });
        row(Ctl::Hotcue(2), Io::In, MidiSrc::note(2, 3), &|a| a.mode = Mode::Hold);
        row(Ctl::Volume, Io::In, MidiSrc::cc(0, 23), &|a| {
            a.ctype = CtlType::FaderKnob;
            a.mode = Mode::Direct;
        });
        let ex = export(&m).unwrap();
        let (device, rows, defs) = raw_rows(&ex.text, "DeviceIO.Config.Controller");
        assert_eq!(device, "Generic MIDI");
        assert_eq!(rows.len(), 6);
        // one binding per row, each named; one definition per message, named Traktor's way
        let idx: std::collections::BTreeSet<u32> = rows.iter().map(|r| r.0).collect();
        assert_eq!(idx.len(), 6);
        assert_eq!(rows[0].1, "Ch01.Note.C4");
        assert_eq!((rows[1].1.as_str(), rows[2].1.as_str()), ("Ch01.Note.C4", "Ch01.Note.C4"));
        assert_eq!(defs, ["Ch01.Note.C4", "Ch02.Note.E7", "Ch03.Note.D#-1", "Ch01.CC.023"]);
        // the LED row: Output mode, the LED ranges 0..1 and 0..127
        let led = &rows[1];
        assert!(led.2);
        assert_eq!((led.4[1], led.4[2], led.4[11]), (65535, 8, 0));
        assert_eq!(&led.4[18..29], &[1, 0, 1, 1, 0, 127, 0, 0, 1, 1, 0]);
        // the modifier set to 1 and HotCue 3 (2): "set" on
        assert_eq!((rows[3].3, rows[3].4[9], rows[3].4[11]), (2548, 1, 1));
        assert_eq!((rows[4].3, rows[4].4[2], rows[4].4[9], rows[4].4[11]), (2328, 2, 1, 2));
        // the shifted row keeps its condition (M1 = 1)
        assert_eq!((rows[2].3, rows[2].4[12], rows[2].4[14]), (400, 2548, 1));
        // the fader: Direct with field 10 at 2 and float ranges
        assert_eq!((rows[5].4[1], rows[5].4[2], rows[5].4[9], rows[5].4[10]), (1, 3, 0, 2));
        assert_eq!(rows[5].4[21], 0x3F80_0000);
        // and Harvesta reads it back the same
        let imp = crate::midi::import_tsi_midi(&ex.text);
        let back: Vec<&Assign> = imp.devices[0].rows.iter().map(|r| &r.1).collect();
        assert_eq!(back.len(), 6);
        assert_eq!((back[4].ctl, back[4].mode), (Ctl::Hotcue(2), Mode::Hold));
        assert_eq!(back[0].midi, Some(MidiSrc::note(0, 60)));
    }

    /// HV-122: Deck Flavor (2302) exports for keys as a toggle and as Stem Deck / Track Deck direct sets.
    #[test]
    fn deck_flavor_exports_as_2302() {
        let mut m = Mapping::empty("Flavor");
        for (k, mode, v) in [(Key::F1, Mode::Toggle, 1.0f32), (Key::F2, Mode::Direct, 1.0), (Key::F3, Mode::Direct, 0.0)] {
            let mut a = Assign::new(Ctl::StemDeck);
            a.key = Some(Combo::new(k));
            a.target = Target::Deck(0);
            a.mode = mode;
            a.value = v;
            m.rows.push(a);
        }
        let ex = export(&m).unwrap();
        assert!(ex.left_out.is_empty(), "{:?}", ex.left_out);
        let (_, rows, _) = raw_rows(&ex.text, "DeviceIO.Config.Keyboard");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.3 == 2302), "{:?}", rows.iter().map(|r| r.3).collect::<Vec<_>>());
        // Stem Deck writes the value 2 in field 11, Track Deck 0 (Traktor's Deck Flavor Selector)
        assert_eq!(rows[1].4[11], 2);
        assert_eq!(rows[2].4[11], 0);
    }

    /// A key that sets a fader or knob to a value: written, then read back from the .tsi, the row
    /// is a button (type 0) in Direct mode with "set to value" on, field 10 = 2 and the value as a
    /// float, the way Traktor writes one (the capture keys of 15 Nov went out as faders and set
    /// every control to 0).
    #[test]
    fn a_key_setting_a_knob_value_round_trips_as_a_set_to_value_button() {
        let mut m = Mapping::empty("Set values");
        for (ctl, v, k) in [(Ctl::Volume, 0.25f32, Key::F1), (Ctl::EqLow, 0.5, Key::F2), (Ctl::Volume, 1.0, Key::F3), (Ctl::Volume, 0.0, Key::F4)] {
            let mut a = Assign::new(ctl);
            assert_eq!(a.ctype, CtlType::FaderKnob, "a knob row defaults to Fader / Knob");
            a.key = Some(Combo::new(k));
            a.target = Target::Deck(0);
            a.mode = Mode::Direct;
            a.value = v;
            m.rows.push(a);
        }
        let ex = export(&m).unwrap();
        assert!(ex.left_out.is_empty(), "{:?}", ex.left_out);
        let (_, rows, _) = raw_rows(&ex.text, "DeviceIO.Config.Keyboard");
        assert_eq!(rows.len(), 4);
        for (r, want) in rows.iter().zip([0.25f32, 0.5, 1.0, 0.0]) {
            let f = &r.4;
            assert_eq!((f[1], f[2], f[9], f[10]), (0, 3, 1, 2), "{} (cmd {}): type, mode, set, field 10", r.1, r.3);
            assert_eq!(f32::from_bits(f[11]), want, "{}: the value", r.1);
        }
        assert_eq!((rows[0].3, rows[2].3), (102, 102), "Volume Adjust");
        // a MIDI fader on the same control stays a fader that follows the controller
        let mut a = Assign::new(Ctl::Volume);
        a.midi = Some(MidiSrc::cc(0, 7));
        a.target = Target::Deck(0);
        let raw = cmai(1, &a, false).unwrap();
        let cmad = raw.windows(4).position(|w| w == b"CMAD").unwrap() + 8;
        let f = |i: usize| u32::from_be_bytes([raw[cmad + i * 4], raw[cmad + i * 4 + 1], raw[cmad + i * 4 + 2], raw[cmad + i * 4 + 3]]);
        assert_eq!((f(1), f(9), f(10)), (1, 0, 2));
    }

    #[test]
    fn a_keyboard_mapping_goes_out_with_traktors_key_names() {
        let mut m = Mapping::empty("My Keys");
        let mut key = |ctl: Ctl, c: Combo| {
            let mut a = Assign::new(ctl);
            a.key = Some(c);
            a.target = Target::Deck(0);
            m.rows.push(a);
        };
        key(Ctl::PlayPause, Combo::new(Key::Space));
        key(Ctl::Cue, Combo { key: Key::A, shift: false, ctrl: true, alt: true });
        key(Ctl::Sync, Combo::shift(Key::ArrowUp));
        key(Ctl::KeyLock, Combo::new(Key::F5));
        key(Ctl::Hotcue(0), Combo::new(Key::Num1));
        key(Ctl::Hotcue(1), Combo::new(Key::Comma));
        key(Ctl::Hotcue(2), Combo::new(Key::Escape)); // Traktor's name for it not checked: left out
        let ex = export(&m).unwrap();
        assert_eq!(ex.left_out.len(), 1, "{:?}", ex.left_out);
        assert!(ex.left_out[0].contains("not been checked"), "{:?}", ex.left_out);
        let (device, rows, defs) = raw_rows(&ex.text, "DeviceIO.Config.Keyboard");
        assert_eq!(device, "Generic Keyboard");
        assert_eq!(defs, ["Space", "Alt+Ctrl+A", "Shift+Up", "F5", "1", ","]);
        assert_eq!(rows.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), defs);
        // HotCue 1 is 0 with "set" on
        assert_eq!((rows[4].3, rows[4].4[9], rows[4].4[11]), (2328, 1, 0));
        assert!(ex.text.contains("DeviceIO.Config.Keyboard"));
    }

    #[test]
    fn rows_traktor_has_no_command_for_are_named() {
        let mut m = Mapping::generic_midi();
        let mut a = Assign::new(Ctl::StemVolume(0));
        a.midi = Some(MidiSrc::cc(0, 1));
        m.rows.push(a);
        let mut k = Assign::new(Ctl::PlayPause);
        k.midi = None;
        m.rows.push(k);
        let ex = export(&m).unwrap();
        assert_eq!(ex.left_out.len(), 2, "{:?}", ex.left_out);
        assert_eq!(value_bits(3.0), 3);
        assert_eq!(f32::from_bits(value_bits(0.5)), 0.5);
        // a knob row set to 1.0 (or 0.0) is written as a float, never as the whole number 1
        let mut v = Assign::new(Ctl::Volume);
        v.key = Some(Combo::new(Key::A));
        v.mode = Mode::Direct;
        v.ctype = CtlType::Button;
        v.value = 1.0;
        v.target = Target::Deck(0);
        let raw = cmai(1, &v, true).unwrap();
        let cmad = raw.windows(4).position(|w| w == b"CMAD").unwrap() + 8;
        let f = |i: usize| u32::from_be_bytes([raw[cmad + i * 4], raw[cmad + i * 4 + 1], raw[cmad + i * 4 + 2], raw[cmad + i * 4 + 3]]);
        assert_eq!(f(9), 1, "set to value is on");
        assert_eq!(f32::from_bits(f(11)), 1.0);
        let mut h = Assign::new(Ctl::Hotcue(2));
        h.key = Some(Combo::new(Key::B));
        let raw = cmai(1, &h, true).unwrap();
        let cmad = raw.windows(4).position(|w| w == b"CMAD").unwrap() + 8;
        assert_eq!(u32::from_be_bytes([raw[cmad + 44], raw[cmad + 45], raw[cmad + 46], raw[cmad + 47]]), 2, "a hotcue number stays a whole number");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
    }
}

/// Build sample mappings (guided controller setup + keyboard) in memory so both
/// unit tests and the manual `C:\HvCapture\tsi\` dump reuse the exact same data.
#[cfg(test)]
fn sample_tsi_exports() -> (Mapping, String, String, Vec<String>) {
    use crate::keyboard::Kind;
    let at = crate::rig::shift_at();
    let mut learned: Vec<Option<MidiSrc>> = vec![None; crate::rig::GUIDE.len()];
    for (k, (_, ctl, _)) in crate::rig::GUIDE.iter().enumerate().take(at) {
        learned[k] = Some(if ctl.kind() == Kind::Continuous { MidiSrc::cc(0, 20 + k as u8) } else { MidiSrc::note(0, 40 + k as u8) });
    }
    learned[at] = Some(MidiSrc::note(1, 100));
    learned[at + 1] = learned[0];
    learned[at + 2] = Some(MidiSrc::note(1, 101));
    let mut m = crate::rig::guided_mapping("DECKS Test", Some("DECKS Test"), &learned);
    let mut h = Assign::new(Ctl::Hotcue(2));
    h.midi = Some(MidiSrc::note(2, 3));
    h.target = Target::Deck(0);
    m.rows.push(h);
    let ex = export(&m).unwrap();
    let rows: Vec<String> = m.rows.iter().map(|r| format!("{:?} {:?} {:?} {:?} {:?} {:?}", r.io, r.ctl, r.target, r.mode, r.midi.map(|s| s.text()), r.cond)).collect();
    // and a keyboard mapping (Traktor's key names: letters, digits, F-keys, Space, arrows, ",")
    let mut k = Mapping::empty("DECKS Keys");
    for (ctl, c) in [
        (Ctl::PlayPause, Combo::new(Key::Space)),
        (Ctl::Cue, Combo { key: Key::C, shift: false, ctrl: true, alt: true }),
        (Ctl::Sync, Combo::shift(Key::ArrowUp)),
        (Ctl::KeyLock, Combo::new(Key::F5)),
        (Ctl::Hotcue(0), Combo::new(Key::Num1)),
        (Ctl::Hotcue(2), Combo::new(Key::Comma)),
    ] {
        let mut a = Assign::new(ctl);
        a.key = Some(c);
        a.target = Target::Deck(0);
        k.rows.push(a);
    }
    let kb_xml = export(&k).unwrap().text;
    (m, ex.text, kb_xml, rows)
}

#[cfg(test)]
#[test]
fn sample_tsi_export_builds_valid_traktor_xml_in_memory() {
    let (m, midi_xml, kb_xml, rows) = sample_tsi_exports();
    assert!(!m.rows.is_empty() && rows.len() == m.rows.len());
    assert!(midi_xml.contains("<NIXML") && midi_xml.contains("Controller"));
    assert!(kb_xml.contains("<NIXML") && kb_xml.contains("Keyboard"));
}

/// HV-085: a sample export for checking in Traktor 4 (the guided set-up's mapping with SHIFT, LEDs
/// and an encoder, plus hotcues). Run with `cargo test --release write_sample_tsi -- --ignored`;
/// writes C:\HvCapture\tsi\decks-export.tsi.
#[cfg(test)]
#[test]
#[ignore = "artifact-dump: writes C:\\HvCapture\\tsi\\decks-export.tsi"]
fn write_sample_tsi() {
    let (_m, midi_xml, kb_xml, rows) = sample_tsi_exports();
    std::fs::create_dir_all(r"C:\HvCapture\tsi").unwrap();
    std::fs::write(r"C:\HvCapture\tsi\decks-export.tsi", &midi_xml).unwrap();
    std::fs::write(r"C:\HvCapture\tsi\decks-export-rows.txt", rows.join("\n")).unwrap();
    std::fs::write(r"C:\HvCapture\tsi\decks-keyboard.tsi", &kb_xml).unwrap();
}
