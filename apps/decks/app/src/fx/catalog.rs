use super::*;

// ---- effect catalogue ---------------------------------------------------------------------------

/// Every effect of the Effect Reference (manual 7652-8544), in the reference's order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FxKind {
    /// "No effect": the slot is empty and passes the signal through unchanged.
    NoEffect,
    Delay,
    Reverb,
    Flanger,
    FlangerPulse,
    FlangerFlux,
    Gater,
    Beatmasher,
    DelayT3,
    FilterLfo,
    FilterPulse,
    Filter,
    Filter92Lfo,
    Filter92Pulse,
    Filter92,
    Phaser,
    PhaserPulse,
    PhaserFlux,
    ReverseGrain,
    TurntableFx,
    Iceverb,
    ReverbT3,
    RingMod,
    DigitalLofi,
    Mulholland,
    TransposeStretch,
    BeatSlicer,
    FormantFilter,
    PeakFilter,
    TapeDelay,
    RampDelay,
    AutoBouncer,
    Bouncer,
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
}
use FxKind::*;

pub const ALL_FX: [FxKind; 43] = [
    Delay, Reverb, Flanger, FlangerPulse, FlangerFlux, Gater, Beatmasher, DelayT3, FilterLfo, FilterPulse, Filter,
    Filter92Lfo, Filter92Pulse, Filter92, Phaser, PhaserPulse, PhaserFlux, ReverseGrain, TurntableFx, Iceverb, ReverbT3, RingMod,
    DigitalLofi, Mulholland, TransposeStretch, BeatSlicer, FormantFilter, PeakFilter, TapeDelay, RampDelay, AutoBouncer,
    Bouncer,
    WormHole, LaserSlicer, GranuPhase, BassOMatic, PolarWind, EventHorizon, Zzzurp, FlightTest, StrrretchSlow, StrrretchFast, DarkMatter,
];

/// All mod-pack effects are now implemented with clean-room DSP; none remain unavailable.
pub const UNAVAILABLE_FX: [&str; 0] = [];

/// The original's default pre-selected effects for controllers: ids 13, 19, 1.
pub const DEFAULT_TRIO: [FxKind; 3] = [Delay, Reverb, Flanger];

/// What the panel shows for one effect: names of the D/W knob, the three parameter knobs and
/// the three buttons ("" = not used), factory defaults of the knobs, and the original's id.
#[derive(Clone, Copy, Debug)]
pub struct FxInfo {
    /// Effect id in the original (sub_1405a2b10).
    pub id: u32,
    /// Name shown in the app.
    pub name: &'static str,
    /// Name in the manual's Effect Reference (kept for reference; the app shows `name`).
    #[allow(dead_code)]
    pub manual: &'static str,
    pub dw: &'static str,
    pub knobs: [&'static str; 3],
    pub buttons: [&'static str; 3],
    /// Factory default of each knob (estimated; the manual gives none).
    pub defaults: [f32; 3],
    /// Knob drawn from the centre (the manual describes a neutral centre position).
    pub bipolar: [bool; 3],
    /// Which knob (0-2) the one Group-mode amount knob drives.
    pub group_knob: usize,
    pub hint: &'static str,
}

/// Knob position for step `i` of `n` (centre of the step).
pub(crate) const fn sk(i: usize, n: usize) -> f32 {    (i as f32 + 0.5) / n as f32
}

impl FxKind {
    pub fn info(self) -> FxInfo {
        let f = |id, name, manual, knobs, buttons, defaults, bipolar, group_knob, hint| FxInfo {
            id,
            name,
            manual,
            dw: "D/W",
            knobs,
            buttons,
            defaults,
            bipolar,
            group_knob,
            hint,
        };
        const N: [bool; 3] = [false; 3];
        match self {
            NoEffect => f(0, "No effect", "No effect", ["", "", ""], ["", "", ""], [0.0; 3], N, 0, "empty slot"),
            Delay => f(13, "Delay", "Delay", ["FILTER", "FEEDB", "RATE"], ["FRZ", "SPRD", ""], [0.0, 0.5, sk(4, 7)], N, 2, "tempo-synced delay with freeze"),
            Reverb => f(19, "Reverb", "Reverb", ["HP", "LP", "SIZE"], ["FRZ", "", ""], [0.0, 1.0, 0.5], N, 2, "reverb with filters and freeze"),
            Flanger => f(1, "Flanger", "Flanger", ["SPRD", "FEEDB", "RATE"], ["UP", "FR.R", ""], [0.0, 0.5, sk(6, 11)], N, 2, "classic flanger, tempo or free rate"),
            FlangerPulse => f(2, "Flanger Pulse", "Flanger Pulse", ["SHAPE", "FEEDB", "AMNT"], ["FB-", "SPR", ""], [0.5, 0.5, 0.75], [false, false, true], 2, "flanger set off by peaks in the music"),
            FlangerFlux => f(3, "Flanger Flux", "Flanger Flux", ["FEEDB", "PITCH", ""], ["FB-", "SPR", ""], [0.5, 0.5, 0.0], [false, true, false], 1, "hand-played flanger"),
            Gater => f(17, "Gater", "Gater", ["NOISE", "SHAPE", "RATE"], ["MTE", "STT", ""], [0.0, 0.5, sk(2, 5)], N, 2, "mutes the sound in time with the beat"),
            Beatmasher => f(14, "Beatmasher 2", "Beatmasher 2", ["GATE", "ROT", "LEN"], ["WRP", "REV", ""], [0.5, 0.0, sk(3, 6)], [true, false, false], 2, "loops and mashes one bar (turn on to sample)"),
            DelayT3 => f(29, "Delay T3", "Delay T3", ["FILTER", "FEEDB", "RATE"], ["FRZ", "FR.R", ""], [0.5, 0.5, sk(2, 7)], [true, false, false], 2, "tempo-synced delay, older style"),
            FilterLfo => FxInfo { dw: "D/RNG", ..f(7, "Filter LFO", "Filter LFO", ["SHAPE", "RES", "RATE"], ["UP", "FR.R", "LFO RST"], [0.0, 0.5, sk(3, 11)], N, 2, "ladder filter swept by a synced LFO") },
            FilterPulse => f(8, "Filter Pulse", "Filter Pulse", ["SOFTEN", "RES", "AMT"], ["P.SN", "P.MD", ""], [0.5, 0.5, 0.75], [false, false, true], 2, "filter moved by the peaks in the music"),
            Filter => f(9, "Filter", "Filter", ["HP", "RES", "LP"], ["BRJ", "DJM", ""], [0.0, 0.3, 1.0], N, 2, "high-pass / low-pass ladder filter"),
            Filter92Lfo => FxInfo { dw: "D/RNG", ..f(10, "Filter:92 LFO", "Filter:92 LFO", ["SHAPE", "RES", "RATE"], ["UP", "FR.R", "LFO RST"], [0.0, 0.5, sk(3, 11)], N, 2, "mellow filter swept by a synced LFO") },
            Filter92Pulse => f(11, "Filter:92 Pulse", "Filter:92 Pulse", ["SOFTEN", "RES", "AMT"], ["P.SN", "P.MD", ""], [0.5, 0.5, 0.75], [false, false, true], 2, "mellow filter moved by peaks"),
            Filter92 => f(12, "Filter:92", "Filter:92", ["HP", "RES", "LP"], ["BRJ", "DJM", ""], [0.0, 0.3, 1.0], N, 2, "mellow 2-pole high-pass / low-pass filter"),
            Phaser => f(4, "Phaser", "Phaser", ["SPRD", "FEEDB", "RATE"], ["UP", "FR.R", "LFO RST"], [0.0, 0.5, sk(7, 11)], N, 2, "classic phaser, tempo or free rate"),
            PhaserPulse => f(5, "Phaser Pulse", "Phaser Pulse", ["SHAPE", "FEEDB", "AMNT"], ["8PL", "SPRD", ""], [0.5, 0.5, 0.75], [false, false, true], 2, "phaser set off by peaks in the music"),
            PhaserFlux => f(6, "Phaser Flux", "Phaser Flux", ["FEEDB", "PITCH", ""], ["8PL", "SPR", ""], [0.5, 0.5, 0.0], [false, true, false], 1, "hand-played phaser"),
            ReverseGrain => f(15, "Reverse Grain", "Reverse Grain", ["PITCH", "GRAIN", "SPEED"], ["INV", "FWD", ""], [1.0, 0.5, 1.0], N, 1, "plays a sampled bar backwards in grains"),
            TurntableFx => f(16, "Turntable FX", "Turntable FX", ["AMNT", "R.SPD", "B.SPD"], ["BRK", "RCK", "REW"], [0.5, 0.5, 0.5], N, 2, "brake, rock and rewind like a record"),
            Iceverb => f(18, "Iceverb", "Iceverb", ["ICING", "COLOR", "SIZE"], ["FRZ", "", ""], [0.5, 0.5, 0.5], N, 1, "reverb with a ringing filter"),
            ReverbT3 => f(28, "Reverb T3", "Reverb T3", ["LP", "HP", "SIZE"], ["FRZ", "", ""], [0.0, 1.0, 0.5], N, 2, "reverb, older style"),
            RingMod => f(25, "Ringmodulator", "Ring Modulator", ["AM-RM", "RAW", "PITCH"], ["", "", ""], [0.5, 0.0, 0.5], N, 2, "multiplies the music with a tone"),
            DigitalLofi => f(24, "Digital LoFi", "Digital LoFi", ["BIT", "SMTH", "SRTE"], ["SPREAD", "", ""], [0.5, 0.0, 0.5], N, 2, "fewer bits and a lower sample rate"),
            Mulholland => f(26, "Mulholland Drive", "Mulholland Drive", ["TONE", "FEEDB", "DRIVE"], ["FB-", "", ""], [0.5, 0.0, 0.5], [false, false, true], 2, "overdrive with feedback"),
            TransposeStretch => f(27, "Transpose Stretch", "Transpose Stretch", ["STRCH", "GRNSZ", "KEY"], ["GRN", "ST.2", ""], [0.0, 0.5, 0.5], [false, false, true], 2, "pitch shifter and time stretch"),
            BeatSlicer => f(31, "BeatSlicer", "BeatSlicer Buffer", ["BUZZ", "STYLE", "PAT"], ["GO", "2 BAR", ""], [0.0, sk(0, 5), sk(1, 4)], N, 2, "re-orders slices of two bars"),
            FormantFilter => f(32, "Formant Filter", "Formant Filter", ["SHARP", "TALK", ""], ["TYP", "", ""], [0.5, 0.5, 0.0], N, 1, "makes the music speak vowels"),
            PeakFilter => f(33, "Peak Filter", "Peak Filter", ["PUMP", "EDGE", "FREQ"], ["KILL", "", ""], [0.0, 0.5, 0.5], N, 2, "boosts one band, limited to 0 dB"),
            TapeDelay => f(34, "Tape Delay", "Tape Delay", ["FILT", "FBK", "SPEED"], ["FRZ", "ACCL", ""], [0.0, 0.5, sk(2, 7)], N, 2, "tape echo with saturation"),
            RampDelay => f(35, "Ramp Delay", "Ramp Delay", ["FILTER", "DURATION", "RATE"], ["FRZ", "FB+", ""], [0.5, sk(3, 7), sk(2, 7)], [true, false, false], 2, "delay that glides between rates"),
            AutoBouncer => f(36, "Auto Bouncer", "Auto Bouncer", ["TRANS", "BEND", "PATTERN"], ["X2", "ALT", ""], [0.5, 0.5, sk(0, 5)], [true, true, false], 1, "repeats one beat in patterns"),
            Bouncer => f(37, "Bouncer", "Bouncer", ["TRANS", "FILTER", "SPEED"], ["AUT", "X2", ""], [0.5, 1.0, sk(2, 5)], [true, false, false], 2, "repeats one beat faster and faster"),
            WormHole => f(38, "WormHole", "WormHole", ["WARP", "PITCH", "DECAY"], ["FRZ", "REV", ""], [0.5, 0.5, 0.6], [false, true, false], 2, "pitch-warping space echo"),
            LaserSlicer => f(39, "LaserSlicer", "LaserSlicer", ["SLICE", "ZAP", "RATE"], ["STT", "RES", ""], [0.5, 0.5, sk(3, 7)], N, 2, "tempo-synced chopper with resonant zap"),
            GranuPhase => f(40, "GranuPhase", "GranuPhase", ["GRAIN", "PHASE", "SPREAD"], ["FRZ", "8PL", ""], [0.5, 0.5, 0.5], N, 1, "granular stereo phaser"),
            BassOMatic => f(41, "Bass-o-Matic", "Bass-o-Matic", ["SUB", "DRIVE", "FREQ"], ["MONO", "SUB+", ""], [0.6, 0.4, 0.4], N, 0, "sub-bass enhancer and octave divider"),
            PolarWind => f(42, "PolarWind", "PolarWind", ["CHILL", "SWEEP", "WIND"], ["FRZ", "WIDE", ""], [0.5, 0.5, 0.5], N, 2, "icy resonant shimmer and wind wash"),
            EventHorizon => f(43, "EventHorizon", "EventHorizon", ["PULL", "WARP", "HORIZN"], ["FRZ", "INF", ""], [0.5, 0.5, 0.5], N, 2, "accelerating black-hole delay collapse"),
            Zzzurp => f(44, "Zzzurp", "Zzzurp", ["ZIP", "RES", "SLURP"], ["UP", "FUZ", ""], [0.5, 0.6, 0.5], N, 0, "elastic FM filter chirp and fuzz"),
            FlightTest => f(45, "FlightTest", "FlightTest", ["ALT", "JET", "SPEED"], ["UP", "SPRD", ""], [0.5, 0.5, 0.5], N, 2, "jet-engine comb flanger and Doppler pan"),
            StrrretchSlow => f(46, "Strrretch Slow", "Strrretch Slow", ["STRETCH", "GRAIN", "TONE"], ["FRZ", "OCT-", ""], [0.5, 0.5, 0.5], N, 0, "halftime granular time-stretcher"),
            StrrretchFast => f(47, "Strrretch Fast", "Strrretch Fast", ["STRETCH", "GRAIN", "TONE"], ["FRZ", "OCT+", ""], [0.5, 0.5, 0.5], N, 0, "doubletime granular time-stretcher"),
            DarkMatter => f(48, "DarkMatter", "DarkMatter", ["MASS", "CRUSH", "VOID"], ["SUB", "GATE", ""], [0.5, 0.5, 0.5], N, 2, "subharmonic dark distortion and void"),
        }
    }
    pub fn name(self) -> &'static str {
        self.info().name
    }
    pub fn id(self) -> u32 {
        self.info().id
    }
    pub fn from_id(id: u32) -> Option<FxKind> {
        ALL_FX.iter().copied().chain(std::iter::once(NoEffect)).find(|k| k.id() == id)
    }
    /// LFO RST is a push button (the others switch on and off).
    pub fn momentary(self, b: usize) -> bool {
        self.info().buttons[b] == "LFO RST"
    }
    /// Delays and reverbs add their echoes to the signal passing through a Group chain.
    pub(crate) fn additive(self) -> bool {
        matches!(self, Delay | DelayT3 | TapeDelay | RampDelay | Reverb | ReverbT3 | Iceverb)
    }
    /// Label of knob `i` in the current state (the Filter's LP knob becomes LP/HP in DJ mode).
    pub fn knob_label(self, i: usize, b: &[bool; 3]) -> &'static str {
        if matches!(self, Filter | Filter92) && b[1] {
            // DJM switches the panel to one-knob control (manual 7996-8003): the HP knob goes
            // away and the LP knob becomes LP/HP
            return match i {
                0 => "",
                2 => "LP/HP",
                _ => self.info().knobs[i],
            };
        }
        self.info().knobs[i]
    }
    /// Is knob `i` drawn from its centre in the current state? The Filter's LP/HP knob in DJ mode
    /// is bipolar: the centre passes the entire band (manual 7996-8003).
    pub fn knob_bipolar(self, i: usize, b: &[bool; 3]) -> bool {
        (matches!(self, Filter | Filter92) && i == 2 && b[1]) || self.info().bipolar[i]
    }
    /// Is the Group-mode amount knob drawn from its centre? The Filters' group knob works in DJ
    /// mode like the LP/HP knob (manual 8008).
    pub fn group_bipolar(self) -> bool {
        matches!(self, Filter | Filter92) || self.info().bipolar[self.info().group_knob]
    }
    /// The value a stepped knob shows ("1/4", "2 bars", ...).
    pub fn knob_value(self, i: usize, k: f32, b: &[bool; 3]) -> Option<String> {
        let bars = |v: f64| bars_label(v);
        match (self, i) {
            (Delay, 2) => {
                let s = step(k, 7);
                Some(if b[1] { format!("L {}  R {}", bars(DELAY_SPRD_L[s]), bars(DELAY_SPRD_R[s])) } else { bars(DELAY_RATES[s]) })
            }
            (DelayT3, 2) if !b[1] => Some(bars(T3_RATES[step(k, 7)])),
            (DelayT3, 2) => Some(format!("{:.3} bar (free)", t3_free_bars(k))),
            (TapeDelay, 2) | (RampDelay, 2) => Some(bars(T3_RATES[step(k, 7)])),
            (RampDelay, 1) => Some(bars(RAMP_DURATIONS[step(k, 7)])),
            (Flanger | Phaser | FilterLfo | Filter92Lfo, 2) => {
                Some(if b[1] { format!("{:.2} s (free)", free_period(k)) } else { bars(LFO_RATES[step(k, 11)]) })
            }
            (Gater, 2) if b[1] => Some("3/16 (STT)".into()),
            (Gater, 2) => Some(match step(k, 5) {
                0 => "Off".to_string(),
                s => bars(GATER_RATES[s]),
            }),
            (Beatmasher, 2) => Some(bars(BM_LENGTHS[step(k, 7)])),
            (Beatmasher, 1) => Some(format!("{}/8", (k * 8.0).floor().min(7.0) as i32)),
            (Bouncer, 2) => Some(format!("{} beat", beats_label(BOUNCER_BEATS[step(k, 5)]))),
            (AutoBouncer, 2) => Some(format!("{}", step(k, 5))),
            (BeatSlicer, 1) => Some(format!("style {}", step(k, 5) + 1)),
            (BeatSlicer, 2) => Some(format!("pattern {}", step(k, 4) + 1)),
            // PITCH "ranges from 0 to 100" (manual 8169)
            (ReverseGrain, 0) => Some(format!("{:.0}", k.clamp(0.0, 1.0) * 100.0)),
            // GRNSZ only acts with GRN on: 333 ms at full left, 5 ms at full right (manual 8338-8345)
            (TransposeStretch, 1) if b[0] => Some(format!("{:.0} ms", grain_ms(k))),
            (RingMod, 2) => Some(format!("{:.0} Hz", ring_hz(k))),
            (TransposeStretch, 2) => Some(format!("{:+.1} st", key_semis(k))),
            _ => None,
        }
    }
}

pub(crate) fn bars_label(v: f64) -> String {    match v {
        x if (x - 1.0).abs() < 1e-9 => "4/4".into(),
        x if x >= 2.0 => format!("{} bars", x as i32),
        x if (x - 0.5).abs() < 1e-9 => "2/4".into(),
        x => {
            for d in [4.0, 8.0, 16.0, 32.0] {
                let n = x * d;
                if (n - n.round()).abs() < 1e-9 {
                    return format!("{}/{}", n.round() as i32, d as i32);
                }
            }
            format!("{x:.3}")
        }
    }
}
pub(crate) fn beats_label(v: f64) -> String {    if v >= 1.0 { format!("{}", v as i32) } else { format!("1/{}", (1.0 / v).round() as i32) }
}

// ---- step lists from the Effect Reference (bars) -----------------------------------------------

/// Delay RATE, min to max: Traktor 4.4.1 shows 4/4 at the minimum, 3/16 in the middle and 1/32
/// at the maximum, and the measured repeat times follow (HV-059); the manual lists the same seven
/// values the other way round (7671-7672).
pub const DELAY_RATES: [f64; 7] = [1.0, 3.0 / 8.0, 1.0 / 4.0, 3.0 / 16.0, 1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0];
/// Delay with SPRD: left and right times (manual 7687-7689), in the same knob direction as RATE.
pub const DELAY_SPRD_L: [f64; 7] = [1.0, 3.0 / 8.0, 2.0 / 4.0, 3.0 / 16.0, 1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0];
pub const DELAY_SPRD_R: [f64; 7] = [1.0, 2.0 / 4.0, 3.0 / 8.0, 3.0 / 8.0, 3.0 / 16.0, 1.0 / 8.0, 1.0 / 32.0];
/// Flanger output gain on (dry + delayed), from the measured noise level (HV-059).
pub(crate) const FLANGER_OUT: f32 = 0.75;pub(crate) const FLANGER_FB_MAX: f32 = 0.6;pub(crate) const PHASER_FB_MAX: f32 = 0.6;/// Filter LFO ladder resonance at RES fully right (measured levels, HV-059).
/// Filter LFO (HV-059 part 3): top cutoff, sweep in octaves at full D/RNG, Q and pass-band gain
/// at RES 0 / 50 / 100 %.
pub(crate) const FILTER_LFO_TOP: f32 = 12000.0;pub(crate) const FILTER_LFO_OCT: f32 = 6.5;pub(crate) const FILTER_LFO_Q: [f32; 3] = [0.5, 4.0, 8.0];pub(crate) const FILTER_LFO_GAIN_DB: [f32; 3] = [-0.5, -4.0, -5.0];/// Reverb wet gain on the tank's output, from the measured levels (HV-059).
pub(crate) const REVERB_WET: f32 = 0.133;pub(crate) const ICEVERB_WET: f32 = 0.19;pub(crate) const REVERB_T3_WET: f32 = 0.33;/// Gater NOISE: RMS of the added hiss (before gating), measured -45 dBFS at 50 % and -21 dBFS at
/// 100 % (HV-059); linear from nothing below the centre, in dB above it.
pub fn gater_noise_rms(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    if k <= 0.5 { 0.0056 * k / 0.5 } else { 10f32.powf(knots(k, &[0.5, 1.0], &[-45.0, -21.0]) / 20.0) }
}
/// Filter: (HP Hz, LP Hz) for the HP and LP knobs, fitted to Traktor 4.4.1 (HV-059): LP fully
/// left near 10 Hz (the music is gone), both near 300-400 Hz at the centre, HP fully right
/// passing only the top octave.
pub fn filter_cutoffs(hp: f32, lp: f32) -> (f32, f32) {
    (FILTER_HP.0 * (FILTER_HP.1 / FILTER_HP.0).powf(hp.clamp(0.0, 1.0)), FILTER_LP.0 * (FILTER_LP.1 / FILTER_LP.0).powf(lp.clamp(0.0, 1.0)))
}
pub(crate) const FILTER_HP: (f32, f32) = (8.0, 22050.0);pub(crate) const FILTER_LP: (f32, f32) = (10.0, 10000.0);pub(crate) const FILTER_HP_RES: f32 = 0.8;/// The Filter's subsonic high-pass (2 poles), fitted to LP fully left (HV-059 part 3).
pub(crate) const FILTER_SUB_HZ: f32 = 20.0;/// Filter HP near full right: Traktor 4.4.1 passes only the top octave, about 26 dB down (noise
/// -28.9 dB at HP/RES 100 %). Harvesta's HP cannot rise above Nyquist, so the last tenth of the
/// knob also fades the level (HV-059 part 3).
pub fn filter_top_gain(hp: f32) -> f32 {
    10f32.powf(knots(hp, &[0.9, 1.0], &[0.0, FILTER_TOP_DB]) / 20.0)
}
pub(crate) const FILTER_TOP_DB: f32 = -12.9;pub(crate) const FILTER_LP_RES: f32 = 2.4;/// Piecewise-linear lookup of `y` over knob points `x` (ascending).
pub(crate) fn knots(k: f32, x: &[f32], y: &[f32]) -> f32 {    let k = k.clamp(x[0], x[x.len() - 1]);
    let i = x.windows(2).position(|w| k <= w[1]).unwrap_or(x.len() - 2);
    let t = (k - x[i]) / (x[i + 1] - x[i]).max(1e-9);
    y[i] + (y[i + 1] - y[i]) * t
}
/// Delay FEEDB: gain of one trip round the loop. Measured on Traktor 4.4.1 with the filter open
/// (HV-059): each repeat 17.9 dB down at 25 %, 7.9 dB at 50 %, 0.85 dB at 100 %; none at 0 %.
pub fn delay_feedback(k: f32) -> f32 {
    knots(k, &[0.0, 0.25, 0.5, 1.0], &[0.0, 0.127, 0.403, 0.907])
}
/// Delay FILTER: (high-pass Hz, low-pass Hz, gain) of the loop filter, two one-pole high-passes
/// and four one-pole low-passes fitted to the measured repeats at 25/50/75/100 % (HV-059;
/// within 0.8 dB RMS over 31 Hz-16 kHz). Fully left the filter is out of the loop.
pub fn delay_filter(k: f32) -> (f32, f32, f32) {
    const X: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
    let h = knots(k, &X, &[5f32.ln(), 26f32.ln(), 161f32.ln(), 287f32.ln(), 368f32.ln()]).exp();
    let l = knots(k, &X, &[22000f32.ln(), 16492f32.ln(), 10202f32.ln(), 6621f32.ln(), 6015f32.ln()]).exp();
    let g_db = knots(k, &X, &[0.0, 0.92, -1.19, 3.02, 3.80]);
    (h, l, 10f32.powf(g_db / 20.0))
}
/// Gain of the Delay filter inside the loop: the measured tails (FEEDB 50 % / FILTER 50 %: 6.7 dB
/// per repeat at the peak; FEEDB and FILTER 100 %: about 0.5 dB) put the loop filter's peak near
/// unity, above the filter shape alone (HV-059).
pub fn delay_loop_gain(k: f32) -> f32 {
    10f32.powf(knots(k, &[0.0, 0.25, 0.5, 0.75, 1.0], &[0.0, 0.6, 1.75, 2.0, 2.2]) / 20.0)
}
/// D/W law of an FX unit, measured on Traktor 4.4.1 (HV-059, Delay with one unity repeat):
/// the dry stays at full level up to the centre and then falls to nothing, while the wet rises
/// as 1 - (1 - x)^2 (dry, wet at 25 %: -0.2, -7.3 dB; 50 %: 0, -2.7 dB; 75 %: -12.0, -0.7 dB).
pub fn fx_dry_wet(x: f32) -> (f32, f32) {
    let x = x.clamp(0.0, 1.0);
    let d = if x <= 0.5 { 1.0 } else { (2.0 * (1.0 - x)).powi(2) };
    (d, 1.0 - (1.0 - x) * (1.0 - x))
}
/// D/W law of the other effects (Filter, Gater, Flanger ...), measured on Traktor 4.4.1 (HV-059):
/// the same wet curve, the dry falling as (1 - x)^2 (Filter at 50 %: dry -12 dB; Gater at 50 %:
/// -2.6 dB on noise).
pub fn fx_dry_wet_mix(x: f32) -> (f32, f32) {
    let x = x.clamp(0.0, 1.0);
    ((1.0 - x) * (1.0 - x), 1.0 - (1.0 - x) * (1.0 - x))
}
/// Delay T3 / Ramp Delay FILTER, fitted to Traktor 4.4.1 (HV-059 part 3): fully left a steep
/// low-pass (three poles at 100 Hz and a 2-pole at 360 Hz, Q 2.5) with the output 12 dB up;
/// fully right a one-pole high-pass at 13.5 kHz (6 dB per octave from 31 Hz to 8 kHz).
pub(crate) const T3_LP_MIN_HZ: f32 = 100.0;pub(crate) const T3_LP_Q: f32 = 2.5;pub(crate) const T3_LP_GAIN_DB: f32 = 12.0;pub(crate) const T3_HP_MAX_HZ: f32 = 13500.0;pub(crate) const T3_LOOP_LP_HZ: f32 = 15000.0;/// Delay T3 output level (+1 dB) and Ramp Delay's (-2 dB), from the measured repeats.
pub(crate) const T3_OUT_DB: f32 = 1.0;pub(crate) const RAMP_OUT_DB: f32 = -2.0;/// Tape Delay colour (HV-059 part 3): ln of the high-pass (FILT) and low-pass (SPEED) cutoffs and
/// the gain (dB, over SPEED) at 0 / 50 / 100 %.
pub(crate) const TAPE_HP_LN: [f32; 3] = [4.0943446, 5.010635, 6.3969297];pub(crate) const TAPE_LP_LN: [f32; 3] = [7.6009026, 8.853665, 9.680344];pub(crate) const TAPE_GAIN_DB: [f32; 3] = [8.0, 7.0, 4.0];/// Iceverb COLOR: ln of the band-pass centre at 0 / 50 / 100 % (60 Hz, 680 Hz, 7 kHz).
pub(crate) const ICEVERB_FC_LN: [f32; 3] = [4.0943446, 6.5220928, 8.853665];/// Delay T3 / Ramp Delay RATE, min (long) to max (short) (manual 7878-7882, 8479-8482).
pub const T3_RATES: [f64; 7] = [1.0, 3.0 / 8.0, 1.0 / 4.0, 3.0 / 16.0, 1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0];
/// LFO RATE of Flanger, Phaser and the LFO filters, min to max: Traktor 4.4.1 shows 16 bars at the
/// minimum, 2/4 in the middle and 4/4 after RST (HV-059); the manual lists the same values
/// (7725-7727).
pub const LFO_RATES: [f64; 11] =
    [16.0, 8.0, 4.0, 2.0, 1.0, 2.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 3.0 / 16.0, 1.0 / 8.0, 1.0 / 16.0];
/// Gater RATE: Off, 1/4, 1/8, 1/16, 1/32 (manual 7817-7818); 0 = off.
pub const GATER_RATES: [f64; 5] = [0.0, 1.0 / 4.0, 1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0];
/// Gater STT (stutter) gating time: 3/16 (manual 7824).
pub const GATER_STT: f64 = 3.0 / 16.0;
/// Ramp Delay DURATION (manual 8473-8477).
pub const RAMP_DURATIONS: [f64; 7] = [1.0 / 4.0, 2.0 / 4.0, 1.0, 2.0, 4.0, 8.0, 16.0];
/// Beatmasher 2 LEN, min to max: Traktor 4.4.1 shows 4/4 at the minimum, 1/4 in the middle and 1/32
/// at the maximum (HV-059); the steps in between are estimated.
pub const BM_LENGTHS: [f64; 7] = [1.0, 1.0 / 2.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0];
/// Bouncer SPEED: repeat length in beats (estimated).
pub const BOUNCER_BEATS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 0.0625];
/// Bouncer TRANS range each way, in octaves (measured, HV-059 part 3).
pub const BOUNCER_TRANS_OCT: f64 = 3.0;
/// Bouncer FILTER: octaves the low-pass falls from 20 kHz to full left (115 Hz).
pub(crate) const BOUNCER_FILTER_OCT: f32 = 7.44;/// Bouncer: Traktor's FILTER law and low-pass (HV-059 part 5); false = the v0.5 build.
pub(crate) const BOUNCER_TR: bool = true;/// Bouncer wet gain after the Chamberlin filter.
pub(crate) const BOUNCER_WET: f32 = 1.0;
/// Turntable FX B.SPD: seconds from full speed to a stop (Traktor 4.4.1, HV-059 part 3).
pub fn turntable_brake_s(k: f32) -> f32 {
    knots(k, &[0.0, 0.5, 1.0], &[5f32.ln(), 1.25f32.ln(), 0.15f32.ln()]).exp()
}
/// Turntable FX: the shortest spin-up back to full speed (measured 1.3 s with B.SPD at the maximum).
pub const TURNTABLE_SPINUP_MIN_S: f32 = 1.3;
/// Free-running LFO (FR.R): period from 1/30 s (min) to 30 s (max) (manual 7732-7733).
pub fn free_period(k: f32) -> f64 {
    (1.0 / 30.0) * 900f64.powf(k.clamp(0.0, 1.0) as f64)
}
/// Ring Modulator PITCH: 100 Hz .. 8371 Hz (manual 8262-8263), exponential (estimated).
pub fn ring_hz(k: f32) -> f32 {
    100.0 * (83.71f32).powf(k.clamp(0.0, 1.0))
}
/// Transpose Stretch GRNSZ (GRN on): 333 ms at full left, 5 ms at full right (manual 8338-8345);
/// the curve between is Harvesta's (exponential).
pub fn grain_ms(k: f32) -> f32 {
    333.0 * (5.0f32 / 333.0).powf(k.clamp(0.0, 1.0))
}
/// Transpose Stretch KEY: centre 0, +1 octave at full right, -5 octaves at full left (manual 8349-8353).
pub fn key_semis(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    if k >= 0.5 { (k - 0.5) * 2.0 * 12.0 } else { -(0.5 - k) * 2.0 * 60.0 }
}

/// Pick one of `n` steps from a 0..1 knob, equally distributed over its range.
pub fn step(k: f32, n: usize) -> usize {
    ((k.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1)
}

/// Group-mode rule (each effect's "Group Mode (1-Knob Control)" paragraph): the amount knob's
/// effect on the full parameter set, starting from the given defaults. Returns (knobs, buttons, d/w).
pub fn group_params(kind: FxKind, a: f32, defk: [f32; 3], defb: [bool; 3]) -> ([f32; 3], [bool; 3], f32) {
    let mut k = defk;
    let mut b = defb;
    let mut dw = 1.0;
    let gi = kind.info().group_knob;
    k[gi] = a;
    match kind {
        // "like the RATE knob ... at a medium Feedback value"
        Delay | DelayT3 => k[1] = 0.5,
        // "like the RATE knob ... with Freerun activated"
        Flanger | Phaser => b[1] = true,
        FilterLfo | Filter92Lfo => {
            b[1] = true;
            b[2] = false;
            dw = 0.5;
        }
        // "the effect in DJ mode, like the LP/HP knob"
        Filter | Filter92 => b[1] = true,
        // "The ON button behaves like the BRK button and the knob like the B.SPD knob"
        TurntableFx => b = [true, false, false],
        // "a combination of RAW and PITCH"
        RingMod => k[1] = a,
        // "a combination of the SRTE and the BIT knob"
        DigitalLofi => k[0] = a,
        // "like the ACCL knob": SPEED with the faster tape acceleration (estimated reading)
        TapeDelay => {
            b[1] = true;
            k[1] = 0.5;
        }
        // Traktor 4.4.1 (spec): the group knob drives COLOR, SIZE stays at 0.6 (HV-059)
        Iceverb => k[2] = 0.6,
        // "like the RATE knob ... with a predefined duration of 2 Bars"
        RampDelay => k[1] = sk(3, 7),
        _ => {}
    }
    (k, b, dw)
}

