use super::*;

// ---- decks --------------------------------------------------------------------------------

/// Key Lock Mode Scratch: key lock is off below -30 % or above +50 % speed (manual 6835).
pub const SCRATCH_KEYLOCK_MIN: f64 = 0.70;
pub const SCRATCH_KEYLOCK_MAX: f64 = 1.50;
/// Semitone transposition range of the Key Lock arrows (**estimated**; the manual advises at
/// most two semitones, 2385).
pub const KEY_SHIFT_MAX: i32 = 12;
/// Beat Tick: a short 1.5 kHz blip on every beat, 25 ms (**estimated** sound).
pub(crate) const TICK_HZ: f32 = 1500.0;pub(crate) const TICK_SECS: f32 = 0.025;pub(crate) const TICK_LEVEL: f32 = 0.35;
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
    pub(crate) tick_t: f32,    pub(crate) tick_next: f64,    /// Sample of the current block where the next Beat Tick starts (set while the deck's block
    /// is rendered ahead, possibly on another core; started by the mixing loop on that sample).
    pub(crate) tick_fire_at: Option<usize>,    /// Stopped, and its channel was silent through the last block: its mixing chain is skipped
    /// until it plays again (HV-013: four loaded decks cost a quarter more than two otherwise).
    pub(crate) quiet: bool,    /// Index of the sample being rendered in the current block.
    pub(crate) frame_idx: usize,    /// The playhead reached the end of the track (for Load next at end of track).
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
    pub(crate) split: mixer::SplitEq,    pub(crate) cfilt: mixer::ChannelFilter,    pub(crate) mfx: fx::MixerFxProc,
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
    pub(crate) split_dry: mixer::SplitEq,    /// HV-092 / clean-room cutover: the clean textbook EQ, its stem dry-path twin, and Z filter.
    pub(crate) clean_eq: Box<crate::clean_dsp::Isolator>,    pub(crate) clean_eq_dry: Box<crate::clean_dsp::Isolator>,    pub(crate) clean_filt: Box<crate::clean_dsp::ChannelFilter>,    /// SYNC was on at the last block (a press lines the beats up).
    pub(crate) sync_prev: bool,    /// HV-020: the Remix Deck's samples (made off the audio thread, handed over by rt::Link),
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
    /// Wave 2 DVS control vinyl / CD tracking (`combine_engine::dvs::DvsDecoder`).
    pub dvs_enabled: bool,
    pub dvs_carrier: combine_engine::dvs::DvsCarrier,
    pub dvs_rpm_mode: combine_engine::dvs::DvsRpmMode,
    pub dvs_invert: bool,
    pub dvs_state: combine_engine::dvs::DvsOutput,
    pub(crate) dvs_decoder: Box<combine_engine::dvs::DvsDecoder>,
    pub(crate) dvs_platter_active: bool,
    pub(crate) dvs_last_sr: f32,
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

    pub(crate) fn new(xf_side: XfSide, sr: f32) -> Self {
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
            mfx: fx::MixerFxProc::new(sr),
            kl: None,
            stems: None,
            stem: [StemCtl::default(); 4],
            stems_off: false,
            stems_debleed: combine_engine::stems::DeBleedPreset::Off,
            stem_pack: None,
            split_dry: mixer::SplitEq::default(),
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
            dvs_enabled: false,
            dvs_carrier: combine_engine::dvs::DvsCarrier::Tone1000Hz,
            dvs_rpm_mode: combine_engine::dvs::DvsRpmMode::Rpm33,
            dvs_invert: false,
            dvs_state: combine_engine::dvs::DvsOutput::default(),
            dvs_decoder: Box::new(combine_engine::dvs::DvsDecoder::new(combine_engine::dvs::DvsConfig {
                sample_rate: sr.max(8_000.0),
                ..Default::default()
            })),
            dvs_platter_active: false,
            dvs_last_sr: sr.max(8_000.0),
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
    pub(crate) fn fader_speed(&self) -> f64 {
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
    pub(crate) fn stretch_wanted(&self, speed: f64) -> bool {
        let Some(h) = self.keylock_pitch(speed) else { return false };
        let engaged = self.kl.as_ref().is_some_and(|k| k.engaged());
        let limit = if engaged { 0.0002 } else { 0.001 };
        // the pitch difference between the stretched and the plain sound, as a ratio
        (2f64.powf((h - 12.0 * speed.log2()) / 12.0) - 1.0).abs() > limit
    }
    /// Whether the key lock is wanted for the block at `speed` and the pitch (semitones) it is to have.
    pub(crate) fn keylock_for(&self, speed: f64, playing: bool) -> (bool, f64) {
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
        self.dvs_platter_active = false;
        self.dvs_decoder.reset();
        self.dvs_state = Default::default();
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
        self.dvs_platter_active = false;
        self.dvs_decoder.reset();
        self.dvs_state = Default::default();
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

    /// Feed stereo interleaved DVS control tone samples (`1000/1200/2000 Hz`, `33/45 RPM`)
    /// through `combine_engine::dvs::DvsDecoder` with zero heap allocations and update platter velocity.
    pub fn process_dvs_input(
        &mut self,
        stereo_interleaved: &[f32],
        out_sr: f32,
    ) -> combine_engine::dvs::DvsOutput {
        use combine_engine::dvs::{DvsConfig, DvsDirection};
        let sr = out_sr.max(8_000.0);
        let cfg = self.dvs_decoder.config();
        if (self.dvs_last_sr - sr).abs() > 0.5
            || cfg.carrier != self.dvs_carrier
            || cfg.rpm_mode != self.dvs_rpm_mode
            || cfg.invert_direction != self.dvs_invert
        {
            self.dvs_last_sr = sr;
            self.dvs_decoder.set_config(DvsConfig {
                sample_rate: sr,
                carrier: self.dvs_carrier,
                rpm_mode: self.dvs_rpm_mode,
                invert_direction: self.dvs_invert,
                ..*cfg
            });
        }
        let out = self.dvs_decoder.process_interleaved(stereo_interleaved);
        self.dvs_state = out;
        if self.dvs_enabled {
            self.dvs_platter_active = true;
            self.playing = self.track.is_some()
                && out.signal_present
                && out.direction != DvsDirection::Stopped
                && out.velocity.abs() > 0.0;
        }
        out
    }

    /// Manual calibration / needle-drop reset for relative vinyl tracking.
    pub fn dvs_needle_drop_reset(&mut self) {
        self.dvs_decoder.needle_drop_reset();
        self.dvs_state = self.dvs_decoder.output();
    }

    /// Effective unsigned platter speed and direction (`reverse = true` when spinning backward).
    #[inline]
    pub(crate) fn effective_platter_velocity(&self) -> (f64, bool) {
        if self.dvs_enabled && self.dvs_platter_active {
            let v = self.dvs_state.velocity as f64;
            (v.abs(), v < 0.0)
        } else {
            (self.speed(), self.reverse)
        }
    }

    /// Render one frame of this deck, before the channel strip: the track at the playhead,
    /// resampled to the output rate.
    #[inline]
    pub(crate) fn next_frame(&mut self, out_sr: f64) -> [f32; 2] {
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
        let (spd, rev) = self.effective_platter_velocity();
        let step = spd * t.sr as f64 / out_sr;
        self.advance_dir(step, rev, end, at_end);
        self.latency = 0.0;
        s
    }

    /// Move the playhead on by one output frame of `step` track frames: loops, reverse, the Flux
    /// timeline, the Beat Tick and the end of the track. The one place the playhead moves in
    /// playback, so the silent simulation (`advance_silent`) goes the same way.
    #[inline]
    pub(crate) fn advance(&mut self, step: f64, end: f64, at_end: bool) {
        self.advance_dir(step, self.reverse, end, at_end);
    }

    #[inline]
    pub(crate) fn advance_dir(&mut self, step: f64, reverse: bool, end: f64, at_end: bool) {
        // the Flux timeline always runs forward at the playing speed
        if let Some(f) = &mut self.flux_pos {
            *f = (*f + step).min(end);
        }
        let len = self.loop_out - self.loop_in;
        if reverse {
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
        let (pos0, (speed, _rev)) = (self.pos, self.effective_platter_velocity());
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
    pub(crate) fn render_stems(&mut self, track: &Track, pack: &mut StemPack, buf: &mut Vec<[f32; 2]>, dry: &mut Vec<[f32; 2]>, frames: usize, out_sr: f64) -> bool {
        let playing0 = self.playing;
        let (pos0, (speed, _rev)) = (self.pos, self.effective_platter_velocity());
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
            let (spd, rev) = self.effective_platter_velocity();
            let step = spd * track.sr as f64 / out_sr;
            let before = self.pos;
            self.advance_dir(step, rev, end, at_end);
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
    pub(crate) fn tick_sample(&mut self, out_sr: f32) -> f32 {
        if self.tick_t >= TICK_SECS {
            return 0.0;
        }
        let t = self.tick_t;
        self.tick_t += 1.0 / out_sr;
        let env = 1.0 - t / TICK_SECS;
        (2.0 * PI * TICK_HZ * t).sin() * env * env * TICK_LEVEL
    }
}

