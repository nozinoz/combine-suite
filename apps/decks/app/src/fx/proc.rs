use super::*;
use FxKind::*;

// ---- one effect instance ------------------------------------------------------------------------

/// Knob and button state handed to an effect each sample.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub k: [f32; 3],
    pub b: [bool; 3],
    pub dw: f32,
}

/// Delay T3 with FR.R: continuous time from 4/4 (min) to 1/32 (max), exponential (estimated).
pub fn t3_free_bars(k: f32) -> f64 {
    (1.0f64 / 32.0).powf(k.clamp(0.0, 1.0) as f64)
}

/// BeatSlicer Buffer patterns: 5 styles x 4 patterns of 16 slices (1/16 notes); the first of
/// each style is neutral (manual 8365-8376). Pattern contents are estimated.
pub(crate) const SLICER: [[[u8; 16]; 4]; 5] = {    const ID: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    [
        [ID, [0, 1, 2, 3, 0, 1, 2, 3, 8, 9, 10, 11, 8, 9, 10, 11], [0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7], [12, 13, 14, 15, 8, 9, 10, 11, 4, 5, 6, 7, 0, 1, 2, 3]],
        [ID, [0, 0, 2, 2, 4, 4, 6, 6, 8, 8, 10, 10, 12, 12, 14, 14], [0, 0, 0, 0, 4, 4, 4, 4, 8, 8, 8, 8, 12, 12, 12, 12], [0, 1, 0, 1, 4, 5, 4, 5, 8, 9, 8, 9, 12, 13, 12, 13]],
        [ID, [3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12], [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0], [0, 1, 2, 3, 7, 6, 5, 4, 8, 9, 10, 11, 15, 14, 13, 12]],
        [ID, [0, 1, 6, 7, 4, 5, 2, 3, 8, 9, 14, 15, 12, 13, 10, 11], [0, 3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13], [0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11]],
        [ID, [0, 1, 2, 0, 1, 2, 0, 1, 8, 9, 10, 8, 9, 10, 8, 9], [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7], [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15]],
    ]
};
/// Auto Bouncer patterns 0-4 and ALT 0-4: step lengths in 1/16 notes over one bar (estimated).
pub(crate) const BOUNCE_PATTERNS: [&[u8]; 10] = [    &[2, 2, 2, 2, 2, 2, 2, 2],
    &[1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    &[4, 4, 2, 2, 1, 1, 1, 1],
    &[3, 3, 2, 3, 3, 2],
    &[4, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1],
    &[8, 8],
    &[2, 2, 1, 1, 2, 2, 1, 1, 2, 2],
    &[1, 1, 2, 4, 8],
    &[6, 6, 4],
    &[1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2],
];
/// Formant frequencies (F1, F2, F3) from dark to bright: u, o, a, e, i. TYP off = "German",
/// TYP on = "English" (manual 8398-8402); textbook vowel formants (estimated).
pub(crate) const FORMANTS_DE: [[f32; 3]; 5] = [[325.0, 700.0, 2530.0], [450.0, 800.0, 2830.0], [800.0, 1200.0, 2500.0], [400.0, 2000.0, 2600.0], [250.0, 2200.0, 3000.0]];pub(crate) const FORMANTS_EN: [[f32; 3]; 5] = [[300.0, 870.0, 2240.0], [570.0, 840.0, 2410.0], [730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [270.0, 2290.0, 3010.0]];
/// One running effect (one per FX unit slot and mixer channel).
pub struct FxProc {
    pub(crate) kind: FxKind,    pub(crate) sr: f32,    pub(crate) ring: Ring,    pub(crate) cap: Vec<[f32; 2]>,    pub(crate) cap_n: usize,    pub(crate) cap_beat: f64,    pub(crate) fresh: bool,    pub(crate) t: f64,    pub(crate) head: f64,    pub(crate) rate: f32,    pub(crate) lag: f64,    pub(crate) xfade: f32,    pub(crate) verb: Option<Verb>,    pub(crate) fdn: Option<Fdn>,    pub(crate) use_fdn: bool,    pub(crate) meta: Option<Box<Meta>>,    pub(crate) use_meta: bool,    pub(crate) fresh_meta: bool,    pub(crate) meta3: Option<Box<MetaT3>>,    pub(crate) ice: Option<Box<Ice>>,    pub(crate) phz: PhZ,    pub(crate) bnc: [[f32; 3]; 2],    pub(crate) use_bnc: bool,    pub(crate) tapz: TapeZ,    pub(crate) use_tape: bool,    pub(crate) rampz: Option<Box<RampZ>>,    pub(crate) use_ramp: bool,    pub(crate) use_phz: bool,    pub(crate) use_ice: bool,    pub(crate) fresh_ice: bool,    pub(crate) use_meta3: bool,    pub(crate) fresh_meta3: bool,    pub(crate) svf: [Svf; 8],    pub(crate) lad: [Ladder; 4],    pub(crate) lp: [f32; 8],    pub(crate) ap: [[f32; 8]; 2],    pub(crate) taps: [XTap; 2],    pub(crate) dl: [DelayFilter; 2],    pub(crate) glide: [f32; 2],    pub(crate) ramp_from: f32,    pub(crate) ramp_to: f32,    pub(crate) ramp_x: f32,    pub(crate) last: [f32; 2],    pub(crate) lfo_free: f64,    pub(crate) lfo_off: f64,    pub(crate) lfo_reset: bool,    pub(crate) pulse: PulseEnv,    pub(crate) hold: [f32; 2],    pub(crate) hold_ph: [f32; 2],    pub(crate) osc: f64,    pub(crate) rng: u32,    pub(crate) gph: f32,    pub(crate) gstart: [f64; 2],    pub(crate) stretching: bool,    pub(crate) prev_b: [bool; 3],    pub(crate) bar_idx: i64,    pub(crate) gate_g: f32,    pub(crate) lim: f32,}

impl FxProc {
    pub fn new(kind: FxKind, sr: f32) -> Self {
        // history needed: the longest delay is one bar at 30 BPM (8 s)
        let ring_secs = match kind {
            Delay | DelayT3 | TapeDelay | RampDelay => 8.5,
            TurntableFx => 10.0,
            WormHole | EventHorizon => 2.5,
            PolarWind => 1.5,
            TransposeStretch | GranuPhase => 0.8,
            DarkMatter => 0.5,
            FlightTest => 0.08,
            Flanger | FlangerPulse | FlangerFlux => 0.05,
            _ => 0.0,
        };
        let cap_secs = match kind {
            Beatmasher | ReverseGrain => 8.5,
            BeatSlicer | TransposeStretch => 16.5,
            StrrretchSlow | StrrretchFast => 4.5,
            LaserSlicer => 2.5,
            Bouncer | AutoBouncer => 2.2,
            GranuPhase => 1.0,
            _ => 0.0,
        };
        let verb = matches!(kind, Reverb | ReverbT3 | Iceverb).then(|| Verb::new(sr));
        let fdn = matches!(kind, Reverb | ReverbT3).then(|| Fdn::new(sr));
        let meta = (kind == Reverb).then(|| Box::new(Meta::new(sr)));
        let meta3 = (kind == ReverbT3).then(|| Box::new(MetaT3::new(sr)));
        let ice = (kind == Iceverb).then(|| Box::new(Ice::new(sr)));
        FxProc {
            kind,
            sr,
            ring: Ring::new((ring_secs * sr) as usize),
            cap: vec![[0.0; 2]; (cap_secs * sr) as usize + 4],
            cap_n: 0,
            cap_beat: 0.0,
            fresh: true,
            t: 0.0,
            head: 0.0,
            rate: 1.0,
            lag: 0.0,
            xfade: 1.0,
            verb,
            fdn,
            use_fdn: REVERB_FDN,
            meta,
            use_meta: REVERB_META,
            fresh_meta: true,
            meta3,
            use_meta3: REVERB_T3_META,
            fresh_meta3: true,
            ice,
            phz: PhZ::default(),
            bnc: [[0.0; 3]; 2],
            use_bnc: BOUNCER_TR,
            tapz: TapeZ::default(),
            use_tape: env_flag("HARVESTA_FX_TAPE_TR", TAPE_TR),
            rampz: (kind == RampDelay).then(|| Box::new(RampZ::new())),
            use_ramp: env_flag("HARVESTA_FX_RAMP_TR", RAMP_TR),
            use_phz: PHASER_TR,
            use_ice: ICEVERB_META,
            fresh_ice: true,
            svf: [Svf::default(); 8],
            lad: [Ladder::default(); 4],
            lp: [0.0; 8],
            ap: [[0.0; 8]; 2],
            taps: [XTap::default(); 2],
            dl: [DelayFilter::default(); 2],
            glide: [0.0; 2],
            ramp_from: 0.0,
            ramp_to: 0.0,
            ramp_x: 1.0,
            last: [0.0; 2],
            lfo_free: 0.0,
            lfo_off: 0.0,
            lfo_reset: false,
            pulse: PulseEnv::default(),
            hold: [0.0; 2],
            hold_ph: [0.0; 2],
            osc: 0.0,
            rng: 0x1234_5678,
            gph: 0.0,
            gstart: [0.0; 2],
            stretching: false,
            prev_b: [false; 3],
            bar_idx: i64::MIN,
            gate_g: 1.0,
            lim: 0.0,
        }
    }
    pub fn kind(&self) -> FxKind {
        self.kind
    }
    /// The effect was switched on: buffer effects sample fresh audio (manual: "The effect has to
    /// be started in off mode and then turned on to sample the current audio").
    /// Select the reverb tank (tests, fitting).
    #[cfg(test)]
    pub fn set_fdn(&mut self, on: bool) {
        self.use_fdn = on;
    }
    #[cfg(test)]
    pub fn set_meta(&mut self, on: bool) {
        self.use_meta = on;
        self.use_meta3 = on;
        self.use_ice = on;
        self.use_phz = on;
        self.use_bnc = on;
        self.use_tape = on;
        self.use_ramp = on;
    }
    pub fn start(&mut self) {
        self.fresh = true;
        self.cap_n = 0;
        self.t = 0.0;
        self.rate = 1.0;
        self.lag = 0.0;
        self.xfade = 1.0;
        self.stretching = false;
        self.bar_idx = i64::MIN;
        self.pulse = PulseEnv::default();
    }
    /// LFO back to phase zero (the highest point) at the next sample.
    pub fn lfo_reset(&mut self) {
        self.lfo_reset = true;
    }

    /// Process one stereo frame; returns the effect's fully wet signal.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        if self.fresh {
            self.fresh = false;
            self.cap_beat = c.beat;
        }
        let y = match self.kind {
            Delay => self.delay(x, p, c),
            DelayT3 => self.delay_t3(x, p, c),
            TapeDelay => self.tape_delay(x, p, c),
            RampDelay => self.ramp_delay(x, p, c),
            Reverb | ReverbT3 | Iceverb => self.reverb(x, p),
            Flanger => self.flanger(x, p, c),
            FlangerPulse | FlangerFlux => self.flanger_mod(x, p),
            Phaser => if self.use_phz { self.phaser_tr(x, p, c) } else { self.phaser(x, p, c) },
            PhaserPulse | PhaserFlux => self.phaser_mod(x, p),
            Gater => self.gater(x, p, c),
            Beatmasher => self.beatmasher(x, p, c),
            FilterLfo | Filter92Lfo => self.filter_lfo(x, p, c),
            FilterPulse | Filter92Pulse => self.filter_pulse(x, p),
            Filter => self.filter(x, p),
            Filter92 => self.filter92(x, p),
            NoEffect => x,
            ReverseGrain => self.reverse_grain(x, p, c),
            TurntableFx => self.turntable(x, p),
            RingMod => self.ring_mod(x, p),
            DigitalLofi => self.lofi(x, p),
            Mulholland => self.mulholland(x, p),
            TransposeStretch => self.transpose(x, p, c),
            BeatSlicer => self.slicer(x, p, c),
            FormantFilter => self.formant(x, p),
            PeakFilter => self.peak(x, p),
            AutoBouncer => self.auto_bouncer(x, p, c),
            Bouncer => self.bouncer(x, p, c),
            WormHole => self.wormhole(x, p, c),
            LaserSlicer => self.laser_slicer(x, p, c),
            GranuPhase => self.granu_phase(x, p),
            BassOMatic => self.bass_o_matic(x, p),
            PolarWind => self.polar_wind(x, p),
            EventHorizon => self.event_horizon(x, p, c),
            Zzzurp => self.zzzurp(x, p),
            FlightTest => self.flight_test(x, p, c),
            StrrretchSlow => self.strrretch(x, p, false),
            StrrretchFast => self.strrretch(x, p, true),
            DarkMatter => self.dark_matter(x, p),
        };
        self.prev_b = p.b;
        if y[0].is_finite() && y[1].is_finite() { y } else { [0.0; 2] }
    }

    /// LFO phase: synced to the master clock (`beats` per period) or free running.
    #[inline]
    pub(crate) fn lfo(&mut self, c: &Clock, beats: f64, free: Option<f64>) -> f64 {
        if self.lfo_reset {
            self.lfo_reset = false;
            self.lfo_free = 0.0;
            self.lfo_off = -(c.beat / beats).rem_euclid(1.0);
        }
        match free {
            Some(secs) => {
                self.lfo_free = (self.lfo_free + 1.0 / (secs * self.sr as f64)).rem_euclid(1.0);
                self.lfo_free
            }
            None => (c.beat / beats + self.lfo_off).rem_euclid(1.0),
        }
    }

    /// Delay with a filter in the feedback loop and crossfading taps. `times` in frames.
    #[inline]
    pub(crate) fn fb_delay(&mut self, x: [f32; 2], times: [f32; 2], fb: f32, input_open: bool, filt: impl Fn(&mut Self, usize, f32) -> f32, xfade: bool) -> [f32; 2] {
        let inc = if xfade { 1.0 / (0.03 * self.sr) } else { 1.0 };
        let mut r = [0.0f32; 2];
        for ch in 0..2 {
            let t = times[ch].clamp(1.0, (self.ring.len() - 3) as f32);
            let mut tap = self.taps[ch];
            r[ch] = tap.read(&self.ring, ch, t, inc);
            self.taps[ch] = tap;
        }
        let mut w = [0.0f32; 2];
        for ch in 0..2 {
            let f = filt(self, ch, r[ch]);
            let inp = if input_open { x[ch] } else { 0.0 };
            // bounded so an endless freeze cannot run away
            w[ch] = (inp + f * fb).clamp(-2.0, 2.0);
            // the output is the filtered tap: Traktor 4.4.1's Delay T3 FILTER shapes the whole
            // output (low-pass near 200 Hz fully left, high-pass fully right; HV-059)
            r[ch] = f;
        }
        self.ring.push(w);
        r
    }

    /// Delay (HV-059, measured on Traktor 4.4.1): the output is the filtered tap only (no dry at full
    /// D/W); the filter sits in the loop, so every repeat is filtered once more; one repeat at unity
    /// gain with FEEDB at the minimum and FILTER fully left.
    pub(crate) fn delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let s = step(p.k[2], 7);
        let (l, r) = if p.b[1] { (DELAY_SPRD_L[s], DELAY_SPRD_R[s]) } else { (DELAY_RATES[s], DELAY_RATES[s]) };
        let bar = c.bar_frames() as f32;
        let frz = p.b[0];
        // FRZ: input closed, feedback at maximum (manual 7683-7685)
        let fb = if frz { 1.0 } else { delay_feedback(p.k[1]) };
        let (fh, fl, g) = delay_filter(p.k[0]);
        let gl = delay_loop_gain(p.k[0]);
        let sr = self.sr;
        let (ah, al) = (onepole_a(fh, sr), onepole_a(fl, sr));
        let inc = 1.0 / (0.03 * sr);
        let mut out = [0.0f32; 2];
        let mut w = [0.0f32; 2];
        for ch in 0..2 {
            let t = ([l, r][ch] as f32 * bar).clamp(1.0, (self.ring.len() - 3) as f32);
            let mut tap = self.taps[ch];
            let v = tap.read(&self.ring, ch, t, inc);
            self.taps[ch] = tap;
            // fully left the filter is out of the loop (measured flat)
            let f = if p.k[0] <= 0.002 { v } else { self.dl[ch].tick(v, ah, al) };
            out[ch] = if p.k[0] <= 0.002 { f } else { f * g };
            let fbk = if p.k[0] <= 0.002 { f } else { f * gl };
            let inp = if frz { 0.0 } else { x[ch] };
            // bounded so an endless freeze cannot run away
            w[ch] = (inp + fbk * fb).clamp(-2.0, 2.0);
        }
        self.ring.push(w);
        out
    }

    /// Output gain of the FILTER's low-pass side (kept out of the loop so the repeats cannot grow).
    #[inline]
    pub(crate) fn bipolar_gain(f: f32) -> f32 {
        if f < 0.49 { 10f32.powf((0.5 - f) * 2.0 * T3_LP_GAIN_DB / 20.0) } else { 1.0 }
    }
    /// Bipolar filter knob of Delay T3 / Ramp Delay: centre open, left low-pass, right high-pass.
    #[inline]
    pub(crate) fn bipolar_filter(s: &mut Self, ch: usize, v: f32, f: f32) -> f32 {
        let sr = s.sr;
        // a gentle low-pass in the loop: Traktor's repeats lose their top octave (-5 dB at 16 kHz
        // with FILTER centred and FEEDB 50 %)
        let v = tpt_lp1(&mut s.lp[6 + ch], v, T3_LOOP_LP_HZ, sr);
        if f < 0.49 {
            let u = (0.5 - f) * 2.0;
            let fc = 20000.0 * (T3_LP_MIN_HZ / 20000.0).powf(u);
            let a = onepole_a(fc, sr);
            let mut y = v;
            for i in 0..3 {
                y = lp1(&mut s.lp[2 * i + ch], y, a);
            }
            let q = 0.707 + u * (T3_LP_Q - 0.707);
            s.svf[ch].tick(y, fc * 3.6, q, sr).0
        } else if f > 0.51 {
            let u = (f - 0.5) * 2.0;
            let fc = 20.0 * (T3_HP_MAX_HZ / 20.0).powf(u);
            v - tpt_lp1(&mut s.lp[ch], v, fc, sr)
        } else {
            v
        }
    }

    pub(crate) fn delay_t3(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bar = c.bar_frames() as f32;
        let free = p.b[1];
        let bars = if free { t3_free_bars(p.k[2]) } else { T3_RATES[step(p.k[2], 7)] } as f32;
        // FRZ: input closed, the delay keeps playing with the set feedback (manual 7893-7895)
        let fb = knots(p.k[1], &[0.0, 0.5, 1.0], &[0.0, 0.65, 0.7]);
        let f = p.k[0];
        let y = self.fb_delay(x, [bars * bar; 2], fb, !p.b[0], move |s, ch, v| Self::bipolar_filter(s, ch, v, f), !free);
        let g = 10f32.powf(T3_OUT_DB / 20.0) * Self::bipolar_gain(f);
        [y[0] * g, y[1] * g]
    }

    /// Traktor-style Tape Delay (see `TapeZ`).
    pub(crate) fn tape_tr(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let w = 2.0 * PI / sr;
        let st = &mut self.tapz;
        let speed = p.k[2];
        let v_nom = 0.25 * 4f32.powf(speed);
        if st.v == 0.0 {
            st.v = v_nom;
        }
        // ACCL: the tape follows the SPEED knob slowly (off) or at once (on)
        let acc = if p.b[1] { 90.0 } else { 0.1427 };
        st.v += ((v_nom - st.v) * acc / sr).clamp(-(if p.b[1] { 18.0 } else { 0.0285 }) / sr, (if p.b[1] { 34.0 } else { 0.0539 }) / sr);
        let d = (0.06 * sr / st.v).clamp(2.0, (self.ring.len() - 3) as f32);
        let frz = p.b[0];
        let a0 = 55.64;
        let a2 = if frz { 1.0 } else { p.k[1] * 0.91 * 18.548 };
        let gl = (st.v * w * 6272.0).min(1.0);
        let al = |h: f32| (h * w).min(1.0);
        let (tb, ta, c288, c298) = {
            let t = |k: f32| 2f32.powf(k / 60.0 - 20.0);
            let tb = t(0.7 * p.k[0] * 398.6313 + 1000.684);
            let ta = t((1.0 - p.k[0]) * 398.6313 + 1000.684);
            let c288 = (1.5f32.min(2.0 * tb)).min((tb + 1.0) / 2.0 * w * 2793.85);
            let c298 = (if ta < 1.0 { 1.0 } else { 1.5f32 }).min(w / ((ta + 1.0) / 2.0) * 146.833);
            (tb, ta, c288, c298)
        };
        let mut r = [0.0f32; 2];
        let mut wr = [0.0f32; 2];
        for ch in 0..2 {
            let echo = self.ring.read_ch(ch, d);
            st.in_lp[ch] += al(20.6) * (x[ch] - st.in_lp[ch]);
            let xhp = x[ch] - st.in_lp[ch];
            st.echo_lp[ch] += gl * (echo - st.echo_lp[ch]);
            let m = if frz { echo } else { st.echo_lp[ch] };
            let u = a0 * xhp * if frz { 0.0 } else { 1.0 } + a2 * st.echo_lp[ch];
            let y = tape_sat(u);
            // the record path uses the previous sample's saturator output
            let yp = st.y_prev[ch];
            st.y_prev[ch] = y;
            st.h1[ch] += al(196.0) * (yp - st.h1[ch]);
            let r1 = yp - st.h1[ch];
            st.h2[ch] += al(98.0) * (r1 - st.h2[ch]);
            let r2 = r1 - st.h2[ch];
            let g = (w * 9397.0).min(1.0275);
            st.s1[ch] += g * (r2 - st.s2[ch] - 0.92 * st.s1[ch]);
            st.s2[ch] += g * st.s1[ch];
            wr[ch] = if frz { echo } else { st.s2[ch] };
            // output bus: HF shelf, LF shelf, plus the input
            st.o1[ch] += c288 * (m - st.o1[ch]);
            let sh = m + (tb - 1.0) * (m - st.o1[ch]);
            st.o2[ch] += c298 * (sh - st.o2[ch]);
            r[ch] = sh + (ta - 1.0) * st.o2[ch];
        }
        self.ring.push(wr);
        // limiter on the wet bus (ceiling 0.99991, instant attack, release about 8.7 dB/s)
        let pk = r[0].abs().max(r[1].abs()) * st.lim.max(1e-6);
        if st.lim == 0.0 {
            st.lim = 1.0;
        }
        if pk > 0.99991 {
            st.lim = (st.lim * 0.99991 / pk).max(1e-6);
        } else {
            st.lim = (st.lim * (1.0 + 1.0 / sr)).min(1.0);
        }
        [r[0] * st.lim, r[1] * st.lim]
    }

    pub(crate) fn tape_delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        if self.use_tape || PORT_TAPE.load(std::sync::atomic::Ordering::Relaxed) {
            return self.tape_tr(x, p);
        }
        let bar = c.bar_frames() as f32;
        let target = T3_RATES[step(p.k[2], 7)] as f32 * bar;
        // the virtual tape speed glides to the new time (ACCL: faster), bending the pitch
        let tc = if p.b[1] { 0.08 } else { 0.6 };
        let a = onepole_a(1.0 / tc, self.sr);
        if self.glide[0] <= 1.0 {
            self.glide[0] = target;
        }
        self.glide[0] += (target - self.glide[0]) * a;
        // slight wow of the tape
        self.osc = (self.osc + 0.8 / self.sr as f64).fract();
        let wow = (2.0 * std::f64::consts::PI * self.osc).sin() as f32 * 0.0004 * self.sr;
        let t = (self.glide[0] + wow).clamp(1.0, (self.ring.len() - 3) as f32);
        let frz = p.b[0];
        let fb = if frz { 1.0 } else { p.k[1] * 0.95 };
        let ahp = onepole_a(20.0 * 100f32.powf(p.k[0]), self.sr);
        let mut r = [0.0f32; 2];
        let mut w = [0.0f32; 2];
        for ch in 0..2 {
            r[ch] = self.ring.read_ch(ch, t);
            // FILT: high-pass in the loop, open at full left; tape saturation
            let lo = lp1(&mut self.lp[ch], r[ch], ahp);
            let v = (r[ch] - lo) * fb + if frz { 0.0 } else { x[ch] };
            w[ch] = (v * 1.3).tanh() / 1.3;
        }
        self.ring.push(w);
        // tape colour on the output, fitted to Traktor 4.4.1 (HV-059 part 3): a band 7-8 dB up
        // between a high-pass that FILT raises (60 Hz / 150 Hz / 600 Hz) and a low-pass that
        // SPEED opens (2 kHz / 7 kHz / 16 kHz, the faster tape keeping more top)
        let fh = knots(p.k[0], &[0.0, 0.5, 1.0], &TAPE_HP_LN).exp();
        let fl = knots(p.k[2], &[0.0, 0.5, 1.0], &TAPE_LP_LN).exp();
        let g = 10f32.powf(knots(p.k[2], &[0.0, 0.5, 1.0], &TAPE_GAIN_DB) / 20.0);
        let sr = self.sr;
        for ch in 0..2 {
            let h = self.svf[ch].tick(r[ch], fh, 1.0, sr).2;
            r[ch] = self.svf[2 + ch].tick(h, fl, 0.707, sr).0 * g;
        }
        r
    }

    pub(crate) fn ramp_delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        if self.use_ramp || PORT_RAMP.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(m) = self.rampz.as_mut() {
                let mut o = m.tick(x, p, c);
                let g = 10f32.powf(RAMP_WET_DB / 20.0);
                o[0] *= g;
                o[1] *= g;
                return o;
            }
        }
        let bar = c.bar_frames() as f32;
        let target = T3_RATES[step(p.k[2], 7)] as f32 * bar;
        let dur = RAMP_DURATIONS[step(p.k[1], 7)] as f32 * bar;
        if self.ramp_to <= 0.0 {
            self.ramp_from = target;
            self.ramp_to = target;
        }
        if (target - self.ramp_to).abs() > 0.5 {
            // DURATION: how long the delay takes to move to the new rate
            let cur = self.ramp_from + (self.ramp_to - self.ramp_from) * self.ramp_x;
            self.ramp_from = cur;
            self.ramp_to = target;
            self.ramp_x = 0.0;
        }
        self.ramp_x = (self.ramp_x + 1.0 / dur.max(1.0)).min(1.0);
        let t = self.ramp_from + (self.ramp_to - self.ramp_from) * self.ramp_x;
        let frz = p.b[0];
        // FB+: feedback raised to 90 % (manual 8494); otherwise 50 % (estimated)
        let fb = if frz { 1.0 } else if p.b[1] { 0.9 } else { 0.55 };
        let f = p.k[0];
        // output 2 dB under Delay T3's (Traktor 4.4.1, HV-059 part 3)
        let g = 10f32.powf(RAMP_OUT_DB / 20.0) * Self::bipolar_gain(f);
        let mut r = [0.0f32; 2];
        let mut w = [0.0f32; 2];
        for ch in 0..2 {
            r[ch] = self.ring.read_ch(ch, t.clamp(1.0, (self.ring.len() - 3) as f32));
            let v = Self::bipolar_filter(self, ch, r[ch], f);
            w[ch] = (if frz { 0.0 } else { x[ch] } + v * fb).clamp(-2.0, 2.0);
            // the output is the filtered tap, as on Delay T3 (Traktor 4.4.1, HV-059)
            r[ch] = v * g;
        }
        self.ring.push(w);
        r
    }

    pub(crate) fn reverb(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let frz = p.b[0];
        let size = p.k[2];
        let (scale, fb, damp, hp_fc, iced) = match self.kind {
            // HP open at full left, LP open at full right (manual 7702-7705); the damping range
            // follows Traktor 4.4.1's measured top octave (-10 dB at 16 kHz with LP open, -20 dB
            // closed; HV-059)
            Reverb => (0.5 + 1.2 * size, knots(size, &[0.0, 0.5, 1.0], &[0.72, 0.875, 0.97]), 0.25 + (1.0 - p.k[1]) * 0.3, 20.0 * 100f32.powf(p.k[0]), false),
            // Reverb T3: the manual has LP open at full left and HP open at full right (8239-8240),
            // but Traktor 4.4.1 measures the other way: LP knob fully left damps the top (-13 dB at
            // 16 kHz), HP knob fully right cuts the lows (-21 dB at 31 Hz); longer than Reverb in the
            // middle (RT60 0.5 / 3.1 / 7.6 s at SIZE 0 / 50 / 100 %; HV-059)
            ReverbT3 => (0.5 + 1.2 * size, knots(size, &[0.0, 0.5, 1.0], &[0.8, 0.94, 0.97]), 0.35 + (1.0 - p.k[0]) * 0.45, 20.0 * 100f32.powf(p.k[1]), false),
            // Iceverb: SIZE still works while frozen (pitch effects); filter outside the loop
            _ => (0.35 + 1.15 * size, knots(size, &[0.0, 0.5, 1.0], &[0.98, 0.95, 0.98]), 0.1, 20.0, true),
        };
        // FRZ: input closed, output left open (feedback held)
        let fb = if frz { 1.0 } else { fb };
        let input = if frz { [0.0; 2] } else { x };
        if self.use_meta && self.kind == Reverb {
            if let Some(m) = self.meta.as_mut() {
                m.set(size, p.k[0], p.k[1], sr, self.fresh_meta);
                self.fresh_meta = false;
                let mut o = m.tick(input, sr);
                #[allow(unused_mut)]
                let mut wet = META_WET_DB;
                #[cfg(test)]
                if let Some(w) = META_WET_OVERRIDE.with(|c| c.get()) {
                    wet = w;
                }
                let g = 0.9 * 10f32.powf(knots(size, &[0.0, 0.5, 1.0], &wet) / 20.0);
                o[0] *= g;
                o[1] *= g;
                return o;
            }
        }
        if self.use_meta3 && self.kind == ReverbT3 {
            if let Some(m) = self.meta3.as_mut() {
                m.set(size, p.k[0], p.k[1], sr, self.fresh_meta3);
                self.fresh_meta3 = false;
                let mut o = m.tick(input, sr);
                #[allow(unused_mut)]
                let mut wet = META_T3_WET_DB;
                #[cfg(test)]
                if let Some(w) = META_T3_WET_OVERRIDE.with(|c| c.get()) {
                    wet = w;
                }
                let g = 10f32.powf(knots(size, &[0.0, 0.5, 1.0], &wet) / 20.0);
                o[0] *= g;
                o[1] *= g;
                return o;
            }
        }
        if self.use_ice && self.kind == Iceverb {
            if let Some(m) = self.ice.as_mut() {
                m.set(size, p.k[1], p.k[0], frz, sr, self.fresh_ice);
                self.fresh_ice = false;
                #[allow(unused_mut)]
                let mut wet = ICE_WET_DB;
                #[cfg(test)]
                if let Some(w) = ICE_WET_OVERRIDE.with(|c| c.get()) {
                    wet = w;
                }
                let g = 10f32.powf(knots(size, &[0.0, 0.5, 1.0], &wet) / 20.0);
                let o = m.tick(x);
                return [o[0] * g, o[1] * g];
            }
        }
        let a = onepole_a(hp_fc, sr);
        // Reverb HP: one pole with a shelf floor (Traktor 4.4.1 at HP 50 %: lows -10 dB, at 100 %:
        // -25 dB under the peak, rising 6 dB per octave; HV-059)
        let depth = match self.kind {
            Reverb => 1.0 - 10f32.powf(-35.0 * p.k[0] / 20.0),
            ReverbT3 => 1.0 - 10f32.powf(-40.0 * p.k[1] / 20.0),
            _ => 1.0,
        };
        let mut inp = [0.0f32; 2];
        for ch in 0..2 {
            let lo = lp1(&mut self.lp[ch], input[ch], a);
            inp[ch] = input[ch] - lo * depth;
        }
        let Some(v) = self.verb.as_mut() else { return x };
        if self.use_fdn && !iced {
            if let Some(f) = self.fdn.as_mut() {
                let t = fdn_tune(self.kind);
                let lpk = if self.kind == Reverb { p.k[1] } else { p.k[0] };
                let rt = if frz { 0.0 } else { knots(size, &[0.0, 0.5, 1.0], &t.rt) };
                let mut out = f.tick(inp, scale, rt, t.damp0 + (1.0 - lpk) * t.damp1, sr);
                let g = 10f32.powf(knots(size, &[0.0, 0.5, 1.0], &t.wet_db) / 20.0);
                let sh = 10f32.powf(knots(size, &[0.0, 0.5, 1.0], &t.shelf_db) / 20.0) - 1.0;
                let fc = t.lp_hz[0] * (t.lp_hz[1] / t.lp_hz[0]).powf(lpk);
                for ch in 0..2 {
                    let lo = tpt_lp1(&mut f.sh[ch], out[ch], 180.0, sr);
                    out[ch] = tpt_lp1(&mut f.top[ch], (out[ch] + lo * sh) * g, fc, sr);
                }
                return out;
            }
        }
        let mut out = v.tick(inp, scale, fb, damp);
        if iced {
            // ICING: resonance, COLOR: cutoff of a self-oscillating filter after the reverb
            // centre near 63 Hz fully left and 700 Hz in the middle, the ring about an octave wide at 50 %,
            // wet level from the measurements (Traktor 4.4.1, HV-059)
            // (HV-059 part 3) two band-passes in series: the skirts fall 12 dB per octave as
            // measured; COLOR 60 Hz / 680 Hz / 7 kHz, Q 0.5 / 0.8 / 4 over ICING
            let fc = knots(p.k[1], &[0.0, 0.5, 1.0], &ICEVERB_FC_LN).exp();
            let q = knots(p.k[0], &[0.0, 0.5, 1.0], &[0.5, 0.8, 4.0]);
            let gq = 10f32.powf(knots(p.k[0], &[0.0, 0.5, 1.0], &[0.0, 7.0, 0.0]) / 20.0);
            for ch in 0..2 {
                // band-pass around COLOR; ICING raises its ring (peak gain = Q)
                let (_, bp, _) = self.svf[ch].tick(out[ch], fc, q, sr);
                let bp = self.svf[2 + ch].tick(bp, fc, q, sr).1 / q;
                out[ch] = (bp * 0.8).tanh() * ICEVERB_WET * gq;
            }
        } else if matches!(self.kind, Reverb | ReverbT3) {
            // wet level measured on Traktor 4.4.1: about 17.5 dB under this tank's, 11 dB at the largest SIZE (HV-059)
            // (HV-059 part 3) Reverb: a one-pole low-pass on the wet that the LP knob opens from
            // 8 kHz to 22 kHz, as Traktor's top octave falls further than the tank's damping
            let g = if self.kind == Reverb { REVERB_WET * knots(size, &[0.0, 0.5, 1.0], &[1.2, 1.2, 1.6]) } else { REVERB_T3_WET * knots(size, &[0.0, 0.5, 1.0], &[0.52, 1.23, 2.2]) };
            for ch in 0..2 {
                out[ch] *= g;
                if self.kind == Reverb {
                    let fc = 8000.0 * (22000.0f32 / 8000.0).powf(p.k[1]);
                    out[ch] = tpt_lp1(&mut self.lp[4 + ch], out[ch], fc, sr);
                }
            }
        } else {
            for ch in 0..2 {
                let lo = lp1(&mut self.lp[2 + ch], out[ch], a);
                out[ch] -= lo;
            }
        }
        out
    }

    pub(crate) fn flanger(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let free = p.b[1].then(|| free_period(p.k[2]));
        let beats = LFO_RATES[step(p.k[2], 11)] * BAR;
        let ph = self.lfo(c, beats, free);
        // FEEDB: measured levels put the loop at 0.45 in the middle and about 0.6 at the maximum (HV-059)
        let fbk = knots(p.k[1], &[0.0, 0.5, 1.0], &[0.0, 0.45, FLANGER_FB_MAX]);
        let mut r = [0.0f32; 2];
        for ch in 0..2 {
            // SPRD: phase offset of the right channel, up to half a period
            let v = lfo_cos(ph + ch as f64 * p.k[0] as f64 * 0.5, p.b[0]);
            // highest point = shortest delay = highest frequency
            let ms = 0.3 + 6.0 * (1.0 - v);
            r[ch] = self.ring.read_ch(ch, ms * 0.001 * self.sr);
        }
        self.ring.push([x[0] + r[0] * fbk, x[1] + r[1] * fbk]);
        // output level measured on Traktor 4.4.1: noise at -0.1 dB with FEEDB 0, -1.2 dB at 50 %,
        // -2.5 dB at 100 % (HV-059)
        let g = FLANGER_OUT * knots(p.k[1], &[0.0, 0.5, 1.0], &[1.0, 1.0, 0.83]);
        [g * (x[0] + r[0]), g * (x[1] + r[1])]
    }

    /// Flanger Pulse / Flanger Flux.
    pub(crate) fn flanger_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let (fbk, ms) = if self.kind == FlangerPulse {
            let sh = p.k[0];
            let pulse = self.pulse.tick(x, 0.6, sh * sh * 0.3, 0.05 * 30f32.powf(sh), sr);
            let amnt = (p.k[2] - 0.5) * 2.0;
            (p.k[1] * 0.9, (3.0 * 2f32.powf(-amnt * pulse * 3.0)).clamp(0.15, 12.0))
        } else {
            // PITCH: centre neutral, to either side from high to low frequencies
            let d = (p.k[1] - 0.5).abs() * 2.0;
            let target = 0.05 + d * 9.95;
            self.glide[0] += (target - self.glide[0]) * onepole_a(30.0, sr);
            (p.k[0] * 0.9, self.glide[0])
        };
        // FB-: inverted feedback (odd harmonics only)
        let fbk = if p.b[0] { -fbk } else { fbk };
        let mut r = [0.0f32; 2];
        for ch in 0..2 {
            // SPR: offset between the left and right flanging
            let m = if p.b[1] && ch == 1 { 1.3 } else { 1.0 };
            r[ch] = self.ring.read_ch(ch, (ms * m * 0.001 * sr).max(1.0));
        }
        self.ring.push([x[0] + r[0] * fbk, x[1] + r[1] * fbk]);
        [0.6 * (x[0] + r[0]), 0.6 * (x[1] + r[1])]
    }

    #[inline]
    pub(crate) fn allpass_chain(&mut self, ch: usize, v: f32, fc: f32, stages: usize, fb: f32) -> f32 {
        let t = (PI * (fc / self.sr).clamp(1e-5, 0.49)).tan();
        let a = (t - 1.0) / (t + 1.0);
        let mut v = v + self.last[ch] * fb;
        for s in 0..stages {
            let z = self.ap[ch][s];
            let y = a * v + z;
            self.ap[ch][s] = v - a * y;
            v = y;
        }
        self.last[ch] = v.clamp(-2.0, 2.0);
        v
    }

    /// Traktor-style Phaser (see `PhZ`). `bps` = beats per second of the clock.
    pub(crate) fn phaser_tr(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let free = p.b[1].then(|| free_period(p.k[2]));
        let beats = LFO_RATES[step(p.k[2], 11)] * BAR;
        let ph = self.lfo(c, beats, free) as f32;
        let f = p.k[1];
        let k = 0.1 + 0.774 * (2.0 - f) * f;
        let pos = (10.0 * k).clamp(0.0, 9.999);
        let i = pos as usize;
        let qq = PHASER_QQ[i] + (PHASER_QQ[i + 1] - PHASER_QQ[i]) * (pos - i as f32);
        let st = &mut self.phz;
        if st.n & 7 == 0 {
            let bps = (c.bpm / 60.0) as f32;
            let lo = 65.0 + 14.0 * (1.0 - 1.0 / (1.0 + (bps - 2.3).max(0.0))).powi(2);
            let off = 0.5 * p.k[0] * p.k[0];
            for ch in 0..2 {
                let phi = (ph + ch as f32 * off).rem_euclid(1.0);
                let mut t = 2.0 * (phi - 0.5).abs();
                if p.b[0] {
                    t = 1.0 - t;
                }
                let u = 0.5 * t * t + 0.5 * t;
                let n = lo + u * (113.3 - lo);
                let f0 = (8.17742 * 2f32.powf(n * 0.083_329_2)).clamp(sr * 4.069e-5, sr * 0.470_588_2);
                let w0 = f0 * 2.0 * PI / sr;
                let (s, co) = w0.sin_cos();
                st.ab[ch] = [(1.0 - s) / (1.0 + s), -2.0 * co / (1.0 + s)];
            }
        }
        st.n = st.n.wrapping_add(1);
        let g = (PI * (14000f32.min(0.494 * sr) / sr)).tan();
        let cc = sr * 1.1338e-5;
        let pp = (1.0 - cc) / (1.0 + cc);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            // positive feedback, one sample late
            let u = x[ch] + k * st.q[ch];
            let y = u.clamp(-16.0, 16.0);
            let mut v = (1.0 - y.abs() / 32.0) * y;
            let [a, b] = st.ab[ch];
            for s in 0..4 {
                let z = &mut st.bq[ch][s];
                let o = a * v + b * z[0] + z[1] - b * z[2] - a * z[3];
                z[1] = z[0];
                z[0] = v;
                z[3] = z[2];
                z[2] = o;
                v = o;
            }
            // loop filter: one-pole low-pass (TPT), then a first-order allpass
            let vv = (v - st.lp[ch]) * g / (1.0 + g);
            let lp = vv + st.lp[ch];
            st.lp[ch] = lp + vv;
            let ap = pp * lp + st.ap_in[ch] - pp * st.ap_out[ch];
            st.ap_in[ch] = lp;
            st.ap_out[ch] = ap;
            st.q[ch] = ap;
            // dw = 1: out = qq * (u - (1 - k) * in)
            out[ch] = qq * (u - (1.0 - k) * x[ch]);
        }
        out
    }

    pub(crate) fn phaser(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let free = p.b[1].then(|| free_period(p.k[2]));
        let beats = LFO_RATES[step(p.k[2], 11)] * BAR;
        let ph = self.lfo(c, beats, free);
        // FEEDB and output level from the measured noise levels on Traktor 4.4.1 (-0.4 / -1.7 /
        // -3.2 dB with FEEDB 0 / 50 / 100 %; HV-059)
        let fb = knots(p.k[1], &[0.0, 0.5, 1.0], &[0.0, 0.425, PHASER_FB_MAX]);
        let g = 0.6 * knots(p.k[1], &[0.0, 0.5, 1.0], &[1.05, 0.87, 0.75]);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let v = lfo_cos(ph + ch as f64 * p.k[0] as f64 * 0.5, p.b[0]);
            let fc = 200.0 * 2f32.powf(v * 5.0);
            let a = self.allpass_chain(ch, x[ch], fc, 6, fb);
            out[ch] = g * (x[ch] + a);
        }
        out
    }

    /// Phaser Pulse / Phaser Flux (8PL: 8 instead of 6 poles).
    pub(crate) fn phaser_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let (fb, fc) = if self.kind == PhaserPulse {
            let sh = p.k[0];
            let pulse = self.pulse.tick(x, 0.6, sh * sh * 0.3, 0.05 * 30f32.powf(sh), sr);
            let amnt = (p.k[2] - 0.5) * 2.0;
            (p.k[1] * 0.85, (800.0 * 2f32.powf(amnt * pulse * 4.0)).clamp(60.0, 16000.0))
        } else {
            let d = (p.k[1] - 0.5).abs() * 2.0;
            let target = 16000.0 * 2f32.powf(-d * 6.3);
            if self.glide[0] < 1.0 {
                self.glide[0] = target;
            }
            self.glide[0] += (target - self.glide[0]) * onepole_a(30.0, sr);
            (p.k[0] * 0.85, self.glide[0])
        };
        let stages = if p.b[0] { 8 } else { 6 };
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let m = if p.b[1] && ch == 1 { 1.3 } else { 1.0 };
            let a = self.allpass_chain(ch, x[ch], fc * m, stages, fb);
            out[ch] = 0.6 * (x[ch] + a);
        }
        out
    }

    pub(crate) fn gater(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        // STT: 3/16 gating; otherwise the RATE steps (Off = no gating)
        let bars = if p.b[1] { GATER_STT } else { GATER_RATES[step(p.k[2], 5)] };
        let target = if bars <= 0.0 {
            1.0
        } else {
            let ph = (c.beat / (bars * BAR)).rem_euclid(1.0) as f32;
            // SHAPE: min..centre 1 % -> 50 % hold, then closed; centre..max the hold shrinks to 0
            // and an exponential decay follows, reaching -30 dB at the end of the step at the
            // maximum (Traktor 4.4.1: open above -6 dB for 49 % at the centre, 22 % at the
            // maximum; HV-059)
            let sh = p.k[1];
            if sh < 0.5 {
                if ph < 0.01 + 0.49 * sh / 0.5 { 1.0 } else { 0.0 }
            } else {
                let t = (sh - 0.5) / 0.5;
                let hold = 0.5 * (1.0 - t);
                if ph < hold {
                    1.0
                } else if t > 0.01 {
                    let d_db = 30.0 / t * (ph - hold) / (1.0 - hold);
                    if d_db > 90.0 { 0.0 } else { 10f32.powf(-d_db / 20.0) }
                } else {
                    0.0
                }
            }
        };
        // 1 ms smoothing against clicks
        self.gate_g += (target - self.gate_g) * onepole_a(1000.0, self.sr);
        let g = self.gate_g;
        // NOISE: hiss rising 6 dB per octave (differenced white noise), gated with the music;
        // continuous level measured on Traktor 4.4.1 about -45 dBFS at 50 % and -21 dBFS at 100 % (HV-059)
        let r = rand(&mut self.rng);
        let hiss = (r - self.hold[0]) * (1.0 / 0.816);
        self.hold[0] = r;
        let n = hiss * gater_noise_rms(p.k[0]) * g;
        // MTE: music muted, only the noise passes. NOISE above the centre also fades the music
        // out: at the maximum only the hiss remains (measured -66 dB at 31 Hz, HV-059)
        let fade = knots(p.k[0], &[0.0, 0.5, 1.0], &[1.0, 1.0, 0.0]);
        let m = if p.b[0] { 0.0 } else { g * fade };
        [x[0] * m + n, x[1] * m + n]
    }

    /// Record into the capture buffer until `len` frames are held.
    #[inline]
    pub(crate) fn record(&mut self, x: [f32; 2], len: usize) {
        if self.cap_n < len.min(self.cap.len()) {
            self.cap[self.cap_n] = x;
            self.cap_n += 1;
        }
    }

    pub(crate) fn beatmasher(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bar = c.bar_frames();
        let cap_len = (bar as usize).min(self.cap.len());
        // ON samples one bar at the master tempo
        self.record(x, cap_len);
        let li = step(p.k[2], 7);
        let len = (BM_LENGTHS[li] * bar).max(32.0);
        // ROT: 1/8-note steps; at the minimum length it rotates continuously
        let rot = if li == 0 { p.k[1] as f64 * bar } else { (p.k[1] * 8.0).floor().min(7.0) as f64 * bar / 8.0 };
        // WRP: re-sync on each bar of the master clock
        let t = if p.b[0] { (c.beat / BAR).rem_euclid(1.0) * bar } else { self.t };
        self.t += 1.0;
        let seg = t.rem_euclid(len);
        let pos = rot + if p.b[1] { len - 1.0 - seg } else { seg };
        let pos = pos.rem_euclid(cap_len.max(1) as f64);
        let buffered = if (pos as usize) < self.cap_n { rd_loop(&self.cap, self.cap_n.max(1), pos) } else { x };
        let fade = (seg.min(len - seg) / 64.0).min(1.0) as f32;
        let f = seg / len;
        let g = p.k[0];
        if g < 0.5 {
            // left half: progressively bigger chunks of the buffer mixed in (full left = bypass)
            if f < (g / 0.5) as f64 {
                [buffered[0] * fade + x[0] * (1.0 - fade), buffered[1] * fade + x[1] * (1.0 - fade)]
            } else {
                x
            }
        } else {
            // right half: the buffer, with progressively bigger chunks cut out like a gater
            // fully right about a fifth of each step stays open (Traktor 4.4.1: open 21 % at LEN 1/32; HV-059)
            let open = 1.0 - (g - 0.5) / 0.5 * 0.79;
            if f < open as f64 { [buffered[0] * fade, buffered[1] * fade] } else { [0.0; 2] }
        }
    }

    /// Two overlapping Hann-windowed grains. A grain starts at `new_start` and reads
    /// `step_per` source frames per output frame; `read` fetches a source frame.
    #[inline]
    pub(crate) fn grains(&mut self, size: f32, new_start: impl Fn(&Self) -> f64, read: impl Fn(&Self, f64) -> [f32; 2], step_per: f64) -> [f32; 2] {
        let inc = 1.0 / size.max(16.0);
        let prev = self.gph;
        self.gph = (self.gph + inc).fract();
        let mut out = [0.0f32; 2];
        for gi in 0..2 {
            let ph = (self.gph + gi as f32 * 0.5).fract();
            let pph = (prev + gi as f32 * 0.5).fract();
            if ph < pph {
                self.gstart[gi] = new_start(self);
            }
            let pos = self.gstart[gi] + ph as f64 * size as f64 * step_per;
            let s = read(self, pos);
            let w = hann(ph);
            out[0] += s[0] * w;
            out[1] += s[1] * w;
        }
        out
    }

    pub(crate) fn reverse_grain(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bar = c.bar_frames() as usize;
        self.record(x, bar);
        if self.cap_n < 64 {
            return x;
        }
        let avail = self.cap_n;
        // PITCH: normal at full right, lower to the left; SPEED: normal at full right
        let ratio = 2f64.powf(-(1.0 - p.k[0] as f64) * 3.0);
        let size = 0.01 * 50f32.powf(p.k[1]) * self.sr;
        let speed = 0.05 + 0.95 * p.k[2] as f64;
        // FWD: forward instead of backward playback
        let dir = if p.b[1] { 1.0 } else { -1.0 };
        // INV: the grains come in reversed order
        let head_dir = if p.b[0] { -dir } else { dir };
        if self.t == 0.0 {
            self.head = avail as f64;
        }
        self.t += 1.0;
        self.head = (self.head + head_dir * speed).rem_euclid(avail as f64);
        let head = self.head;
        self.grains(size, |_| head, |s, pos| rd_loop(&s.cap, avail, pos), dir * ratio)
    }

    pub(crate) fn turntable(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        self.ring.push(x);
        // B.SPD: time from full speed to a stop, measured on Traktor 4.4.1 (HV-059 part 3): about
        // 5 s at the minimum, 1.25 s in the middle, 0.15 s at the maximum (the pitch falls
        // linearly); the spin-up back to speed takes as long, but never less than 1.3 s
        let brake_s = turntable_brake_s(p.k[2]);
        let up = !p.b[0] && !p.b[2] && self.rate < 1.0;
        let slope = 1.0 / (if up { brake_s.max(TURNTABLE_SPINUP_MIN_S) } else { brake_s } * sr);
        let (target, sl) = if p.b[2] {
            // REW: rewind, its acceleration from B.SPD
            (-3.0, slope * 3.0)
        } else if p.b[0] {
            (0.0, slope)
        } else if p.b[1] {
            // RCK: rocking motion, AMNT depth, R.SPD speed 0.5..8 Hz
            self.osc = (self.osc + (0.5 * 16f64.powf(p.k[1] as f64)) / sr as f64).fract();
            (1.0 + p.k[0] * 0.9 * (2.0 * std::f64::consts::PI * self.osc).sin() as f32, 1.0)
        } else {
            (1.0, slope)
        };
        let d = target - self.rate;
        self.rate += d.clamp(-sl, sl);
        self.lag = (self.lag + 1.0 - self.rate as f64).clamp(0.0, (self.ring.len() - 8) as f64);
        let idle = !p.b[0] && !p.b[1] && !p.b[2] && (self.rate - 1.0).abs() < 1e-3;
        if idle && self.lag > 0.0 {
            // back at normal speed: fade over to the live signal (20 ms)
            self.xfade = (self.xfade - 1.0 / (0.02 * sr)).max(0.0);
            if self.xfade <= 0.0 {
                self.lag = 0.0;
            }
        } else if !idle {
            self.xfade = 1.0;
        }
        if self.lag <= 0.0 {
            self.xfade = 1.0;
            return x;
        }
        let s = self.ring.read((self.lag + 1.0) as f32);
        // the level holds while the pitch falls (Traktor 4.4.1: -0.1 dB at 7 % speed) and goes
        // only as the record stops
        let g = (self.rate.abs() * 30.0).min(1.0);
        let w = self.xfade;
        [s[0] * g * w + x[0] * (1.0 - w), s[1] * g * w + x[1] * (1.0 - w)]
    }

    pub(crate) fn ring_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let f = ring_hz(p.k[2]);
        self.osc = (self.osc + f as f64 / self.sr as f64).fract();
        let s = (2.0 * std::f64::consts::PI * self.osc).sin() as f32;
        // RAW: sine at full left, filtered square at full right
        let sq = lp1(&mut self.lp[0], s.signum(), onepole_a(f * 4.0, self.sr));
        let m = s * (1.0 - p.k[1]) + sq * p.k[1];
        // AM-RM: amplitude modulation (left) to ring modulation (right)
        let am = 0.5 + 0.5 * m;
        let g = am * (1.0 - p.k[0]) + m * p.k[0];
        [x[0] * g, x[1] * g]
    }

    pub(crate) fn lofi(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        // BIT: full bit depth at full left, just above one bit at full right
        let bits = 16.0 - 14.8 * p.k[0];
        let q = 2f32.powf(bits - 1.0);
        // SRTE: no reduction at full left, 100 Hz at full right
        let fs = self.sr * (100.0 / self.sr).powf(p.k[2]);
        let inc = fs / self.sr;
        // SPREAD: the right channel samples half a period later
        let off = if p.b[0] { 0.5 } else { 0.0 };
        self.hold_ph[0] += inc;
        let mut out = [0.0f32; 2];
        let wrapped = self.hold_ph[0] >= 1.0;
        self.hold_ph[0] = self.hold_ph[0].fract();
        let ph1 = (self.hold_ph[0] + off).fract();
        let wrapped1 = ph1 < self.hold_ph[1];
        self.hold_ph[1] = ph1;
        for ch in 0..2 {
            let take = if ch == 0 { wrapped } else { wrapped1 } || p.k[2] < 0.001;
            if take {
                self.hold[ch] = (x[ch] * q).round() / q;
            }
            // SMTH: a lag on the sample-rate reduction
            let a = 1.0 - 0.995 * p.k[1].sqrt();
            out[ch] = lp1(&mut self.lp[ch], self.hold[ch], a);
        }
        out
    }

    pub(crate) fn mulholland(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let tone = 80.0 * 2f32.powf(p.k[0] * 6.0);
        // FB-: inverted feedback
        let fb = p.k[1] * 1.2 * if p.b[0] { -1.0 } else { 1.0 };
        let d = p.k[2];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            // feedback through a band-pass at TONE; a whisper of noise lets it self-oscillate
            let (_, bp, _) = self.svf[ch].tick(self.last[ch], tone, 4.0, sr);
            let inp = x[ch] + bp * fb + rand(&mut self.rng) * 1e-5;
            // DRIVE: feeds one of two overdrive units at the ends, a mix in between
            let a = (inp * (1.0 - d) * 8.0).tanh();
            let b = (inp * d * 8.0 + 0.3).tanh() - 0.3f32.tanh();
            let y = (a + b) * 0.5;
            self.last[ch] = y;
            out[ch] = y;
        }
        out
    }

    pub(crate) fn transpose(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        self.ring.push(x);
        let ratio = 2f64.powf(key_semis(p.k[2]) as f64 / 12.0).max(1.0 / 32.0);
        // GRN: grain size 333 ms (left) .. 5 ms (right); otherwise linked internally (estimated 60 ms)
        let size = if p.b[0] { grain_ms(p.k[1]) / 1000.0 } else { 0.06 } * self.sr;
        let strch = p.k[0];
        if strch > 0.01 && !self.stretching {
            // STRCH left its full-left position: record 1 bar (2 with ST.2), then loop it
            self.stretching = true;
            self.cap_n = 0;
            self.head = 0.0;
        } else if strch <= 0.01 {
            self.stretching = false;
        }
        let bars = if p.b[1] { 2.0 } else { 1.0 };
        let cap_len = ((bars * c.bar_frames()) as usize).min(self.cap.len());
        if self.stretching {
            self.record(x, cap_len);
        }
        if self.stretching && self.cap_n >= cap_len {
            // the more to the right, the slower; full right stops on a single grain
            self.head = (self.head + (1.0 - strch as f64)).rem_euclid(cap_len as f64);
            let head = self.head;
            return self.grains(size, |_| head, |s, pos| rd_loop(&s.cap, cap_len, pos), ratio);
        }
        // live pitch shifting: the grains read the history just behind the input
        let maxb = (self.ring.len() - 4) as f64;
        let back0 = (size as f64 * ratio.max(1.0) + 2.0).min(maxb);
        self.t += 1.0;
        let now = self.t;
        self.grains(size, |_| now - back0, move |s, pos| s.ring.read((now - pos).clamp(1.0, maxb) as f32), ratio)
    }

    pub(crate) fn slicer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bf = c.beat_frames();
        let go = p.b[0];
        if go && !self.prev_b[0] {
            // GO: buffer and manipulate at the same time
            self.cap_n = 0;
            self.cap_beat = c.beat;
        }
        let two = p.b[1];
        let cap_len = ((2.0 * BAR * bf) as usize).min(self.cap.len());
        self.record(x, cap_len);
        // after ON the effect first samples two bars (manual 8366-8367)
        if !go && self.cap_n < cap_len {
            return x;
        }
        let pos = (c.beat - self.cap_beat).max(0.0) * 4.0;
        let n_sl = if two { 32 } else { 16 };
        let stp = (pos.floor() as i64).rem_euclid(n_sl) as usize;
        let mut frac = pos.fract();
        let pat = &SLICER[step(p.k[1], 5)][step(p.k[2], 4)];
        // 2 BAR: slices come from both bars; otherwise only the first bar is sliced
        let src = pat[stp % 16] as usize + if two { 16 * (stp / 16) } else { 0 };
        // BUZZ: beat-roll, the slice repeats faster
        if p.k[0] > 0.01 {
            let n = 1.0 + (p.k[0] * 7.0).round() as f64;
            frac = (frac * n).fract() / n;
        }
        let slice_frames = bf / 4.0;
        let sp = (src as f64 + frac) * slice_frames;
        let edge = (frac.min(1.0 - frac) * slice_frames / (0.002 * self.sr as f64)).min(1.0) as f32;
        if (sp as usize) < self.cap_n {
            let s = rd_loop(&self.cap, self.cap_n, sp);
            [s[0] * edge, s[1] * edge]
        } else {
            x
        }
    }

    pub(crate) fn formant(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        // TYP: "German" vowels off, "English" vowels on
        let table = if p.b[0] { &FORMANTS_EN } else { &FORMANTS_DE };
        // TALK: morphs through the vowels, dark at the left, bright at the right
        let pos = p.k[1].clamp(0.0, 1.0) * 4.0;
        let i = (pos.floor() as usize).min(3);
        let t = pos - i as f32;
        // SHARP: narrower, more present formants
        let q = 3.0 + p.k[0] * 17.0;
        let gains = [1.0, 0.6, 0.35];
        let mut out = [0.0f32; 2];
        for f in 0..3 {
            let target = table[i][f] + (table[i + 1][f] - table[i][f]) * t;
            if self.lp[f] < 1.0 {
                self.lp[f] = target;
            }
            self.lp[f] += (target - self.lp[f]) * onepole_a(40.0, sr);
            for ch in 0..2 {
                let (_, bp, _) = self.svf[f * 2 + ch].tick(x[ch], self.lp[f], q, sr);
                out[ch] += bp * gains[f] * (1.0 + p.k[0]);
            }
        }
        out
    }

    pub(crate) fn peak(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        // the D/W knob also raises the peak frequency (manual 8417-8418; one octave, estimated)
        let fc = (40.0 * 2f32.powf(p.k[2] * 8.5) * 2f32.powf(p.dw)).min(18000.0);
        let q = 0.7 + p.k[1] * 14.0;
        let pre = 1.0 + p.k[0] * 7.0;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let (_, bp, _) = self.svf[ch].tick(x[ch], fc, q, sr);
            // peak up to four times louder; KILL inverts it into a notch
            let y = if p.b[0] { x[ch] - bp * 0.98 } else { x[ch] + 3.0 * bp };
            out[ch] = y * pre;
        }
        // brickwall limiter at 0 dB (PUMP drives into it)
        let a = out[0].abs().max(out[1].abs());
        self.lim = if a > self.lim { a } else { self.lim + (a - self.lim) * onepole_a(1.0 / 0.08, sr) };
        let g = if self.lim > 0.98 { 0.98 / self.lim } else { 1.0 };
        [out[0] * g, out[1] * g]
    }

    pub(crate) fn auto_bouncer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bf = c.beat_frames();
        let snip = (bf as usize).min(self.cap.len());
        // captures a snippet of 1 beat
        self.record(x, snip);
        if self.cap_n < snip {
            return x;
        }
        let pi = step(p.k[2], 5) + if p.b[1] { 5 } else { 0 };
        let pat = BOUNCE_PATTERNS[pi];
        let pos16 = ((c.beat - self.cap_beat - 1.0).max(0.0) * 4.0).rem_euclid(16.0);
        // the step and the time inside it (X2: twice the density)
        let parts = if p.b[0] { 2 } else { 1 };
        let mut acc = 0.0;
        let mut idx = 0;
        let mut within = 0.0;
        let mut steps = 0;
        for &l in pat {
            let len = l as f64 / parts as f64;
            for _ in 0..parts {
                if pos16 >= acc && pos16 < acc + len {
                    idx = steps;
                    within = pos16 - acc;
                }
                acc += len;
                steps += 1;
            }
        }
        let progress = idx as f32 / (steps.max(2) - 1) as f32;
        // TRANS: transposition along the pattern; BEND: speed along the pattern
        let trans = (p.k[0] - 0.5) * 2.0 * 12.0 * progress;
        let bend = (p.k[1] - 0.5) * 2.0 * progress;
        let rate = 2f64.powf(trans as f64 / 12.0) * 2f64.powf(-bend as f64);
        let t = within * bf / 4.0;
        let s = rd_loop(&self.cap, snip, t * rate);
        let edge = (t / (0.002 * self.sr as f64)).min(1.0) as f32;
        [s[0] * edge, s[1] * edge]
    }

    pub(crate) fn bouncer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let bf = c.beat_frames();
        let snip = (bf as usize).min(self.cap.len());
        // AUT: sample the input again every 2 beats
        if p.b[0] {
            let b2 = ((c.beat - self.cap_beat) / 2.0).floor() as i64;
            if self.bar_idx != i64::MIN && b2 != self.bar_idx {
                self.cap_n = 0;
            }
            self.bar_idx = b2;
        }
        self.record(x, snip);
        // SPEED: repeat length; X2 doubles the speed
        let mut len = BOUNCER_BEATS[step(p.k[2], 5)] * bf;
        if p.b[1] {
            len *= 0.5;
        }
        let len = len.max(16.0);
        let t = (c.beat - self.cap_beat).max(0.0) * bf;
        let tau = t.rem_euclid(len);
        // TRANS: repetitions pitched up (right) or down (left), three octaves each way: Traktor
        // 4.4.1 turns a 1 kHz tone into 125 Hz fully left and 8 kHz fully right (HV-059 part 3)
        // (HV-059 part 5, from fx-algorithms.md) dead zone of 1 % around the centre, linear down to
        // -36 semitones, quadratic up to +36
        let ratio = if self.use_bnc {
            let t = 2.0 * p.k[0] as f64 - 1.0;
            let sx = (1.0 - t.abs()).min(0.99);
            let w = if t <= 0.0 { sx * 1.0101 - 1.0 } else { 1.0 - sx * 1.0101 };
            let semis = if w <= 0.0 { -36.0 * w.abs() } else { 36.0 * w * w };
            2f64.powf(semis / 12.0).clamp(0.125, 12.0)
        } else {
            2f64.powf((p.k[0] as f64 - 0.5) * 2.0 * BOUNCER_TRANS_OCT)
        };
        let sp = tau * ratio;
        // pitched up, the read wraps round the full snippet
        let s = if (sp as usize) < self.cap_n || self.cap_n >= snip { rd_loop(&self.cap, self.cap_n.max(1), sp) } else { x };
        let edge = (tau.min(len - tau) / (0.002 * self.sr as f64)).clamp(0.0, 1.0) as f32;
        // FILTER: low-pass, open at full right; fully left near 115 Hz (Traktor 4.4.1 keeps a
        // 125 Hz repeat at -3.9 dB there; HV-059 part 3)
        let mut out = [0.0f32; 2];
        if self.use_bnc {
            // FILTER law and 2-pole Chamberlin low-pass (q 0.6) of Traktor's Bouncer: 82 Hz .. 16.7 kHz
            let fc = 8.17742 * 2f32.powf((92.0 * p.k[1] + 40.0) * 0.083_329_2);
            let f = (fc * 2.0 * PI / self.sr).min(1.9);
            // 8 Nov: with TRANS up the repeats are 2.2 dB over Traktor's at the maximum
            let up = 10f32.powf(-4.4 * (p.k[0] - 0.5).max(0.0) / 20.0);
            let q = 0.6;
            let cc = ((f + 2.0) * (2.0 - f) * q) / (2.0 * f * q + 2.0 * (2.0 - f));
            for ch in 0..2 {
                let st = &mut self.bnc[ch];
                let v = s[ch] * edge;
                let xin = 0.25 * (st[0] + v);
                st[0] = v;
                let low_old = st[2];
                st[1] += f * (xin - (cc * st[1] + st[2]));
                st[2] += f * st[1];
                out[ch] = (st[2] + low_old) * BOUNCER_WET * up;
            }
            return out;
        }
        let fc = 20000.0 * 2f32.powf(-(1.0 - p.k[1]) * BOUNCER_FILTER_OCT);
        for ch in 0..2 {
            let (lo, _, _) = self.svf[ch].tick(s[ch] * edge, fc, 0.707, self.sr);
            out[ch] = lo;
        }
        out
    }

    /// Filter:92: the Filter's controls on a 2-pole state-variable filter (the manual calls the
    /// Xone model "more mellow slope and less resonance"; it describes no controls for the plain
    /// Filter:92, so those of the Filter are used; estimated method).
    pub(crate) fn filter92(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let q = 0.6 + p.k[1] * 3.4;
        let mut out = x;
        if p.b[1] {
            let f = p.k[2];
            for ch in 0..2 {
                out[ch] = if f < 0.49 {
                    self.svf[ch].tick(x[ch], 20000.0 * 2f32.powf(-(0.5 - f) * 2.0 * 9.0), q, sr).0
                } else if f > 0.51 {
                    self.svf[2 + ch].tick(x[ch], 20.0 * 2f32.powf((f - 0.5) * 2.0 * 9.0), q, sr).2
                } else {
                    x[ch]
                };
            }
            return out;
        }
        let hp = 20.0 * 2f32.powf(p.k[0] * 9.0);
        let lp = 20000.0 * 2f32.powf(-(1.0 - p.k[2]) * 9.0);
        for ch in 0..2 {
            let h = if p.k[0] > 0.005 { self.svf[2 + ch].tick(x[ch], hp, q, sr).2 } else { x[ch] };
            let band = if p.k[2] < 0.995 { self.svf[ch].tick(h, lp, q, sr).0 } else { h };
            out[ch] = if p.b[0] { x[ch] - band } else { band };
        }
        out
    }

    pub(crate) fn filter(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let res = p.k[1] * FILTER_LP_RES;
        let mut out = x;
        if p.b[1] {
            // DJM: one bipolar knob (LP/HP), the centre passes everything
            let f = p.k[2];
            for ch in 0..2 {
                out[ch] = if f < 0.49 {
                    self.lad[ch].tick(x[ch], 20000.0 * 2f32.powf(-(0.5 - f) * 2.0 * 9.0), res, sr, false)
                } else if f > 0.51 {
                    self.filter_hp(ch, x[ch], 20.0 * 2f32.powf((f - 0.5) * 2.0 * 9.0), p.k[1])
                } else {
                    x[ch]
                };
            }
            return out;
        }
        // HP: bypass at full left; LP: bypass at full right
        let (hp, lp) = filter_cutoffs(p.k[0], p.k[2]);
        let top = filter_top_gain(p.k[0]);
        for ch in 0..2 {
            // subsonic high-pass: Traktor 4.4.1 with LP fully left keeps -41 dB at 31 Hz but only
            // -57 dB of the noise's power, so the rumble below 20 Hz is cut as well (HV-059)
            let xs = self.svf[ch].tick(x[ch], FILTER_SUB_HZ, 0.707, sr).2;
            let h = if p.k[0] > 0.005 { self.filter_hp(ch, xs, hp, p.k[1]) * top } else { xs };
            let band = if p.k[2] < 0.995 { self.lad[ch].tick(h, lp, res, sr, false) } else { h };
            // BRJ: band reject, the band between the cutoffs is removed
            out[ch] = if p.b[0] { x[ch] - band } else { band };
        }
        out
    }

    /// The Filter's high-pass: two state-variable high-passes (24 dB/oct), the second with the
    /// resonance. Replaces a high-pass ladder that went unstable with resonance (HV-059: its
    /// output was silence with a whistle near Nyquist).
    #[inline]
    pub(crate) fn filter_hp(&mut self, ch: usize, x: f32, fc: f32, res: f32) -> f32 {
        let sr = self.sr;
        let (_, _, h1) = self.svf[4 + ch].tick(x, fc, 0.54, sr);
        let (_, _, h2) = self.svf[6 + ch].tick(h1, fc, 1.31 + res.clamp(0.0, 1.0) * FILTER_HP_RES, sr);
        h2
    }

    pub(crate) fn filter_lfo(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let free = p.b[1].then(|| free_period(p.k[2]));
        let beats = LFO_RATES[step(p.k[2], 11)] * BAR;
        let ph = self.lfo(c, beats, free);
        let v = lfo_shape(ph, p.k[0], p.b[0]);
        // D/RNG: how far the LFO sweeps down from the top
        let range = p.dw.clamp(0.0, 1.0);
        let fc = if self.kind == FilterLfo {
            FILTER_LFO_TOP * 2f32.powf(-(1.0 - v) * range * FILTER_LFO_OCT)
        } else {
            18000.0 * 2f32.powf(-(1.0 - v) * range * 9.5)
        };
        // Filter LFO, fitted to Traktor 4.4.1 (HV-059 part 3): a 2-pole low-pass (12 dB/oct with
        // RES at 0), sweeping down 6.5 octaves from 12 kHz at full D/RNG; RES raises Q and, as on
        // a ladder, lowers the pass band (-4 dB at 50 %, -5 dB at 100 %)
        let q = knots(p.k[1], &[0.0, 0.5, 1.0], &FILTER_LFO_Q);
        let g = 10f32.powf(knots(p.k[1], &[0.0, 0.5, 1.0], &FILTER_LFO_GAIN_DB) / 20.0);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            out[ch] = if self.kind == FilterLfo {
                self.svf[ch].tick(x[ch], fc, q, sr).0 * g
            } else {
                // Filter:92: two poles, more mellow, less resonance (manual 7065-7066)
                self.svf[ch].tick(x[ch], fc, 0.7 + p.k[1] * 5.0, sr).0
            };
        }
        out
    }

    pub(crate) fn filter_pulse(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        // SOFTEN: smoother (slower) cutoff envelope to the right
        let soft = p.k[0];
        let (att, rel) = (0.001 + soft * 0.05, 0.03 * 30f32.powf(soft));
        // P.MD: peak mode; P.SN raises its threshold from 50 % to 80 %
        let m = if p.b[1] {
            self.pulse.tick(x, if p.b[0] { 0.8 } else { 0.5 }, att, rel, sr)
        } else {
            let a = x[0].abs().max(x[1].abs());
            let k = if a > self.lp[6] { onepole_a(1.0 / att, sr) } else { onepole_a(1.0 / rel, sr) };
            self.lp[6] += (a - self.lp[6]) * k;
            self.lp[7] = self.lp[6].max(self.lp[7] * (1.0 - 1.0 / (2.0 * sr)));
            (self.lp[6] / self.lp[7].max(1e-4)).min(1.0)
        };
        // AMT: centre neutral; right modulates upwards, left downwards
        let amt = (p.k[2] - 0.5) * 2.0;
        let fc = if amt >= 0.0 { 20000.0 * 2f32.powf(-amt * 7.0) * 2f32.powf(m * amt * 7.0) } else { 20000.0 * 2f32.powf(-m * -amt * 8.0) }
            .clamp(30.0, 20000.0);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            out[ch] = if self.kind == FilterPulse {
                self.lad[ch].tick(x[ch], fc, p.k[1] * 3.7, sr, false)
            } else {
                self.svf[ch].tick(x[ch], fc, 0.7 + p.k[1] * 5.0, sr).0
            };
        }
        out
    }

    // ---- Mod-Pack Effects (WormHole .. DarkMatter) ---------------------------------------------

    pub(crate) fn wormhole(&mut self, x: [f32; 2], p: &Params, _c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let warp = p.k[0];
        let pitch_shift = (p.k[1] - 0.5) * 2.0; // -1..+1
        let decay = 0.25 + p.k[2] * 0.70;
        let frz = p.b[0];
        let rev = p.b[1];
        self.osc = (self.osc + (0.4 + warp as f64 * 4.5) / sr as f64).fract();
        let lfo = (2.0 * std::f64::consts::PI * self.osc).sin() as f32;
        let base_delay = (0.04 + warp * 0.32) * sr;
        let mod_depth = (0.004 + pitch_shift.abs() * 0.025) * sr;
        let d_l = (base_delay + lfo * mod_depth * (1.0 + pitch_shift)).clamp(2.0, (self.ring.len() - 4) as f32);
        let d_r = (base_delay * 1.18 - lfo * mod_depth * (1.0 - pitch_shift)).clamp(2.0, (self.ring.len() - 4) as f32);
        let mut tap_l = self.ring.read_ch(0, d_l);
        let mut tap_r = self.ring.read_ch(1, d_r);
        if rev {
            let rev_d = ((self.osc as f32) * 0.18 * sr + 8.0).clamp(2.0, (self.ring.len() - 4) as f32);
            tap_l = 0.5 * tap_l + 0.5 * self.ring.read_ch(1, rev_d);
            tap_r = 0.5 * tap_r + 0.5 * self.ring.read_ch(0, rev_d * 0.85);
        }
        let ap_fc = (400.0 + warp * 2400.0 + lfo * 180.0).clamp(120.0, 8000.0);
        let disp_l = self.allpass_chain(0, tap_l, ap_fc, 4, 0.35);
        let disp_r = self.allpass_chain(1, tap_r, ap_fc * 1.12, 4, 0.35);
        let damp_fc = (6500.0 - warp * 3200.0).clamp(800.0, 12000.0);
        let f_l = self.svf[0].tick(disp_l, damp_fc, 0.8 + warp * 1.2, sr).0;
        let f_r = self.svf[1].tick(disp_r, damp_fc, 0.8 + warp * 1.2, sr).0;
        let fb = if frz { 0.992 } else { decay };
        let inp_l = if frz { 0.0 } else { x[0] };
        let inp_r = if frz { 0.0 } else { x[1] };
        let w = [
            (inp_l + f_r * fb).clamp(-2.0, 2.0),
            (inp_r + f_l * fb).clamp(-2.0, 2.0),
        ];
        self.ring.push(w);
        [f_l * 0.85 + x[0] * 0.15, f_r * 0.85 + x[1] * 0.15]
    }

    pub(crate) fn laser_slicer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let bf = c.beat_frames();
        let cap_len = (bf as usize).clamp(64, self.cap.len());
        self.record(x, cap_len);
        let rate_steps = [1.0, 0.5, 0.25, 0.1875, 0.125, 0.0625, 0.03125];
        let div = if p.b[0] { 3.0 / 16.0 } else { rate_steps[step(p.k[2], 7)] };
        let ph = (c.beat / (div * BAR)).rem_euclid(1.0) as f32;
        let slice_duty = (0.15 + p.k[0] * 0.75).clamp(0.1, 0.95);
        let gate = if ph < slice_duty { 1.0 } else { 0.08 };
        let src = if self.cap_n >= 32 {
            let pos = ph as f64 * (self.cap_n as f64 * 0.5).max(16.0);
            rd_loop(&self.cap, self.cap_n, pos)
        } else {
            x
        };
        let zap = p.k[1];
        let sweep = (1.0 - ph).powi(2);
        let fc = (180.0 + zap * 5200.0 * sweep).clamp(80.0, 14000.0);
        let q = if p.b[1] { 3.5 + zap * 6.0 } else { 1.2 + zap * 2.5 };
        self.gate_g += (gate - self.gate_g) * onepole_a(800.0, sr);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let (_, bp, hp) = self.svf[ch].tick(src[ch], fc, q, sr);
            let zap_sig = bp * (0.6 + zap) + hp * 0.35;
            out[ch] = ((src[ch] * (1.0 - zap * 0.45) + zap_sig * (0.4 + zap * 0.6)) * self.gate_g).clamp(-2.0, 2.0);
        }
        out
    }

    pub(crate) fn granu_phase(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        self.ring.push(x);
        let cap_len = ((0.5 * sr) as usize).clamp(64, self.cap.len());
        if !p.b[0] {
            self.record(x, cap_len);
        }
        let grain_sz = (0.012 + p.k[0] * 0.09) * sr;
        let maxb = (self.ring.len() - 4) as f64;
        self.t += 1.0;
        let now = self.t;
        let grained = if p.b[0] && self.cap_n >= 32 {
            let avail = self.cap_n;
            self.head = (self.head + 0.5).rem_euclid(avail as f64);
            let head = self.head;
            self.grains(grain_sz, |_| head, |s, pos| rd_loop(&s.cap, avail, pos), 1.0)
        } else {
            let back = (grain_sz as f64 * 1.1 + 4.0).min(maxb);
            self.grains(grain_sz, |_| now - back, move |s, pos| s.ring.read((now - pos).clamp(1.0, maxb) as f32), (1.0 + (p.k[0] - 0.5) * 0.25) as f64)
        };
        let rate_hz = 0.2 + p.k[1] * 6.0;
        self.osc = (self.osc + rate_hz as f64 / sr as f64).fract();
        let spread = p.k[2];
        let stages = if p.b[1] { 8 } else { 4 };
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let ph = (self.osc + ch as f64 * 0.5 * spread as f64).fract();
            let lfo = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * ph).sin() as f32;
            let fc = 240.0 + lfo * (2600.0 + spread * 2200.0);
            let a = self.allpass_chain(ch, grained[ch], fc, stages, 0.35 + p.k[1] * 0.35);
            out[ch] = (grained[ch] * 0.55 + a * 0.45).clamp(-2.0, 2.0);
        }
        out
    }

    pub(crate) fn bass_o_matic(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let sub_amt = p.k[0];
        let drive = 1.0 + p.k[1] * 6.0;
        let xover = 55.0 + p.k[2] * 220.0;
        let mono_sub = p.b[0];
        let sub_oct = p.b[1];
        let mut out = [0.0f32; 2];
        let mut lo_pair = [0.0f32; 2];
        let mut hi_pair = [0.0f32; 2];
        for ch in 0..2 {
            let (lo, _, hp) = self.svf[ch].tick(x[ch], xover, 0.707, sr);
            lo_pair[ch] = lo;
            hi_pair[ch] = hp;
            // zero-crossing octave divider on the low band
            if (lo >= 0.0) != (self.last[ch] >= 0.0) && lo.abs() > 1e-4 {
                self.hold_ph[ch] = if self.hold_ph[ch] > 0.0 { -1.0 } else { 1.0 };
            }
            self.last[ch] = lo;
            let env = lp1(&mut self.lp[ch], lo.abs(), onepole_a(25.0, sr));
            let sub_raw = lp1(&mut self.lp[2 + ch], self.hold_ph[ch] * env * 1.4, onepole_a(xover * 0.85, sr));
            let sub_driven = ((lo + sub_raw * (0.4 + sub_amt * (if sub_oct { 1.4 } else { 0.8 }))) * drive).tanh() / drive.sqrt();
            out[ch] = sub_driven;
        }
        if mono_sub {
            let m = 0.5 * (out[0] + out[1]);
            out = [m, m];
        }
        [
            (out[0] * (0.8 + sub_amt * 0.7) + hi_pair[0] * 0.75).clamp(-2.0, 2.0),
            (out[1] * (0.8 + sub_amt * 0.7) + hi_pair[1] * 0.75).clamp(-2.0, 2.0),
        ]
    }

    pub(crate) fn polar_wind(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let chill = p.k[0];
        let sweep = p.k[1];
        let wind = p.k[2];
        let frz = p.b[0];
        let wide = p.b[1];
        self.osc = (self.osc + (0.15 + sweep as f64 * 1.6) / sr as f64).fract();
        let lfo = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * self.osc).sin() as f32;
        let d0 = (0.045 * sr + lfo * 0.015 * sr).clamp(2.0, (self.ring.len() - 4) as f32);
        let d1 = (0.067 * sr + (1.0 - lfo) * 0.02 * sr).clamp(2.0, (self.ring.len() - 4) as f32);
        let t0 = self.ring.read_ch(0, d0);
        let t1 = self.ring.read_ch(1, d1);
        let noise_raw = rand(&mut self.rng) * 0.04 * wind;
        let bp_fc = (450.0 + sweep * 3800.0 + lfo * 1400.0).clamp(150.0, 11000.0);
        let mut out = [0.0f32; 2];
        let mut fb_w = [0.0f32; 2];
        let taps = [t0, t1];
        for ch in 0..2 {
            let shimmer = self.svf[ch].tick(taps[ch], 1600.0 + chill * 2600.0, 1.4, sr).2;
            let wind_bp = self.svf[2 + ch].tick(noise_raw + taps[1 - ch] * 0.5, bp_fc, 2.5 + chill * 3.5, sr).1;
            let fb = if frz { 0.96 } else { 0.45 + wind * 0.42 };
            let inp = if frz { 0.0 } else { x[ch] };
            fb_w[ch] = (inp * 0.65 + (shimmer * 0.55 + wind_bp * 0.6) * fb).clamp(-2.0, 2.0);
            let width = if wide && ch == 1 { -1.0 } else { 1.0 };
            out[ch] = (x[ch] * (1.0 - wind * 0.5) + (shimmer * (0.4 + chill * 0.6) + wind_bp * width * (0.5 + wind * 0.6))).clamp(-2.0, 2.0);
        }
        self.ring.push(fb_w);
        out
    }

    pub(crate) fn event_horizon(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let pull = p.k[0];
        let warp = p.k[1];
        let horizon = p.k[2];
        let frz = p.b[0];
        let inf = p.b[1];
        let beat_f = c.beat_frames() as f32;
        self.osc = (self.osc + (0.25 + warp as f64 * 3.5) / sr as f64).fract();
        let sweep = (1.0 - self.osc as f32).max(0.05);
        let d_base = (beat_f * (0.125 + horizon * 0.625) * (0.35 + 0.65 * sweep)).clamp(4.0, (self.ring.len() - 4) as f32);
        let r_l = self.taps[0].read(&self.ring, 0, d_base, 1.0 / (0.02 * sr));
        let r_r = self.taps[1].read(&self.ring, 1, (d_base * (1.0 + pull * 0.25)).min((self.ring.len() - 4) as f32), 1.0 / (0.02 * sr));
        let dark_fc = (4200.0 * (1.0 - pull * 0.72) + 220.0).clamp(180.0, 8000.0);
        let f_l = self.svf[0].tick(r_l, dark_fc, 1.0 + pull * 2.5, sr).0;
        let f_r = self.svf[1].tick(r_r, dark_fc, 1.0 + pull * 2.5, sr).0;
        let fb = if frz || inf { 0.94 } else { 0.35 + horizon * 0.55 };
        let inp_l = if frz { 0.0 } else { x[0] };
        let inp_r = if frz { 0.0 } else { x[1] };
        self.ring.push([
            (inp_l + f_r * fb).tanh().clamp(-2.0, 2.0),
            (inp_r + f_l * fb).tanh().clamp(-2.0, 2.0),
        ]);
        [
            (f_l * (0.65 + horizon * 0.35) + x[0] * 0.25).clamp(-2.0, 2.0),
            (f_r * (0.65 + horizon * 0.35) + x[1] * 0.25).clamp(-2.0, 2.0),
        ]
    }

    pub(crate) fn zzzurp(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let zip = p.k[0];
        let res = p.k[1];
        let slurp = p.k[2];
        let up = p.b[0];
        let fuz = p.b[1];
        let peak = x[0].abs().max(x[1].abs());
        let env = lp1(&mut self.lp[0], peak, onepole_a(18.0 + slurp * 60.0, sr));
        self.osc = (self.osc + (1.2 + zip as f64 * 14.0) / sr as f64).fract();
        let lfo = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * self.osc).sin() as f32;
        let mod_val = if up { (env * 2.5 + lfo * 0.6).min(1.0) } else { (1.0 - env * 1.8).clamp(0.0, 1.0) * 0.6 + lfo * 0.4 };
        let fc = (120.0 + mod_val * (1800.0 + zip * 6500.0)).clamp(90.0, 14000.0);
        let q = 1.2 + res * 9.0;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let (lp, bp, _) = self.svf[ch].tick(x[ch], fc, q, sr);
            let chirped = lp * 0.45 + bp * (0.65 + slurp * 0.5);
            let folded = if fuz { (chirped * 3.5).sin() * 0.65 } else { (chirped * (1.2 + slurp * 2.5)).tanh() };
            out[ch] = folded.clamp(-2.0, 2.0);
        }
        out
    }

    pub(crate) fn flight_test(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = self.sr;
        let alt = p.k[0];
        let jet = p.k[1];
        let speed = p.k[2];
        let up = p.b[0];
        let sprd = p.b[1];
        let rate_hz = 0.08 + speed * 3.2;
        self.osc = (self.osc + rate_hz as f64 / sr as f64).fract();
        let tri = {
            let ph = self.osc as f32;
            let raw = if ph < 0.5 { ph * 2.0 } else { (1.0 - ph) * 2.0 };
            if up { raw } else { 1.0 - raw }
        };
        let _ = c;
        let min_d = (0.0004 + alt * 0.0025) * sr;
        let span = (0.006 + jet * 0.012) * sr;
        let d_l = (min_d + tri * span).clamp(1.0, (self.ring.len() - 4) as f32);
        let d_r = (min_d + (if sprd { 1.0 - tri } else { tri }) * span).clamp(1.0, (self.ring.len() - 4) as f32);
        let r_l = self.ring.read_ch(0, d_l);
        let r_r = self.ring.read_ch(1, d_r);
        let fb = (0.25 + jet * 0.60) * if up { 1.0 } else { -1.0 };
        self.ring.push([
            (x[0] + r_l * fb).clamp(-2.0, 2.0),
            (x[1] + r_r * fb).clamp(-2.0, 2.0),
        ]);
        let pan_l = if sprd { 0.65 + 0.35 * tri } else { 1.0 };
        let pan_r = if sprd { 1.0 - 0.35 * tri } else { 1.0 };
        [
            ((x[0] * 0.6 + r_l * 0.7) * pan_l).clamp(-2.0, 2.0),
            ((x[1] * 0.6 + r_r * 0.7) * pan_r).clamp(-2.0, 2.0),
        ]
    }

    pub(crate) fn strrretch(&mut self, x: [f32; 2], p: &Params, fast: bool) -> [f32; 2] {
        let sr = self.sr;
        let stretch = p.k[0];
        let grain_sz = (0.018 + p.k[1] * 0.14) * sr;
        let tone = p.k[2];
        let frz = p.b[0];
        let oct = p.b[1];
        let cap_len = ((2.0 * sr) as usize).clamp(64, self.cap.len());
        if !frz {
            self.record(x, cap_len);
        }
        if self.cap_n < 32 {
            return x;
        }
        let avail = self.cap_n;
        let scrub = if frz {
            0.0
        } else if fast {
            1.5 + stretch * 2.5
        } else {
            0.5 - stretch * 0.375
        };
        let pitch_ratio = if oct {
            if fast { 2.0 } else { 0.5 }
        } else if fast {
            1.0 + stretch * 0.25
        } else {
            1.0 - stretch * 0.25
        };
        self.head = (self.head + scrub as f64).rem_euclid(avail as f64);
        let head = self.head;
        let g = self.grains(grain_sz, |_| head, |s, pos| rd_loop(&s.cap, avail, pos), pitch_ratio as f64);
        let fc = (500.0 + tone * 10500.0).clamp(200.0, 16000.0);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let (lp, _, hp) = self.svf[ch].tick(g[ch], fc, 0.707, sr);
            out[ch] = if fast { lp * 0.7 + hp * (0.2 + tone * 0.5) } else { lp };
        }
        out
    }

    pub(crate) fn dark_matter(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let sr = self.sr;
        let mass = p.k[0];
        let crush = p.k[1];
        let void = p.k[2];
        let sub_on = p.b[0];
        let gate_on = p.b[1];
        // downsample + bit-shape + sub-weighted dark ladder filter
        let ds = 1.0 + crush * 14.0;
        self.hold_ph[0] += 1.0;
        if self.hold_ph[0] >= ds {
            self.hold_ph[0] = 0.0;
            let q = 2f32.powf(12.0 - crush * 9.5);
            self.hold[0] = (x[0] * q).round() / q;
            self.hold[1] = (x[1] * q).round() / q;
        }
        let drive = 1.0 + mass * 7.0;
        let lp_fc = (4200.0 * (1.0 - void * 0.82) + 180.0).clamp(140.0, 9000.0);
        let tail_d = (0.08 * sr + void * 0.25 * sr).clamp(4.0, (self.ring.len() - 4) as f32);
        let tail = self.ring.read(tail_d);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let sat = (self.hold[ch] * drive).tanh() / drive.sqrt();
            let sub = if sub_on { lp1(&mut self.lp[ch], sat * sat.signum(), onepole_a(110.0, sr)) * 0.6 } else { 0.0 };
            let filt = self.lad[ch].tick(sat + sub + tail[ch] * (0.25 + void * 0.45), lp_fc, 0.4 + mass * 2.2, sr, false);
            out[ch] = filt;
        }
        self.ring.push(out);
        if gate_on {
            let lvl = x[0].abs().max(x[1].abs());
            let target = if lvl > 0.05 { 1.0 } else { 0.15 };
            self.gate_g += (target - self.gate_g) * onepole_a(120.0, sr);
            [out[0] * self.gate_g, out[1] * self.gate_g]
        } else {
            out
        }
    }
}

