//! HV-085 hardening tests: mapping round trips with SHIFT conditions, rig profiles moved on a
//! copy, guided set-up edge cases, Find Moved Music on a synthetic library (generated tones in a
//! temp folder, never real music), and the buffer test against a simulated driver.

use std::path::{Path, PathBuf};

use crate::keyboard::{Ctl, Io, Mapping, Target};
use crate::midi::MidiSrc;
use crate::rig::{self, Ask, BufferTest, Counters, Profile, GUIDE};
use crate::ui_prefs2::{self as prefs2, Cat};
use crate::ui_rig::{profile_cats, Guided};

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hv085-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A guided mapping with every step learned (buttons as notes, knobs as CCs), SHIFT, and two
/// shifted jobs: one on PLAY's own note (software shift), one on a note of its own.
fn full_mapping(output: Option<&str>) -> (Mapping, Vec<Option<MidiSrc>>) {
    let at = rig::shift_at();
    let mut learned: Vec<Option<MidiSrc>> = vec![None; GUIDE.len()];
    for (k, (_, ctl, _)) in GUIDE.iter().enumerate().take(at) {
        learned[k] = Some(if ctl.kind() == crate::keyboard::Kind::Continuous { MidiSrc::cc(0, k as u8) } else { MidiSrc::note(0, 40 + k as u8) });
    }
    learned[at] = Some(MidiSrc::note(1, 100));
    learned[at + 1] = learned[0];
    learned[at + 2] = Some(MidiSrc::note(1, 101));
    (rig::guided_mapping("Pads", output, &learned), learned)
}

#[test]
fn a_guided_mapping_with_shift_survives_export_and_import() {
    let (m, _) = full_mapping(Some("Pads"));
    let text = m.to_text();
    let back = Mapping::parse_all(&text);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].to_text(), text, "the mapping file round trip is exact");
    let b = &back[0];
    // the conditions, the SHIFT row, the LED rows and the encoder survive
    let row = |c: Ctl, io: Io| b.rows.iter().find(|r| r.ctl == c && r.io == io).unwrap_or_else(|| panic!("{c:?} {io:?}"));
    assert_eq!(row(Ctl::PlayPause, Io::In).cond[0], Some((0, 0)));
    assert_eq!(row(Ctl::KeyLock, Io::In).cond[0], Some((0, 1)));
    assert_eq!(row(Ctl::SetMaster, Io::In).cond[0], Some((0, 1)));
    assert_eq!(row(Ctl::Modifier(0), Io::In).midi, Some(MidiSrc::note(1, 100)));
    assert_eq!(row(Ctl::PlayPause, Io::Out).target, Target::Deck(0));
    assert_eq!(row(Ctl::ListSelect, Io::In).ctype, crate::keyboard::CtlType::Encoder);
    assert!(rig::midi_clashes(&b.rows).is_empty(), "{:?}", rig::midi_clashes(&b.rows));
    // two mappings in one file (an export of the whole Controller Manager)
    let (other, _) = full_mapping(None);
    let both = Mapping::parse_all(&format!("{text}{}", other.to_text()));
    assert_eq!(both.len(), 2);
    assert!(both[1].rows.iter().all(|r| r.io == Io::In), "no output port: no LED rows");
}

#[test]
fn a_rig_profile_moves_on_a_copy_and_brings_only_its_parts() {
    let root = tmp("profile");
    let settings = "main_device=Xone:DB2 USB ASIO driver\nrouting=1\nlayout=Extended\nfour_decks=1\n";
    let (m, _) = full_mapping(Some("Pads"));
    let bundle = prefs2::export_bundle(&[(prefs2::SETTINGS_FILE.to_string(), settings.to_string()), (prefs2::KEYBOARD_FILE.to_string(), m.to_text())], &profile_cats());
    let p = Profile { name: "Club rig".into(), card: "Xone:DB2 USB ASIO driver".into(), devices: vec!["Xone:DB2".into()], bundle };
    let a = root.join("a");
    let path = rig::save(&a, &p).unwrap();
    // a copy (as on a USB stick), imported on "another computer"
    let stick = root.join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    let copy = stick.join("copy.rig");
    std::fs::copy(&path, &copy).unwrap();
    let b = root.join("b");
    let got = rig::import(&b, &copy).unwrap();
    assert_eq!(got, p);
    // applied: the sound card and the mapping come in, the layout of the other computer stays
    let files = prefs2::parse_bundle(&got.bundle);
    let current = |n: &str| (n == prefs2::SETTINGS_FILE).then(|| "layout=Essential\nmain_device=Speakers\n".to_string());
    let plan = prefs2::import_plan(&files, &profile_cats(), &current, &|_| true);
    let s = plan.iter().find(|(n, _)| n == prefs2::SETTINGS_FILE).map(|(_, t)| t.clone()).unwrap();
    assert!(s.contains("main_device=Xone:DB2 USB ASIO driver") && s.contains("layout=Essential") && !s.contains("layout=Extended"), "{s}");
    assert!(plan.iter().any(|(n, t)| n == prefs2::KEYBOARD_FILE && t.contains("Pads (guided set-up)")));
    assert!(!profile_cats()[Cat::Layout.idx()]);
    // a broken or foreign file is refused, nothing written
    std::fs::write(stick.join("bad.rig"), "hello").unwrap();
    assert!(rig::import(&b, &stick.join("bad.rig")).is_err());
    assert_eq!(rig::list(&b).len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_profile_name_cannot_write_outside_the_rigs_folder() {
    for bad in ["../../evil", "..\\..\\evil", "C:\\Windows\\x", "a/b", "con:1", "...", "x.rig\u{0}"] {
        let f = rig::file_name(bad);
        assert!(!f.contains('/') && !f.contains('\\') && !f.contains(':') && !f.contains('\u{0}'), "{bad} -> {f}");
        assert!(!f.starts_with(".."), "{bad} -> {f}");
        assert!(f.ends_with(".rig"));
    }
    let root = tmp("names");
    let p = Profile { name: "../../escape".into(), card: String::new(), devices: vec![], bundle: String::new() };
    let path = rig::save(&root.join("rigs"), &p).unwrap();
    assert!(path.starts_with(root.join("rigs")), "{}", path.display());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn guided_edge_cases_skip_undo_duplicates_and_no_output() {
    let at = rig::shift_at();
    // undo at the start does nothing; skipping everything learns nothing and saves no rows
    let mut g = Guided::new("Pads");
    g.back();
    assert_eq!(g.step, 0);
    while !g.done() {
        g.skip();
    }
    assert!(g.learned.iter().all(|l| l.is_none()));
    assert!(rig::guided_mapping("Pads", None, &g.learned).rows.is_empty());
    // undo after a skip goes back to the skipped step, and a learned step is forgotten
    let mut g = Guided::new("Pads");
    g.feed("Pads", MidiSrc::note(0, 1), 127);
    g.skip();
    g.back();
    assert_eq!(g.step, 1);
    g.back();
    assert_eq!((g.step, g.learned[0]), (0, None));
    // the same control for two steps: refused, then accepted after Undo frees it
    g.feed("Pads", MidiSrc::note(0, 1), 127);
    g.feed("Pads", MidiSrc::note(0, 2), 127);
    g.feed("Pads", MidiSrc::note(0, 1), 127);
    assert_eq!(g.step, 2);
    assert!(g.warn.is_some());
    g.back();
    g.back();
    g.feed("Pads", MidiSrc::note(0, 2), 127);
    assert_eq!((g.step, g.learned[0]), (1, Some(MidiSrc::note(0, 2))));
    // undo across the SHIFT boundary: back to SHIFT, which can be learned again
    let mut h = Guided::new("Pads");
    h.step = at;
    h.feed("Pads", MidiSrc::note(1, 100), 127);
    h.back();
    assert_eq!((h.step, h.learned[at]), (at, None));
    h.feed("Pads", MidiSrc::note(1, 99), 127);
    assert_eq!(h.learned[at], Some(MidiSrc::note(1, 99)));
    // a device with no MIDI out: no LED rows, In rows only
    let (m, _) = full_mapping(None);
    assert!(m.rows.iter().all(|r| r.io == Io::In));
    assert!(m.rows.iter().any(|r| r.ctl == Ctl::PlayPause));
}

/// A mono 16-bit WAV of `secs` seconds of a tone (a synthetic "song").
fn tone_wav(path: &Path, secs: f64) {
    let sr = 22050u32;
    let n = (secs * sr as f64) as u32;
    let mut b = Vec::with_capacity(44 + 2 * n as usize);
    b.extend(b"RIFF");
    b.extend((36 + 2 * n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(sr.to_le_bytes());
    b.extend((sr * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((2 * n).to_le_bytes());
    for i in 0..n {
        let v = (8000.0 * (std::f64::consts::TAU * 440.0 * i as f64 / sr as f64).sin()) as i16;
        b.extend(v.to_le_bytes());
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b).unwrap();
}

#[test]
fn find_moved_music_on_a_synthetic_library() {
    let root = tmp("library");
    let new = root.join("New Drive");
    tone_wav(&new.join("Crates/Track One.wav"), 6.0);
    tone_wav(&new.join("Crates/Track Two.wav"), 4.0); // a shorter edit of "Track Two"
    tone_wav(&new.join("Old/Track Two.wav"), 8.0); // the real one
    tone_wav(&new.join("Track Three.wav"), 3.0);
    tone_wav(&new.join("A/Twin.wav"), 5.0);
    tone_wav(&new.join("B/Twin.wav"), 5.0);
    let entry = |n: &str, secs: f64| {
        let mut e = crate::library::Entry::new_file(&root.join("Old Drive").join(n));
        e.seconds = Some(secs);
        e.missing = true;
        e
    };
    let entries = vec![entry("Track One.wav", 6.0), entry("Track Two.wav", 8.0), entry("Track Three.wav", 30.0), entry("Twin.wav", 5.0), entry("Gone.wav", 5.0)];
    let snapshot = |d: &Path| {
        let mut v = Vec::new();
        crate::library::walk(d, &mut v, 0);
        v.sort();
        v.into_iter().map(|p| (p.clone(), std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap())).collect::<Vec<_>>()
    };
    let before = snapshot(&new);
    assert_eq!(crate::track::probe_seconds(&new.join("Crates/Track One.wav")).map(|s| s.round()), Some(6.0));
    let r = crate::collection::relink(&entries, &[0, 1, 2, 3, 4], &new, &crate::track::probe_seconds);
    assert_eq!(r.found, vec![(0, new.join("Crates").join("Track One.wav")), (1, new.join("Old").join("Track Two.wav"))]);
    assert_eq!(r.differs, vec![2], "Track Three is another version (3 s, not 30 s)");
    assert_eq!(r.ambiguous, vec![3], "two Twins of the same length");
    // nothing in the library changed: contents and times
    assert_eq!(snapshot(&new), before);
    let _ = std::fs::remove_dir_all(&root);
}

/// A simulated driver: callbacks every buffer period; sizes under `clean_from` drop out now and
/// then; sizes in `dead` never start.
struct Driver {
    clean_from: u32,
    dead: Vec<u32>,
    open: Option<u32>,
    c: Counters,
    acc: f64,
}

impl Driver {
    fn tick(&mut self, dt: f64) {
        let Some(b) = self.open else { return };
        if self.dead.contains(&b) {
            return;
        }
        self.acc += dt * 48000.0 / b as f64;
        while self.acc >= 1.0 {
            self.acc -= 1.0;
            self.c.callbacks += 1;
            if b < self.clean_from && self.c.callbacks % 97 == 0 {
                self.c.gaps += 1;
            }
        }
    }
}

/// Runs a test against the driver; Some(best) when it ended, with the sizes it opened.
fn run(t: &mut BufferTest, d: &mut Driver, max_s: f64) -> (Option<Option<u32>>, Vec<u32>) {
    let mut opened = Vec::new();
    let mut now = 0.0;
    while now < max_s {
        match t.step(now, d.c) {
            Ask::Open(b) => {
                // a reopen: the stream restarts (the counters go on adding up)
                d.open = Some(b);
                d.acc = 0.0;
                opened.push(b);
            }
            Ask::Wait => {}
            Ask::Done(best) => return (Some(best), opened),
        }
        d.tick(0.05);
        now += 0.05;
    }
    (None, opened)
}

#[test]
fn the_buffer_test_against_a_simulated_driver() {
    // dropouts below 384, 256 never starts: 128 gaps, 256 times out, 384 is clean
    let mut d = Driver { clean_from: 384, dead: vec![256], open: Some(1024), c: Counters { callbacks: 5000, ..Default::default() }, acc: 0.0 };
    let mut t = BufferTest::new(Some((64, 4096)));
    let (best, opened) = run(&mut t, &mut d, 120.0);
    assert_eq!(best, Some(Some(384)));
    assert_eq!(opened, vec![128, 256, 384]);
    assert_eq!(t.results, vec![(128, false), (256, false), (384, true)]);
    // a fixed-buffer driver (the DB2's 512): checked once, kept
    let mut d = Driver { clean_from: 0, dead: vec![], open: Some(512), c: Counters::default(), acc: 0.0 };
    let mut t = BufferTest::new(Some((512, 512)));
    let (best, opened) = run(&mut t, &mut d, 60.0);
    assert_eq!((best, opened), (Some(Some(512)), vec![512]));
    // a driver that drops out at every size: none kept
    let mut d = Driver { clean_from: u32::MAX, dead: vec![], open: None, c: Counters::default(), acc: 0.0 };
    let mut t = BufferTest::new(Some((128, 1024)));
    let (best, _) = run(&mut t, &mut d, 300.0);
    assert_eq!(best, Some(None));
    assert_eq!(t.results.len(), t.sizes().len());
    // a stall or stream error counts as trouble too
    let mut t = BufferTest::new(Some((512, 512)));
    assert_eq!(t.step(0.0, Counters::default()), Ask::Open(512));
    t.step(0.1, Counters::default());
    t.step(0.2, Counters { callbacks: 10, ..Default::default() });
    assert_eq!(t.step(0.3, Counters { callbacks: 20, stalls: 1, ..Default::default() }), Ask::Done(None));
    // a deck that starts mid-test stops it (the guide's rule; the guide drops the test then)
    assert!(crate::ui_rig::buffer_test_must_stop(true));
    assert!(!crate::ui_rig::buffer_test_must_stop(false));
}

#[test]
fn review_fixes_hold() {
    // (1) a profile brings its driver, rate, buffer, mixing and routing; other lines stay
    let current = "layout=Essential\nmx_driver_name=WASAPI\nmx_latency=0\nmx_master_vol=0.8\n";
    let incoming = "main_device=Xone:DB2 USB ASIO driver\nmx_driver_name=ASIO\nmx_latency=512\nmx_sample_rate=48000\nmx_mixing=external\nmx_outputs=1/2;3/4\nmx_master_vol=0.2\n";
    let m = rig::merge_keys(current, incoming, &rig::PROFILE_SOUND_KEYS);
    for want in ["layout=Essential", "mx_driver_name=ASIO", "mx_latency=512", "mx_sample_rate=48000", "mx_mixing=external", "mx_outputs=1/2;3/4", "mx_master_vol=0.8"] {
        assert!(m.lines().any(|l| l == want), "{want} in {m}");
    }
    assert!(!m.contains("WASAPI") && !m.contains("mx_master_vol=0.2"), "{m}");
    assert_eq!(rig::merge_keys(&m, incoming, &rig::PROFILE_SOUND_KEYS), m, "applying twice changes nothing");
    // reserved Windows names and same-file collisions
    assert_eq!(rig::file_name("CON"), "_CON.rig");
    assert_eq!(rig::file_name("com1"), "_com1.rig");
    assert_eq!(rig::file_name("Console"), "Console.rig");
    let root = tmp("collide");
    let dir = root.join("rigs");
    rig::save(&dir, &Profile { name: "a:b".into(), card: String::new(), devices: vec![], bundle: String::new() }).unwrap();
    let other = root.join("other.rig");
    std::fs::write(&other, Profile { name: "a?b".into(), card: String::new(), devices: vec![], bundle: String::new() }.to_text()).unwrap();
    assert!(rig::import(&dir, &other).is_err(), "would replace another rig");
    assert_eq!(rig::list(&dir)[0].name, "a:b");
    rig::delete(&dir, "a:b").unwrap();
    assert!(rig::list(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    // (6) one file found for two missing tracks: neither is guessed
    let lib = tmp("twice");
    tone_wav(&lib.join("New/01 Intro.wav"), 2.0);
    let e = |n: &str| {
        let mut e = crate::library::Entry::new_file(&lib.join(n).join("01 Intro.wav"));
        e.missing = true;
        e
    };
    let r = crate::collection::relink(&[e("Album A"), e("Album B")], &[0, 1], &lib.join("New"), &|_: &Path| None);
    assert!(r.found.is_empty());
    assert_eq!(r.ambiguous, vec![0, 1]);
    let _ = std::fs::remove_dir_all(&lib);
    // (4) Undo after skipping SHIFT goes back to SHIFT
    let at = rig::shift_at();
    let mut g = Guided::new("Pads");
    g.step = at;
    g.skip();
    assert!(g.done());
    g.back();
    assert_eq!(g.step, at);
    // (9) a profile on the DB2 card is the gig rig even with no devices listed
    assert!(crate::pregig::RigExpect { card: "Xone:DB2 USB ASIO driver".into(), ..Default::default() }.is_gig_rig());
}
