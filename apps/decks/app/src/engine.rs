//! The sound engine: four decks, the mixer, two FX units, headphone cue, a preview player,
//! the crossfader and the mix recorder feed. All numbers come from MECHANICS.md.

use std::f32::consts::PI;
use std::sync::Arc;

use crate::fx;
use crate::grid::{CuePoint, CueType, Grid};
use crate::looprec::{self, LoopRec};
use crate::mixer::{self, FilterType, Limiter, LimiterType};
use crate::outputs::{self, ExtOptions, MixingMode, OutputMap};
use crate::stemdeck::{StemCtl, StemPack, Stems};
use crate::stretch::{Block, Keylock, LoopSpan};
use crate::track::Track;

pub use crate::mixer::EqType;

// ---- values from the mechanics sheet ------------------------------------------------------
/// Decks A to D.
pub const NDECKS: usize = 4;
/// Hot cues per deck (sub_140583e40: "Hotcue1 State".."Hotcue8 State").
pub const HOTCUES: usize = 8;
/// Loop sizes in beats, index 0..11 (Defines/LoopSize.qml has 1/32..32; 64 is the user's addition, HV-067).
pub const LOOP_SIZES: [f64; 12] = [
    1.0 / 32.0, 1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0, 1.0 / 2.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0,
];
pub const LOOP_LABELS: [&str; 12] =
    ["1/32", "1/16", "1/8", "1/4", "1/2", "1", "2", "4", "8", "16", "32", "64"];
/// Default loop size index (4 beats). Estimated.
pub const DEFAULT_LOOP_IDX: usize = 7;
/// Tempo ranges in percent (the original's Preferences > Transport list, given by the person;
/// 6/10/16/Wide(100) also in TempoRangeSwitch.qml). 8 is the default (sub_140c04fe0).
pub const TEMPO_RANGES: [f32; 14] = [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 25.0, 35.0, 50.0, 100.0];
pub const DEFAULT_TEMPO_RANGE: f32 = 8.0;
/// Tempo bend while a nudge button is held, at sensitivity 100 %. Estimated.
pub const BEND_AMOUNT: f32 = 0.04;
pub const BEND_SENS: f32 = 100.0;
/// Auto crossfade time in seconds for a new install: 4.0, as in Traktor Pro 4.4.1's Mixer page
/// (the earlier default was 3.0, Mixer.CrossfadeTime in sub_140c04fe0).
pub const AUTO_FADE_SECS: f32 = 4.0;
/// The default before 4.0 s; settings saved without an `auto_fade` line keep it (`defaults_v` < 2).
pub const LEGACY_AUTO_FADE_SECS: f32 = 3.0;
/// Top of the gain/EQ knob in dB (sub_14057ce20: 20*log10(4) at full turn).
pub const GAIN_MAX_DB: f32 = 12.04;
/// Lowest setting of the Classic EQ in dB (+12 / -24 dB, as given by the person for the original's Classic EQ).
pub const CLASSIC_EQ_MIN_DB: f32 = -24.0;

/// Which side of the crossfader a channel is on (IDS_T4_CHANNEL_CROSSFADER_*_LEFT/RIGHT_SWITCH).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum XfSide {
    Left,
    Thru,
    Right,
}

/// Where the headphone (cue) signal goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Routing {
    /// No headphones.
    Off,
    /// Outputs 3-4 of the main sound card.
    Outputs34,
    /// Left ear = main mix, right ear = headphone mix (both mono).
    Split,
    /// A second sound device.
    Device,
}

/// Knob value 0..1 to linear gain: 4 x^2, i.e. -inf / 0 dB / +12 dB (sub_14057ce20).
#[inline]
/// HV-288 phase 2: the FX RETURN knob (0.7 = unity) as the gain of the effects' contribution to the mix, up to +3 dB at the top.
pub fn fx_return_gain(knob: f32) -> f32 {
    knob.clamp(0.0, 1.0) / 0.7
}

/// `y` is what an FX unit made of `x`; the return gain scales only what the effect added (unity leaves `y` exactly as it is).
#[inline]
pub fn fx_return(x: [f32; 2], y: [f32; 2], g: f32) -> [f32; 2] {
    if g == 1.0 { y } else { [x[0] + (y[0] - x[0]) * g, x[1] + (y[1] - x[1]) * g] }
}

#[cfg(test)]
mod fx_return_tests {
    use super::*;

    #[test]
    fn the_fx_return_is_unity_at_0_7_silent_at_the_bottom_and_3_db_up_at_the_top() {
        assert_eq!(fx_return_gain(0.7), 1.0);
        assert_eq!(fx_return_gain(0.0), 0.0);
        assert!((fx_return_gain(1.0) - 1.0 / 0.7).abs() < 1e-6);
        assert!((20.0 * fx_return_gain(1.0).log10() - 3.1).abs() < 0.1);
    }

    #[test]
    fn the_return_scales_only_what_the_effect_added() {
        let (x, y) = ([0.5, -0.25], [0.8, 0.0]);
        assert_eq!(fx_return(x, y, 1.0), y);
        assert_eq!(fx_return(x, y, 0.0), x);
        let h = fx_return(x, y, 0.5);
        assert!((h[0] - 0.65).abs() < 1e-6 && (h[1] + 0.125).abs() < 1e-6);
    }

    /// MIX-071: the EQ ranges by type (the knob's top and bottom): Classic +12/-24, P600 +12/-26, Nuo +10/full cut, Xone +6/full cut, Z ISO full cut, P800 +6/-26.
    #[test]
    fn the_eq_ranges_by_type_match_the_manual() {
        use crate::mixer::EqType::*;
        let near = |a: f32, b: f32| (a - b).abs() < 0.8;
        for (t, top, bottom) in [(Classic, 12.0, -24.0), (P600, 12.0, -26.0), (Nuo, 10.0, f32::NEG_INFINITY), (Xone, 6.0, f32::NEG_INFINITY), (P800, 6.0, -26.0)] {
            assert!(near(eq_db(t, 1.0), top), "{t:?} top {}", eq_db(t, 1.0));
            let b = eq_db(t, 0.0);
            if bottom.is_finite() { assert!(near(b, bottom), "{t:?} bottom {b}") } else { assert!(b <= -40.0, "{t:?} full cut {b}") }
        }
        assert!(eq_db(ZIso, 0.0) <= -40.0, "Z ISO kills");
    }

    /// MIX-060: GAIN = 4 x position squared: centre 0 dB, top +12.04 dB.
    #[test]
    fn the_gain_knob_is_unity_at_the_centre_and_12_db_up_at_the_top() {
        assert!(knob_db(0.5).abs() < 0.01);
        assert!((knob_db(1.0) - 12.04).abs() < 0.01);
        assert_eq!(knob_gain(0.5), 1.0);
    }
}

pub fn knob_gain(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    4.0 * x * x
}
/// Level of an EQ band in dB for a knob position, for the chosen EQ.
/// Classic: ISO_FIT clean gain curve floored at `CLASSIC_EQ_MIN_DB`.
pub fn eq_db(t: EqType, x: f32) -> f32 {
    match t.split() {
        None => (crate::clean_dsp::ISO_FIT.knob_db(0, x as f64) as f32).max(CLASSIC_EQ_MIN_DB),
        Some(s) => s.db(x),
    }
}

pub fn knob_db(x: f32) -> f32 {
    (20.0 * knob_gain(x).max(1e-6).log10()).min(GAIN_MAX_DB)
}
/// HV-075: the AUDIO RECORDER's GAIN with Source External: as `knob_gain` up to the middle
/// (unity), then 0 to +24 dB on the right half, for a mixer that sends its USB mix quietly.
pub const REC_EXT_MAX_DB: f32 = 24.0;
pub fn rec_ext_gain(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.5 { knob_gain(x) } else { 10f32.powf(REC_EXT_MAX_DB * (x - 0.5) * 2.0 / 20.0) }
}
pub fn rec_ext_db(x: f32) -> f32 {
    20.0 * rec_ext_gain(x).max(1e-6).log10()
}

/// Loops Auto-Detect Size default, seconds (Transport.Loops.AutodetectSize = 10, sub_140c04fe0).
pub const AUTODETECT_SECS: f64 = 10.0;
/// Lock-free rings that carry interleaved stereo samples between the engine and another thread
/// (headphones on a second device, the Input Aux, the mix recorder's writer).
pub type RingIn = rtrb::Producer<f32>;
pub type RingOut = rtrb::Consumer<f32>;
/// Largest block rendered in one go; longer device buffers are rendered in parts, so the
/// per-deck buffers (made once, in Engine::new) never grow on the audio thread.
pub const MAX_BLOCK: usize = 8192;

/// HV-145: how long the hand-over from the full mix to the stems takes (seconds).
pub const HANDOVER_SECS: f32 = 0.025;

// ---- the whole engine ---------------------------------------------------------------------

pub struct Engine {
    pub decks: [Deck; NDECKS],
    /// -1 = full left, +1 = full right
    pub xfader: f32,
    /// 0 = smooth, 1 = sharp (estimated curve)
    pub xf_curve: f32,
    /// Where an auto-fade is heading.
    pub xf_target: Option<f32>,
    pub master_vol: f32,
    /// HV-288 phase 2 (Vinyl mixer): the master isolator's LOW, MID and HIGH knobs (centre 0.5), whether it runs, and the FX RETURN knob
    /// (0.7 = unity: the level of the effects' contribution to the mix).
    pub iso: [f32; 3],
    pub iso_on: bool,
    pub fx_ret_knob: f32,
    pub(crate) iso_dsp: crate::isolator::Isolator,
    pub master_meter: [f32; 2],
    /// FX units 1-4 with their preferences (fx.rs).
    pub fx: fx::FxRack,
    /// Beat position of the effects' master clock when no tempo master plays.
    pub(crate) fx_clock: f64,
    pub eq_type: EqType,
    pub out_sr: f32,
    pub master_deck: Option<usize>,
    /// HV-230: how many times a deck that started (SYNC off) was NOT made the tempo master because Loop Deck loops were playing
    /// (the loops keep the Master Clock's tempo); the screen says so the first time.
    pub loops_kept_clock: u32,
    /// HV-230 stage 2: the most loops that may be stretched (kept in pitch) at once, across the Loop Decks (0: none, 16: never switch by count), the
    /// times a Loop Deck was switched to follow-tempo by itself (count limit or measured guard) and which decks (a bit each) the last time.
    pub loop_kl_limit: u8,
    pub loops_kl_auto: u32,
    pub loops_kl_auto_decks: u8,
    /// Why the last automatic switch happened: 1 the count limit, 2 the measured guard.
    pub loops_kl_auto_why: u8,
    /// The measured guard: the Loop Decks' render time in one callback above `loops_guard_peak_ms`, or its one-second mean above
    /// `loops_guard_mean_ms`, switches them (ms; a test lowers them).
    pub loops_guard_peak_ms: f64,
    pub loops_guard_mean_ms: f64,
    pub(crate) loops_ms_mean: f64,
    pub(crate) loops_guard_trip: bool,
    pub(crate) loops_over_bits: u16,
    /// The peak trigger: `loops_guard_count` callbacks over the peak limit within the last `loops_guard_window` callbacks (HV-230 stage 2:
    /// `GUARD_PEAK_COUNT` of `GUARD_PEAK_WINDOW`; 1 of 1 is "any callback").
    pub loops_guard_count: u32,
    pub loops_guard_window: u32,
    // headphones
    pub routing: Routing,
    /// 0 = only the cued channels, 1 = only the main mix.
    pub cue_mix: f32,
    pub cue_vol: f32,
    /// Headphone mix for a second sound device (Routing::Device).
    pub cue_ring: Option<RingIn>,
    // preview player (headphones only)
    pub preview: Option<Arc<Track>>,
    pub preview_pos: f64,
    pub preview_playing: bool,
    // mix recorder: the record bus goes to the recorder's writer thread (recorder::feed)
    pub rec_feed: Option<RingIn>,
    pub rec_frames: u64,
    /// Samples that did not fit a full ring (headphone device or recorder), for the health log.
    pub dropped: u64,
    /// Preferences > Mixer > Auto Crossfade Time (seconds).
    pub auto_fade_secs: f32,
    /// Preferences > Transport > Tempo Bend Sensitivity (percent).
    pub bend_sens: f32,
    /// Preferences > Transport > Sync Mode: true = Beat Sync, false = Tempo Sync.
    pub beat_sync: bool,
    /// Preferences > Transport > Loops: phase sync on loop exit (original default on).
    pub phase_sync_on_exit: bool,
    /// HV-168, Preferences > Transport > Cue stab on a synced deck: false = Performative (no correction while the cue is
    /// held; PLAY snaps onto the grid), true = Glide (plays at once, then pulled into phase).
    pub cue_stab_glide: bool,
    /// Seconds in the block being rendered (the SYNC landing's tempo glide runs on it).
    pub(crate) block_secs: f64,
    /// HV-089 (the user's requirement, beyond Traktor; Preferences > Transport > Sync, on by
    /// default): SYNC pressed on the tempo master deck hands the tempo master to the Master Clock
    /// at that deck's tempo and beat; the deck turns from MASTER to SYNC and follows the clock,
    /// which holds that tempo until it is changed or a deck's MASTER is pressed (the clock as
    /// master: AUTO off, as its own MASTER button does). Off: Traktor's behaviour.
    pub sync_to_clock: bool,
    /// SNAP (Master panel): cue points and loops are set to the closest beat (manual 742-743).
    pub snap: bool,
    /// QUANT (Master panel): jumps to cues, loops and beat jumps keep the beat phase (manual 762-765).
    pub quant: bool,
    /// Preferences > Transport > Cue Play (CUP) Mode: false = Instant, true = On Release.
    pub cup_release: bool,
    /// Preferences > Loading > Stop playback at end of track (Loading.Security.StopDeck = 1).
    pub stop_at_end: bool,
    /// Preferences > Transport > Key Lock Mode: true = Scratch, false = Normal.
    pub keylock_scratch: bool,
    /// Preferences > Loading > Activate Fade In & Fade Out Markers (Transport.Synchronize.FadeMarkers = 0).
    pub fade_markers: bool,
    /// Preferences > Transport > Loops > Auto-Detect Size, seconds.
    pub autodetect_secs: f64,
    /// Decks C and D hidden (Preferences > Decks Layout > Show Deck C & D off): muted.
    pub mute_cd: bool,
    /// A Fade Out marker started a deck: (from, to). The app reads it (Cruise).
    pub fade_started: Option<(usize, usize)>,
    // ---- mixer package (MECHANICS.md, "Mixer, master and preferences (manual)")
    /// Preferences > Mixer > Filter Type (Z default).
    pub filter_type: FilterType,
    /// Preferences > Mixer > Enable Autogain (Mixer.Intern.Autogain = 1).
    pub autogain: bool,
    /// LIMITER / BOOST and Preferences > Mixer > Limiter Enabled (Mixer.Intern.Limiter.Enable = 1).
    pub limiter_on: bool,
    /// Preferences > Audio Setup > Multi-Core Processing. Kept as a preference; the decks are
    /// rendered in turn on the audio thread (starting threads there is not real-time safe).
    pub multicore: bool,
    /// HV-094: the worker threads Multi-Core Processing hands decks to (made off the audio thread).
    pub pool: Option<std::sync::Arc<crate::workpool::Pool>>,
    /// Per-deck block buffers, MAX_BLOCK frames each.
    pub(crate) deck_buf: [Vec<[f32; 2]>; NDECKS],    /// HV-081: a stem deck's dry path (its stems that go round the deck's FX), and whether it
    /// has sound this block.
    pub(crate) deck_dry: [Vec<[f32; 2]>; NDECKS],    pub(crate) deck_dry_live: [bool; NDECKS],    /// Limiter/Boost Type (Mixer.Intern.Limiter.Select = 1 = Transparent).
    pub limiter_type: LimiterType,
    /// Headroom in dB (0 = None; Mixer.Intern.Headroom.Value = -3.0).
    pub headroom_db: f32,
    /// Apply Headroom to Channel Meters (Mixer.Intern.Headroom.ApplyOnChannelMeters = 0).
    pub headroom_meters: bool,
    /// HV-292: the channel meters read after the channel fader (the default, so the LEDs fall with it); off = before it.
    pub meter_post_fader: bool,
    /// Maximizer page: Boost (dB), Ceiling (dB, where the peaks are held) and Release (mixer::REL_AUTO / REL_FAST / REL_SLOW).
    pub max_boost_db: f32,
    pub max_ceiling_db: f32,
    pub max_release: u8,
    /// Limiter instances on the Master, Monitor and Record bus. `limiters[0].min_gain` also carries
    /// the gain-reduction meter: in External mode the lowest gain of the deck limiters.
    pub limiters: [Limiter; 3],
    /// HV-092: orig or clean DSP for the EQ, filter, dry/wet and limiter (dsp_pick.rs).
    pub dsp_picks: crate::dsp_pick::Picks,
    /// Output Routing: Output Master Mono / Output Monitor Mono (Routing.Out.Internal.*.Mono = 0).
    pub master_mono: bool,
    pub monitor_mono: bool,
    /// Preferences > Output Routing > Mixing Mode (Routing.Mixer.External).
    pub mixing: MixingMode,
    /// Output Routing: the channel pairs of Output Master / Monitor / Record (Internal mode) and
    /// Output Deck A-D / Preview / Send (External mode) on the main sound card (outputs.rs).
    pub outputs: OutputMap,
    /// Preferences > Mixer > External Mixing Mode options.
    pub ext: ExtOptions,
    /// External mode: one limiter per deck output (manual 2120: an instance on each deck).
    pub ext_limiters: [Limiter; NDECKS],
    /// The Loop Recorder's playback goes through a limiter of the same kind as the decks' in External mixing (HV-079).
    pub ext_lr_limiter: Limiter,
    /// HV-149: a test tone on one output pair (the guided setup), added to the output after everything else.
    pub tone: Option<crate::testtone::Tone>,
    /// HV-147: the loop's source deck's track (to see it replaced) and the beat the loop's timeline reaches at the end of this block.
    pub(crate) lr_track: usize,    pub(crate) lr_expect: Option<f64>,    pub(crate) lr_last_bpm: f64,    /// AUDIO RECORDER GAIN knob (0.5 = 0 dB) and its level meter.
    pub rec_gain: f32,
    pub rec_meter: [f32; 2],
    // master clock (manual 744-783, 1650-1694)
    /// AUTO: the tempo master is picked automatically (Transport.MasterQualified = 1). Off: it is
    /// chosen with a deck's MASTER button or the Master Clock's MASTER button.
    pub auto_master: bool,
    /// Master Clock tempo (BPM); follows the master deck while a deck is tempo master.
    pub clock_bpm: f64,
    /// Master Clock Bend buttons held (-1, 0, +1).
    pub clock_bend: f32,
    /// Metronome (Master Clock Tick).
    pub clock_tick: bool,
    pub(crate) clock_tick_t: f32,    pub(crate) clock_tick_accent: bool,    /// Transport > Only On-Air Decks can be Tempo Master. Off for a new install, as in the original
    /// (OnAirDecksMaster = 0). The person's own Traktor setup has it on: their saved `mx_on_air`
    /// line wins, and a settings file from before `defaults_v` 2 without that line is read as on.
    pub on_air_master: bool,
    pub(crate) qualified_prev: [bool; NDECKS],    /// LOOP RECORDER.
    pub looprec: LoopRec,
    /// HV-156: each Loop Deck's four loops (None on any other deck), made on the user interface's thread.
    pub loopdecks: [Option<Box<crate::loopdeck::LoopDeck>>; NDECKS],
    /// Input Aux: samples from the input device, the mixer's AUX knob and its meter.
    pub aux_ring: Option<RingOut>,
    /// HV-079: the External Input pair for the Loop Recorder (made with the device's input).
    pub ext_ring: Option<RingOut>,
    /// HV-156 (iv): this block's External Input pairs, copied out of `ext_ring` ONCE at the start of the block (the engine is the ring's only
    /// reader), for the Loop Recorder and for every Loop Deck loop that records Ext. Made with the engine (room for the largest block): the
    /// audio thread never allocates it.
    pub(crate) ext_blk: Vec<[f32; 2]>,
    pub aux_vol: f32,
    pub aux_meter: f32,
    /// rc.41: bumped by the user interface when it has read the levels: the peaks start again.
    pub level_epoch: u32,
    pub(crate) level_seen: u32,
    /// DECKS v2.1.0 lock-free control/telemetry bridge for 8-deck hybrid, drum fill, & plugin inserts.
    pub v2_shared: Arc<crate::v2_engine_bridge::V2RtShared>,
    pub(crate) v2_audio: Box<crate::v2_engine_bridge::V2HybridAudio>,
    /// Optional per-deck DVS timecode stereo input rings and zero-alloc scratch buffer.
    pub dvs_rings: [Option<RingOut>; NDECKS],
    pub(crate) dvs_blk: Vec<f32>,
    /// 4x oversampled True Peak meter (`combine_engine::truepeak::TruePeakMeter`) on master output.
    pub master_true_peak: crate::truepeak::TruePeakMeter,
    pub master_true_peak_dbtp: f32,
    /// Multi-bus shared-memory PCM tap (`Combine : Console` Master + Per-Deck A..D feed).
    pub(crate) tap_master_scratch: Vec<[f32; 2]>,
    pub decks_pcm_tap: Option<combine_io::decks_audio_tap::DecksMultiBusTapWriter>,
}

/// Master Clock defaults and steps (**estimated**: no constants found in sub_140c04fe0).
pub const CLOCK_DEFAULT_BPM: f64 = 120.0;
pub const CLOCK_STEP_BPM: f64 = 1.0;
pub const CLOCK_MIN_BPM: f64 = 60.0;
pub const CLOCK_MAX_BPM: f64 = 200.0;

/// BeatSync phase lock (Engine::lock_deck). A phase error is pulled in with this time constant:
/// the rate correction is the error in seconds divided by it (1 ms of error: 0.2 %).
pub const PHASE_LOCK_SECS: f64 = 0.5;
/// The most the rate correction may add (3 %).
pub const PHASE_LOCK_MAX: f64 = 0.03;
/// A phase error beyond this many beats (about 28 ms at 128 BPM) is a jump the player made,
/// not drift: the deck is moved back onto the beat at once instead of being slewed.
pub const PHASE_SNAP_BEATS: f64 = 0.06;
/// HV-168 Glide: the most the rate correction may add while a cue stab's deck is pulled into phase (6 %).
pub const GLIDE_MAX: f64 = 0.06;
/// HV-168 Glide: a stab within this many beats of the master's beat (1/8) is never corrected.
pub const GLIDE_DEAD_BEATS: f64 = 0.125;
/// HV-168 Glide: pulled in once within this many seconds of the beat.
pub const GLIDE_DONE_SECS: f64 = 0.005;

/// `x` wrapped into -0.5..0.5 (the shortest way round a beat).
pub(crate) fn wrap_half(x: f64) -> f64 {    let d = x.rem_euclid(1.0);
    if d > 0.5 { d - 1.0 } else { d }
}

/// Tempo master: a deck, or the Master Clock (None).
pub fn master_name(m: Option<usize>) -> &'static str {
    match m {
        Some(d) => ["DECK A", "DECK B", "DECK C", "DECK D"][d.min(3)],
        None => "CLOCK",
    }
}

/// The tempo of a clock that moves `beat_inc` beats per frame at `sr`, in BPM.
pub(crate) fn master_bpm_fallback(beat_inc: f64, sr: f64) -> f64 {
    beat_inc * 60.0 * sr
}

impl Engine {
    pub fn new(out_sr: f32) -> Self {
        Engine {
            decks: [
                Deck::new(XfSide::Left, out_sr),
                Deck::new(XfSide::Right, out_sr),
                Deck::new(XfSide::Left, out_sr),
                Deck::new(XfSide::Right, out_sr),
            ],
            xfader: 0.0,
            xf_curve: 0.0,
            xf_target: None,
            master_vol: 0.5,
            iso: [0.5; 3],
            iso_on: false,
            fx_ret_knob: 0.7,
            iso_dsp: crate::isolator::Isolator::new(),
            master_meter: [0.0; 2],
            fx: fx::FxRack::new(out_sr),
            fx_clock: 0.0,
            eq_type: EqType::Classic,
            out_sr,
            master_deck: None,
            loops_kept_clock: 0,
            loop_kl_limit: 4,
            loops_kl_auto: 0,
            loops_kl_auto_decks: 0,
            loops_kl_auto_why: 0,
            // the measured guard reads the wall clock, so a render of the same input is not the same bits when the machine is busy: in the tests it is
            // off (a test that wants it sets the limits itself); in the app it is 4 ms and 2 ms
            loops_guard_peak_ms: if cfg!(test) { f64::MAX } else { 4.0 },
            loops_guard_mean_ms: if cfg!(test) { f64::MAX } else { 2.0 },
            loops_ms_mean: 0.0,
            loops_guard_trip: false,
            loops_over_bits: 0,
            loops_guard_count: GUARD_PEAK_COUNT,
            loops_guard_window: GUARD_PEAK_WINDOW,
            routing: Routing::Off,
            cue_mix: 0.5,
            cue_vol: 0.6,
            cue_ring: None,
            preview: None,
            preview_pos: 0.0,
            preview_playing: false,
            rec_feed: None,
            rec_frames: 0,
            dropped: 0,
            auto_fade_secs: AUTO_FADE_SECS,
            bend_sens: BEND_SENS,
            beat_sync: true,
            phase_sync_on_exit: true,
            cue_stab_glide: false,
            block_secs: 512.0 / 44100.0,
            sync_to_clock: true,
            snap: true,
            quant: true,
            cup_release: false,
            stop_at_end: true,
            keylock_scratch: false,
            fade_markers: false,
            autodetect_secs: AUTODETECT_SECS,
            mute_cd: false,
            fade_started: None,
            filter_type: FilterType::Z,
            autogain: true,
            limiter_on: true,
            // HV-179: off by default (the safest for live use); Preferences > Audio > Multi-Core Processing turns it on
            multicore: false,
            pool: None,
            deck_buf: std::array::from_fn(|_| Vec::with_capacity(MAX_BLOCK)),
            deck_dry: std::array::from_fn(|_| Vec::with_capacity(MAX_BLOCK)),
            deck_dry_live: [false; NDECKS],
            // HV-078 16.7: Maximizer on a fresh install, as Traktor 4.4.1
            limiter_type: LimiterType::Maximizer,
            headroom_db: mixer::DEFAULT_HEADROOM_DB,
            headroom_meters: false,
            meter_post_fader: true,
            max_boost_db: mixer::DEFAULT_BOOST_DB,
            max_ceiling_db: mixer::DEFAULT_CEILING_DB,
            max_release: mixer::REL_FAST,
            limiters: Default::default(),
            dsp_picks: crate::dsp_pick::DEFAULT_PICKS,
            master_mono: false,
            monitor_mono: false,
            mixing: MixingMode::Internal,
            outputs: OutputMap::default(),
            ext: ExtOptions::default(),
            ext_limiters: Default::default(),
            ext_lr_limiter: Default::default(),
            tone: None,
            lr_track: 0,
            lr_expect: None,
            lr_last_bpm: 0.0,
            rec_gain: 0.5,
            rec_meter: [0.0; 2],
            auto_master: true,
            clock_bpm: CLOCK_DEFAULT_BPM,
            clock_bend: 0.0,
            clock_tick: false,
            clock_tick_t: 1.0,
            clock_tick_accent: false,
            on_air_master: false,
            qualified_prev: [false; NDECKS],
            looprec: LoopRec::clocked_for(out_sr),
            loopdecks: std::array::from_fn(|_| None),
            aux_ring: None,
            ext_ring: None,
            ext_blk: Vec::with_capacity(MAX_BLOCK),
            aux_vol: 0.0,
            aux_meter: 0.0,
            level_epoch: 0,
            level_seen: 0,
            v2_shared: crate::v2_engine_bridge::V2RtShared::new(),
            v2_audio: Box::new(crate::v2_engine_bridge::V2HybridAudio::new(out_sr)),
            dvs_rings: std::array::from_fn(|_| None),
            dvs_blk: Vec::with_capacity(MAX_BLOCK * 2),
            master_true_peak: crate::truepeak::TruePeakMeter::new(mixer::DEFAULT_CEILING_DB),
            master_true_peak_dbtp: -120.0,
            tap_master_scratch: Vec::with_capacity(MAX_BLOCK),
            #[cfg(all(windows, not(test)))]
            decks_pcm_tap: {
                let inst = std::env::var("COMBINE_DECKS_INSTANCE")
                    .ok()
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(0);
                combine_io::decks_audio_tap::DecksMultiBusTapWriter::create_win32(inst).ok()
            },
            #[cfg(any(not(windows), test))]
            decks_pcm_tap: None,
        }
    }

    /// Current 4x oversampled True Peak reading on the master bus (`combine_engine::truepeak`).
    pub fn master_true_peak_reading(&self) -> crate::truepeak::TruePeakReading {
        self.master_true_peak.reading()
    }

}

mod deck;
mod render;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use deck::*;
