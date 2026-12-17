//! The effects: FX units 1-4 (Single and Group mode, Insert / Post Fader routing, snapshots,
//! pre-selection) with every effect of the manual's Effect Reference, and the per-channel Mixer FX.
//! Values and their sources are listed in MECHANICS.md, section "Effects (manual Effect Reference)".
//! Effect ids are the original's (EffectsManager::initFXDescriptors, sub_1405a2b10); the Mixer FX
//! table (four-letter codes and ids) is sub_140599660. Where the manual gives a behaviour but no
//! algorithm, a standard DSP method is used and marked "estimated method" in MECHANICS.md.

use std::collections::HashMap;
use std::f32::consts::PI;

use crate::pattern::{PpCtl, PpRt};

/// Decks feeding the FX units (A-D).
pub const NCH: usize = 4;
/// FX units in the original (manual 805: "Traktor offers four FX Units").
pub const NUNITS: usize = 4;
/// Beats per bar: the manual's rates are "fractions of bars" (4/4 = one bar).
const BAR: f64 = 4.0;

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
const fn sk(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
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
    fn additive(self) -> bool {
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

fn bars_label(v: f64) -> String {
    match v {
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
fn beats_label(v: f64) -> String {
    if v >= 1.0 { format!("{}", v as i32) } else { format!("1/{}", (1.0 / v).round() as i32) }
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
const FLANGER_OUT: f32 = 0.75;
const FLANGER_FB_MAX: f32 = 0.6;
const PHASER_FB_MAX: f32 = 0.6;
/// Filter LFO ladder resonance at RES fully right (measured levels, HV-059).
/// Filter LFO (HV-059 part 3): top cutoff, sweep in octaves at full D/RNG, Q and pass-band gain
/// at RES 0 / 50 / 100 %.
const FILTER_LFO_TOP: f32 = 12000.0;
const FILTER_LFO_OCT: f32 = 6.5;
const FILTER_LFO_Q: [f32; 3] = [0.5, 4.0, 8.0];
const FILTER_LFO_GAIN_DB: [f32; 3] = [-0.5, -4.0, -5.0];
/// Reverb wet gain on the tank's output, from the measured levels (HV-059).
const REVERB_WET: f32 = 0.133;
const ICEVERB_WET: f32 = 0.19;
const REVERB_T3_WET: f32 = 0.33;
/// Gater NOISE: RMS of the added hiss (before gating), measured -45 dBFS at 50 % and -21 dBFS at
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
const FILTER_HP: (f32, f32) = (8.0, 22050.0);
const FILTER_LP: (f32, f32) = (10.0, 10000.0);
const FILTER_HP_RES: f32 = 0.8;
/// The Filter's subsonic high-pass (2 poles), fitted to LP fully left (HV-059 part 3).
const FILTER_SUB_HZ: f32 = 20.0;
/// Filter HP near full right: Traktor 4.4.1 passes only the top octave, about 26 dB down (noise
/// -28.9 dB at HP/RES 100 %). Harvesta's HP cannot rise above Nyquist, so the last tenth of the
/// knob also fades the level (HV-059 part 3).
pub fn filter_top_gain(hp: f32) -> f32 {
    10f32.powf(knots(hp, &[0.9, 1.0], &[0.0, FILTER_TOP_DB]) / 20.0)
}
const FILTER_TOP_DB: f32 = -12.9;
const FILTER_LP_RES: f32 = 2.4;
/// Piecewise-linear lookup of `y` over knob points `x` (ascending).
fn knots(k: f32, x: &[f32], y: &[f32]) -> f32 {
    let k = k.clamp(x[0], x[x.len() - 1]);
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
const T3_LP_MIN_HZ: f32 = 100.0;
const T3_LP_Q: f32 = 2.5;
const T3_LP_GAIN_DB: f32 = 12.0;
const T3_HP_MAX_HZ: f32 = 13500.0;
const T3_LOOP_LP_HZ: f32 = 15000.0;
/// Delay T3 output level (+1 dB) and Ramp Delay's (-2 dB), from the measured repeats.
const T3_OUT_DB: f32 = 1.0;
const RAMP_OUT_DB: f32 = -2.0;
/// Tape Delay colour (HV-059 part 3): ln of the high-pass (FILT) and low-pass (SPEED) cutoffs and
/// the gain (dB, over SPEED) at 0 / 50 / 100 %.
const TAPE_HP_LN: [f32; 3] = [4.0943446, 5.010635, 6.3969297];
const TAPE_LP_LN: [f32; 3] = [7.6009026, 8.853665, 9.680344];
const TAPE_GAIN_DB: [f32; 3] = [8.0, 7.0, 4.0];
/// Iceverb COLOR: ln of the band-pass centre at 0 / 50 / 100 % (60 Hz, 680 Hz, 7 kHz).
const ICEVERB_FC_LN: [f32; 3] = [4.0943446, 6.5220928, 8.853665];
/// Delay T3 / Ramp Delay RATE, min (long) to max (short) (manual 7878-7882, 8479-8482).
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
const BOUNCER_FILTER_OCT: f32 = 7.44;
/// Bouncer: Traktor's FILTER law and low-pass (HV-059 part 5); false = the v0.5 build.
const BOUNCER_TR: bool = true;
/// Bouncer wet gain after the Chamberlin filter.
const BOUNCER_WET: f32 = 1.0;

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

// ---- small DSP blocks ---------------------------------------------------------------------------

/// Master clock seen by the effects: tempo and the running beat position (the tempo master's
/// beat grid, so synced effects follow the track).
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub bpm: f64,
    pub beat: f64,
    pub sr: f32,
}
impl Clock {
    pub fn beat_frames(&self) -> f64 {
        60.0 / self.bpm.clamp(30.0, 300.0) * self.sr as f64
    }
    fn bar_frames(&self) -> f64 {
        self.beat_frames() * BAR
    }
}

/// One-pole low-pass; `a` from `onepole_a`.
#[inline]
fn lp1(s: &mut f32, x: f32, a: f32) -> f32 {
    *s += a * (x - *s);
    *s
}
/// Zero-delay (bilinear) one-pole low-pass; unlike `lp1` it reaches nothing at Nyquist, so the
/// matching high-pass (`x - lp`) keeps its top octave at high cutoffs.
#[inline]
fn tpt_lp1(s: &mut f32, x: f32, fc: f32, sr: f32) -> f32 {
    let g = (PI * (fc / sr).clamp(1e-6, 0.49)).tan();
    let v = (x - *s) * g / (1.0 + g);
    let lp = v + *s;
    *s = lp + v;
    lp
}
#[inline]
fn onepole_a(fc: f32, sr: f32) -> f32 {
    1.0 - (-2.0 * PI * (fc / sr).clamp(1e-6, 0.49)).exp()
}

/// Topology-preserving state-variable filter (one channel). Returns (low, band, high).
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}
impl Svf {
    #[inline]
    fn tick(&mut self, x: f32, fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            *self = Svf::default();
        }
        (v2, v1, x - k * v1 - v2)
    }
}

/// 4-pole ladder (low-pass or high-pass) with resonance (0..~3.8) and soft-clipped feedback.
/// Estimated method for the manual's "ladder filter architecture".
#[derive(Clone, Copy, Default)]
struct Ladder {
    s: [f32; 4],
    y: f32,
}
impl Ladder {
    #[inline]
    fn tick(&mut self, x: f32, fc: f32, res: f32, sr: f32, high: bool) -> f32 {
        let g = (PI * (fc / sr).clamp(1e-5, 0.45)).tan();
        let gg = g / (1.0 + g);
        // resonance compensation keeps the pass band level as resonance rises
        let u = (x - res * self.y).tanh() * (1.0 + res * 0.5);
        let mut v_in = u;
        for st in self.s.iter_mut() {
            let v = gg * (v_in - *st);
            let lp = v + *st;
            *st = lp + v;
            v_in = if high { v_in - lp } else { lp };
        }
        self.y = v_in;
        if !self.y.is_finite() {
            *self = Ladder::default();
        }
        v_in
    }
}

/// Band-pass of the Delay's loop: two one-pole high-passes and four one-pole low-passes (the
/// shape fitted to Traktor's measured repeats, HV-059).
#[derive(Clone, Copy, Default)]
struct DelayFilter {
    hp: [f32; 2],
    lp: [f32; 4],
}
impl DelayFilter {
    #[inline]
    fn tick(&mut self, x: f32, ah: f32, al: f32) -> f32 {
        let mut v = x;
        for s in self.hp.iter_mut() {
            let lo = lp1(s, v, ah);
            v -= lo;
        }
        for s in self.lp.iter_mut() {
            v = lp1(s, v, al);
        }
        if !v.is_finite() {
            *self = DelayFilter::default();
            return 0.0;
        }
        v
    }
}

/// Stereo history buffer with fractional reads.
struct Ring {
    buf: Vec<[f32; 2]>,
    w: usize,
}
impl Ring {
    fn new(frames: usize) -> Self {
        Ring { buf: vec![[0.0; 2]; frames.max(4)], w: 0 }
    }
    fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    fn push(&mut self, x: [f32; 2]) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) % self.buf.len();
    }
    /// `back` frames before the newest sample (1 = newest).
    #[inline]
    fn read_ch(&self, ch: usize, back: f32) -> f32 {
        let n = self.buf.len();
        let back = back.clamp(1.0, (n - 2) as f32);
        let p = self.w as f32 - back + n as f32;
        let i = p.floor() as usize;
        let fr = p - p.floor();
        let a = self.buf[i % n][ch];
        let b = self.buf[(i + 1) % n][ch];
        a + (b - a) * fr
    }
    #[inline]
    fn read(&self, back: f32) -> [f32; 2] {
        [self.read_ch(0, back), self.read_ch(1, back)]
    }
}

/// Read a captured loop of `len` frames at a fractional, wrapping position.
#[inline]
fn rd_loop(buf: &[[f32; 2]], len: usize, pos: f64) -> [f32; 2] {
    let len = len.clamp(1, buf.len());
    let p = pos.rem_euclid(len as f64);
    let i = p as usize % len;
    let f = (p - p.floor()) as f32;
    let a = buf[i];
    let b = buf[(i + 1) % len];
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// Delay tap that crossfades to a new time instead of jumping, so rate changes do not crackle
/// (manual: "The effect rate can be switched during operation without any crackles").
#[derive(Clone, Copy)]
struct XTap {
    cur: f32,
    next: f32,
    x: f32,
}
impl Default for XTap {
    fn default() -> Self {
        XTap { cur: 1.0, next: 1.0, x: 1.0 }
    }
}
impl XTap {
    #[inline]
    fn read(&mut self, ring: &Ring, ch: usize, target: f32, inc: f32) -> f32 {
        if self.next <= 1.0 && self.x >= 1.0 {
            // a fresh tap starts at its time (no fade from a one-sample delay, which would let
            // the dry signal through for the first 30 ms)
            self.cur = target;
            self.next = target;
        }
        if (target - self.next).abs() > 0.5 && self.x >= 1.0 {
            self.cur = self.next;
            self.next = target;
            self.x = 0.0;
        }
        let b = ring.read_ch(ch, self.next);
        if self.x >= 1.0 {
            return b;
        }
        let a = ring.read_ch(ch, self.cur);
        self.x = (self.x + inc).min(1.0);
        a + (b - a) * self.x
    }
}

/// Comb filter with a scalable length (fractional read) and damping, for the reverbs.
struct Comb {
    buf: Vec<f32>,
    w: usize,
    base: f32,
    filt: f32,
}
impl Comb {
    #[inline]
    fn tick(&mut self, x: f32, scale: f32, fb: f32, damp: f32) -> f32 {
        let n = self.buf.len();
        let d = (self.base * scale).clamp(2.0, (n - 2) as f32);
        let p = self.w as f32 - d + n as f32;
        let i = p.floor() as usize;
        let fr = p - p.floor();
        let y = self.buf[i % n] + (self.buf[(i + 1) % n] - self.buf[i % n]) * fr;
        self.filt = y * (1.0 - damp) + self.filt * damp;
        self.buf[self.w] = (x + self.filt * fb).clamp(-4.0, 4.0);
        self.w = (self.w + 1) % n;
        y
    }
}
struct Allpass {
    buf: Vec<f32>,
    w: usize,
}
impl Allpass {
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.w];
        self.buf[self.w] = x + b * 0.5;
        self.w = (self.w + 1) % self.buf.len();
        b - x
    }
}
/// Reverb tank after Traktor 4.4.1's Metaverb (HV-059 part 5; algorithm from the static analysis
/// in reference/parity/rea/fx-algorithms.md, own implementation): per channel one feedback loop of
/// three Gerzon allpasses and a plain delay, all four lines modulated by a parabolic LFO and read
/// with 4-point Hermite, with a low shelf (HP knob) and a high shelf (LP knob) inside the loop.
/// All buffers are allocated in `new`; `tick` neither locks nor allocates.
struct Meta {
    buf: [Vec<f32>; 8],
    mask: usize,
    w: usize,
    osc: [f32; 4],
    inc: f32,
    /// smoothed: base L, base R (samples), depth factor, input scale, allpass k, decay a0, HP shelf m,
    /// LP shelf m, HP tone g/(1+g), LP tone g/(1+g)
    cur: [f32; 10],
    tgt: [f32; 10],
    blk: u32,
    fb: [f32; 2],
    w4: [f32; 2],
    z: [f32; 2],
    s_hp: [f32; 2],
    s_lp: [f32; 2],
    alpha: f32,
}
const META_MULT: [f32; 4] = [0.506394, 0.803851, 1.0, 1.498307];
const META_OFF: [f32; 8] = [0.0, 0.125, 0.5, 0.625, 0.25, 0.375, 0.75, 0.875];
impl Meta {
    fn new(sr: f32) -> Self {
        let n = ((6000.0 * sr / 44100.0) as usize).next_power_of_two();
        Meta {
            buf: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            osc: [0.0; 4],
            inc: 1.515_151_5 / sr,
            cur: [0.0; 10],
            tgt: [0.0; 10],
            blk: 0,
            fb: [0.0; 2],
            w4: [0.0; 2],
            z: [0.0; 2],
            s_hp: [0.0; 2],
            s_lp: [0.0; 2],
            alpha: 1.0 - (-32.0 / (0.05 * sr)).exp(),
        }
    }
    /// Targets from the knobs (SIZE, HP, LP), after Traktor's laws.
    fn set(&mut self, size: f32, hp: f32, lp: f32, sr: f32, jump: bool) {
        let p = size.clamp(0.0, 1.0);
        let sz = (0.69 * p + 0.31) * p;
        let u = p * (2.0 - p);
        let mut e = 0.5314 + 4.0 / 3.0 * sz;
        if sz < 0.2 {
            e -= 25.0 * (0.2 - sz) * (0.2 - sz);
        }
        let bl = 0.014_954_35 * sr * 2f32.powf(e);
        let br = bl * 2f32.powf((2.0 * u + 1.0) / 12.0);
        let k = if sz >= 0.2 {
            -0.5 - sz / 24.0
        } else {
            let d = 0.2 - sz;
            5.0 * d * d - 0.5 + sz.max(1e-4) * (0.416_666_67 * d * d - 0.041_666_67)
        };
        let a0 = 2f32.powf(3.0314 - 8.0 * sz) / sr;
        let mh = 10f32.powf(-0.9 * hp) - 1.0;
        let fh = 82.41 * 2f32.powf(3.494_87 * hp);
        let q = 1.0 - lp;
        let ml = 10f32.powf(-0.6 * q * (2.0 - q)) - 1.0;
        let fl = 2f32.powf(13.0313 - 2.8333 * q - 0.99658 * q * (2.0 - q));
        let gt = |f: f32| {
            let g = (PI * (f / sr).clamp(1e-6, 0.49)).tan();
            g / (1.0 + g)
        };
        self.tgt = [bl, br, u + 0.3, 0.9 - 0.4 * sz * sz, k, a0, mh, ml, gt(fh), gt(fl)];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    fn read(&self, line: usize, d: f32) -> f32 {
        let d = d.max(3.0);
        let i = d as usize;
        let t = 1.0 - (d - i as f32);
        let b = &self.buf[line];
        let m = self.mask;
        let s = |n: usize| b[(self.w + m + 1 - n) & m];
        let (ym, y0, y1, y2) = (s(i + 2), s(i + 1), s(i), s(i - 1));
        let c1 = 0.5 * (y1 - ym);
        let c2 = ym - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym) + 1.5 * (y0 - y1);
        ((c3 * t + c2) * t + c1) * t + y0
    }
    #[inline]
    fn tick(&mut self, x: [f32; 2], sr: f32) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..10 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let (k, depth) = (c[4], sr * c[2] * 0.0005);
        for o in self.osc.iter_mut() {
            *o += self.inc;
            if *o >= 0.5 {
                *o -= 1.0;
            }
        }
        let sinp = |a: f32| {
            let a = a - a.round();
            8.0 * a - 16.0 * a * a.abs()
        };
        let mut pos = [0.0f32; 8];
        for l in 0..8 {
            // lines: 0/1 allpass A (L/R), 2/3 allpass C, 4/5 allpass B, 6/7 delay D
            let ch = l & 1;
            let role = match l >> 1 {
                0 => 0,
                1 => 2,
                2 => 1,
                _ => 3,
            };
            let base = if ch == 0 { c[0] } else { c[1] } * META_MULT[role];
            pos[l] = base + (1.0 + sinp(self.osc[l & 3] + META_OFF[l])) * depth + 1.0;
        }
        let mut tap = [0.0f32; 8];
        for l in 0..8 {
            tap[l] = self.read(l, pos[l]);
        }
        let mut out = [0.0f32; 2];
        let mut wr = [0.0f32; 8];
        for ch in 0..2 {
            let xin = x[ch] * c[3] + self.fb[ch];
            let lo = {
                let v = (xin - self.s_hp[ch]) * c[8];
                let l = v + self.s_hp[ch];
                self.s_hp[ch] = l + v;
                l
            };
            let y = xin + c[6] * lo;
            // the low-pass shelf reads the high-pass output of the previous sample
            let yz = self.z[ch];
            self.z[ch] = y;
            let lo2 = {
                let v = (yz - self.s_lp[ch]) * c[9];
                let l = v + self.s_lp[ch];
                self.s_lp[ch] = l + v;
                l
            };
            let z = yz + c[7] * (yz - lo2);
            let v0 = tap[ch] - k * z;
            wr[ch] = k * v0 + z;
            let w4 = tap[4 + ch] - k * v0;
            wr[4 + ch] = k * w4 + v0;
            let v2 = tap[2 + ch] - k * self.w4[ch];
            wr[2 + ch] = k * v2 + self.w4[ch];
            self.w4[ch] = w4;
            wr[6 + ch] = v2;
            let db = (c[5] * -60.0 * pos[6 + ch]).max(-144.0);
            self.fb[ch] = (10f32.powf(db / 20.0) * tap[6 + ch]).clamp(-8.0, 8.0);
            out[ch] = v2;
        }
        for l in 0..8 {
            self.buf[l][self.w] = wr[l].clamp(-8.0, 8.0);
        }
        self.w = (self.w + 1) & self.mask;
        out
    }
}
/// Reverb tank: the Traktor Metaverb-style tank (above). Band error vs the 8 Nov Traktor bands at SIZE 0/50/100: 0.2 / 0.4 / 0.2 dB (comb tank 4.5 / 2.2 / 2.5). false = the comb tank of v0.5.
const REVERB_META: bool = true;
/// Reverb wet gain over SIZE 0 / 50 / 100 % (dB) for the Metaverb-style tank, fitted to the 8 Nov bands.
const META_WET_DB: [f32; 3] = [-0.9, -0.8, -0.3];
#[cfg(test)]
thread_local! {
    pub static META_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Ramp Delay after Traktor 4.4.1 (HV-059 part 5; algorithm from reference/parity/rea/fx-algorithms.md
/// part B, own implementation): two delay lines whose time glides linearly between rates over
/// DURATION, a feedback loop of a one-pole high-pass, a one-pole low-pass and a soft clip, and
/// 25 ms gain ramps. Allocation-free after `new`.
struct RampZ {
    buf: [Vec<f32>; 2],
    mask: usize,
    w: usize,
    /// delay multiplier (units of 1/32 note): current, ramp start, ramp delta, ramp progress, target
    mult: f32,
    m0: f32,
    dm: f32,
    prog: f32,
    tgt: f32,
    /// smoothed unit length (samples)
    u: f32,
    /// gains: input, feedback; filter cutoffs (Hz) high-pass, low-pass
    gin: f32,
    gfb: f32,
    fh: f32,
    fl: f32,
    /// filter state per channel: previous input, hp out, lp out; previous soft-clipped output
    xp: [f32; 2],
    hp: [f32; 2],
    lp: [f32; 2],
    sp: [f32; 2],
    coef: [f32; 4],
    n: u32,
    frz_count: u32,
    frozen: bool,
    fresh: bool,
}
const RAMP_MULT: [f32; 7] = [32.0, 12.0, 8.0, 6.0, 4.0, 2.0, 1.0];
const RAMP_DURMULT: [f32; 7] = [8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
impl RampZ {
    fn new() -> Self {
        let n = 262144usize;
        RampZ {
            buf: [vec![0.0; n], vec![0.0; n]],
            mask: n - 1,
            w: 0,
            mult: 0.0,
            m0: 0.0,
            dm: 0.0,
            prog: 1.0,
            tgt: 0.0,
            u: 0.0,
            gin: 0.0,
            gfb: 0.0,
            fh: 16.4,
            fl: 14000.0,
            xp: [0.0; 2],
            hp: [0.0; 2],
            lp: [0.0; 2],
            sp: [0.0; 2],
            coef: [0.0; 4],
            n: 0,
            frz_count: 0,
            frozen: false,
            fresh: true,
        }
    }
    #[inline]
    fn tick(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = c.sr;
        let bps = (c.bpm / 60.0).max(0.01) as f32;
        let u_t = (0.125 / bps * sr).round();
        let rate_x = p.k[2];
        let tgt = RAMP_MULT[step(rate_x, 7)];
        let durm = RAMP_DURMULT[step(p.k[1], 7)];
        if self.fresh {
            self.fresh = false;
            self.u = u_t;
            self.mult = tgt;
            self.m0 = tgt;
            self.dm = 0.0;
            self.prog = 1.0;
            self.tgt = tgt;
            self.gin = 0.0;
            self.gfb = 0.0;
        }
        if (tgt - self.tgt).abs() > 0.5 {
            self.m0 = self.mult;
            self.dm = tgt - self.mult;
            self.prog = 0.0;
            self.tgt = tgt;
        }
        // 50 ms half-life smoothing of the unit length
        self.u += (u_t - self.u) * (std::f32::consts::LN_2 / (0.05 * sr).max(1.0));
        if self.prog < 1.0 {
            self.prog = (self.prog + 1.0 / (durm * self.u).max(1.0)).min(1.0);
            self.mult = self.m0 + self.dm * self.prog;
        } else {
            self.mult = self.tgt;
        }
        let d = (self.mult * self.u).clamp(0.0, 262142.0);
        // targets
        let fbp = p.b[1];
        let q = (rate_x - 0.4).max(0.0) * 1.666_666_6;
        let mut gin_t = if fbp { 0.7 - 0.2 * q * q } else { 0.9 };
        let mut gfb_t = if fbp { 0.9449 } else { 0.52 };
        if p.b[0] {
            if !self.frozen {
                self.frz_count += 1;
                if self.frz_count as f32 >= d.round() - 1.0 {
                    self.frozen = true;
                }
            }
        } else {
            self.frozen = false;
            self.frz_count = 0;
        }
        if self.frozen {
            gin_t = 0.0;
            gfb_t = 1.0;
        }
        let ra = 1.0 / (0.025 * sr);
        self.gin += (gin_t - self.gin).clamp(-ra, ra);
        self.gfb += (gfb_t - self.gfb).clamp(-ra, ra);
        // filter cutoffs, 25 ms ramps, coefficients every 5 samples
        if self.n % 5 == 0 {
            let f = p.k[0];
            let pos = (4.0 * f).clamp(0.0, 3.999);
            let i0 = pos.floor() as usize;
            let fr = pos - i0 as f32;
            let lpn = [12.0f32, 83.0, 130.0, 130.0, 130.0];
            let hpn = [12.0f32, 12.0, 12.0, 60.0, 130.0];
            let hz = |t: &[f32; 5]| {
                let note = t[i0] * (1.0 - fr) + t[i0 + 1] * fr;
                (8.17742 * 2f32.powf(note * 0.083_329_2)).clamp(sr * 4.069e-5, sr * 0.470_588_2)
            };
            let (lt, ht) = (hz(&lpn), hz(&hpn));
            let rb = 5.0 / (0.025 * sr);
            // exponential approach, about 25 ms
            self.fh += (ht - self.fh) * (rb * 4.0).min(1.0);
            self.fl += (lt - self.fl) * (rb * 4.0).min(1.0);
            let gh = (PI * self.fh / sr).tan();
            let gl = (PI * self.fl / sr).tan();
            let (ch, cl) = (1.0 / (1.0 + gh), 1.0 / (1.0 + gl));
            self.coef = [ch, (1.0 - gh) * ch, cl * gl, (1.0 - gl) * cl];
        }
        self.n = self.n.wrapping_add(1);
        let m = self.mask;
        let dd = d.max(2.0) + 1.0;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            self.buf[ch][self.w] = x[ch] * self.gin + self.sp[ch] * self.gfb;
        }
        self.w = (self.w + 1) & m;
        for ch in 0..2 {
            let r = hermite_ring(&self.buf[ch], m, self.w, dd);
            let hp_prev = self.hp[ch];
            let hp = self.coef[0] * (r - self.xp[ch]) + self.coef[1] * hp_prev + 1e-18;
            self.xp[ch] = r;
            self.hp[ch] = hp;
            let lp = self.coef[2] * (hp + hp_prev) + self.coef[3] * self.lp[ch];
            self.lp[ch] = lp;
            let z = lp.clamp(-512.0, 512.0);
            let s = (1.0 - z.abs() / 1024.0) * z;
            self.sp[ch] = s;
            out[ch] = s;
        }
        out
    }
}
/// Preferences > Effects > "A/B (temporary)": the Traktor-algorithm ports of Ramp Delay / Tape Delay,
/// live, saved with the settings (fx_port_ramp / fx_port_tape). Removed once one version is chosen.
pub static PORT_RAMP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static PORT_TAPE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// By-ear comparison switch for the spec ports: `HARVESTA_FX_RAMP_TR=1` / `HARVESTA_FX_TAPE_TR=1`
/// turn the Traktor-algorithm Ramp Delay / Tape Delay on (0 off), read when an effect is created.
fn env_flag(name: &str, default: bool) -> bool {
    match std::env::var_os(name) {
        Some(v) if v == "1" => true,
        Some(v) if v == "0" => false,
        _ => default,
    }
}
/// Ramp Delay tank switch and wet gain trim (dB) found against the 8 Nov bands.
const RAMP_TR: bool = false;
const RAMP_WET_DB: f32 = 0.0;

/// 4-point Hermite (Catmull-Rom) read of a ring buffer `d` samples behind the next write.
#[inline]
fn hermite_ring(b: &[f32], mask: usize, w: usize, d: f32) -> f32 {
    let d = d.max(3.0);
    let i = d as usize;
    let t = 1.0 - (d - i as f32);
    let s = |n: usize| b[(w + mask + 1 - n) & mask];
    let (ym, y0, y1, y2) = (s(i + 2), s(i + 1), s(i), s(i - 1));
    let c1 = 0.5 * (y1 - ym);
    let c2 = ym - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
    let c3 = 0.5 * (y2 - ym) + 1.5 * (y0 - y1);
    ((c3 * t + c2) * t + c1) * t + y0
}
/// Reverb T3 tank after Traktor 4.4.1's T3Reverb (HV-059 part 5; algorithm from
/// reference/parity/rea/fx-algorithms.md, own implementation): three Schroeder allpasses (0.8) per
/// channel, a low-pass shelf and a high-pass shelf, and a modulated delay whose output feeds the
/// other channel. Allocation-free after `new`.
struct MetaT3 {
    ap: [Vec<f32>; 6],
    md: [Vec<f32>; 2],
    mask: usize,
    w: usize,
    phi: f32,
    /// smoothed: AP delays (6, samples), mod bases a/b (samples), gains a/b, K_A, G_A, K_B, G_B
    cur: [f32; 14],
    tgt: [f32; 14],
    blk: u32,
    alpha: f32,
    fb: [f32; 2],
    sa: [f32; 4],
    sb: [f32; 4],
    ya_prev: [f32; 2],
}
impl MetaT3 {
    fn new(sr: f32) -> Self {
        let n = ((0.25 * sr) as usize).next_power_of_two();
        MetaT3 {
            ap: std::array::from_fn(|_| vec![0.0; n]),
            md: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            phi: 0.0,
            cur: [0.0; 14],
            tgt: [0.0; 14],
            blk: 0,
            alpha: 1.0 - (-32.0 / (0.04 * sr)).exp(),
            fb: [0.0; 2],
            sa: [0.0; 4],
            sb: [0.0; 4],
            ya_prev: [0.0; 2],
        }
    }
    fn set(&mut self, size: f32, lp: f32, hp: f32, sr: f32, jump: bool) {
        let x = size.clamp(0.0, 1.0);
        let u = (1.0 - x) * 24.0;
        let f = |s: f32| 13.75 * 2f32.powf(s / 12.0);
        let ap = |o: f32| sr / f(u + o);
        let (ta, tb) = (1.0 / f(u - 1.5), 1.0 / f(u + 1.5));
        let rt60 = 10f32.powf(T3_RT_SLOPE * x + T3_RT_OFF);
        let gain = |t: f32| 10f32.powf((-60.0 * t / rt60).max(-144.0) / 20.0);
        let tanp = |fc: f32| (PI * (fc / sr).clamp(4.069e-5, 0.4705882)).tan();
        let fl = 8.1758 * 2f32.powf((60.0 + 70.0 * lp) / 12.0);
        let gl = 2f32.powf(-(1.0 - lp) * (1.0 - lp) * 119.5894 / 60.0);
        let fh = 8.1758 * 2f32.powf((40.0 + 32.0 * hp) / 12.0);
        let gh = 2f32.powf(-3.98631 * hp * hp);
        // AP order: stage 1 chB, chA; stage 2 chB, chA; stage 3 chB, chA
        self.tgt = [
            ap(7.5), ap(10.5), ap(4.5), ap(7.5), ap(1.5), ap(4.5),
            ta * sr, tb * sr, gain(ta), gain(tb),
            tanp(fl), gl, tanp(fh), gh,
        ];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    fn tick(&mut self, x: [f32; 2], sr: f32) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..14 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let m = self.mask;
        // lane 0 = channel B (second buffer, right), lane 1 = channel A (left)
        let inb = x[1] + self.fb[1];
        let ina = x[0] + self.fb[0];
        let ins = [inb, ina];
        let mut y3 = [0.0f32; 2];
        for ch in 0..2 {
            let mut v = ins[ch];
            for st in 0..3 {
                let line = st * 2 + ch;
                let d = c[line].round().max(1.0) as usize;
                let z = self.ap[line][(self.w + m + 1 - d) & m];
                let y = 0.8 * v + z;
                self.ap[line][self.w] = v - 0.8 * y;
                v = y;
            }
            y3[ch] = v;
        }
        let (ka, ga, kb, gb) = (c[10], c[11], c[12], c[13]);
        let mut yb = [0.0f32; 2];
        for ch in 0..2 {
            let a = (1.0 - ka) / (1.0 + ka);
            let s0 = self.sa[ch];
            let s = y3[ch] + a * s0;
            self.sa[ch] = s;
            let ya = ((ga + ka) * s - (ga - ka) * s0) / (1.0 + ka);
            // the high-pass shelf reads the previous sample's low-pass shelf output
            let a2 = (1.0 - kb) / (1.0 + kb);
            let s0b = self.sb[ch];
            let sb = self.ya_prev[ch] + a2 * s0b;
            self.sb[ch] = sb;
            yb[ch] = ((1.0 + kb * gb) * sb + (kb * gb - 1.0) * s0b) / (1.0 + kb);
            self.ya_prev[ch] = ya;
        }
        // modulated delays: line a reads channel B's output, line b channel A's
        let tri = |p: f32| (0.008 - 0.016 * p.abs()) * p;
        self.phi += 0.5 / sr;
        if self.phi >= 0.5 {
            self.phi -= 1.0;
        }
        let p2 = {
            let q = self.phi + 0.333;
            q - q.round()
        };
        let da = (tri(self.phi) * sr + c[6]).clamp(3.0, (m - 4) as f32);
        let db = (tri(p2) * sr + c[7]).clamp(3.0, (m - 4) as f32);
        self.md[0][self.w] = yb[0];
        self.md[1][self.w] = yb[1];
        self.w = (self.w + 1) & m;
        // write happened first here, so the read is one sample shorter than Traktor's (read before write)
        let ra = hermite_ring(&self.md[0], m, self.w, da);
        let rb = hermite_ring(&self.md[1], m, self.w, db);
        self.fb = [(c[8] * ra).clamp(-8.0, 8.0), (c[9] * rb).clamp(-8.0, 8.0)];
        // fb[0] feeds channel A (left) from line a, fb[1] feeds channel B from line b
        [yb[1], yb[0]]
    }
}
/// RT60 law of Reverb T3: 10^(slope x + offset) s with x = SIZE (the spec's 3.6 / -1.8; fitted).
const T3_RT_SLOPE: f32 = 3.6;
const T3_RT_OFF: f32 = -1.8;
/// Reverb T3 tank switch and wet gain over SIZE 0 / 50 / 100 % (dB).
const REVERB_T3_META: bool = true;
const META_T3_WET_DB: [f32; 3] = [-0.3, -0.1, -0.2];
#[cfg(test)]
thread_local! {
    pub static META_T3_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Iceverb after Traktor 4.4.1 (HV-059 part 5; algorithm from reference/parity/rea/fx-algorithms.md,
/// own implementation): two RBJ band-passes in series (COLOR 78 Hz .. 6.6 kHz, Q 0.56 .. 5 from ICING)
/// into six allpasses (0.5) and a delay, with feedback 0.2 .. 0.86 (ICING) around the last four
/// sections and the delay. Allocation-free after `new`.
struct Ice {
    buf: [Vec<f32>; 7],
    mask: usize,
    w: usize,
    /// smoothed: input gain, band-pass omega, alpha scale, feedback, G-line units, samples per unit, wet comp
    cur: [f32; 7],
    tgt: [f32; 7],
    blk: u32,
    alpha: f32,
    s: [f32; 6],
    gtap: f32,
    /// band-pass biquad state: x1, x2, y1, y2 per stage
    bp: [[f32; 4]; 2],
}
/// Level compensation over pitch 36 .. 118 (the spec's float table G), one value per step.
const ICE_G: &[f32] = &[
    0.4938, 0.5003, 0.5071, 0.5143, 0.5219, 0.5299, 0.5382, 0.547, 0.5561, 0.5657, 0.5756, 0.5859, 0.5967, 0.6078, 0.6193,
    0.6313, 0.6436, 0.6564, 0.6696, 0.6832, 0.6972, 0.7116, 0.7264, 0.7417, 0.7573, 0.7734, 0.7899, 0.8069, 0.8242, 0.842,
    0.8602, 0.8789, 0.8979, 0.9174, 0.9374, 0.9578, 0.9786, 0.9998, 0.9997, 0.9997, 0.9996, 0.9996, 0.9995, 0.9995, 0.9994,
    0.9994, 0.9993, 0.9992, 0.9991, 0.9999, 0.9999, 0.9999, 0.9999, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    1.0, 1.0, 1.0, 1.0, 0.9868, 0.9744, 0.9629, 0.9521, 0.9422, 0.933, 0.9246, 0.91, 0.90, 0.89, 0.88, 0.87, 0.86,
];
impl Ice {
    fn new(sr: f32) -> Self {
        let n = ((0.4 * sr) as usize).next_power_of_two();
        Ice {
            buf: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            cur: [0.0; 7],
            tgt: [0.0; 7],
            blk: 0,
            alpha: 1.0 - (-32.0 / (0.025 * sr)).exp(),
            s: [0.0; 6],
            gtap: 0.0,
            bp: [[0.0; 4]; 2],
        }
    }
    fn set(&mut self, size: f32, color: f32, icing: f32, frz: bool, sr: f32, jump: bool) {
        let hz = 2f32.powf((1576.8816 + 385.0 * color) / 60.0 - 20.0).clamp(sr * 4.069e-5, sr * 0.470_588);
        let pitch = 39.0 + 77.0 * color;
        let fi = (pitch - 36.0).clamp(0.0, ICE_G.len() as f32 - 1.001);
        let i = fi as usize;
        let g = ICE_G[i] + (ICE_G[i + 1] - ICE_G[i]) * (fi - i as f32);
        let t = icing * icing;
        let extra = if t > 0.8 { (t - 0.8) * (t - 0.8) * 16.5 } else { 0.0 };
        let fb = if frz { 0.99 } else { 0.2 + 0.66 * icing * (2.0 - icing) };
        self.tgt = [
            if frz { 0.0 } else { 0.509_994_9 },
            hz * 2.0 * PI / sr,
            0.9 - 0.8 * icing,
            fb,
            12.0 + 98.0 * size * (2.0 - size),
            (0.1 + 0.9 * size) * sr * 0.001,
            g * (1.333 + extra),
        ];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    fn tick(&mut self, x: [f32; 2]) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..7 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let m = self.mask;
        // band-passes: RBJ constant 0 dB peak gain, same coefficients in both stages
        let (sn, cs) = c[1].sin_cos();
        let al = sn * c[2];
        let r = 1.0 / (1.0 + al);
        let (b0, a1, a2) = (al * r, 2.0 * cs * r, (al - 1.0) * r);
        let mut v = (x[0] + x[1]) * c[0];
        for st in &mut self.bp {
            let y = b0 * v - b0 * st[1] + a1 * st[2] + a2 * st[3] + 1e-24;
            st[1] = st[0];
            st[0] = v;
            st[3] = st[2];
            st[2] = y;
            v = y;
        }
        let u = c[5];
        let d = |units: f32| ((units * u).round().max(1.0) as usize).min(m - 2);
        // sections: (buffer, delay units); the feedback enters after section 1
        let units = [27.0f32, 8.0, 78.0, 27.0, 13.0, 29.0];
        let mut inp = v;
        let mut taps = [0usize; 6];
        let mut out4 = 0.0;
        for (i, un) in units.iter().enumerate() {
            if i == 2 {
                inp += c[3] * self.gtap;
            }
            let a = 0.5 * inp + self.s[i] + 1e-24;
            self.buf[i][self.w] = inp - 0.5 * a;
            taps[i] = (self.w + m + 1 - d(*un)) & m;
            inp = a;
            if i == 4 {
                out4 = a;
            }
        }
        self.buf[6][self.w] = inp;
        let gd = ((c[4] * u).round().max(1.0) as usize).min(m - 2);
        let gt = self.buf[6][(self.w + m + 1 - gd) & m];
        for i in 0..6 {
            self.s[i] = self.buf[i][taps[i]];
        }
        self.gtap = gt;
        self.w = (self.w + 1) & m;
        [c[6] * out4, c[6] * gt * 1.2]
    }
}
/// Iceverb tank switch (false = the v0.5 build) and wet gain trim (dB) found against the 8 Nov bands.
const ICEVERB_META: bool = true;
const ICE_WET_DB: [f32; 3] = [-2.8, -0.8, 0.0];
#[cfg(test)]
thread_local! {
    pub static ICE_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Phaser after Traktor 4.4.1's PhaserLFO (HV-059 part 5; algorithm from
/// reference/parity/rea/fx-algorithms.md, own implementation): four identical 2nd-order allpasses per
/// channel swept in log frequency by a shaped triangle, a positive feedback loop with a low-pass and
/// a first-order allpass, and a soft clip in front of the chain. No allocation, no locks.
#[derive(Clone, Copy, Default)]
struct PhZ {
    /// per channel, per stage: x1, x2, y1, y2
    bq: [[[f32; 4]; 4]; 2],
    lp: [f32; 2],
    ap_in: [f32; 2],
    ap_out: [f32; 2],
    q: [f32; 2],
    /// coefficients a, b per channel, refreshed every 8 samples
    ab: [[f32; 2]; 2],
    n: u32,
}
/// Level compensation of the Phaser over k * 10 (the spec's table).
const PHASER_QQ: [f32; 11] = [16.0, 7.0, 3.3, 2.2, 1.66, 1.22, 1.0, 0.84, 0.71, 0.46, 0.42];
/// Phaser tank switch: false = the v0.5 6-pole phaser.
const PHASER_TR: bool = true;
/// Tape Delay after Traktor 4.4.1 (HV-059 part 5; algorithm and saturation table from
/// reference/parity/rea/fx-algorithms.md, own implementation): tape echo of 60-240 ms (SPEED), loss
/// low-pass, saturating record path with two high-passes and a 2-pole low-pass, tilt EQ (FILT) on the
/// output only. State of one instance; no allocation.
#[derive(Clone, Copy, Default)]
struct TapeZ {
    in_lp: [f32; 2],
    echo_lp: [f32; 2],
    y_prev: [f32; 2],
    h1: [f32; 2],
    h2: [f32; 2],
    s1: [f32; 2],
    s2: [f32; 2],
    o1: [f32; 2],
    o2: [f32; 2],
    lim: f32,
    v: f32,
}
const TAPE_SAT: [f32; 256] = [
    -0.99727, -0.99727, -0.99725, -0.9972, -0.99713, -0.99703, -0.99691, -0.99677,
    -0.9966, -0.99641, -0.99619, -0.99595, -0.99569, -0.9954, -0.99508, -0.99475,
    -0.99439, -0.994, -0.9936, -0.99316, -0.99271, -0.99223, -0.99172, -0.99119,
    -0.99064, -0.99006, -0.98946, -0.98884, -0.98819, -0.98752, -0.9868, -0.98605,
    -0.98525, -0.98442, -0.98356, -0.98268, -0.9818, -0.98092, -0.98006, -0.97921,
    -0.97839, -0.97759, -0.97681, -0.97604, -0.97526, -0.97448, -0.97368, -0.97285,
    -0.97198, -0.97108, -0.97015, -0.96918, -0.96818, -0.96717, -0.96616, -0.96516,
    -0.96419, -0.96325, -0.96236, -0.96153, -0.96076, -0.96006, -0.95942, -0.95883,
    -0.95828, -0.95776, -0.95725, -0.95671, -0.95614, -0.9555, -0.95477, -0.95392,
    -0.95294, -0.95181, -0.9505, -0.94901, -0.94733, -0.94545, -0.94338, -0.9411,
    -0.93862, -0.93595, -0.9331, -0.93006, -0.92684, -0.92344, -0.91986, -0.91611,
    -0.91216, -0.90801, -0.90366, -0.89907, -0.89424, -0.88913, -0.88372, -0.87799,
    -0.87191, -0.86544, -0.85857, -0.85127, -0.84351, -0.83527, -0.82655, -0.81731,
    -0.80757, -0.7973, -0.78651, -0.7752, -0.76338, -0.75105, -0.73824, -0.72495,
    -0.71121, -0.69702, -0.68241, -0.6674, -0.652, -0.63623, -0.62011, -0.60365,
    -0.58686, -0.56975, -0.55234, -0.53464, -0.51664, -0.49836, -0.47979, -0.46095,
    -0.44184, -0.42246, -0.40282, -0.38293, -0.36279, -0.3424, -0.32179, -0.30095,
    -0.2799, -0.25865, -0.23723, -0.21563, -0.19387, -0.17198, -0.14997, -0.12785,
    -0.10564, -0.08335, -0.06101, -0.03863, -0.01622, 0.00619, 0.02861, 0.051,
    0.07335, 0.09566, 0.1179, 0.14005, 0.16211, 0.18405, 0.20586, 0.22753,
    0.24902, 0.27033, 0.29144, 0.31233, 0.33299, 0.35338, 0.37351, 0.39336,
    0.4129, 0.43214, 0.45105, 0.46962, 0.48785, 0.50573, 0.52324, 0.5404,
    0.55718, 0.5736, 0.58963, 0.60529, 0.62057, 0.63546, 0.64997, 0.66409,
    0.67782, 0.69116, 0.70411, 0.71666, 0.72881, 0.74058, 0.75195, 0.76293,
    0.77353, 0.78375, 0.7936, 0.80308, 0.81222, 0.82102, 0.8295, 0.83766,
    0.84552, 0.85309, 0.86039, 0.86741, 0.87418, 0.88068, 0.88693, 0.89292,
    0.89866, 0.90413, 0.90934, 0.91428, 0.91894, 0.92333, 0.92744, 0.93128,
    0.93487, 0.9382, 0.9413, 0.94419, 0.94688, 0.94942, 0.95181, 0.95409,
    0.95628, 0.95839, 0.96044, 0.96243, 0.96438, 0.96626, 0.96808, 0.96983,
    0.9715, 0.97309, 0.9746, 0.97604, 0.97741, 0.97871, 0.97994, 0.98109,
    0.98217, 0.98318, 0.98412, 0.98498, 0.98577, 0.9865, 0.98714, 0.98772,
    0.98823, 0.98866, 0.98902, 0.98931, 0.98952, 0.98967, 0.98974, 0.98974
];
const TAPE_TR: bool = false;
/// Tape saturation (class RE201): the table's working point, then the piecewise-linear curve.
#[inline]
fn tape_sat(u: f32) -> f32 {
    let y0 = 0.000276;
    let up = (u - 0.264).clamp(-149.0, 106.0);
    let pos = up + 149.0;
    let i = (pos as usize).min(254);
    let f = pos - i as f32;
    2.5119 * (TAPE_SAT[i] + (TAPE_SAT[i + 1] - TAPE_SAT[i]) * f - y0)
}

/// Feedback delay network tank for Reverb and Reverb T3 (HV-059 part 4): 8 delay lines with a
/// Hadamard feedback matrix and a gain per line that sets RT60 exactly. The comb tank's lowest
/// modes cluster at small sizes and leave a hole at 125-250 Hz where Traktor is smooth. All
/// buffers are allocated in `new`; `tick` neither locks nor allocates.
struct Fdn {
    buf: [Vec<f32>; 8],
    w: [usize; 8],
    base: [f32; 8],
    lp: [f32; 8],
    /// wet shaping state: low shelf and top low-pass, per side
    sh: [f32; 2],
    top: [f32; 2],
}
impl Fdn {
    fn new(sr: f32) -> Self {
        let s = sr / 44100.0;
        let lens = [1087.0f32, 1283.0, 1429.0, 1571.0, 1733.0, 1907.0, 2089.0, 2273.0];
        let base = lens.map(|n| n * s);
        Fdn { buf: base.map(|b| vec![0.0; (b * 2.3) as usize + 4]), w: [0; 8], base, lp: [0.0; 8], sh: [0.0; 2], top: [0.0; 2] }
    }
    /// `scale` stretches the lines (SIZE), `rt60` is the decay to -60 dB in seconds (0 = held, for
    /// FRZ), `damp` the one-pole damping coefficient inside the loop.
    #[inline]
    fn tick(&mut self, x: [f32; 2], scale: f32, rt60: f32, damp: f32, sr: f32) -> [f32; 2] {
        let mut y = [0.0f32; 8];
        let mut z = [0.0f32; 8];
        for i in 0..8 {
            let n = self.buf[i].len();
            let d = (self.base[i] * scale).clamp(2.0, (n - 2) as f32);
            let p = self.w[i] as f32 - d + n as f32;
            let k = p.floor() as usize;
            let fr = p - p.floor();
            y[i] = self.buf[i][k % n] + (self.buf[i][(k + 1) % n] - self.buf[i][k % n]) * fr;
            self.lp[i] = y[i] * (1.0 - damp) + self.lp[i] * damp;
            let g = if rt60 > 0.0 { 10f32.powf(-3.0 * d / (sr * rt60)) } else { 1.0 };
            z[i] = self.lp[i] * g;
        }
        // 8-point Hadamard, orthonormal
        for h in [1usize, 2, 4] {
            let mut i = 0;
            while i < 8 {
                for j in i..i + h {
                    let (a, b) = (z[j], z[j + h]);
                    z[j] = a + b;
                    z[j + h] = a - b;
                }
                i += 2 * h;
            }
        }
        const IN_L: [f32; 8] = [1.0, 0.0, 1.0, 0.0, -1.0, 0.0, -1.0, 0.0];
        const IN_R: [f32; 8] = [0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, -1.0];
        for i in 0..8 {
            let n = self.buf[i].len();
            let v = z[i] * 0.353_553_4 + (x[0] * IN_L[i] + x[1] * IN_R[i]) * 3.0;
            self.buf[i][self.w[i]] = v.clamp(-4.0, 4.0);
            self.w[i] = (self.w[i] + 1) % n;
        }
        [
            0.25 * (y[0] + y[1] - y[2] - y[3] + y[4] - y[5] + y[6] - y[7]),
            0.25 * (y[0] - y[1] + y[2] - y[3] - y[4] + y[5] + y[6] - y[7]),
        ]
    }
}
/// Reverb / Reverb T3 tank: false = the comb tank of v0.5 (bit-identical), true = the FDN.
/// Set to true once the fit is proven. Fitted to the 8 Nov octave bands (band RMS, SIZE 0/50/100 %):
/// Reverb 2.6 / 1.6 / 3.1 dB (comb tank 4.5 / 2.2 / 2.5), Reverb T3 2.2 / 2.3 / 1.6 dB (4.4 / 2.3 / 1.3).
const REVERB_FDN: bool = false;
/// The FDN's fitted shaping (HV-059 part 4): RT60 at SIZE 0 / 50 / 100 % (s), damping base and
/// slope over the LP knob, wet gain (dB) and low-shelf gain (dB, 180 Hz) at SIZE 0 / 50 / 100 %,
/// and the wet low-pass's cutoff (Hz) with the LP knob closed and open.
#[derive(Clone, Copy, Debug)]
pub struct FdnTune {
    pub rt: [f32; 3],
    pub damp0: f32,
    pub damp1: f32,
    pub wet_db: [f32; 3],
    pub shelf_db: [f32; 3],
    pub lp_hz: [f32; 2],
}
const FDN_REVERB: FdnTune = FdnTune { rt: [0.6, 1.4, 14.19], damp0: 0.449, damp1: 0.515, wet_db: [-16.59, -14.12, -9.0], shelf_db: [10.28, 5.12, -2.65], lp_hz: [10185.0, 18439.0] };
const FDN_REVERB_T3: FdnTune = FdnTune { rt: [0.5, 3.1, 10.71], damp0: 0.298, damp1: 0.552, wet_db: [-14.12, -6.75, 0.66], shelf_db: [7.99, 2.56, -1.28], lp_hz: [32323.0, 22401.0] };
#[cfg(test)]
thread_local! {
    /// Fitting override of the FDN's shaping (tests only).
    pub static FDN_OVERRIDE: std::cell::Cell<Option<FdnTune>> = const { std::cell::Cell::new(None) };
}
pub fn fdn_tune_default(kind: FxKind) -> FdnTune {
    if kind == ReverbT3 { FDN_REVERB_T3 } else { FDN_REVERB }
}
fn fdn_tune(kind: FxKind) -> FdnTune {
    #[cfg(test)]
    if let Some(t) = FDN_OVERRIDE.with(|c| c.get()) {
        return t;
    }
    if kind == ReverbT3 { FDN_REVERB_T3 } else { FDN_REVERB }
}

/// Stereo Schroeder/Moorer reverb (8 combs, 4 allpasses per side). Estimated method.
struct Verb {
    combs: [Vec<Comb>; 2],
    aps: [Vec<Allpass>; 2],
}
impl Verb {
    fn new(sr: f32) -> Self {
        let s = sr / 44100.0;
        let mk = |spread: usize| -> (Vec<Comb>, Vec<Allpass>) {
            let combs = [1116usize, 1188, 1277, 1356, 1422, 1491, 1557, 1617]
                .iter()
                .map(|&n| {
                    let base = (n + spread) as f32 * s;
                    Comb { buf: vec![0.0; (base * 1.6) as usize + 4], w: 0, base, filt: 0.0 }
                })
                .collect();
            let aps = [556usize, 441, 341, 225]
                .iter()
                .map(|&n| Allpass { buf: vec![0.0; ((n + spread) as f32 * s) as usize + 1], w: 0 })
                .collect();
            (combs, aps)
        };
        let (c0, a0) = mk(0);
        let (c1, a1) = mk(23);
        Verb { combs: [c0, c1], aps: [a0, a1] }
    }
    #[inline]
    fn tick(&mut self, x: [f32; 2], scale: f32, fb: f32, damp: f32) -> [f32; 2] {
        let input = (x[0] + x[1]) * 0.075;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut o = 0.0;
            for c in self.combs[ch].iter_mut() {
                o += c.tick(input, scale, fb, damp);
            }
            for a in self.aps[ch].iter_mut() {
                o = a.tick(o);
            }
            out[ch] = o;
        }
        out
    }
}

#[inline]
fn rand(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// LFO value 0..1 for a phase (0 = highest point, as the manual's LFO RESET describes);
/// `up` inverts the direction (UP button: "starting with the lowest frequency").
#[inline]
fn lfo_cos(ph: f64, up: bool) -> f32 {
    let v = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * ph).cos() as f32;
    if up { 1.0 - v } else { v }
}
/// Filter LFO shape: triangle at SHAPE 0, morphing into a saw tooth with a sharp decay at 1.
#[inline]
fn lfo_shape(ph: f64, shape: f32, up: bool) -> f32 {
    let ph = ph.rem_euclid(1.0) as f32;
    let d = 0.5 - 0.49 * shape.clamp(0.0, 1.0);
    let v = if ph < d { 1.0 - ph / d } else { (ph - d) / (1.0 - d) };
    if up { 1.0 - v } else { v }
}

/// Envelope used by the "Pulse" effects: rises on peaks in the music, then decays.
#[derive(Clone, Copy, Default)]
struct PulseEnv {
    env: f32,
    peak: f32,
    armed: bool,
    t: f32,
    on: bool,
}
impl PulseEnv {
    /// Returns the pulse 0..1. `thr` is the peak threshold (fraction of the recent peak).
    #[inline]
    fn tick(&mut self, x: [f32; 2], thr: f32, attack_s: f32, decay_s: f32, sr: f32) -> f32 {
        let a = x[0].abs().max(x[1].abs());
        let ca = onepole_a(1.0 / 0.001, sr);
        let cr = onepole_a(1.0 / 0.05, sr);
        self.env += (a - self.env) * if a > self.env { ca } else { cr };
        self.peak = self.env.max(self.peak * (1.0 - 1.0 / (2.0 * sr)));
        if self.armed && self.env > thr * self.peak && self.peak > 1e-4 {
            self.armed = false;
            self.on = true;
            self.t = 0.0;
        }
        if self.env < 0.5 * thr * self.peak {
            self.armed = true;
        }
        if !self.on {
            return 0.0;
        }
        self.t += 1.0 / sr;
        let att = attack_s.max(1e-4);
        if self.t < att {
            self.t / att
        } else {
            let v = (-(self.t - att) / decay_s.max(1e-3)).exp();
            if v < 1e-4 {
                self.on = false;
            }
            v
        }
    }
}

/// Hann window for grain playback (two grains half a period apart sum to one).
#[inline]
fn hann(ph: f32) -> f32 {
    let s = (PI * ph).sin();
    s * s
}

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
const SLICER: [[[u8; 16]; 4]; 5] = {
    const ID: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    [
        [ID, [0, 1, 2, 3, 0, 1, 2, 3, 8, 9, 10, 11, 8, 9, 10, 11], [0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7], [12, 13, 14, 15, 8, 9, 10, 11, 4, 5, 6, 7, 0, 1, 2, 3]],
        [ID, [0, 0, 2, 2, 4, 4, 6, 6, 8, 8, 10, 10, 12, 12, 14, 14], [0, 0, 0, 0, 4, 4, 4, 4, 8, 8, 8, 8, 12, 12, 12, 12], [0, 1, 0, 1, 4, 5, 4, 5, 8, 9, 8, 9, 12, 13, 12, 13]],
        [ID, [3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12], [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0], [0, 1, 2, 3, 7, 6, 5, 4, 8, 9, 10, 11, 15, 14, 13, 12]],
        [ID, [0, 1, 6, 7, 4, 5, 2, 3, 8, 9, 14, 15, 12, 13, 10, 11], [0, 3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13], [0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11]],
        [ID, [0, 1, 2, 0, 1, 2, 0, 1, 8, 9, 10, 8, 9, 10, 8, 9], [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7], [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15]],
    ]
};
/// Auto Bouncer patterns 0-4 and ALT 0-4: step lengths in 1/16 notes over one bar (estimated).
const BOUNCE_PATTERNS: [&[u8]; 10] = [
    &[2, 2, 2, 2, 2, 2, 2, 2],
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
const FORMANTS_DE: [[f32; 3]; 5] = [[325.0, 700.0, 2530.0], [450.0, 800.0, 2830.0], [800.0, 1200.0, 2500.0], [400.0, 2000.0, 2600.0], [250.0, 2200.0, 3000.0]];
const FORMANTS_EN: [[f32; 3]; 5] = [[300.0, 870.0, 2240.0], [570.0, 840.0, 2410.0], [730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [270.0, 2290.0, 3010.0]];

/// One running effect (one per FX unit slot and mixer channel).
pub struct FxProc {
    kind: FxKind,
    sr: f32,
    ring: Ring,
    cap: Vec<[f32; 2]>,
    cap_n: usize,
    cap_beat: f64,
    fresh: bool,
    t: f64,
    head: f64,
    rate: f32,
    lag: f64,
    xfade: f32,
    verb: Option<Verb>,
    fdn: Option<Fdn>,
    use_fdn: bool,
    meta: Option<Box<Meta>>,
    use_meta: bool,
    fresh_meta: bool,
    meta3: Option<Box<MetaT3>>,
    ice: Option<Box<Ice>>,
    phz: PhZ,
    bnc: [[f32; 3]; 2],
    use_bnc: bool,
    tapz: TapeZ,
    use_tape: bool,
    rampz: Option<Box<RampZ>>,
    use_ramp: bool,
    use_phz: bool,
    use_ice: bool,
    fresh_ice: bool,
    use_meta3: bool,
    fresh_meta3: bool,
    svf: [Svf; 8],
    lad: [Ladder; 4],
    lp: [f32; 8],
    ap: [[f32; 8]; 2],
    taps: [XTap; 2],
    dl: [DelayFilter; 2],
    glide: [f32; 2],
    ramp_from: f32,
    ramp_to: f32,
    ramp_x: f32,
    last: [f32; 2],
    lfo_free: f64,
    lfo_off: f64,
    lfo_reset: bool,
    pulse: PulseEnv,
    hold: [f32; 2],
    hold_ph: [f32; 2],
    osc: f64,
    rng: u32,
    gph: f32,
    gstart: [f64; 2],
    stretching: bool,
    prev_b: [bool; 3],
    bar_idx: i64,
    gate_g: f32,
    lim: f32,
}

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
    fn lfo(&mut self, c: &Clock, beats: f64, free: Option<f64>) -> f64 {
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
    fn fb_delay(&mut self, x: [f32; 2], times: [f32; 2], fb: f32, input_open: bool, filt: impl Fn(&mut Self, usize, f32) -> f32, xfade: bool) -> [f32; 2] {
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
    fn delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn bipolar_gain(f: f32) -> f32 {
        if f < 0.49 { 10f32.powf((0.5 - f) * 2.0 * T3_LP_GAIN_DB / 20.0) } else { 1.0 }
    }
    /// Bipolar filter knob of Delay T3 / Ramp Delay: centre open, left low-pass, right high-pass.
    #[inline]
    fn bipolar_filter(s: &mut Self, ch: usize, v: f32, f: f32) -> f32 {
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

    fn delay_t3(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn tape_tr(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn tape_delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn ramp_delay(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn reverb(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn flanger(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn flanger_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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
    fn allpass_chain(&mut self, ch: usize, v: f32, fc: f32, stages: usize, fb: f32) -> f32 {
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
    fn phaser_tr(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn phaser(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn phaser_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn gater(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn record(&mut self, x: [f32; 2], len: usize) {
        if self.cap_n < len.min(self.cap.len()) {
            self.cap[self.cap_n] = x;
            self.cap_n += 1;
        }
    }

    fn beatmasher(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn grains(&mut self, size: f32, new_start: impl Fn(&Self) -> f64, read: impl Fn(&Self, f64) -> [f32; 2], step_per: f64) -> [f32; 2] {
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

    fn reverse_grain(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn turntable(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn ring_mod(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn lofi(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn mulholland(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn transpose(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn slicer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn formant(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn peak(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn auto_bouncer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn bouncer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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
    fn filter92(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn filter(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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
    fn filter_hp(&mut self, ch: usize, x: f32, fc: f32, res: f32) -> f32 {
        let sr = self.sr;
        let (_, _, h1) = self.svf[4 + ch].tick(x, fc, 0.54, sr);
        let (_, _, h2) = self.svf[6 + ch].tick(h1, fc, 1.31 + res.clamp(0.0, 1.0) * FILTER_HP_RES, sr);
        h2
    }

    fn filter_lfo(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn filter_pulse(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn wormhole(&mut self, x: [f32; 2], p: &Params, _c: &Clock) -> [f32; 2] {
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

    fn laser_slicer(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn granu_phase(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn bass_o_matic(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn polar_wind(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn event_horizon(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn zzzurp(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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

    fn flight_test(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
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

    fn strrretch(&mut self, x: [f32; 2], p: &Params, fast: bool) -> [f32; 2] {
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

    fn dark_matter(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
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
    pp_rt: PpRt,
    pp_owner: Option<usize>,
    procs: [[Option<Box<FxProc>>; 3]; NCH],
    prev_active: [[bool; 3]; NCH],
    /// Group mode: the unit D/W as ramped (64 samples) per channel
    gw: [f32; NCH],
    /// 32-sample crossfade (fx-algorithms.md H2) between the dry input and the chain on on/off, mode
    /// change and effect swap: amount of chain per channel and the mode it last ran in
    xa: [f32; NCH],
    xmode: [FxMode; NCH],
    sr: f32,
}

impl FxUnit {
    fn new(kinds: [FxKind; 3], sr: f32) -> Self {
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
    fn slot_active(&self, s: usize) -> bool {
        match self.mode {
            FxMode::Single => s == 0,
            FxMode::Group => self.slot_on[s],
            FxMode::PatternPlayer => false,
        }
    }
    /// Make sure every assigned channel has a running instance of each active effect (for an
    /// engine used on one thread; the app's audio engine gets them from rt::Link).
    #[cfg(test)]
    fn prepare(&mut self, assigned: [bool; NCH]) {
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
    fn rebuild(&mut self, sr: f32) {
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
    fn run(&mut self, d: usize, x: [f32; 2], c: &Clock) -> [f32; 2] {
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
    fn process_pattern(&mut self, d: usize, x: [f32; 2], c: &Clock) -> [f32; 2] {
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
    sr: f32,
    cf: crate::clean_dsp::ChannelFilter,
    ring: Ring,
    verb: Verb,
    svf: [Svf; 16],
    lp: [f32; 8],
    rng: u32,
    ph: f64,
    gate: f32,
    last: MixerFxKind,
}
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every effect's defaults equal its row in reference/parity/fx-defaults.md, and every
    /// effect has a row (HV-059).
    #[test]
    fn defaults_match_parity_table() {
        let md = include_str!("../../reference/parity/fx-defaults.md");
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
