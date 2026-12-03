//! LOOP RECORDER (manual 931-953, 7312-7325): records a loop of 4, 8, 16 or 32 beats of the
//! Master Clock from the main mix or the headphone cue, plays it back into the main mix with a
//! DRY/WET knob, overdubs, and undoes / redoes the last overdub. Buffers are made by the user
//! interface (`arm`), never by the audio thread.

/// SIZE choices in beats (manual 944).
pub const SIZES: [u32; 4] = [4, 8, 16, 32];
/// Default size (**estimated**).
pub const DEFAULT_SIZE: u32 = 4;
/// Preferences > Loop Recorder > LoopDecay default, percent of the loop FADED per overdub pass
/// (HV-110: Traktor keeps `1 - decay/100`; reference/parity/rea/waveform-recorders.md). 10 % as in
/// Traktor Pro 4.4.1's Loop Recorder page (its code default is 0, still being settled); settings
/// saved before that keep the whole take, which is 0 % (`LEGACY_DECAY`).
pub const DEFAULT_DECAY: f32 = 10.0;
/// Rec. Latency default, ms (Traktor Pro 4.4.1's Loop Recorder page shows 10).
pub const DEFAULT_REC_LATENCY_MS: f32 = 10.0;
pub const LEGACY_DECAY: f32 = 0.0;
/// HV-079 (the trace of Traktor's LoopRecorder): the first pass starts on the NEAREST beat of the Master Clock: a
/// press up to half a beat after it is back-dated from a pre-roll buffer, a press before it waits for it.
pub const QUANT_BEATS: f64 = 1.0;
/// The pre-roll: how many frames of input are kept for the back-dating (half a beat is the most needed: 1.36 s
/// at 48 kHz covers a tempo down to 44 BPM).
pub const PREROLL_FRAMES: usize = 131072;
/// HV-079: does the loop follow the Master Clock's tempo after it is recorded? ON (as in Traktor, whose loop is played by
/// a deck that follows the master): it is read at the ratio of the clock's speed to the speed it was recorded at, with
/// the deck's key lock (the Signalsmith stretcher, as `Deck` uses it) so its pitch stays. Without a stretcher (a
/// recorder made with `clocked()`) it is varispeed: its pitch moves with the tempo. Off: it plays at the speed it
/// was recorded at, phase-aligned to the clock whenever it starts or restarts. One switch for the alternatives.
pub const FOLLOW_TEMPO: bool = true;
/// HV-230 stage 2: the crossfade between the key-locked sound and the plain speed change when a Loop Deck's key lock is switched.
pub const KL_FADE_SECS: f32 = 0.05;

/// HV-114: a stored loop made to fit the Master Clock: its audio spread over `beats` beats of `bpm` at `out_sr`
/// (linear interpolation: the loop's own length is mapped onto the new one, so a tempo or sample-rate difference
/// changes its pitch a little, as a record at another speed does, and it comes out exactly `beats` long).
pub fn fit_loop(samples: &[[f32; 2]], beats: f64, bpm: f64, out_sr: f32) -> Vec<[f32; 2]> {
    let n = ((beats * 60.0 / bpm.max(20.0)) * out_sr as f64).round().max(1.0) as usize;
    if samples.len() < 2 {
        return vec![[0.0; 2]; n];
    }
    let last = samples.len() - 1;
    (0..n)
        .map(|i| {
            let x = i as f64 / n as f64 * samples.len() as f64;
            let i0 = (x as usize).min(last);
            let i1 = (i0 + 1) % samples.len(); // the loop wraps
            let f = (x - i0 as f64) as f32;
            let (a, b) = (samples[i0], samples[i1]);
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        })
        .collect()
}

/// The loop buffer as the key lock reads it (frames of the loop, silence past its end).
pub(crate) struct LoopSrc<'a> {
    pub(crate) buf: &'a [[f32; 2]],
    pub(crate) len: usize,
    pub(crate) sr: u32,
    pub(crate) id: usize,
}

impl crate::stretch::Source for LoopSrc<'_> {
    fn rate(&self) -> u32 {
        self.sr
    }
    fn len(&self) -> usize {
        self.len
    }
    #[inline]
    fn frame(&self, i: usize) -> (f32, f32) {
        if i < self.len && i < self.buf.len() {
            (self.buf[i][0], self.buf[i][1])
        } else {
            (0.0, 0.0)
        }
    }
    fn id(&self) -> usize {
        self.id
    }
}

/// The loop's playback gain in External mixing when the user has not turned the dial. The user's decision (16 Nov): the DB2's
/// faders and EQs fully open and the trim set not to clip the master is the standard position for practice, gigs and tests;
/// there the loop (recorded from the DB2's USB return) played back at "almost 75 %" of the main mix at unity: 20 log10(0.75)
/// = -2.5 dB. The rc.61 sitting's logged Ext recordings (-21 to -32 dBFS rms) carry no live reference level to measure it
/// against, so this value comes from that listening comparison; the dial fine-tunes it.
pub const EXT_DEFAULT_GAIN_DB: f32 = 2.5;

/// The gain the dial should show: External mixing's default until the user has set it, unity in Internal mixing.
pub fn default_gain_db(external: bool, user_set: bool, current: f32) -> f32 {
    if user_set { current } else if external { EXT_DEFAULT_GAIN_DB } else { 0.0 }
}

/// dB to a linear gain, clamped to +-18 dB.
pub fn gain_of(db: f32) -> f32 {
    10f32.powf(db.clamp(-18.0, 18.0) / 20.0)
}

/// The share of the old loop an overdub pass keeps, for a LoopDecay of `decay` percent.
pub fn overdub_keep(decay: f32) -> f32 {
    1.0 - (decay / 100.0).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Main,
    Cue,
    Ext,
    Aux,
}
pub const SOURCES: [Source; 4] = [Source::Main, Source::Cue, Source::Ext, Source::Aux];
impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Main => "Main",
            Source::Cue => "Cue",
            Source::Ext => "Ext",
            Source::Aux => "Aux",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Empty,
    /// HV-079: Record was pressed just before a beat; the recording starts on that beat of the Master Clock.
    Armed,
    /// The first pass is being recorded.
    Recording,
    /// Playback (with or without overdub).
    Ready,
}

/// HV-114 / HV-156: a stored loop's buffers on their way into a recorder (made off the audio thread); `len` frames of the loop in the first buffer,
/// `beats` long. It also carries the OLD buffers back out, to be freed off the audio thread.
pub struct LoopLoad {
    pub bufs: [Vec<[f32; 2]>; 3],
    pub len: usize,
    pub beats: f64,
    /// The loop's trims (start, end: sixteenths of a beat) from the store; (0, 0) for none.
    pub trim: (u16, u16),
}

/// HV-156 (trim): how many trim changes UNDO can step back, and the shortest part of a loop that stays audible (a quarter beat, in sixteenths).
pub const TRIM_HIST: usize = 16;
pub const TRIM_MIN: u16 = 4;

/// HV-156: what a Loop Deck loop is waiting for the Master Clock to do: start (true) or stop (false) on the next BEAT, or swap its loop for
/// the new one on the next BAR (4 beats).
/// Longest crossfade at a bar swap, in frames (8 ms at up to 192 kHz is 1536).
const XF_MAX: usize = 2048;
/// The crossfade at a bar swap, in seconds.
const XF_SECS: f64 = 0.008;

pub enum Pending {
    Play(bool),
    Swap(Box<LoopLoad>),
    /// HV-156 (delete undo): a loop brought back by UNDO that was playing when it was deleted starts again on the next bar.
    StartBar,
}

/// HV-156 (delete undo): what a deleted loop needs to come back exactly (its audio stays in the row's buffers until the row is used again).
#[derive(Clone, Copy, Default, Debug)]
pub struct KeptMeta {
    pub len: usize,
    pub beats: f64,
    pub anchor: f64,
    pub trim: (u16, u16),
    pub size: u32,
    pub playing: bool,
    pub has_undo: bool,
    pub has_redo: bool,
}

pub struct LoopRec {
    pub size: u32,
    pub source: Source,
    /// DRY/WET knob 0..1 (centre: both at full level, **estimated** law).
    pub dry_wet: f32,
    /// HV-079 (rc.61 sitting: "still quiet, perhaps we need a gain dial"): the loop's playback level in dB, 0 = as recorded.
    pub gain_db: f32,
    /// The user has turned the GAIN dial (until then External mixing uses `EXT_DEFAULT_GAIN_DB`).
    pub gain_user: bool,
    /// External mixing: the MAIN knob's gain the decks' outputs carry (the engine sets it), so the loop's playback follows it too.
    pub out_gain: f32,
    /// LoopDecay percent.
    pub decay: f32,
    /// Preferences > Loop Recorder > Rec. Latency, ms (HV-079; Traktor Pro 4.4.1's default is 10):
    /// the time the Ext input takes to come back from the external mixer. Only the Ext source
    /// uses it.
    pub rec_latency: f32,
    pub state: State,
    pub playing: bool,
    pub overdub: bool,
    buf: Vec<[f32; 2]>,
    undo: Vec<[f32; 2]>,
    redo: Vec<[f32; 2]>,
    pub has_undo: bool,
    pub has_redo: bool,
    /// Loop length in frames (0 = nothing recorded).
    pub len: usize,
    pub pos: usize,
    /// Length the next recording will get, set by `arm`.
    pub(crate) want: usize,
    /// HV-079: input frames still to be let go by before the Ext recording starts (the
    /// recording latency, set when recording starts).
    skip: usize,
    /// HV-079: where the loop starts playing when the recording ends: the frames that came back
    /// late (the recording latency) are already behind the beat.
    lead: usize,
    /// HV-079: follow the clock's tempo (see `FOLLOW_TEMPO`); a field so a test can try both.
    pub follow_tempo: bool,
    /// HV-230 stage 2: how much of the loop's sound is the key-locked (stretched) one: 1 = all (the default), 0 = the plain speed change; it moves
    /// between them over `KL_FADE_SECS` as an equal-power crossfade when the Loop Deck's key lock switch changes.
    pub kl_share: f32,
    /// HV-231: the share of the lane's PLAIN (resampled) sound that is heard: 1 = all (the default); a Loop Deck whose stretcher is shared sets it each frame
    /// (`LoopDeck::tick_at`) to what is left after the group's stretched sound has taken over (equal power); 0 = the group carries the lane.
    pub plain_w: f32,
    /// The share at the start of this block, its change per frame, and whether the block is mixed (a crossfade is under way):
    /// `tick_clocked` blends the plain speed change with the stretched sound by these (equal power).
    blk_p: f32,
    blk_dp: f32,
    blk_mix: bool,
    /// HV-079: Record starts on the nearest beat of the Master Clock (the engine sets this; a recorder driven
    /// without a clock records at once).
    pub quantise: bool,
    /// The clock beat of the last frame (the beat the next button press is judged by).
    beat_now: f64,
    /// Armed: the clock beat the recording starts on.
    start_beat: f64,
    /// The clock beat the first pass started on (the loop's first frame plays on it).
    rec_start: f64,
    /// The loop's length in beats and the clock beat at which its first frame plays: the loop's position is
    /// read from the clock, so it stays on the beat through restarts.
    pub beats: f64,
    /// The Master Clock beat the loop's first frame sits on (a multiple of the quantise step): its place in the cycle is `anchor mod beats`.
    pub anchor: f64,
    /// HV-156 (sync): the loop's deck is in Tempo Sync or SYNC is off: a start (the play button, a trigger) sets the anchor to the clock's beat, so the loop plays
    /// from its top at the press and its phase stays its own (set by the engine each block; false = Beat Sync, the anchor stays on the bar grid).
    pub free_phase: bool,
    /// HV-156 (delete undo): the row's last deleted loop can be brought back (its audio is still in the row's buffers); `kept` says how.
    pub has_kept: bool,
    kept: KeptMeta,
    /// HV-156 (trim): the loop's non-destructive trims, in sixteenths of a beat: the first `trim_s` and the last `trim_e` play as silence (the loop's length,
    /// anchor and place in the cycle do not change; the stored audio is untouched).
    pub trim_s: u16,
    pub trim_e: u16,
    trim_old: (u16, u16),
    trim_blend: u32,
    trim_hist: [(u16, u16); TRIM_HIST],
    trim_n: usize,
    /// Frames since the first pass's start beat (the latency frames are counted: playback starts on the beat).
    since_start: usize,
    /// Latency frames of the Ext input still to be recorded after playback has started.
    tail: usize,
    tail_pos: usize,
    /// The Ext latency (frames) an overdub writes behind the playhead: the input comes back that late.
    ov_lat: usize,
    /// Play/Pause was switched off during the first pass: the loop is kept but does not start by itself.
    play_wanted: bool,
    /// HV-156: a start or stop asked for ON BEAT: it is carried out when the clock's beat next passes a whole beat (`q_beat` is the last frame's beat).
    pending: Option<Pending>,
    /// HV-156: the old loop's next few ms, kept at a bar swap and faded out under the new loop's start (equal power); never allocated on the audio thread.
    xf_tail: Vec<[f32; 2]>,
    xf_n: usize,
    xf_len: usize,
    q_beat: f64,
    /// What `pending` is, for the screen (a synced copy): 0 nothing, 1 starts on the beat, 2 stops on the beat, 3 loads at the next bar.
    pub pend: u8,
    /// The buffers a swap put out: the audio thread hands them to the trash (freed elsewhere).
    pub retired: Option<Box<LoopLoad>>,
    /// The last frames of the input, for the back-dating.
    pre: Vec<[f32; 2]>,
    pre_w: usize,
    /// The key lock (the deck's Signalsmith stretcher) that follows the clock's tempo, the sound of the current block
    /// (made by `prepare_block`) and where the frame loop is in it; `gen` tells the stretcher the loop changed.
    kl: Option<Box<crate::stretch::Keylock>>,
    blk: Vec<[f32; 2]>,
    blk_on: bool,
    blk_i: usize,
    generation: usize,
    out_sr: f64,
    /// Without following the tempo: the loop's own free-running position (frames), aligned to the clock when it
    /// (re)starts.
    free_pos: f64,
    needs_align: bool,
    /// External source: the loop's own playback comes back through the external mixer into the Ext input, so an overdub
    /// would record the loop again and build up (rc.61 sitting). The canceller (echocancel.rs) learns the return while the
    /// loop plays and an overdub writes the input minus the loop's echo.
    ec: crate::echocancel::EchoCanceller,
    echo_sr: f64,
    /// The sum of the decks' own outputs before the loop (External mixing: what Harvesta itself sends the mixer), set by
    /// the engine each frame: the "Main mix before the loop" overdub source.
    pub alt_in: [f32; 2],
    /// Setting "Overdub from": false = Ext with the loop cancelled, true = the deck mix before the loop (never contains the loop).
    pub dub_from_main: bool,
    /// This overdub runs from the deck mix because the echo could not be cancelled.
    pub dub_fallback: bool,
    /// The last overdub's report (mirrored to the user interface): ERLE in dB (what came back against what was written),
    /// the residual's correlation with the loop, whether the deck mix had to be used, and a counter that changes at its end.
    pub dub_erle_db: f32,
    pub dub_rho: f32,
    pub dub_fell_back: bool,
    /// The loop did not come back on the Ext input (nothing correlated with it was found): there was nothing to cancel.
    pub dub_no_echo: bool,
    /// The loop's measured round trip through the external mixer (dB, return level against what was played).
    pub dub_return_db: f32,
    pub dub_seq: u32,
    /// Playback level over the loop's first full pass after it was recorded or loaded (rms dBFS at the output, after the GAIN, the
    /// MAIN stage and the limiter), and a counter that changes when it is measured: one `loop_level` line per loop.
    pub lvl_play_db: f32,
    pub lvl_seq: u32,
    /// HV-147: the deck whose beat grid and tempo the loop plays on (0..3), -1 = the Master Clock; and the loop fell back to the clock
    /// because that deck stopped, ejected or loaded another track (shown on the panel).
    pub lock_deck: i8,
    pub lock_lost: bool,
    lvl_acc: f64,
    lvl_n: usize,
    lvl_pending: bool,
}

impl Default for LoopRec {
    fn default() -> Self {
        LoopRec {
            size: DEFAULT_SIZE,
            source: Source::Main,
            dry_wet: 0.5,
            gain_db: 0.0,
            gain_user: false,
            out_gain: 1.0,
            ec: crate::echocancel::EchoCanceller::new(),
            echo_sr: 0.0,
            alt_in: [0.0; 2],
            dub_from_main: true,
            dub_fallback: false,
            dub_erle_db: 0.0,
            dub_rho: 0.0,
            dub_fell_back: false,
            dub_no_echo: false,
            dub_return_db: 0.0,
            dub_seq: 0,
            lvl_play_db: 0.0,
            lvl_seq: 0,
            lock_deck: -1,
            lock_lost: false,
            lvl_acc: 0.0,
            lvl_n: 0,
            lvl_pending: false,
            decay: DEFAULT_DECAY,
            rec_latency: DEFAULT_REC_LATENCY_MS,
            state: State::Empty,
            playing: false,
            overdub: false,
            buf: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            has_undo: false,
            has_redo: false,
            len: 0,
            pos: 0,
            want: 0,
            skip: 0,
            lead: 0,
            follow_tempo: FOLLOW_TEMPO,
            kl_share: 1.0,
            plain_w: 1.0,
            blk_p: 1.0,
            blk_dp: 0.0,
            blk_mix: false,
            quantise: false,
            beat_now: 0.0,
            start_beat: 0.0,
            rec_start: 0.0,
            beats: 0.0,
            anchor: 0.0,
            free_phase: false,
            has_kept: false,
            kept: KeptMeta::default(),
            trim_s: 0,
            trim_e: 0,
            trim_old: (0, 0),
            trim_blend: 0,
            trim_hist: [(0, 0); TRIM_HIST],
            trim_n: 0,
            since_start: 0,
            tail: 0,
            tail_pos: 0,
            play_wanted: true,
            pending: None,
            xf_tail: vec![[0.0; 2]; XF_MAX],
            xf_n: 0,
            xf_len: 0,
            pend: 0,
            retired: None,
            q_beat: 0.0,
            ov_lat: 0,
            pre: Vec::new(),
            pre_w: 0,
            kl: None,
            blk: Vec::new(),
            blk_on: false,
            blk_i: 0,
            generation: 1,
            out_sr: 44100.0,
            free_pos: 0.0,
            needs_align: true,
        }
    }
}

impl LoopRec {
    /// The engine's recorder: on the Master Clock (Record waits for the next bar line).
    pub fn clocked() -> LoopRec {
        LoopRec { quantise: true, pre: vec![[0.0; 2]; PREROLL_FRAMES], ..LoopRec::default() }
    }
    /// The buffer a recording of `size` beats at `bpm` needs: the loop plus some headroom for a tempo that
    /// slows while it is recorded (clocked recordings end on the beat, not on a frame count).
    pub fn capacity_for(size: u32, bpm: f64, sr: f32) -> usize {
        let n = Self::frames_for(size, bpm, sr);
        n + n / 8
    }
    /// The audio engine's recorder at output rate `sr`: on the Master Clock and with the key lock that keeps the pitch of a
    /// loop that follows the tempo (made here, not on the audio thread).
    pub fn clocked_for(sr: f32) -> LoopRec {
        let mut l = LoopRec::clocked();
        l.out_sr = sr as f64;
        l.blk = vec![[0.0; 2]; crate::engine::MAX_BLOCK];
        if sr >= 8000.0 {
            l.kl = Some(Box::new(crate::stretch::Keylock::new(sr)));
        }
        l
    }
    /// HV-231: a lane of a Loop Deck with a shared stretcher: no stretcher and no block buffer of its own (the deck's groups have them).
    pub fn clocked_plain(sr: f32) -> LoopRec {
        let mut l = LoopRec::clocked();
        l.out_sr = sr as f64;
        l
    }
    /// HV-231: the quantised event the loop waits for and the clock beat of its last frame: kind 1 start on the beat, 2 stop on the beat, 3 start on the
    /// bar, 4 swap at the bar, 0 none (`tick_clocked` carries it out at the frame where the beat, or the bar, passes).
    pub(crate) fn pending_kind(&self) -> (u8, f64) {
        let k = match &self.pending {
            Some(Pending::Play(true)) => 1,
            Some(Pending::Play(false)) => 2,
            Some(Pending::StartBar) => 3,
            Some(Pending::Swap(_)) => 4,
            None => 0,
        };
        (k, self.q_beat)
    }
    /// HV-231: what a group's stretcher needs of the lane: its loop (buffer and length) and the output rate.
    pub(crate) fn raw_loop(&self) -> (&[[f32; 2]], usize) {
        (self.buf.as_slice(), self.len)
    }
    pub(crate) fn out_rate(&self) -> f64 {
        self.out_sr
    }
    /// HV-231: the loop's wet gain (the DRY/WET knob's wet side x GAIN x the MAIN knob's gain): what `tick_clocked` multiplies the loop's sound by.
    pub(crate) fn wet_gain(&self) -> f32 {
        let x = self.dry_wet.clamp(0.0, 1.0);
        (2.0 * x).min(1.0) * gain_of(self.gain_db) * self.out_gain
    }
    /// Frames of `size` beats at `bpm`.
    pub fn frames_for(size: u32, bpm: f64, sr: f32) -> usize {
        ((size as f64 * 60.0 / bpm.max(20.0)) * sr as f64).round().max(1.0) as usize
    }
    /// Record button. Empty: start the first pass, `size` beats of the Master Clock tempo at this instant (buffers
    /// made here), on the NEAREST beat of the clock when `quantise` is on: a press up to half a beat after it
    /// starts at once with the recording back-dated from the pre-roll, a press before it is Armed until the beat.
    /// Armed or Recording: cancelled, nothing is kept (Traktor has no early stop). Ready: overdub on / off (it is
    /// not quantised, starts at the playhead and goes on every pass until it is switched off).
    pub fn record_button(&mut self, bpm: f64, sr: f32) {
        self.echo_sr = sr as f64;
        match self.state {
            State::Empty => {
                self.has_kept = false;
                let n = Self::capacity_for(self.size, bpm, sr);
                for b in [&mut self.buf, &mut self.undo, &mut self.redo] {
                    if b.len() < n {
                        b.resize(n, [0.0; 2]);
                    }
                }
                self.want = Self::frames_for(self.size, bpm, sr);
                self.buf[..n].iter_mut().for_each(|v| *v = [0.0; 2]);
                self.pos = 0;
                self.len = 0;
                self.tail = 0;
                self.tail_pos = 0;
                self.since_start = 0;
                self.play_wanted = true;
                self.beats = self.size as f64;
                self.has_undo = false;
                self.has_redo = false;
                // Ext: the audio that belongs to the first beat comes back `rec_latency` late from the external
                // mixer: the first `lat` input frames are let go by, and playback still starts on the beat (the
                // last `lat` frames are recorded after it has started), as Traktor's Rec. Latency does
                let lat = if self.source == Source::Ext { (self.rec_latency.max(0.0) as f64 * sr as f64 / 1000.0).round() as usize } else { 0 };
                self.skip = lat;
                self.lead = lat;
                if self.quantise {
                    let near = (self.beat_now / QUANT_BEATS).round() * QUANT_BEATS;
                    self.rec_start = near;
                    self.anchor = near;
                    let phase = self.beat_now - near; // -0.5 .. +0.5 beat: positive = after the beat
                    if phase >= 0.0 {
                        // back-date: the recording starts `phase` beats in the past, from the pre-roll
                        let back = ((phase * 60.0 / bpm.max(20.0)) * sr as f64).round() as usize;
                        let back = back.min(self.pre.len().saturating_sub(1)).min(self.want);
                        let n = self.pre.len();
                        // the first `lat` frames of the Ext input are let go by
                        let drop = lat.min(back);
                        for k in drop..back {
                            self.buf[k - drop] = self.pre[(self.pre_w + n - (back - k)) % n];
                        }
                        self.pos = back - drop;
                        self.skip = lat - drop;
                        self.since_start = back;
                        self.state = State::Recording;
                    } else {
                        self.start_beat = near;
                        self.state = State::Armed;
                    }
                } else {
                    self.rec_start = self.beat_now;
                    self.anchor = self.beat_now;
                    self.state = State::Recording;
                }
            }
            State::Armed | State::Recording => {
                // the first pass is cancelled: nothing is kept
                self.state = State::Empty;
                self.skip = 0;
                self.pos = 0;
                self.len = 0;
                self.tail = 0;
                self.playing = false;
            }
            State::Ready => {
                if !self.overdub {
                    // the loop before this overdub is kept for Undo
                    self.undo[..self.len].copy_from_slice(&self.buf[..self.len]);
                    self.has_undo = true;
                    self.has_redo = false;
                    self.playing = true;
                    self.needs_align = true;
                    // an Ext overdub is written where the music was `rec_latency` ago (Traktor adds the latency skip
                    // to the overdub too); it starts at the playhead, not on a beat
                    self.ec.start_pass();
                    self.dub_fallback = false;
                    self.ov_lat = if self.source == Source::Ext { (self.rec_latency.max(0.0) as f64 * sr as f64 / 1000.0).round() as usize } else { 0 };
                }
                if self.overdub {
                    self.report_overdub();
                }
                self.overdub = !self.overdub;
            }
        }
    }
    /// The frame the loop put out (after the GAIN, the MAIN stage and the limiter): the level of its first full pass is kept.
    #[inline]
    pub fn note_output(&mut self, lp: [f32; 2]) {
        if !self.lvl_pending || self.state != State::Ready || !self.playing || self.len == 0 {
            return;
        }
        self.lvl_acc += (lp[0] * lp[0] + lp[1] * lp[1]) as f64 * 0.5;
        self.lvl_n += 1;
        if self.lvl_n >= self.len {
            self.lvl_play_db = (10.0 * (self.lvl_acc / self.lvl_n as f64).max(1e-12).log10()) as f32;
            self.lvl_seq = self.lvl_seq.wrapping_add(1);
            self.lvl_pending = false;
        }
    }
    /// The loop's timeline moves from one beat counter to another (the clock to a deck, a deck to the clock, deck to deck): every beat
    /// the loop keeps is shifted by `delta`, so the loop goes on from the same place with no jump.
    /// The beat the loop last ticked at (its own timeline: the source deck's or the Master Clock's).
    pub fn beat_now(&self) -> f64 {
        self.beat_now
    }

    pub fn rebase_to(&mut self, now: f64) {
        let d = now - self.beat_now;
        self.rebase(d);
    }
    pub fn rebase(&mut self, delta: f64) {
        self.anchor += delta;
        self.rec_start += delta;
        self.start_beat += delta;
        self.beat_now += delta;
    }
    /// An overdub ended: its numbers for the log and the notice.
    fn report_overdub(&mut self) {
        self.dub_erle_db = self.ec.echo_cancel_db();
        self.dub_no_echo = self.ec.no_echo();
        self.dub_rho = self.ec.rho();
        self.dub_return_db = self.ec.return_gain_db();
        self.dub_fell_back = self.dub_fallback;
        self.dub_seq = self.dub_seq.wrapping_add(1);
    }
    /// The first pass reached its length on the clock: the loop plays from the beat it started on.
    fn finish(&mut self) {
        self.lvl_pending = true;
        self.lvl_acc = 0.0;
        self.lvl_n = 0;
        self.generation += 1;
        self.len = self.want.max(1);
        self.anchor = self.rec_start;
        self.pos = 0;
        self.needs_align = true;
        self.state = State::Ready;
        self.playing = self.play_wanted;
        // the Ext latency frames that are still to come go into the end of the loop
        self.tail = self.len.saturating_sub(self.tail_pos);
    }
    /// Play / Pause. During the first pass it only says whether the loop starts by itself when it is ready (the
    /// loop is kept either way); on a ready loop it toggles playback (a restart is aligned to the clock) and
    /// ends an overdub.
    pub fn play_button(&mut self) {
        match self.state {
            State::Recording | State::Armed => self.play_wanted = !self.play_wanted,
            State::Ready => {
                self.playing = !self.playing;
                self.needs_align = true;
                if self.playing && self.free_phase {
                    self.anchor = self.beat_now;
                }
                if !self.playing {
                    self.overdub = false;
                }
            }
            State::Empty => {}
        }
    }
    /// HV-156: the Loop Deck's trigger (a key or a queue press): starts or stops this loop. `instant` does it at once (the loop joins at its place on
    /// the Master Clock, as the play button does); otherwise it is queued to the next whole beat of the clock (a second press before the beat
    /// takes the request back). Nothing on an empty loop.
    pub fn trigger(&mut self, instant: bool) {
        if self.state == State::Empty {
            return;
        }
        if instant {
            if matches!(self.pending, Some(Pending::Play(_))) {
                self.pending = None;
                self.pend = 0;
            }
            self.play_button();
        } else {
            match self.pending {
                Some(Pending::Play(_)) => {
                    self.pending = None;
                    self.pend = 0;
                }
                Some(Pending::Swap(_)) | Some(Pending::StartBar) => {}
                None => {
                    let want = !self.playing;
                    self.pending = Some(Pending::Play(want));
                    self.pend = if want { 1 } else { 2 };
                }
            }
        }
    }
    /// HV-156: a new loop for a loop that is playing: kept aside and swapped in on the next bar of the Master Clock. A swap that was already
    /// waiting is handed back (its buffers are freed off the audio thread).
    pub fn queue_swap(&mut self, l: Box<LoopLoad>) -> Option<Box<LoopLoad>> {
        self.pend = 3;
        match self.pending.replace(Pending::Swap(l)) {
            Some(Pending::Swap(old)) => Some(old),
            _ => None,
        }
    }
    /// A waiting request is dropped (a swap's buffers go to `retired`, not freed here).
    pub fn drop_pending(&mut self) {
        self.pend = 0;
        if let Some(Pending::Swap(b)) = self.pending.take() {
            if self.retired.is_none() {
                self.retired = Some(b);
            } else {
                std::mem::forget(b);
            }
        }
    }
    pub fn delete(&mut self) {
        if self.state == State::Ready && self.len > 1 {
            // the loop's audio stays where it is: UNDO brings it back exactly
            self.kept = KeptMeta { len: self.len, beats: self.beats, anchor: self.anchor, trim: (self.trim_s, self.trim_e), size: self.size, playing: self.playing, has_undo: self.has_undo, has_redo: self.has_redo };
            self.has_kept = true;
        }
        self.trim_s = 0;
        self.trim_e = 0;
        self.trim_blend = 0;
        self.trim_n = 0;
        self.drop_pending();
        self.lock_deck = -1;
        self.lock_lost = false;
        self.ec.reset();
        self.generation += 1;
        self.state = State::Empty;
        self.playing = false;
        self.overdub = false;
        self.len = 0;
        self.pos = 0;
        self.has_undo = false;
        self.has_redo = false;
    }
    /// Undo the last overdub, or redo it after an undo.
    pub fn undo_redo(&mut self) {
        self.generation += 1;
        if self.state != State::Ready {
            return;
        }
        self.overdub = false;
        let n = self.len;
        if self.has_undo {
            self.redo[..n].copy_from_slice(&self.buf[..n]);
            self.buf[..n].copy_from_slice(&self.undo[..n]);
            self.has_undo = false;
            self.has_redo = true;
        } else if self.has_redo {
            self.undo[..n].copy_from_slice(&self.buf[..n]);
            self.buf[..n].copy_from_slice(&self.redo[..n]);
            self.has_redo = false;
            self.has_undo = true;
        }
    }
    /// Frames the buffers hold now (a recording of up to this length needs no allocation).
    pub fn capacity(&self) -> usize {
        self.buf.len().min(self.undo.len()).min(self.redo.len())
    }
    /// Use larger buffers made off the audio thread (rt.rs): what is recorded is copied over and
    /// the old buffers are handed back, to be dropped off the audio thread.
    pub fn swap_buffers(&mut self, new: [Vec<[f32; 2]>; 3]) -> [Vec<[f32; 2]>; 3] {
        let [mut a, mut b, mut c] = new;
        for (n, o) in [(&mut a, &self.buf), (&mut b, &self.undo), (&mut c, &self.redo)] {
            let k = o.len().min(n.len());
            n[..k].copy_from_slice(&o[..k]);
        }
        [std::mem::replace(&mut self.buf, a), std::mem::replace(&mut self.undo, b), std::mem::replace(&mut self.redo, c)]
    }
    /// HV-114: a loop brought back from the loop store: its buffers (made off the audio thread, `len` frames of the
    /// loop in the first) replace the recorder's; the loop plays at once, `beats` long, its first frame on the
    /// nearest beat of the Master Clock (and on every `beats` after it), so it stays in time like a recorded
    /// one. The old buffers are handed back to be dropped off the audio thread.
    /// HV-156 (delete undo): UNDO on an empty row whose loop was deleted brings it back exactly: audio, length, anchor (so its place in the cycle), trims and
    /// overdub history. A loop that was playing starts again on the next bar (the row says "loading at next bar"); a stopped one comes back stopped at once.
    /// False when there is nothing to bring back.
    pub fn restore_kept(&mut self) -> bool {
        if !self.has_kept || self.state != State::Empty || self.kept.len < 2 || self.buf.len() < self.kept.len {
            return false;
        }
        let k = self.kept;
        self.len = k.len;
        self.want = k.len;
        self.beats = k.beats;
        self.anchor = k.anchor;
        self.size = k.size;
        self.trim_s = k.trim.0;
        self.trim_e = k.trim.1;
        self.trim_blend = 0;
        self.trim_n = 0;
        self.has_undo = k.has_undo;
        self.has_redo = k.has_redo;
        self.generation += 1;
        self.lvl_pending = true;
        self.lvl_acc = 0.0;
        self.lvl_n = 0;
        self.pos = 0;
        self.overdub = false;
        self.skip = 0;
        self.tail = 0;
        self.needs_align = true;
        self.play_wanted = false;
        self.playing = false;
        self.state = State::Ready;
        self.has_kept = false;
        if k.playing {
            self.pending = Some(Pending::StartBar);
            self.pend = 3;
        }
        true
    }
    /// The deleted loop's buffers are let go (the safety cap): they go out through `retired`, to be freed off the audio thread. False when there is nothing
    /// kept, or the way out is busy (try again).
    pub fn release_kept(&mut self) -> bool {
        if !self.has_kept || self.state != State::Empty || self.retired.is_some() {
            return false;
        }
        self.retired = Some(Box::new(LoopLoad { bufs: [std::mem::take(&mut self.buf), std::mem::take(&mut self.undo), std::mem::take(&mut self.redo)], len: 0, beats: 0.0, trim: (0, 0) }));
        self.has_kept = false;
        true
    }
    /// The anchor back on the bar grid (the loop's deck went to Beat Sync): its first beat on the nearest bar line.
    pub fn snap_anchor(&mut self) {
        self.anchor = (self.anchor / QUANT_BEATS).round() * QUANT_BEATS;
    }
    /// The most the two trims may add up to: the loop less the shortest audible part.
    pub fn trim_room(&self) -> u16 {
        ((self.beats * 16.0).round() as u16).saturating_sub(TRIM_MIN)
    }
    /// HV-156 (trim): set the trims (sixteenths of a beat), kept apart by at least a quarter beat of the loop; the change is blended over 8 ms and
    /// can be stepped back (the last `TRIM_HIST` changes). Nothing is allocated.
    pub fn set_trim(&mut self, s: u16, e: u16) {
        let room = self.trim_room();
        let s = s.min(room);
        let e = e.min(room - s);
        if (s, e) == (self.trim_s, self.trim_e) {
            return;
        }
        if self.trim_n == TRIM_HIST {
            self.trim_hist.copy_within(1.., 0);
            self.trim_n -= 1;
        }
        self.trim_hist[self.trim_n] = (self.trim_s, self.trim_e);
        self.trim_n += 1;
        self.trim_old = (self.trim_s, self.trim_e);
        self.trim_blend = ((XF_SECS * self.out_sr) as u32).max(1);
        self.trim_s = s;
        self.trim_e = e;
    }
    /// Step the trims back to what they were before the last change; false when there is nothing to step back to.
    pub fn trim_undo(&mut self) -> bool {
        if self.trim_n == 0 {
            return false;
        }
        self.trim_n -= 1;
        let (s, e) = self.trim_hist[self.trim_n];
        self.trim_old = (self.trim_s, self.trim_e);
        self.trim_blend = ((XF_SECS * self.out_sr) as u32).max(1);
        self.trim_s = s;
        self.trim_e = e;
        true
    }
    /// A loop's own trims (from the store) as it is loaded: no blend, no history.
    pub fn set_trim_raw(&mut self, t: (u16, u16)) {
        let room = self.trim_room();
        self.trim_s = t.0.min(room);
        self.trim_e = t.1.min(room - self.trim_s);
        self.trim_blend = 0;
        self.trim_n = 0;
    }
    /// The gain of the trims at frame `pos_f` of the loop: 0 inside a trimmed part, 1 between, a straight 8 ms ramp at each edge (inside the audible part).
    #[inline]
    pub(crate) fn trim_gain(t: (u16, u16), beats: f64, fpb: f64, fade: f64, pos_f: f64) -> f32 {
        if t == (0, 0) {
            return 1.0;
        }
        let a = t.0 as f64 / 16.0 * fpb;
        let b = (beats - t.1 as f64 / 16.0) * fpb;
        (((pos_f - a) / fade).min((b - pos_f) / fade)).clamp(0.0, 1.0) as f32
    }
    pub fn install(&mut self, bufs: [Vec<[f32; 2]>; 3], len: usize, beats: f64) -> [Vec<[f32; 2]>; 3] {
        let [a, b, c] = bufs;
        let old = [std::mem::replace(&mut self.buf, a), std::mem::replace(&mut self.undo, b), std::mem::replace(&mut self.redo, c)];
        self.len = len.min(self.buf.len()).max(1);
        self.want = self.len;
        self.generation += 1;
        self.beats = beats.max(1.0);
        self.anchor = (self.beat_now / QUANT_BEATS).round() * QUANT_BEATS;
        self.trim_s = 0;
        self.trim_e = 0;
        self.trim_blend = 0;
        self.trim_n = 0;
        self.has_kept = false;
        self.echo_sr = self.out_sr;
        self.lvl_pending = true;
        self.lvl_acc = 0.0;
        self.lvl_n = 0;
        self.pos = 0;
        self.overdub = false;
        self.has_undo = false;
        self.has_redo = false;
        self.skip = 0;
        self.tail = 0;
        self.needs_align = true;
        self.play_wanted = true;
        self.playing = true;
        self.state = State::Ready;
        old
    }
    /// HV-020: the recorded loop copied into `out` (its length set to the loop's, within its
    /// capacity: nothing is allocated).
    pub fn copy_loop(&self, out: &mut Vec<[f32; 2]>) {
        let n = if self.state == State::Ready { self.len.min(self.buf.len()).min(out.len()) } else { 0 };
        out[..n].copy_from_slice(&self.buf[..n]);
        out.truncate(n);
    }
    /// 0..1 through the loop (or through the recording).
    pub fn progress(&self) -> f32 {
        match self.state {
            State::Empty | State::Armed => 0.0,
            State::Recording => self.pos as f32 / self.want.max(1) as f32,
            State::Ready => self.pos as f32 / self.len.max(1) as f32,
        }
    }
    /// Seconds of the loop (for the display).
    pub fn seconds(&self, sr: f32) -> f32 {
        let n = if self.state == State::Recording { self.want } else { self.len };
        n as f32 / sr
    }

    /// The block `frames` long that starts at clock beat `beat0` (`beat_inc` beats a frame): when the loop plays and follows the
    /// tempo, its sound for the block is made here: read at the clock's speed (varispeed), then replaced by the key lock's
    /// stretched sound so the pitch stays; `tick_clocked` hands it out frame by frame. Does not allocate.
    pub fn prepare_block(&mut self, beat0: f64, beat_inc: f64, frames: usize, keylock: bool) {
        self.blk_on = false;
        self.blk_i = 0;
        self.blk_mix = false;
        let ready = self.follow_tempo && self.state == State::Ready && self.playing && self.len > 0 && frames <= self.blk.len();
        let target = if keylock { 1.0f32 } else { 0.0 };
        let Some(kl) = self.kl.as_mut() else { return };
        if !ready {
            kl.stop();
            self.kl_share = target;
            return;
        }
        // HV-230 stage 2: the Loop Deck's key lock is off and the fade to the plain speed change is over: nothing to stretch, `tick_clocked`
        // reads the loop at the clock's speed itself
        if target == 0.0 && self.kl_share <= 0.0 {
            kl.stop();
            return;
        }
        // a stretcher that is not running (the loop was at the clock's speed until now) is not started just to be faded out: the loop goes
        // to the plain speed change at once, with no burst of priming
        if target == 0.0 && !kl.is_warm() {
            self.kl_share = 0.0;
            return;
        }
        let fpb = self.len as f64 / self.beats.max(1.0);
        let speed = beat_inc * fpb;
        let (len, beats, anchor) = (self.len, self.beats.max(1.0), self.anchor);
        // the plain, resampled sound the stretched one will replace
        for k in 0..frames {
            let pos_f = (beat0 + beat_inc * k as f64 - anchor).rem_euclid(beats) * fpb;
            let i0 = (pos_f as usize).min(len - 1);
            let i1 = (i0 + 1) % len;
            let f = (pos_f - i0 as f64).clamp(0.0, 1.0) as f32;
            let (a, b) = (self.buf[i0], self.buf[i1]);
            self.blk[k] = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
        }
        let abs0 = (beat0 - anchor) * fpb;
        let src = LoopSrc { buf: &self.buf, len, sr: self.out_sr.round() as u32, id: self.generation };
        let want = (speed - 1.0).abs() > 0.0005;
        let block = crate::stretch::Block { track: &src, out_sr: self.out_sr, pos0: abs0, pos1: abs0 + speed * frames as f64, speed, key: 0.0, want, lp: crate::stretch::LoopSpan { on: true, start: 0.0, end: len as f64 } };
        kl.process(&block, &mut self.blk[..frames]);
        self.blk_on = true;
        // the equal-power crossfade between the plain speed change and the stretched sound, over `KL_FADE_SECS`, when the switch moved
        let step = frames as f32 / (KL_FADE_SECS * self.out_sr as f32).max(1.0);
        let p0 = self.kl_share;
        let p1 = if p0 < target { (p0 + step).min(target) } else { (p0 - step).max(target) };
        if p0 < 1.0 || p1 < 1.0 {
            self.blk_p = p0;
            self.blk_dp = (p1 - p0) / frames as f32;
            self.blk_mix = true;
        }
        self.kl_share = p1;
    }

    /// HV-230 stage 2: this loop would run a key lock stretcher at the speed `beat_inc` (beats a frame) gives it (the count limit's measure).
    pub fn would_stretch(&self, beat_inc: f64) -> bool {
        let fpb = self.len as f64 / self.beats.max(1.0);
        self.follow_tempo && self.state == State::Ready && self.playing && self.len > 0 && (beat_inc * fpb - 1.0).abs() > 0.0005
    }

    /// One frame on the Master Clock: `beat` is the clock's beat at this frame. The first pass starts on the
    /// nearest beat (see `record_button`), lasts `size` beats of the tempo at the press, and the loop is then read
    /// from the clock: the position is the beats since the anchor, wrapped, at the frames per beat it was
    /// recorded with, so it starts and restarts on the beat. With `follow_tempo` it is read at the clock's own
    /// speed (varispeed); without, at the recorded speed from the beat it started on.
    #[inline]
    pub fn tick_clocked(&mut self, input: [f32; 2], main: [f32; 2], beat: f64) -> [f32; 2] {
        if self.pending.is_some() {
            let beat_passed = beat.floor() > self.q_beat.floor();
            let bar_passed = (beat / 4.0).floor() > (self.q_beat / 4.0).floor();
            match &self.pending {
                Some(Pending::Play(want)) if beat_passed => {
                    let want = *want;
                    self.pending = None;
                    self.pend = 0;
                    if self.playing != want {
                        self.play_button();
                    }
                }
                Some(Pending::StartBar) if bar_passed => {
                    self.pending = None;
                    self.pend = 0;
                    if !self.playing {
                        self.play_button();
                    }
                }
                Some(Pending::Swap(_)) if bar_passed => {
                    if let Some(Pending::Swap(mut b)) = self.pending.take() {
                        self.pend = 0;
                        // the old loop's next few ms are read ahead (plain, resampled) and faded out under the new loop's first frames
                        self.xf_len = 0;
                        self.xf_n = 0;
                        if self.state == State::Ready && self.playing && self.len > 0 {
                            let n = ((XF_SECS * self.out_sr) as usize).clamp(8, XF_MAX);
                            let inc = (beat - self.q_beat).max(0.0);
                            let fpb = self.len as f64 / self.beats.max(1.0);
                            for j in 0..n {
                                let pos_f = if self.follow_tempo {
                                    (beat + inc * j as f64 - self.anchor).rem_euclid(self.beats.max(1.0)) * fpb
                                } else {
                                    (self.free_pos + j as f64) % self.len as f64
                                };
                                let i0 = (pos_f as usize).min(self.len - 1);
                                let i1 = (i0 + 1) % self.len;
                                let f = (pos_f - i0 as f64).clamp(0.0, 1.0) as f32;
                                let (a, c) = (self.buf[i0], self.buf[i1]);
                                self.xf_tail[j] = [a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f];
                            }
                            self.xf_len = n;
                        }
                        let bufs = std::mem::take(&mut b.bufs);
                        b.bufs = self.install(bufs, b.len, b.beats);
                        self.set_trim_raw(b.trim);
                        b.len = 0;
                        self.lock_deck = -1;
                        if self.retired.is_none() {
                            self.retired = Some(b);
                        } else {
                            std::mem::forget(b);
                        }
                    }
                }
                _ => {}
            }
        }
        self.q_beat = beat;
        self.beat_now = beat;
        if !self.pre.is_empty() {
            let n = self.pre.len();
            self.pre[self.pre_w] = input;
            self.pre_w = (self.pre_w + 1) % n;
        }
        if self.state == State::Armed && beat >= self.start_beat {
            self.state = State::Recording;
            self.since_start = 0;
        }
        match self.state {
            State::Empty | State::Armed => main,
            State::Recording => {
                self.since_start += 1;
                if self.skip > 0 {
                    self.skip -= 1;
                } else if self.pos < self.buf.len() && self.pos < self.want {
                    self.buf[self.pos] = input;
                    self.pos += 1;
                }
                if self.since_start >= self.want {
                    // the length is reached: the loop plays from the beat it started on; the frames the Ext latency
                    // delayed are still to be recorded
                    self.tail_pos = self.pos;
                    self.finish();
                }
                main
            }
            State::Ready => {
                if self.tail > 0 && self.tail_pos < self.len && self.tail_pos < self.buf.len() {
                    self.buf[self.tail_pos] = input;
                    self.tail_pos += 1;
                    self.tail -= 1;
                }
                if !self.playing || self.len == 0 {
                    return main;
                }
                let fpb = self.len as f64 / self.beats.max(1.0);
                let by_clock = (beat - self.anchor).rem_euclid(self.beats.max(1.0)) * fpb;
                let pos_f = if self.follow_tempo {
                    by_clock
                } else {
                    // at the recorded speed: aligned to the clock when it starts or restarts, then free-running
                    if self.needs_align {
                        self.free_pos = by_clock;
                        self.needs_align = false;
                    }
                    let p = self.free_pos;
                    self.free_pos = (self.free_pos + 1.0) % self.len as f64;
                    p
                };
                let i0 = (pos_f as usize).min(self.len - 1);
                let i1 = (i0 + 1) % self.len;
                let fr = (pos_f - i0 as f64).clamp(0.0, 1.0) as f32;
                let (a, b) = (self.buf[i0], self.buf[i1]);
                let mut v = [a[0] + (b[0] - a[0]) * fr, a[1] + (b[1] - a[1]) * fr];
                if self.blk_on && self.blk_i < self.blk.len() {
                    // the key-locked sound of this block
                    let s = self.blk[self.blk_i];
                    if self.blk_mix {
                        // HV-230 stage 2: the switch is moving: the plain speed change (v) and the stretched sound, equal power
                        let p = (self.blk_p + self.blk_dp * self.blk_i as f32).clamp(0.0, 1.0);
                        let (sn, cs) = (p * std::f32::consts::FRAC_PI_2).sin_cos();
                        v = [v[0] * cs + s[0] * sn, v[1] * cs + s[1] * sn];
                    } else {
                        v = s;
                    }
                    self.blk_i += 1;
                }
                if self.plain_w != 1.0 {
                    // HV-231: a shared stretcher carries part (or all) of this loop's sound: only what is left of the plain one is heard here
                    v = [v[0] * self.plain_w, v[1] * self.plain_w];
                }
                if self.trim_s != 0 || self.trim_e != 0 || self.trim_blend > 0 {
                    // HV-156 (trim): the trimmed parts play as silence, with a straight 8 ms ramp at each edge; a change of trim blends old into new over 8 ms
                    let fade = (XF_SECS * self.out_sr).max(1.0);
                    let new = Self::trim_gain((self.trim_s, self.trim_e), self.beats, fpb, fade, pos_f);
                    let g = if self.trim_blend > 0 {
                        let b = 1.0 - self.trim_blend as f32 / (fade as f32).max(1.0);
                        self.trim_blend -= 1;
                        Self::trim_gain(self.trim_old, self.beats, fpb, fade, pos_f) * (1.0 - b) + new * b
                    } else {
                        new
                    };
                    v = [v[0] * g, v[1] * g];
                }
                if self.xf_n < self.xf_len {
                    // equal power: the new loop in, the old loop's tail out
                    let t = (self.xf_n as f32 + 0.5) / self.xf_len as f32 * std::f32::consts::FRAC_PI_2;
                    let (fi, fo) = (t.sin(), t.cos());
                    let o = self.xf_tail[self.xf_n];
                    v = [v[0] * fi + o[0] * fo, v[1] * fi + o[1] * fo];
                    self.xf_n += 1;
                }
                let x = self.dry_wet.clamp(0.0, 1.0);
                let (dry, wet) = ((2.0 * (1.0 - x)).min(1.0), (2.0 * x).min(1.0) * gain_of(self.gain_db) * self.out_gain);
                let out = [main[0] * dry + v[0] * wet, main[1] * dry + v[1] * wet];
                let mut input = input;
                if self.source == Source::Ext {
                    // what the loop played `rec_latency` ago has come back through the external mixer, filtered by it:
                    // the canceller takes it out of the input (and tells whether it could)
                    let d = (self.rec_latency.max(0.0) as f64 * self.echo_sr / 1000.0).round() as usize;
                    let e = self.ec.process(input, [v[0] * wet, v[1] * wet], d, self.echo_sr as f32);
                    if self.overdub {
                        let locked = self.ec.locked();
                        if self.dub_from_main || !locked {
                            // never double the loop: this overdub takes the decks' own mix before the loop instead
                            input = self.alt_in;
                            self.dub_fallback = !self.dub_from_main;
                        } else if !self.ec.no_echo() {
                            input = e;
                        } // no echo at all: the input is used as it is
                    }
                }
                if self.overdub {
                    let keep = overdub_keep(self.decay);
                    let w = (i0 + self.len - self.ov_lat % self.len) % self.len;
                    let o = self.buf[w];
                    self.buf[w] = [o[0] * keep + input[0], o[1] * keep + input[1]];
                }
                self.pos = i0;
                out
            }
        }
    }

    /// One frame: `input` is the chosen source, `main` the main mix. Returns the main mix with
    /// the loop added.
    #[inline]
    pub fn tick(&mut self, input: [f32; 2], main: [f32; 2]) -> [f32; 2] {
        match self.state {
            State::Empty | State::Armed => main,
            State::Recording => {
                if self.skip > 0 {
                    // the Ext input's first frames are the audio from before the loop's start
                    self.skip -= 1;
                    return main;
                }
                if self.pos < self.want && self.pos < self.buf.len() {
                    self.buf[self.pos] = input;
                    self.pos += 1;
                }
                if self.pos >= self.want {
                    // the size is reached: play the loop back
                    self.len = self.want;
                    self.pos = self.lead % self.len.max(1);
                    self.state = State::Ready;
                    self.playing = true;
                }
                main
            }
            State::Ready => {
                if !self.playing || self.len == 0 {
                    return main;
                }
                let i = self.pos.min(self.len - 1);
                let v = self.buf[i];
                if self.overdub {
                    let keep = overdub_keep(self.decay);
                    self.buf[i] = [v[0] * keep + input[0], v[1] * keep + input[1]];
                }
                self.pos = (self.pos + 1) % self.len;
                let x = self.dry_wet.clamp(0.0, 1.0);
                let (dry, wet) = ((2.0 * (1.0 - x)).min(1.0), (2.0 * x).min(1.0));
                [main[0] * dry + v[0] * wet, main[1] * dry + v[1] * wet]
            }
        }
    }
    #[cfg(test)]
    pub fn pos_for_test(&self) -> usize {
        self.pos
    }
    #[cfg(test)]
    pub fn sum(&self) -> f64 {
        self.buf[..self.len].iter().map(|v| (v[0].abs() + v[1].abs()) as f64).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    /// HV-156 (5): the trigger of a loop: INSTANT starts or stops it at once; the other waits for the next whole beat of the Master Clock; a
    /// second press before the beat takes the request back; an empty loop does nothing.
    #[test]
    fn a_trigger_starts_or_stops_a_loop_on_the_beat_or_at_once() {
        let sr = 1000.0f32;
        let mut l = LoopRec::clocked_for(sr);
        let mut empty = LoopRec::clocked_for(sr);
        empty.trigger(true);
        empty.trigger(false);
        assert!(!empty.playing && empty.pend == 0, "an empty loop ignores it");
        let bufs = [vec![[0.5f32; 2]; 4100], vec![[0.0; 2]; 4100], vec![[0.0; 2]; 4100]];
        let _ = l.install(bufs, 4000, 4.0);
        assert!(l.state == State::Ready && l.playing);
        let step = 0.001; // beats per frame
        let mut beat = 0.30;
        let mut run = |l: &mut LoopRec, to: f64, beat: &mut f64| {
            while *beat < to {
                l.tick_clocked([0.0; 2], [0.0; 2], *beat);
                *beat += step;
            }
        };
        // on the beat: nothing happens until the beat 1.0 passes
        l.trigger(false);
        run(&mut l, 0.99, &mut beat);
        assert!(l.playing, "still playing before the beat");
        run(&mut l, 1.02, &mut beat);
        assert!(!l.playing && l.pend == 0, "stopped on the beat");
        // instant: at once, with no tick in between
        l.trigger(true);
        assert!(l.playing, "started at once");
        l.trigger(true);
        assert!(!l.playing, "stopped at once");
        // queued to start, taken back before the beat: it stays stopped
        l.trigger(false);
        l.trigger(false);
        run(&mut l, 2.05, &mut beat);
        assert!(!l.playing, "the request was taken back");
        // queued to start on the beat 3
        l.trigger(false);
        run(&mut l, 2.99, &mut beat);
        assert!(!l.playing);
        run(&mut l, 3.02, &mut beat);
        assert!(l.playing, "started on the beat");
    }

    /// HV-156 (V1+ REQ, pending): a new loop for a PLAYING loop waits for the next BAR (4 beats) of the clock: the old loop plays on until
    /// then, the new one takes over exactly there with no gap, a second request replaces the first (its buffers handed back), and the old
    /// buffers come out through `retired`; a start or stop queued for the beat is not touched by it.
    #[test]
    fn a_new_loop_for_a_playing_loop_swaps_in_on_the_next_bar_and_nothing_is_allocated_by_it() {
        let sr = 1000.0f32;
        let mut l = LoopRec::clocked_for(sr);
        l.dry_wet = 1.0;
        l.follow_tempo = false;
        let make = |v: f32| Box::new(LoopLoad { bufs: [vec![[v; 2]; 4100], vec![[0.0; 2]; 4100], vec![[0.0; 2]; 4100]], len: 4000, beats: 4.0, trim: (0, 0) });
        let first = make(0.5);
        let _ = l.install(first.bufs, 4000, 4.0);
        assert!(l.playing);
        let step = 0.001;
        let mut beat = 0.30;
        let mut out: Vec<(f64, f32)> = Vec::new();
        let mut run = |l: &mut LoopRec, to: f64, beat: &mut f64| {
            while *beat < to {
                let y = l.tick_clocked([0.0; 2], [0.0; 2], *beat);
                out.push((*beat, y[0]));
                *beat += step;
            }
        };
        run(&mut l, 1.30, &mut beat);
        assert!(l.queue_swap(make(0.25)).is_none() && l.pend == 3);
        // a second request before the bar replaces the first: the first one's buffers come back
        let back = l.queue_swap(make(0.125)).expect("the first request is handed back");
        assert_eq!(back.len, 4000);
        run(&mut l, 3.99, &mut beat);
        assert!(l.pend == 3 && l.retired.is_none(), "not before the bar");
        run(&mut l, 5.0, &mut beat);
        assert!(l.pend == 0 && l.retired.is_some(), "swapped at the bar, the old buffers are out");
        let at = |t: f64| out.iter().min_by(|a, b| (a.0 - t).abs().partial_cmp(&(b.0 - t).abs()).unwrap()).unwrap().1;
        assert!((at(3.9) - 0.5).abs() < 0.02, "the old loop plays on until the bar: {}", at(3.9));
        assert!((at(4.1) - 0.125).abs() < 0.02, "the new loop (the second request) plays from the bar: {}", at(4.1));
        assert!(out.iter().filter(|(b, _)| *b > 1.3).all(|(_, y)| *y > 0.05), "no gap across the swap");
        // a queued start/stop is its own request and is not the swap
        l.trigger(false);
        assert_eq!(l.pend, 2, "a stop waits for the beat");
    }
    /// HV-156: the bar swap is a short equal-power crossfade (8 ms): no gap, no step at the swap, and a constant tone of the old loop meets
    /// the new one with every frame's change small; a hard cut would jump by the whole difference at one frame.
    #[test]
    fn the_bar_swap_is_an_equal_power_crossfade_with_no_gap_and_no_step() {
        let sr = 48000.0f32;
        let mut l = LoopRec::clocked_for(sr);
        l.out_sr = sr as f64;
        l.dry_wet = 1.0;
        l.follow_tempo = true;
        let n = 96000; // 4 beats of 0.5 s
        let ramp = |v: f32| Box::new(LoopLoad { bufs: [vec![[v; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]], len: n, beats: 4.0, trim: (0, 0) });
        let first = ramp(0.8);
        let _ = l.install(first.bufs, n, 4.0);
        let inc = 2.0 / sr as f64; // 120 BPM: two beats a second
        let mut beat = 0.5;
        let mut ys: Vec<f32> = Vec::new();
        let mut swap_at = None;
        while beat < 5.0 {
            if beat >= 2.0 && l.pend == 0 && swap_at.is_none() {
                assert!(l.queue_swap(ramp(0.2)).is_none());
                swap_at = Some(ys.len());
            }
            let y = l.tick_clocked([0.0; 2], [0.0; 2], beat);
            ys.push(y[0]);
            beat += inc;
        }
        let i = ys.iter().position(|&y| (y - 0.2).abs() < 1e-3).expect("the new loop plays");
        let from = i.saturating_sub(40);
        let worst = ys[from..i + 40].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.02, "no step at the swap: the largest change between frames is {worst} (a hard cut would be 0.6)");
        assert!(ys[from..i + 40].iter().all(|&y| y > 0.15), "no gap through the swap");
        // it takes about 8 ms (384 frames), not an instant and not long
        let first_change = ys.iter().position(|&y| (y - 0.8).abs() > 1e-3).unwrap();
        assert!((300..450).contains(&(i - first_change)), "the fade lasts {} frames", i - first_change);
        // equal power: partway through, old and new add as squares to the same power
        let mid = ys[first_change + 192];
        assert!(mid > 0.2 && mid < 0.9);
    }
    #[test]
    fn record_overdub_undo_redo() {
        let sr = 1000.0;
        let mut l = LoopRec::default();
        l.size = 4;
        l.decay = 0.0; // the overdub keeps the whole take (the default is 10 %)
        l.record_button(120.0, sr); // 4 beats at 120 BPM = 2 s = 2000 frames
        assert_eq!(l.state, State::Recording);
        for _ in 0..2000 {
            l.tick([0.5, 0.5], [0.0; 2]);
        }
        assert_eq!(l.state, State::Ready);
        assert_eq!(l.len, 2000);
        assert!(l.playing);
        let first = l.sum();
        assert!((first - 2000.0).abs() < 1e-6);
        // playback is heard in the main mix
        let y = l.tick([0.0; 2], [0.0; 2]);
        assert!((y[0] - 0.5).abs() < 1e-6);
        // overdub one pass
        l.record_button(120.0, sr);
        assert!(l.overdub && l.has_undo);
        for _ in 0..2000 {
            l.tick([0.25, 0.25], [0.0; 2]);
        }
        l.record_button(120.0, sr);
        let dubbed = l.sum();
        assert!((dubbed - 3000.0).abs() < 1e-3, "{dubbed}");
        l.undo_redo();
        assert!((l.sum() - first).abs() < 1e-6, "undo");
        l.undo_redo();
        assert!((l.sum() - dubbed).abs() < 1e-6, "redo");
        // LoopDecay fades the old take while overdubbing
        l.decay = 50.0; // fades half
        l.record_button(120.0, sr);
        for _ in 0..2000 {
            l.tick([0.0; 2], [0.0; 2]);
        }
        assert!((l.sum() - dubbed * 0.5).abs() < 1e-3);
        l.delete();
        assert_eq!(l.state, State::Empty);
        assert_eq!(l.tick([1.0; 2], [0.3; 2]), [0.3; 2]);
    }
    /// Records `n` frames of a constant `v` into an Empty recorder and waits for the loop.
    fn take(l: &mut LoopRec, v: f32) {
        l.record_button(120.0, 1000.0);
        for _ in 0..2100 {
            l.tick([v, v], [0.0; 2]);
        }
        assert_eq!(l.state, State::Ready);
    }
    #[test]
    fn a_new_loop_after_del_does_not_contain_the_old_one() {
        // the user's sequence (rc.60): record -> play -> overdub on and off -> DEL -> record a NEW loop
        let mut l = LoopRec::default();
        l.size = 4;
        take(&mut l, 0.5);
        for _ in 0..500 {
            l.tick([0.0; 2], [0.0; 2]);
        }
        l.record_button(120.0, 1000.0); // overdub on
        assert!(l.overdub);
        for _ in 0..700 {
            l.tick([0.2, 0.2], [0.0; 2]);
        }
        l.record_button(120.0, 1000.0); // Record again: overdub off
        assert!(!l.overdub, "Record on a ready loop ends the overdub");
        for _ in 0..3000 {
            l.tick([0.9, 0.9], [0.0; 2]);
        }
        assert!(l.buf[..l.len].iter().all(|v| v[0] < 1.0), "nothing was added after the overdub ended: {}", l.buf[100][0]);
        l.delete();
        assert_eq!((l.state, l.overdub, l.playing, l.len), (State::Empty, false, false, 0));
        take(&mut l, 0.1);
        assert!(l.buf[..l.len].iter().all(|v| (v[0] - 0.1).abs() < 1e-6), "the new loop is only the new take");
        assert!(!l.overdub && !l.has_undo, "a new loop starts clean");
        // DEL while an overdub is on also gives an empty recorder with no overdub left behind
        l.record_button(120.0, 1000.0);
        assert!(l.overdub);
        l.delete();
        assert_eq!((l.state, l.overdub), (State::Empty, false));
        take(&mut l, 0.3);
        assert!(l.buf[..l.len].iter().all(|v| (v[0] - 0.3).abs() < 1e-6));
    }
    #[test]
    fn a_loop_brought_back_from_the_list_can_be_cleared_and_replaced() {
        let mut l = LoopRec::default();
        l.size = 4;
        let n = 2000;
        l.install([vec![[0.7, 0.7]; n], vec![[0.0; 2]; n], vec![[0.0; 2]; n]], n, 4.0);
        assert!(l.state == State::Ready && l.playing && !l.overdub);
        l.record_button(120.0, 1000.0); // the user presses Record on it: overdub
        assert!(l.overdub);
        l.delete();
        assert_eq!((l.state, l.overdub), (State::Empty, false));
        take(&mut l, 0.2);
        assert!(l.buf[..l.len].iter().all(|v| (v[0] - 0.2).abs() < 1e-6), "the new take replaced the stored loop");
    }
    #[test]
    fn the_overdub_decay_fades_the_old_take_by_that_percent() {
        // HV-110: keep = 1 - decay/100 (the default 10 % keeps 90 %)
        for (decay, keep) in [(0.0, 1.0), (10.0, 0.9), (50.0, 0.5), (100.0, 0.0)] {
            assert!((overdub_keep(decay) - keep).abs() < 1e-6, "{decay}");
            let mut l = LoopRec::default();
            l.buf = vec![[1.0, 1.0]; 4];
            l.len = 4;
            l.state = State::Ready;
            l.playing = true;
            l.overdub = true;
            l.decay = decay;
            l.tick([0.0; 2], [0.0; 2]);
            assert!((l.buf[0][0] - keep).abs() < 1e-6, "{decay}");
        }
        assert_eq!(overdub_keep(LEGACY_DECAY), 1.0);
        assert_eq!(LoopRec::default().decay, 10.0);
    }
    #[test]
    fn the_ext_recording_is_aligned_by_the_recording_latency() {
        // HV-079: the external mixer sends the audio back `rec_latency` late, so the recording
        // starts that late and the loop plays from that far in: what is heard at the end of the
        // recording is what belongs to that beat position
        let sr = 1000.0;
        let n = 2000usize; // 4 beats at 120 BPM
        let lat = 10usize;
        let sig = |t: usize| (t % n) as f32 / n as f32; // the music at beat time t
        let mut l = LoopRec::default();
        l.size = 4;
        l.source = Source::Ext;
        l.rec_latency = lat as f32; // ms at 1000 Hz = frames
        l.record_button(120.0, sr);
        assert_eq!(l.state, State::Recording);
        let mut wall = 0usize;
        // wall time k carries the signal of beat time k - lat (silence before 0)
        while l.state == State::Recording {
            let v = if wall >= lat { sig(wall - lat) } else { 0.0 };
            l.tick([v, v], [0.0; 2]);
            wall += 1;
        }
        assert_eq!(wall, n + lat, "recording took the latency extra");
        assert_eq!(l.len, n);
        assert_eq!(l.pos_for_test(), lat, "playback starts `lat` frames in");
        // the next frame (beat time n + lat) plays the signal of that beat position
        let y = l.tick([0.0; 2], [0.0; 2]);
        assert!((y[0] - sig(n + lat)).abs() < 1e-6, "heard {} wanted {}", y[0], sig(n + lat));
        // other sources are unaffected
        let mut m = LoopRec::default();
        m.size = 4;
        m.source = Source::Main;
        m.rec_latency = 50.0;
        m.record_button(120.0, sr);
        for _ in 0..n {
            m.tick([0.5; 2], [0.0; 2]);
        }
        assert_eq!(m.state, State::Ready);
        assert_eq!(m.pos_for_test(), 0);
    }

    // ---- HV-079: the Loop Recorder on the Master Clock (the trace of Traktor's LoopRecorder) ------------

    /// 120 BPM at 1000 Hz: 0.002 beats per frame, 500 frames per beat.
    const BPF: f64 = 0.002;

    /// Runs `n` frames from `beat`, the input being `f(beat)`; returns the last output.
    fn run(l: &mut LoopRec, beat: &mut f64, n: usize, bpf: f64, f: impl Fn(f64) -> f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        for _ in 0..n {
            let v = f(*beat);
            out = l.tick_clocked([v, v], [0.0; 2], *beat);
            *beat += bpf;
        }
        out
    }

    /// The music: a ramp that tells where in the beat grid a frame is (the input of every test below).
    fn music(b: f64) -> f32 {
        (b.rem_euclid(64.0) / 64.0) as f32
    }

    /// A recorder running on the clock up to `beat`, with `music` as the input.
    fn running_to(beat: f64) -> (LoopRec, f64) {
        let mut l = LoopRec::clocked();
        l.size = 4;
        l.dry_wet = 1.0;
        let mut b = 0.0;
        let n = ((beat / BPF).round()) as usize;
        run(&mut l, &mut b, n, BPF, music);
        (l, b)
    }

    #[test]
    fn a_press_just_before_a_beat_waits_for_it() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        assert_eq!(l.state, State::Armed, "0.3 beats before beat 6");
        // until beat 6 it is armed; the first frame recorded is the one at beat 6
        run(&mut l, &mut beat, 140, BPF, music);
        assert_eq!(l.state, State::Armed, "beat {beat}");
        run(&mut l, &mut beat, 30, BPF, music);
        assert_eq!(l.state, State::Recording);
        assert!((l.buf[0][0] - music(6.0)).abs() < 0.001, "the loop starts on beat 6: {} against {}", l.buf[0][0], music(6.0));
    }

    #[test]
    fn a_press_just_after_a_beat_is_back_dated_to_it() {
        let (mut l, mut beat) = running_to(5.3);
        l.record_button(120.0, 1000.0);
        assert_eq!(l.state, State::Recording, "it starts at once: the beat is behind");
        // the recording holds the 0.3 beats (150 frames) that were already played, from the pre-roll
        assert!((l.pos as i64 - 150).abs() <= 1, "{}", l.pos);
        assert!((l.buf[0][0] - music(5.0)).abs() < 0.001, "the loop starts on beat 5: {} against {}", l.buf[0][0], music(5.0));
        // it ends 4 beats after beat 5, whatever the press
        run(&mut l, &mut beat, 2000, BPF, music);
        assert_eq!(l.state, State::Ready);
        assert_eq!(l.len, 2000);
        // and the loop's first frame plays at beat 9 (5 + 4): at beat 9.5 it plays what was recorded at 5.5
        let n = ((9.5 - beat) / BPF).round() as usize;
        let out = run(&mut l, &mut beat, n, BPF, |_| 0.0);
        assert!((out[0] - music(5.5)).abs() < 0.01, "{} against {}", out[0], music(5.5));
    }

    #[test]
    fn record_pressed_during_the_first_pass_cancels_and_keeps_nothing() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 400, BPF, music);
        assert_eq!(l.state, State::Recording);
        l.record_button(120.0, 1000.0);
        assert_eq!(l.state, State::Empty, "no early stop, no short loop");
        assert_eq!(l.len, 0);
        assert!(!l.playing);
        // and while armed it cancels too
        let (mut l, _) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        assert_eq!(l.state, State::Armed);
        l.record_button(120.0, 1000.0);
        assert_eq!(l.state, State::Empty);
    }

    #[test]
    fn pause_during_the_first_pass_keeps_the_loop_but_it_does_not_start_by_itself() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 400, BPF, music);
        l.play_button();
        run(&mut l, &mut beat, 1800, BPF, music);
        assert_eq!(l.state, State::Ready, "the loop is kept");
        assert!(!l.playing, "but not playing");
        l.play_button();
        assert!(l.playing);
    }

    #[test]
    fn the_overdub_is_off_after_the_first_pass_and_goes_on_every_pass_until_it_is_switched_off() {
        let (mut l, mut beat) = running_to(5.7);
        l.decay = 0.0;
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2200, BPF, |_| 0.5);
        assert_eq!(l.state, State::Ready);
        assert!(!l.overdub, "off by default");
        assert!(l.playing, "the first pass plays by itself");
        l.record_button(120.0, 1000.0);
        assert!(l.overdub);
        // three passes: it still records (each adds 0.1), nothing ends it
        run(&mut l, &mut beat, 3 * 2000, BPF, |_| 0.1);
        assert!(l.overdub);
        let mid = l.buf[1000][0];
        assert!((mid - (0.5 + 3.0 * 0.1)).abs() < 0.02, "three passes added: {mid}");
        l.record_button(120.0, 1000.0);
        assert!(!l.overdub, "Record again switches it off");
        // Play/Pause and Undo end it too
        l.record_button(120.0, 1000.0);
        l.play_button();
        assert!(!l.overdub);
        l.play_button();
        l.record_button(120.0, 1000.0);
        l.undo_redo();
        assert!(!l.overdub);
    }

    #[test]
    fn the_loop_is_read_from_the_clock_so_it_starts_and_restarts_on_the_beat() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2200, BPF, music);
        assert_eq!(l.state, State::Ready);
        // beat 6 is the loop's first frame: at beat 6 + 4k + x it plays what was recorded at 6 + x
        for target in [10.0, 11.0, 12.5, 15.25, 41.75] {
            let n = ((target - beat) / BPF).round() as usize;
            run(&mut l, &mut beat, n, BPF, |_| 0.0);
            let out = l.tick_clocked([0.0; 2], [0.0; 2], target);
            let want = music(6.0 + (target - 6.0).rem_euclid(4.0));
            assert!((out[0] - want).abs() < 0.01, "at beat {target}: {} against {want}", out[0]);
        }
        // paused and started again much later, it is aligned to the clock, not restarting from its first frame
        l.play_button();
        l.play_button();
        let out = l.tick_clocked([0.0; 2], [0.0; 2], 77.5);
        assert!((out[0] - music(6.0 + (77.5f64 - 6.0).rem_euclid(4.0))).abs() < 0.01, "{}", out[0]);
    }

    #[test]
    fn the_loop_keeps_its_recorded_speed_unless_the_tempo_following_is_on() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2200, BPF, music);
        // the master slows to 60 BPM: with the default the loop keeps its 2000 frames
        l.follow_tempo = false;
        l.play_button();
        l.play_button(); // restarted: aligned to the clock at beat 30.5
        let (mut b, mut frames, mut last) = (30.5, 0usize, 0.0f32);
        let first = l.tick_clocked([0.0; 2], [0.0; 2], b)[0];
        for _ in 0..2100 {
            b += 0.001;
            let out = l.tick_clocked([0.0; 2], [0.0; 2], b);
            if out[0] < last - 0.02 {
                break;
            }
            last = out[0];
            frames += 1;
        }
        let _ = first;
        // at beat 30.5 the loop is half a beat in (250 frames of 2000): it wraps after the 1750 frames left, not by the clock
        assert!((frames as i64 - 1750).abs() <= 5, "{frames}");
        // with the following on it is read at the clock's speed: 4000 frames for the loop at 60 BPM
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2200, BPF, music);
        l.follow_tempo = true;
        let (mut b, mut n) = (10.0, 0usize);
        let mut prev = l.tick_clocked([0.0; 2], [0.0; 2], b)[0];
        loop {
            b += 0.001;
            let out = l.tick_clocked([0.0; 2], [0.0; 2], b);
            n += 1;
            if out[0] < prev - 0.02 || n > 4100 {
                break;
            }
            prev = out[0];
        }
        assert!((n as i64 - 4000).abs() <= 3, "4 beats at 60 BPM are 4000 frames: {n}");
    }

    #[test]
    fn in_external_the_loop_starts_on_the_beat_and_the_latency_is_recorded_after_it_has_started() {
        // the mixer returns the music 10 frames late; Rec. Latency 10 ms at 1000 Hz = 10 frames
        let mut l = LoopRec::clocked();
        l.size = 4;
        l.dry_wet = 1.0;
        l.source = Source::Ext;
        l.rec_latency = 10.0;
        let mut beat = 0.0;
        // the input at a frame is the music of 10 frames earlier
        let late = |b: f64| music(b - 10.0 * BPF);
        run(&mut l, &mut beat, 2850, BPF, late); // to beat 5.7
        l.record_button(120.0, 1000.0);
        // Armed until beat 6; the loop is 2000 frames and starts playing on beat 10, while the last 10 frames
        // of the (late) input are still being recorded
        run(&mut l, &mut beat, 150 + 2000 + 3, BPF, late);
        assert_eq!(l.state, State::Ready, "playing from beat 10");
        assert!(l.tail > 0 && l.tail <= 10, "the latency frames are still coming in: {}", l.tail);
        run(&mut l, &mut beat, 20, BPF, late);
        assert_eq!(l.tail, 0);
        // the loop frame i holds the music of beat 6 + i/500, so it is on the beat: first and last frames
        assert!((l.buf[0][0] - music(6.0)).abs() < 0.002, "{} against {}", l.buf[0][0], music(6.0));
        assert!((l.buf[1999][0] - music(6.0 + 1999.0 * BPF)).abs() < 0.002, "{} against {}", l.buf[1999][0], music(6.0 + 1999.0 * BPF));
    }

    #[test]
    fn the_main_and_cue_taps_never_hear_the_loops_own_playback() {
        // the recorder's input is the mix BEFORE the loop is added (engine.rs: lr_in = mix, then the output is added):
        // what the loop plays does not come back into what it records, whatever the overdub does
        let (mut l, mut beat) = running_to(5.7);
        l.decay = 0.0;
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2200, BPF, |_| 0.5);
        l.record_button(120.0, 1000.0); // overdub on
        let mut mix = [0.0f32; 2];
        for _ in 0..2000 {
            // the input is silence (the live mix before the loop); the loop's output is added to the main mix
            let out = l.tick_clocked([0.0; 2], mix, beat);
            mix = [0.0; 2];
            assert!(out[0] >= 0.0);
            beat += BPF;
        }
        assert!((l.buf[1000][0] - 0.5).abs() < 0.001, "the loop did not record itself: {}", l.buf[1000][0]);
    }

    #[test]
    fn an_external_overdub_is_written_where_the_music_was_the_latency_ago() {
        let (mut l, mut beat) = running_to(5.7);
        l.source = Source::Ext;
        l.dub_from_main = false; // the mixer-input path (opt-in since HV-155)
        l.rec_latency = 10.0;
        l.decay = 0.0;
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2300, BPF, |_| 0.0);
        assert_eq!(l.state, State::Ready);
        l.record_button(120.0, 1000.0); // overdub on, at the playhead
        // a click in the music at one loop position arrives 10 frames later on the input
        let click_at = 700usize;
        for _ in 0..2000 {
            let pos = ((beat - 6.0).rem_euclid(4.0) / BPF).round() as usize % 2000;
            let v = if pos == (click_at + 10) % 2000 { 1.0 } else { 0.0 };
            l.tick_clocked([v, v], [0.0; 2], beat);
            beat += BPF;
        }
        let at = (0..2000).max_by(|&a, &b| l.buf[a][0].total_cmp(&l.buf[b][0])).unwrap();
        assert!((at as i64 - click_at as i64).abs() <= 1, "the click is back where it was played: {at}");
    }

    #[test]
    fn a_stored_loop_is_fitted_to_the_masters_tempo_and_plays_on_its_beat() {
        // 2 beats stored at 120 BPM / 1000 Hz (1000 frames: a ramp 0..1), brought back at 60 BPM / 2000 Hz
        let stored: Vec<[f32; 2]> = (0..1000).map(|i| [i as f32 / 1000.0; 2]).collect();
        let fit = fit_loop(&stored, 2.0, 60.0, 2000.0);
        assert_eq!(fit.len(), 4000, "2 beats at 60 BPM and 2000 Hz");
        assert!((fit[2000][0] - 0.5).abs() < 0.001 && fit[0][0] == 0.0, "the shape is kept");
        // installed at clock beat 12.3: it plays at once, its first frame on beat 12
        let mut l = LoopRec::clocked();
        l.dry_wet = 1.0;
        let mut beat = 0.0;
        run(&mut l, &mut beat, 6150, BPF, music); // to beat 12.3
        let mut bufs = [fit.clone(), fit.clone(), fit.clone()];
        for b in bufs.iter_mut() {
            b.resize(4200, [0.0; 2]);
        }
        let old = l.install(bufs, 4000, 2.0);
        assert!(old.iter().all(|b| b.is_empty()), "the recorder had no buffers");
        assert_eq!((l.state, l.len, l.playing, l.overdub), (State::Ready, 4000, true, false));
        l.follow_tempo = true;
        // at beat 13 (one beat in) it plays the middle of the 2-beat loop; at beat 14 it wraps to the start
        let out = l.tick_clocked([0.0; 2], [0.0; 2], 13.0);
        assert!((out[0] - 0.5).abs() < 0.002, "{}", out[0]);
        let out = l.tick_clocked([0.0; 2], [0.0; 2], 14.0);
        assert!(out[0] < 0.002, "{}", out[0]);
    }

    // ---- HV-079: the loop follows the master's tempo with the key lock ------------------------------------

    /// Runs `blocks` blocks of 256 frames at the clock's `bpm` (48 kHz) the way the engine does (prepare, then a call a frame),
    /// the input being `f(frame since the start)`; returns every output frame (left).
    pub(super) fn run_blocks(l: &mut LoopRec, beat: &mut f64, bpm: f64, blocks: usize, f: &dyn Fn(usize) -> f32, frame0: &mut usize) -> Vec<f32> {
        let inc = bpm / 60.0 / 48000.0;
        let mut out = Vec::with_capacity(blocks * 256);
        for _ in 0..blocks {
            l.prepare_block(*beat, inc, 256, true);
            for k in 0..256 {
                let v = f(*frame0);
                let o = l.tick_clocked([v, v], [0.0; 2], *beat + inc * k as f64);
                out.push(o[0]);
                *frame0 += 1;
            }
            *beat += inc * 256.0;
        }
        out
    }

    /// The frequency of a sine by its upward zero crossings over the slice.
    fn freq_of(x: &[f32], sr: f64) -> f64 {
        let n = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        n as f64 / (x.len() as f64 / sr)
    }

    #[test]
    fn the_loop_follows_the_master_tempo_with_its_pitch_unchanged_and_stays_on_the_beat() {
        // a 440 Hz tone recorded over 4 beats at 120 BPM (2 s: 880 whole cycles), a click at every beat
        let tone = |i: usize| (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin() as f32;
        let mut l = LoopRec::clocked_for(48000.0);
        assert!(l.kl.is_some() && l.follow_tempo, "the engine's recorder has the key lock and follows the tempo");
        l.size = 4;
        l.dry_wet = 1.0;
        let (mut beat, mut fr) = (0.0, 0usize);
        run_blocks(&mut l, &mut beat, 120.0, 20, &tone, &mut fr); // some time to the nearest beat
        l.record_button(120.0, 48000.0);
        run_blocks(&mut l, &mut beat, 120.0, 400, &tone, &mut fr); // 400 x 256 frames = 2.13 s: the 2 s pass is over
        assert_eq!(l.state, State::Ready);
        // at 120 BPM the loop plays as it was recorded
        let at120 = run_blocks(&mut l, &mut beat, 120.0, 190, &|_| 0.0, &mut fr);
        assert!((freq_of(&at120[20000..44000], 48000.0) - 440.0).abs() < 3.0, "{}", freq_of(&at120[20000..44000], 48000.0));
        // the master moves to 126: the loop is read 5 % faster, and its pitch stays at 440 Hz
        run_blocks(&mut l, &mut beat, 126.0, 120, &|_| 0.0, &mut fr); // settle
        let at126 = run_blocks(&mut l, &mut beat, 126.0, 190, &|_| 0.0, &mut fr);
        let f126 = freq_of(&at126[8000..48000], 48000.0);
        assert!((f126 - 440.0).abs() < 4.0, "pitch unchanged at 126 BPM: {f126} Hz (varispeed would be {:.0})", 440.0 * 126.0 / 120.0);
        // and back to 120
        run_blocks(&mut l, &mut beat, 120.0, 120, &|_| 0.0, &mut fr);
        let back = run_blocks(&mut l, &mut beat, 120.0, 190, &|_| 0.0, &mut fr);
        let fb = freq_of(&back[8000..48000], 48000.0);
        assert!((fb - 440.0).abs() < 3.0, "pitch unchanged back at 120 BPM: {fb} Hz");
        // the varispeed alternative behind the switch does move the pitch (the same loop, no stretcher)
        let mut v = LoopRec::clocked();
        v.size = 4;
        v.dry_wet = 1.0;
        let (mut b2, mut f2) = (0.0, 0usize);
        run_blocks(&mut v, &mut b2, 120.0, 20, &tone, &mut f2);
        v.record_button(120.0, 48000.0);
        run_blocks(&mut v, &mut b2, 120.0, 400, &tone, &mut f2);
        let vs = run_blocks(&mut v, &mut b2, 126.0, 190, &|_| 0.0, &mut f2);
        let fv = freq_of(&vs[8000..48000], 48000.0);
        assert!((fv - 462.0).abs() < 4.0, "varispeed: the pitch follows the tempo: {fv} Hz");
    }

    #[test]
    fn the_key_locked_loop_stays_on_the_masters_beat_when_the_tempo_moves() {
        // a loop of 4 beats with a short burst on every beat; at 126 BPM the bursts come out on the clock's beats
        let burst = |i: usize| {
            let in_loop = i % 96000; // 4 beats of 24000 frames at 120 BPM
            let p = in_loop % 24000;
            if p < 400 { ((2.0 * std::f64::consts::PI * 1000.0 * p as f64 / 48000.0).sin() * (1.0 - p as f64 / 400.0)) as f32 } else { 0.0 }
        };
        let mut l = LoopRec::clocked_for(48000.0);
        l.size = 4;
        l.dry_wet = 1.0;
        let (mut beat, mut fr) = (0.0, 0usize);
        run_blocks(&mut l, &mut beat, 120.0, 165, &|_| 0.0, &mut fr); // to beat 0.69: the press waits for beat 1
        // the recording starts on the nearest beat: feed the bursts aligned to the clock
        l.record_button(120.0, 48000.0);
        let start = (beat.round() * 24000.0) as isize; // frame of that beat, in the run's frame count
        let _ = start;
        let rec_beat0 = beat.round();
        let inc = 120.0 / 60.0 / 48000.0;
        // run the recording with the burst pattern as a function of the clock beat
        for _ in 0..400 {
            l.prepare_block(beat, inc, 256, true);
            for k in 0..256 {
                let b = beat + inc * k as f64;
                let p = ((b - rec_beat0).rem_euclid(1.0) * 24000.0) as usize;
                let v = if b >= rec_beat0 && p < 400 { ((2.0 * std::f64::consts::PI * 1000.0 * p as f64 / 48000.0).sin() * (1.0 - p as f64 / 400.0)) as f32 } else { 0.0 };
                l.tick_clocked([v, v], [0.0; 2], b);
            }
            beat += inc * 256.0;
        }
        let _ = burst;
        assert_eq!(l.state, State::Ready);
        // the master moves to 126 BPM and settles
        let mut fr2 = 0usize;
        run_blocks(&mut l, &mut beat, 126.0, 200, &|_| 0.0, &mut fr2);
        // two seconds at 126 BPM: the energy of each burst is at the clock's beat (within a few ms)
        let inc126 = 126.0 / 60.0 / 48000.0;
        let beat_start = beat;
        let out = run_blocks(&mut l, &mut beat, 126.0, 375, &|_| 0.0, &mut fr2);
        let frames_per_beat = 48000.0 * 60.0 / 126.0;
        let mut checked = 0;
        for n in 1..6 {
            // the clock's beat number n after the start of the window
            let b_target = beat_start.ceil() + n as f64;
            if b_target >= beat_start + out.len() as f64 * inc126 - 0.3 {
                break;
            }
            let centre = ((b_target - beat_start) / inc126) as usize;
            let (lo, hi) = (centre.saturating_sub(1500), (centre + 1500).min(out.len()));
            let (mut num, mut den) = (0.0f64, 0.0f64);
            for (k, v) in out[lo..hi].iter().enumerate() {
                let e = (*v as f64).powi(2);
                num += e * (lo + k) as f64;
                den += e;
            }
            assert!(den > 1e-6, "there is a burst near beat {b_target}");
            let off_ms = (num / den - centre as f64) / 48.0;
            // the burst is 400 frames (8 ms) long: its energy centre sits about 3 ms after the beat; allow the stretcher's smear
            assert!(off_ms > -4.0 && off_ms < 14.0, "the burst of beat {b_target} is {off_ms:.1} ms from the beat ({frames_per_beat:.0} frames a beat)");
            checked += 1;
        }
        assert!(checked >= 3, "{checked}");
    }
    const BPF48: f64 = BPF / 48.0;
    fn running_to_sr(beat: f64, sr: f32) -> (LoopRec, f64) {
        let mut l = LoopRec::clocked();
        l.size = 4;
        l.dry_wet = 1.0;
        let mut b = 0.0;
        let n = ((beat / BPF48).round()) as usize;
        let _ = sr;
        run(&mut l, &mut b, n, BPF48, music);
        (l, b)
    }

    #[test]
    fn external_mixing_defaults_to_the_gain_that_matches_the_open_db2_and_the_dial_overrides_it() {
        assert!((20.0 * 0.75f32.log10() + EXT_DEFAULT_GAIN_DB).abs() < 0.01, "2.5 dB makes up a 75 % return");
        assert_eq!(default_gain_db(true, false, 0.0), EXT_DEFAULT_GAIN_DB);
        assert_eq!(default_gain_db(false, false, 2.5), 0.0, "Internal mixing stays at unity");
        assert_eq!(default_gain_db(true, true, -3.0), -3.0, "a dial the user turned is kept");
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2300, BPF, |_| 0.25);
        l.dry_wet = 1.0;
        l.gain_db = default_gain_db(true, false, 0.0);
        let out = run(&mut l, &mut beat, 50, BPF, |_| 0.0)[0];
        assert!((out / 0.25 - 0.75f32.recip()).abs() < 0.02, "a 0.75 return plays back at the source's level: {out}");
    }

    #[test]
    fn the_loop_gain_dial_sets_the_playback_level_in_db() {
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2300, BPF, |_| 0.25);
        assert_eq!(l.state, State::Ready);
        l.dry_wet = 1.0;
        let base = run(&mut l, &mut beat, 50, BPF, |_| 0.0)[0];
        assert!((base - 0.25).abs() < 1e-4, "0 dB: as recorded: {base}");
        l.gain_db = 6.0;
        let up = run(&mut l, &mut beat, 50, BPF, |_| 0.0)[0];
        assert!((up / base - 1.995).abs() < 0.01, "+6 dB doubles it: {up}");
        l.gain_db = -6.0;
        let down = run(&mut l, &mut beat, 50, BPF, |_| 0.0)[0];
        assert!((down / base - 0.501).abs() < 0.01, "-6 dB halves it: {down}");
    }

    #[test]
    fn an_external_overdub_does_not_record_the_loops_own_return_even_at_a_quiet_return() {
        // rc.61 sitting: the loop leaves on Output Send and comes back through the external mixer into the Ext input
        // (here at 0.75 of its level, 10 frames late); the overdub must not build the loop up on itself
        let mut seed = 12345u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / (1u32 << 24) as f32) - 0.5
        };
        let (mut l, mut beat) = running_to_sr(5.7, 48000.0);
        l.source = Source::Ext;
        l.rec_latency = 10.0; // 480 frames
        l.decay = 0.0;
        l.record_button(120.0, 48000.0);
        run(&mut l, &mut beat, 104000, BPF48, |_| 0.0); // placeholder pass; replaced below with the noise take
        l.delete();
        let (mut l, mut beat) = (l, beat);
        l.record_button(120.0, 48000.0);
        let mut take = Vec::new();
        for _ in 0..104000 {
            let v = noise();
            take.push(v);
            l.tick_clocked([v, v], [0.0; 2], beat);
            beat += BPF48;
        }
        assert_eq!(l.state, State::Ready);
        l.dry_wet = 1.0;
        let first: Vec<f32> = l.buf[..l.len].iter().map(|v| v[0]).collect();
        let rms = |x: &[f32]| (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        // the return: 0.75 x the loop's output, 10 frames late
        let mut hist = std::collections::VecDeque::from(vec![0.0f32; 480]);
        let mut play = |l: &mut LoopRec, beat: &mut f64, n: usize, hist: &mut std::collections::VecDeque<f32>| {
            for _ in 0..n {
                let back = hist.pop_front().unwrap() * 0.75;
                let out = l.tick_clocked([back, back], [0.0; 2], *beat);
                hist.push_back(out[0]);
                *beat += BPF48;
            }
        };
        play(&mut l, &mut beat, 600000, &mut hist); // the canceller learns the return while the loop plays (6 passes)
        assert!(l.ec.locked(), "the canceller has locked on the return");
        l.record_button(120.0, 48000.0); // overdub on
        assert!(l.overdub);
        play(&mut l, &mut beat, 200000, &mut hist); // two passes
        l.record_button(120.0, 48000.0);
        let after: Vec<f32> = l.buf[..l.len].iter().map(|v| v[0]).collect();
        let drift: Vec<f32> = after.iter().zip(first.iter()).map(|(a, b)| a - b).collect();
        let db = 20.0 * (rms(&drift) / rms(&first)).max(1e-9).log10();
        eprintln!("overdub of silence: the old loop is {db:.1} dB down in what was written");
        assert!(db < -30.0, "the loop did not record itself: drift {:.6} of {:.4} = {db:.1} dB", rms(&drift), rms(&first));
        let _ = take;
    }
    #[test]
    fn an_overdub_never_doubles_the_loop_when_the_return_cannot_be_cancelled() {
        // the return's delay keeps jumping between 10 ms and 19 ms every 0.3 s: the echo is there but nothing can follow it. The overdub
        // must take the deck mix before the loop instead (here silence), so the loop stays as it was, and it says so
        let mut seed = 99u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / (1u32 << 24) as f32) - 0.5
        };
        let (mut l, mut beat) = running_to_sr(5.7, 48000.0);
        l.dub_from_main = false; // the mixer-input path (opt-in since HV-155)
        l.source = Source::Ext;
        l.rec_latency = 10.0; // 480 frames
        l.decay = 0.0;
        l.record_button(120.0, 48000.0);
        for _ in 0..104000 {
            let v = noise();
            l.tick_clocked([v, v], [0.0; 2], beat);
            beat += BPF48;
        }
        l.dry_wet = 1.0;
        let first: Vec<[f32; 2]> = l.buf[..l.len].to_vec();
        let mut hist: Vec<f32> = vec![0.0f32; 1000];
        let mut n = 0usize;
        let mut play = |l: &mut LoopRec, beat: &mut f64, frames: usize| {
            for _ in 0..frames {
                let d = if (n / 14400) % 2 == 0 { 480 } else { 912 };
                let back = hist[hist.len() - d] * 0.75;
                l.alt_in = [0.0; 2];
                let out = l.tick_clocked([back, back], [0.0; 2], *beat);
                hist.push(out[0]);
                if hist.len() > 4000 {
                    hist.drain(..2000);
                }
                *beat += BPF48;
                n += 1;
            }
        };
        play(&mut l, &mut beat, 400000);
        l.record_button(120.0, 48000.0);
        play(&mut l, &mut beat, 200000);
        assert!(l.dub_fallback, "it says the echo could not be cancelled");
        l.record_button(120.0, 48000.0);
        assert!(l.dub_fell_back && l.dub_seq == 1, "the report of the overdub says so");
        assert_eq!(l.buf[..l.len].to_vec(), first, "the loop is exactly as it was: nothing of it was recorded again");
    }
    #[test]
    fn the_loop_level_of_its_first_pass_is_measured_once() {
        // HV-079 loop_level: the rms of what the loop put out over its first full pass, once per loop
        let (mut l, mut beat) = running_to(5.7);
        l.record_button(120.0, 1000.0);
        run(&mut l, &mut beat, 2300, BPF, |_| 0.5);
        assert_eq!(l.state, State::Ready);
        l.dry_wet = 1.0;
        assert_eq!(l.lvl_seq, 0);
        for _ in 0..(l.len + 10) {
            let out = l.tick_clocked([0.0; 2], [0.0; 2], beat);
            l.note_output(out);
            beat += BPF;
        }
        assert_eq!(l.lvl_seq, 1, "measured once after one full pass");
        assert!((l.lvl_play_db - 20.0 * 0.5f32.log10()).abs() < 0.2, "0.5 is -6 dBFS: {}", l.lvl_play_db);
        for _ in 0..(2 * l.len) {
            let out = l.tick_clocked([0.0; 2], [0.0; 2], beat);
            l.note_output(out);
            beat += BPF;
        }
        assert_eq!(l.lvl_seq, 1, "not again for the same loop");
    }
}

#[cfg(test)]
mod pitch_exact {
    use super::*;
    use crate::stretch::{Block, Keylock, LoopSpan, Source};

    struct Tone;
    impl Source for Tone {
        fn rate(&self) -> u32 { 48000 }
        fn len(&self) -> usize { 48000 * 20 }
        fn frame(&self, i: usize) -> (f32, f32) {
            let v = (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin() as f32;
            (v, v)
        }
        fn id(&self) -> usize { 7 }
    }
    /// Frequency by interpolated upward zero crossings (first to last): well under 0.1 Hz over a second or more.
    fn fine(x: &[f32], sr: f64) -> f64 {
        let mut xs = Vec::new();
        for i in 1..x.len() {
            if x[i - 1] <= 0.0 && x[i] > 0.0 {
                xs.push(i as f64 - 1.0 + (-x[i - 1] as f64) / (x[i] as f64 - x[i - 1] as f64));
            }
        }
        (xs.len() - 1) as f64 * sr / (xs[xs.len() - 1] - xs[0])
    }
    #[test]
    fn deck_keylock_pitch() {
        let mut kl = Keylock::new(48000.0);
        let src = Tone;
        let mut pos = 1000.0;
        let mut out = Vec::new();
        for _ in 0..600 {
            let mut buf = vec![[0.0f32; 2]; 256];
            let p1 = pos + 1.05 * 256.0;
            kl.process(&Block { track: &src, out_sr: 48000.0, pos0: pos, pos1: p1, speed: 1.05, key: 0.0, want: true, lp: LoopSpan { on: false, start: 0.0, end: 0.0 } }, &mut buf);
            pos = p1;
            out.extend(buf.iter().map(|f| f[0]));
        }
        let f = fine(&out[40000..], 48000.0);
        assert!((1200.0 * (f / 440.0).log2()).abs() < 2.0, "deck key lock at +5 %: {f:.3} Hz");
    }

    #[test]
    fn loop_keylock_pitch() {
        let tone = |i: usize| (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin() as f32;
        let mut l = LoopRec::clocked_for(48000.0);
        l.size = 4;
        l.dry_wet = 1.0;
        let (mut beat, mut fr) = (0.0, 0usize);
        super::tests::run_blocks(&mut l, &mut beat, 120.0, 20, &tone, &mut fr);
        l.record_button(120.0, 48000.0);
        super::tests::run_blocks(&mut l, &mut beat, 120.0, 400, &tone, &mut fr);
        super::tests::run_blocks(&mut l, &mut beat, 126.0, 120, &|_| 0.0, &mut fr);
        let o = super::tests::run_blocks(&mut l, &mut beat, 126.0, 190, &|_| 0.0, &mut fr);
        let f = fine(&o[8000..], 48000.0);
        assert!((1200.0 * (f / 440.0).log2()).abs() < 2.0, "loop key lock at 126 BPM: {f:.3} Hz (a deck is exact too; the 3-4 Hz of the zero-crossing count was its resolution)");
    }
    #[test]
    fn the_loop_plays_back_at_the_level_it_was_recorded_at_the_defaults() {
        // HV-079 (the user: "a little bit low in volume"): a 0.5 tone recorded at the default DRY/WET (50 %, both full),
        // played at the recorded tempo and key-locked at +5 %, comes out at the recorded level
        let tone = |i: usize| 0.5 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin() as f32;
        let rms = |x: &[f32]| (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        let mut l = LoopRec::clocked_for(48000.0);
        assert_eq!(l.dry_wet, 0.5, "the default");
        l.size = 4;
        let (mut beat, mut fr) = (0.0, 0usize);
        super::tests::run_blocks(&mut l, &mut beat, 120.0, 20, &tone, &mut fr);
        l.record_button(120.0, 48000.0);
        let rec = super::tests::run_blocks(&mut l, &mut beat, 120.0, 400, &tone, &mut fr);
        assert_eq!(l.state, State::Ready);
        let recorded = rms(&l.buf[..l.len].iter().map(|v| v[0]).collect::<Vec<f32>>());
        let at120 = super::tests::run_blocks(&mut l, &mut beat, 120.0, 190, &|_| 0.0, &mut fr);
        let played = rms(&at120[8000..40000]);
        super::tests::run_blocks(&mut l, &mut beat, 126.0, 120, &|_| 0.0, &mut fr);
        let at126 = super::tests::run_blocks(&mut l, &mut beat, 126.0, 190, &|_| 0.0, &mut fr);
        let kl = rms(&at126[8000..40000]);
        eprintln!("levels: recorded {recorded:.4} (input {:.4}), played at 120 BPM {played:.4}, key-locked at 126 BPM {kl:.4}", rms(&rec[..2000]));
        assert!((played / recorded - 1.0).abs() < 0.02, "played {played} against recorded {recorded}");
        assert!((kl / recorded - 1.0).abs() < 0.05, "key-locked {kl} against recorded {recorded}");
    }

    /// HV-156 (trim): a 4-beat loop (2000 frames at 1 kHz, 500 frames a beat) played for one pass, with the trims set before it starts.
    fn trim_pass(trim: Option<(u16, u16)>, then: Option<(u16, u16)>) -> Vec<f32> {
        let mut l = LoopRec::clocked_for(1000.0);
        let n = 2000;
        let ramp: Vec<[f32; 2]> = (0..n).map(|i| [0.1 + i as f32 / n as f32; 2]).collect();
        let _ = l.install([ramp, vec![[0.0; 2]; n], vec![[0.0; 2]; n]], n, 4.0);
        l.lock_deck = -1;
        l.dry_wet = 1.0;
        if let Some(t) = trim {
            l.set_trim_raw(t);
        }
        let mut out = Vec::new();
        let mut beat = 0.0;
        for i in 0..2 * n {
            if i == n {
                if let Some((s, e)) = then {
                    l.set_trim(s, e);
                }
            }
            out.push(l.tick_clocked([0.0; 2], [0.0; 2], beat)[0]);
            beat += 0.002;
        }
        out
    }

    #[test]
    fn a_trim_is_silence_at_the_loops_own_place_with_the_audio_outside_unchanged_and_ramps_at_the_edges() {
        let base = trim_pass(None, None);
        // start trim 1 beat (16 sixteenths = frames 0..500), end trim half a beat (8 = frames 1750..2000)
        let t = trim_pass(Some((16, 8)), None);
        assert!(base[10] != 0.0 && base[1000] != 0.0);
        for i in 0..500 {
            assert!(t[i].abs() < 1e-6, "silent in the start trim, frame {i}: {}", t[i]);
        }
        for i in 1750..2000 {
            assert!(t[i].abs() < 1e-6, "silent in the end trim, frame {i}: {}", t[i]);
        }
        for i in 508..=1742 {
            assert_eq!(t[i], base[i], "untouched inside, frame {i}: the loop keeps its place in the cycle");
        }
        // the edges ramp straight over 8 frames (8 ms at 1 kHz): up after the start trim, down before the end trim
        let up: Vec<f32> = (500..508).map(|i| t[i] / base[i]).collect();
        let down: Vec<f32> = (1742..1750).map(|i| t[i] / base[i]).collect();
        assert!(up.windows(2).all(|w| w[1] > w[0]) && up[0] < 0.2 && up[7] > 0.8, "{up:?}");
        assert!(down.windows(2).all(|w| w[1] < w[0]) && down[0] > 0.8 && down[7] < 0.2, "{down:?}");
        // the second pass is the same (the loop wraps without a trace of the first)
        assert_eq!(t[2000 + 700], t[700]);
        // turning the trims back restores the original output (after the 8 ms blend)
        let r = trim_pass(Some((16, 8)), Some((0, 0)));
        for i in 8..2000 {
            assert_eq!(r[2000 + i], base[i], "restored, frame {i}");
        }
    }

    #[test]
    fn trims_keep_a_quarter_beat_audible_and_undo_steps_back_by_at_most_16() {
        let mut l = LoopRec::clocked_for(1000.0);
        let _ = l.install([vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000]], 2000, 4.0);
        l.set_trim(100, 100);
        assert_eq!((l.trim_s, l.trim_e), (60, 0), "a 4-beat loop keeps 4 sixteenths: start 60, nothing left for the end");
        l.set_trim(30, 100);
        assert_eq!((l.trim_s, l.trim_e), (30, 30));
        assert!(l.trim_s + l.trim_e <= 60);
        // undo steps back through the changes, at most 16
        for k in 0..20u16 {
            l.set_trim(k, 0);
        }
        let mut steps = 0;
        let mut seen = Vec::new();
        while l.trim_undo() {
            steps += 1;
            seen.push(l.trim_s);
        }
        assert_eq!(steps, 16, "bounded at 16");
        assert_eq!(seen[0], 18);
        // a new loop (a load) has no trim and no history
        l.set_trim(5, 5);
        let _ = l.install([vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000]], 2000, 4.0);
        assert_eq!((l.trim_s, l.trim_e, l.trim_undo()), (0, 0, false));
        l.set_trim_raw((12, 4));
        assert_eq!((l.trim_s, l.trim_e), (12, 4));
    }

    /// HV-156 (delete undo): a 4-beat loop (2000 frames at 1 kHz) played for `frames` frames from beat 0, calling `act(frame, &mut loop)` before each frame.
    fn del_run(frames: usize, act: &mut dyn FnMut(usize, &mut LoopRec)) -> (Vec<f32>, LoopRec) {
        let mut l = LoopRec::clocked_for(1000.0);
        let n = 2000;
        let ramp: Vec<[f32; 2]> = (0..n).map(|i| [0.1 + i as f32 / n as f32; 2]).collect();
        let _ = l.install([ramp, vec![[0.0; 2]; n], vec![[0.0; 2]; n]], n, 4.0);
        l.lock_deck = -1;
        l.dry_wet = 1.0;
        let mut out = Vec::new();
        let mut beat = 0.0;
        for i in 0..frames {
            act(i, &mut l);
            out.push(l.tick_clocked([0.0; 2], [0.0; 2], beat)[0]);
            beat += 0.002;
        }
        (out, l)
    }

    #[test]
    fn delete_then_undo_brings_the_loop_back_exactly_a_playing_one_from_the_next_bar() {
        let (base, _) = del_run(6000, &mut |_, _| {});
        // deleted at frame 700, undone at 900: it was playing, so it comes back on the next bar (frame 2000) and is then bit-identical to no delete
        let (out, l) = del_run(6000, &mut |i, l| {
            if i == 700 {
                l.delete();
                assert!(l.has_kept && l.state == State::Empty);
            }
            if i == 900 {
                assert!(l.restore_kept());
                assert_eq!((l.state, l.playing, l.pend), (State::Ready, false, 3), "waiting for the bar, and the row says so");
            }
        });
        assert!(out[700..2000].iter().all(|&x| x == 0.0), "silent between the delete and the bar");
        assert!(out[2002] != 0.0, "and it plays again from the bar");
        // (the bar line is crossed at frame 2000 or the frame after, the beat being summed in floats)
        for i in 2002..6000 {
            assert_eq!(out[i], base[i], "frame {i}");
        }
        assert!(l.playing && l.pend == 0 && !l.has_kept);
        assert_eq!(&out[..700], &base[..700]);
    }

    #[test]
    fn a_stopped_loop_comes_back_stopped_at_once_with_its_trims_and_anchor() {
        let (_, l) = del_run(10, &mut |i, l| {
            if i == 2 {
                l.set_trim_raw((16, 8));
                l.playing = false;
                l.delete();
            }
            if i == 5 {
                assert!(l.restore_kept());
                assert_eq!((l.state, l.playing, l.pend, l.len, l.trim_s, l.trim_e), (State::Ready, false, 0, 2000, 16, 8));
            }
        });
        assert_eq!(l.anchor, 0.0);
    }

    #[test]
    fn delete_record_undo_does_not_bring_the_old_loop_back_and_a_load_clears_it_too() {
        let (_, l) = del_run(20, &mut |i, l| {
            if i == 3 {
                l.delete();
            }
            if i == 6 {
                l.record_button(120.0, 1000.0);
                assert!(!l.has_kept, "a new recording clears it");
            }
            if i == 8 {
                assert!(!l.restore_kept());
            }
        });
        assert!(!l.has_kept);
        // a load into the row clears it
        let (_, mut l) = del_run(5, &mut |i, l| {
            if i == 2 {
                l.delete();
            }
        });
        assert!(l.has_kept);
        let _ = l.install([vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000], vec![[0.0; 2]; 2000]], 2000, 4.0);
        assert!(!l.has_kept && !l.restore_kept());
        // letting go (the safety cap): the buffers go out through the trash, once; then there is nothing to bring back
        let (_, mut l) = del_run(5, &mut |i, l| {
            if i == 2 {
                l.delete();
            }
        });
        assert!(l.release_kept() && l.retired.is_some() && !l.has_kept && l.buf.is_empty());
        assert!(!l.release_kept() && !l.restore_kept());
    }
}
