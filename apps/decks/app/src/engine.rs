//! The sound engine: four decks, the mixer, two FX units, headphone cue, a preview player,
//! the crossfader and the mix recorder feed. All numbers come from MECHANICS.md.

use std::f32::consts::PI;
use std::sync::Arc;

use crate::fx;
use crate::grid::{CuePoint, CueType, Grid};
use crate::looprec::{self, LoopRec};
use crate::mixer::{self, FilterType, Limiter, LimiterType};
use crate::orig_dsp;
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
/// Classic: the table gain applied by two stages (40 log10), floor CLASSIC_EQ_MIN_DB.
pub fn eq_db(t: EqType, x: f32) -> f32 {
    match t.split() {
        None => (40.0 * orig_dsp::classic_eq_gain(x).max(1e-6).log10()).max(CLASSIC_EQ_MIN_DB),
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

// ---- decks --------------------------------------------------------------------------------

/// Key Lock Mode Scratch: key lock is off below -30 % or above +50 % speed (manual 6835).
pub const SCRATCH_KEYLOCK_MIN: f64 = 0.70;
pub const SCRATCH_KEYLOCK_MAX: f64 = 1.50;
/// Semitone transposition range of the Key Lock arrows (**estimated**; the manual advises at
/// most two semitones, 2385).
pub const KEY_SHIFT_MAX: i32 = 12;
/// Beat Tick: a short 1.5 kHz blip on every beat, 25 ms (**estimated** sound).
const TICK_HZ: f32 = 1500.0;
const TICK_SECS: f32 = 0.025;
const TICK_LEVEL: f32 = 0.35;

/// HV-099: a jump QUANT holds until the playhead reaches `fire` (track frames).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QJump {
    pub fire: f64,
    pub target: f64,
    /// A loop cue: the loop it sets when the jump is made.
    pub set_loop: bool,
    pub loop_in: f64,
    pub loop_out: f64,
}

pub struct Deck {
    /// rc.41: the deck's output level and each stem's (after its volume and filter), for the
    /// test runs' script log (audio thread; the user interface reads them from the status).
    pub out_lv: Level,
    pub stem_lv: [Level; 4],
    pub track: Option<Arc<Track>>,
    /// Index of the loaded track in the library (for Cruise).
    pub lib_idx: Option<usize>,
    pub pos: f64,
    pub playing: bool,
    /// Tempo fader -1..+1
    pub tempo: f32,
    pub range: f32,
    pub bend: f32,
    pub keylock: bool,
    /// Key Lock semitone transposition (manual 1801-1806, 2354-2386).
    pub key_shift: i32,
    /// Fine key offset in semitones from the mixer's Key knob and Key Lock (Preserve Pitch)
    /// (manual 1573-1574, 2390-2406); the key heard is key_shift + key_fine.
    pub key_fine: f64,
    pub sync: bool,
    /// HV-230 stage 2: a Loop Deck's key lock switch: ON (the default) every loop of the deck keeps its pitch when the clock's tempo differs from
    /// the one it was recorded at (one key lock stretcher each); OFF they all follow the tempo by plain speed change (the pitch moves, almost no cost).
    /// `loop_keylock_hand`: the user set it ON by hand: no automatic switch (count limit or measured guard) takes it away.
    pub loop_keylock: bool,
    pub loop_keylock_hand: bool,
    /// ... and the deck's loops that keep their pitch are at the limit (the amber state of the button; the audio side's).
    pub loop_kl_full: bool,
    /// Floating Cue Point (white, manual 2520).
    pub cue: f64,
    /// Beat grid with tempo zones (grid.rs), stored per track in the collection.
    pub grid: Grid,
    /// Analysis Lock: grid, tempo, key and gain locked against analysis and user (manual 1419).
    pub grid_locked: bool,
    /// HV-169: the grid on this deck was edited by hand (kept in the collection as `Entry::grid_user`).
    pub grid_user: bool,
    /// Stored cue points (cue list) incl. the hotcues 1-8; positions in track frames.
    pub cues: Vec<CuePoint>,
    /// Cue shown on the CUE page.
    pub sel_cue: Option<usize>,
    /// Grid marker chosen in the cue list (shown as "Beat Marker").
    pub sel_grid: Option<usize>,
    /// Counts changes to cues and grid, so the app stores them in the collection.
    pub edits: u64,
    pub loop_on: bool,
    pub loop_in: f64,
    pub loop_out: f64,
    pub loop_idx: usize,
    /// Delay between the playhead and what is heard, in track frames. Key lock reads ahead
    /// instead of delaying (stretch.rs), so this stays 0; the field is kept for the beat phase
    /// and the status link.
    pub latency: f64,
    /// HV-099: a QUANT jump waiting for its grid position. The audio thread makes it in
    /// `advance` on the exact frame where the playhead reaches `fire` (the next place with the
    /// target's beat phase), so the deck stays in phase and the target is heard on the beat.
    pub qjump: Option<QJump>,
    /// Set by `advance` on the frame a queued jump was made, so the block is split there for
    /// the key lock (each part starts its stretcher where the sound starts).
    pub(crate) qjump_fired: bool,
    /// Rate correction of a synced deck, on top of the tempo fader and bend: it carries the
    /// tempo the master asks for exactly (the fader holds only an f32) and the gentle phase
    /// correction of BeatSync. 0 for a deck that is not following a master.
    pub trim: f64,
    /// The tempo fader's own position, kept while SYNC makes `tempo` follow the master. When SYNC
    /// ends on a stopped deck the tempo goes back to it (Traktor); on a playing deck the synced
    /// tempo stays. None while the deck does not follow.
    pub fader_tempo: Option<f32>,
    pub(crate) was_playing: bool,
    /// Set when a loop is left; a synced deck then lines its beat up again
    /// (Transport.Loops.PhaseSyncOnExit, default on, sub_140c04fe0 at 0x140c0a3d9).
    pub resync: bool,
    /// HV-168: a cue stab started this synced deck without lining its beat up (the audio thread's own state): it
    /// is lined up when PLAY keeps it going (Performative) or pulled in (Glide), never while the stab is held.
    pub(crate) stab_unaligned: bool,
    /// HV-168 Glide: the deck is being pulled into phase (the stab was out by more than the dead zone).
    pub(crate) glide_on: bool,
    /// HV-168 Glide: it has been decided whether this stab is pulled in (out by more than the dead zone) or left alone.
    pub(crate) glide_decided: bool,
    /// HV-185 SYNC landing (user ruling (c), V1+ REQ's ramp ruling (b)): SYNC was armed while the song was analysing; its tempo has
    /// just landed and the deck, playing, joins the master through the smooth path: the tempo NEVER steps, it ramps from the speed
    /// before the landing (`land_s0`, taken once) to the master's, whatever the gap (`land_c` is what is still to ramp), at the
    /// rate a full 6 % Glide uses (a bigger gap just takes longer); the phase pull on top stays inside 6 %; no jump of the playhead.
    pub(crate) landing: bool,
    pub(crate) land_s0: Option<f64>,
    pub(crate) land_c: f64,
    /// The audio thread's last look at `analysing`, to see the moment the analysis lands.
    pub(crate) analysing_prev: bool,
    /// HV-168 every press counts. The user interface's mirror of this deck is linked to an audio thread (set at the first
    /// push), a stab press has not been sent yet, and a release waits for the press to go out.
    pub(crate) linked: bool,
    pub(crate) stab_unsent: bool,
    pub(crate) stab_release_pending: bool,
    /// The audio thread's side: the deck started playing in the commands taken in for this block, and a stop that came
    /// with them waits until the block has been rendered, so a stab always sounds for at least one block.
    pub(crate) just_started: bool,
    /// HV-144(b), the audio thread's side: where a streamed song's playhead ended the last block, and a jump to a place
    /// that was not in memory (it lands when the reader has it; the song plays on meanwhile).
    pub(crate) stream_expect: Option<(usize, f64)>,
    pub(crate) stream_pending: Option<f64>,
    pub(crate) defer_stop: bool,
    /// The release that came with the start also clears `hold`: that waits for the end of the block too, so the block
    /// that starts a stab still sees a stab (not a deck that starts playing, which BeatSync would line up).
    pub(crate) defer_hold_clear: bool,
    /// HV-144(b): a streamed song whose tempo and grid are not found yet (its whole-song analysis runs in the background): the
    /// grid is a neutral one that nothing may rely on, so SYNC, QUANT, SNAP, beat jumps and beat loops stay off and the header says
    /// "Analysing...". Cleared when the analysis lands.
    pub analysing: bool,
    /// Where the gain knob is gliding to (the landed auto gain of a streamed song), stepped each frame by `step_gain_ramp`.
    pub gain_target: Option<f32>,
    /// The landed auto gain (dB) of a streamed song that was not applied because the deck was heard (playing on air): "Auto gain ready",
    /// applied at the next stop, or by a click on the note.
    pub gain_ready: Option<f32>,
    /// A press that was refused for that reason (the app says so in its status line).
    pub refused: bool,
    /// The key the whole-song analysis found, for a streamed song's `Track` that was made before it.
    pub analysed_key: Option<u8>,
    // ---- transport state (transport.rs)
    /// Flux mode button (manual 1131, 2290-2310).
    pub flux: bool,
    /// The virtual Flux playhead that keeps running while looping, holding a hotcue, reversing
    /// or jumping; playback resumes here when the action ends.
    pub flux_pos: Option<f64>,
    /// Reverse button held: plays backwards, with Flux engaged (manual 1133, 2312-2318).
    pub reverse: bool,
    /// A momentary jump (hotcue or beat jump in Flux mode) is held.
    pub jump_hold: bool,
    /// Click-and-hold preview on a stopped deck (CUE or hotcue): back here on release.
    pub hold: Option<f64>,
    /// CUP held in "On Release" mode.
    pub cup_held: bool,
    /// Vinyl mouse mode: the waveform is held; the deck plays again on release if it played.
    pub scratch: Option<bool>,
    /// Beat Tick (GRID page): a tick on every beat to the headphones (manual 1436-1438).
    pub beat_tick: bool,
    tick_t: f32,
    tick_next: f64,
    /// Sample of the current block where the next Beat Tick starts (set while the deck's block
    /// is rendered ahead, possibly on another core; started by the mixing loop on that sample).
    tick_fire_at: Option<usize>,
    /// Stopped, and its channel was silent through the last block: its mixing chain is skipped
    /// until it plays again (HV-013: four loaded decks cost a quarter more than two otherwise).
    quiet: bool,
    /// Index of the sample being rendered in the current block.
    frame_idx: usize,
    /// The playhead reached the end of the track (for Load next at end of track).
    pub ended: bool,
    // ---- switches copied from the engine each block (Engine::push_switches)
    pub snap: bool,
    /// HV-166: `place_on_grid` also skips the silence at the start (Preferences > Loading).
    pub first_sound_cue: bool,
    pub quant: bool,
    pub cup_release: bool,
    pub stop_at_end: bool,
    pub keylock_scratch: bool,
    pub autodetect_secs: f64,
    // channel strip
    pub gain: f32,
    /// GAIN View button: off hides the GAIN knob and the gain stays at the auto-gain (manual 1560-1561).
    pub gain_view: bool,
    /// The loaded track's analysed auto-gain, dB.
    pub auto_gain_db: Option<f32>,
    /// high, mid, low (0..1, 0.5 = flat)
    pub eq: [f32; 3],
    pub kill: [bool; 3],
    /// The Xone EQ's second mid (MID LO) and its kill (manual 7050-7052; "EQ > MidLow Adjust/Kill").
    pub eq_midlow: f32,
    pub kill_midlow: bool,
    /// PAN / balance knob 0..1, centre 0.5 (manual 1579-1580).
    pub pan: f32,
    /// Mixer FX amount knob (the channel filter knob; centre = off).
    pub filter: f32,
    pub volume: f32,
    /// FX Unit On buttons of the channel (units 1-4; 3 and 4 only with 4 FX Units).
    pub fx: [bool; fx::NUNITS],
    /// Mixer FX On button (lit in the effect's colour) and the chosen Mixer FX:
    /// 0 = Filter, 1-4 = Preferences > Mixer > Mixer FX Slot 1-4.
    pub mfx_on: bool,
    pub mfx_sel: usize,
    /// Headphone cue button.
    pub cue_phones: bool,
    pub xf_side: XfSide,
    pub meter: f32,
    // dsp state
    split: mixer::SplitEq,
    cfilt: mixer::ChannelFilter,
    classic: orig_dsp::ClassicEq,
    pub(crate) mfx: fx::MixerFxProc,
    /// Key lock (stretch.rs); made off the audio thread (Engine::stretch_prepare), None until then.
    pub(crate) kl: Option<Box<Keylock>>,
    /// HV-081: the loaded song's stems, when they were made (the user interface's deck; the
    /// audio deck gets them in `stem_pack`), and each stem's controls.
    pub stems: Option<Stems>,
    pub stem: [StemCtl; 4],
    /// HV-081 step 5: the deck's flavour (Traktor's Deck Flavor Selector) set to Track Deck: it
    /// plays the song though its stems are loaded. Off (the default): a deck with stems is a Stem
    /// Deck. It stays as set when another song is loaded.
    pub stems_off: bool,
    /// Post-separation 4-stem de-bleed / dereverb preset.
    pub stems_debleed: combine_engine::stems::DeBleedPreset,
    /// The audio deck's stems with their stretchers and buffers (made by rt::Link off the audio
    /// thread). A stem deck plays these instead of the song when they fit it.
    pub(crate) stem_pack: Option<Box<StemPack>>,
    /// The EQ of a stem deck's dry path (its stems that go round the FX).
    split_dry: mixer::SplitEq,
    classic_dry: orig_dsp::ClassicEq,
    /// HV-092: the clean (textbook) EQ, its stem dry-path twin and the clean Z filter, used when
    /// `Engine::dsp_picks` picks clean for that part.
    clean_eq: Box<crate::clean_dsp::Isolator>,
    clean_eq_dry: Box<crate::clean_dsp::Isolator>,
    clean_filt: Box<crate::clean_dsp::ChannelFilter>,
    /// SYNC was on at the last block (a press lines the beats up).
    sync_prev: bool,
    /// HV-020: the Remix Deck's samples (made off the audio thread, handed over by rt::Link),
    /// its controls, what its slots are doing (written by the audio thread), its running state,
    /// and the master clock of the current block.
    pub remix: Option<Arc<crate::remix::RemixSet>>,
    pub rmx: crate::remix::RemixCtl,
    pub rmx_st: [crate::remix::SlotState; crate::remix::NSLOTS],
    pub(crate) rmx_rt: crate::remix::RemixRt,
    pub(crate) rmx_clock: crate::remix::BlockClock,
    /// HV-020: a Live Input deck: it plays the Input Aux device's pair through its channel
    /// (EQ, FX, fader) instead of a track; always live, as Traktor's (no play button).
    pub live: bool,
    /// HV-156: this deck is a Loop Deck: its sound is its own Loop Recorder's loop (ui_loopdeck.rs / looprec.rs).
    pub loopdeck: bool,
    /// HV-156: a Large Loop Deck covers this deck's slot: the deck keeps its track but cannot start (any route: X1, keyboard, autoplay, CRUISE, a command).
    /// Set by the screen each frame; `render_block` refuses a start before a single sample is made. `start_refused` tells the screen to say why.
    pub covered: bool,
    pub start_refused: bool,
    /// A PLAY press came while the deck stood at the end of its track and stops there (the press does nothing): the screen says why, once.
    pub end_refused: bool,
    /// HV-192 diagnostic: why the audio thread changed the playing flag, and what the stems did (counters only).
    pub diag: crate::playdiag::DeckDiag,
    /// HV-192 diagnostic, the screen's side: why the program (not a press) cleared the flag, for the health log.
    pub play_why: &'static str,
    /// HV-192 diagnostic: where the last PLAY press came from (the keyboard, a controller, a click), for the health log.
    pub press: &'static str,
}

/// rc.41 (test runs' script log, Reqs' item 26): a signal's level, summed on the audio thread:
/// the mean square (both channels) and frames counted since the start, and the peak since the
/// user interface last asked (`Engine::level_epoch`).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Level {
    pub sumsq: f64,
    pub frames: u64,
    pub peak: f32,
}

impl Level {
    #[inline]
    pub fn add(&mut self, y: [f32; 2]) {
        self.sumsq += 0.5 * (y[0] as f64 * y[0] as f64 + y[1] as f64 * y[1] as f64);
        self.frames += 1;
        self.peak = self.peak.max(y[0].abs().max(y[1].abs()));
    }
    /// RMS since `before` in dBFS (None when no frame passed), and the peak in dBFS.
    pub fn since(&self, before: &Level) -> (Option<f32>, f32) {
        let n = self.frames.saturating_sub(before.frames);
        let rms = (n > 0).then(|| ((self.sumsq - before.sumsq).max(0.0) / n as f64).sqrt() as f32);
        let db = |x: f32| 20.0 * x.max(1e-6).log10();
        (rms.map(db), db(self.peak))
    }
}

/// HV-230 stage 2: the measured guard's peak trigger: this many callbacks with the Loop Decks over `loops_guard_peak_ms`, within this many
/// callbacks (2 of 10: a real overload repeats, a scheduler hiccup does not). "Any callback" is 1 of 1: change these two lines.
pub const GUARD_PEAK_COUNT: u32 = 2;
pub const GUARD_PEAK_WINDOW: u32 = 10;

/// The peak trigger's history: `bits` has a 1 for each of the last callbacks that ran over the limit (newest in bit 0); `over` is this callback; returns
/// the new history (kept to `window` callbacks) and whether `count` of them are over.
pub fn guard_peak(bits: u16, over: bool, count: u32, window: u32) -> (u16, bool) {
    let mask = ((1u32 << window.clamp(1, 16)) - 1) as u16;
    let bits = ((bits << 1) | over as u16) & mask;
    (bits, bits.count_ones() >= count)
}

/// HV-230 stage 2: what the Loop Decks' key lock switches share in one block: the limit, whether the measured guard tripped, how many loops
/// stretch so far and which decks were switched to follow-tempo.
pub(crate) struct KlCtl {
    pub limit: u8,
    pub guard_trip: bool,
    pub stretched: usize,
    pub auto_off: [bool; NDECKS],
    /// HV-231: cold shared stretchers that may start in this callback (all Loop Decks together).
    pub primes: u32,
}

impl Deck {
    /// HV-020: the deck makes sound of its own: a track, or it is a Remix Deck.
    #[inline]
    pub fn sounds(&self) -> bool {
        self.track.is_some() || self.rmx.on || self.live || self.loopdeck
    }

    fn new(xf_side: XfSide, sr: f32) -> Self {
        Deck {
            out_lv: Level::default(),
            stem_lv: [Level::default(); 4],
            track: None,
            lib_idx: None,
            pos: 0.0,
            playing: false,
            tempo: 0.0,
            range: DEFAULT_TEMPO_RANGE,
            bend: 0.0,
            keylock: false,
            key_shift: 0,
            key_fine: 0.0,
            sync: false,
            loop_keylock: true,
            loop_keylock_hand: false,
            loop_kl_full: false,
            cue: 0.0,
            grid: Grid::default(),
            grid_locked: false,
            grid_user: false,
            cues: Vec::new(),
            sel_cue: None,
            sel_grid: None,
            edits: 0,
            loop_on: false,
            loop_in: 0.0,
            loop_out: 0.0,
            loop_idx: DEFAULT_LOOP_IDX,
            latency: 0.0,
            qjump: None,
            qjump_fired: false,
            trim: 0.0,
            fader_tempo: None,
            was_playing: false,
            resync: false,
            stab_unaligned: false,
            glide_on: false,
            glide_decided: false,
            landing: false,
            land_s0: None,
            land_c: 0.0,
            analysing_prev: false,
            linked: false,
            stab_unsent: false,
            stab_release_pending: false,
            just_started: false,
            stream_expect: None,
            stream_pending: None,
            defer_stop: false,
            defer_hold_clear: false,
            analysing: false,
            gain_target: None,
            gain_ready: None,
            refused: false,
            analysed_key: None,
            flux: false,
            flux_pos: None,
            reverse: false,
            jump_hold: false,
            hold: None,
            cup_held: false,
            scratch: None,
            beat_tick: false,
            tick_t: 1.0,
            tick_next: f64::MAX,
            tick_fire_at: None,
            quiet: false,
            frame_idx: 0,
            ended: false,
            snap: true,
            first_sound_cue: false,
            quant: true,
            cup_release: false,
            stop_at_end: true,
            keylock_scratch: false,
            autodetect_secs: AUTODETECT_SECS,
            gain: 0.5,
            gain_view: true,
            auto_gain_db: None,
            eq: [0.5; 3],
            kill: [false; 3],
            eq_midlow: 0.5,
            kill_midlow: false,
            pan: 0.5,
            filter: 0.5,
            volume: 1.0,
            fx: [false; fx::NUNITS],
            mfx_on: false, // Traktor 4.4.1: the Mixer FX On LED starts off (manual 2194-2199; mixer.png)
            mfx_sel: 0,
            cue_phones: false,
            xf_side,
            meter: 0.0,
            split: mixer::SplitEq::default(),
            cfilt: mixer::ChannelFilter::default(),
            classic: orig_dsp::ClassicEq::default(),
            mfx: fx::MixerFxProc::new(sr),
            kl: None,
            stems: None,
            stem: [StemCtl::default(); 4],
            stems_off: false,
            stems_debleed: combine_engine::stems::DeBleedPreset::Off,
            stem_pack: None,
            split_dry: mixer::SplitEq::default(),
            classic_dry: orig_dsp::ClassicEq::default(),
            clean_eq: Box::new(crate::clean_dsp::Isolator::new(sr as f64, crate::clean_dsp::ISO_FIT)),
            clean_eq_dry: Box::new(crate::clean_dsp::Isolator::new(sr as f64, crate::clean_dsp::ISO_FIT)),
            clean_filt: Box::new(crate::clean_dsp::ChannelFilter::new(sr as f64, crate::clean_dsp::FILTER_FIT)),
            sync_prev: false,
            remix: None,
            rmx: Default::default(),
            rmx_st: Default::default(),
            rmx_rt: Default::default(),
            rmx_clock: Default::default(),
            live: false,
            loopdeck: false,
            covered: false,
            start_refused: false,
            end_refused: false,
            diag: Default::default(),
            play_why: "",
            press: "",
        }
    }

    /// Playback speed (1.0 = original tempo): the tempo fader and bend, times the rate correction
    /// of a synced deck (`trim`).
    /// HV-144(b), start of a block of a streamed song: a jump to a place the reader has not decoded is held back (the song
    /// plays on where it was) until it has; the reader is told the playhead and its speed.
    #[inline]
    pub(crate) fn stream_block_begin(&mut self) {
        let Some(t) = &self.track else { return };
        let Some(sb) = &t.stream else { return };
        let sr = t.sr as f64;
        let id = std::sync::Arc::as_ptr(sb) as usize;
        if let Some(prev) = self.stream_expect.filter(|e| e.0 == id).map(|e| e.1) {
            // the playhead moved by something other than playing (a jump): is the place there?
            let moved = (self.pos - prev).abs() > sr * 0.5;
            if moved && !sb.ready(self.pos.max(0.0) as u64) {
                self.stream_pending = Some(self.pos);
                self.pos = prev;
            } else if moved {
                self.stream_pending = None;
            }
        }
        if let Some(p) = self.stream_pending {
            if sb.ready(p.max(0.0) as u64) {
                self.pos = p;
                self.stream_pending = None;
            }
        }
        let v = if self.playing { (self.speed() * sr) as i64 } else { 0 };
        sb.begin_block(self.pos.max(0.0) as u64, if self.reverse { -v } else { v });
    }

    #[inline]
    pub(crate) fn stream_block_end(&mut self) {
        if let Some(sb) = self.track.as_ref().and_then(|t| t.stream.as_ref()) {
            sb.end_block();
            self.stream_expect = Some((std::sync::Arc::as_ptr(sb) as usize, self.pos));
        } else {
            self.stream_expect = None;
            self.stream_pending = None;
        }
    }

    pub fn speed(&self) -> f64 {
        ((1.0 + self.tempo as f64 * self.range as f64 / 100.0 + self.bend as f64) * (1.0 + self.trim)).max(0.0)
    }
    /// The speed without the tempo bend: the tempo fader times the sync rate correction
    /// (the deck header's Stable BPM and Stable Tempo).
    pub fn stable_speed(&self) -> f64 {
        (1.0 + self.tempo as f64 * self.range as f64 / 100.0) * (1.0 + self.trim)
    }
    /// The speed the fader alone asks for (no bend, no rate correction).
    fn fader_speed(&self) -> f64 {
        1.0 + self.tempo as f64 * self.range as f64 / 100.0
    }
    /// Tempo of the track's grid zone at the playhead.
    pub fn track_bpm(&self) -> Option<f64> {
        self.track.as_ref().map(|_| self.grid.bpm_at(self.pos))
    }
    pub fn bpm(&self) -> Option<f64> {
        self.track_bpm().map(|b| b * self.speed())
    }
    /// Length of one beat in track frames, in the grid zone at the playhead.
    pub fn beat_len(&self) -> f64 {
        match &self.track {
            Some(_) => self.grid.beat_len_at(self.pos),
            None => 44100.0,
        }
    }
    /// Beat phase 0..1 of what is heard now (key lock delay taken into account), from the
    /// grid zone at the playhead.
    pub fn phase(&self) -> f64 {
        match &self.track {
            Some(_) => self.grid.phase(self.pos - self.latency),
            None => 0.0,
        }
    }
    /// Beats since the first grid marker at what is heard now (the effects' master clock).
    pub fn beats(&self) -> f64 {
        match &self.track {
            Some(_) => self.grid.beats(self.pos - self.latency),
            None => 0.0,
        }
    }
    pub fn nearest_beat(&self, pos: f64) -> f64 {
        match &self.track {
            Some(_) => self.grid.nearest_beat(pos),
            None => pos,
        }
    }
    /// Key lock in effect at `speed` (Key Lock Mode Scratch switches it off outside -30 %..+50 %).
    pub fn keylock_active(&self, speed: f64) -> bool {
        self.keylock && !(self.keylock_scratch && !(SCRATCH_KEYLOCK_MIN..=SCRATCH_KEYLOCK_MAX).contains(&speed))
    }
    /// HV-109: Traktor's key lock law (Traktor Pro 4.4.1, 0x1406747a0; reference/parity/rea/keylock-stems.md).
    /// The pitch heard, in semitones from the original, while key lock is at work at `speed`, None
    /// when the sound is the plain resampled one (key lock off, stopped, reverse, or beyond the
    /// fade). With `k` the locked key's factor and `s` the speed, the stretcher is given the factor
    /// `p = k / s` (so the heard pitch is `p * s = k`) inside the full window, and
    /// `k / (4 - s)` (normal) or `k / (3 - s)` and `k / (1.4 - s)` (scratch) in the fades, so the
    /// heard pitch `k s / (4 - s)` glides from the locked key to the tempo's own pitch and meets the
    /// plain sound there (for k = 1) with no jump. Normal: locked below 2x, fade 2x..3x, plain above;
    /// scratch: locked 0.7x..1.5x, fades 0.4x..0.7x and 1.5x..2x, plain outside. The factor is
    /// clamped to 0.1..10 as Traktor's.
    pub fn keylock_pitch(&self, speed: f64) -> Option<f64> {
        if !self.keylock || speed <= 0.0 || self.reverse {
            return None;
        }
        let (k, s) = (2f64.powf(self.key_total() / 12.0), speed);
        let p = if !self.keylock_scratch {
            if s < 2.0 {
                k / s
            } else if s <= 3.0 {
                k / (4.0 - s)
            } else {
                return None;
            }
        } else if (0.7..=1.5).contains(&s) {
            k / s
        } else if s > 1.5 && s <= 2.0 {
            k / (3.0 - s)
        } else if (0.4..0.7).contains(&s) {
            k / (1.4 - s)
        } else {
            return None;
        };
        Some(12.0 * (p.clamp(0.1, 10.0) * s).log2())
    }
    /// Does the sound need the stretcher at `speed`, and at what pitch? Not when the stretched sound
    /// would be the plain one (the tempo is the track's own and the key is not moved, or the fade has
    /// reached the tempo's own pitch), and not in reverse. Once in, it stays until the two are
    /// nearly the same (so a rate correction around 1.000 does not switch it on and off).
    fn stretch_wanted(&self, speed: f64) -> bool {
        let Some(h) = self.keylock_pitch(speed) else { return false };
        let engaged = self.kl.as_ref().is_some_and(|k| k.engaged());
        let limit = if engaged { 0.0002 } else { 0.001 };
        // the pitch difference between the stretched and the plain sound, as a ratio
        (2f64.powf((h - 12.0 * speed.log2()) / 12.0) - 1.0).abs() > limit
    }
    /// Whether the key lock is wanted for the block at `speed` and the pitch (semitones) it is to have.
    fn keylock_for(&self, speed: f64, playing: bool) -> (bool, f64) {
        let want = playing && self.stretch_wanted(speed);
        (want, self.keylock_pitch(speed).unwrap_or_else(|| self.key_total()))
    }
    /// The locked key's offset in semitones (semitone buttons plus the Key knob).
    pub fn key_total(&self) -> f64 {
        self.key_shift as f64 + self.key_fine
    }
    /// Set the locked key's offset (Key knob): whole semitones go to the stripe's transposition.
    pub fn set_key_total(&mut self, k: f64) {
        let k = k.clamp(-(KEY_SHIFT_MAX as f64), KEY_SHIFT_MAX as f64);
        self.key_shift = k.round() as i32;
        self.key_fine = k - k.round();
    }
    /// Key Lock (Preserve Pitch) in the mixer channel: locks the key heard now (after a tempo
    /// change), so the Key knob shows it; pressed again it unlocks (manual 1573, 2390-2406).
    pub fn keylock_preserve(&mut self) {
        if self.keylock {
            self.keylock = false;
            return;
        }
        let sp = self.speed().max(1e-3);
        self.keylock = true;
        self.set_key_total(12.0 * sp.log2());
    }
    /// The pitch heard, in semitones from the original (tempo without key lock, else the
    /// transposition).
    pub fn pitch_semitones(&self) -> f64 {
        let sp = self.speed().max(1e-3);
        self.keylock_pitch(sp).unwrap_or(12.0 * sp.log2())
    }
    pub fn load(&mut self, t: Arc<Track>, lib_idx: Option<usize>) {
        self.pos = 0.0;
        self.cue = 0.0;
        if self.playing {
            self.play_why = "a track was loaded onto the deck";
        }
        self.playing = false;
        self.loop_on = false;
        self.loop_in = 0.0;
        self.loop_out = 0.0;
        self.cues.clear();
        self.sel_cue = None;
        self.sel_grid = None;
        self.grid = Grid::single(t.grid_offset, t.bpm, t.sr as f64, t.frames as f64);
        self.grid_locked = false;
        self.grid_user = false;
        self.edits = 0;
        self.flux_pos = None;
        self.qjump = None;
        self.reverse = false;
        self.jump_hold = false;
        self.hold = None;
        self.cup_held = false;
        self.scratch = None;
        self.ended = false;
        self.analysing = false;
        self.analysing_prev = false;
        self.landing = false;
        self.land_s0 = None;
        self.land_c = 0.0;
        self.gain_target = None;
        self.gain_ready = None;
        self.analysed_key = None;
        self.trim = 0.0;
        if let Some(k) = self.kl.as_mut() {
            k.stop();
        }
        // HV-081: the last song's stems go; this song's come when they are ready
        self.stems = None;
        self.stem = [StemCtl::default(); 4];
        self.lib_idx = lib_idx;
        // Loops Auto-Detect Size: a track shorter than this is looped as a whole, with the
        // green loop markers at its start and end (manual 6846-6848; "%3d sec" in the dialog)
        if t.seconds() < self.autodetect_secs && t.frames > 1 {
            self.loop_in = 0.0;
            self.loop_out = t.frames as f64 - 1.0;
            self.loop_on = true;
        }
        self.track = Some(t);
    }
    /// One user-interface frame of `dt` seconds of the gain knob's glide to `gain_target`: 0.15 of its travel a second (the whole
    /// travel in about 7 s at any frame rate, so the level never jumps; HV-214 step 6: it was a quarter of a percent a FRAME).
    pub fn step_gain_ramp(&mut self, dt: f64) {
        if let Some(t) = self.gain_target {
            let step = (0.15 * dt.clamp(0.0, 0.25)) as f32;
            let g = self.gain;
            if (t - g).abs() <= step {
                self.gain = t;
                self.gain_target = None;
            } else {
                self.gain = g + step * (t - g).signum();
            }
        }
    }
    pub fn eject(&mut self) {
        self.track = None;
        self.trim = 0.0;
        self.fader_tempo = None;
        self.lib_idx = None;
        if self.playing {
            self.play_why = "the deck was ejected";
        }
        self.playing = false;
        self.loop_on = false;
        self.pos = 0.0;
        self.flux_pos = None;
        self.hold = None;
        self.cues.clear();
        self.sel_cue = None;
    }
    pub fn remaining_secs(&self) -> f64 {
        match &self.track {
            Some(t) => ((t.frames as f64 - self.pos) / t.sr as f64 / self.speed().max(0.01)).max(0.0),
            None => 0.0,
        }
    }
    pub fn elapsed_secs(&self) -> f64 {
        match &self.track {
            Some(t) => self.pos / t.sr as f64,
            None => 0.0,
        }
    }

    /// Render one frame of this deck, before the channel strip: the track at the playhead,
    /// resampled to the output rate.
    #[inline]
    fn next_frame(&mut self, out_sr: f64) -> [f32; 2] {
        let Some(t) = &self.track else { return [0.0; 2] };
        if !self.playing {
            self.latency = 0.0;
            return [0.0; 2];
        }
        let end = t.frames as f64 - 1.0;
        let i = self.pos.floor() as usize;
        let fr = (self.pos - i as f64) as f32;
        let (l0, r0) = t.frame(i);
        let (l1, r1) = t.frame(i + 1);
        let mut s = [l0 + (l1 - l0) * fr, r0 + (r1 - r0) * fr];
        let at_end = self.pos >= end;
        if at_end {
            // Stop playback at end of track off: the deck keeps playing silence at the end
            s = [0.0; 2];
        }
        let step = self.speed() * t.sr as f64 / out_sr;
        self.advance(step, end, at_end);
        self.latency = 0.0;
        s
    }

    /// Move the playhead on by one output frame of `step` track frames: loops, reverse, the Flux
    /// timeline, the Beat Tick and the end of the track. The one place the playhead moves in
    /// playback, so the silent simulation (`advance_silent`) goes the same way.
    #[inline]
    fn advance(&mut self, step: f64, end: f64, at_end: bool) {
        // the Flux timeline always runs forward at the playing speed
        if let Some(f) = &mut self.flux_pos {
            *f = (*f + step).min(end);
        }
        let len = self.loop_out - self.loop_in;
        if self.reverse {
            self.pos -= step;
            if self.loop_on && len > 0.0 && self.pos < self.loop_in {
                self.pos += len;
            }
            if self.pos < 0.0 {
                self.pos = 0.0;
            }
        } else {
            self.pos += step;
            // HV-099: a QUANT jump on its frame; what went past the fire point carries over,
            // so the phase is exact to the sample
            if let Some(q) = self.qjump {
                if self.pos >= q.fire {
                    self.pos = q.target + (self.pos - q.fire);
                    self.qjump = None;
                    self.qjump_fired = true;
                    if q.set_loop {
                        self.loop_in = q.loop_in;
                        self.loop_out = q.loop_out;
                        self.loop_on = true;
                    } else if self.loop_on && (self.pos < self.loop_in || self.pos >= self.loop_out) {
                        self.loop_on = false;
                        self.resync = true;
                    }
                }
            }
            let len = self.loop_out - self.loop_in;
            if self.loop_on && len > 0.0 && self.pos >= self.loop_out {
                self.pos -= len;
            }
            if self.beat_tick && self.pos >= self.tick_next {
                // started by the mixing loop on this sample (see Engine::render)
                self.tick_fire_at = Some(self.frame_idx);
                self.tick_next = f64::MAX;
            }
        }
        if self.pos >= end {
            self.pos = end;
            if !at_end {
                self.ended = true;
            }
            if self.stop_at_end && self.flux_pos.is_none() {
                if self.playing {
                    self.diag.stop(crate::playdiag::Why::End);
                }
                self.playing = false;
            }
        }
    }

    /// HV-145: stems come onto a deck that has had none (Wait for full: the song played as the full mix meanwhile): the
    /// hand-over is a short crossfade from the song's plain sound to the stems, at the same playhead, so it cannot click
    /// whatever the stems differ by (a separation is not exact, and a stem control moved while waiting takes effect now).
    /// Returns the pack that was there.
    pub(crate) fn install_stems(&mut self, mut p: Option<Box<StemPack>>) -> Option<Box<StemPack>> {
        // HV-192 diagnostic: a pack installed or taken away (counters only)
        self.diag.set_pack(if p.is_some() { crate::playdiag::Pack::Playing } else { crate::playdiag::Pack::None });
        if let (Some(pk), None) = (p.as_mut(), self.stem_pack.as_ref()) {
            if self.playing {
                pk.fade_total = (pk.sr * HANDOVER_SECS) as usize;
                pk.fade_left = pk.fade_total;
            }
        }
        std::mem::replace(&mut self.stem_pack, p)
    }

    /// Render `frames` frames of this deck into `buf` (before the channel strip): the plain
    /// resampled sound, then the key lock stretched in where it is wanted. A stem deck
    /// (HV-081) renders its stems instead: `buf` gets what goes through the deck's FX, `dry`
    /// what goes round them, and the return says whether `dry` has any sound.
    pub(crate) fn render_frames(&mut self, buf: &mut Vec<[f32; 2]>, dry: &mut Vec<[f32; 2]>, frames: usize, out_sr: f64) -> bool {
        buf.clear();
        dry.clear();
        // HV-020: a Remix Deck plays its cells instead of a track
        if self.rmx.on {
            let Deck { remix, rmx, rmx_st, rmx_rt, playing, rmx_clock, .. } = self;
            rmx_rt.render(remix.as_deref(), rmx, rmx_st, *playing, *rmx_clock, out_sr as f32, buf, frames);
            return false;
        }
        let Some(track) = self.track.clone() else { return false };
        if let Some(mut pack) = self.stem_pack.take() {
            // HV-192 diagnostic: the state the deck is in, said only when it changes
            self.diag.set_pack(if self.stems_off {
                crate::playdiag::Pack::FellBackOff
            } else if !pack.fits(&track) {
                crate::playdiag::Pack::FellBackNoFit
            } else if (pack.sr as f64 - out_sr).abs() >= 0.5 {
                crate::playdiag::Pack::FellBackRate
            } else {
                crate::playdiag::Pack::Playing
            });
            if !self.stems_off && pack.fits(&track) && (pack.sr as f64 - out_sr).abs() < 0.5 {
                crate::cbmarks::mark(crate::cbmarks::Sec::Decks);
                let live = self.render_stems(&track, &mut pack, buf, dry, frames, out_sr);
                crate::cbmarks::mark(crate::cbmarks::Sec::Stems);
                self.stem_pack = Some(pack);
                return live;
            }
            self.stem_pack = Some(pack);
        }
        let playing0 = self.playing;
        let (pos0, speed) = (self.pos, self.speed());
        let (want, key) = self.keylock_for(speed, playing0);
        let lp = LoopSpan { on: self.loop_on, start: self.loop_in, end: self.loop_out };
        // HV-099: a QUANT jump inside the block splits it: each part is one stretch of the
        // stream (the second starts at the jump, which the key lock takes as a cut)
        let (mut seg, mut seg_pos0, mut seg_lp) = (0usize, pos0, lp);
        for n in 0..frames {
            self.frame_idx = n;
            let before = self.pos;
            buf.push(self.next_frame(out_sr));
            if self.qjump_fired {
                self.qjump_fired = false;
                // the first part ends where the playhead was going, before the jump
                let end = before + self.speed() * track.sr as f64 / out_sr;
                if let Some(kl) = self.kl.as_mut() {
                    if playing0 {
                        kl.process(&Block { track: &*track, out_sr, pos0: seg_pos0, pos1: end, speed, key, want, lp: seg_lp }, &mut buf[seg..n + 1]);
                    }
                }
                seg = n + 1;
                seg_pos0 = self.pos;
                seg_lp = LoopSpan { on: self.loop_on, start: self.loop_in, end: self.loop_out };
            }
        }
        let pos1 = self.pos;
        crate::cbmarks::mark(crate::cbmarks::Sec::Decks);
        if let Some(kl) = self.kl.as_mut() {
            if playing0 {
                if seg < frames {
                    kl.process(&Block { track: &*track, out_sr, pos0: seg_pos0, pos1, speed, key, want, lp: seg_lp }, &mut buf[seg..]);
                }
            } else {
                kl.stop();
            }
        }
        crate::cbmarks::mark(crate::cbmarks::Sec::Stretch);
        false
    }

    /// HV-081: one block of a stem deck. The playhead moves as for the song (`advance`); each
    /// stem is read there, stretched by its own key lock, set to its volume and filtered, then
    /// split by its FX send between `buf` (through the deck's FX) and `dry`; a Stems file's
    /// mastering (rc.40) sets one gain on both from their sum. Whether `dry` has sound.
    fn render_stems(&mut self, track: &Track, pack: &mut StemPack, buf: &mut Vec<[f32; 2]>, dry: &mut Vec<[f32; 2]>, frames: usize, out_sr: f64) -> bool {
        let playing0 = self.playing;
        let (pos0, speed) = (self.pos, self.speed());
        let (want_all, key) = self.keylock_for(speed, playing0);
        // HV-094 (overnight 15-16 Nov, the Yoga): a stem deck that came on (a load, or its real stems
        // replacing the blank ones) started all four stretchers in one callback: four primes, 20 ms of
        // a 10.7 ms period. One stem primes per block (the others play plain for the few blocks that
        // takes, and come in cross-faded as a key lock does), so the cost is spread over four blocks.
        let mut priming = false;
        let wants: [bool; 4] = std::array::from_fn(|k| {
            if !want_all {
                return false;
            }
            if pack.kl[k].needs_prime() {
                if priming {
                    return false;
                }
                priming = true;
            }
            true
        });
        let lp = LoopSpan { on: self.loop_on, start: self.loop_in, end: self.loop_out };
        for b in pack.bufs.iter_mut() {
            b.clear();
        }
        let fading = pack.fade_left > 0;
        pack.song.clear();
        let end = track.frames as f64 - 1.0;
        let (mut seg, mut seg_pos0, mut seg_lp) = (0usize, pos0, lp);
        for n in 0..frames {
            self.frame_idx = n;
            if !self.playing {
                self.latency = 0.0;
                for b in pack.bufs.iter_mut() {
                    b.push([0.0; 2]);
                }
                if fading {
                    pack.song.push([0.0; 2]);
                }
                continue;
            }
            let i = self.pos.floor() as usize;
            let fr = (self.pos - i as f64) as f32;
            let at_end = self.pos >= end;
            if fading {
                let ((l0, r0), (l1, r1)) = (track.frame(i), track.frame(i + 1));
                pack.song.push(if at_end { [0.0; 2] } else { [l0 + (l1 - l0) * fr, r0 + (r1 - r0) * fr] });
            }
            for (b, st) in pack.bufs.iter_mut().zip(pack.stems.iter()) {
                let (l0, r0) = st.frame(i);
                let (l1, r1) = st.frame(i + 1);
                b.push(if at_end { [0.0; 2] } else { [l0 + (l1 - l0) * fr, r0 + (r1 - r0) * fr] });
            }
            let step = self.speed() * track.sr as f64 / out_sr;
            let before = self.pos;
            self.advance(step, end, at_end);
            self.latency = 0.0;
            // HV-099: a QUANT jump splits the block for the stems' key locks, as for the song
            if self.qjump_fired {
                self.qjump_fired = false;
                if playing0 {
                    for k in 0..4 {
                        pack.kl[k].process(&Block { track: &*pack.stems[k], out_sr, pos0: seg_pos0, pos1: before + step, speed, key, want: wants[k], lp: seg_lp }, &mut pack.bufs[k][seg..n + 1]);
                    }
                }
                seg = n + 1;
                seg_pos0 = self.pos;
                seg_lp = LoopSpan { on: self.loop_on, start: self.loop_in, end: self.loop_out };
            }
        }
        let pos1 = self.pos;
        for k in 0..4 {
            if playing0 {
                if seg < frames {
                    pack.kl[k].process(&Block { track: &*pack.stems[k], out_sr, pos0: seg_pos0, pos1, speed, key, want: wants[k], lp: seg_lp }, &mut pack.bufs[k][seg..]);
                }
            } else {
                pack.kl[k].stop();
            }
        }
        let send: [f32; 4] = std::array::from_fn(|k| self.stem[k].send());
        pack.set_debleed(self.stems_debleed);
        for k in 0..4 {
            pack.filt[k].set(self.stem[k].filter_on, self.stem[k].filter, out_sr as f32);
            // HV-096: the stem's gain moves there over a few ms (bit-identical while still)
            pack.ramp[k].set(self.stem[k].gain());
        }
        // a stem is heard while its gain or its ramp is above nothing
        let heard: [bool; 4] = std::array::from_fn(|k| pack.ramp[k].value() > 0.0 || pack.ramp[k].moving());
        let live = (0..4).any(|k| heard[k] && send[k] < 1.0);
        for n in 0..frames {
            let raw = if self.stems_debleed != combine_engine::stems::DeBleedPreset::Off {
                pack.process_debleed_frame([pack.bufs[0][n], pack.bufs[1][n], pack.bufs[2][n], pack.bufs[3][n]])
            } else {
                [pack.bufs[0][n], pack.bufs[1][n], pack.bufs[2][n], pack.bufs[3][n]]
            };
            let (mut f, mut d) = ([0.0f32; 2], [0.0f32; 2]);
            for k in 0..4 {
                if !heard[k] {
                    // a muted stem's level counts as silence (its RMS reads -120 dBFS)
                    self.stem_lv[k].add([0.0; 2]);
                    continue;
                }
                let g = pack.ramp[k].next();
                let s = raw[k];
                let mut xs = [0.0f32; 2];
                for c in 0..2 {
                    let x = pack.filt[k].tick(c, s[c] * g);
                    xs[c] = x;
                    f[c] += x * send[k];
                    d[c] += x * (1.0 - send[k]);
                }
                self.stem_lv[k].add(xs);
            }
            // rc.40: a Stems file's mastering on the stems' sum (both paths, one gain)
            if let Some(m) = pack.master.as_mut() {
                let g = m.gain([f[0] + d[0], f[1] + d[1]]);
                f = [f[0] * g, f[1] * g];
                d = [d[0] * g, d[1] * g];
            }
            // HV-145: the hand-over crossfade (the song's plain sound out, the stems in)
            if fading && pack.fade_left > 0 {
                let a = ((pack.fade_total - pack.fade_left) as f32 / pack.fade_total.max(1) as f32).min(1.0);
                let s = pack.song.get(n).copied().unwrap_or([0.0; 2]);
                f = [a * f[0] + (1.0 - a) * s[0], a * f[1] + (1.0 - a) * s[1]];
                d = [a * d[0], a * d[1]];
                pack.fade_left -= 1;
            }
            buf.push(f);
            if live {
                dry.push(d);
            }
        }
        live
    }

    /// Move the playhead `frames` output frames on as playback would, without making sound:
    /// the control logic's long-run tests drive the decks this way.
    #[cfg(test)]
    pub(crate) fn advance_silent(&mut self, frames: usize, out_sr: f64) {
        let Some(t) = &self.track else { return };
        let (end, sr) = (t.frames as f64 - 1.0, t.sr as f64);
        for n in 0..frames {
            if !self.playing {
                break;
            }
            let at_end = self.pos >= end;
            let step = self.speed() * sr / out_sr;
            self.frame_idx = n;
            self.advance(step, end, at_end);
        }
    }

    /// Beat Tick sample (headphones only).
    #[inline]
    fn tick_sample(&mut self, out_sr: f32) -> f32 {
        if self.tick_t >= TICK_SECS {
            return 0.0;
        }
        let t = self.tick_t;
        self.tick_t += 1.0 / out_sr;
        let env = 1.0 - t / TICK_SECS;
        (2.0 * PI * TICK_HZ * t).sin() * env * env * TICK_LEVEL
    }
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
    deck_buf: [Vec<[f32; 2]>; NDECKS],
    /// HV-081: a stem deck's dry path (its stems that go round the deck's FX), and whether it
    /// has sound this block.
    deck_dry: [Vec<[f32; 2]>; NDECKS],
    deck_dry_live: [bool; NDECKS],
    /// Limiter/Boost Type (Mixer.Intern.Limiter.Select = 1 = Transparent).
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
    lr_track: usize,
    lr_expect: Option<f64>,
    lr_last_bpm: f64,
    /// AUDIO RECORDER GAIN knob (0.5 = 0 dB) and its level meter.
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
    clock_tick_t: f32,
    clock_tick_accent: bool,
    /// Transport > Only On-Air Decks can be Tempo Master. Off for a new install, as in the original
    /// (OnAirDecksMaster = 0). The person's own Traktor setup has it on: their saved `mx_on_air`
    /// line wins, and a settings file from before `defaults_v` 2 without that line is read as on.
    pub on_air_master: bool,
    qualified_prev: [bool; NDECKS],
    /// LOOP RECORDER.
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
    level_seen: u32,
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
fn wrap_half(x: f64) -> f64 {
    let d = x.rem_euclid(1.0);
    if d > 0.5 { d - 1.0 } else { d }
}

/// Tempo master: a deck, or the Master Clock (None).
pub fn master_name(m: Option<usize>) -> &'static str {
    match m {
        Some(d) => ["DECK A", "DECK B", "DECK C", "DECK D"][d.min(3)],
        None => "CLOCK",
    }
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
        }
    }

    /// Master Clock tempo now (with the bend buttons).
    pub fn clock_tempo(&self) -> f64 {
        self.clock_bpm * (1.0 + self.clock_bend as f64 * BEND_AMOUNT as f64 * self.bend_sens as f64 / 100.0)
    }
    /// Tempo of the tempo master (deck, or the Master Clock).
    pub fn master_bpm(&self) -> f64 {
        match self.master_deck {
            Some(m) => self.decks[m].bpm().unwrap_or(self.clock_bpm),
            None => self.clock_tempo(),
        }
    }
    /// HV-294: the playing tempo master's grid beat, when it is another deck than `d` (touch jump, setting B).
    pub fn master_beats_for(&self, d: usize) -> Option<f64> {
        self.master_deck.filter(|&m| m != d && self.decks[m].playing && self.decks[m].track.is_some()).map(|m| self.decks[m].beats())
    }
    /// Beat phase 0..1 of the tempo master.
    /// What the app's deck housekeeping does every frame for stabs (`Deck::release_stab_if_due`), for the tests that
    /// drive a mirror engine without the app.
    #[cfg(test)]
    pub fn deck_release_for_test(&mut self) {
        for d in self.decks.iter_mut() {
            d.release_stab_if_due();
        }
    }
    pub fn master_phase(&self) -> f64 {
        match self.master_deck {
            Some(m) => self.decks[m].phase(),
            None => self.fx_clock.rem_euclid(1.0),
        }
    }
    /// Set the Master Clock tempo (display entry, TAP, Tempo Up / Down). With a deck as tempo
    /// master, the deck's tempo is moved to it (**estimated**), so the clock keeps following it.
    pub fn set_clock_bpm(&mut self, bpm: f64) {
        let bpm = bpm.clamp(CLOCK_MIN_BPM, CLOCK_MAX_BPM);
        self.clock_bpm = bpm;
        if let Some(m) = self.master_deck {
            let d = &mut self.decks[m];
            if let Some(tb) = d.track_bpm() {
                d.tempo = (((bpm / tb - 1.0) * 100.0 / d.range as f64) as f32).clamp(-1.0, 1.0);
            }
        }
    }
    /// The Master Control panel's MASTER button: the Master Clock becomes tempo master (AUTO off).
    pub fn clock_as_master(&mut self) {
        self.auto_master = false;
        self.master_deck = None;
    }
    /// HV-089: SYNC pressed on the deck that is tempo master (it went on, or off when it was
    /// already lit): the Master Clock takes over at the deck's tempo, with its beat where the
    /// deck's is (the effects' clock already runs on the master deck's beat grid), so nothing
    /// jumps; the deck turns from MASTER to SYNC and follows the clock; the clock holds the tempo
    /// (AUTO off, as the clock's own MASTER button does) until it is changed or a deck's MASTER
    /// is pressed. From the screen, the X1, the keyboard and MIDI alike (all set the deck's SYNC).
    fn sync_hands_to_clock(&mut self) {
        if !self.sync_to_clock {
            return;
        }
        let Some(m) = self.master_deck else { return };
        let d = &self.decks[m];
        if d.sync == d.sync_prev || d.track.is_none() {
            return;
        }
        if let Some(b) = d.bpm().filter(|b| *b > 1.0) {
            self.clock_bpm = b.clamp(CLOCK_MIN_BPM * 0.5, CLOCK_MAX_BPM * 2.0);
        }
        if let Some(m0) = self.master_deck.filter(|&m| self.decks[m].playing) {
            self.fx_clock = self.decks[m0].beats();
        }
        self.master_deck = None;
        self.auto_master = false;
        let d = &mut self.decks[m];
        d.sync = true;
        // not a fresh press for the alignment below: the deck is already where the clock is
        d.sync_prev = true;
    }

    /// A deck's MASTER button. With AUTO on, a stopped deck is ignored: Traktor shows no change
    /// and the deck does not become master (1.F3). AUTO off takes any loaded deck. A lit SYNC
    /// stays lit (HV-033): the master follows nobody, and the deck follows again when another
    /// deck is master.
    pub fn set_master_deck(&mut self, d: usize) {
        if self.decks[d].track.is_some() && (!self.auto_master || self.decks[d].playing) {
            self.master_deck = Some(d);
        }
    }
    /// A deck is heard on the main output: its channel fader is up and the crossfader lets it
    /// through ("on-air", manual 1702-1704).
    pub fn on_air(&self, i: usize) -> bool {
        // External mixing: the channel faders and crossfader are on the hardware mixer, out of
        // sight, so a deck counts as heard (Traktor syncs normally with Only On-Air Decks can be
        // Tempo Master on in External mode). The internal ones are bypassed and say nothing.
        if self.mixing == MixingMode::External {
            return true;
        }
        let d = &self.decks[i];
        let (gl, gr) = Self::xf_gains(self.xfader, self.xf_curve);
        let xg = match d.xf_side {
            XfSide::Left => gl,
            XfSide::Right => gr,
            XfSide::Thru => 1.0,
        };
        d.volume > 0.01 && xg > 0.01
    }

    /// The limiter of the mixing mode in use (the Internal or the External Mixing Mode section of
    /// the Mixer page): its Enabled switch and its type. The LIMITER / BOOST label under MAIN and
    /// the Maximizer page act on this one (manual 747-750, 2102-2105, 7163-7167).
    pub fn active_limiter(&mut self) -> (&mut bool, LimiterType) {
        if self.mixing == MixingMode::External {
            (&mut self.ext.limiter, self.ext.limiter_type)
        } else {
            (&mut self.limiter_on, self.limiter_type)
        }
    }
    /// The Maximizer runs in the mixing mode in use (selected as the type and Enabled).
    pub fn maximizer_active(&mut self) -> bool {
        let (on, t) = self.active_limiter();
        *on && t == LimiterType::Maximizer
    }
    /// Select the Maximizer and enable it in the mixing mode in use.
    pub fn use_maximizer(&mut self) {
        if self.mixing == MixingMode::External {
            self.ext.limiter_type = LimiterType::Maximizer;
            self.ext.limiter = true;
        } else {
            self.limiter_type = LimiterType::Maximizer;
            self.limiter_on = true;
        }
    }

    /// Copy the master switches and transport preferences onto the decks (each block, and by
    /// the user interface before it calls deck actions).
    pub fn push_switches(&mut self) {
        let (snap, quant, cup, stop, ks, ad) = (self.snap, self.quant, self.cup_release, self.stop_at_end, self.keylock_scratch, self.autodetect_secs);
        for d in self.decks.iter_mut() {
            d.snap = snap;
            d.quant = quant;
            d.cup_release = cup;
            d.stop_at_end = stop;
            d.keylock_scratch = ks;
            d.autodetect_secs = ad;
        }
    }

    /// Change the output sample rate (when another sound card is chosen).
    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.out_sr).abs() > 0.5 {
            self.out_sr = sr;
            self.fx.set_rate(sr);
            for d in self.decks.iter_mut() {
                d.mfx = fx::MixerFxProc::new(sr);
                if d.kl.is_some() {
                    d.kl = Some(Box::new(Keylock::new(sr)));
                }
                // no stream runs here: the stem stretchers are made again for the new rate
                if let Some(p) = d.stem_pack.take() {
                    d.stem_pack = Some(StemPack::new(p.stems.clone(), sr));
                }
            }
        }
    }

    /// Make the key lock stretchers (they allocate). Called where the engine is made, off the audio
    /// thread (rt::pair), and by the tests; a deck without one plays plain resampled sound.
    pub fn pool_prepare(&mut self) {
        if self.pool.is_none() {
            self.pool = crate::workpool::Pool::new(crate::workpool::Pool::default_workers()).map(std::sync::Arc::new);
        }
    }

    pub fn stretch_prepare(&mut self) {
        let sr = self.out_sr;
        for d in self.decks.iter_mut() {
            if d.kl.is_none() {
                d.kl = Some(Box::new(Keylock::new(sr)));
            }
        }
    }

    /// Allocate effect instances for the channels assigned to the FX units, for an engine used
    /// on one thread (the tests). The app's audio engine gets them from rt::Link instead.
    #[cfg(test)]
    pub fn fx_prepare(&mut self) {
        let mut a = [[false; fx::NUNITS]; NDECKS];
        for d in 0..NDECKS {
            a[d] = self.decks[d].fx;
        }
        self.fx.prepare(a);
    }

    /// Memory the engine keeps for rendering (block buffers, loop recorder, effect instances),
    /// for the long-run test.
    #[cfg(test)]
    pub fn footprint(&self) -> usize {
        let bufs: usize = self.deck_buf.iter().map(|b| b.capacity()).sum();
        let procs = (0..fx::NUNITS)
            .flat_map(|u| (0..NDECKS).flat_map(move |d| (0..3).map(move |s| (u, d, s))))
            .filter(|&(u, d, s)| self.fx.units[u].proc_kind(d, s).is_some())
            .count();
        bufs * 8 + self.looprec.capacity() * 24 + procs
    }

    /// Crossfader gains (left, right). Estimated curve, see MECHANICS.md.
    pub fn xf_gains(pos: f32, curve: f32) -> (f32, f32) {
        let x = (pos.clamp(-1.0, 1.0) + 1.0) * 0.5;
        let w = 1.0 - 0.96 * curve.clamp(0.0, 1.0);
        let l = (PI * 0.5 * ((1.0 - x) / w).clamp(0.0, 1.0)).sin();
        let r = (PI * 0.5 * (x / w).clamp(0.0, 1.0)).sin();
        (l, r)
    }

    pub fn start_auto_fade(&mut self, to_right: bool) {
        self.xf_target = Some(if to_right { 1.0 } else { -1.0 });
    }

    /// Automatic Tempo Master Assignment (AUTO, manual 1686-1694): a deck that starts playing
    /// becomes the tempo master when the current master is not playing; when the master deck
    /// stops or ends, a playing synced deck takes over; when none is left, the Master Clock does.
    /// With Only On-Air Decks can be Tempo Master, only decks heard on the main output count.
    /// AUTO off: the master stays as chosen (a deck that is unloaded hands over to the clock).
    pub fn update_master(&mut self) {
        let q: [bool; NDECKS] = std::array::from_fn(|i| {
            let d = &self.decks[i];
            d.playing && d.track.is_some() && !(self.mute_cd && i >= 2) && (!self.on_air_master || self.on_air(i))
        });
        let prev = self.qualified_prev;
        self.qualified_prev = q;
        if !self.auto_master {
            if let Some(m) = self.master_deck {
                if self.decks[m].track.is_none() {
                    self.master_deck = None;
                }
            }
            return;
        }
        if let Some(m) = self.master_deck {
            if q[m] {
                return;
            }
        }
        let cur = self.master_deck;
        // a deck that becomes the tempo master by AUTO has nothing to follow and plays on at its
        // tempo. Its SYNC stays lit (HV-033, the user's requirement; Traktor puts it out), so
        // the next track loaded onto it follows the master of that time.
        if let Some(s) = (0..NDECKS).find(|&i| q[i] && self.decks[i].sync && Some(i) != cur) {
            self.master_deck = Some(s);
            return;
        }
        if let Some(s) = (0..NDECKS).find(|&i| q[i] && !prev[i]) {
            // HV-230: while Loop Deck loops play, a deck that starts without SYNC does not take the tempo master from the Master Clock: it plays
            // at its own tempo and every loop stays as it is (a master change re-times all of them, one key lock stretcher each). SYNC on, or
            // the MASTER button (`set_master_deck`), behave as before; with no loop playing the rule above is unchanged.
            if !self.decks[s].sync && self.loops_active() {
                self.loops_kept_clock = self.loops_kept_clock.wrapping_add(1);
                self.master_deck = None;
                return;
            }
            self.master_deck = Some(s);
            return;
        }
        self.master_deck = None;
    }

    /// HV-230: a Loop Deck loop is playing, or on its way to play (armed or recording).
    pub fn loops_active(&self) -> bool {
        self.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| matches!(l.rec.state, looprec::State::Armed | looprec::State::Recording) || (l.rec.state == looprec::State::Ready && l.rec.playing)))
    }

    // ---- Sync (manual: Tempo Master, Sync Modes) ------------------------------------------
    //
    // A deck with SYNC on follows the tempo master, a playing deck or the Master Clock.
    //  * Tempo: the deck's speed is set to master BPM / track BPM every block. The fader holds an
    //    f32 inside its range; `Deck::trim` carries the exact f64 value (and whatever lies beyond
    //    the range), so the rate is right to the last digit.
    //  * Phase (BeatSync): the beat phase of the deck is compared with the master's every block and
    //    the deck's rate is nudged to pull it in (a few tenths of a percent for a millisecond of
    //    error: a first-order loop), so there are no jumps and no pitch to hear with key lock.
    //    Only a press of SYNC, a deck starting to play, leaving a loop, or an error beyond a
    //    fraction of a beat (a jump the player made) moves the playhead.
    //  * TempoSync follows the tempo only; the phase is aligned when SYNC is pressed.

    /// Does the tempo master have a beat to follow? (A deck needs a track; the clock always does.)
    fn master_ready(&self) -> bool {
        self.master_deck.is_none_or(|m| self.decks[m].track.is_some())
    }

    /// Match deck `i` to the tempo master (a deck or the Master Clock); with `phase`, also line up
    /// its beats.
    pub fn sync_deck(&mut self, i: usize, phase: bool) {
        if self.master_deck == Some(i) || self.decks[i].track.is_none() || !self.master_ready() {
            return;
        }
        self.follow_tempo(i, false);
        // pressing SYNC aligns the phase in both modes (manual, Preferences > Transport > Sync Mode)
        if phase && self.phase_moves(i) {
            self.align_phase(i);
        }
    }

    /// Set deck `i`'s speed to the master's tempo exactly. With `ignore_bend` (BeatSync) the bend
    /// buttons do nothing: the phase belongs to the beat grid, not to the hand.
    fn follow_tempo(&mut self, i: usize, ignore_bend: bool) -> Option<()> {
        let mbpm = self.master_bpm();
        let d = &mut self.decks[i];
        let need = mbpm / d.track_bpm()?; // speed this deck needs
        // the fader's own position is kept, to come back to when SYNC ends on a stopped deck
        d.fader_tempo.get_or_insert(d.tempo);
        d.tempo = (((need - 1.0) * 100.0 / d.range as f64) as f32).clamp(-1.0, 1.0);
        let base = d.fader_speed() + if ignore_bend { d.bend as f64 } else { 0.0 };
        d.trim = if base > 1e-6 { need / base - 1.0 } else { 0.0 };
        Some(())
    }

    /// SYNC is off on deck `i`, or deck `i` is the tempo master: a stopped deck goes back to the
    /// tempo fader's own position (Traktor); a playing deck keeps the tempo it was synced to, and
    /// so does the tempo master, SYNC lit or not (the Master Clock follows its tempo, and its
    /// fader is the user's again).
    fn release_fader(&mut self, i: usize) {
        let master = self.master_deck == Some(i);
        let d = &mut self.decks[i];
        if d.sync && !master {
            return; // still on, only waiting (no track, or no master to follow yet)
        }
        if let Some(t) = d.fader_tempo.take() {
            if !d.playing && !master {
                d.tempo = t;
            }
        }
    }

    /// Move deck `i` to the nearest place where its beats fall on the master's.
    fn align_phase(&mut self, i: usize) {
        let target = self.master_phase();
        let d = &mut self.decks[i];
        // phase from the grid zone at the playhead (multi-marker beatgrids, manual 1735-1738)
        let diff = wrap_half(target - d.grid.phase(d.pos - d.latency));
        let bl = d.beat_len();
        let mut np = d.pos + diff * bl;
        // at the very start of a song move forward one beat instead of before the start
        while np < 0.0 && bl > 0.0 {
            np += bl;
        }
        // HV-168: inside an active loop the lined-up place is wrapped into it (a whole number of beats, as the loop is
        // played), so a cue inside a loop stays inside it
        if d.loop_on && d.loop_out > d.loop_in && d.pos >= d.loop_in && d.pos < d.loop_out && (np < d.loop_in || np >= d.loop_out) {
            np = d.loop_in + (np - d.loop_in).rem_euclid(d.loop_out - d.loop_in);
        }
        d.pos = np;
    }

    /// HV-168: phase may be moved on deck `i`: not while the deck, or the deck that is the tempo master, loops less
    /// than one beat (a fraction-of-a-beat loop has no steady beat to line up to: Traktor keeps its beat, Mixxx turns
    /// its trim off).
    fn phase_moves(&self, i: usize) -> bool {
        let short = |d: &Deck| d.loop_on && d.loop_out > d.loop_in && d.loop_out - d.loop_in < d.beat_len() - 1e-6;
        !short(&self.decks[i]) && self.master_deck.is_none_or(|m| m == i || !short(&self.decks[m]))
    }

    /// The master has a beat phase that moves: a playing deck, or the Master Clock.
    fn master_runs(&self) -> bool {
        self.master_deck.is_none_or(|m| self.decks[m].playing)
    }

    /// One block of following the master for deck `i` (tempo, and in BeatSync the phase).
    fn lock_deck(&mut self, i: usize) {
        let phase_lock = self.beat_sync;
        if self.follow_tempo(i, phase_lock).is_none() {
            return;
        }
        // HV-185 SYNC landing: the tempo ramps from the speed before the landing to the master's, whatever the gap, at the rate a
        // full 6 % Glide uses (6 % in `PHASE_LOCK_SECS`); it never steps
        let base_trim = self.decks[i].trim;
        if self.decks[i].landing {
            let need = self.master_bpm() / self.decks[i].track_bpm().unwrap_or(f64::NAN);
            if let Some(s0) = self.decks[i].land_s0.take() {
                self.decks[i].land_c = if need.is_finite() && need > 0.0 { s0 / need - 1.0 } else { 0.0 };
            }
            let step = GLIDE_MAX / PHASE_LOCK_SECS * self.block_secs;
            let c = self.decks[i].land_c;
            self.decks[i].land_c = c - c.clamp(-step, step);
            // the speed is the match times (1 + what is left to ramp): exact, whatever the fader's own position
            self.decks[i].trim = (1.0 + base_trim) * (1.0 + self.decks[i].land_c) - 1.0;
        }
        if !(phase_lock && self.decks[i].playing && self.master_runs()) {
            return;
        }
        if !self.phase_moves(i) {
            return; // tempo only
        }
        let e = wrap_half(self.master_phase() - self.decks[i].phase()); // beats; > 0: the deck is behind
        if self.decks[i].stab_unaligned {
            // HV-168 Performative: a cue stab is not corrected while it is held (PLAY lines it up, `control_block`).
            if !self.cue_stab_glide && !self.decks[i].landing {
                return;
            }
            // Glide: decided once, at the start: a stab within the dead zone is never corrected (the deck keeps its
            // offset until it stops or SYNC is pressed); a bigger one is pulled in, at most 6 %
            if !self.decks[i].glide_decided {
                self.decks[i].glide_decided = true;
                self.decks[i].glide_on = e.abs() > GLIDE_DEAD_BEATS;
            }
            if !self.decks[i].glide_on {
                return;
            }
            let secs = e * 60.0 / self.master_bpm().max(1.0);
            if self.decks[i].landing {
                // the tempo ramp and, on top of it, the phase pull (inside 6 %)
                if secs.abs() < GLIDE_DONE_SECS && self.decks[i].land_c.abs() < 1e-9 {
                    let d = &mut self.decks[i];
                    d.landing = false;
                    d.stab_unaligned = false;
                    d.glide_on = false;
                    d.glide_decided = false;
                    return;
                }
                let ramp = (1.0 + base_trim) * (1.0 + self.decks[i].land_c) - 1.0;
                // the phase pull may only use the headroom the tempo ramp leaves under 6 % (HV-185: the first step of the Yoga check was 9.46 %,
                // 5 % of ramp plus 4.46 % of pull): the speed is never more than 6 % off the master at any block of the landing
                let head = (GLIDE_MAX - self.decks[i].land_c.abs()).max(0.0);
                self.decks[i].trim = ramp + (secs / PHASE_LOCK_SECS).clamp(-head, head);
                return;
            }
            if secs.abs() < GLIDE_DONE_SECS {
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
                return;
            }
            self.decks[i].trim += (secs / PHASE_LOCK_SECS).clamp(-GLIDE_MAX, GLIDE_MAX);
            return;
        }
        if e.abs() > PHASE_SNAP_BEATS {
            self.align_phase(i);
            return;
        }
        let secs = e * 60.0 / self.master_bpm().max(1.0);
        self.decks[i].trim += (secs / PHASE_LOCK_SECS).clamp(-PHASE_LOCK_MAX, PHASE_LOCK_MAX);
    }

    /// The control side of a block, before any sound is made: the switches, the tempo master, the
    /// Master Clock and SYNC. `render_block` and the silent simulation of the tests both run it.
    fn control_block(&mut self) {
        self.push_switches();
        if self.mute_cd {
            for d in &mut self.decks[2..] {
                if d.playing {
                    d.diag.stop(crate::playdiag::Why::MuteCd);
                }
                d.playing = false;
            }
        }
        self.sync_hands_to_clock();
        self.update_master();
        // the Master Clock follows the master deck (manual 756-757)
        if let Some(m) = self.master_deck {
            if let Some(b) = self.decks[m].bpm().filter(|b| *b > 1.0) {
                self.clock_bpm = b.clamp(CLOCK_MIN_BPM * 0.5, CLOCK_MAX_BPM * 2.0);
            }
        }
        let follows = |e: &Engine, i: usize| e.decks[i].sync && !e.decks[i].analysing && e.decks[i].track.is_some() && e.master_deck != Some(i) && e.master_ready();
        for i in 0..NDECKS {
            let d = &self.decks[i];
            let (playing, was, pressed, resync) = (d.playing, d.was_playing, d.sync && !d.sync_prev, d.resync);
            // HV-144(b): the analysis of a streamed song has just landed on a playing deck whose SYNC was armed meanwhile
            let landed = d.analysing_prev && !d.analysing && d.sync && d.sync_prev && playing;
            // HV-168: a deck that starts playing because CUE (or a hot cue) is held is a stab: it plays from its cue
            // point without a phase jump, whatever the stab mode
            let stab_start = playing && !was && d.hold.is_some();
            self.decks[i].resync = false;
            if stab_start && self.beat_sync && follows(self, i) {
                self.decks[i].stab_unaligned = true;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            }
            // SYNC landing (ruling (c)): no instant tempo step, no phase jump: the smooth path (see `lock_deck`)
            if landed && !stab_start && self.beat_sync && follows(self, i) && self.phase_moves(i) {
                let d = &mut self.decks[i];
                d.landing = true;
                d.land_s0 = Some(d.speed());
                d.land_c = 0.0;
                d.stab_unaligned = true;
                d.glide_decided = true;
                d.glide_on = true;
            }
            // SYNC pressed: the beat is lined up as always, whatever a stab left
            if pressed {
                self.decks[i].landing = false;
                self.decks[i].land_s0 = None;
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            }
            // SYNC pressed, a synced deck that starts playing (BeatSync re-aligns when the deck
            // plays normally again; TempoSync only on SYNC, manual), or a loop left (the original
            // does it by default): line the beats up
            if follows(self, i) && playing && (pressed || (self.beat_sync && !was && !stab_start) || (resync && self.phase_sync_on_exit)) {
                self.sync_deck(i, true);
            }
        }
        // HV-168: what becomes of a stab that was not lined up
        for i in 0..NDECKS {
            if !self.decks[i].stab_unaligned {
                continue;
            }
            if !self.decks[i].playing || !follows(self, i) || !self.beat_sync {
                // the stab ended (CUE released), or the deck is no longer following
                self.decks[i].landing = false;
                self.decks[i].land_s0 = None;
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            } else if self.decks[i].hold.is_none() && !self.cue_stab_glide && !self.decks[i].landing {
                // Performative: PLAY (CUE held, then PLAY) keeps the deck going: it snaps onto the grid
                self.decks[i].stab_unaligned = false;
                self.sync_deck(i, true);
            }
        }
        for d in self.decks.iter_mut() {
            d.was_playing = d.playing;
            d.sync_prev = d.sync;
            d.analysing_prev = d.analysing;
        }
        // keep synced decks locked to the master
        for i in 0..NDECKS {
            if follows(self, i) {
                self.lock_deck(i);
            } else {
                self.decks[i].trim = 0.0;
                self.release_fader(i);
            }
        }
    }

    /// Advance the effects' master clock over a block. Returns the master tempo, the beat position
    /// at the start of the block and the beats per frame.
    /// HV-147: the deck the Loop Recorder locks to when Record is pressed: the deck that is playing; with several playing, the tempo
    /// master, else the loudest by its own output level; none playing: None (the Master Clock).
    pub fn loop_source_deck(&self) -> Option<usize> {
        let playing: Vec<usize> = (0..NDECKS).filter(|&i| self.decks[i].playing && self.decks[i].track.is_some() && self.decks[i].bpm().is_some()).collect();
        match playing.len() {
            0 => None,
            1 => Some(playing[0]),
            _ => self.master_deck.filter(|m| playing.contains(m)).or_else(|| playing.iter().copied().max_by(|&a, &b| self.decks[a].meter.total_cmp(&self.decks[b].meter))),
        }
    }

    fn deck_id(&self, d: usize) -> usize {
        self.decks[d].track.as_ref().map_or(0, |t| Arc::as_ptr(t) as *const u8 as usize)
    }

    /// The Record button on the audio thread: on an empty recorder it first picks the deck the loop locks to (see `loop_source_deck`)
    /// and moves the loop's timeline onto that deck's beat grid and tempo, then starts the first pass at that tempo.
    pub fn loop_record(&mut self, bpm: f64, sr: f32) {
        let mut bpm = bpm;
        if self.looprec.state == looprec::State::Empty {
            match self.loop_source_deck() {
                Some(d) => {
                    self.looprec.lock_deck = d as i8;
                    self.looprec.lock_lost = false;
                    self.lr_track = self.deck_id(d);
                    self.looprec.rebase_to(self.decks[d].beats());
                    bpm = self.decks[d].bpm().unwrap_or(bpm);
                }
                None => {
                    if self.looprec.lock_deck >= 0 {
                        self.looprec.lock_deck = -1;
                    }
                    self.looprec.rebase_to(self.fx_clock);
                }
            }
            self.lr_expect = None;
        }
        self.looprec.record_button(bpm, sr);
    }

    /// The user picks the deck the loop locks to (or the Master Clock, -1): the loop goes on from where it is.
    pub fn loop_lock(&mut self, d: i8) {
        let d = if (0..NDECKS as i8).contains(&d) && self.decks[d as usize].track.is_some() { d } else { -1 };
        if d == self.looprec.lock_deck {
            return;
        }
        // from the timeline it plays on now to the new one, no jump
        let to = if d >= 0 { self.decks[d as usize].beats() } else { self.fx_clock };
        self.looprec.rebase_to(to);
        self.looprec.lock_deck = d;
        self.looprec.lock_lost = false;
        if d >= 0 {
            self.lr_track = self.deck_id(d as usize);
        }
        self.lr_expect = None;
    }

    /// The beat counter and the beats per frame the Loop Recorder plays on this block: its source deck's while that deck plays its
    /// track, else the Master Clock's. When the deck stops, ejects or loads another track, the loop goes over to the clock with no
    /// jump (every beat it keeps is shifted) and says so.
    fn lr_timeline(&mut self, beat0: f64, beat_inc: f64, frames: usize) -> (f64, f64) {
        let sr = self.out_sr as f64;
        let l = self.looprec.lock_deck;
        if l >= 0 && self.looprec.state != looprec::State::Empty {
            let d = l as usize;
            let ok = self.decks[d].playing && self.decks[d].track.is_some() && self.deck_id(d) == self.lr_track;
            if ok {
                let b0 = self.decks[d].beats();
                let bpm = self.decks[d].bpm().unwrap_or(master_bpm_fallback(beat_inc, sr));
                self.lr_last_bpm = bpm;
                let inc = bpm / 60.0 / sr;
                // a jump of the deck (a cue, a loop, a seek) moves the loop with its beat grid; the expected beat is only used when the deck is lost
                self.lr_expect = Some(b0 + inc * frames as f64);
                return (b0, inc);
            }
            // the source is gone: onto the Master Clock, from where the loop is now
            // ... at the tempo it was playing at: with no tempo master the Master Clock takes it, so the loop does not change speed
            if self.master_deck.is_none() && self.lr_last_bpm > 0.0 {
                self.clock_bpm = self.lr_last_bpm.clamp(CLOCK_MIN_BPM, CLOCK_MAX_BPM);
            }
            let beat_inc = self.master_bpm() / 60.0 / sr;
            self.looprec.rebase_to(beat0);
            self.looprec.lock_deck = -1;
            self.looprec.lock_lost = true;
            self.lr_expect = Some(beat0 + beat_inc * frames as f64);
            return (beat0, beat_inc);
            crate::health::event("loop_lock", &format!("the source deck {} stopped, ejected or loaded another track: the loop follows the Master Clock", crate::app::deck_name(d)));
        } else if l >= 0 {
            self.looprec.lock_deck = -1;
        }
        self.lr_expect = Some(beat0 + beat_inc * frames as f64);
        (beat0, beat_inc)
    }

    /// HV-156 (5), HV-147 per loop: the beat counter and beats per frame loop `lane` plays on this block: its source deck's while that
    /// deck plays the track the loop was recorded against, else the Master Clock's (`beat0`, `beat_inc`). When the source deck stops, ejects
    /// or loads another track, the loop goes over to the Master Clock with no jump (its beats are shifted) and `lock_lost` says so.
    /// Nothing here allocates.
    fn lane_timeline(decks: &[Deck], lane: &mut crate::loopdeck::Lane, own: usize, beat0: f64, beat_inc: f64, frames: usize, sr: f64) -> (f64, f64) {
        let was_ramp = lane.ctx.ramp;
        let (b0, inc) = Self::lane_timeline_inner(decks, lane, own, beat0, beat_inc, frames, sr);
        let c = &mut lane.ctx;
        // the hand-over's measures: it is counted where the loop loses its source (lane_timeline_inner), also when the ramp is zero blocks
        // long (the source ran at the Master Clock's tempo); the tempo and jump measures run while the ramp does
        if c.ramp || was_ramp {
            if c.prev_inc > 0.0 && frames > 0 {
                let rate = ((inc - c.prev_inc).abs() / c.prev_inc * sr / frames as f64 * 100.0) as f32;
                c.ho_rate = c.ho_rate.max(rate);
            }
            // (the block it arrives the beat counter is moved over to the Master Clock's, the loop's content does not move: not a jump)
            if c.ramp {
                c.ho_jump = c.ho_jump.max((b0 - c.prev_expect).abs() as f32);
            }
        }
        c.prev_inc = inc;
        c.prev_expect = b0 + inc * frames as f64;
        (b0, inc)
    }

    fn lane_timeline_inner(decks: &[Deck], lane: &mut crate::loopdeck::Lane, own: usize, beat0: f64, beat_inc: f64, frames: usize, sr: f64) -> (f64, f64) {
        let fr = frames as f64;
        // a loop that lost its source is moving to the Master Clock's tempo: the tempo ramps there at the rate of a full 6 % Glide (HV-185),
        // never a step, on the loop's own beat counter; when it has arrived the loop goes on the Master Clock's counter with no jump
        if lane.ctx.ramp {
            if lane.rec.state == looprec::State::Empty {
                lane.ctx.ramp = false;
            } else {
                let max = lane.ctx.ramp_inc * (GLIDE_MAX / PHASE_LOCK_SECS) * fr / sr;
                if (beat_inc - lane.ctx.ramp_inc).abs() <= max {
                    lane.ctx.ramp = false;
                    lane.rec.rebase_to(beat0);
                    return (beat0, beat_inc);
                }
                lane.ctx.ramp_inc += (beat_inc - lane.ctx.ramp_inc).signum() * max;
                let b0 = lane.ctx.ramp_beat;
                lane.ctx.ramp_beat += lane.ctx.ramp_inc * fr;
                return (b0, lane.ctx.ramp_inc);
            }
        }
        let l = lane.rec.lock_deck;
        if l >= 0 && lane.rec.state != looprec::State::Empty {
            let d = l as usize;
            let ok = d < NDECKS
                && d != own
                && decks[d].playing
                && decks[d].track.as_ref().is_some_and(|t| Arc::as_ptr(t) as *const u8 as usize == lane.ctx.track_id);
            if ok {
                let bpm = decks[d].bpm().unwrap_or(beat_inc * 60.0 * sr);
                lane.ctx.last_bpm = bpm;
                let inc = bpm / 60.0 / sr;
                // the decks are rendered before the loops: their beat is already the END of this block, the loop's first frame is a block earlier
                let b0 = decks[d].beats() - inc * frames as f64;
                lane.ctx.expect = Some(b0 + inc * frames as f64);
                return (b0, inc);
            }
            // the source is gone: onto the Master Clock, from where the loop is now (the Master Clock is never bent): at the tempo the loop
            // had the ramp starts, on the loop's own beat counter
            lane.rec.lock_deck = -1;
            lane.rec.lock_lost = true;
            // HV-156 (V1+ REQ, 23 Nov): the hand-over is counted HERE, on lock loss, not on the ramp's rising edge: a loop whose source ran at
            // the Master Clock's tempo has a ramp of no length and the edge never showed (DEV5's finding)
            lane.ctx.ho_count += 1;
            lane.ctx.ho_rate = 0.0;
            lane.ctx.ho_jump = 0.0;
            lane.ctx.expect = Some(beat0 + beat_inc * fr);
            let inc0 = if lane.ctx.last_bpm > 0.0 { lane.ctx.last_bpm / 60.0 / sr } else { beat_inc };
            lane.ctx.ramp = true;
            lane.ctx.ramp_inc = inc0;
            lane.ctx.ramp_beat = lane.rec.beat_now() + inc0;
            return Self::lane_timeline_inner(decks, lane, own, beat0, beat_inc, frames, sr);
        } else if l >= 0 {
            lane.rec.lock_deck = -1;
        }
        lane.ctx.expect = Some(beat0 + beat_inc * frames as f64);
        (beat0, beat_inc)
    }

    /// HV-156 (5): the Record button of loop `k` of the Loop Deck on deck `deck`, on the audio thread. On an empty loop it first picks what
    /// the loop locks to: the chosen source deck's beat grid while that deck plays a track, else the Master Clock (as `loop_record` does for
    /// the Loop Recorder). The loop goes on from where it is, no jump.
    pub fn lane_record(&mut self, deck: usize, k: usize, bpm: f64, sr: f32) {
        let Some(mut ld) = self.loopdecks.get_mut(deck).and_then(|x| x.take()) else { return };
        let mut bpm = bpm;
        let src = ld.lanes[k].src_deck.filter(|&s| s < NDECKS && s != deck && self.decks[s].playing && self.decks[s].track.is_some());
        let id = src.map_or(0, |s| self.deck_id(s));
        let lane = &mut ld.lanes[k];
        if lane.rec.state == looprec::State::Empty {
            match src {
                Some(s) => {
                    lane.rec.lock_deck = s as i8;
                    lane.rec.lock_lost = false;
                    lane.ctx.track_id = id;
                    lane.rec.rebase_to(self.decks[s].beats());
                    bpm = self.decks[s].bpm().unwrap_or(bpm);
                }
                None => {
                    lane.rec.lock_deck = -1;
                    lane.rec.lock_lost = false;
                    lane.rec.rebase_to(self.fx_clock);
                }
            }
            lane.ctx.expect = None;
        }
        lane.rec.record_button(bpm, sr);
        self.loopdecks[deck] = Some(ld);
    }

    /// HV-156: each Loop Deck's four loops, each on its own timeline (its source deck's beat, or the Master Clock), into `deck_buf[i]` (what the deck's channel strip then takes as the deck's
    /// sound). A loop records `Lane::src_deck` (a chosen deck's own sound, before its channel strip) or, without one, the main mix of the
    /// other decks (post fader, one frame of no lag since the decks are rendered ahead); the Ext, Cue and Aux sources come with the link
    /// seam. Nothing here allocates: the loops and the buffers are made on the user interface's thread.
    fn render_loop_decks(decks: &[Deck], deck_buf: &mut [Vec<[f32; 2]>], loopdecks: &mut [Option<Box<crate::loopdeck::LoopDeck>>], frames: usize, beat0: f64, beat_inc: f64, sr: f64, ch_vol: &[f32; NDECKS], ext_blk: &[[f32; 2]], beat_sync: bool, kl: &mut KlCtl) {
        use crate::loopdeck::LANES;
        for i in 0..NDECKS {
            if !decks[i].loopdeck {
                continue;
            }
            let Some(mut ld) = loopdecks[i].take() else {
                deck_buf[i].clear();
                deck_buf[i].resize(frames, [0.0; 2]);
                continue;
            };
            // each loop's own timeline: its source deck's beat while that deck plays the track the loop was recorded against, else
            // the Master Clock's (HV-147, per loop)
            let mut tl = [(beat0, beat_inc); LANES];
            // HV-156 (sync): the deck's sync mode, as on any deck: Beat Sync (the default) holds the loops in phase with the Master Clock; Tempo Sync follows its
            // tempo and keeps the loop's own phase (a start sets it); SYNC off runs the loop on its own beat counter at the tempo it was recorded at
            let mode: u8 = if !decks[i].sync { 2 } else if beat_sync { 0 } else { 1 };
            for (k, lane) in ld.lanes.iter_mut().enumerate() {
                let want_free = mode == 2 && lane.rec.lock_deck < 0 && !lane.ctx.ramp && lane.rec.state == looprec::State::Ready && lane.rec.len > 0;
                if lane.ctx.free && !want_free {
                    // back on the clock: the loop goes on where it is (its phase kept)
                    lane.rec.anchor += beat0 - lane.ctx.own_beat;
                    lane.ctx.free = false;
                }
                if lane.ctx.mode != mode {
                    if mode == 0 {
                        lane.rec.snap_anchor();
                    }
                    lane.ctx.mode = mode;
                }
                lane.rec.free_phase = mode != 0;
                if want_free {
                    if !lane.ctx.free {
                        lane.ctx.free = true;
                        lane.ctx.own_beat = beat0;
                    }
                    let inc = lane.rec.beats / lane.rec.len as f64;
                    tl[k] = (lane.ctx.own_beat, inc);
                    lane.ctx.own_beat += inc * frames as f64;
                } else {
                    tl[k] = Self::lane_timeline(decks, lane, i, beat0, beat_inc, frames, sr);
                }
            }
            // HV-230 stage 2: the Loop Deck's key lock. Decided BEFORE any stretcher primes: if the loops that would stretch at this tempo, with the
            // other Loop Decks', are more than the limit, or the measured guard tripped, the WHOLE deck follows the tempo by plain speed change
            // (all its loops together, with the crossfade); it never switches back by itself, and a deck the user set ON by hand is left alone.
            let mut keylock = decks[i].loop_keylock;
            if keylock && !decks[i].loop_keylock_hand {
                let c = ld.stretch_count(&tl);
                if c > 0 && (kl.guard_trip || kl.stretched + c > kl.limit as usize) {
                    keylock = false;
                    kl.auto_off[i] = true;
                } else {
                    kl.stretched += c;
                }
            } else if keylock {
                kl.stretched += ld.stretch_count(&tl);
            }
            ld.prepare_block_b(&tl, frames, keylock, &mut kl.primes);
            let mut buf = std::mem::take(&mut deck_buf[i]);
            buf.clear();
            let mut blk_peak = [0.0f32; LANES];
            for n in 0..frames {
                let beats: [f64; LANES] = std::array::from_fn(|k| tl[k].0 + tl[k].1 * n as f64);
                // the main mix of the other (non-loop) decks, once per frame, for the loops that record it
                let mut main = [0.0f32; 2];
                for j in 0..NDECKS {
                    if j != i && !decks[j].loopdeck {
                        if let Some(s) = deck_buf[j].get(n) {
                            main[0] += s[0] * ch_vol[j];
                            main[1] += s[1] * ch_vol[j];
                        }
                    }
                }
                let mut inputs = [[0.0f32; 2]; LANES];
                for (k, lane) in ld.lanes.iter().enumerate() {
                    inputs[k] = match lane.src_deck {
                        Some(s) if s < NDECKS && s != i => deck_buf[s].get(n).copied().unwrap_or([0.0; 2]),
                        Some(_) => [0.0; 2],
                        None => match lane.rec.source {
                            looprec::Source::Main => main,
                            // HV-156 (iv): the External Input pair of this block (empty unless a loop wants it, in External mixing)
                            looprec::Source::Ext => ext_blk.get(n).copied().unwrap_or([0.0; 2]),
                            _ => [0.0; 2],
                        },
                    };
                    if lane.src_deck.is_none() && lane.rec.source == looprec::Source::Ext {
                        blk_peak[k] = blk_peak[k].max(inputs[k][0].abs().max(inputs[k][1].abs()));
                    }
                }
                buf.push(ld.tick_at(&inputs, &beats, n));
            }
            // the External Input's level each Ext loop was given, as a peak that decays over about 5 s (read by the soak's state line)
            let decay = (-(frames as f32) / (sr as f32 * 5.0)).exp();
            for (k, lane) in ld.lanes.iter_mut().enumerate() {
                let ext_lane = lane.src_deck.is_none() && lane.rec.source == looprec::Source::Ext;
                lane.ctx.in_peak = if ext_lane { blk_peak[k].max(lane.ctx.in_peak * decay) } else { 0.0 };
            }
            deck_buf[i] = buf;
            loopdecks[i] = Some(ld);
        }
    }

    fn clock_block(&mut self, frames: usize) -> (f64, f64, f64) {
        let master_bpm = self.master_bpm();
        let beat_inc = master_bpm / 60.0 / self.out_sr as f64;
        // the effects' master clock: the tempo master's beat grid, else free running
        let beat0 = match self.master_deck.filter(|&m| self.decks[m].playing) {
            Some(m) => self.decks[m].beats(),
            None => self.fx_clock,
        };
        self.fx_clock = beat0 + beat_inc * frames as f64;
        (master_bpm, beat0, beat_inc)
    }

    /// A block of control and playhead movement without sound: what `render_block` does to the
    /// decks' positions, so hours of playing can be simulated in seconds.
    #[cfg(test)]
    pub(crate) fn step_silent(&mut self, frames: usize) {
        self.control_block();
        let _ = self.clock_block(frames);
        let sr = self.out_sr as f64;
        for d in self.decks.iter_mut() {
            d.advance_silent(frames, sr);
        }
    }

    /// Activate Fade In & Fade Out Markers: when a playing deck's playhead passes a Fade Out
    /// marker, the other deck of its pair (A-B, C-D) starts playing from its Fade In marker, and
    /// the crossfader moves over to it (manual 2634-2664, 6741-6742).
    fn fade_marker_step(&mut self, pos0: &[f64; NDECKS]) {
        for i in 0..NDECKS {
            let d = &self.decks[i];
            if d.track.is_none() || !d.playing || d.reverse {
                continue;
            }
            let (a, b) = (pos0[i], d.pos);
            // only ordinary playback crosses a marker (not a jump or a loop wrap)
            if b <= a || b - a > d.beat_len() * 4.0 {
                continue;
            }
            if !d.cues.iter().any(|c| c.kind == CueType::FadeOut && c.pos > a && c.pos <= b) {
                continue;
            }
            let j = i ^ 1;
            let o = &self.decks[j];
            if o.track.is_none() || o.playing {
                continue;
            }
            let Some(start) = o.cues.iter().filter(|c| c.kind == CueType::FadeIn).map(|c| c.pos).min_by(|x, y| x.total_cmp(y)) else {
                continue;
            };
            let o = &mut self.decks[j];
            if o.covered {
                continue;
            }
            o.pos = start;
            o.playing = true;
            self.fade_started = Some((i, j));
            let (si, sj) = (self.decks[i].xf_side, self.decks[j].xf_side);
            if si != sj && sj != XfSide::Thru {
                self.start_auto_fade(sj == XfSide::Right);
            }
        }
    }

    /// Fill an interleaved output buffer. Runs on the audio thread: it never locks, allocates or
    /// touches files (rt.rs hands everything in and out through lock-free queues).
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for part in out.chunks_mut(MAX_BLOCK * channels) {
            // HV-144(b): a streamed song's reader is told where each deck's playhead is and how fast it moves, and that
            // the block is over (it frees chunks only after that)
            for d in self.decks.iter_mut() {
                d.stream_block_begin();
            }
            self.render_block(part, channels);
            for d in self.decks.iter_mut() {
                d.stream_block_end();
            }
            if let Some(t) = self.tone.as_mut() {
                let sr = self.out_sr;
                for frame in part.chunks_mut(channels) {
                    let v = t.next(sr);
                    crate::outputs::put(frame, t.pair, v);
                }
                if t.done(sr) {
                    self.tone = None;
                }
            }
        }
    }

    fn render_block(&mut self, out: &mut [f32], channels: usize) {
        let sr = self.out_sr;
        let frames = out.len() / channels;
        self.block_secs = frames as f64 / (self.out_sr as f64).max(1.0);
        // HV-156: a covered deck cannot play: a start from any route is refused here, before any audio of this block is made
        for d in self.decks.iter_mut() {
            if d.covered && (d.playing || d.hold.is_some()) {
                d.diag.stop(crate::playdiag::Why::Covered);
                d.diag.refuse();
                d.playing = false;
                d.hold = None;
                d.start_refused = true;
            }
        }
        self.control_block();
        // per-block coefficients
        let split = self.eq_type.split();
        let split_c = split.map(|s| mixer::SplitCoef::new(&s, sr));
        // Classic EQ stage coefficients (sub_140dbcb70)
        let (c1, c2) = (orig_dsp::EQ_STAGE1_K / sr, orig_dsp::EQ_STAGE2_K / sr);
        let ftype = self.filter_type;
        // HV-092: hand the picks to the parts that live outside the decks
        let pk = self.dsp_picks;
        let clean = crate::dsp_pick::Pick::Clean;
        let (clean_eq, clean_filt) = (pk.eq == clean, pk.filter == clean);
        for u in self.fx.units.iter_mut() {
            u.dw_pick = pk.dry_wet;
        }
        for l in self.limiters.iter_mut().chain(self.ext_limiters.iter_mut()).chain(std::iter::once(&mut self.ext_lr_limiter)) {
            l.pick = pk.limiter;
        }
        let mut filt_cl = [false; NDECKS];
        let mut filt_c: [Option<orig_dsp::ZFilterCoef>; NDECKS] = [None; NDECKS];
        let mut filt_o: [Option<mixer::FilterCoef>; NDECKS] = [None; NDECKS];
        let mut eq_g = [[1.0f32; 4]; NDECKS];
        let mut pre = [0.0f32; NDECKS];
        let mut ch_vol = [0.0f32; NDECKS];
        let mut pan = [(1.0f32, 1.0f32); NDECKS];
        let classic = split.is_none();
        let four = self.eq_type.four_band();
        let hr = 10f32.powf(self.headroom_db.min(0.0) / 20.0);
        let meter_k = if self.headroom_meters { 1.0 } else { 1.0 / hr };
        // Mixing Mode External: each deck to its own output pair, the internal mixer bypassed
        // (outputs.rs says what is kept)
        let ext = self.mixing == MixingMode::External;
        let xo = self.ext;
        let map = self.outputs;
        let eq_on = !ext || xo.eq_gain;
        let mfx_ok = !ext || xo.mixer_fx;
        let ext_hr = 10f32.powf(xo.headroom_db.min(0.0) / 20.0);
        let ext_g = ext_hr * if xo.master_vol { knob_gain(self.master_vol) } else { 1.0 };
        let ext_meter_k = if xo.headroom_meters { 1.0 } else { 1.0 / ext_hr };
        let ext_lim = xo.limiter.then_some(xo.limiter_type);
        let mut pos0 = [0.0f64; NDECKS];
        for i in 0..NDECKS {
            let d = &mut self.decks[i];
            pos0[i] = d.pos;
            if !d.sounds() {
                continue;
            }
            // Beat Tick: the next beat line ahead of the playhead
            if d.beat_tick && d.playing && d.track.is_some() {
                let b = d.grid.beats(d.pos);
                d.tick_next = d.grid.pos_of_beat(b.floor() + 1.0);
                if (b - b.round()).abs() < 1e-9 {
                    d.tick_next = d.pos;
                }
            }
            // the Filter Mixer FX: the decompiled Z filter, or the Ladder / Xone filter
            if d.mfx_on && d.mfx_sel == 0 {
                match ftype {
                    FilterType::Z if clean_filt => {
                        d.clean_filt.set_rate(sr as f64);
                        d.clean_filt.set_knob(d.filter as f64);
                        filt_cl[i] = true;
                    }
                    FilterType::Z => filt_c[i] = orig_dsp::zfilter_coef(d.filter, sr),
                    _ => filt_o[i] = mixer::filter_coef(d.filter, sr),
                }
            }
            if let Some(s) = &split {
                // low to high: LOW, (MID LO), MID, HI
                let g = |x: f32, k: bool| if k { 0.0 } else { s.gain(x) };
                eq_g[i] = if four {
                    [g(d.eq[2], d.kill[2]), g(d.eq_midlow, d.kill_midlow), g(d.eq[1], d.kill[1]), g(d.eq[0], d.kill[0])]
                } else {
                    [g(d.eq[2], d.kill[2]), g(d.eq[1], d.kill[1]), g(d.eq[0], d.kill[0]), 1.0]
                };
            } else {
                let (eq, kill) = (d.eq, d.kill);
                if clean_eq {
                    // the clean EQ takes low, mid, high
                    let (k, kl) = ([eq[2] as f64, eq[1] as f64, eq[0] as f64], [kill[2], kill[1], kill[0]]);
                    d.clean_eq.set_rate(sr as f64);
                    d.clean_eq.set(k, kl);
                    if d.stem_pack.is_some() && !d.stems_off {
                        d.clean_eq_dry.set_rate(sr as f64);
                        d.clean_eq_dry.set(k, kl);
                    }
                } else {
                    d.classic.set(eq, kill);
                    // HV-081: a stem deck's dry path has the same EQ
                    if d.stem_pack.is_some() && !d.stems_off {
                        d.classic_dry.set(eq, kill);
                    }
                }
            }
            pre[i] = if eq_on {
                knob_gain(d.gain)
            } else if xo.autogain {
                // External without EQ + GAIN: the track's analysed gain, not the GAIN knob
                10f32.powf(d.auto_gain_db.unwrap_or(0.0).min(GAIN_MAX_DB) / 20.0)
            } else {
                1.0
            };
            ch_vol[i] = d.volume * d.volume;
            pan[i] = mixer::balance(d.pan);
        }
        // the effects' master clock: the tempo master's beat grid, else free running
        let (master_bpm, beat0, beat_inc) = self.clock_block(frames);
        // HV-079 / HV-147: the Loop Recorder's loop, key-locked to the tempo of its timeline (its source deck's, else the clock's)
        let (lb0, linc) = self.lr_timeline(beat0, beat_inc, frames);
        self.looprec.prepare_block(lb0, linc, frames, true);
        // HV-020: Remix Decks play on this clock (they render ahead, without the engine)
        for d in self.decks.iter_mut() {
            d.rmx_clock = crate::remix::BlockClock { bpm: master_bpm, beat0, inc: beat_inc };
        }
        // FX units: which channels each one runs on, by routing (Send needs an external mixer)
        let nunits = self.fx.count();
        let mut ins = [[false; NDECKS]; fx::NUNITS];
        let mut post = [[false; NDECKS]; fx::NUNITS];
        for u in 0..nunits {
            let mut a = [false; NDECKS];
            for i in 0..NDECKS {
                a[i] = self.decks[i].fx[u] && self.decks[i].sounds();
            }
            match self.fx.units[u].routing {
                fx::FxRouting::Insert => ins[u] = a,
                fx::FxRouting::PostFader => post[u] = a,
                fx::FxRouting::Send => a = [false; NDECKS],
            }
            self.fx.units[u].begin_block(a);
        }
        let mfx_kind: [fx::MixerFxKind; NDECKS] = std::array::from_fn(|i| self.fx.mixer_kind(self.decks[i].mfx_sel));
        // a stopped deck whose channel has gone silent makes no sound until it plays again: its
        // EQ, filter and limiter are not run. Not while an FX unit is on it (a delay's echo can
        // come after a silent block), a Mixer FX other than the Filter is on (it may make a
        // sound of its own), or its Beat Tick is still sounding.
        let idle: [bool; NDECKS] = std::array::from_fn(|i| {
            let d = &self.decks[i];
            !d.live && !d.loopdeck && d.quiet && !d.playing && d.tick_t >= TICK_SECS && !(d.mfx_on && d.mfx_sel != 0) && (0..nunits).all(|u| !ins[u][i] && !post[u][i])
        });
        // rc.41: the user interface asked for the levels: the peaks start again
        if self.level_epoch != self.level_seen {
            self.level_seen = self.level_epoch;
            for d in self.decks.iter_mut() {
                d.out_lv.peak = 0.0;
                for l in d.stem_lv.iter_mut() {
                    l.peak = 0.0;
                }
            }
        }
        let mut peak = [0.0f32; NDECKS];
        let mut meters = [0.0f32; NDECKS];
        let mut mmeter = [0.0f32; 2];
        let mut rmeter = [0.0f32; 2];
        let mut ameter = 0.0f32;
        let mg = knob_gain(self.master_vol);
        let fx_ret = fx_return_gain(self.fx_ret_knob);
        let rg = knob_gain(self.rec_gain);
        let cue_g = self.cue_vol * self.cue_vol;
        let aux_g = knob_gain(self.aux_vol);
        let fade_step = 2.0 / (self.auto_fade_secs.max(0.1) * sr);
        let want_cue = self.routing != Routing::Off;
        let lim = self.limiter_on.then_some(self.limiter_type);
        let boost_of = |t: LimiterType| if t == LimiterType::Maximizer { 10f32.powf(self.max_boost_db.clamp(0.0, mixer::MAX_BOOST_DB) / 20.0) } else { 1.0 };
        let boost = boost_of(self.limiter_type);
        let ext_boost = boost_of(xo.limiter_type);
        // HV-261 v2: the Maximizer's ceiling (linear) and release, read once per block
        let max_ceiling = mixer::ceiling_linear(self.max_ceiling_db);
        let max_rel = self.max_release.min(mixer::REL_SLOW);
        let to_device = self.routing == Routing::Device && self.cue_ring.is_some();
        // External: the preview player plays when Output Preview or a headphone device takes it
        let preview_out = if ext { map.preview != outputs::NONE || to_device } else { want_cue };
        let mut dropped = 0u64;
        // Input Aux: take this block's samples from the input device; when the two devices drift
        // apart, what is more than a quarter second behind is skipped to keep the latency short
        let mut aux_q = self.aux_ring.as_mut();
        if let Some(q) = aux_q.as_mut() {
            let max = (sr * 0.25) as usize * 2;
            let n = q.slots();
            if n > max {
                if let Ok(c) = q.read_chunk(n - max) {
                    c.commit_all();
                }
            }
        }
        let lr_source = self.looprec.source;
        // HV-079: the Loop Recorder's External source takes the device's input pair; the input
        // callback copies it only while this is on. Stale samples (from before, or when more than
        // a quarter second behind) are skipped to keep the loop's timing true.
        let lr_ext = ext && lr_source == looprec::Source::Ext;
        // HV-156 (iv): a Loop Deck loop that records Ext (no source deck, source Ext) takes the same pair, in External mixing only
        let lanes_ext = ext && self.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| l.src_deck.is_none() && l.rec.source == looprec::Source::Ext));
        let ext_wanted = lr_ext || lanes_ext;
        crate::recorder::set_lr_on(ext_wanted);
        let mut ext_q = self.ext_ring.as_mut();
        if let Some(q) = ext_q.as_mut() {
            let max = if ext_wanted { (sr * 0.25) as usize * 2 } else { 0 };
            let n = q.slots();
            if n > max {
                if let Ok(c) = q.read_chunk(n - max) {
                    c.commit_all();
                }
            }
        }

        // HV-156 (iv): the block's pairs, copied once: what the per-frame pop gave the Loop Recorder (a missing sample is 0.0, a missing right
        // channel repeats the left), now shared with the Loop Deck loops that record Ext. Nothing writes the ring during the block (ASIO runs
        // the input callback and this one in turn on the driver's thread); it fits the scratch (made with room for MAX_BLOCK).
        self.ext_blk.clear();
        if ext_wanted {
            for _ in 0..frames {
                let pair = match ext_q.as_mut() {
                    Some(q) => {
                        let l = q.pop().unwrap_or(0.0);
                        [l, q.pop().unwrap_or(l)]
                    }
                    None => [0.0, 0.0],
                };
                self.ext_blk.push(pair);
            }
        }

        let mut live_took = false;
        let probe_t = if crate::audioprobe::enabled() && self.decks.iter().any(|d| d.playing && d.track.as_ref().is_some_and(|t| t.stream.is_some())) { Some(std::time::Instant::now()) } else { None };
        // Each deck's block (track reading, looping, key lock) only touches that deck, so it is
        // rendered ahead. Multi-Core Processing used to start a thread per deck here; on the audio
        // thread that costs more than the decks themselves and can block, so they run in turn.
        {
            let srf = sr as f64;
            // the worker pool is a lock-step wait on other threads (HV-179: the stream busy load's late callbacks came with 'workers longest wait'
            // of 19-35 ms while a stems job kept the cores busy): it is used only when two decks have work to render, not for a loaded deck that
            // is stopped
            let loaded = self.decks.iter().filter(|d| d.sounds() && (d.playing || d.rmx.on || d.live || d.hold.is_some())).count();
            let pool = if self.multicore && loaded >= 2 { self.pool.clone() } else { None };
            crate::cbmarks::mark(crate::cbmarks::Sec::Control);
            let mut jobs = [crate::workpool::Job { deck: std::ptr::null_mut(), buf: std::ptr::null_mut(), dry: std::ptr::null_mut(), frames: 0, sr: 0.0 }; NDECKS];
            let mut which = [0usize; NDECKS];
            let mut nj = 0;
            for (i, (d, buf)) in self.decks.iter_mut().zip(self.deck_buf.iter_mut()).enumerate() {
                buf.clear();
                self.deck_dry[i].clear();
                self.deck_dry_live[i] = false;
                d.tick_fire_at = None;
                // HV-020: the first Live Input deck takes the Input Aux samples of this block
                if d.live {
                    if !live_took {
                        live_took = true;
                        for _ in 0..frames {
                            buf.push(match aux_q.as_mut() {
                                Some(q) => {
                                    let l = q.pop().unwrap_or(0.0);
                                    [l, q.pop().unwrap_or(l)]
                                }
                                None => [0.0; 2],
                            });
                        }
                    } else {
                        buf.resize(frames, [0.0; 2]);
                    }
                    continue;
                }
                if !d.sounds() {
                    continue;
                }
                if pool.is_some() {
                    jobs[nj] = crate::workpool::Job { deck: d as *mut Deck, buf: buf as *mut _, dry: &mut self.deck_dry[i] as *mut _, frames, sr: srf };
                    which[nj] = i;
                    nj += 1;
                } else {
                    self.deck_dry_live[i] = d.render_frames(buf, &mut self.deck_dry[i], frames, srf);
                }
            }
            if let Some(p) = pool {
                let mut lives = [false; crate::workpool::MAX_JOBS];
                p.run(&jobs[..nj], &mut lives);
                for k in 0..nj {
                    self.deck_dry_live[which[k]] = lives[k];
                }
            }
        }
        crate::cbmarks::mark(crate::cbmarks::Sec::Decks);
        // HV-156: the Loop Decks' loops play into their decks' buffers, before the channel strips
        let loops_t0 = std::time::Instant::now();
        let mut klc = KlCtl { limit: self.loop_kl_limit, guard_trip: self.loops_guard_trip, stretched: 0, auto_off: [false; NDECKS], primes: 1 };
        Self::render_loop_decks(&self.decks, &mut self.deck_buf, &mut self.loopdecks, frames, beat0, beat_inc, self.out_sr as f64, &ch_vol, &self.ext_blk, self.beat_sync, &mut klc);
        // HV-230 stage 2: the decks the count limit or the guard switched to follow-tempo (counted, said by the screen), and the measured guard:
        // the Loop Decks' render time in this callback, and its one-second mean (a block is 10 ms: 100 blocks), while loops stretch
        let mut switched = 0u8;
        for i in 0..NDECKS {
            if klc.auto_off[i] {
                self.decks[i].loop_keylock = false;
                self.loops_kl_auto = self.loops_kl_auto.wrapping_add(1);
                switched |= 1 << i;
            }
            self.decks[i].loop_kl_full = self.decks[i].loopdeck && self.decks[i].loop_keylock && klc.stretched > 0 && klc.stretched >= klc.limit as usize;
        }
        if switched != 0 {
            self.loops_kl_auto_decks = switched;
            self.loops_kl_auto_why = if klc.guard_trip { 2 } else { 1 };
        }
        let loops_ms = loops_t0.elapsed().as_secs_f64() * 1000.0;
        self.loops_ms_mean += (loops_ms - self.loops_ms_mean) * (frames as f64 / self.out_sr as f64).min(1.0);
        // (the peak trigger needs two callbacks over the limit within the last ten: a real overload repeats, a scheduler hiccup does not)
        let (bits, peak_trip) = guard_peak(self.loops_over_bits, loops_ms > self.loops_guard_peak_ms, self.loops_guard_count, self.loops_guard_window);
        self.loops_over_bits = bits;
        self.loops_guard_trip = klc.stretched > 0 && (peak_trip || self.loops_ms_mean > self.loops_guard_mean_ms);
        crate::cbmarks::mark(crate::cbmarks::Sec::Loops);
        if let Some(t) = probe_t {
            crate::audioprobe::stream_render(t.elapsed().as_nanos() as u64);
        }

        for n in 0..frames {
            if let Some(tgt) = self.xf_target {
                if (self.xfader - tgt).abs() <= fade_step {
                    self.xfader = tgt;
                    self.xf_target = None;
                } else {
                    self.xfader += fade_step * (tgt - self.xfader).signum();
                }
            }
            let (gl, gr) = Self::xf_gains(self.xfader, self.xf_curve);
            let mut mix = [0.0f32; 2];
            let mut cue = [0.0f32; 2];
            let mut dk = [[0.0f32; 2]; NDECKS];
            let clk = fx::Clock { bpm: master_bpm, beat: beat0 + beat_inc * n as f64, sr };
            for i in 0..NDECKS {
                let d = &mut self.decks[i];
                if !d.sounds() || idle[i] {
                    continue;
                }
                let s = self.deck_buf[i][n];
                if d.tick_fire_at == Some(n) {
                    d.tick_t = 0.0;
                    d.tick_fire_at = None;
                }
                let mut dtick = 0.0f32;
                if d.beat_tick {
                    // in internal mixer mode the Beat Tick is only heard in the headphones, in
                    // external mode on the deck's own channel (manual 1437-1442)
                    let tk = d.tick_sample(sr);
                    if ext {
                        dtick = tk;
                    } else {
                        cue[0] += tk;
                        cue[1] += tk;
                    }
                }
                let mut y = [0.0f32; 2];
                if classic && eq_on && clean_eq {
                    let (l, r) = d.clean_eq.process((s[0] * pre[i]) as f64, (s[1] * pre[i]) as f64);
                    y = [l as f32, r as f32];
                } else {
                    if classic && eq_on {
                        d.classic.frame();
                    }
                    for c in 0..2 {
                        let x = s[c] * pre[i];
                        y[c] = match &split_c {
                            _ if !eq_on => x,
                            None => d.classic.tick(c, x, c1, c2),
                            Some(k) => d.split.tick(c, x, k, &eq_g[i]),
                        };
                    }
                }
                // Insert FX units sit right before the channel filter (manual 7247), chained 1 > 2 > 3 > 4
                for u in 0..nunits {
                    if ins[u][i] {
                        y = fx_return(y, self.fx.units[u].process(i, y, &clk), fx_ret);
                    }
                }
                // HV-081: a stem deck's stems that go round the FX join here, EQ'd alike
                if self.deck_dry_live[i] {
                    let sd = self.deck_dry[i][n];
                    if classic && eq_on && clean_eq {
                        let (l, r) = d.clean_eq_dry.process((sd[0] * pre[i]) as f64, (sd[1] * pre[i]) as f64);
                        y[0] += l as f32;
                        y[1] += r as f32;
                    } else {
                        if classic && eq_on {
                            d.classic_dry.frame();
                        }
                        for c in 0..2 {
                            let x = sd[c] * pre[i];
                            y[c] += match &split_c {
                                _ if !eq_on => x,
                                None => d.classic_dry.tick(c, x, c1, c2),
                                Some(k) => d.split_dry.tick(c, x, k, &eq_g[i]),
                            };
                        }
                    }
                }
                // Mixer FX: the Filter (Z, Ladder or Xone) or one of the four slots, one knob
                if d.mfx_on && mfx_ok {
                    match &filt_o[i] {
                        Some(fc) => {
                            y = [d.cfilt.tick(0, y[0], ftype, fc), d.cfilt.tick(1, y[1], ftype, fc)];
                        }
                        None if filt_cl[i] => {
                            let (l, r) = d.clean_filt.process(y[0] as f64, y[1] as f64);
                            y = [l as f32, r as f32];
                        }
                        None => y = d.mfx.tick(y, mfx_kind[i], d.filter, &clk, filt_c[i].as_ref()),
                    }
                }
                if ext {
                    // External: no balance, fader or crossfader; the deck FX after the fader
                    // still run, then the deck's own limiter (manual 7119-7161)
                    let mut v = [y[0] * ext_g + dtick, y[1] * ext_g + dtick];
                    for u in 0..nunits {
                        if post[u][i] {
                            v = fx_return(v, self.fx.units[u].process(i, v, &clk), fx_ret);
                        }
                    }
                    if let Some(t) = ext_lim {
                        v = self.ext_limiters[i].tick_ex(v, t, ext_boost, max_ceiling, max_rel, sr);
                    }
                    peak[i] = peak[i].max(v[0].abs().max(v[1].abs()));
                    meters[i] = meters[i].max(peak[i] * ext_meter_k);
                    d.out_lv.add(v);
                    dk[i] = v;
                    continue;
                }
                // headroom: the channel level is lowered by the chosen amount (manual 2075-2082)
                y = [y[0] * hr * pan[i].0, y[1] * hr * pan[i].1];
                if !self.meter_post_fader {
                    meters[i] = meters[i].max(y[0].abs().max(y[1].abs()) * meter_k);
                }
                d.out_lv.add(y);
                if d.cue_phones {
                    cue[0] += y[0];
                    cue[1] += y[1];
                }
                let xg = match d.xf_side {
                    XfSide::Left => gl,
                    XfSide::Right => gr,
                    XfSide::Thru => 1.0,
                };
                let mut v = [y[0] * ch_vol[i], y[1] * ch_vol[i]];
                if self.meter_post_fader {
                    meters[i] = meters[i].max(v[0].abs().max(v[1].abs()) * meter_k);
                }
                // Post Fader FX units come after the channel fader, so their tails stay audible
                // with the fader down (manual 7255-7257)
                for u in 0..nunits {
                    if post[u][i] {
                        v = fx_return(v, self.fx.units[u].process(i, v, &clk), fx_ret);
                    }
                }
                peak[i] = peak[i].max(y[0].abs().max(y[1].abs())).max(v[0].abs().max(v[1].abs()));
                mix[0] += v[0] * xg;
                mix[1] += v[1] * xg;
            }
            if ext {
                // External: the deck pairs, the preview player (with the Master Clock tick) on
                // Output Preview and a headphone device, Output Send silent (no send effects yet);
                // the mix recorder takes the decks' sum
                let tick = clock_tick(&mut self.clock_tick_t, &mut self.clock_tick_accent, self.clock_tick, beat0 + beat_inc * n as f64, beat_inc, sr);
                let pv = if preview_out { preview_step(&self.preview, &mut self.preview_pos, &mut self.preview_playing, sr) } else { [0.0; 2] };
                let o = &mut out[n * channels..(n + 1) * channels];
                o.fill(0.0);
                let mut sum = [0.0f32; 2];
                for i in 0..NDECKS {
                    outputs::put(o, map.decks[i], dk[i]);
                    for c in 0..2 {
                        sum[c] += dk[i][c];
                        mmeter[c] = mmeter[c].max(dk[i][c].abs());
                    }
                }
                let phones = [(pv[0] * cue_g + tick).clamp(-1.0, 1.0), (pv[1] * cue_g + tick).clamp(-1.0, 1.0)];
                outputs::put(o, map.preview, phones);
                // HV-079: the Loop Recorder in External: the input pair is recorded and the loop
                // played to Output Send (to Master when no send pair is set); the mixer's own
                // channel brings it into the set.
                if lr_ext {
                    let [l, r] = self.ext_blk.get(n).copied().unwrap_or([0.0; 2]);
                    self.looprec.alt_in = sum;
                    self.looprec.out_gain = ext_g;
                    let mut lp = self.looprec.tick_clocked([l, r], [0.0; 2], lb0 + linc * n as f64);
                    if let Some(t) = ext_lim {
                        // the same limiter as the decks: the loop (with its GAIN and the MAIN stage) cannot clip or get louder than they can
                        lp = self.ext_lr_limiter.tick_ex(lp, t, ext_boost, max_ceiling, max_rel, sr);
                    }
                    self.looprec.note_output(lp);
                    outputs::put(o, outputs::loop_pair(xo.loop_output, &map, self.looprec.lock_deck), lp);
                } else if self.looprec.state != looprec::State::Empty {
                    let lp = self.looprec.tick_clocked([0.0; 2], [0.0; 2], lb0 + linc * n as f64);
                    outputs::put(o, outputs::loop_pair(xo.loop_output, &map, self.looprec.lock_deck), lp);
                }
                let rec = [(sum[0] * rg).clamp(-1.0, 1.0), (sum[1] * rg).clamp(-1.0, 1.0)];
                for c in 0..2 {
                    rmeter[c] = rmeter[c].max(rec[c].abs());
                }
                if let Some(p) = self.rec_feed.as_mut() {
                    if p.slots() >= 2 {
                        let _ = p.push(rec[0]);
                        let _ = p.push(rec[1]);
                    } else {
                        dropped += 2;
                    }
                }
                if to_device {
                    if let Some(p) = self.cue_ring.as_mut() {
                        if p.slots() >= 2 {
                            let _ = p.push(phones[0]);
                            let _ = p.push(phones[1]);
                        } else {
                            dropped += 2;
                        }
                    }
                }
                continue;
            }
            // AUX input (microphone) into the main mix
            let mut aux = [0.0f32; 2];
            if live_took {
                // a Live Input deck plays it on its channel
                let x = self.decks.iter().zip(self.deck_buf.iter()).find(|(d, _)| d.live).map_or([0.0; 2], |(_, b)| b[n]);
                aux = x;
                ameter = ameter.max(x[0].abs().max(x[1].abs()));
            } else if let Some(q) = aux_q.as_mut() {
                let l = q.pop().unwrap_or(0.0);
                let r = q.pop().unwrap_or(l);
                aux = [l, r];
                ameter = ameter.max(l.abs().max(r.abs()));
                mix[0] += l * aux_g * hr;
                mix[1] += r * aux_g * hr;
            }
            // Master Clock metronome tick (accent on the bar's first beat)
            let tick = clock_tick(&mut self.clock_tick_t, &mut self.clock_tick_accent, self.clock_tick, beat0 + beat_inc * n as f64, beat_inc, sr);
            // LOOP RECORDER: records the main mix, the cue or the aux input; plays into the main mix
            let lr_in = match lr_source {
                looprec::Source::Main => mix,
                looprec::Source::Cue => cue,
                looprec::Source::Aux => aux,
                looprec::Source::Ext => [0.0; 2],
            };
            self.looprec.out_gain = 1.0;
            mix = self.looprec.tick_clocked(lr_in, mix, lb0 + linc * n as f64);
            if want_cue {
                cue[0] += tick;
                cue[1] += tick;
            } else {
                // without headphones the tick is heard on the main output
                mix[0] += tick;
                mix[1] += tick;
            }
            // record bus: the mix before the MAIN knob, at the AUDIO RECORDER's GAIN
            let mut rec = [mix[0] * rg, mix[1] * rg];
            let mut main = [mix[0] * mg, mix[1] * mg];
            if self.iso_on {
                main = self.iso_dsp.tick(main, self.iso, sr);
            }
            // the main mix as the headphones' MIX knob takes it: before the master's limiter,
            // as the Monitor bus has its own instance (manual 2119-2121)
            let mut main_pre = main;
            if let Some(t) = lim {
                main = self.limiters[0].tick_ex(main, t, boost, max_ceiling, max_rel, sr);
                rec = self.limiters[2].tick_ex(rec, t, boost, max_ceiling, max_rel, sr);
            }
            if self.master_mono {
                let m = 0.5 * (main[0] + main[1]);
                main = [m, m];
                let m = 0.5 * (main_pre[0] + main_pre[1]);
                main_pre = [m, m];
            }
            for c in 0..2 {
                mmeter[c] = mmeter[c].max(main[c].abs());
                rec[c] = rec[c].clamp(-1.0, 1.0);
                rmeter[c] = rmeter[c].max(rec[c].abs());
            }
            // headphones: preview player + cued channels, blended with the main mix
            let mut phones = [0.0f32; 2];
            if want_cue {
                let pv = preview_step(&self.preview, &mut self.preview_pos, &mut self.preview_playing, sr);
                cue[0] += pv[0];
                cue[1] += pv[1];
                let m = self.cue_mix;
                for c in 0..2 {
                    phones[c] = (cue[c] * (1.0 - m) + main_pre[c] * m) * cue_g;
                }
                // the Monitor bus instance, with the same boost, so a cued deck is heard at the
                // level it has on the master
                if let Some(t) = lim {
                    phones = self.limiters[1].tick_ex(phones, t, boost, max_ceiling, max_rel, sr);
                }
                if self.monitor_mono {
                    let m = 0.5 * (phones[0] + phones[1]);
                    phones = [m, m];
                }
                for p in phones.iter_mut() {
                    *p = p.clamp(-1.0, 1.0);
                }
            }
            if let Some(p) = self.rec_feed.as_mut() {
                if p.slots() >= 2 {
                    let _ = p.push(rec[0]);
                    let _ = p.push(rec[1]);
                } else {
                    dropped += 2;
                }
            }
            let mix = main;
            let o = &mut out[n * channels..(n + 1) * channels];
            o.fill(0.0);
            if channels == 1 {
                o[0] = 0.5 * (mix[0] + mix[1]);
            } else {
                // Output Master, and Output Monitor when the headphones are on a pair of this card
                let monitor = self.routing == Routing::Outputs34;
                match self.routing {
                    Routing::Split => outputs::put(o, map.master, [0.5 * (mix[0] + mix[1]), 0.5 * (phones[0] + phones[1])]),
                    _ => outputs::put(o, map.master, mix),
                }
                if monitor {
                    outputs::put(o, map.monitor, phones);
                }
                // Output Record: the record bus on its own pair; channels the master or the
                // monitor use are not overwritten
                for c in 0..2 {
                    if let Some(ch) = map.record[c].map(|c| c as usize) {
                        if ch < channels && !outputs::uses(map.master, ch) && !(monitor && outputs::uses(map.monitor, ch)) {
                            o[ch] = rec[c];
                        }
                    }
                }
            }
            if to_device {
                // the headphone device's callback keeps its own latency short (audio.rs)
                if let Some(p) = self.cue_ring.as_mut() {
                    if p.slots() >= 2 {
                        let _ = p.push(phones[0]);
                        let _ = p.push(phones[1]);
                    } else {
                        dropped += 2;
                    }
                }
            }
        }
        if self.rec_feed.is_some() {
            self.rec_frames += frames as u64;
        }
        self.dropped += dropped;
        for i in 0..NDECKS {
            let d = &mut self.decks[i];
            d.meter = meters[i].max(d.meter * 0.85);
            // -100 dB: the filters and the limiter have rung out
            d.quiet = !d.playing && peak[i] < 1e-5;
        }
        if ext {
            // the gain-reduction meter (Maximizer page) shows the deck limiter that works hardest
            for l in self.ext_limiters.iter_mut() {
                self.limiters[0].min_gain = self.limiters[0].min_gain.min(l.min_gain);
                l.min_gain = 1.0;
            }
        }
        if self.fade_markers {
            self.fade_marker_step(&pos0);
        }
        for c in 0..2 {
            self.master_meter[c] = mmeter[c].max(self.master_meter[c] * 0.85);
            self.rec_meter[c] = rmeter[c].max(self.rec_meter[c] * 0.85);
        }
        self.aux_meter = ameter.max(self.aux_meter * 0.85);
        crate::cbmarks::mark(crate::cbmarks::Sec::Mixer);
    }
}

/// One sample of the Master Clock metronome (accent on the bar's first beat).
#[inline]
fn clock_tick(t: &mut f32, accent: &mut bool, on: bool, clock_beat: f64, beat_inc: f64, sr: f32) -> f32 {
    if on && (clock_beat - beat_inc).floor() < clock_beat.floor() {
        *t = 0.0;
        *accent = clock_beat.floor().rem_euclid(4.0) < 0.5;
    }
    if *t >= TICK_SECS {
        return 0.0;
    }
    let x = *t;
    *t += 1.0 / sr;
    let env = 1.0 - x / TICK_SECS;
    let hz = if *accent { TICK_HZ * 1.5 } else { TICK_HZ };
    (2.0 * PI * hz * x).sin() * env * env * TICK_LEVEL
}

/// One frame of the preview player.
#[inline]
fn preview_step(preview: &Option<Arc<Track>>, pos: &mut f64, playing: &mut bool, sr: f32) -> [f32; 2] {
    if !*playing {
        return [0.0; 2];
    }
    let Some(t) = preview else { return [0.0; 2] };
    let (l, r) = t.frame(*pos as usize);
    *pos += t.sr as f64 / sr as f64;
    if *pos as usize >= t.frames {
        *playing = false;
    }
    [l, r]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::DEMOS;
    use crate::track::demo_track;

    fn demo(i: usize) -> Arc<Track> {
        // made once per test run: building and analysing a demo groove takes a while
        static CACHE: std::sync::OnceLock<Vec<std::sync::OnceLock<Arc<Track>>>> = std::sync::OnceLock::new();
        let c = CACHE.get_or_init(|| DEMOS.iter().map(|_| std::sync::OnceLock::new()).collect());
        c[i].get_or_init(|| {
            let d = &DEMOS[i];
            Arc::new(demo_track(d.title, d.bpm, d.bars, d.root, d.style))
        })
        .clone()
    }

    #[test]
    fn detects_demo_tempos_and_keys() {
        // roots: 60 = C major (0), 57 = A major (9), 62 = D major (2), 55 = G major (7)
        let keys = [0u8, 9, 2, 7];
        for (i, d) in DEMOS.iter().enumerate() {
            let t = demo(i);
            assert!((t.bpm - d.bpm).abs() < 0.01, "{}: got {} want {}", d.title, t.bpm, d.bpm);
            // the key or its relative (HV-101: the hybrid detector hears A major's demo as F# minor, the same notes)
            assert!(t.key.is_some_and(|k| crate::keydetect::mirex(k, keys[i]) >= 0.3), "{} key {:?}, want {} or its relative", d.title, t.key, keys[i]);
            // the demo kicks sit exactly on the beats from the first frame: the grid must too
            let b = t.beat_frames();
            let off = t.grid_offset.rem_euclid(b);
            let err_ms = off.min(b - off) / t.sr as f64 * 1000.0;
            assert!(err_ms < 3.0, "{}: grid {err_ms:.1} ms off the kicks", d.title);
        }
    }

    #[test]
    fn multicore_renders_the_same_as_one_core() {
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..3 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                // key lock at a changed tempo: the heavy path
                e.decks[d].tempo = 0.3 + 0.1 * d as f32;
            }
            e.decks[1].beat_tick = true;
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..40 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let a = run(false);
        let b = run(true);
        assert!(a.iter().any(|x| x.abs() > 0.01), "silent");
        assert_eq!(a, b, "multi-core output differs from one core");
    }

    #[test]
    fn the_workers_leave_the_audio_thread_its_own_core() {
        use crate::workpool::workers_for;
        // the Yoga: 8 logical processors, 4 cores, 3 of them for audio: three, as measured so far
        assert_eq!(workers_for(8, 3), 3);
        // the mini PC: 16 logical, 7 of 8 cores for audio: the cap of three
        assert_eq!(workers_for(16, 7), 3);
        // below the minimum spec: 2 cores for audio leave one worker, 1 core still one
        assert_eq!(workers_for(8, 2), 1);
        assert_eq!(workers_for(4, 1), 1);
        assert_eq!(workers_for(2, 2), 0, "two processors: no workers, as before");
        assert_eq!(workers_for(8, 0), 3, "cores not known: by processors, as before");
        let cores = [(1u8, 0b11usize), (1, 0b1100), (1, 0b11_0000), (1, 0b1100_0000)];
        assert_eq!(crate::sys::audio_cores_in(&cores, 0b1111_1100), 3);
        assert_eq!(crate::sys::audio_cores_in(&cores, 0), 4);
    }

    // Real stalls and a process-wide wait counter that any other test using the pool also drains:
    // not in the main suite. Run it with `cargo test a_held_up_worker -- --ignored --test-threads=1`.
    #[test]
    #[ignore]
    fn a_held_up_worker_is_waited_for_measured_and_changes_nothing_in_the_sound() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // HV-094: a worker Windows holds up after it took a deck (the Yoga's 35 ms worst): the
        // callback waits for it (it is writing that deck), the wait is kept for the soak log, and
        // the sound is the same as with one core
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..4 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.25;
            }
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..30 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let one = run(false);
        let _ = crate::workpool::take_waits();
        crate::workpool::TEST_STALL_MS.store(12, std::sync::atomic::Ordering::SeqCst);
        let held = run(true);
        crate::workpool::TEST_STALL_MS.store(0, std::sync::atomic::Ordering::SeqCst);
        let (longest, over) = crate::workpool::take_waits();
        assert_eq!(one, held, "the sound is the same");
        assert!(longest >= 5.0 && over >= 1, "the wait for the held-up worker was kept: {longest:.2} ms, {over} over 5 ms");
        assert!(crate::workpool::describe_workers().contains("worker 0:"), "{}", crate::workpool::describe_workers());
    }

    /// HV-179: the pool is a wait on other threads, so it is used only when two decks have work: one playing deck and one that is loaded but
    /// stopped render on the audio thread alone; two playing decks use the pool.
    #[test]
    fn the_pool_is_used_only_when_two_decks_have_work() {
        let mut e = Engine::new(44100.0);
        e.multicore = true;
        e.pool_prepare();
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        let before = crate::workpool::pool_runs();
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        assert_eq!(crate::workpool::pool_runs(), before, "one deck playing, one stopped: no pool");
        e.decks[1].playing = true;
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        assert!(crate::workpool::pool_runs() >= before + 20, "two decks playing: the pool runs");
    }

    /// HV-179: a worker held up for longer than 3 ms opens the circuit breaker: the audio thread then renders every deck itself for the next
    /// seconds (two decks, or all four: one core carries four Stem Decks with key lock at about half a period, M1), so it cannot wait on that
    /// worker again; the sound is the same as with one core.
    #[test]
    fn a_held_up_worker_opens_the_breaker_and_later_blocks_do_not_wait() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let run = |mc: bool, n: usize| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..n {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.25;
            }
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..40 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        for n in [2usize, 3, 4] {
            let one = run(false, n);
            // HV-305: a worker is held up only if one claims a job before the audio thread has taken them all, and on a machine under heavy
            // load (a parallel build) no worker may even be awake yet for a whole run: nothing is held up then, so run it again (the sound
            // is checked on every run; only a run in which a worker was held up can say anything about the breaker)
            let (mut held, mut over, mut trips) = (Vec::new(), 0, 0);
            for _attempt in 0..30 {
                let _ = crate::workpool::take_waits();
                let _ = crate::workpool::take_trips();
                // the breaker is process-wide and stays open for seconds: the pass before this one (or another test) may have tripped it
                crate::workpool::reset_breaker_for_tests();
                crate::workpool::TEST_STALL_MS.store(12, std::sync::atomic::Ordering::SeqCst);
                held = run(true, n);
                crate::workpool::TEST_STALL_MS.store(0, std::sync::atomic::Ordering::SeqCst);
                (_, over) = crate::workpool::take_waits();
                trips = crate::workpool::take_trips();
                assert_eq!(one, held, "{n} decks: the sound is the same");
                if trips >= 1 {
                    break;
                }
            }
            assert_eq!(one, held, "{n} decks: the sound is the same");
            assert!(trips >= 1, "{n} decks: a held-up worker tripped the breaker");
            assert!(over <= 2, "{n} decks: after it opened no more blocks waited for a worker (a stalled worker would have made 40 waits): {over}");
        }
    }

    #[test]
    fn the_worker_pool_runs_four_decks_for_a_long_time_without_hanging_or_changing_the_sound() {
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..4 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.2 + 0.05 * d as f32;
            }
            let mut sum = 0.0f64;
            let mut buf = vec![0.0f32; 2 * 256];
            for _ in 0..3000 {
                e.render(&mut buf, 2);
                sum += buf.iter().map(|x| *x as f64).sum::<f64>();
            }
            sum
        };
        assert_eq!(run(false), run(true));
    }

    /// HV-092: the per-part selector. With the default picks every part is the
    /// orig paths sample for sample; picking clean for a part changes only what it should.
    #[test]
    fn dsp_picks_keep_orig_bit_identical_and_switch_each_part() {
        use crate::dsp_pick::{Pick, Picks, ALL_ORIG, DEFAULT_PICKS};
        let run = |pk: Picks| {
            let mut e = Engine::new(44100.0);
            e.dsp_picks = pk;
            e.limiter_type = LimiterType::Classic;
            e.limiter_on = true;
            e.master_vol = 1.0;
            for d in 0..2 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].gain = 1.0;
                e.decks[d].eq = [0.8, 0.3, 0.1];
                e.decks[d].mfx_on = true;
                e.decks[d].mfx_sel = 0;
                e.decks[d].filter = if d == 0 { 0.25 } else { 0.8 };
            }
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..200 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let base = run(ALL_ORIG);
        assert!(base.iter().any(|x| x.abs() > 0.05) && base.iter().all(|x| x.is_finite()));
        // the default picks are all orig: bit-identical to the paths from before the selector
        let def = run(DEFAULT_PICKS);
        assert!(def.iter().zip(&base).all(|(a, b)| a.to_bits() == b.to_bits()), "default picks changed the orig paths");
        for (name, pk) in [
            ("eq", Picks { eq: Pick::Clean, ..ALL_ORIG }),
            ("filter", Picks { filter: Pick::Clean, ..ALL_ORIG }),
            ("limiter", Picks { limiter: Pick::Clean, ..ALL_ORIG }),
        ] {
            let o = run(pk);
            assert!(o.iter().all(|x| x.is_finite() && x.abs() <= 1.01), "{name}: out of range");
            assert!(o.iter().zip(&base).any(|(a, b)| a != b), "{name}: picking clean changed nothing");
        }
    }

    #[test]
    fn plays_loops_and_syncs() {
        let mut e = Engine::new(44100.0);
        e.eq_type = EqType::ZIso;
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.xfader = 0.0;
        e.decks[0].pos = e.decks[0].track.as_ref().unwrap().grid_offset;
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 4410];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.05, "no sound: {peak}");
        assert_eq!(e.master_deck, Some(0));
        // loop of 1 beat keeps the playhead inside
        e.decks[0].set_loop_idx(5);
        e.decks[0].toggle_loop();
        let (li, lo) = (e.decks[0].loop_in, e.decks[0].loop_out);
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        let p = e.decks[0].pos;
        assert!(p >= li && p < lo, "pos {p} not in loop {li}..{lo}");
        // sync deck B (120) to A (112)
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        for _ in 0..10 {
            e.render(&mut buf, 2);
        }
        let ba = e.decks[0].bpm().unwrap();
        let bb = e.decks[1].bpm().unwrap();
        assert!((ba - bb).abs() < 0.01, "bpm {ba} vs {bb}");
        let mut dp = (e.decks[0].phase() - e.decks[1].phase()).abs();
        if dp > 0.5 {
            dp = 1.0 - dp;
        }
        assert!(dp < 0.01, "phase diff {dp}");
        // kills silence a deck (isolator EQ)
        e.decks[0].kill = [true; 3];
        e.decks[1].playing = false;
        for _ in 0..3 {
            e.render(&mut buf, 2);
        }
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak < 0.01, "kill left sound: {peak}");
    }

    fn phase_gap(e: &Engine, a: usize, b: usize) -> f64 {
        let dp = (e.decks[a].phase() - e.decks[b].phase()).abs();
        if dp > 0.5 { 1.0 - dp } else { dp }
    }

    #[test]
    fn tempo_sync_aligns_on_sync_and_loop_exit_resyncs() {
        let mut e = Engine::new(44100.0);
        e.beat_sync = false; // TempoSync
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        // a deck started out of phase, then SYNC pressed: phase aligned even in TempoSync
        e.decks[1].pos = 0.37 * e.decks[1].beat_len() + e.decks[1].track.as_ref().unwrap().grid_offset;
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        e.render(&mut buf, 2);
        assert!(phase_gap(&e, 0, 1) < 0.01, "tempo sync did not align: {}", phase_gap(&e, 0, 1));
        // a 1/4-beat loop on the synced deck, left after an odd number of passes, breaks the phase;
        // leaving the loop lines it up again
        e.decks[1].set_loop_idx(3);
        e.decks[1].toggle_loop();
        for _ in 0..7 {
            e.render(&mut buf, 2);
        }
        e.decks[1].pos += 0.25 * e.decks[1].beat_len();
        e.decks[1].toggle_loop();
        e.render(&mut buf, 2);
        assert!(phase_gap(&e, 0, 1) < 0.01, "loop exit did not resync: {}", phase_gap(&e, 0, 1));
        // master stops: the playing synced deck takes over
        e.decks[0].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(1));
    }

    /// HV-013(a): a stopped deck's mixing chain rests once its channel is silent, and the deck
    /// plays on as if it had run all along; with an FX unit on it, it never rests (the echo goes on).
    #[test]
    fn a_stopped_silent_deck_rests_and_plays_again_the_same() {
        let blocks = |e: &mut Engine, n: usize, keep_awake: bool| {
            let mut buf = vec![0.0f32; 2 * 512];
            let mut out = Vec::new();
            for _ in 0..n {
                if keep_awake {
                    e.decks[0].quiet = false;
                }
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let run = |keep_awake: bool| {
            let mut e = Engine::new(44100.0);
            e.decks[0].load(demo(0), Some(0));
            e.decks[0].playing = true;
            e.decks[0].filter = 0.3;
            e.decks[0].mfx_on = true;
            blocks(&mut e, 40, keep_awake);
            e.decks[0].playing = false;
            blocks(&mut e, 200, keep_awake);
            let rested = e.decks[0].quiet;
            e.decks[0].playing = true;
            (rested, blocks(&mut e, 40, keep_awake))
        };
        let (rested, a) = run(false);
        let (_, b) = run(true);
        assert!(rested, "the stopped deck never rested");
        assert!(a.iter().any(|x| x.abs() > 0.01), "silent after play");
        let worst = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        assert!(worst < 1e-4, "plays differently after its rest: {worst}");

        // a delay on the deck: its echoes are heard after the stop
        let mut e = fx_engine();
        e.fx.select(0, 0, fx::FxKind::Delay);
        e.fx.units[0].dw = 0.7;
        run_fx(&mut e, 20);
        e.decks[0].playing = false;
        let mut buf = vec![0.0f32; 2 * 512];
        let mut late = 0.0f32;
        for k in 0..100 {
            e.render(&mut buf, 2);
            if k >= 20 {
                late = late.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            }
        }
        assert!(late > 0.001, "the delay's echo stopped with the deck");
    }

    /// Play deck A through FX unit 1 for 2 s; returns the loudest output sample.
    fn run_fx(e: &mut Engine, blocks: usize) -> f32 {
        let mut buf = vec![0.0f32; 2 * 4410];
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            e.fx_prepare();
            e.render(&mut buf, 2);
            assert!(buf.iter().all(|x| x.is_finite()), "not finite");
            peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
        }
        peak
    }

    fn fx_engine() -> Engine {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(demo(0), Some(0));
        e.decks[0].playing = true;
        e.decks[0].fx[0] = true;
        e.fx.units[0].on = true;
        e
    }

    #[test]
    fn every_effect_makes_finite_sound() {
        // Single mode: each effect with its defaults, fully wet
        for &k in fx::ALL_FX.iter() {
            let mut e = fx_engine();
            e.fx.select(0, 0, k);
            e.fx.units[0].dw = 1.0;
            let peak = run_fx(&mut e, 20);
            assert!(peak > 0.001, "{k:?} silent in Single mode");
        }
        // Group mode: each effect in each slot of the chain, amount at 0.7
        for &k in fx::ALL_FX.iter() {
            let mut e = fx_engine();
            e.fx.set_mode(0, fx::FxMode::Group);
            for s in 0..3 {
                e.fx.select(0, s, k);
                e.fx.units[0].amount[s] = 0.7;
            }
            e.fx.units[0].slot_on = [true; 3];
            e.fx.units[0].dw = 0.8;
            let peak = run_fx(&mut e, 12);
            assert!(peak > 0.001, "{k:?} silent in Group mode");
        }
    }

    #[test]
    fn every_mixer_fx_makes_finite_sound() {
        // the Filter (selection 0), then every Mixer FX in slot 1
        for sel in 0..2 {
            for &kind in fx::MIXER_FX_CHOICES.iter().take(if sel == 0 { 1 } else { 9 }) {
                let mut e = Engine::new(44100.0);
                e.fx.mixer_slots[0] = kind;
                e.decks[0].load(demo(0), Some(0));
                e.decks[0].playing = true;
                e.decks[0].mfx_on = true;
                e.decks[0].mfx_sel = sel;
                for knob in [0.1f32, 0.9] {
                    e.decks[0].filter = knob;
                    let peak = run_fx(&mut e, 6);
                    assert!(peak > 0.001, "{kind:?} sel {sel} knob {knob} silent");
                }
            }
        }
    }

    #[test]
    fn rst_restores_defaults() {
        let mut e = fx_engine();
        e.fx.select(0, 0, fx::FxKind::Flanger);
        e.fx.units[0].k = [1.0, 0.0, 0.1];
        e.fx.units[0].b = [true, true, false];
        e.fx.reset(0);
        assert_eq!(e.fx.units[0].k, fx::FxKind::Flanger.info().defaults);
        assert_eq!(e.fx.units[0].b, [false; 3]);
    }

    #[test]
    fn post_fader_stays_audible_with_fader_down() {
        for routing in [fx::FxRouting::PostFader, fx::FxRouting::Insert] {
            let mut e = fx_engine();
            e.fx.units[0].routing = routing;
            e.fx.select(0, 0, fx::FxKind::Delay);
            e.fx.units[0].k = [0.0, 0.8, 0.95]; // long, strong echoes
            e.fx.units[0].dw = 0.7;
            run_fx(&mut e, 20);
            e.decks[0].volume = 0.0;
            // skip the block in which the fader moves, then listen
            run_fx(&mut e, 1);
            let tail = run_fx(&mut e, 4);
            match routing {
                fx::FxRouting::PostFader => assert!(tail > 0.005, "post fader tail gone: {tail}"),
                _ => assert!(tail < 1e-4, "insert heard with the fader down: {tail}"),
            }
        }
    }

    #[test]
    fn headphones_split_and_recorder() {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(demo(0), Some(0));
        e.decks[0].playing = true;
        e.decks[0].volume = 0.0; // silent on the main mix
        e.decks[0].cue_phones = true;
        e.cue_mix = 0.0;
        e.routing = Routing::Split;
        let (tx, rx) = rtrb::RingBuffer::new(4 * 4410);
        e.rec_feed = Some(tx);
        let mut buf = vec![0.0f32; 2 * 4410];
        e.render(&mut buf, 2);
        let left = buf.iter().step_by(2).fold(0.0f32, |m, x| m.max(x.abs()));
        let right = buf.iter().skip(1).step_by(2).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(left < 1e-4 && right > 0.01, "left {left} right {right}");
        assert_eq!(rx.slots(), 2 * 4410, "the record bus reaches the recorder's ring");
    }

    /// A test tone track (220 Hz, 120 BPM grid from frame 0).
    fn tone(secs: f64, amp: f32) -> Arc<Track> {
        let sr = 44100usize;
        let frames = (secs * sr as f64) as usize;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = amp * (2.0 * PI * 220.0 * i as f32 / sr as f32).sin();
            data.push(v);
            data.push(v);
        }
        Arc::new(Track {
            title: "tone".into(),
            artist: String::new(),
            sr: sr as u32,
            data,
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: None,
        })
    }
    fn peak_after(e: &mut Engine, blocks: usize) -> f32 {
        let mut buf = vec![0.0f32; 2 * 1024];
        let mut peak = 0.0f32;
        for b in 0..blocks {
            e.render(&mut buf, 2);
            if b >= 2 {
                peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            }
        }
        peak
    }
    fn tone_engine(hr: f32, lim: bool, t: LimiterType) -> Engine {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(tone(5.0, 0.5), Some(0));
        e.decks[0].playing = true;
        e.decks[0].xf_side = XfSide::Thru;
        e.headroom_db = hr;
        e.limiter_on = lim;
        e.limiter_type = t;
        e
    }

    /// HV-292 / HV-302: the channel meters read after the channel fader by default (the LEDs fall with it); before it by choice.
    #[test]
    fn channel_meter_follows_the_fader_after_it_and_not_before_it() {
        assert!(Engine::new(44100.0).meter_post_fader, "post-fader is the default");
        let mut post = tone_engine(0.0, false, LimiterType::Classic);
        peak_after(&mut post, 10);
        let full = post.decks[0].meter;
        post.decks[0].volume = 0.25;
        peak_after(&mut post, 40);
        assert!(post.decks[0].meter < full * 0.5, "post-fader: the meter fell with the fader ({} of {full})", post.decks[0].meter);
        let mut pre = tone_engine(0.0, false, LimiterType::Classic);
        pre.meter_post_fader = false;
        peak_after(&mut pre, 10);
        let full = pre.decks[0].meter;
        pre.decks[0].volume = 0.25;
        peak_after(&mut pre, 40);
        assert!((pre.decks[0].meter - full).abs() < 0.05, "pre-fader: the meter ignores the fader ({} of {full})", pre.decks[0].meter);
    }

    /// HV-302: the lit LED count the mixer draws (the same `deck.meter` it reads) drops when the fader comes down.
    #[test]
    fn channel_leds_fall_with_the_fader() {
        use crate::widgets::meter16_lit;
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        peak_after(&mut e, 10);
        let up = meter16_lit(e.decks[0].meter);
        e.decks[0].volume = 0.25;
        peak_after(&mut e, 40);
        let down = meter16_lit(e.decks[0].meter);
        assert!(up >= 10 && down + 3 <= up, "LEDs lit: {up} at full fader, {down} at 0.25");
        e.decks[0].volume = 0.0;
        peak_after(&mut e, 80);
        assert_eq!(meter16_lit(e.decks[0].meter), 0, "fader at zero: no LED lit");
    }

    #[test]
    fn headroom_and_limiter_levels() {
        // defaults from sub_140c04fe0: limiter on, Transparent, headroom -3 dB, autogain on
        let d = Engine::new(44100.0);
        assert!(d.limiter_on && d.limiter_type == LimiterType::Maximizer && d.headroom_db == -3.0 && d.autogain);
        // headroom lowers the channel level by its amount (limiter off: nothing else acts)
        let p0 = peak_after(&mut tone_engine(0.0, false, LimiterType::Classic), 20);
        let p6 = peak_after(&mut tone_engine(-6.0, false, LimiterType::Classic), 20);
        assert!((p0 - 0.5).abs() < 0.01, "{p0}");
        assert!((20.0 * (p6 / p0).log10() + 6.0).abs() < 0.1, "{p0} {p6}");
        // channel meters: with Apply Headroom to Channel Meters they show the lowered level
        let mut e = tone_engine(-6.0, false, LimiterType::Classic);
        peak_after(&mut e, 10);
        assert!((e.decks[0].meter - 0.5).abs() < 0.02, "meter {}", e.decks[0].meter);
        e.headroom_meters = true;
        e.decks[0].meter = 0.0;
        peak_after(&mut e, 10);
        assert!((e.decks[0].meter - 0.25).abs() < 0.02, "meter {}", e.decks[0].meter);
        // a loud mix: past full scale without the limiter, held below it by each limiter type
        for t in mixer::LIMITER_TYPES {
            let mut e = tone_engine(0.0, true, t);
            e.decks[0].gain = 1.0; // +12 dB
            let p = peak_after(&mut e, 30);
            assert!(p <= 1.0 + 1e-5 && p > 0.8, "{t:?}: {p}");
        }
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        e.decks[0].gain = 1.0;
        assert!(peak_after(&mut e, 30) > 1.5, "limiter off must not limit");
        // the Maximizer's boost lifts a quiet mix: 0.5 at -12 dB headroom, +6 dB boost
        let mut e = tone_engine(-12.0, true, LimiterType::Maximizer);
        e.max_boost_db = 6.0;
        let p = peak_after(&mut e, 40);
        assert!((p - 0.5 * 0.2512 * 1.9953).abs() < 0.01, "{p}");
        // mono master output
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        e.decks[0].pan = 0.0; // left only
        e.master_mono = true;
        let mut buf = vec![0.0f32; 2 * 1024];
        for _ in 0..4 {
            e.render(&mut buf, 2);
        }
        assert!(buf.chunks(2).all(|f| (f[0] - f[1]).abs() < 1e-6));
        assert!(buf.iter().any(|x| x.abs() > 0.1));
    }

    #[test]
    fn maximizer_defaults_and_its_three_internal_instances() {
        // the user's Traktor 3.11.1: OzoneMaximizer.Threshold -3.0 (a 3 dB boost), Preset 0
        let d = Engine::new(44100.0);
        assert!(d.max_boost_db == 3.0 && d.max_release == mixer::REL_FAST && d.max_ceiling_db == mixer::DEFAULT_CEILING_DB);
        // a quiet cued deck: the Monitor bus instance lifts the headphones by the same boost as
        // the master, so the deck is heard at the level it has on the master
        let mut e = tone_engine(0.0, true, LimiterType::Maximizer);
        e.max_boost_db = 6.0;
        e.decks[0].load(tone(5.0, 0.1), Some(0));
        e.decks[0].playing = true;
        e.decks[0].cue_phones = true;
        e.routing = Routing::Outputs34;
        e.outputs.monitor = [Some(2), Some(3)];
        e.cue_mix = 0.0;
        e.cue_vol = 1.0;
        let mut buf = vec![0.0f32; 4 * 1024];
        let (mut pm, mut pp) = (0.0f32, 0.0f32);
        for b in 0..30 {
            e.render(&mut buf, 4);
            if b >= 4 {
                for f in buf.chunks(4) {
                    pm = pm.max(f[0].abs());
                    pp = pp.max(f[2].abs());
                }
            }
        }
        let boosted = 0.1 * 10f32.powf(6.0 / 20.0);
        assert!((pm - boosted).abs() < 0.005 && (pp - boosted).abs() < 0.005, "master {pm} phones {pp}");
        // a loud mix with the whole boost: master, headphones (MIX knob half way) and recording
        // all held at the ceiling
        let mut e = tone_engine(0.0, true, LimiterType::Maximizer);
        e.max_boost_db = mixer::MAX_BOOST_DB;
        e.decks[0].gain = 1.0;
        e.decks[0].cue_phones = true;
        e.routing = Routing::Outputs34;
        e.outputs.monitor = [Some(2), Some(3)];
        e.cue_mix = 0.5;
        e.cue_vol = 1.0;
        e.outputs.record = [Some(4), Some(5)];
        e.rec_gain = 1.0;
        let mut buf = vec![0.0f32; 6 * 1024];
        let mut p = [0.0f32; 6];
        for _ in 0..30 {
            e.render(&mut buf, 6);
            for f in buf.chunks(6) {
                for c in 0..6 {
                    p[c] = p[c].max(f[c].abs());
                }
            }
        }
        for c in [0, 2, 4] {
            // a new engine's Maximizer holds the peaks at its default ceiling (-1.0 dB, HV-261)
            let ceiling = 10f32.powf(mixer::DEFAULT_CEILING_DB / 20.0);
            assert!(p[c] <= ceiling + 1e-6 && p[c] > 0.85, "channel {}: {p:?}", c + 1);
        }
        assert!(e.limiters[0].take_reduction_db() > 12.0);
    }

    /// HV-303: the headphones' CUE / MIX knob measured at full cue, full master and half way.
    /// Deck A (0.2) is cued only (fader down); deck B (0.4) is on the master and not cued.
    #[test]
    fn hv303_cue_mix_knob_isolates_cue_or_master_or_blends() {
        let run = |mix: f32| {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.decks[0].load(tone(5.0, 0.2), Some(0));
            e.decks[0].playing = true;
            e.decks[0].volume = 0.0;
            e.decks[0].cue_phones = true;
            e.decks[1].load(tone(5.0, 0.4), Some(0));
            e.decks[1].playing = true;
            e.decks[1].xf_side = XfSide::Thru;
            e.routing = Routing::Outputs34;
            e.outputs.monitor = [Some(2), Some(3)];
            e.cue_mix = mix;
            e.cue_vol = 1.0;
            let mut buf = vec![0.0f32; 4 * 1024];
            let (mut pm, mut pp) = (0.0f32, 0.0f32);
            for b in 0..20 {
                e.render(&mut buf, 4);
                if b >= 4 {
                    for f in buf.chunks(4) {
                        pm = pm.max(f[0].abs());
                        pp = pp.max(f[2].abs());
                    }
                }
            }
            (pm, pp)
        };
        let (main_c, cue_only) = run(0.0);
        let (_, master_only) = run(1.0);
        let (_, blend) = run(0.5);
        println!("HV-303 levels: main {main_c:.4}, full cue {cue_only:.4}, full master {master_only:.4}, half {blend:.4}");
        assert!(main_c > 0.3, "deck B is on the master: {main_c}");
        assert!((cue_only - 0.2).abs() < 0.01, "full cue is deck A alone: {cue_only}");
        assert!((master_only - main_c).abs() < 0.01, "full master is the master alone: {master_only} vs {main_c}");
        assert!((blend - 0.5 * (cue_only + master_only)).abs() < 0.02, "half way blends both: {blend}");
    }

    #[test]
    fn limiter_off_is_bit_exact_whatever_its_type() {
        // with the limiter off, its type, the Maximizer's boost and preset leave no trace on the
        // main, monitor or record output
        let run = |t: LimiterType, boost: f32, preset: usize| {
            let mut e = tone_engine(-3.0, false, t);
            e.decks[0].gain = 1.0; // +12 dB, past full scale
            e.decks[0].cue_phones = true;
            e.routing = Routing::Outputs34;
            e.outputs.monitor = [Some(2), Some(3)];
            e.cue_mix = 0.3;
            e.outputs.record = [Some(4), Some(5)];
            e.max_boost_db = boost;
            e.max_release = if preset == 1 { mixer::REL_SLOW } else { mixer::REL_FAST };
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 6 * 1024];
            for _ in 0..10 {
                e.render(&mut buf, 6);
                out.extend(buf.iter().map(|x| x.to_bits()));
            }
            out
        };
        let base = run(LimiterType::Classic, 0.0, 0);
        assert!(base.iter().any(|&b| f32::from_bits(b).abs() > 1.2), "the master is not limited");
        assert_eq!(base, run(LimiterType::Transparent, 0.0, 0));
        assert_eq!(base, run(LimiterType::Maximizer, mixer::MAX_BOOST_DB, 1));
    }

    #[test]
    fn autogain_is_applied_at_load() {
        let mut d = Deck::new(XfSide::Left, 44100.0);
        d.gain = 0.9;
        mixer::on_load(&mut d, true, Some(-6.0), false);
        assert!((knob_db(d.gain) + 6.0).abs() < 0.01, "{}", knob_db(d.gain));
        assert_eq!(d.auto_gain_db, Some(-6.0));
        // Enable Autogain off: the knob stays
        d.gain = 0.7;
        mixer::on_load(&mut d, false, Some(-6.0), false);
        assert_eq!(d.gain, 0.7);
        // Reset all mixer controls, then autogain
        d.eq = [0.1; 3];
        mixer::on_load(&mut d, true, Some(3.0), true);
        assert_eq!(d.eq, [0.5; 3]);
        assert!((knob_db(d.gain) - 3.0).abs() < 0.01);
        // no analysed gain: the reset leaves 0 dB
        mixer::on_load(&mut d, true, None, true);
        assert_eq!(d.gain, 0.5);
    }

    /// Two decks of the same tone playing, A the tempo master at +4 %, B synced to it.
    fn handover_rig() -> (Engine, Vec<f32>) {
        let mut e = Engine::new(44100.0);
        for d in 0..2 {
            e.decks[d].load(tone(60.0, 0.1), Some(d));
        }
        let mut buf = vec![0.0f32; 2 * 441];
        e.decks[0].tempo = 0.5;
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, Some(0));
        (e, buf)
    }

    fn ph_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(1.0);
        d.min(1.0 - d)
    }

    #[test]
    fn sync_on_the_master_hands_the_tempo_to_the_master_clock() {
        // HV-089, the user's requirement: SYNC on the master deck hands over to the Master Clock
        for already_lit in [false, true] {
            let (mut e, mut buf) = handover_rig();
            assert!(e.auto_master);
            if already_lit {
                // a master deck whose SYNC stayed lit (HV-033; lit here with the setting off,
                // as a synced deck that became master by AUTO): the press turns it off
                e.sync_to_clock = false;
                e.decks[0].sync = true;
                e.render(&mut buf, 2);
                assert_eq!(e.master_deck, Some(0));
                e.sync_to_clock = true;
                e.decks[0].sync = false;
            } else {
                e.decks[0].sync = true;
            }
            let (bpm_a, bpm_b) = (e.decks[0].bpm().unwrap(), e.decks[1].bpm().unwrap());
            let (ph_a, ph_b) = (e.decks[0].phase(), e.decks[1].phase());
            e.render(&mut buf, 2);
            // the clock is master, at the deck's tempo, and holds it (AUTO off)
            assert_eq!(e.master_deck, None, "lit before: {already_lit}");
            assert!(!e.auto_master);
            assert!((e.clock_bpm - bpm_a).abs() < 1e-6, "clock {} deck {}", e.clock_bpm, bpm_a);
            assert!(e.decks[0].sync, "the deck shows SYNC and follows the clock");
            // no tempo or phase jump on either deck (one 10 ms block on)
            let adv = bpm_a / 60.0 * 0.01;
            assert!((e.decks[0].bpm().unwrap() - bpm_a).abs() < 0.01 && (e.decks[1].bpm().unwrap() - bpm_b).abs() < 0.01);
            assert!(ph_gap(e.decks[0].phase(), ph_a + adv) < 0.01, "deck A's beat moved");
            assert!(ph_gap(e.decks[1].phase(), ph_b + adv) < 0.01, "deck B's beat moved");
            // both follow the clock, on its beat, for the next seconds
            for _ in 0..300 {
                e.render(&mut buf, 2);
            }
            assert_eq!(e.master_deck, None, "the clock holds the tempo master");
            assert!((e.clock_bpm - bpm_a).abs() < 1e-6, "the clock holds the tempo");
            for d in 0..2 {
                assert!((e.decks[d].bpm().unwrap() - bpm_a).abs() < 0.01);
                assert!(ph_gap(e.decks[d].phase(), e.master_phase()) < 0.02, "deck {d} on the clock's beat");
            }
            // a deck's MASTER takes it back
            e.set_master_deck(1);
            e.render(&mut buf, 2);
            assert_eq!(e.master_deck, Some(1));
        }
    }

    #[test]
    fn sync_on_the_master_in_manual_mode_and_with_the_setting_off() {
        // manual master mode: the same hand-over
        let (mut e, mut buf) = handover_rig();
        e.auto_master = false;
        e.set_master_deck(0);
        e.render(&mut buf, 2);
        let bpm = e.decks[0].bpm().unwrap();
        e.decks[0].sync = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        assert!((e.clock_bpm - bpm).abs() < 1e-6);
        // the setting off: Traktor's behaviour, the deck stays master
        let (mut e, mut buf) = handover_rig();
        e.sync_to_clock = false;
        e.decks[0].sync = true;
        for _ in 0..10 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, Some(0));
        assert!(e.auto_master);
        // SYNC on a deck that is not the master: as before
        let (mut e, mut buf) = handover_rig();
        e.decks[1].sync = false;
        e.render(&mut buf, 2);
        e.decks[1].sync = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
    }

    #[test]
    fn master_clock_and_auto_rules() {
        let mut e = Engine::new(44100.0);
        for d in 0..3 {
            e.decks[d].load(tone(60.0, 0.1), Some(d));
        }
        let mut buf = vec![0.0f32; 2 * 441];
        // nothing plays: the Master Clock is tempo master
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        // AUTO: the deck that starts becomes master, the clock follows its tempo
        e.decks[0].tempo = 0.5; // +4 % at 8 %
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
        assert!((e.clock_bpm - 124.8).abs() < 0.01, "{}", e.clock_bpm);
        // a second deck started while the master plays does not take over
        e.decks[2].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
        // the master stops: a playing synced deck takes over
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        e.render(&mut buf, 2);
        e.decks[0].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(1));
        // the master stops and no synced deck plays: the Master Clock takes over
        e.decks[1].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None, "deck C plays but is not synced");
        e.decks[2].playing = false;
        // Master Clock as tempo source: decks sync to its tempo and beat
        e.clock_as_master();
        assert!(!e.auto_master);
        e.set_clock_bpm(128.0);
        e.decks[1].pos = 0.3 * 22050.0 + 44100.0;
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        for _ in 0..30 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, None, "manual mode keeps the clock");
        assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01, "{:?}", e.decks[1].bpm());
        let mut dp = (e.master_phase() - e.decks[1].phase()).abs();
        if dp > 0.5 {
            dp = 1.0 - dp;
        }
        assert!(dp < 0.02, "phase to the clock {dp}");
        // the clock bend moves the synced deck too
        e.clock_bend = 1.0;
        e.render(&mut buf, 2);
        assert!(e.decks[1].bpm().unwrap() > 128.5);
        e.clock_bend = 0.0;
        // a deck MASTER button in manual mode
        e.set_master_deck(0);
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0), "stays though deck A is stopped");
        // Only On-Air Decks can be Tempo Master: a deck with its fader down does not become master
        let mut e = Engine::new(44100.0);
        e.on_air_master = true;
        e.decks[0].load(tone(60.0, 0.1), Some(0));
        e.decks[0].volume = 0.0;
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        e.decks[0].volume = 1.0;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0), "on air now");
    }

    #[test]
    fn eq_types_in_the_mixer_and_persist_key() {
        for t in mixer::EQ_TYPES {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.eq_type = t;
            let p = peak_after(&mut e, 20);
            assert!((p - 0.5).abs() < 0.03, "{t:?} not flat: {p}");
            e.decks[0].kill = [true; 3];
            e.decks[0].kill_midlow = true;
            let p = peak_after(&mut e, 20);
            assert!(p < 0.01, "{t:?} kills left {p}");
        }
        // every filter type runs in the channel
        for ft in mixer::FILTER_TYPES {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.filter_type = ft;
            e.decks[0].filter = 0.2;
            let p = peak_after(&mut e, 20);
            assert!(p.is_finite() && p > 0.01, "{ft:?}: {p}");
        }
        // Key Lock (Preserve Pitch): locks the key heard after a tempo change
        let mut d = Deck::new(XfSide::Left, 44100.0);
        d.keylock = false;
        d.tempo = 0.5; // +4 %
        d.keylock_preserve();
        assert!(d.keylock);
        let k = 12.0 * 1.04f64.log2();
        assert!((d.key_total() - k).abs() < 1e-9);
        assert!((d.pitch_semitones() - k).abs() < 1e-9);
        d.tempo = 0.0;
        assert!((d.pitch_semitones() - k).abs() < 1e-9, "the key stays when the tempo changes");
        // the stripe Key Lock off and on resets the key (and the Key knob)
        d.toggle_keylock();
        d.toggle_keylock();
        assert_eq!(d.key_total(), 0.0);
    }

    #[test]
    fn gain_curve_matches_sheet() {
        assert!((knob_db(0.5)).abs() < 1e-4);
        assert!((knob_db(1.0) - 12.04).abs() < 0.01);
        let (l, r) = Engine::xf_gains(0.0, 0.0);
        assert!((l - r).abs() < 1e-6 && (l - 0.7071).abs() < 0.001);
        let (l, r) = Engine::xf_gains(-1.0, 0.0);
        assert!((l - 1.0).abs() < 1e-6 && r.abs() < 1e-6);
        // Classic EQ fully left: two stages of the table gain = CLASSIC_EQ_MIN_DB
        let db = 40.0 * crate::orig_dsp::classic_eq_gain(0.0).log10();
        assert!((db - CLASSIC_EQ_MIN_DB).abs() < 0.2, "{db}");
    }

    #[test]
    fn a_manual_master_on_a_stopped_deck_is_ignored_in_auto() {
        // 1.F3: Traktor shows no change when MASTER is pressed on a stopped deck in AUTO
        let mut e = Engine::new(44100.0);
        e.decks[0].load(tone(60.0, 0.1), Some(0));
        e.decks[1].load(tone(60.0, 0.1), Some(1));
        assert!(e.auto_master);
        e.set_master_deck(1);
        assert_eq!(e.master_deck, None, "a stopped deck does not become master");
        // a playing deck does
        e.decks[1].playing = true;
        e.set_master_deck(1);
        assert_eq!(e.master_deck, Some(1));
        // AUTO off: any loaded deck, playing or not
        e.auto_master = false;
        e.set_master_deck(0);
        assert_eq!(e.master_deck, Some(0));
        // an empty deck never
        e.set_master_deck(3);
        assert_eq!(e.master_deck, Some(0));
    }
}

/// The tempo of a clock that moves `beat_inc` beats per frame at `sr`, in BPM.
fn master_bpm_fallback(beat_inc: f64, sr: f64) -> f64 {
    beat_inc * 60.0 * sr
}

/// HV-168 investigation: where a CUE stab on a synced deck really starts.
#[cfg(test)]
mod cue_stab_tests {
    use super::*;
    use crate::library::DEMOS;
    use std::fmt::Write as _;

    fn track(i: usize) -> Arc<Track> {
        static C: std::sync::OnceLock<Vec<Arc<Track>>> = std::sync::OnceLock::new();
        C.get_or_init(|| DEMOS.iter().map(|d| Arc::new(crate::track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))).collect())[i].clone()
    }

    /// A cue deck (1) with its cue on a beat, and a master: deck 0 playing (`clock` false) or the Master Clock.
    fn rig(clock: bool, sync: bool, beat_sync: bool, quant: bool) -> Engine {
        let mut e = Engine::new(44100.0);
        e.beat_sync = beat_sync;
        e.quant = quant;
        e.snap = true;
        e.auto_master = false;
        e.decks[0].load(track(1), Some(0));
        e.decks[1].load(track(0), Some(1));
        let cue = e.decks[1].grid.pos_of_beat(8.0);
        e.decks[1].cue = cue;
        e.decks[1].pos = cue;
        e.decks[1].sync = sync;
        if clock {
            e.clock_as_master();
            e.clock_bpm = 120.0;
        } else {
            e.decks[0].playing = true;
            e.master_deck = Some(0);
        }
        e
    }

    /// A long demo song (100 bars) at `bpm`, so that no deck reaches its end during a 64 bar test.
    fn long_track(bpm: f64) -> Arc<Track> {
        let d = &DEMOS[0];
        Arc::new(crate::track::demo_track(d.title, bpm, 100, d.root, d.style))
    }

    /// HV-156 (5), HV-147 per loop: a Loop Deck loop recorded from a deck stays on that deck's beat for 64 bars (while that deck has a tempo
    /// of its own and changes it), and a loop with no source deck stays on the Master Clock's.
    #[test]
    fn a_covered_deck_that_is_started_makes_no_sound_and_stays_stopped() {
        let mut e = Engine::new(44100.0);
        e.decks[2].load(long_track(120.0), Some(2));
        e.decks[2].covered = true;
        e.decks[2].playing = true; // any route
        let mut buf = vec![0.0f32; 2 * 1024];
        e.render(&mut buf, 2);
        assert!(buf.iter().all(|&x| x == 0.0), "a covered deck is silent from the very first block");
        assert!(!e.decks[2].playing && e.decks[2].start_refused && e.decks[2].track.is_some());
        e.decks[2].covered = false;
        e.decks[2].playing = true;
        e.render(&mut buf, 2);
        assert!(e.decks[2].playing && buf.iter().any(|&x| x != 0.0), "uncovered it plays as before");
    }

    #[test]
    fn every_start_route_on_a_covered_deck_leaves_the_flag_false_in_the_copy_too() {
        let mut e = Engine::new(44100.0);
        e.decks[2].load(long_track(120.0), Some(2));
        e.decks[2].covered = true;
        let d = &mut e.decks[2];
        d.toggle_play();
        assert!(!d.playing, "play button / key / X1");
        d.cue_down();
        assert!(!d.playing && d.hold.is_none(), "cue press (a stab)");
        d.cup_down();
        d.cup_up();
        assert!(!d.playing, "cue-play");
        d.hotcue_down(0);
        assert!(!d.playing && d.hold.is_none(), "hotcue press");
        assert!(d.start_refused, "the screen is told why");
        d.covered = false;
        d.toggle_play();
        assert!(d.playing, "uncovered it starts as before");
    }

    #[test]
    fn a_loop_deck_loop_stays_on_its_source_decks_beat_for_64_bars_and_on_the_masters_when_it_has_no_source() {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.beat_sync = true;
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.master_deck = Some(0);
        e.decks[1].playing = true;
        e.decks[1].tempo = 0.02; // a tempo of its own, not the master's
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        for l in ld.lanes.iter_mut() {
            l.rec.size = 4;
            l.rec.quantise = false;
            l.rec.follow_tempo = false;
            l.rec.decay = 0.0;
            l.rec.dry_wet = 0.5;
        }
        ld.lanes[0].src_deck = Some(1); // loop 1 records deck B's own sound
        e.loopdecks[2] = Some(Box::new(ld));
        // (one block first so that the decks have their beats)
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        e.lane_record(2, 1, 120.0, 44100.0);
        {
            let ld = e.loopdecks[2].as_ref().unwrap();
            assert_eq!(ld.lanes[0].rec.lock_deck, 1, "loop 1 locks to deck B");
            assert_eq!(ld.lanes[1].rec.lock_deck, -1, "loop 2 has no source deck: the Master Clock");
        }
        let (mut worst_src, mut worst_master) = (0.0f64, 0.0f64);
        let bars64 = 64.0 * 4.0; // beats
        let start = e.decks[1].beats();
        let mut changed = false;
        let mut blocks = 0;
        while e.decks[1].beats() - start < bars64 {
            // half-way the source deck's tempo changes: the loop goes with it
            if !changed && e.decks[1].beats() - start > bars64 / 2.0 {
                e.decks[1].tempo = -0.03;
                changed = true;
            }
            e.render(&mut buf, 2);
            blocks += 1;
            assert!(blocks < 6000, "the source deck never got through 64 bars");
            let ld = e.loopdecks[2].as_ref().unwrap();
            assert!(e.decks[1].playing && e.decks[0].playing, "no deck reached its end");
            // the loop's own beat counter against the deck's beat grid (a block's worth of beats at most apart)
            worst_src = worst_src.max((ld.lanes[0].rec.beat_now() - e.decks[1].beats()).abs());
            worst_master = worst_master.max((ld.lanes[1].rec.beat_now() - e.fx_clock).abs());
        }
        assert!(changed, "the tempo change happened");
        assert!(worst_src < 0.05, "the locked loop moved {worst_src} beats away from its source deck's beat over 64 bars");
        assert!(worst_master < 0.05, "the free loop moved {worst_master} beats away from the Master Clock over 64 bars");
        // and the two are different timelines: the decks' tempi differ, so after 64 bars they are beats apart
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!((ld.lanes[0].rec.beat_now() - ld.lanes[1].rec.beat_now()).abs() > 2.0, "the locked and the free loop are on different beats");
        assert!(!ld.lanes[0].rec.lock_lost, "the lock held for the whole run");
    }

    /// A loop whose source deck stops goes over to the Master Clock with no jump of its beat counter.
    #[test]
    fn a_loop_whose_source_deck_stops_goes_over_to_the_master_clock_without_a_jump() {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.master_deck = Some(0);
        e.decks[1].playing = true;
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        ld.lanes[0].rec.size = 4;
        ld.lanes[0].rec.quantise = false;
        ld.lanes[0].rec.follow_tempo = false;
        ld.lanes[0].src_deck = Some(1);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        let before = e.loopdecks[2].as_ref().unwrap().lanes[0].rec.beat_now();
        e.decks[1].playing = false;
        e.render(&mut buf, 2);
        let ld = e.loopdecks[2].as_ref().unwrap();
        let after = ld.lanes[0].rec.beat_now();
        assert!(ld.lanes[0].rec.lock_lost && ld.lanes[0].rec.lock_deck == -1, "the loop says it lost its source");
        // one block of 2048 frames at 128 BPM is 0.1 beat: a jump would be a lot more
        assert!((after - before).abs() < 0.3, "the loop's beat counter jumped {before} -> {after}");
        // and it follows the Master Clock from then on
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!((ld.lanes[0].rec.beat_now() - e.fx_clock).abs() < 0.3, "{} vs {}", ld.lanes[0].rec.beat_now(), e.fx_clock);
    }

    /// A Loop Deck on deck 2 with loop 1 recording deck 1 (128 BPM, playing), deck 0 the tempo master at 120 BPM; the first pass is recorded
    /// and the loop plays. Returns the engine and the render buffer.
    fn lane_rig(master: usize) -> (Engine, Vec<f32>) {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.decks[1].playing = true;
        e.master_deck = Some(master);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        ld.lanes[0].rec.size = 4;
        ld.lanes[0].rec.quantise = false;
        ld.lanes[0].rec.follow_tempo = false;
        ld.lanes[0].rec.decay = 0.0;
        ld.lanes[0].rec.dry_wet = 0.5;
        ld.lanes[0].src_deck = Some(1);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        (e, buf)
    }

    /// The loop's rate (beats per frame) over each block, from its beat counter, and whether it was the block where the loop's counter
    /// was moved over to the Master Clock's (the loop's content does not move: the counter is only relabelled, so that block's delta says
    /// nothing about the rate).
    fn lane_rates(e: &mut Engine, buf: &mut Vec<f32>, blocks: usize) -> Vec<(f64, bool)> {
        let mut prev = e.loopdecks[2].as_ref().unwrap().lanes[0].rec.beat_now();
        let mut was_ramp = e.loopdecks[2].as_ref().unwrap().lanes[0].ctx.ramp;
        let mut out = Vec::new();
        for _ in 0..blocks {
            e.render(buf, 2);
            let l = &e.loopdecks[2].as_ref().unwrap().lanes[0];
            let now = l.rec.beat_now();
            out.push(((now - prev) / 2048.0, was_ramp && !l.ctx.ramp));
            prev = now;
            was_ramp = l.ctx.ramp;
        }
        out
    }

    /// HV-156 (c1), V1+ REQ: a loop that lost its source deck reaches the Master Clock's tempo by the SMOOTH path: its rate never steps (it
    /// changes by at most the rate of a full 6 % Glide), it ends at the Master Clock's tempo, and the beat counter does not jump.
    #[test]
    fn a_loop_that_lost_its_source_ramps_to_the_master_clocks_tempo_and_never_steps() {
        let (mut e, mut buf) = lane_rig(0); // deck 0 (120 BPM) is the tempo master, deck 1 (128 BPM) the loop's source
        let before: Vec<f64> = lane_rates(&mut e, &mut buf, 4).iter().map(|r| r.0).collect();
        let src_inc = 128.0 / 60.0 / 44100.0;
        assert!((before[3] / src_inc - 1.0).abs() < 0.01, "locked: the loop runs at the source deck's tempo ({} vs {src_inc})", before[3]);
        e.decks[1].playing = false; // the source stops
        let rates = lane_rates(&mut e, &mut buf, 80);
        let master_inc = 120.0 / 60.0 / 44100.0;
        let cap = (GLIDE_MAX / PHASE_LOCK_SECS) * (2048.0 / 44100.0) * 1.02; // relative change per block at the full Glide rate
        let mut last = before[3];
        for (k, &(r, relabel)) in rates.iter().enumerate() {
            if relabel {
                continue; // (the counter is moved over to the Master Clock's here; the loop does not move)
            }
            assert!(((r - last) / last).abs() <= cap + 1e-6, "block {k}: the loop's rate stepped {last} -> {r}");
            last = r;
        }
        assert!(rates.iter().any(|&(r, _)| (r / src_inc - 1.0).abs() > 0.005 && (r / master_inc - 1.0).abs() > 0.005), "it was in between: a ramp, not a step");
        assert!((last / master_inc - 1.0).abs() < 0.002, "it ends at the Master Clock's tempo ({last} vs {master_inc})");
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].rec.lock_lost && !ld.lanes[0].ctx.ramp, "it says it lost the source, and the ramp is over");
        // the hand-over's own measures (what the soak's state line reports): one hand-over, the largest tempo change between blocks within the
        // HV-185 ramp's 12 %/s, the beat counter did not jump
        let c = &ld.lanes[0].ctx;
        assert_eq!(c.ho_count, 1, "one hand-over");
        assert!(c.ho_rate > 1.0 && c.ho_rate <= (GLIDE_MAX / PHASE_LOCK_SECS * 100.0) as f32 * 1.03, "the largest tempo change {} %/s", c.ho_rate);
        assert!(c.ho_jump < 0.3, "the largest beat jump {}", c.ho_jump);
        // on the Master Clock's own counter again
        assert!((ld.lanes[0].rec.beat_now() - e.fx_clock).abs() < 0.3, "{} vs {}", ld.lanes[0].rec.beat_now(), e.fx_clock);
    }

    /// HV-156 (c2), V1+ REQ: the source deck WAS the tempo master and stops: the Master Clock holds its last tempo (as Traktor does), and the
    /// loop keeps playing at that tempo, with no change to hear.
    #[test]
    fn a_loop_whose_source_was_the_tempo_master_keeps_its_tempo_when_the_source_stops() {
        let (mut e, mut buf) = lane_rig(1); // deck 1 (128 BPM) is the tempo master AND the loop's source
        let master_before = e.master_bpm();
        assert!((master_before - 128.0).abs() < 1.0, "{master_before}");
        let before: Vec<f64> = lane_rates(&mut e, &mut buf, 4).iter().map(|r| r.0).collect();
        e.decks[1].playing = false;
        let rates: Vec<f64> = lane_rates(&mut e, &mut buf, 60).iter().map(|r| r.0).collect();
        assert!((e.master_bpm() - master_before).abs() < 1e-9, "the Master Clock holds the last tempo: {} -> {}", master_before, e.master_bpm());
        let inc = 128.0 / 60.0 / 44100.0;
        for (k, r) in rates.iter().enumerate() {
            assert!((r / before[3] - 1.0).abs() < 0.003, "block {k}: the loop's rate changed {} -> {r} (the source's tempo is {inc})", before[3]);
        }
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].rec.lock_lost, "it still says it lost the source");
        // HV-156 (23 Nov, DEV5): the hand-over is COUNTED although its ramp has no length (the source ran at the Master Clock's tempo): once, and
        // not again while the loop stays on the Master Clock
        assert_eq!(ld.lanes[0].ctx.ho_count, 1, "one hand-over, counted on the lock loss");
        assert!(ld.lanes[0].ctx.ho_jump < 0.3, "no jump: {}", ld.lanes[0].ctx.ho_jump);
    }

    /// HV-156 (1), V1+ REQ: two Loop Decks of EIGHT loops each (16 loops), all playing: what a callback costs against its period, and that
    /// nothing is late (ignored; --ignored --nocapture; the numbers go to the report).
    #[test]
    #[ignore]
    fn two_loop_decks_of_eight_loops_cost_a_callback_little() {
        use crate::loopdeck::{LoopDeck, LANES};
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let sr = 44100.0f32;
        let time = |decks: usize, full: bool| {
            let mut e = Engine::new(sr);
            e.auto_master = false;
            for i in 0..decks {
                e.decks[i].loopdeck = true;
                e.decks[i].sync = true;
                let mut ld = LoopDeck::new(sr);
                if full {
                    for l in ld.lanes.iter_mut() {
                        l.rec.dry_wet = 0.5;
                        l.rec.follow_tempo = false;
                        let n = 88200usize;
                        let bufs = [vec![[0.2f32; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]];
                        let _ = l.rec.install(bufs, n, 4.0);
                    }
                }
                e.loopdecks[i] = Some(Box::new(ld));
            }
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..50 {
                e.render(&mut buf, 2);
            }
            let (mut worst, mut sum, n) = (0.0f64, 0.0f64, 600);
            for _ in 0..n {
                let t = std::time::Instant::now();
                e.render(&mut buf, 2);
                let s = t.elapsed().as_secs_f64();
                worst = worst.max(s);
                sum += s;
            }
            (sum / n as f64, worst)
        };
        let period = 512.0 / sr as f64;
        let (m0, w0) = time(2, false);
        let (m1, w1) = time(1, true);
        let (m2, w2) = time(2, true);
        eprintln!("callback period {:.2} ms; {} loops per Loop Deck", period * 1e3, LANES);
        eprintln!("two idle Loop Decks (16 empty loops): mean {:.3} ms, worst {:.3} ms", m0 * 1e3, w0 * 1e3);
        eprintln!("one Loop Deck, 8 loops playing: mean {:.3} ms ({:.1} % of the period), worst {:.3} ms", m1 * 1e3, m1 / period * 100.0, w1 * 1e3);
        eprintln!("two Loop Decks, 16 loops playing: mean {:.3} ms ({:.1} % of the period), worst {:.3} ms ({:.1} %)", m2 * 1e3, m2 / period * 100.0, w2 * 1e3, w2 / period * 100.0);
        assert!(w2 < period, "a callback with 16 loops playing was late: {w2} s against {period} s");
    }

    /// The RMS of what a loop of the Loop Deck on deck C holds (its recorded buffer).
    fn lane_rms(e: &Engine, k: usize) -> f64 {
        let rec = &e.loopdecks[2].as_ref().unwrap().lanes[k].rec;
        let mut v = vec![[0.0f32; 2]; rec.len];
        rec.copy_loop(&mut v);
        let s: f64 = v.iter().map(|x| (x[0] as f64).powi(2) + (x[1] as f64).powi(2)).sum();
        (s.max(0.0) / (2.0 * v.len().max(1) as f64)).sqrt()
    }

    /// HV-156 (3), V1+ REQ: what a loop records is its own choice. A chosen deck's own sound is taken BEFORE that deck's fader (the loop hears
    /// it with the fader down); the main mix is what the other decks' faders let through, and never the Loop Deck's own sound.
    #[test]
    fn a_loop_records_a_chosen_decks_own_sound_or_the_main_mix_as_chosen() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::loopdeck::LoopDeck;
        let run = |fader: f32| {
            let mut e = Engine::new(44100.0);
            e.auto_master = false;
            e.decks[0].load(long_track(120.0), Some(0));
            e.decks[1].load(long_track(120.0), Some(1));
            e.decks[0].playing = true;
            e.decks[1].playing = true;
            e.master_deck = Some(0);
            e.decks[0].volume = fader;
            e.decks[1].volume = fader;
            e.decks[2].loopdeck = true;
            e.decks[2].sync = true;
            let mut ld = LoopDeck::new(44100.0);
            for l in ld.lanes.iter_mut() {
                l.rec.size = 4;
                l.rec.quantise = false;
                l.rec.follow_tempo = false;
                l.rec.decay = 0.0;
                l.rec.dry_wet = 0.5;
            }
            ld.lanes[0].src_deck = Some(0); // deck A's own sound
            ld.lanes[1].src_deck = Some(1); // deck B's own sound
            // lane 2: the main mix (the default); lane 3: this deck itself is not a source (silence)
            ld.lanes[3].src_deck = Some(2);
            e.loopdecks[2] = Some(Box::new(ld));
            let mut buf = vec![0.0f32; 2 * 2048];
            e.render(&mut buf, 2);
            for k in 0..4 {
                e.lane_record(2, k, 120.0, 44100.0);
            }
            for _ in 0..70 {
                e.render(&mut buf, 2);
            }
            (0..4).map(|k| lane_rms(&e, k)).collect::<Vec<f64>>()
        };
        let down = run(0.0);
        assert!(down[0] > 0.01 && down[1] > 0.01, "a chosen deck is heard with its fader down: {down:?}");
        assert!(down[2] < 1e-4, "the main mix is what the faders let through: silence with both down: {down:?}");
        assert!(down[3] < 1e-4, "a loop never records its own deck: {down:?}");
        let up = run(1.0);
        assert!(up[2] > 0.01, "with the faders up the main mix carries the decks: {up:?}");
        assert!((up[0] - down[0]).abs() < 0.01 * down[0].max(1e-6) + 1e-4, "a chosen deck's loop does not depend on its fader: {} vs {}", up[0], down[0]);
    }

    /// HV-156 (2), V1+ REQ: in External mixing the Loop Deck has its OWN output pair, like any deck (the pair of its slot), and nothing of it
    /// reaches the other pairs; this is what takes the fifth sound onto a hardware mixer channel (HV-155).
    #[test]
    fn in_external_mixing_a_loop_deck_plays_to_its_own_output_pair_only() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.mixing = MixingMode::External;
        e.outputs = crate::outputs::OutputMap::for_device("", 8);
        e.outputs.decks = [crate::outputs::pair(0), crate::outputs::pair(2), crate::outputs::pair(4), crate::outputs::pair(6)];
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        let n = 88200usize;
        let l = &mut ld.lanes[0].rec;
        l.dry_wet = 0.5;
        l.follow_tempo = false;
        let bufs = [vec![[0.25f32; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]];
        let _ = l.install(bufs, n, 4.0);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 8 * 512];
        let mut pk = [0.0f32; 8];
        for blk in 0..60 {
            e.render(&mut buf, 8);
            if blk > 20 {
                for fr in buf.chunks(8) {
                    for c in 0..8 {
                        pk[c] = pk[c].max(fr[c].abs());
                    }
                }
            }
        }
        assert!(pk[4] > 0.01 && pk[5] > 0.01, "the Loop Deck's own pair (deck C: outputs 5 and 6) carries it: {pk:?}");
        for c in [0, 1, 2, 3, 6, 7] {
            assert!(pk[c] < 1e-4, "output {} must stay silent: {pk:?}", c + 1);
        }
    }

    /// HV-156 (iv): an engine with a Loop Deck on deck C (2), External mixing, and an External Input ring that the test feeds.
    fn ext_rig() -> (Engine, rtrb::Producer<f32>, rtrb::Producer<f32>) {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.mixing = MixingMode::External;
        // two rings with the same contents: the engine's, and the reference the test reads with the old per-frame rule
        let (tx, rx) = rtrb::RingBuffer::<f32>::new(44100 * 4);
        let (txr, rxr) = rtrb::RingBuffer::<f32>::new(44100 * 4);
        e.ext_ring = Some(rx);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        for l in ld.lanes.iter_mut() {
            l.rec.size = 4;
            l.rec.quantise = false;
            l.rec.follow_tempo = false;
            l.rec.decay = 0.0;
            l.rec.dry_wet = 0.5;
        }
        ld.lanes[0].rec.source = looprec::Source::Ext;
        e.loopdecks[2] = Some(Box::new(ld));
        EXT_REF.with(|r| *r.borrow_mut() = Some(rxr));
        (e, tx, txr)
    }

    thread_local! {
        static EXT_REF: std::cell::RefCell<Option<rtrb::Consumer<f32>>> = const { std::cell::RefCell::new(None) };
    }

    /// The old rule, one pair per frame: the left sample (0.0 when missing), then the right (the left when missing).
    fn old_pairs(frames: usize) -> Vec<[f32; 2]> {
        EXT_REF.with(|r| {
            let mut b = r.borrow_mut();
            let q = b.as_mut().unwrap();
            (0..frames)
                .map(|_| {
                    let l = q.pop().unwrap_or(0.0);
                    [l, q.pop().unwrap_or(l)]
                })
                .collect()
        })
    }

    /// HV-156 (iv), V1+ REQ's test: the block's copy of the External Input is, sample for sample, what the Loop Recorder's per-frame pops gave
    /// (the same samples, order and zeros, a missing right sample included), the capacity of the scratch never changes (nothing allocates on the
    /// audio thread), the global Loop Recorder and a Loop Deck loop both record it, and no sample is lost or doubled in the loops.
    #[test]
    fn the_ext_input_copy_is_the_old_per_frame_reading_and_both_recorders_take_it_sample_for_sample() {
        let (mut e, mut tx, mut txr) = ext_rig();
        e.looprec.source = looprec::Source::Ext;
        let cap0 = e.ext_blk.capacity();
        assert!(cap0 >= MAX_BLOCK);
        let mut buf = vec![0.0f32; 2 * 2048];
        let step = 1e-3f32;
        let mut k = 0u64;
        let mut blocks = 0;
        let ready = |e: &Engine| e.looprec.state == looprec::State::Ready && e.loopdecks[2].as_ref().unwrap().lanes[0].rec.state == looprec::State::Ready;
        while blocks < 16 || !ready(&e) {
            // the first blocks are irregular (nothing records yet: underruns, and some with an odd number of samples, a missing right
            // sample); then both recorders (the global Loop Recorder and loop 1 of the Loop Deck) are armed and the ramp comes whole
            if blocks == 14 {
                e.loop_record(120.0, 44100.0);
                e.lane_record(2, 0, 120.0, 44100.0);
            }
            let n = match blocks {
                3 | 9 => 2048 * 2 - 300,
                5 | 11 => 2048 * 2 - 301,
                _ => 2048 * 2,
            };
            for i in 0..n {
                let v = (k + (i / 2) as u64) as f32 * step;
                let _ = tx.push(v);
                let _ = txr.push(v);
            }
            k += 2048;
            e.render(&mut buf, 2);
            let want = old_pairs(2048);
            assert_eq!(e.ext_blk.len(), 2048);
            assert_eq!(e.ext_blk, want, "block {blocks}: the copy is the per-frame reading");
            assert_eq!(e.ext_blk.capacity(), cap0, "the scratch did not grow: nothing allocated");
            blocks += 1;
            assert!(blocks < 400, "the loops never got ready");
        }
        // both loops hold a stretch of the ramp: every step between neighbouring samples is the ramp's (none lost, none doubled)
        let check = |name: &str, rec: &looprec::LoopRec| {
            let mut out = vec![[0.0f32; 2]; rec.len];
            rec.copy_loop(&mut out);
            assert!(out.len() > 4000, "{name}: a loop of {} frames", out.len());
            let mut ok = 0;
            for w in out.windows(2) {
                if (w[1][0] - w[0][0] - step).abs() < 2e-4 {
                    ok += 1;
                }
            }
            assert!(ok * 100 >= (out.len() - 1) * 98, "{name}: {ok} of {} steps are the ramp's", out.len() - 1);
        };
        check("the Loop Recorder", &e.looprec);
        check("the Loop Deck loop", &e.loopdecks[2].as_ref().unwrap().lanes[0].rec);
        // the Ext loop's input peak (what the soak's state line shows): the ramp rises well above 1.0, a loop that does not record Ext has none
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].ctx.in_peak > 1.0, "input peak {}", ld.lanes[0].ctx.in_peak);
        assert_eq!(ld.lanes[1].ctx.in_peak, 0.0);
    }

    /// HV-156 (iv): with Internal mixing nothing takes the External Input: the ring is thrown away, the scratch stays empty, a loop set to Ext
    /// hears silence.
    #[test]
    fn in_internal_mixing_an_ext_loop_hears_silence_and_the_input_is_thrown_away() {
        let (mut e, mut tx, _txr) = ext_rig();
        e.mixing = MixingMode::Internal;
        let mut buf = vec![0.0f32; 2 * 2048];
        for _ in 0..20 {
            for i in 0..2048 * 2 {
                let _ = tx.push(0.5 + i as f32 * 1e-6);
            }
            e.render(&mut buf, 2);
            assert!(e.ext_blk.is_empty(), "nobody takes the input");
            assert_eq!(e.ext_ring.as_ref().unwrap().slots(), 0, "the ring is emptied each block");
        }
        assert_eq!(e.loopdecks[2].as_ref().unwrap().lanes[0].ctx.in_peak, 0.0, "nothing was given to the loop");
    }

    /// The press lands `off_ms` after the master's beat (negative: before it).
    fn place_master(e: &mut Engine, clock: bool, off_ms: f64) {
        let beats = off_ms / 1000.0 * 120.0 / 60.0;
        if clock {
            e.fx_clock = 100.0 + beats;
        } else {
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0 + beats);
        }
    }

    /// (first sample's position against the cue in ms, playing, loudest sample of the first block)
    fn stab(clock: bool, sync: bool, beat_sync: bool, quant: bool, off_ms: f64, hot: bool) -> (f64, bool, f32) {
        let mut e = rig(clock, sync, beat_sync, quant);
        if hot {
            let c = e.decks[1].cue;
            let mut cp = crate::grid::CuePoint::new(crate::grid::CueType::Cue, c, 0.0);
            cp.hotcue = Some(0);
            e.decks[1].cues.push(cp);
        }
        place_master(&mut e, clock, off_ms);
        if hot { e.decks[1].hotcue_down(0) } else { e.decks[1].cue_down() }
        e.control_block();
        let cue = e.decks[1].cue;
        let first = (e.decks[1].pos - cue) / e.decks[1].sr() * 1000.0;
        let playing = e.decks[1].playing;
        let mut e = rig(clock, sync, beat_sync, quant);
        place_master(&mut e, clock, off_ms);
        e.decks[1].cue_down();
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        (first, playing, peak)
    }

    #[test]
    fn cue_stab_start_position_sweep() {
        let mut out = String::new();
        let offs = [0.0, 20.0, -20.0, 60.0, -60.0, 120.0, -120.0, 250.0, -250.0];
        for (label, clock, sync, bsync, quant) in [
            ("BeatSync, master = other deck, quant on", false, true, true, true),
            ("BeatSync, master = Master Clock, quant on", true, true, true, true),
            ("BeatSync, master = other deck, quant off", false, true, true, false),
            ("TempoSync, master = other deck", false, true, false, true),
            ("Sync off", false, false, true, true),
        ] {
            writeln!(out, "## {label}").unwrap();
            for off in offs {
                let (first, playing, peak) = stab(clock, sync, bsync, quant, off, false);
                writeln!(out, "press {off:+6.0} ms from master beat: starts {first:+8.2} ms from cue, playing={playing}, first-block peak {peak:.3}").unwrap();
            }
        }
        writeln!(out, "## hot-cue stab (BeatSync, other deck master)").unwrap();
        for off in offs {
            let (first, playing, peak) = stab(false, true, true, true, off, true);
            writeln!(out, "press {off:+6.0} ms: starts {first:+8.2} ms from cue, playing={playing}, peak {peak:.3}").unwrap();
        }
        // press and release before any block runs: no sound at all
        let mut e = rig(false, true, true, true);
        e.decks[1].cue_down();
        e.decks[1].cue_up();
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        writeln!(out, "## press+release in one drain: peak {peak:.4}, playing {}, pos == cue: {}", e.decks[1].playing, e.decks[1].pos == e.decks[1].cue).unwrap();
        // a second press while the first is still held (a late release): the cue moves to wherever the preview is
        let mut e = rig(false, true, true, true);
        let cue0 = e.decks[1].cue;
        e.decks[1].cue_down();
        for _ in 0..4 {
            e.render(&mut buf, 2);
        }
        e.decks[1].cue_down();
        writeln!(out, "## second press while held: cue moved {:+.1} ms, playing {}", (e.decks[1].cue - cue0) / e.decks[1].sr() * 1000.0, e.decks[1].playing).unwrap();
        // QUANT: a pending hotcue/CUP jump on a playing deck, then CUE
        let mut e = rig(false, false, true, true);
        e.decks[1].playing = true;
        e.decks[1].pos = e.decks[1].grid.pos_of_beat(20.4);
        e.decks[1].cup_down();
        let waiting = e.decks[1].qjump.is_some();
        e.decks[1].cue_down();
        writeln!(out, "## QUANT pending CUP jump: waiting={waiting}; after CUE: qjump={}, playing={}", e.decks[1].qjump.is_some(), e.decks[1].playing).unwrap();
        let _ = std::fs::write(r"C:\HvCapture\cue-sweep.txt", &out);
        println!("{out}");
    }

    // ---- HV-168: the two stab modes -------------------------------------------------------------------------

    fn blocks(e: &mut Engine, n: usize) {
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..n {
            e.render(&mut buf, 2);
        }
    }

    /// The master's beat minus the stab deck's beat, in beats (-0.5..0.5).
    fn gap(e: &Engine) -> f64 {
        wrap_half(e.master_phase() - e.decks[1].phase())
    }

    fn gap_beats(e: &Engine) -> f64 {
        gap(e)
    }

    /// The speed ratio that matches deck 1's tempo to the master's.
    fn need(e: &Engine) -> f64 {
        e.master_bpm() / e.decks[1].track_bpm().unwrap()
    }

    /// 120 BPM master: a beat is 500 ms; the offsets below are in beats.
    const OFFSETS: [f64; 11] = [-0.5, -0.4, -0.3, -0.2, -0.1, 0.0, 0.1, 0.2, 0.3, 0.4, 0.5];

    fn stab_rig(glide: bool, off_beats: f64) -> Engine {
        let mut e = rig(false, true, true, true);
        e.cue_stab_glide = glide;
        // one block so that SYNC counts as pressed long ago (sync_prev) and the master is the master
        e.control_block();
        place_master(&mut e, false, off_beats * 500.0);
        e
    }

    #[test]
    fn the_default_is_performative() {
        assert!(!Engine::new(44100.0).cue_stab_glide);
        assert!(!crate::app::Prefs::default().cue_stab_glide);
    }

    #[test]
    fn performative_a_stab_plays_from_the_cue_whatever_the_offset_and_play_snaps_onto_the_grid() {
        for off in OFFSETS {
            let mut e = stab_rig(false, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!(e.decks[1].playing && (e.decks[1].pos - cue).abs() < 1e-9, "offset {off}: starts {} from the cue", e.decks[1].pos - cue);
            // held: nothing is corrected, the offset stays
            let g0 = gap(&e);
            blocks(&mut e, 12);
            assert!(wrap_half(gap(&e) - g0).abs() < 0.003, "offset {off}: held, the gap moved {} -> {}", g0, gap(&e));
            // PLAY pressed during the stab: onto the grid, once, and it stays there
            e.decks[1].toggle_play();
            e.control_block();
            assert!(gap(&e).abs() < 1e-4, "offset {off}: after PLAY the gap is {}", gap(&e));
            blocks(&mut e, 60);
            assert!(gap(&e).abs() < 0.003, "offset {off}: stays {}", gap(&e));
            assert!(!e.decks[1].stab_unaligned);
        }
        // released without PLAY: back at the cue, stopped, no leftover
        let mut e = stab_rig(false, -0.3);
        let cue = e.decks[1].cue;
        e.decks[1].cue_down();
        e.control_block();
        blocks(&mut e, 6);
        e.decks[1].cue_up();
        e.control_block();
        assert!(!e.decks[1].playing && e.decks[1].pos == cue && !e.decks[1].stab_unaligned);
    }

    /// HV-144(b), ruling (c): SYNC armed on a playing deck whose song was analysing; its tempo lands. A playing deck at `speed`
    /// (fader), `off` beats behind/ahead of the master; returns the engine just before the landing.
    fn landing_rig(sync: bool, tempo: f32, off_beats: f64) -> Engine {
        let mut e = rig(false, sync, true, true);
        e.decks[1].analysing = true;
        e.decks[1].tempo = tempo;
        e.decks[1].playing = true;
        e.control_block();
        place_master(&mut e, false, off_beats * 500.0);
        // an analysing deck does not follow: nothing moved it
        assert!(e.decks[1].trim == 0.0 && !e.decks[1].landing);
        e
    }

    #[test]
    fn sync_landing_joins_by_a_glide_with_no_jump_and_never_more_than_6_percent() {
        for (tempo, off) in [(0.0f32, 0.3f64), (0.5, -0.4), (-0.5, 0.45), (0.5, 0.1), (0.25, -0.2)] {
            let mut e = landing_rig(true, tempo, off);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let s0 = e.decks[1].speed();
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut worst, mut worst_step, mut first) = (0.0f64, 0.0f64, None);
            for _ in 0..3000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first.get_or_insert(step);
                worst = worst.max((step / n - 1.0).abs());
                worst_step = worst_step.max((step - s0).abs());
            }
            // (1) no phase jump: every block advanced like a rate, the first one at the speed before the landing (+/- 6 %)
            let f = first.unwrap();
            assert!((f / s0 - 1.0).abs() <= GLIDE_MAX + (n / s0 - 1.0).abs() + 0.002, "tempo {tempo} off {off}: the first block ran at {f} (was {s0}, match {n})");
            // (2) the rate is never further off the tempo match than what is left of the tempo ramp plus the 6 % phase pull
            let gap0 = (s0 / n - 1.0).abs();
            assert!(worst <= gap0 + GLIDE_MAX + 0.002, "tempo {tempo} off {off}: the rate moved {worst} from the match (gap {gap0})");
            // (3) converged within the Glide figures: in phase to the millisecond, at the tempo match, flags cleared
            assert!(gap(&e).abs() * 500.0 < 5.0, "tempo {tempo} off {off}: in phase to {} ms", gap(&e) * 500.0);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-3, "tempo {tempo} off {off}: speed {} vs match {n}", e.decks[1].speed());
            assert!(!e.decks[1].landing && !e.decks[1].stab_unaligned && !e.decks[1].glide_on);
        }
    }

    /// HV-185, V1+ REQ's ruling (b): a gap over 6 % never steps the tempo: it ramps, at the rate of a full 6 % Glide.
    #[test]
    fn sync_landing_ramps_a_10_and_a_15_percent_gap_without_ever_stepping() {
        for (want, name) in [(0.10f64, "+10 %"), (0.15, "+15 %"), (-0.10, "-10 %"), (-0.15, "-15 %")] {
            // the tempo range of 50 % so that the fader itself can stand 10 or 15 % off the tempo match (the two songs have
            // their own tempi, so the match is not 1.0: the fader is set from it); the phase is on the beat, so only the tempo
            // is in question
            let mut e = rig(false, true, true, true);
            e.decks[1].range = 50.0;
            e.decks[1].analysing = true;
            let n0 = need(&e);
            e.decks[1].tempo = (((n0 * (1.0 + want)) - 1.0) * 100.0 / 50.0) as f32;
            e.decks[1].playing = true;
            e.control_block();
            let g = e.decks[1].grid.clone();
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0);
            e.decks[1].pos = g.pos_of_beat(100.0);
            let s0 = e.decks[1].speed();
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let gap = s0 / n - 1.0;
            assert!((gap - want).abs() < 0.002, "{name}: the rig stands {gap} off");
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let step_cap = GLIDE_MAX / PHASE_LOCK_SECS * (512.0 / 44100.0) * 1.001;
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut prev_c, mut first_rate, mut blocks_to_zero) = (None::<f64>, None, None);
            for k in 0..4000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let rate = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first_rate.get_or_insert(rate);
                let c = e.decks[1].land_c;
                if let Some(p) = prev_c {
                    // what is left to ramp only ever shrinks, by at most the Glide's rate per block (never a step)
                    assert!(c.abs() <= p.abs() + 1e-12 && (p.abs() - c.abs()) <= step_cap, "{name}: block {k}: ramp {p} -> {c}");
                } else {
                    assert!((c - gap).abs() <= step_cap + 1e-9, "{name}: the first block's ramp is {c}, the gap {gap}");
                }
                if c.abs() < 1e-9 && blocks_to_zero.is_none() {
                    blocks_to_zero = Some(k);
                }
                prev_c = Some(c);
            }
            // the first block runs at the speed from before the landing (to within a block's ramp step and no phase error)
            let f = first_rate.unwrap();
            assert!((f / s0 - 1.0).abs() < 0.004, "{name}: the first block ran at {f}, it was {s0}");
            // a bigger gap takes proportionally longer: at least gap / rate seconds
            let secs = blocks_to_zero.expect("the ramp ends") as f64 * 512.0 / 44100.0;
            assert!(secs >= gap.abs() / (GLIDE_MAX / PHASE_LOCK_SECS) * 0.95, "{name}: ramped in {secs} s");
            // and it converges: on the beat to the millisecond, at the tempo match, flags cleared
            assert!(gap_beats(&e).abs() * 500.0 < 5.0, "{name}: in phase to {} ms", gap_beats(&e) * 500.0);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-3, "{name}: speed {} vs match {n}", e.decks[1].speed());
            assert!(!e.decks[1].landing && !e.decks[1].stab_unaligned && !e.decks[1].glide_on, "{name}: flags");
        }
    }

    /// HV-185, the Yoga check (24 Nov): SYNC armed while a song analysed at a neutral grid; the tempo lands 5 % off the master's, the deck
    /// 0.3 beat out of phase. The ramp (5 %) plus the phase pull (up to 6 %) made the first step 9.46 %. The pull now uses only the headroom
    /// under 6 % that the ramp leaves: the speed is never more than 6 % off the tempo match, in any block, and the phase still comes in.
    #[test]
    fn sync_landing_first_step_and_every_step_stay_within_6_percent_with_the_phase_off_by_0_3_beat() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (want, off) in [(0.05f64, 0.306f64), (0.05, -0.306), (-0.05, 0.306), (0.03, 0.45), (0.0, 0.306)] {
            let mut e = rig(false, true, true, true);
            e.decks[1].range = 50.0;
            e.decks[1].analysing = true;
            let n0 = need(&e);
            e.decks[1].tempo = (((n0 * (1.0 + want)) - 1.0) * 100.0 / 50.0) as f32;
            e.decks[1].playing = true;
            e.control_block();
            let g = e.decks[1].grid.clone();
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0);
            e.decks[1].pos = g.pos_of_beat(100.0 - off); // off > 0: the deck is behind
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut worst, mut worst_phase, mut first) = (0.0f64, 0.0f64, None);
            let start_gap = gap_beats(&e).abs();
            for _ in 0..4000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let rate = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first.get_or_insert(rate / n - 1.0);
                worst = worst.max((rate / n - 1.0).abs());
                worst_phase = worst_phase.max(gap_beats(&e).abs());
                if !e.decks[1].landing {
                    break; // the landing is over; what follows is the normal SYNC lock
                }
            }
            assert!(first.unwrap().abs() <= GLIDE_MAX + 0.003, "want {want} off {off}: the first step was {:.2} % from the match", first.unwrap() * 100.0);
            assert!(worst <= GLIDE_MAX + 0.003, "want {want} off {off}: a block ran {:.2} % from the match", worst * 100.0);
            // the phase error only ever shrinks from where the landing found it (no jump, no overshoot past it)
            assert!(worst_phase <= start_gap + 0.01, "want {want} off {off}: the phase went from {start_gap} to {worst_phase} beats off");
            assert!(gap_beats(&e).abs() * 500.0 < 5.0 && !e.decks[1].landing, "want {want} off {off}: converged");
        }
    }

    #[test]
    fn sync_landing_does_not_start_when_sync_is_off() {
        // SYNC off (unchanged): the landing changes nothing about the deck's own tempo and playhead
        let mut e = landing_rig(false, 0.5, 0.3);
        let (sp, pos) = (e.decks[1].speed(), e.decks[1].pos);
        e.decks[1].analysing = false;
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        assert!(!e.decks[1].landing && e.decks[1].trim == 0.0 && (e.decks[1].speed() - sp).abs() < 1e-12);
        assert!(e.decks[1].pos > pos);
    }

    #[test]
    fn sync_landing_on_a_stopped_deck_is_the_normal_sync() {
        let mut e = rig(false, true, true, true);
        e.decks[1].analysing = true;
        e.control_block();
        e.decks[1].analysing = false;
        e.control_block();
        assert!(!e.decks[1].landing);
    }

    #[test]
    fn glide_leaves_a_stab_within_an_eighth_beat_alone() {
        for off in [-0.12, -0.1, -0.05, 0.0, 0.05, 0.1, 0.12] {
            let mut e = stab_rig(true, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!((e.decks[1].pos - cue).abs() < 1e-9);
            e.decks[1].toggle_play();
            let g0 = gap(&e);
            blocks(&mut e, 300);
            assert!(wrap_half(gap(&e) - g0).abs() < 0.003, "offset {off}: corrected {g0} -> {}", gap(&e));
            let n = need(&e);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-6, "offset {off}: speed off the tempo match");
        }
    }

    #[test]
    fn glide_pulls_a_bigger_stab_into_phase_at_most_6_percent_without_a_jump() {
        for off in [-0.5, -0.4, -0.3, -0.2, 0.2, 0.3, 0.4, 0.5] {
            let mut e = stab_rig(true, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!((e.decks[1].pos - cue).abs() < 1e-9, "offset {off}: a stab starts at the cue");
            e.decks[1].toggle_play();
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let n = need(&e);
            let mut worst = 0.0f64;
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..1800 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                worst = worst.max((step / n - 1.0).abs());
            }
            assert!(worst <= GLIDE_MAX + 0.002, "offset {off}: the rate moved {worst}");
            assert!(worst > 0.01, "offset {off}: it was pulled ({worst})");
            assert!(gap(&e).abs() * 500.0 < 5.0, "offset {off}: pulled in to {} ms", gap(&e) * 500.0);
            assert!(!e.decks[1].stab_unaligned && !e.decks[1].glide_on);
            // then the normal lock closes the last milliseconds to under 1 ms, without a jump, and the rate returns to
            // the pure tempo match
            let mut closing = 0.0f64;
            for _ in 0..1200 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                closing = closing.max((((e.decks[1].pos - before) / (512.0 * sr_ratio)) / n - 1.0).abs());
            }
            assert!(gap(&e).abs() * 500.0 < 1.0, "offset {off}: after the lock {} ms", gap(&e) * 500.0);
            assert!(closing <= 0.011, "offset {off}: the lock closed the rest by {closing}, a smooth trim not a jump");
            assert!((e.decks[1].speed() / n - 1.0).abs() < 0.001, "offset {off}: no trim left over ({})", e.decks[1].speed() / n - 1.0);
        }
    }

    #[test]
    fn a_follower_of_a_sub_beat_master_loop_holds_a_steady_tempo_with_no_phase_jumps() {
        for loop_beats in [0.5, 0.25] {
            let mut e = rig(false, true, true, true);
            e.control_block();
            let m = &mut e.decks[0];
            let (la, lb) = (m.grid.pos_of_beat(100.0), m.grid.pos_of_beat(100.0 + loop_beats));
            m.loop_in = la;
            m.loop_out = lb;
            m.loop_on = true;
            m.pos = la;
            // the follower plays, out of phase
            e.decks[1].pos = e.decks[1].grid.pos_of_beat(20.3);
            e.decks[1].playing = true;
            blocks(&mut e, 2);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let n = need(&e);
            let mut buf = vec![0.0f32; 2 * 512];
            for k in 0..800 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                assert!((step / n - 1.0).abs() < 1e-6, "loop {loop_beats}: block {k}: a phase move of {}", step / n - 1.0);
            }
        }
    }

    #[test]
    fn a_stab_released_before_it_converges_leaves_nothing_behind() {
        for glide in [false, true] {
            let mut e = stab_rig(glide, 0.4);
            let cue = e.decks[1].cue;
            for _ in 0..3 {
                e.decks[1].cue_down();
                e.control_block();
                assert!((e.decks[1].pos - cue).abs() < 1e-9, "each stab starts at the cue");
                blocks(&mut e, 5);
                e.decks[1].cue_up();
                e.control_block();
                assert!(!e.decks[1].playing && e.decks[1].pos == cue);
                assert!(!e.decks[1].stab_unaligned && !e.decks[1].glide_on);
                let n = need(&e);
                assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-9, "no pull left over in the rate");
            }
        }
    }

    #[test]
    fn both_modes_work_over_loops() {
        let bl = |e: &Engine| e.decks[1].beat_len();
        for glide in [false, true] {
            // L1/L2: a loop on the stab deck with the cue inside it: lined up inside the loop
            for off in [-0.4, -0.2, 0.2, 0.4] {
                let mut e = stab_rig(glide, off);
                let b = bl(&e);
                let (a, z) = (e.decks[1].cue, e.decks[1].cue + 2.0 * b);
                e.decks[1].loop_in = a;
                e.decks[1].loop_out = z;
                e.decks[1].loop_on = true;
                e.decks[1].cue_down();
                e.control_block();
                e.decks[1].toggle_play();
                let mut buf = vec![0.0f32; 2 * 512];
                for k in 0..1800 {
                    e.render(&mut buf, 2);
                    let p = e.decks[1].pos;
                    assert!(p >= a - 2.0 && p < z + 2.0 * 512.0, "glide {glide} offset {off}: left the loop at block {k}: {}", (p - a) / b);
                }
                assert!(gap(&e).abs() * 500.0 < 5.0, "glide {glide} offset {off}: in phase over the loop: {} ms", gap(&e) * 500.0);
            }
            // L3: the master loops half a beat: the stab deck is not re-phased (the tempo match only)
            let mut e = stab_rig(glide, 0.3);
            let m = &mut e.decks[0];
            let (la, lb) = (m.grid.pos_of_beat(100.0), m.grid.pos_of_beat(100.5));
            m.loop_in = la;
            m.loop_out = lb;
            m.loop_on = true;
            m.pos = m.grid.pos_of_beat(100.1);
            e.decks[1].cue_down();
            e.control_block();
            let p0 = e.decks[1].pos;
            e.decks[1].toggle_play();
            e.control_block();
            assert!((e.decks[1].pos - p0).abs() < 1e-9, "glide {glide}: a master looping half a beat does not move the stab deck");
            let n = need(&e);
            for _ in 0..200 {
                blocks(&mut e, 1);
                assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-6, "glide {glide}: no pull against a master looping half a beat");
            }
            // the stab deck itself looping half a beat: the same
            let mut e = stab_rig(glide, 0.3);
            let (a, z) = (e.decks[1].cue, e.decks[1].cue + 0.5 * bl(&e));
            e.decks[1].loop_in = a;
            e.decks[1].loop_out = z;
            e.decks[1].loop_on = true;
            e.decks[1].cue_down();
            e.control_block();
            let p0 = e.decks[1].pos;
            e.decks[1].toggle_play();
            e.control_block();
            assert!((e.decks[1].pos - p0).abs() < 1e-9, "glide {glide}: a deck looping half a beat is not re-phased");
        }
    }
}

/// HV-156 (sync): a Loop Deck's loops follow the deck's SYNC and the sync mode like any deck: Beat Sync (the default) keeps them in phase with the
/// Master Clock, Tempo Sync follows its tempo with the loop's own phase, SYNC off runs them on their own tempo and phase.
#[cfg(test)]
mod lane_sync_tests {
    use super::*;
    use crate::loopdeck::LoopDeck;
    const SRL: f32 = 48000.0;
    const N: usize = 96000; // 4 beats at 120 BPM, a ramp 0..1: where it is can be read from its position

    fn rig(sync: bool, beat_sync: bool, loops: usize) -> (Engine, Vec<f32>) {
        let mut e = Engine::new(SRL);
        e.auto_master = false;
        e.set_clock_bpm(120.0);
        e.beat_sync = beat_sync;
        e.decks[2].loopdeck = true;
        e.decks[2].sync = sync;
        let mut ld = LoopDeck::new(SRL);
        for k in 0..loops {
            let ramp: Vec<[f32; 2]> = (0..N).map(|i| [i as f32 / N as f32; 2]).collect();
            let _ = ld.lanes[k].rec.install([ramp, vec![[0.0; 2]; N], vec![[0.0; 2]; N]], N, 4.0);
            ld.lanes[k].rec.lock_deck = -1;
            ld.lanes[k].rec.playing = false;
        }
        e.loopdecks[2] = Some(Box::new(ld));
        (e, vec![0.0f32; 2 * 2048])
    }
    fn run(e: &mut Engine, buf: &mut Vec<f32>, blocks: usize) {
        for _ in 0..blocks {
            e.render(buf, 2);
        }
    }
    fn lane(e: &mut Engine, k: usize) -> &mut crate::loopdeck::Lane {
        &mut e.loopdecks[2].as_mut().unwrap().lanes[k]
    }
    /// Where loop k is, in beats into its 4.
    fn at(e: &mut Engine, k: usize) -> f64 {
        let l = &lane(e, k).rec;
        l.progress() as f64 * l.beats
    }
    fn wrap_diff(a: f64, b: f64, m: f64) -> f64 {
        let d = (a - b).rem_euclid(m);
        d.min(m - d)
    }

    #[test]
    fn beat_sync_keeps_every_loop_on_the_clocks_beat_through_a_tempo_change_whatever_bar_it_started_on() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, true, 2);
        run(&mut e, &mut buf, 3);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 60); // a bar and more later
        lane(&mut e, 1).rec.trigger(true);
        run(&mut e, &mut buf, 10);
        let (a0, a1) = (lane(&mut e, 0).rec.anchor, lane(&mut e, 1).rec.anchor);
        assert!(!lane(&mut e, 0).rec.free_phase && !lane(&mut e, 1).rec.free_phase);
        assert!(a0 % 4.0 == 0.0 && a1 % 4.0 == 0.0, "anchors on the bar grid: {a0} {a1}");
        for bpm in [120.0, 96.0, 140.0] {
            e.set_clock_bpm(bpm);
            run(&mut e, &mut buf, 30);
            let beat = e.fx_clock;
            for (k, a) in [(0, a0), (1, a1)] {
                assert!(wrap_diff(at(&mut e, k), beat - a, 4.0) < 0.2, "loop {k} at {bpm}: {} vs {}", at(&mut e, k), (beat - a).rem_euclid(4.0));
            }
        }
    }

    #[test]
    fn tempo_sync_follows_the_tempo_and_a_start_sets_the_loops_own_phase() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, false, 1);
        run(&mut e, &mut buf, 7); // the clock is part way into a beat
        lane(&mut e, 0).rec.trigger(true);
        let press = lane(&mut e, 0).rec.anchor;
        run(&mut e, &mut buf, 1);
        assert!(lane(&mut e, 0).rec.free_phase);
        assert!(press % 4.0 != 0.0, "the start is off the bar grid: anchor {press}");
        assert!(at(&mut e, 0) < 0.3, "it plays from its top: {}", at(&mut e, 0));
        for bpm in [120.0, 90.0, 150.0] {
            e.set_clock_bpm(bpm);
            run(&mut e, &mut buf, 30);
            let beat = e.fx_clock;
            assert!(wrap_diff(at(&mut e, 0), beat - press, 4.0) < 0.2, "at {bpm}: {} vs {}", at(&mut e, 0), (beat - press).rem_euclid(4.0));
        }
    }

    #[test]
    fn sync_off_runs_the_loop_on_its_own_tempo_and_phase() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(false, true, 1);
        run(&mut e, &mut buf, 3);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 2);
        e.set_clock_bpm(60.0); // half the loop's tempo: the loop does not follow
        let p0 = at(&mut e, 0);
        run(&mut e, &mut buf, 20);
        let moved = (at(&mut e, 0) - p0).rem_euclid(4.0);
        let own = 20.0 * 2048.0 / SRL as f64 * 2.0; // beats at the loop's own 120 BPM
        assert!((moved - own).abs() < 0.1, "moved {moved} beats, its own tempo gives {own}");
        assert!(lane(&mut e, 0).ctx.free);
    }

    #[test]
    fn switching_the_mode_while_playing_does_not_move_the_loop() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, false, 1);
        run(&mut e, &mut buf, 5);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 20);
        let step = 2048.0 / SRL as f64 * 2.0; // one block, in beats
        for (sync, what) in [(false, "to SYNC off"), (true, "back to Tempo Sync")] {
            let before = at(&mut e, 0);
            e.decks[2].sync = sync;
            run(&mut e, &mut buf, 1);
            let moved = (at(&mut e, 0) - before).rem_euclid(4.0);
            assert!((moved - step).abs() < 0.1, "{what}: moved {moved}, a block is {step}");
        }
        // and the loop is still where the clock puts it after the switches
        let (beat, a) = (e.fx_clock, lane(&mut e, 0).rec.anchor);
        run(&mut e, &mut buf, 5);
        assert!(wrap_diff(at(&mut e, 0), e.fx_clock - a, 4.0) < 0.2, "{beat}");
    }

    #[test]
    fn the_default_sync_on_beat_sync_never_leaves_the_clock() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, true, 1);
        run(&mut e, &mut buf, 5);
        lane(&mut e, 0).rec.trigger(true);
        let before = lane(&mut e, 0).rec.anchor;
        run(&mut e, &mut buf, 40);
        let l = lane(&mut e, 0);
        assert!(!l.ctx.free && !l.rec.free_phase && l.ctx.mode == 0 && l.rec.anchor == before, "nothing of the sync modes touched it");
    }
}

/// HV-156 (sync): the default (SYNC on, Beat Sync) renders a Loop Deck exactly as int.21 did: a fixed scenario (an 8-beat loop started at bar 2, a 4-beat loop
/// started on the beat, two tempo changes, a next-bar swap) through the loop-deck path, 400 blocks, hashed. The value was recorded on the int.21 tip (97ed6fed).
#[cfg(test)]
mod lane_golden_tests {
    use super::*;
    use crate::loopdeck::LoopDeck;
    const SRL: f32 = 48000.0;

    fn bufs(n: usize, f: f32) -> [Vec<[f32; 2]>; 3] {
        let t: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let v = (i as f32 * f).sin() * 0.5;
                [v, v * 0.5]
            })
            .collect();
        [t, vec![[0.0; 2]; n], vec![[0.0; 2]; n]]
    }

    fn scenario_hash() -> u64 {
        let mut e = Engine::new(SRL);
        e.auto_master = false;
        // LEGACY PIN, NOT A DEFAULT: this golden hash was recorded when the Maximizer's ceiling was fixed at -0.3 dB. A fresh Engine now starts at
        // mixer::DEFAULT_CEILING_DB (-1.0 dB, HV-261), so the scenario sets the old value to show the loop-deck path itself did not change.
        e.max_ceiling_db = mixer::LEGACY_CEILING_DB;
        e.set_clock_bpm(120.0);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(SRL);
        let n = 192000;
        let _ = ld.lanes[0].rec.install(bufs(n, 0.013), n, 8.0);
        let _ = ld.lanes[1].rec.install(bufs(n / 2, 0.029), n / 2, 4.0);
        for k in 0..2 {
            ld.lanes[k].rec.lock_deck = -1;
            ld.lanes[k].rec.playing = false;
        }
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        let mut h: u64 = 0xcbf29ce484222325;
        for blk in 0..400 {
            match blk {
                3 => e.loopdecks[2].as_mut().unwrap().lanes[0].rec.trigger(true),
                50 => e.loopdecks[2].as_mut().unwrap().lanes[1].rec.trigger(false),
                90 => e.set_clock_bpm(104.0),
                150 => {
                    let _ = e.loopdecks[2].as_mut().unwrap().lanes[0].rec.queue_swap(Box::new(crate::looprec::LoopLoad { bufs: bufs(n, 0.021), len: n, beats: 8.0, trim: (0, 0) }));
                }
                220 => e.set_clock_bpm(131.0),
                _ => {}
            }
            e.render(&mut buf, 2);
            for x in buf.iter() {
                h = (h ^ x.to_bits() as u64).wrapping_mul(0x100000001b3);
            }
        }
        h
    }

    #[test]
    fn beat_sync_renders_a_loop_deck_exactly_as_int21_did() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (a, b) = (scenario_hash(), scenario_hash());
        assert_eq!(a, b, "the scenario is deterministic");
        eprintln!("GOLDEN {a:#018x}");
        assert_eq!(a, GOLDEN, "the output of the loop-deck path changed");
    }
    const GOLDEN: u64 = 12384335791610848784;
}

#[cfg(test)]
mod hv214_step6_glide_tests {
    use super::*;
    use crate::screen_rate::{FrameClock, product_dt};
    use std::time::{Duration, Instant};

    /// The gain knob's whole travel takes about 7 s at 60, 40 and 10 frames a second.
    #[test]
    fn hv214s6_the_gain_glide_takes_the_same_real_time_at_any_frame_rate() {
        for fps in [60u32, 40, 10] {
            let mut e = Engine::new(44100.0);
            e.decks[0].gain = 0.0;
            e.decks[0].gain_target = Some(1.0);
            let (t0, mut clock) = (Instant::now(), FrameClock::default());
            let mut frames = 0u32;
            while e.decks[0].gain_target.is_some() && frames < 200 * fps {
                let dt = product_dt(clock.tick(t0 + Duration::from_micros(frames as u64 * 1_000_000 / fps as u64)));
                e.decks[0].step_gain_ramp(dt);
                frames += 1;
            }
            let secs = frames as f64 / fps as f64;
            assert!((6.3..=7.1).contains(&secs), "at {fps} fps the glide took {secs} s");
        }
    }
}

impl Engine {
    /// Apply a lock-free `ControllerCommand` directly on the audio/engine thread.
    pub fn apply_controller_command(&mut self, cmd: combine_api::ControllerCommand) {
        use combine_api::ControllerCommand;
        match cmd {
            ControllerCommand::PlayToggle(d) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].playing = !self.decks[idx].playing;
                }
            }
            ControllerCommand::Cue(d, down) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].playing = down;
                }
            }
            ControllerCommand::ChannelFader(d, val) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].volume = val.clamp(0.0, 1.0);
                }
            }
            ControllerCommand::JogDelta(d, delta) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].pos = (self.decks[idx].pos + delta as f64).max(0.0);
                }
            }
            ControllerCommand::StemMute(_d, _stem_idx, _muted) => {
                // Wired in Phase 3 stem-deck ramp integration.
            }
        }
    }

    /// Drain all pending lock-free commands from `cmd_ring` without blocking or allocating.
    pub fn drain_cmd_ring(&mut self, rx: &mut combine_engine::cmd_ring::CommandRx) {
        while let Some(env) = rx.try_recv() {
            self.apply_controller_command(env.payload);
        }
    }

    /// Apply a `Scope::Control` master-bus conditioning command from the Stage 2 local door.
    /// Converts linear EQ gains (`0.0..=2.0`, unity = `1.0`) to 3-band isolator knob values
    /// (`0.0..=1.0`, centre = `0.5`) and updates `max_ceiling_db`.
    pub fn apply_master_control(&mut self, cmd: combine_api::pipe_door::MasterControlCmd) {
        let gain_to_iso = |g: f32| -> f32 {
            let g = g.clamp(0.0, 2.0);
            if g <= 1.0 {
                0.5 * g.sqrt()
            } else {
                0.5 + (g - 1.0) * 0.5
            }
        };
        self.iso = [
            gain_to_iso(cmd.eq_lo),
            gain_to_iso(cmd.eq_mid),
            gain_to_iso(cmd.eq_hi),
        ];
        self.iso_on = self.iso.iter().any(|&v| (v - 0.5).abs() > 1e-4);
        self.max_ceiling_db = cmd.limiter_ceiling_db.clamp(-24.0, 0.0);
    }
}

#[cfg(test)]
mod cmd_ring_dispatch_tests {
    use super::*;
    use combine_api::{CommandEnvelope, CommandSource, ControllerCommand, DeckId, TimestampNs};

    #[test]
    fn cmd_ring_dispatches_to_engine() {
        let mut e = Engine::new(44100.0);
        let (mut tx, mut rx) = combine_engine::cmd_ring::channel(16);
        tx.try_send(CommandEnvelope::new(
            1,
            TimestampNs(100),
            CommandSource::Controller,
            ControllerCommand::ChannelFader(DeckId::A, 0.75),
        ))
        .unwrap();
        tx.try_send(CommandEnvelope::new(
            2,
            TimestampNs(200),
            CommandSource::Controller,
            ControllerCommand::PlayToggle(DeckId::B),
        ))
        .unwrap();

        e.drain_cmd_ring(&mut rx);
        assert!((e.decks[0].volume - 0.75).abs() < 1e-6);
        assert!(e.decks[1].playing);
    }
}
