//! HV-183 tests: the Automatic tempo range on drum and bass and its neighbours. The songs are generated here
//! (the same patterns as C:\HvCapture\hv183\scripts\make_songs.py, which writes the set Traktor 4.4.1 is
//! measured on): realistic drum and bass at 170, 174 and 176 (kick on 1 and the "and" of 3, snare on 2 and
//! 4, eighth hats), a kick on every beat at 174, a bare click at 174, hip-hop at 90 and house at 124, each
//! with chords changing every bar.
//!
//! The targets follow Traktor 4.4.1 Automatic on the same songs (Carbon window 18 Nov: all seven at their own
//! tempo); `hv183_measure` records the table.

#[cfg(test)]
mod tests {
    const SR: u32 = 44100;
    const SECS: f64 = 60.0;

    #[derive(Clone, Copy)]
    enum Kind {
        Dnb,
        Four,
        HipHop,
        Click,
    }

    struct Gen {
        x: Vec<f64>,
        seed: u64,
    }

    impl Gen {
        fn noise(&mut self) -> f64 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            self.seed as f64 / u64::MAX as f64 * 2.0 - 1.0
        }
        fn add(&mut self, t0: f64, len: f64, f: impl Fn(f64, f64) -> f64) {
            let i0 = (t0 * SR as f64) as usize;
            let m = (len * SR as f64) as usize;
            for i in 0..m {
                if i0 + i >= self.x.len() {
                    break;
                }
                let s = i as f64 / SR as f64;
                let n = self.noise();
                self.x[i0 + i] += f(s, n);
            }
        }
        fn kick(&mut self, t0: f64, a: f64) {
            self.add(t0, 0.15, |s, _| a * (-s / 0.05).exp() * (2.0 * std::f64::consts::PI * (50.0 + 80.0 * (-s / 0.01).exp()) * s).sin());
        }
        fn snare(&mut self, t0: f64, a: f64) {
            self.add(t0, 0.12, |s, n| a * (-s / 0.04).exp() * n * 0.6 + 0.4 * a * (-s / 0.03).exp() * (2.0 * std::f64::consts::PI * 190.0 * s).sin());
        }
        fn hat(&mut self, t0: f64, a: f64) {
            self.add(t0, 0.03, |s, n| a * (-s / 0.008).exp() * n);
        }
        fn click(&mut self, t0: f64) {
            self.add(t0, 0.01, |s, _| 0.6 * (-s / 0.002).exp() * (2.0 * std::f64::consts::PI * 2000.0 * s).sin());
        }
    }

    fn song(kind: Kind, bpm: f64) -> Vec<f32> {
        let n = (SECS * SR as f64) as usize;
        let mut g = Gen { x: vec![0.0; n], seed: 99 };
        let period = 60.0 / bpm;
        let off = 0.013;
        let nb = ((SECS - off) / period) as usize;
        let roots = [55.0, 65.41, 49.0, 58.27, 61.74, 43.65];
        for b in 0..nb {
            let t0 = off + b as f64 * period;
            let ib = b % 4;
            match kind {
                Kind::Dnb => {
                    if ib == 0 {
                        g.kick(t0, 0.7);
                    }
                    if ib == 2 {
                        g.kick(t0 + period / 2.0, 0.7);
                    }
                    if ib == 1 || ib == 3 {
                        g.snare(t0, 0.5);
                    }
                    g.hat(t0, 0.06);
                    g.hat(t0 + period / 2.0, 0.06);
                }
                Kind::Four => {
                    g.kick(t0, 0.7);
                    if ib == 1 || ib == 3 {
                        g.snare(t0, 0.4);
                    }
                    g.hat(t0 + period / 2.0, 0.08);
                }
                Kind::HipHop => {
                    if ib == 0 {
                        g.kick(t0, 0.7);
                    }
                    if ib == 1 {
                        g.kick(t0 + period / 2.0, 0.55);
                    }
                    if ib == 1 || ib == 3 {
                        g.snare(t0, 0.5);
                    }
                    g.hat(t0, 0.06);
                    g.hat(t0 + period * 0.62, 0.06);
                }
                Kind::Click => g.click(t0),
            }
            if !matches!(kind, Kind::Click) && ib == 0 {
                let r = roots[(b / 4) % roots.len()];
                let (i0, i1) = (((t0) * SR as f64) as usize, (((t0 + 4.0 * period) * SR as f64) as usize).min(n));
                for i in i0..i1 {
                    let t = i as f64 / SR as f64;
                    for (mult, a) in [(1.0, 0.18), (4.0, 0.06), (5.04, 0.05), (6.0, 0.05)] {
                        g.x[i] += a * (2.0 * std::f64::consts::PI * r * mult * t).sin();
                    }
                }
            }
        }
        let peak = g.x.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-9);
        g.x.iter().flat_map(|v| {
            let s = (v / peak * 0.8) as f32;
            [s, s]
        })
        .collect()
    }

    fn automatic(kind: Kind, bpm: f64) -> f64 {
        crate::track::with_automatic(|| crate::track::analyse("t".into(), "a".into(), SR, song(kind, bpm)).bpm)
    }

    fn near(got: f64, want: f64) -> bool {
        (got - want).abs() < 0.1
    }

    /// Passing today and must keep passing (house, hip-hop, a kick on every beat at 174, the 174 click).
    #[test]
    fn hv183_automatic_keeps_house_hiphop_four_on_the_floor_and_the_click() {
        for (kind, bpm, what) in [(Kind::Four, 124.0, "house 124"), (Kind::HipHop, 90.0, "hip-hop 90"), (Kind::Four, 174.0, "kick on every beat 174"), (Kind::Click, 174.0, "click 174 (never 116)")] {
            crate::health::take_events();
            let got = automatic(kind, bpm);
            assert!(near(got, bpm), "{what}: {got}");
            assert!(!crate::health::take_events().iter().any(|e| e.0 == "tempo_doubled"), "{what}: logged as doubled");
        }
    }

    /// The HV-183 target: realistic drum and bass under Automatic at its own tempo, as Traktor 4.4.1 gives it
    /// (Carbon window 18 Nov: all seven songs at their own tempo) and as the manual says ("Drum and Bass tracks
    /// will have tempos in the 170BPM range instead of 85BPM").
    #[test]
    fn hv183_automatic_gives_drum_and_bass_at_its_own_tempo() {
        for bpm in [170.0, 174.0, 176.0] {
            crate::health::take_events();
            let got = automatic(Kind::Dnb, bpm);
            assert!(near(got, bpm), "drum and bass {bpm}: {got}");
            // V1+ REQ: a song the rule doubles gets one log line with both tempos and its ratio (170 is found
            // at its own tempo without the rule, so it has none)
            let lines: Vec<_> = crate::health::take_events().into_iter().filter(|e| e.0 == "tempo_doubled").collect();
            if bpm != 170.0 {
                assert_eq!(lines.len(), 1, "drum and bass {bpm}: {lines:?}");
                assert!(lines[0].1.contains(&format!("-> {bpm:.0}")) && lines[0].1.contains("snare ratio"), "{lines:?}");
            }
        }
    }

    /// What Harvesta's Automatic gives today on the generated set (does nothing unless `HARVESTA_HV183_OUT`
    /// names a file to write the table to).
    #[test]
    fn hv183_measure() {
        let Ok(out) = std::env::var("HARVESTA_HV183_OUT") else { return };
        let mut rows = vec!["song\ttrue_bpm\tautomatic\tstandard_85_170\tbackbeat_ratio_at_half".to_string()];
        for (kind, bpm, name) in [
            (Kind::Dnb, 170.0, "dnb-170"),
            (Kind::Dnb, 174.0, "dnb-174"),
            (Kind::Dnb, 176.0, "dnb-176"),
            (Kind::Four, 174.0, "four-on-floor-174"),
            (Kind::Click, 174.0, "click-174"),
            (Kind::HipHop, 90.0, "hiphop-90"),
            (Kind::Four, 124.0, "house-124"),
        ] {
            let std_ = crate::track::with_bpm_range(Some((85.0, 170.0)), || crate::track::analyse("t".into(), "a".into(), SR, song(kind, bpm)).bpm);
            let r = crate::track::backbeat_ratio(&song(kind, bpm), SR, if bpm > 120.0 { bpm / 2.0 } else { bpm });
            rows.push(format!("{name}\t{bpm:.1}\t{:.2}\t{std_:.2}\t{r:.3}", automatic(kind, bpm)));
        }
        std::fs::write(out, rows.join("\n") + "\n").unwrap();
    }
}
