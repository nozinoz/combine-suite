use super::*;
use FxKind::*;

// ---- FX units -----------------------------------------------------------------------------------

/// FX Unit mode (manual 812-814, 2794-2806): Single shows one dot, Group three. The Pattern
/// Player (rc.41, pattern.rs) is chosen in Preferences > Effects > FX Panel Mode (manual 2808-2812).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxMode {
    Single,
    Group,
    PatternPlayer,
}
impl FxMode {
    pub fn name(self) -> &'static str {
        match self {
            FxMode::Single => "Single",
            FxMode::Group => "Group",
            FxMode::PatternPlayer => "Pattern Player",
        }
    }
}

/// Preferences > Effects > FX Unit Routing (manual 7243-7258).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxRouting {
    /// Right before the channel filter (default).
    Insert,
    /// After the channel's volume fader: still heard with the fader down.
    PostFader,
    /// External mixer only; shown disabled in Preferences (never chosen here).
    #[allow(dead_code)]
    Send,
}
impl FxRouting {
    pub fn name(self) -> &'static str {
        match self {
            FxRouting::Insert => "Insert",
            FxRouting::PostFader => "Post Fader",
            FxRouting::Send => "Send",
        }
    }
}

/// Saved knob settings of an effect (Save Snapshot; recalled when the effect is picked again).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Snapshot {
    pub k: [f32; 3],
    pub b: [bool; 3],
    pub amount: f32,
}
impl Snapshot {
    pub fn factory(kind: FxKind) -> Self {
        let i = kind.info();
        // The Filters' group knob is the DJ-mode LP/HP knob, whose centre passes the whole band
        // (manual 7996-8008); the LP default of 1.0 would start a group chain on a heavy high-pass.
        let amount = if matches!(kind, Filter | Filter92) { 0.5 } else { i.defaults[i.group_knob] };
        Snapshot { k: i.defaults, b: [false; 3], amount }
    }
}

pub struct FxUnit {
    pub mode: FxMode,
    pub routing: FxRouting,
    /// FX On.
    pub on: bool,
    /// D/W (D/RNG for the LFO filters); in Group mode the D/W of the whole chain.
    pub dw: f32,
    /// HV-092: the Group-mode dry/wet law (the engine sets it from its picks each block).
    pub dw_pick: crate::dsp_pick::Pick,
    /// Selected effects; Single mode uses the first.
    pub kinds: [FxKind; 3],
    /// Single mode: the three parameter knobs and three buttons.
    pub k: [f32; 3],
    pub b: [bool; 3],
    /// Group mode: Effect On buttons and Effect Amount knobs.
    pub slot_on: [bool; 3],
    pub amount: [f32; 3],
    /// Defaults of the other parameters of each Group slot (factory or snapshot).
    pub(crate) gdef: [Snapshot; 3],
    /// Counts LFO RESET presses, so the audio thread's copy of the unit can follow (rt.rs).
    pub(crate) lfo_resets: u32,
    /// Pattern Player mode: its controls (copied to the audio thread like the others) and, on the
    /// audio thread, its running state and the channel it plays on (the first one assigned).
    pub pp: PpCtl,
    pub(crate) pp_rt: PpRt,    pub(crate) pp_owner: Option<usize>,    pub(crate) procs: [[Option<Box<FxProc>>; 3]; NCH],    pub(crate) prev_active: [[bool; 3]; NCH],    /// Group mode: the unit D/W as ramped (64 samples) per channel
    pub(crate) gw: [f32; NCH],    /// 32-sample crossfade (fx-algorithms.md H2) between the dry input and the chain on on/off, mode
    /// change and effect swap: amount of chain per channel and the mode it last ran in
    pub(crate) xa: [f32; NCH],    pub(crate) xmode: [FxMode; NCH],    pub(crate) sr: f32,}

impl FxUnit {
    pub(crate) fn new(kinds: [FxKind; 3], sr: f32) -> Self {
        let s0 = Snapshot::factory(kinds[0]);
        FxUnit {
            // Preferences > Effects > FX Panel Mode defaults to Group (Traktor: FX1 Pattern Player,
            // FX2-4 Group; Harvesta keeps Group on all four so existing set-ups and the X1 stay
            // as they were: the Pattern Player is picked in the Preferences)
            mode: FxMode::Group,
            routing: FxRouting::Insert,
            on: false,
            dw: 0.5,
            dw_pick: crate::dsp_pick::DEFAULT_PICKS.dry_wet,
            kinds,
            k: s0.k,
            b: s0.b,
            slot_on: [true, false, false],
            amount: [0, 1, 2].map(|s| Snapshot::factory(kinds[s]).amount),
            gdef: kinds.map(Snapshot::factory),
            lfo_resets: 0,
            pp: PpCtl::default(),
            pp_rt: PpRt::new(),
            pp_owner: None,
            procs: Default::default(),
            prev_active: [[false; 3]; NCH],
            gw: [0.5; NCH],
            xa: [0.0; NCH],
            xmode: [FxMode::Group; NCH],
            sr,
        }
    }
    /// Slots that run in the current mode.
    pub(crate) fn slot_active(&self, s: usize) -> bool {
        match self.mode {
            FxMode::Single => s == 0,
            FxMode::Group => self.slot_on[s],
            FxMode::PatternPlayer => false,
        }
    }
    /// Make sure every assigned channel has a running instance of each active effect (for an
    /// engine used on one thread; the app's audio engine gets them from rt::Link).
    #[cfg(test)]
    pub(crate) fn prepare(&mut self, assigned: [bool; NCH]) {
        for d in 0..NCH {
            if !assigned[d] {
                continue;
            }
            for s in 0..3 {
                let want = self.kinds[s];
                let ok = matches!(&self.procs[d][s], Some(p) if p.kind() == want);
                if !ok && self.mode != FxMode::PatternPlayer && (s == 0 || self.mode == FxMode::Group) {
                    self.procs[d][s] = Some(Box::new(FxProc::new(want, self.sr)));
                    self.prev_active[d][s] = false;
                }
            }
        }
    }
    pub(crate) fn rebuild(&mut self, sr: f32) {
        self.sr = sr;
        self.pp_rt = PpRt::new();
        for d in 0..NCH {
            for s in 0..3 {
                if self.procs[d][s].is_some() {
                    self.procs[d][s] = Some(Box::new(FxProc::new(self.kinds[s], sr)));
                }
            }
        }
    }
    /// The effect of the instance running for channel `d`, slot `s`, if there is one.
    pub fn proc_kind(&self, d: usize, s: usize) -> Option<FxKind> {
        self.procs[d][s].as_ref().map(|p| p.kind())
    }
    /// Put an effect instance made off the audio thread in place for channel `d`, slot `s`;
    /// returns the one it replaces (to be dropped off the audio thread too).
    pub fn install(&mut self, d: usize, s: usize, p: Box<FxProc>) -> Option<Box<FxProc>> {
        self.prev_active[d][s] = false;
        self.xa[d] = 0.0;
        self.procs[d][s].replace(p)
    }
    /// LFO RESET: every LFO of this unit restarts at its highest point.
    pub fn lfo_reset(&mut self) {
        self.lfo_resets = self.lfo_resets.wrapping_add(1);
        for d in 0..NCH {
            for p in self.procs[d].iter_mut().flatten() {
                p.lfo_reset();
            }
        }
    }
    /// Once per audio block: effects that were just switched on (or newly assigned) start fresh.
    pub fn begin_block(&mut self, assigned: [bool; NCH]) {
        // the Pattern Player plays its sample once, on the first channel it is assigned to
        self.pp_owner = if self.mode == FxMode::PatternPlayer { assigned.iter().position(|&a| a) } else { None };
        for d in 0..NCH {
            for s in 0..3 {
                let act = self.on && assigned[d] && self.slot_active(s);
                if act && !self.prev_active[d][s] {
                    if let Some(p) = self.procs[d][s].as_mut() {
                        p.start();
                    }
                }
                self.prev_active[d][s] = act;
            }
        }
    }
    /// Run channel `d`'s signal through this unit.
    #[inline]
    pub fn process(&mut self, d: usize, x: [f32; 2], c: &Clock) -> [f32; 2] {
        if self.mode == FxMode::PatternPlayer {
            return self.process_pattern(d, x, c);
        }
        if self.xmode[d] != self.mode {
            // mode change: the new chain fades in from the dry input
            self.xmode[d] = self.mode;
            self.xa[d] = 0.0;
        }
        let target = if self.on { 1.0 } else { 0.0 };
        let a = &mut self.xa[d];
        *a += (target - *a).clamp(-1.0 / 32.0, 1.0 / 32.0);
        let a = *a;
        if a >= 1.0 {
            return self.run(d, x, c);
        }
        if a > 0.0 {
            let y = self.run(d, x, c);
            return [x[0] + (y[0] - x[0]) * a, x[1] + (y[1] - x[1]) * a];
        }
        if !self.on {
            // Turntable FX in Single mode: switching it off releases the brake, and the record is
            // heard spinning back up before the bypass (Traktor 4.4.1, HV-059 part 4)
            if self.mode == FxMode::Single && self.kinds[0] == TurntableFx {
                if let Some(p) = self.procs[d][0].as_mut() {
                    if p.lag > 0.0 || p.rate < 1.0 {
                        let wet = p.tick(x, &Params { k: self.k, b: [false; 3], dw: self.dw }, c);
                        let (dg, wg) = fx_dry_wet_mix(self.dw);
                        return [x[0] * dg + wet[0] * wg, x[1] * dg + wet[1] * wg];
                    }
                }
            }
            return x;
        }
        self.run(d, x, c)
    }
    /// The chain of the current mode on channel `d` (unit on, or fading out).
    #[inline]
    pub(crate) fn run(&mut self, d: usize, x: [f32; 2], c: &Clock) -> [f32; 2] {
        match self.mode {
            FxMode::Single => {
                let kind = self.kinds[0];
                if kind == NoEffect {
                    return x;
                }
                let mut b = self.b;
                if kind == TurntableFx && !b[1] && !b[2] {
                    // Traktor 4.4.1's Single panel has no BRK button (RST, RCK, REW): the record
                    // brakes when the effect is switched on and spins up when it is switched off,
                    // as the captures show (HV-059 part 4). RCK and REW still take over while held.
                    b[0] = true;
                }
                let par = Params { k: self.k, b, dw: self.dw };
                let Some(p) = self.procs[d][0].as_mut() else { return x };
                let wet = p.tick(x, &par, c);
                if kind.info().dw == "D/RNG" {
                    // D/RNG: bypassed at full left; otherwise the filter is fully in
                    if self.dw <= 0.005 { x } else { wet }
                } else {
                    // D/W law measured on Traktor 4.4.1's Single mode (HV-059): delays and reverbs
                    // keep the dry at full level up to the centre; the other effects crossfade
                    let (dg, wg) = if kind.additive() { fx_dry_wet(self.dw) } else { fx_dry_wet_mix(self.dw) };
                    [x[0] * dg + wet[0] * wg, x[1] * dg + wet[1] * wg]
                }
            }
            FxMode::Group => {
                // effects are chained 1 > 2 > 3; the D/W mixes the whole chain
                let mut y = x;
                for s in 0..3 {
                    if !self.slot_on[s] {
                        continue;
                    }
                    let kind = self.kinds[s];
                    if kind == NoEffect {
                        continue;
                    }
                    let g = self.gdef[s];
                    let (k, b, dw) = group_params(kind, self.amount[s], g.k, g.b);
                    let Some(p) = self.procs[d][s].as_mut() else { continue };
                    let w = p.tick(y, &Params { k, b, dw }, c);
                    y = if kind.additive() { [y[0] + w[0], y[1] + w[1]] } else { w };
                }
                // Traktor 4.4.1's FX unit host (fx-algorithms.md H3): the unit mixes the chain with the
                // dry tapped before slot 1 linearly, dry = 1 - w, wet = w, w ramped over 64 samples
                let g = &mut self.gw[d];
                *g += (self.dw - *g).clamp(-1.0 / 64.0, 1.0 / 64.0);
                let w = *g;
                let (dg, wg) = match self.dw_pick {
                    crate::dsp_pick::Pick::Clean => crate::dsp_pick::clean_dry_wet(w),
                };
                [x[0] * dg + y[0] * wg, x[1] * dg + y[1] * wg]
            }
            FxMode::PatternPlayer => x,
        }
    }
    /// Pattern Player mode: channel `d`'s signal, lowered by the ducking, with the sample added
    /// once (on the first assigned channel, which also runs the step sequencer: one step a frame).
    /// FX On plays no part; Play / Stop starts and stops it.
    #[inline]
    pub(crate) fn process_pattern(&mut self, d: usize, x: [f32; 2], c: &Clock) -> [f32; 2] {
        let own = self.pp_owner == Some(d);
        if own {
            self.pp_rt.frame(&self.pp, c);
        }
        let g = self.pp_rt.gain;
        let s = if own { self.pp_rt.out } else { 0.0 };
        [x[0] * g + s, x[1] * g + s]
    }
    /// Hits the Pattern Player has played (tests).
    #[cfg(test)]
    pub fn pp_hits(&self) -> u32 {
        self.pp_rt.hits
    }
    /// The Pattern Player's hits so far and the clock beat of the last one (the audio thread's
    /// status, for the test runs' script log).
    pub fn pp_status(&self) -> (u32, f64) {
        (self.pp_rt.hits, self.pp_rt.last_hit_beat)
    }
}

// ---- Mixer FX -----------------------------------------------------------------------------------

/// Mixer FX of a channel (manual 2166-2234, Preferences > Mixer 7070-7073). Four-letter codes and
/// ids from the original's table (sub_140599660); Shepard is only in the manual's Preferences list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MixerFxKind {
    Filter,
    Reverb,
    DualDelay,
    Noise,
    TimeGater,
    Flanger,
    Shepard,
    BarberPole,
    DottedDelay,
    ModernKrush,
}
/// The choices for Mixer FX Slot 1-4.
pub const MIXER_FX_CHOICES: [MixerFxKind; 9] = [
    MixerFxKind::Reverb,
    MixerFxKind::DualDelay,
    MixerFxKind::Noise,
    MixerFxKind::TimeGater,
    MixerFxKind::Flanger,
    MixerFxKind::Shepard,
    MixerFxKind::BarberPole,
    MixerFxKind::DottedDelay,
    MixerFxKind::ModernKrush,
];
/// Default slots: Reverb, Dual Delay, Noise, Time Gater (manual 2188-2195; Audio.ChannelFX.1-4.Type
/// written as 0-3 in sub_1405a2b10).
pub const MIXER_FX_DEFAULT: [MixerFxKind; 4] =
    [MixerFxKind::Reverb, MixerFxKind::DualDelay, MixerFxKind::Noise, MixerFxKind::TimeGater];

impl MixerFxKind {
    pub fn name(self) -> &'static str {
        match self {
            MixerFxKind::Filter => "Filter",
            MixerFxKind::Reverb => "Reverb",
            MixerFxKind::DualDelay => "Dual Delay",
            MixerFxKind::Noise => "Noise",
            MixerFxKind::TimeGater => "Time Gater",
            MixerFxKind::Flanger => "Flanger",
            MixerFxKind::Shepard => "Shepard",
            MixerFxKind::BarberPole => "Barber Pole",
            MixerFxKind::DottedDelay => "Dotted Delay",
            MixerFxKind::ModernKrush => "Modern Krush",
        }
    }
    /// Short label for the mixer channel.
    pub fn short(self) -> &'static str {
        match self {
            MixerFxKind::Filter => "FLTR",
            MixerFxKind::Reverb => "RVRB",
            MixerFxKind::DualDelay => "DLDL",
            MixerFxKind::Noise => "NOIS",
            MixerFxKind::TimeGater => "TMGT",
            MixerFxKind::Flanger => "FLNG",
            MixerFxKind::Shepard => "SHPD",
            MixerFxKind::BarberPole => "BRPL",
            MixerFxKind::DottedDelay => "DTDL",
            MixerFxKind::ModernKrush => "CRSH",
        }
    }
    pub fn from_short(s: &str) -> Option<MixerFxKind> {
        MIXER_FX_CHOICES.iter().copied().find(|k| k.short() == s)
    }
    /// Colour of the On button and knob pointer: Filter orange, Reverb red, Dual Delay green,
    /// Noise blue, Time Gater yellow (manual 2189-2195); the others estimated.
    pub fn color(self) -> [u8; 3] {
        match self {
            MixerFxKind::Filter => [208, 104, 0],
            MixerFxKind::Reverb => [220, 40, 40],
            MixerFxKind::DualDelay => [30, 180, 60],
            MixerFxKind::Noise => [40, 110, 230],
            MixerFxKind::TimeGater => [225, 200, 30],
            MixerFxKind::Flanger => [160, 70, 220],
            MixerFxKind::Shepard => [30, 190, 200],
            MixerFxKind::BarberPole => [220, 60, 170],
            MixerFxKind::DottedDelay => [130, 200, 40],
            MixerFxKind::ModernKrush => [240, 120, 120],
        }
    }
}

/// One channel's Mixer FX. Buffers for every kind are made once, so switching never allocates.
/// One knob: centre = no effect; left / right = more effect with a low-pass / high-pass colour
/// (estimated method for all but the Filter, which is the decompiled channel filter).
pub struct MixerFxProc {
    pub(crate) sr: f32,    pub(crate) cf: crate::clean_dsp::ChannelFilter,    pub(crate) ring: Ring,    pub(crate) verb: Verb,    pub(crate) svf: [Svf; 16],    pub(crate) lp: [f32; 8],    pub(crate) rng: u32,    pub(crate) ph: f64,    pub(crate) gate: f32,    pub(crate) last: MixerFxKind,}
impl MixerFxProc {
    pub fn new(sr: f32) -> Self {
        MixerFxProc {
            sr,
            cf: crate::clean_dsp::ChannelFilter::new(sr as f64, crate::clean_dsp::FILTER_FIT),
            ring: Ring::new((sr * 2.5) as usize),
            verb: Verb::new(sr),
            svf: [Svf::default(); 16],
            lp: [0.0; 8],
            rng: 0x2468_ace1,
            ph: 0.0,
            gate: 1.0,
            last: MixerFxKind::Filter,
        }
    }
    /// Process one frame; `knob` is the channel's Mixer FX amount (0..1, centre neutral) and `zc`
    /// the channel filter coefficients for the Filter.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2], kind: MixerFxKind, knob: f32, c: &Clock) -> [f32; 2] {
        if kind != self.last {
            // a new Mixer FX starts clean
            self.last = kind;
            self.ring.buf.iter_mut().for_each(|v| *v = [0.0; 2]);
            self.svf = [Svf::default(); 16];
            self.lp = [0.0; 8];
            self.gate = 1.0;
        }
        let sr = self.sr;
        let a = ((knob - 0.5).abs() * 2.0).clamp(0.0, 1.0);
        let left = knob < 0.5;
        // colour filter: low-pass sweeping down on the left, high-pass sweeping up on the right
        let colour = |s: &mut Svf, v: f32| -> f32 {
            if left {
                s.tick(v, 18000.0 * 2f32.powf(-a * 5.0), 0.8, sr).0
            } else {
                s.tick(v, 30.0 * 2f32.powf(a * 6.0), 0.8, sr).2
            }
        };
        let bf = c.beat_frames() as f32;
        match kind {
            MixerFxKind::Filter => {
                self.cf.set_knob(knob as f64);
                let (l, r) = self.cf.process(x[0] as f64, x[1] as f64);
                [l as f32, r as f32]
            }
            MixerFxKind::Reverb => {
                let w = self.verb.tick(x, 1.1, 0.86, 0.3);
                let mut out = x;
                for ch in 0..2 {
                    out[ch] += colour(&mut self.svf[ch], w[ch]) * a * 1.5;
                }
                out
            }
            MixerFxKind::DualDelay | MixerFxKind::DottedDelay => {
                // Dual Delay: 3/4 beat on the left, 1/2 beat on the right; Dotted Delay: 3/4 beat ping-pong
                let beats = if kind == MixerFxKind::DottedDelay { 0.75 } else if left { 0.75 } else { 0.5 };
                let t = (beats * bf).clamp(1.0, (self.ring.len() - 3) as f32);
                let r = self.ring.read(t);
                let fb = 0.3 + 0.45 * a;
                let mut w = [0.0f32; 2];
                for ch in 0..2 {
                    let src = if kind == MixerFxKind::DottedDelay { r[1 - ch] } else { r[ch] };
                    w[ch] = colour(&mut self.svf[ch], src);
                }
                self.ring.push([x[0] * a + w[0] * fb, x[1] * a + w[1] * fb]);
                [x[0] + r[0] * a, x[1] + r[1] * a]
            }
            MixerFxKind::Noise => {
                let n = rand(&mut self.rng);
                let f = colour(&mut self.svf[0], n);
                [x[0] + f * a * 0.25, x[1] + f * a * 0.25]
            }
            MixerFxKind::TimeGater => {
                // 1/2 beat gates on the left, 1/4 beat on the right
                let len = if left { 0.5 } else { 0.25 };
                let ph = (c.beat / len).rem_euclid(1.0);
                let target = if ph < 0.5 { 1.0 } else { 1.0 - a };
                self.gate += (target - self.gate) * onepole_a(800.0, sr);
                [x[0] * self.gate, x[1] * self.gate]
            }
            MixerFxKind::Flanger => {
                // 4-bar sweep on the left, 1 bar on the right
                let beats = if left { 16.0 } else { 4.0 };
                let v = lfo_cos(c.beat / beats, false);
                let d = (0.3 + 6.0 * (1.0 - v)) * 0.001 * sr;
                let r = self.ring.read(d);
                self.ring.push([x[0] + r[0] * 0.6 * a, x[1] + r[1] * 0.6 * a]);
                [x[0] + r[0] * a * 0.8, x[1] + r[1] * a * 0.8]
            }
            MixerFxKind::Shepard => {
                // six band-passes an octave apart gliding endlessly up (right) or down (left)
                self.ph = (self.ph + if left { -1.0 } else { 1.0 } / (8.0 * bf as f64)).rem_euclid(1.0);
                let mut w = [0.0f32; 2];
                for i in 0..6 {
                    let pos = ((i as f64 + self.ph) / 6.0) as f32;
                    let fc = 60.0 * 2f32.powf(pos * 8.0);
                    let g = hann(pos);
                    for ch in 0..2 {
                        let (_, bp, _) = self.svf[i * 2 + ch].tick(x[ch], fc, 4.0, sr);
                        w[ch] += bp * g;
                    }
                }
                [x[0] * (1.0 - a) + w[0] * a * 1.6, x[1] * (1.0 - a) + w[1] * a * 1.6]
            }
            MixerFxKind::BarberPole => {
                // two flanger taps sweeping one way with crossfades: an endless rise / fall
                self.ph = (self.ph + 1.0 / (8.0 * bf as f64)).rem_euclid(1.0);
                let mut r = [0.0f32; 2];
                for tap in 0..2 {
                    let p = (self.ph + tap as f64 * 0.5).rem_euclid(1.0) as f32;
                    let pos = if left { p } else { 1.0 - p };
                    let d = (0.3 + 7.0 * pos) * 0.001 * sr;
                    let s = self.ring.read(d);
                    let g = hann(p);
                    r[0] += s[0] * g;
                    r[1] += s[1] * g;
                }
                self.ring.push([x[0] + r[0] * 0.5 * a, x[1] + r[1] * 0.5 * a]);
                [x[0] + r[0] * a, x[1] + r[1] * a]
            }
            MixerFxKind::ModernKrush => {
                let drive = 1.0 + a * 30.0;
                let mut out = [0.0f32; 2];
                for ch in 0..2 {
                    let d = (x[ch] * drive).tanh() / drive.sqrt().max(1.0);
                    let q = (d * 32.0).round() / 32.0;
                    let col = colour(&mut self.svf[ch], q);
                    out[ch] = x[ch] * (1.0 - a) + col * a;
                }
                out
            }
        }
    }
}

// ---- the four units and their preferences --------------------------------------------------------

pub struct FxRack {
    pub units: [FxUnit; NUNITS],
    /// Preferences > Effects: 2 FX Units / 4 FX Units.
    pub four: bool,
    /// Preferences > Effects: Restore parameters when switching FX.
    pub restore_on_switch: bool,
    /// FX Pre-Selection: the effects offered in the selectors, in order.
    pub presel: Vec<FxKind>,
    /// Save Snapshot: per effect, recalled when the effect is picked again.
    pub snapshots: HashMap<FxKind, Snapshot>,
    /// Which unit each global panel shows (1 or 3 left, 2 or 4 right).
    pub shown: [usize; 2],
    /// Preferences > Mixer > Mixer FX Slot 1-4.
    pub mixer_slots: [MixerFxKind; 4],
    /// Save Snapshot of a Pattern Player unit: its settings, put back when a unit is switched to
    /// the Pattern Player (manual 2936-2940).
    pub pp_snapshot: Option<PpCtl>,
}

impl FxRack {
    pub fn new(sr: f32) -> Self {
        let t = DEFAULT_TRIO;
        // the Pattern Player's kit, decoded here once (off the audio thread)
        crate::pattern::load();
        FxRack {
            // unit u starts on the u-th of the original's default trio (13, 19, 1)
            units: [0, 1, 2, 3].map(|u| FxUnit::new([t[u % 3], t[(u + 1) % 3], t[(u + 2) % 3]], sr)),
            four: false,
            // on, as in the user's Traktor 3.11.1 (like for like; the manual gives no default)
            restore_on_switch: true,
            presel: ALL_FX.to_vec(),
            snapshots: HashMap::new(),
            shown: [0, 1],
            mixer_slots: MIXER_FX_DEFAULT,
            pp_snapshot: None,
        }
    }
    pub fn count(&self) -> usize {
        if self.four { 4 } else { 2 }
    }
    /// The unit a global panel side (0 left, 1 right) shows.
    pub fn unit_for_side(&self, side: usize) -> usize {
        if self.four { self.shown[side.min(1)] } else { side.min(1) }
    }
    /// Mixer FX for a channel's selection (0 = Filter, 1-4 = slots).
    pub fn mixer_kind(&self, sel: usize) -> MixerFxKind {
        if sel == 0 { MixerFxKind::Filter } else { self.mixer_slots[(sel - 1).min(3)] }
    }
    /// The effect's defaults: its snapshot if one was saved, otherwise the factory values.
    pub fn defaults(&self, kind: FxKind) -> Snapshot {
        self.snapshots.get(&kind).copied().unwrap_or_else(|| Snapshot::factory(kind))
    }
    /// Pick an effect for a unit slot. Its snapshot / defaults load when "Restore parameters when
    /// switching FX" is on (manual 7263-7264) or a snapshot exists (manual 2961-2962).
    pub fn select(&mut self, u: usize, slot: usize, kind: FxKind) {
        let def = self.defaults(kind);
        let load = self.restore_on_switch || self.snapshots.contains_key(&kind);
        let unit = &mut self.units[u];
        if unit.kinds[slot] == kind {
            return;
        }
        unit.kinds[slot] = kind;
        unit.gdef[slot] = def;
        if load {
            unit.amount[slot] = def.amount;
            if slot == 0 {
                unit.k = def.k;
                unit.b = def.b;
            }
        }
        for d in 0..NCH {
            if unit.procs[d][slot].is_some() {
                unit.procs[d][slot] = Some(Box::new(FxProc::new(kind, unit.sr)));
                unit.prev_active[d][slot] = false;
            }
        }
    }
    /// RST: the selected effect's parameters back to their defaults (manual 838-840, 2836).
    pub fn reset(&mut self, u: usize) {
        let def = self.defaults(self.units[u].kinds[0]);
        let unit = &mut self.units[u];
        unit.k = def.k;
        unit.b = def.b;
    }
    /// Save Snapshot (manual 2954-2962): Single mode keeps the knobs and buttons, Group mode the
    /// amounts of the three effects.
    pub fn save_snapshot(&mut self, u: usize) {
        let unit = &self.units[u];
        match unit.mode {
            FxMode::Single => {
                let kind = unit.kinds[0];
                let mut s = self.defaults(kind);
                s.k = unit.k;
                s.b = unit.b;
                self.snapshots.insert(kind, s);
            }
            FxMode::Group => {
                let list: Vec<(FxKind, f32)> = (0..3).map(|s| (unit.kinds[s], unit.amount[s])).collect();
                for (kind, a) in list {
                    let mut s = self.defaults(kind);
                    s.amount = a;
                    self.snapshots.insert(kind, s);
                }
            }
            FxMode::PatternPlayer => self.pp_snapshot = Some(unit.pp.snapshot()),
        }
    }
    /// Is there a saved snapshot to load for unit `u` (Single: its effect; Group: any of its three)?
    pub fn has_snapshot(&self, u: usize) -> bool {
        let unit = &self.units[u];
        match unit.mode {
            FxMode::Single => self.snapshots.contains_key(&unit.kinds[0]),
            FxMode::Group => unit.kinds.iter().any(|k| self.snapshots.contains_key(k)),
            FxMode::PatternPlayer => self.pp_snapshot.is_some(),
        }
    }
    /// Load Snapshot (unit menu): put the saved settings of the unit's effect(s) back. Single: the
    /// knobs and buttons; Group: the three amounts. Returns false when nothing was saved.
    pub fn load_snapshot(&mut self, u: usize) -> bool {
        if !self.has_snapshot(u) {
            return false;
        }
        let kinds = self.units[u].kinds;
        let snaps = kinds.map(|k| self.snapshots.get(&k).copied());
        let unit = &mut self.units[u];
        match unit.mode {
            FxMode::Single => {
                if let Some(s) = snaps[0] {
                    unit.k = s.k;
                    unit.b = s.b;
                }
            }
            FxMode::Group => {
                for (slot, s) in snaps.iter().enumerate() {
                    if let Some(s) = s {
                        unit.amount[slot] = s.amount;
                        unit.gdef[slot] = *s;
                    }
                }
            }
            FxMode::PatternPlayer => {
                if let Some(s) = self.pp_snapshot {
                    let p = &mut unit.pp;
                    *p = PpCtl { playing: p.playing, start: p.start, ..s };
                }
            }
        }
        true
    }
    pub fn set_mode(&mut self, u: usize, mode: FxMode) {
        let old = self.units[u].mode;
        if old == mode {
            return;
        }
        self.units[u].mode = mode;
        if mode == FxMode::PatternPlayer {
            crate::health::event("fx_mode", &format!("FX unit {} switched to Pattern Player", u + 1));
            // its preferred settings, when a snapshot was saved
            self.load_snapshot(u);
        } else if old == FxMode::PatternPlayer {
            self.units[u].pp.playing = false;
            crate::health::event("fx_mode", &format!("FX unit {} switched from Pattern Player to {}", u + 1, mode.name()));
        }
    }
    /// Pattern Player Play / Stop on unit `u`; `beat` is the effects' master clock now (step 1
    /// falls on the beat nearest to it).
    pub fn pp_play(&mut self, u: usize, beat: f64) {
        let p = &mut self.units[u].pp;
        p.toggle_play(beat);
        let st = if p.playing { "play" } else { "stop" };
        crate::health::event("pattern_player", &format!("FX unit {}: {st} ({}, pattern {})", u + 1, crate::pattern::SAMPLE_NAMES[p.sample as usize % crate::pattern::NSAMPLES], p.pattern + 1));
    }
    /// Allocate effect instances for the channels assigned to each unit (see FxUnit::prepare).
    #[cfg(test)]
    pub fn prepare(&mut self, assigned: [[bool; NUNITS]; NCH]) {
        let n = self.count();
        for u in 0..n {
            let a = [0, 1, 2, 3].map(|d| assigned[d][u]);
            if self.units[u].routing != FxRouting::Send {
                self.units[u].prepare(a);
            }
        }
    }
    pub fn set_rate(&mut self, sr: f32) {
        for u in self.units.iter_mut() {
            u.rebuild(sr);
        }
    }
    /// LFO RESET of the master panel: every unit's LFOs.
    pub fn lfo_reset_all(&mut self) {
        for u in self.units.iter_mut() {
            u.lfo_reset();
        }
    }
    /// Preferences > Reset Settings to Default.
    pub fn reset_prefs(&mut self) {
        self.four = false;
        self.restore_on_switch = true;
        PORT_RAMP.store(false, std::sync::atomic::Ordering::Relaxed);
        PORT_TAPE.store(false, std::sync::atomic::Ordering::Relaxed);
        self.presel = ALL_FX.to_vec();
        self.shown = [0, 1];
        self.mixer_slots = MIXER_FX_DEFAULT;
        for u in self.units.iter_mut() {
            u.routing = FxRouting::Insert;
            u.mode = FxMode::Group;
            u.pp = PpCtl::default();
        }
        self.pp_snapshot = None;
    }

    /// Settings lines (key, value) for the preferences file.
    pub fn save_kv(&self) -> Vec<(String, String)> {
        let mut v = vec![
            ("fx_units".to_string(), if self.four { "4" } else { "2" }.to_string()),
            ("fx_restore".to_string(), if self.restore_on_switch { "1" } else { "0" }.to_string()),
            ("fx_port_ramp".to_string(), if PORT_RAMP.load(std::sync::atomic::Ordering::Relaxed) { "1" } else { "0" }.to_string()),
            ("fx_port_tape".to_string(), if PORT_TAPE.load(std::sync::atomic::Ordering::Relaxed) { "1" } else { "0" }.to_string()),
            ("fx_presel2".to_string(), self.presel.iter().map(|k| k.id().to_string()).collect::<Vec<_>>().join(",")),
            ("mfx_slots".to_string(), self.mixer_slots.iter().map(|k| k.short()).collect::<Vec<_>>().join(",")),
        ];
        for (u, unit) in self.units.iter().enumerate() {
            let r = match unit.routing {
                FxRouting::Insert => "I",
                FxRouting::PostFader => "P",
                FxRouting::Send => "S",
            };
            let m = match unit.mode {
                FxMode::Group => "G",
                FxMode::Single => "S",
                FxMode::PatternPlayer => "P",
            };
            let kinds = unit.kinds.iter().map(|k| k.id().to_string()).collect::<Vec<_>>().join(",");
            v.push((format!("fx_unit{}", u + 1), format!("{r};{m};{kinds}")));
            // the Pattern Player's settings and step edits, once they differ from the defaults
            if unit.pp.snapshot() != PpCtl::default() {
                v.push((format!("fx_pp{}", u + 1), unit.pp.save_value()));
            }
        }
        let mut snaps: Vec<_> = self.snapshots.iter().collect();
        snaps.sort_by_key(|(k, _)| k.id());
        for (k, s) in snaps {
            let b: String = s.b.iter().map(|&x| if x { '1' } else { '0' }).collect();
            v.push((format!("fx_snap{}", k.id()), format!("{},{},{},{},{}", s.k[0], s.k[1], s.k[2], b, s.amount)));
        }
        if let Some(s) = &self.pp_snapshot {
            v.push(("fx_ppsnap".to_string(), s.save_value()));
        }
        v
    }
    /// Read one settings line; returns false when the key is not an effects setting.
    pub fn load_kv(&mut self, key: &str, val: &str) -> bool {
        let ids = |s: &str| -> Vec<FxKind> { s.split(',').filter_map(|x| x.trim().parse().ok()).filter_map(FxKind::from_id).collect() };
        match key {
            "fx_units" => self.four = val == "4",
            "fx_restore" => self.restore_on_switch = val != "0",
            "fx_port_ramp" => PORT_RAMP.store(val == "1", std::sync::atomic::Ordering::Relaxed),
            "fx_port_tape" => PORT_TAPE.store(val == "1", std::sync::atomic::Ordering::Relaxed),
            "fx_presel2" => {
                let l = ids(val);
                self.presel = l;
            }
            // the list saved before Filter:92 was offered: add it after Filter:92 Pulse
            "fx_presel" => {
                let mut l = ids(val);
                if let Some(i) = l.iter().position(|&k| k == Filter92Pulse) {
                    l.insert(i + 1, Filter92);
                }
                self.presel = l;
            }
            "fx_ppsnap" => self.pp_snapshot = Some(PpCtl::load_value(val)),
            "mfx_slots" => {
                for (i, s) in val.split(',').take(4).enumerate() {
                    if let Some(k) = MixerFxKind::from_short(s.trim()) {
                        self.mixer_slots[i] = k;
                    }
                }
            }
            _ => {
                if let Some(n) = key.strip_prefix("fx_unit").and_then(|n| n.parse::<usize>().ok()) {
                    if !(1..=NUNITS).contains(&n) {
                        return true;
                    }
                    let parts: Vec<&str> = val.split(';').collect();
                    let unit = &mut self.units[n - 1];
                    if let Some(r) = parts.first() {
                        unit.routing = match *r {
                            "P" => FxRouting::PostFader,
                            _ => FxRouting::Insert,
                        };
                    }
                    if let Some(m) = parts.get(1) {
                        unit.mode = match *m {
                            "G" => FxMode::Group,
                            "P" => FxMode::PatternPlayer,
                            _ => FxMode::Single,
                        };
                    }
                    if let Some(k) = parts.get(2) {
                        for (s, kind) in ids(k).into_iter().take(3).enumerate() {
                            unit.kinds[s] = kind;
                        }
                    }
                    return true;
                }
                if let Some(n) = key.strip_prefix("fx_pp").and_then(|n| n.parse::<usize>().ok()) {
                    if (1..=NUNITS).contains(&n) {
                        self.units[n - 1].pp = PpCtl::load_value(val);
                    }
                    return true;
                }
                if let Some(id) = key.strip_prefix("fx_snap").and_then(|n| n.parse::<u32>().ok()) {
                    let p: Vec<&str> = val.split(',').collect();
                    if let (Some(kind), 5) = (FxKind::from_id(id), p.len()) {
                        let f = |i: usize| p[i].trim().parse::<f32>().unwrap_or(0.5).clamp(0.0, 1.0);
                        let bs: Vec<bool> = p[3].chars().map(|c| c == '1').collect();
                        let b = [0, 1, 2].map(|i| bs.get(i).copied().unwrap_or(false));
                        self.snapshots.insert(kind, Snapshot { k: [f(0), f(1), f(2)], b, amount: f(4) });
                    }
                    return true;
                }
                return false;
            }
        }
        true
    }
    /// After loading: every unit's knobs from the defaults of its chosen effects.
    pub fn apply_loaded(&mut self) {
        for u in 0..NUNITS {
            let kinds = self.units[u].kinds;
            let defs = kinds.map(|k| self.defaults(k));
            let unit = &mut self.units[u];
            unit.k = defs[0].k;
            unit.b = defs[0].b;
            unit.gdef = defs;
            unit.amount = defs.map(|d| d.amount);
            for d in 0..NCH {
                for s in 0..3 {
                    unit.procs[d][s] = None;
                }
            }
        }
    }
}

