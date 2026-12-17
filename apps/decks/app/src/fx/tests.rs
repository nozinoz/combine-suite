use super::*;
use FxKind::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every effect's defaults equal its row in reference/parity/fx-defaults.md, and every
    /// effect has a row (HV-059).
    #[test]
    fn defaults_match_parity_table() {
        let md = include_str!("../../../reference/parity/fx-defaults.md");
        let mut seen = 0;
        for line in md.lines().filter(|l| l.starts_with("| ") && !l.starts_with("| Effect") && !l.starts_with("|---")) {
            let c: Vec<&str> = line.split('|').map(str::trim).collect();
            let id: u32 = c[2].parse().unwrap();
            let k = FxKind::from_id(id).unwrap_or_else(|| panic!("table id {id}"));
            assert_eq!(k.name(), c[1]);
            let d = k.info().defaults;
            for i in 0..3 {
                let want: f32 = c[4 + i].parse().unwrap();
                assert!((d[i] - want).abs() < 1e-3, "{} knob {}: code {} table {}", c[1], i + 1, d[i], want);
                assert!((0.0..=1.0).contains(&d[i]));
            }
            seen += 1;
        }
        assert_eq!(seen, 32);
    }

    fn clock(n: usize) -> Clock {
        Clock { bpm: 120.0, beat: n as f64 * 2.0 / 44100.0, sr: 44100.0 }
    }

    /// Knob and button labels, and the Group-mode knob, as the Effect Reference names them.
    #[test]
    fn panel_labels_match_manual() {
        // (id, knobs, buttons, group knob index)
        let m: &[(u32, [&str; 3], [&str; 3], usize)] = &[
            (13, ["FILTER", "FEEDB", "RATE"], ["FRZ", "SPRD", ""], 2),
            (19, ["HP", "LP", "SIZE"], ["FRZ", "", ""], 2),
            (1, ["SPRD", "FEEDB", "RATE"], ["UP", "FR.R", ""], 2),
            (2, ["SHAPE", "FEEDB", "AMNT"], ["FB-", "SPR", ""], 2),
            (3, ["FEEDB", "PITCH", ""], ["FB-", "SPR", ""], 1),
            (17, ["NOISE", "SHAPE", "RATE"], ["MTE", "STT", ""], 2),
            (14, ["GATE", "ROT", "LEN"], ["WRP", "REV", ""], 2),
            (29, ["FILTER", "FEEDB", "RATE"], ["FRZ", "FR.R", ""], 2),
            (7, ["SHAPE", "RES", "RATE"], ["UP", "FR.R", "LFO RST"], 2),
            (8, ["SOFTEN", "RES", "AMT"], ["P.SN", "P.MD", ""], 2),
            (9, ["HP", "RES", "LP"], ["BRJ", "DJM", ""], 2),
            (10, ["SHAPE", "RES", "RATE"], ["UP", "FR.R", "LFO RST"], 2),
            (11, ["SOFTEN", "RES", "AMT"], ["P.SN", "P.MD", ""], 2),
            (12, ["HP", "RES", "LP"], ["BRJ", "DJM", ""], 2),
            (4, ["SPRD", "FEEDB", "RATE"], ["UP", "FR.R", "LFO RST"], 2),
            (5, ["SHAPE", "FEEDB", "AMNT"], ["8PL", "SPRD", ""], 2),
            (6, ["FEEDB", "PITCH", ""], ["8PL", "SPR", ""], 1),
            (15, ["PITCH", "GRAIN", "SPEED"], ["INV", "FWD", ""], 1),
            (16, ["AMNT", "R.SPD", "B.SPD"], ["BRK", "RCK", "REW"], 2),
            (18, ["ICING", "COLOR", "SIZE"], ["FRZ", "", ""], 1),
            (28, ["LP", "HP", "SIZE"], ["FRZ", "", ""], 2),
            (25, ["AM-RM", "RAW", "PITCH"], ["", "", ""], 2),
            (24, ["BIT", "SMTH", "SRTE"], ["SPREAD", "", ""], 2),
            (26, ["TONE", "FEEDB", "DRIVE"], ["FB-", "", ""], 2),
            (27, ["STRCH", "GRNSZ", "KEY"], ["GRN", "ST.2", ""], 2),
            (31, ["BUZZ", "STYLE", "PAT"], ["GO", "2 BAR", ""], 2),
            (32, ["SHARP", "TALK", ""], ["TYP", "", ""], 1),
            (33, ["PUMP", "EDGE", "FREQ"], ["KILL", "", ""], 2),
            (34, ["FILT", "FBK", "SPEED"], ["FRZ", "ACCL", ""], 2),
            (35, ["FILTER", "DURATION", "RATE"], ["FRZ", "FB+", ""], 2),
            (36, ["TRANS", "BEND", "PATTERN"], ["X2", "ALT", ""], 1),
            (37, ["TRANS", "FILTER", "SPEED"], ["AUT", "X2", ""], 2),
        ];
        assert_eq!(m.len(), 32);
        for &(id, knobs, buttons, gk) in m {
            let k = FxKind::from_id(id).unwrap();
            let i = k.info();
            assert_eq!(i.knobs, knobs, "{} knobs", i.name);
            assert_eq!(i.buttons, buttons, "{} buttons", i.name);
            assert_eq!(i.group_knob, gk, "{} group knob", i.name);
            // only the LFO RST button is a push button; everything else switches on and off
            for b in 0..3 {
                assert_eq!(k.momentary(b), buttons[b] == "LFO RST", "{} button {}", i.name, b + 1);
            }
        }
        // the LFO filters name their D/W knob D/RNG, Peak Filter and the rest D/W
        assert_eq!(FilterLfo.info().dw, "D/RNG");
        assert_eq!(Filter92Lfo.info().dw, "D/RNG");
        assert_eq!(Delay.info().dw, "D/W");
    }

    /// Knobs the manual draws with a neutral centre are bipolar; DJM turns the Filter's LP knob
    /// into one (manual 7996-8008).
    #[test]
    fn bipolar_knobs_follow_manual() {
        // centre = neutral / pass: Delay T3 FILTER, Ramp FILTER, Flux PITCH, Pulse AMNT/AMT, KEY, Auto Bouncer TRANS/BEND
        assert!(DelayT3.info().bipolar[0] && RampDelay.info().bipolar[0]);
        assert!(FlangerFlux.info().bipolar[1] && PhaserFlux.info().bipolar[1]);
        assert!(FlangerPulse.info().bipolar[2] && PhaserPulse.info().bipolar[2] && FilterPulse.info().bipolar[2] && Filter92Pulse.info().bipolar[2]);
        assert!(TransposeStretch.info().bipolar[2]);
        assert!(AutoBouncer.info().bipolar[0] && AutoBouncer.info().bipolar[1] && Bouncer.info().bipolar[0]);
        // the Delay's FILTER is open at full left, so it starts at the left
        assert!(!Delay.info().bipolar[0]);
        for f in [Filter, Filter92] {
            assert!(!f.knob_bipolar(2, &[false, false, false]));
            assert!(f.knob_bipolar(2, &[false, true, false]));
            assert!(!f.knob_bipolar(0, &[false, true, false]));
            assert!(f.group_bipolar());
        }
        assert!(!Delay.group_bipolar() && FlangerFlux.group_bipolar());
    }

    #[test]
    fn filter_djm_is_one_knob() {
        for f in [Filter, Filter92] {
            assert_eq!(f.knob_label(0, &[false, false, false]), "HP");
            assert_eq!(f.knob_label(2, &[false, false, false]), "LP");
            // DJM: no HP knob, the LP knob is LP/HP, RES stays
            assert_eq!(f.knob_label(0, &[false, true, false]), "");
            assert_eq!(f.knob_label(1, &[false, true, false]), "RES");
            assert_eq!(f.knob_label(2, &[false, true, false]), "LP/HP");
            // the Group knob works in DJ mode: its default is the neutral centre, not a full high-pass
            let s = Snapshot::factory(f);
            assert_eq!(s.amount, 0.5);
            let (k, b, _) = group_params(f, s.amount, s.k, s.b);
            assert!(b[1] && (k[2] - 0.5).abs() < 1e-6);
        }
        // every other effect keeps the knob's own default as the Group amount
        for &k in ALL_FX.iter().filter(|k| !matches!(k, Filter | Filter92)) {
            let i = k.info();
            assert_eq!(Snapshot::factory(k).amount, i.defaults[i.group_knob], "{}", i.name);
        }
    }

    #[test]
    fn stated_ranges_show_as_units() {
        let off = [false; 3];
        // Reverse Grain PITCH: 0..100 (manual 8169)
        assert_eq!(ReverseGrain.knob_value(0, 0.0, &off).as_deref(), Some("0"));
        assert_eq!(ReverseGrain.knob_value(0, 1.0, &off).as_deref(), Some("100"));
        // Transpose Stretch GRNSZ: 333 ms .. 5 ms with GRN on, nothing when GRN is off
        let grn = [true, false, false];
        assert_eq!(TransposeStretch.knob_value(1, 0.0, &grn).as_deref(), Some("333 ms"));
        assert_eq!(TransposeStretch.knob_value(1, 1.0, &grn).as_deref(), Some("5 ms"));
        assert_eq!(TransposeStretch.knob_value(1, 0.5, &off), None);
        assert!((grain_ms(0.0) - 333.0).abs() < 1e-3 && (grain_ms(1.0) - 5.0).abs() < 1e-4);
        // Ring Modulator PITCH 100 Hz .. 8371 Hz
        assert_eq!(RingMod.knob_value(2, 0.0, &off).as_deref(), Some("100 Hz"));
        assert_eq!(RingMod.knob_value(2, 1.0, &off).as_deref(), Some("8371 Hz"));
        // Ramp Delay DURATION 1/4 .. 16 bars; RATE 4/4 .. 1/32
        assert_eq!(RampDelay.knob_value(1, 0.0, &off).as_deref(), Some("1/4"));
        assert_eq!(RampDelay.knob_value(1, 1.0, &off).as_deref(), Some("16 bars"));
        assert_eq!(RampDelay.knob_value(2, 0.0, &off).as_deref(), Some("4/4"));
        assert_eq!(RampDelay.knob_value(2, 1.0, &off).as_deref(), Some("1/32"));
        // Delay RATE min..max 4/4 .. 1/32 with 3/16 in the middle, as Traktor 4.4.1 shows it, like
        // Delay T3; Delay with SPRD shows L and R
        assert_eq!(Delay.knob_value(2, 0.0, &off).as_deref(), Some("4/4"));
        assert_eq!(Delay.knob_value(2, 0.5, &off).as_deref(), Some("3/16"));
        assert_eq!(Delay.knob_value(2, 1.0, &off).as_deref(), Some("1/32"));
        assert_eq!(DelayT3.knob_value(2, 0.0, &off).as_deref(), Some("4/4"));
        assert_eq!(DelayT3.knob_value(2, 1.0, &off).as_deref(), Some("1/32"));
        assert_eq!(Delay.knob_value(2, 0.0, &[false, true, false]).as_deref(), Some("L 4/4  R 4/4"));
        // Gater RATE: Off, 1/4, 1/8, 1/16, 1/32; STT forces 3/16
        assert_eq!(Gater.knob_value(2, 0.0, &off).as_deref(), Some("Off"));
        assert_eq!(Gater.knob_value(2, 1.0, &off).as_deref(), Some("1/32"));
        assert_eq!(Gater.knob_value(2, 1.0, &[false, true, false]).as_deref(), Some("3/16 (STT)"));
        // LFO RATE 16 bars .. 1/16 with 2/4 in the middle (Traktor 4.4.1's readout), FR.R 1/30 s .. 30 s
        assert_eq!(Flanger.knob_value(2, 0.0, &off).as_deref(), Some("16 bars"));
        assert_eq!(Flanger.knob_value(2, 0.5, &off).as_deref(), Some("2/4"));
        assert_eq!(Phaser.knob_value(2, 1.0, &off).as_deref(), Some("1/16"));
        assert_eq!(Flanger.knob_value(2, 1.0, &[false, true, false]).as_deref(), Some("30.00 s (free)"));
        // Mulholland FEEDB 0..100 %: no special text, the panel falls back to a percentage
        assert_eq!(Mulholland.knob_value(1, 0.0, &off), None);
        // Auto Bouncer PATTERN 0-4; BeatSlicer 5 styles x 4 patterns = 20
        assert_eq!(AutoBouncer.knob_value(2, 0.0, &off).as_deref(), Some("0"));
        assert_eq!(AutoBouncer.knob_value(2, 1.0, &off).as_deref(), Some("4"));
        assert_eq!(BeatSlicer.knob_value(1, 1.0, &off).as_deref(), Some("style 5"));
        assert_eq!(BeatSlicer.knob_value(2, 1.0, &off).as_deref(), Some("pattern 4"));
    }

    #[test]
    fn step_lists_match_manual() {
        assert_eq!(step(0.0, 7), 0);
        assert_eq!(step(1.0, 7), 6);
        assert_eq!(bars_label(DELAY_RATES[0]), "4/4");
        assert_eq!(bars_label(DELAY_RATES[6]), "1/32");
        assert_eq!(bars_label(LFO_RATES[0]), "16 bars");
        assert_eq!(bars_label(LFO_RATES[5]), "2/4");
        assert_eq!(bars_label(LFO_RATES[10]), "1/16");
        assert!((free_period(0.0) - 1.0 / 30.0).abs() < 1e-9 && (free_period(1.0) - 30.0).abs() < 1e-6);
        assert!((ring_hz(1.0) - 8371.0).abs() < 1.0);
        assert!((key_semis(0.0) + 60.0).abs() < 1e-4 && (key_semis(1.0) - 12.0).abs() < 1e-4);
        assert_eq!(FxKind::from_id(14), Some(Beatmasher));
        assert_eq!(ALL_FX.len(), 43);
    }

    #[test]
    fn every_proc_stays_finite_on_noise() {
        let mut rng = 7u32;
        for &k in ALL_FX.iter() {
            let mut p = FxProc::new(k, 44100.0);
            p.start();
            let f = Snapshot::factory(k);
            let par = Params { k: f.k, b: [true, true, false], dw: 1.0 };
            for n in 0..44100 {
                let x = [rand(&mut rng) * 0.5, rand(&mut rng) * 0.5];
                let y = p.tick(x, &par, &clock(n));
                assert!(y[0].is_finite() && y[1].is_finite() && y[0].abs() < 50.0, "{k:?} at {n}: {y:?}");
            }
        }
    }

    #[test]
    fn snapshot_is_recalled_and_rst_restores() {
        let mut r = FxRack::new(44100.0);
        r.restore_on_switch = true;
        r.set_mode(0, FxMode::Single);
        r.select(0, 0, Gater);
        assert_eq!(r.units[0].k, Gater.info().defaults);
        r.units[0].k = [0.9, 0.1, 0.2];
        r.units[0].b = [true, false, false];
        r.reset(0);
        assert_eq!(r.units[0].k, Gater.info().defaults);
        assert_eq!(r.units[0].b, [false; 3]);
        r.units[0].k = [0.3, 0.3, 0.3];
        r.save_snapshot(0);
        r.select(0, 0, Delay);
        r.restore_on_switch = false;
        r.select(0, 0, Gater);
        assert_eq!(r.units[0].k, [0.3, 0.3, 0.3]);
        // saved and loaded through the settings file
        let kv = r.save_kv();
        let mut r2 = FxRack::new(44100.0);
        for (k, v) in kv {
            assert!(r2.load_kv(&k, &v), "{k}");
        }
        assert_eq!(r2.defaults(Gater).k, [0.3, 0.3, 0.3]);
    }

    #[test]
    fn effect_list_names_and_defaults() {
        // Traktor's spelling and order (Preferences > Effects shows the same list)
        let names: Vec<&str> = ALL_FX.iter().map(|k| k.name()).collect();
        assert_eq!(&names[..13], &["Delay", "Reverb", "Flanger", "Flanger Pulse", "Flanger Flux", "Gater", "Beatmasher 2", "Delay T3", "Filter LFO", "Filter Pulse", "Filter", "Filter:92 LFO", "Filter:92 Pulse"]);
        assert!(names.contains(&"Filter:92") && names.contains(&"Ringmodulator") && names.contains(&"BeatSlicer"));
        assert!(!ALL_FX.contains(&NoEffect));
        assert_eq!(FxKind::from_id(0), Some(NoEffect));
        assert_eq!(NoEffect.name(), "No effect");
        // ids are unique
        let mut ids: Vec<u32> = ALL_FX.iter().map(|k| k.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ALL_FX.len());
        assert_eq!(UNAVAILABLE_FX.len(), 0);
        // Preferences > Effects defaults
        let r = FxRack::new(44100.0);
        assert!(r.restore_on_switch);
        assert!(r.units.iter().all(|u| u.mode == FxMode::Group && u.routing == FxRouting::Insert));
    }

    #[test]
    fn no_effect_passes_the_signal_and_empties_the_slot() {
        let mut r = FxRack::new(44100.0);
        for mode in [FxMode::Single, FxMode::Group] {
            r.set_mode(0, mode);
            for s in 0..3 {
                r.select(0, s, NoEffect);
            }
            r.units[0].on = true;
            r.units[0].slot_on = [true; 3];
            r.units[0].dw = 1.0;
            r.prepare([[true; NUNITS]; NCH]);
            for n in 0..2000 {
                let x = [(n as f32 * 0.01).sin(), (n as f32 * 0.013).cos()];
                let y = r.units[0].process(0, x, &clock(n));
                assert!((y[0] - x[0]).abs() < 1e-6 && (y[1] - x[1]).abs() < 1e-6, "got {y:?} expected {x:?}");
            }
        }
    }

    #[test]
    fn filter92_filters() {
        let mut p = FxProc::new(Filter92, 44100.0);
        // LP at 0.3: a 10 kHz sine is cut, a 100 Hz sine passes
        let par = Params { k: [0.0, 0.3, 0.3], b: [false; 3], dw: 1.0 };
        let level = |p: &mut FxProc, hz: f32| {
            let mut m = 0.0f32;
            for n in 0..20000 {
                let x = (n as f32 * hz * 2.0 * PI / 44100.0).sin() * 0.5;
                let y = p.tick([x, x], &par, &clock(n));
                if n > 10000 {
                    m = m.max(y[0].abs());
                }
            }
            m
        };
        let low = level(&mut p, 100.0);
        let high = level(&mut p, 10000.0);
        assert!(low > 0.35 && high < 0.1, "low {low} high {high}");
    }

    #[test]
    fn snapshots_save_and_load() {
        let mut r = FxRack::new(44100.0);
        r.set_mode(0, FxMode::Single);
        r.select(0, 0, Gater);
        assert!(!r.has_snapshot(0) && !r.load_snapshot(0));
        r.units[0].k = [0.2, 0.4, 0.6];
        r.units[0].b = [true, false, true];
        r.save_snapshot(0);
        assert!(r.has_snapshot(0));
        r.units[0].k = [0.9, 0.9, 0.9];
        r.units[0].b = [false; 3];
        assert!(r.load_snapshot(0));
        assert_eq!(r.units[0].k, [0.2, 0.4, 0.6]);
        assert_eq!(r.units[0].b, [true, false, true]);
        // Group mode: the amounts
        r.set_mode(1, FxMode::Group);
        r.units[1].amount = [0.1, 0.2, 0.3];
        r.save_snapshot(1);
        r.units[1].amount = [0.9; 3];
        assert!(r.load_snapshot(1));
        assert_eq!(r.units[1].amount, [0.1, 0.2, 0.3]);
    }

    #[test]
    fn old_preselection_gets_filter92() {
        let mut r = FxRack::new(44100.0);
        let old: Vec<String> = ALL_FX.iter().filter(|k| **k != Filter92).map(|k| k.id().to_string()).collect();
        assert!(r.load_kv("fx_presel", &old.join(",")));
        let i = r.presel.iter().position(|&k| k == Filter92Pulse).unwrap();
        assert_eq!(r.presel[i + 1], Filter92);
        assert_eq!(r.presel.len(), ALL_FX.len());
    }

    /// Every effect in both modes, with buttons and knobs moving, never allocates or frees on the
    /// audio thread's path (FxUnit::process and begin_block).
    #[test]
    fn effects_do_not_allocate_while_processing() {
        let _w = crate::rt::tests::alloc::watch_lock();
        let mut rng = 11u32;
        let kinds: Vec<FxKind> = std::iter::once(NoEffect).chain(ALL_FX.iter().copied()).collect();
        for mode in [FxMode::Single, FxMode::Group] {
            for &k in &kinds {
                let mut r = FxRack::new(44100.0);
                r.set_mode(0, mode);
                for s in 0..3 {
                    r.select(0, s, k);
                }
                for post in [false, true] {
                    r.units[0].routing = if post { FxRouting::PostFader } else { FxRouting::Insert };
                    r.units[0].slot_on = [true; 3];
                    r.units[0].dw = 0.8;
                    r.prepare([[true; NUNITS]; NCH]);
                    let blocks: Vec<([f32; 2], f32)> = (0..4096).map(|_| ([rand(&mut rng) * 0.5, rand(&mut rng) * 0.5], rand(&mut rng))).collect();
                    let unit = &mut r.units[0];
                    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
                        for blk in 0..16usize {
                            // a switch off and on again starts the buffer effects afresh
                            unit.on = blk % 5 != 2;
                            unit.begin_block([true; NCH]);
                            unit.b = [blk % 2 == 0, blk % 3 == 0, blk % 4 == 0];
                            unit.k = [(blk as f32 * 0.07) % 1.0, (blk as f32 * 0.13) % 1.0, (blk as f32 * 0.31) % 1.0];
                            unit.amount = unit.k;
                            for (i, (x, _)) in blocks.iter().enumerate().skip(blk * 256).take(256) {
                                for d in 0..NCH {
                                    let _ = unit.process(d, *x, &clock(i));
                                }
                            }
                            if blk == 6 {
                                unit.lfo_reset();
                            }
                        }
                    });
                    if let Some(n) = n {
                        assert_eq!(n, 0, "{k:?} {mode:?} allocated or freed {n} times");
                    }
                }
            }
        }
    }

    fn db(v: f32) -> f32 {
        20.0 * v.abs().max(1e-9).log10()
    }

    /// D/W law measured on Traktor 4.4.1 (HV-059, reference/fx-measure): dry and wet levels in dB.
    #[test]
    fn dry_wet_follows_measured_law() {
        for (x, dry, wet) in [(0.25, -0.17, -7.34), (0.5, 0.0, -2.72), (0.75, -12.04, -0.72)] {
            let (d, w) = fx_dry_wet(x);
            assert!((db(d) - dry).abs() < 0.3, "dry at {x}: {} vs {dry}", db(d));
            assert!((db(w) - wet).abs() < 0.3, "wet at {x}: {} vs {wet}", db(w));
        }
        assert_eq!(fx_dry_wet(0.0), (1.0, 0.0));
        assert_eq!(fx_dry_wet(1.0), (0.0, 1.0));
        // the unit uses it in Single mode
        let mut r = FxRack::new(44100.0);
        r.set_mode(0, FxMode::Single);
        r.select(0, 0, Delay);
        let u = &mut r.units[0];
        u.on = true;
        u.dw = 0.75;
        u.k = [0.0, 0.0, 0.0];
        u.prepare([true, false, false, false]);
        u.begin_block([true, false, false, false]);
        // (the unit fades in over 32 samples)
        let mut y = [0.0; 2];
        for n in 0..40 {
            y = u.process(0, [1.0, 1.0], &clock(n));
        }
        assert!((db(y[0]) + 12.04).abs() < 0.3, "{y:?}");
    }

    /// Run one impulse through a fresh Delay at 125 BPM and return the left output.
    fn delay_ir(k: [f32; 3], n: usize) -> Vec<f32> {
        let mut p = FxProc::new(Delay, 44100.0);
        p.start();
        let par = Params { k, b: [false; 3], dw: 1.0 };
        let c = |i: usize| Clock { bpm: 125.0, beat: i as f64 * 125.0 / 60.0 / 44100.0, sr: 44100.0 };
        (0..n).map(|i| p.tick(if i == 0 { [1.0, 1.0] } else { [0.0; 2] }, &par, &c(i))[0]).collect()
    }

    /// Delay times and repeats as measured on Traktor 4.4.1 at 125 BPM (HV-059): RATE 4/4 at the
    /// minimum (1.92 s), 3/16 in the middle (0.36 s), 1/32 at the maximum (0.06 s); the output is
    /// the wet repeat only, at unity with FEEDB at 0 and FILTER fully left.
    #[test]
    fn delay_times_and_feedback_match_traktor() {
        for (rate, secs) in [(0.0, 1.92), (0.5, 0.36), (1.0, 0.06)] {
            let y = delay_ir([0.0, 0.0, rate], 90_000);
            let i = y.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
            assert!((i as f32 / 44100.0 - secs).abs() < 0.001, "rate {rate}: repeat at {} s", i as f32 / 44100.0);
            assert!((y[i] - 1.0).abs() < 0.05, "rate {rate}: gain {}", y[i]);
            assert!(y[..i - 2].iter().all(|v| v.abs() < 1e-3), "rate {rate}: no dry at full D/W");
        }
        // FEEDB: dB per repeat with the filter open (measured -17.9 / -7.9 / -0.85)
        for (fb, want) in [(0.25, -17.9), (0.5, -7.9), (1.0, -0.85)] {
            let y = delay_ir([0.0, fb, 0.5], 60_000);
            let t = (0.36 * 44100.0) as usize;
            let pk = |a: usize| y[a - 40..a + 40].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let step = db(pk(2 * t)) - db(pk(t));
            assert!((step - want).abs() < 0.5, "FEEDB {fb}: {step} dB per repeat, Traktor {want}");
        }
    }

    /// Level of a sine through the Delay's filter (one repeat, FEEDB 0, RATE 1/32).
    fn delay_filter_db(f: f32, hz: f32) -> f32 {
        let mut p = FxProc::new(Delay, 44100.0);
        p.start();
        let par = Params { k: [f, 0.0, 1.0], b: [false; 3], dw: 1.0 };
        let c = Clock { bpm: 125.0, beat: 0.0, sr: 44100.0 };
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for n in 0..44100 {
            let x = (2.0 * PI * hz * n as f32 / 44100.0).sin();
            let y = p.tick([x, x], &par, &c)[0];
            if n > 22050 {
                a += (x * x) as f64;
                b += (y * y) as f64;
            }
        }
        10.0 * (b / a).log10() as f32
    }

    /// The Delay FILTER's response at 25 / 75 / 100 %, measured on Traktor 4.4.1 (one repeat,
    /// octave bands 63 Hz .. 8 kHz; HV-059). Sines at the band centres stay within 2 dB (3.5 dB at 8 kHz).
    #[test]
    fn delay_filter_matches_traktor() {
        let bands = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
        let traktor: [(f32, [f32; 8]); 3] = [
            (0.25, [-0.76, 0.22, 0.59, 0.66, 0.67, 0.63, 0.52, -0.13]),
            (0.75, [-22.26, -12.61, -4.69, -0.47, 0.99, 0.68, -1.78, -8.45]),
            (1.0, [-26.01, -15.51, -6.36, -0.98, 1.13, 0.84, -2.11, -9.56]),
        ];
        for (f, want) in traktor {
            for (hz, w) in bands.iter().zip(want) {
                let got = delay_filter_db(f, *hz);
                // 8 kHz sits on the steep low-pass slope, where one sine and the octave average differ
                let tol = if *hz > 5000.0 { 3.5 } else { 2.0 };
                assert!((got - w).abs() < tol, "FILTER {f} at {hz} Hz: {got:.1} dB, Traktor {w}");
            }
        }
        // fully left the filter is out of the loop
        assert!(delay_filter_db(0.0, 50.0).abs() < 0.2 && delay_filter_db(0.0, 15000.0).abs() < 0.2);
    }

    /// Gater on a steady tone at 125 BPM, as measured on Traktor 4.4.1 (HV-059): RATE 1/8 with
    /// SHAPE at the centre is open (above -6 dB) about 49 % of the time, RATE 1/32 with SHAPE at
    /// the maximum about 22 %; NOISE hiss -45 dBFS at the centre, -21 dBFS at the maximum, where
    /// the music is gone.
    #[test]
    fn gater_matches_traktor() {
        let duty = |k: [f32; 3]| {
            let mut p = FxProc::new(Gater, 44100.0);
            let par = Params { k, b: [false; 3], dw: 1.0 };
            let (mut open, mut n_all, mut peak) = (0usize, 0usize, 0.0f32);
            let mut env = Vec::new();
            for n in 0..88200 {
                let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / 44100.0, sr: 44100.0 };
                let y = p.tick([1.0, 1.0], &par, &c)[0];
                env.push(y.abs());
                peak = peak.max(y.abs());
            }
            for v in env {
                n_all += 1;
                if v > peak * 0.5 {
                    open += 1;
                }
            }
            open as f32 / n_all as f32
        };
        let mid = duty([0.0, 0.5, 0.5]);
        let max = duty([0.0, 1.0, 1.0]);
        assert!((mid - 0.49).abs() < 0.05, "centre SHAPE duty {mid}");
        assert!((max - 0.22).abs() < 0.06, "max SHAPE duty {max}");
        assert!((db(gater_noise_rms(0.5)) + 45.0).abs() < 0.5 && (db(gater_noise_rms(1.0)) + 21.0).abs() < 0.5);
        assert_eq!(gater_noise_rms(0.0), 0.0);
        // NOISE fully right: the music is replaced by the hiss
        let mut p = FxProc::new(Gater, 44100.0);
        let par = Params { k: [1.0, 0.5, 0.0], b: [false; 3], dw: 1.0 };
        let mut e = 0.0f64;
        for n in 0..44100 {
            let x = (n as f32 * 0.01).sin();
            let y = p.tick([x, x], &par, &clock(n))[0];
            e += ((y - 0.0) as f64).powi(2);
        }
        let rms = (e / 44100.0).sqrt() as f32;
        assert!((db(rms) + 21.0).abs() < 1.5, "hiss only: {} dBFS", db(rms));
    }

    /// Output / input power (dB) of white noise through an effect at full D/W, 125 BPM.
    fn noise_gain_db(kind: FxKind, k: [f32; 3]) -> f32 {
        let mut p = FxProc::new(kind, 44100.0);
        p.start();
        let par = Params { k, b: [false; 3], dw: 1.0 };
        let mut rng = 99u32;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        // as the test file: 4 s of noise, measured from 0.5 s to 3.5 s
        for n in 0..(7 * 44100 / 2) {
            let x = rand(&mut rng) * 0.3;
            let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / 44100.0, sr: 44100.0 };
            // (L + R) / 2, as the measurement takes it (SPRD and the reverb decorrelate the sides)
            let o = p.tick([x, x], &par, &c);
            let y = 0.5 * (o[0] + o[1]);
            if n > 44100 / 2 {
                a += (x * x) as f64;
                b += (y * y) as f64;
            }
        }
        10.0 * (b / a).log10() as f32
    }

    /// Noise levels at full D/W measured on Traktor 4.4.1 (HV-059, reference/fx-measure): the
    /// effects stay within 1 dB (Flanger, Phaser, Gater), 2 dB (Filter) or 3-4.5 dB (Reverb; through\n    /// this code the captured test noise lands within 1.5 dB, see reference/fx-measure).
    #[test]
    fn noise_levels_match_traktor() {
        let cases: [(FxKind, [f32; 3], f32, f32); 10] = [
            (Reverb, [0.0, 0.0, 0.0], -15.56, 2.0),
            (Reverb, [0.5, 0.5, 0.5], -12.05, 2.0),
            (Reverb, [1.0, 1.0, 1.0], -6.52, 2.0),
            (Flanger, [0.0, 0.0, 0.0], 0.10, 1.0),
            (Flanger, [0.5, 0.5, 0.5], -1.22, 1.0),
            (Flanger, [1.0, 1.0, 1.0], -2.45, 1.0),
            (Phaser, [0.5, 0.5, 0.5], -1.70, 1.0),
            (Phaser, [1.0, 1.0, 1.0], -3.23, 1.0),
            (Gater, [0.5, 0.5, 0.5], -3.07, 1.0),
            (Filter, [0.5, 0.5, 0.5], -31.56, 2.0),
        ];
        for (kind, k, want, tol) in cases {
            let got = noise_gain_db(kind, k);
            assert!((got - want).abs() < tol, "{kind:?} {k:?}: {got:.2} dB, Traktor {want}");
        }
    }

    /// Output / input power (dB) of white noise through an effect, measured from `t0` to `t1` s.
    fn noise_gain_window(kind: FxKind, k: [f32; 3], t0: f32, t1: f32) -> f32 {
        let mut p = FxProc::new(kind, 44100.0);
        p.start();
        let par = Params { k, b: [false; 3], dw: 1.0 };
        let mut rng = 7u32;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        let (n0, n1) = ((t0 * 44100.0) as usize, (t1 * 44100.0) as usize);
        for n in 0..n1 {
            let x = rand(&mut rng) * 0.3;
            let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / 44100.0, sr: 44100.0 };
            let o = p.tick([x, x], &par, &c);
            let y = 0.5 * (o[0] + o[1]);
            if n >= n0 {
                a += (x * x) as f64;
                b += (y * y) as f64;
            }
        }
        10.0 * (b / a).log10() as f32
    }

    /// HV-059 part 3: noise levels at full D/W measured on Traktor 4.4.1 (reference/fx-measure),
    /// matched offline from the captures. Filter: LP fully left (subsonic cut) and HP/RES fully
    /// right (top octave only); Delay T3 and Ramp Delay with the fitted FILTER and feedback;
    /// Iceverb's band-pass; Tape Delay's colour; Filter LFO's 2-pole low-pass.
    #[test]
    fn part3_noise_levels_match_traktor() {
        let cases: [(FxKind, [f32; 3], f32, f32, f32, f32); 14] = [
            (Filter, [0.0, 0.0, 0.0], 0.5, 3.5, -57.04, 1.5),
            (Filter, [1.0, 1.0, 1.0], 0.5, 3.5, -28.90, 1.0),
            (Filter, [0.5, 0.5, 0.5], 0.5, 3.5, -31.56, 1.0),
            (DelayT3, [0.0, 0.0, 0.0], 2.5, 5.5, -13.23, 1.5),
            (DelayT3, [0.5, 0.5, 0.5], 2.5, 5.5, 1.15, 1.0),
            (DelayT3, [1.0, 1.0, 1.0], 0.5, 3.5, -6.69, 1.0),
            (RampDelay, [0.0, 0.0, 0.0], 2.5, 5.5, -13.85, 1.5),
            (RampDelay, [0.5, 0.5, 0.5], 2.5, 5.5, -2.33, 1.0),
            (Iceverb, [0.0, 0.0, 0.0], 1.0, 4.0, -30.07, 1.0),
            (Iceverb, [0.5, 0.5, 0.5], 1.0, 4.0, -12.02, 1.0),
            (TapeDelay, [0.0, 0.0, 0.0], 2.5, 5.5, -2.28, 1.0),
            (TapeDelay, [1.0, 1.0, 1.0], 2.5, 5.5, 3.16, 1.0),
            (FilterLfo, [0.5, 0.5, 0.5], 0.5, 3.5, -5.48, 1.0),
            (FilterLfo, [1.0, 1.0, 1.0], 0.5, 3.5, -2.33, 1.5),
        ];
        for (kind, k, t0, t1, want, tol) in cases {
            let got = noise_gain_window(kind, k, t0, t1);
            assert!((got - want).abs() < tol, "{kind:?} {k:?}: {got:.2} dB, Traktor {want}");
        }
    }

    /// HV-059 part 4: in Traktor 4.4.1's captures the Turntable FX brakes when it is switched on
    /// (12.6 s) and spins back up when RST switches it off (14.1 s), in Single mode.
    #[test]
    fn turntable_brakes_on_switch_on_and_spins_up_on_switch_off() {
        let sr = 44100.0;
        let mut r = FxRack::new(sr);
        r.set_mode(0, FxMode::Single);
        r.select(0, 0, TurntableFx);
        let u = &mut r.units[0];
        u.dw = 1.0;
        u.k = [0.5, 0.5, 0.5];
        u.b = [false; 3];
        u.prepare([true, false, false, false]);
        let on_s = 0.5;
        let off_s = 2.0;
        let (mut lvl_on, mut lvl_tail, mut lvl_after, mut lvl_before) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut diff_tail = 0.0f32;
        let mut diff_after = 0.0f32;
        let n_all = (4.5 * sr) as usize;
        for blk in 0..n_all / 64 {
            let t0 = (blk * 64) as f32 / sr;
            u.on = t0 >= on_s && t0 < off_s;
            u.begin_block([true, false, false, false]);
            for i in 0..64 {
                let n = blk * 64 + i;
                let t = n as f32 / sr;
                let x = (2.0 * PI * 1000.0 * t).sin();
                let y = u.process(0, [x, x], &clock(n))[0];
                if t < on_s {
                    lvl_before = lvl_before.max(y.abs());
                } else if t > on_s + 1.4 && t < off_s {
                    // B.SPD 50 %: stopped after 1.25 s
                    lvl_on = lvl_on.max(y.abs());
                } else if t > off_s + 0.1 && t < off_s + 1.0 {
                    lvl_tail = lvl_tail.max(y.abs());
                    diff_tail = diff_tail.max((y - x).abs());
                } else if t > off_s + 1.6 {
                    lvl_after = lvl_after.max(y.abs());
                    diff_after = diff_after.max((y - x).abs());
                }
            }
        }
        assert!(lvl_before > 0.99, "dry before the switch-on: {lvl_before}");
        assert!(lvl_on < 0.01, "the record stops after the switch-on: {lvl_on}");
        assert!(lvl_tail > 0.5 && diff_tail > 0.5, "spin-up heard after the switch-off: {lvl_tail} {diff_tail}");
        assert!(lvl_after > 0.99 && diff_after < 1e-4, "back to the dry signal: {diff_after}");
        // RCK held while on: the record rocks instead of stopping
        let u = &mut r.units[0];
        u.on = true;
        u.b = [false, true, false];
        u.begin_block([true, false, false, false]);
        let mut lvl = 0.0f32;
        for n in 0..(2.0 * sr) as usize {
            let x = (2.0 * PI * 1000.0 * n as f32 / sr).sin();
            let y = u.process(0, [x, x], &clock(n))[0];
            if n as f32 > 1.5 * sr {
                lvl = lvl.max(y.abs());
            }
        }
        assert!(lvl > 0.5, "RCK held: {lvl}");
    }

    /// HV-059 part 3: Turntable FX brake and spin-up times (Traktor 4.4.1: 5 s / 1.25 s / 0.15 s to
    /// a stop over B.SPD, spin-up never under 1.3 s, the level held until the record stops) and the
    /// Bouncer's TRANS range (a 1 kHz tone becomes 8 kHz fully right).
    #[test]
    fn part3_turntable_and_bouncer_match_traktor() {
        for (k, want) in [(0.0, 5.0), (0.5, 1.25), (1.0, 0.15)] {
            assert!((turntable_brake_s(k) - want).abs() < 0.01 * want, "B.SPD {k}");
        }
        let sr = 44100.0;
        let run = |k2: f32, brake_s: f32, total_s: f32| -> (f32, f32, f32) {
            let mut p = FxProc::new(TurntableFx, sr);
            p.start();
            let (mut stop_at, mut back_at, mut min_lvl) = (-1.0f32, -1.0f32, 1.0f32);
            for n in 0..(total_s * sr) as usize {
                let t = n as f32 / sr;
                let par = Params { k: [0.0, 0.0, k2], b: [t < brake_s, false, false], dw: 1.0 };
                let x = (2.0 * PI * 1000.0 * t).sin();
                let y = p.tick([x, x], &par, &clock(n));
                if t < brake_s && p.rate <= 0.0 && stop_at < 0.0 {
                    stop_at = t;
                }
                if t >= brake_s && p.rate >= 1.0 && back_at < 0.0 {
                    back_at = t - brake_s;
                }
                if p.rate > 0.1 && n % 64 == 0 && t > 0.01 {
                    min_lvl = min_lvl.min(y[0].abs().max(p.rate));
                }
            }
            (stop_at, back_at, min_lvl)
        };
        let (stop, back, _) = run(0.5, 2.0, 4.0);
        assert!((stop - 1.25).abs() < 0.05, "stop after {stop} s");
        assert!((back - 1.3).abs() < 0.05, "back to speed after {back} s");
        let (stop, back, _) = run(1.0, 1.0, 3.0);
        assert!((stop - 0.15).abs() < 0.02 && (back - 1.3).abs() < 0.05, "max: stop {stop}, back {back}");
        // Bouncer: TRANS fully right reads the snippet 8 times faster
        let mut p = FxProc::new(Bouncer, sr);
        p.start();
        let par = Params { k: [1.0, 1.0, 0.0], b: [false; 3], dw: 1.0 };
        let (mut zc, mut last) = (0usize, 0.0f32);
        let n0 = (0.6 * sr) as usize;
        let n1 = n0 + (0.4 * sr) as usize;
        for n in 0..n1 {
            let x = (2.0 * PI * 1000.0 * n as f32 / sr).sin();
            let y = p.tick([x, x], &par, &clock(n))[0];
            if n > n0 && (y > 0.0) != (last > 0.0) {
                zc += 1;
            }
            last = y;
        }
        let hz = zc as f32 / 2.0 / 0.4;
        assert!((hz / 8000.0 - 1.0).abs() < 0.1, "TRANS fully right: {hz} Hz");
    }

    /// LFO periods and the D/W law of the other effects (HV-059): RATE in the middle is 2/4
    /// (0.96 s at 125 BPM); the dry falls as (1 - x)^2 (Filter at 50 %: dry -12 dB).
    #[test]
    fn lfo_rates_and_mix_law_match_traktor() {
        assert_eq!(LFO_RATES[step(0.5, 11)], 0.5);
        assert_eq!(LFO_RATES[step(0.0, 11)], 16.0);
        assert_eq!(LFO_RATES[step(1.0, 11)], 1.0 / 16.0);
        let (d, w) = fx_dry_wet_mix(0.5);
        assert!((db(d) + 12.04).abs() < 0.1 && (db(w) + 2.5).abs() < 0.1);
        assert_eq!(fx_dry_wet_mix(0.0), (1.0, 0.0));
        assert_eq!(fx_dry_wet_mix(1.0), (0.0, 1.0));
    }

    #[test]
    fn mixer_fx_finite() {
        let mut m = MixerFxProc::new(44100.0);
        let mut rng = 3u32;
        for k in std::iter::once(MixerFxKind::Filter).chain(MIXER_FX_CHOICES) {
            for knob in [0.0, 0.25, 0.75, 1.0] {
                for n in 0..8000 {
                    let x = [rand(&mut rng) * 0.5, rand(&mut rng) * 0.5];
                    let y = m.tick(x, k, knob, &clock(n));
                    assert!(y[0].is_finite() && y[1].is_finite() && y[0].abs() < 20.0, "{k:?} {knob}: {y:?}");
                }
            }
        }
    }

    #[test]
    fn mod_pack_eleven_effects_produce_finite_distinct_wet_output() {
        let mod_pack = [
            WormHole,
            LaserSlicer,
            GranuPhase,
            BassOMatic,
            PolarWind,
            EventHorizon,
            Zzzurp,
            FlightTest,
            StrrretchSlow,
            StrrretchFast,
            DarkMatter,
        ];
        assert_eq!(UNAVAILABLE_FX.len(), 0);
        for k in mod_pack {
            assert!(ALL_FX.contains(&k), "{k:?} must be enabled in ALL_FX");
            assert_eq!(FxKind::from_id(k.id()), Some(k));
        }
        let sr = 44100.0;
        let n_frames = 12000;
        let mut dry = Vec::with_capacity(n_frames);
        for n in 0..n_frames {
            let t = n as f32 / sr;
            let s0 = 0.35 * (2.0 * PI * 110.0 * t).sin() + 0.25 * (2.0 * PI * 880.0 * t).sin();
            let s1 = 0.35 * (2.0 * PI * 112.0 * t).sin() + 0.25 * (2.0 * PI * 1320.0 * t).sin();
            dry.push([s0, s1]);
        }
        let mut signatures: Vec<Vec<f32>> = Vec::new();
        for &kind in &mod_pack {
            let mut proc = FxProc::new(kind, sr);
            proc.start();
            let par = Params { k: kind.info().defaults, b: [false; 3], dw: 1.0 };
            let mut wet_tail = Vec::new();
            let mut diff_energy = 0.0f64;
            let mut wet_energy = 0.0f64;
            for (n, &x) in dry.iter().enumerate() {
                let y = proc.tick(x, &par, &clock(n));
                assert!(y[0].is_finite() && y[1].is_finite() && y[0].abs() < 20.0 && y[1].abs() < 20.0, "{kind:?} invalid at {n}: {y:?}");
                if n >= 4000 {
                    diff_energy += ((y[0] - x[0]) as f64).powi(2) + ((y[1] - x[1]) as f64).powi(2);
                    wet_energy += (y[0] as f64).powi(2) + (y[1] as f64).powi(2);
                    if n % 64 == 0 {
                        wet_tail.push(y[0]);
                    }
                }
            }
            assert!(wet_energy > 1.0, "{kind:?} produced near-silent wet output ({wet_energy})");
            assert!(diff_energy > 0.5, "{kind:?} wet output did not alter dry signal ({diff_energy})");
            for (prev_i, prev) in signatures.iter().enumerate() {
                let pair_diff: f32 = wet_tail.iter().zip(prev.iter()).map(|(a, b)| (a - b).abs()).sum();
                assert!(pair_diff > 0.5, "{kind:?} output indistinguishable from {:?} (diff {pair_diff})", mod_pack[prev_i]);
            }
            signatures.push(wet_tail);
        }
    }
}
