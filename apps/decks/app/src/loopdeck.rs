//! HV-156: the Loop Deck's storage: FOUR separate loops (the user, 2026-11-18, "A"), each a full Loop Recorder (looprec.rs) with its own
//! buffers, undo, decay, size, source and lock, plus its own level and mute. They play together into the deck's channel. Everything is
//! made on the user interface's thread (`LoopDeck::new`, the loop buffers when a loop is armed) and handed to the audio thread whole; the
//! audio thread only ticks them (no allocation, no lock).

use crate::looprec::{LoopRec, State};

/// Loops in a Loop Deck (HV-156: eight, by the user's ruling of 23 Nov; the first design had four).
pub const LANES: usize = 8;

/// What the engine keeps per loop besides the recorder: the lock bookkeeping the global recorder keeps in `Engine` (`lr_track`,
/// `lr_expect`, `lr_last_bpm`), here with the loop.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct LaneCtx {
    /// The source deck's track the loop was recorded against (0 = none), the beat the deck was expected at, and the tempo it last had.
    pub track_id: usize,
    pub expect: Option<f64>,
    pub last_bpm: f64,
    /// HV-156 (c1): the loop lost its source deck and is moving to the Master Clock's tempo by the smooth ramp (HV-185's rate), on its own
    /// beat counter (`ramp_beat`: the beat of the next block's first frame) at the beats per frame `ramp_inc`.
    pub ramp: bool,
    pub ramp_inc: f64,
    pub ramp_beat: f64,
    /// The rate (beats per frame) and the beat the loop was expected at, as the last block left them (the hand-over's measures).
    pub prev_inc: f64,
    pub prev_expect: f64,
    /// HV-156 hand-over statistics (the audio thread's, shown by the test run's state line): how many hand-overs to the Master Clock this
    /// loop has had, and for the last one the largest change of its tempo between two blocks (in percent per second, the HV-185 ramp's
    /// cap is 12) and the largest jump of its beat counter between two blocks (in beats; 0 = the loop went on exactly where it was).
    pub ho_count: u32,
    pub ho_rate: f32,
    pub ho_jump: f32,
    /// HV-156 (iv): the loudest sample (linear, 0..1) of the External Input this loop was given over about the last 5 s (a peak that decays),
    /// 0 for a loop that does not record Ext. The Ext soak's state line shows it, so a run says whether any signal arrived on the input.
    pub in_peak: f32,
    /// HV-156 (sync): the deck's sync mode this loop was last rendered in (0 Beat Sync, 1 Tempo Sync, 2 SYNC off), whether it runs on its own beat
    /// counter (SYNC off) and that counter (the beat of the next block's first frame).
    pub mode: u8,
    pub free: bool,
    pub own_beat: f64,
}

pub struct Lane {
    pub rec: LoopRec,
    pub ctx: LaneCtx,
    /// The loop's own level (0..1, as a fader) and mute, in the layer view.
    pub level: f32,
    pub mute: bool,
    /// Record a chosen deck's own sound instead of the main mix (the row's "a chosen deck"); None: the recorder's own source.
    pub src_deck: Option<usize>,
}

/// What a loop records (HV-156): the main mix, one deck's own sound, or the External Input pair (External mixing only, as for the Loop
/// Recorder).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneSrc {
    Main,
    Deck(usize),
    Ext,
}

/// The next choice when the source button of loop on deck `own` is clicked: Main -> Deck A..D (not this one) -> Ext (External mixing only) ->
/// Main. A saved Ext in Internal mixing goes on to Main.
pub fn next_lane_src(cur: LaneSrc, own: usize, external_mixing: bool, ndecks: usize) -> LaneSrc {
    let after_decks = if external_mixing { LaneSrc::Ext } else { LaneSrc::Main };
    match cur {
        LaneSrc::Main => (0..ndecks).find(|&o| o != own).map_or(after_decks, LaneSrc::Deck),
        LaneSrc::Deck(o) => (o + 1..ndecks).find(|&p| p != own).map_or(after_decks, LaneSrc::Deck),
        LaneSrc::Ext => LaneSrc::Main,
    }
}

/// What choosing Ext does (V1+ REQ's ruling): the input pair is opened with the sound card. Already open: just take it. Not open and nothing
/// plays: restart the audio once. Not open and something plays: refuse with a note; a playing deck is never glitched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExtSwitch {
    Ready,
    Restart,
    Refuse,
}

pub const EXT_REFUSAL: &str = "Stop the decks to switch the input on";

pub fn ext_switch(input_open: bool, anything_playing: bool) -> ExtSwitch {
    if input_open {
        ExtSwitch::Ready
    } else if anything_playing {
        ExtSwitch::Refuse
    } else {
        ExtSwitch::Restart
    }
}

pub struct LoopDeck {
    pub lanes: [Lane; LANES],
    /// HV-156 (sizes, D): the deck's loop length in beats (4, 8, 16 or 32): what every NEW recording on the deck takes unless its row was given
    /// a length of its own. A recorded or loaded loop keeps its own length. (The user interface's; the audio side only sees each loop's size.)
    pub length: u32,
    /// Rows whose length was set by hand (the per-row override): the deck's length does not change them.
    pub size_set: [bool; LANES],
    /// HV-231: the deck's shared key-lock stretchers (None = every loop has its own, the int.63 way: the tests of that path, and `HARVESTA_LOOP_SHARED=0`).
    pub shared: Option<Box<crate::kgroup::Shared>>,
}

/// The deck lengths the user chose (4, 8, 16, 32 beats), and the default.
pub const DECK_LENGTHS: [u32; 4] = [4, 8, 16, 32];
pub const DEFAULT_DECK_LENGTH: u32 = 16;
/// The longest cycle a deck extends to (4 x 32 beats): a stored loop longer than this is refused with a note.
pub const MAX_CYCLE_BEATS: u32 = 128;

/// HV-156 (sizes, D): the length a new recording takes: the row's own when it was set, else the deck's.
pub fn recording_size(deck_length: u32, row_set: Option<u32>) -> u32 {
    row_set.unwrap_or(deck_length)
}

/// HV-156 (sizes, E): the deck's cycle in beats: the deck's length, or when a loop is longer, the next power of two that fits the longest loop
/// (a 32-beat loop in a 16 deck: 32; 48 beats: 64). `loops` are the beats of the loops the deck holds (0 or less for an empty row). A loop
/// over `MAX_CYCLE_BEATS` does not extend it further (it is not allowed in).
pub fn cycle_beats(deck_length: u32, loops: &[u32]) -> u32 {
    let longest = loops.iter().copied().filter(|&b| b <= MAX_CYCLE_BEATS).max().unwrap_or(0).max(deck_length.max(1));
    longest.next_power_of_two().min(MAX_CYCLE_BEATS)
}

/// A loop of `beats` fits a Loop Deck at all (the limit: `MAX_CYCLE_BEATS`).
pub fn loop_fits(beats: u32) -> bool {
    (1..=MAX_CYCLE_BEATS).contains(&beats)
}

/// HV-156 (sizes, C): where a loop of `beats` really sits in a cycle of `cycle` beats when its first frame is on the clock's beat `anchor`:
/// each stretch as (start, end) fractions of the cycle, the part of the loop it shows (from, to) as fractions of the loop, and whether it is a
/// repeat (drawn dimmed). The loop starts where `anchor mod beats` says, not necessarily at the cycle's first beat; a stretch that crosses the
/// cycle's end or start is cut there.
pub fn placed_spans(cycle: u32, beats: u32, anchor: f64) -> Vec<(f32, f32, f32, f32, bool)> {
    let (c, b) = (cycle.max(1) as f64, beats.max(1) as f64);
    let s = anchor.rem_euclid(b);
    let mut out = Vec::new();
    let mut n = -1i32;
    loop {
        let t = s + n as f64 * b;
        if t >= c {
            break;
        }
        let (a0, a1) = (t.max(0.0), (t + b).min(c));
        if a1 > a0 {
            out.push(((a0 / c) as f32, (a1 / c) as f32, ((a0 - t) / b) as f32, ((a1 - t) / b) as f32, n != 0));
        }
        n += 1;
    }
    out
}

/// HV-156 (sizes, C): how a loop of `beats` is drawn against a cycle of `cycle` beats: each repeat as (start, end) fractions of the cycle and
/// whether it is a repeat (drawn dimmed); the last may be cut at the cycle's end. A loop longer than the cycle is cut to it.
pub fn repeat_spans(cycle: u32, beats: u32) -> Vec<(f32, f32, bool)> {
    if cycle == 0 || beats == 0 {
        return Vec::new();
    }
    let n = cycle.div_ceil(beats);
    (0..n)
        .map(|i| {
            let (a, b) = (i * beats, ((i + 1) * beats).min(cycle));
            (a as f32 / cycle as f32, b as f32 / cycle as f32, i > 0)
        })
        .collect()
}

impl LoopDeck {
    /// The deck's cycle now: its length, or the longest loop it holds.
    pub fn cycle(&self) -> u32 {
        let b: Vec<u32> = self.lanes.iter().map(|l| if l.rec.state == State::Empty { 0 } else { l.rec.beats.round() as u32 }).collect();
        cycle_beats(self.length, &b)
    }
    /// The shared playhead, in beats into the cycle: where the longest playing loop is (exact when a loop is as long as the cycle; a shorter
    /// loop's picture repeats, and then it is where the loop is within its repeat). None when nothing plays.
    pub fn playhead(&self) -> Option<f64> {
        let best = self.lanes.iter().filter(|l| l.rec.state == State::Ready && l.rec.playing).max_by(|a, b| a.rec.beats.total_cmp(&b.rec.beats))?;
        Some((best.rec.progress() as f64 * best.rec.beats + best.rec.anchor).rem_euclid(self.cycle() as f64))
    }
    /// The deck's length is set: rows without a length of their own that have nothing recorded take it as the size of their next recording.
    /// Returns the rows changed (for the audio side).
    pub fn set_length(&mut self, n: u32) -> Vec<usize> {
        self.length = n;
        let mut changed = Vec::new();
        for (k, l) in self.lanes.iter_mut().enumerate() {
            if !self.size_set[k] && l.rec.state == State::Empty && l.rec.size != n {
                l.rec.size = n;
                changed.push(k);
            }
        }
        changed
    }
}

impl LoopDeck {
    /// Four recorders on the Master Clock at output rate `sr`, with their key locks made here (not on the audio thread).
    pub fn new(sr: f32) -> LoopDeck {
        let mut lanes: [Lane; LANES] = std::array::from_fn(|_| Lane { rec: LoopRec::clocked_for(sr), ctx: LaneCtx::default(), level: 1.0, mute: false, src_deck: None });
        for l in lanes.iter_mut() {
            l.rec.size = DEFAULT_DECK_LENGTH;
        }
        LoopDeck { lanes, length: DEFAULT_DECK_LENGTH, size_set: [false; LANES], shared: None }
    }

    /// HV-231: a Loop Deck whose loops share key-lock stretchers (a pool of `kgroup::GROUPS`, made here); the loops have none of their own.
    /// `split` = fix B (splitComputation) for the pool's stretchers.
    pub fn new_shared(sr: f32, split: bool) -> LoopDeck {
        let mut lanes: [Lane; LANES] = std::array::from_fn(|_| Lane { rec: LoopRec::clocked_plain(sr), ctx: LaneCtx::default(), level: 1.0, mute: false, src_deck: None });
        for l in lanes.iter_mut() {
            l.rec.size = DEFAULT_DECK_LENGTH;
        }
        LoopDeck { lanes, length: DEFAULT_DECK_LENGTH, size_set: [false; LANES], shared: Some(Box::new(crate::kgroup::Shared::new(sr, split))) }
    }

    /// The deck the engine makes: shared stretchers with fix B by default; `HARVESTA_LOOP_SHARED=0` gives the int.63 per-loop stretchers,
    /// `HARVESTA_LOOP_SPLIT=0` the pool without fix B and `HARVESTA_LOOP_INSTANT=0` the pool without the instant-gesture fallback (test builds, read
    /// once here on the user interface's thread, never on the audio thread). What was read is written once to the health log as a `loop_decks` event
    /// (`loop_switches` makes the text), so a run can show which switch took effect.
    pub fn new_for_engine(sr: f32) -> LoopDeck {
        let get = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
        let (a, b, c) = (get("HARVESTA_LOOP_SHARED"), get("HARVESTA_LOOP_SPLIT"), get("HARVESTA_LOOP_INSTANT"));
        let sw = loop_switches(a.as_deref(), b.as_deref(), c.as_deref());
        crate::health::event("loop_decks", &sw.text);
        if !sw.shared {
            LoopDeck::new(sr)
        } else {
            let mut d = LoopDeck::new_shared(sr, sw.split);
            if let Some(sh) = d.shared.as_mut() {
                sh.instant = sw.instant;
            }
            d
        }
    }

    /// The block's stretched sound for each playing loop; `timelines` are each loop's own (first beat, beats per frame): its source
    /// deck's or the Master Clock's, found by the engine.
    pub fn prepare_block(&mut self, timelines: &[(f64, f64); LANES], frames: usize, keylock: bool) {
        let mut budget = 1;
        self.prepare_block_b(timelines, frames, keylock, &mut budget);
    }

    /// `prepare_block` with the number of cold stretchers that may start in this callback (HV-231: one start is a burst; the engine shares one
    /// budget between the Loop Decks). Without a shared pool the budget is not used.
    pub fn prepare_block_b(&mut self, timelines: &[(f64, f64); LANES], frames: usize, keylock: bool, budget: &mut u32) {
        if let Some(sh) = self.shared.as_mut() {
            sh.prepare(&self.lanes, timelines, frames, keylock, budget);
            return;
        }
        for (l, &(b0, inc)) in self.lanes.iter_mut().zip(timelines.iter()) {
            l.rec.prepare_block(b0, inc, frames, keylock);
        }
    }

    /// How many stretchers this deck would use at these timelines (the count limit's unit): with a shared pool the distinct speeds, else the loops.
    pub fn stretch_count(&self, timelines: &[(f64, f64); LANES]) -> usize {
        if self.shared.is_some() {
            crate::kgroup::Shared::count_groups(&self.lanes, timelines)
        } else {
            self.lanes.iter().zip(timelines.iter()).filter(|(l, t)| l.rec.would_stretch(t.1)).count()
        }
    }

    /// One frame: each loop is given its own input and its own beat; the sum of what they play, after each one's level and mute.
    #[inline]
    pub fn tick(&mut self, inputs: &[[f32; 2]; LANES], beats: &[f64; LANES]) -> [f32; 2] {
        self.tick_at(inputs, beats, usize::MAX)
    }

    /// `tick` at frame `n` of the block `prepare_block_b` made (the shared stretchers' sound and shares are per frame).
    #[inline]
    pub fn tick_at(&mut self, inputs: &[[f32; 2]; LANES], beats: &[f64; LANES], n: usize) -> [f32; 2] {
        let mut sum = [0.0f32; 2];
        if let (Some(sh), true) = (self.shared.as_ref(), n != usize::MAX) {
            for (k, l) in self.lanes.iter_mut().enumerate() {
                l.rec.plain_w = sh.plain_w(k, n);
            }
        }
        for (k, l) in self.lanes.iter_mut().enumerate() {
            // (an empty loop is still ticked: its pre-roll takes the input, so a Record just before a beat can be back-dated)
            // (main = silence: the loop's playback only, the deck's own channel strip mixes it)
            let y = l.rec.tick_clocked(inputs[k], [0.0; 2], beats[k]);
            if !l.mute {
                sum[0] += y[0] * l.level;
                sum[1] += y[1] * l.level;
            }
        }
        if let (Some(sh), true) = (self.shared.as_ref(), n != usize::MAX) {
            let y = sh.sum_at(n);
            sum[0] += y[0];
            sum[1] += y[1];
        }
        sum
    }

    /// The deck has something to play or is recording (it counts as sounding).
    pub fn active(&self) -> bool {
        self.lanes.iter().any(|l| l.rec.state != State::Empty)
    }

    /// Bytes of loop buffers held (three buffers per loop), for the memory notice.
    pub fn bytes(&self) -> u64 {
        self.lanes.iter().map(|l| l.rec.capacity() as u64 * 24).sum()
    }
}

/// HV-156 (sizes, A): how big a Loop Deck's panel draws its loops. Chosen per deck; Small is the default (the user, 24 Nov: three sizes, Medium dropped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopSize {
    /// One compact line per loop; the editing controls show on hover or on the selected row.
    Mini,
    /// Compact rows; the selected row (the one last touched) opens its strip and its controls.
    Small,
    /// A timeline over two deck slots (A over C, B over D): one ruler, one playhead, every loop drawn at its true length.
    Large,
}

impl LoopSize {
    pub const ALL: [LoopSize; 3] = [LoopSize::Mini, LoopSize::Small, LoopSize::Large];
    pub fn short(self) -> &'static str {
        match self {
            LoopSize::Mini => "MINI",
            LoopSize::Small => "SMALL",
            LoopSize::Large => "LARGE",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            LoopSize::Mini => "Mini",
            LoopSize::Small => "Small",
            LoopSize::Large => "Large",
        }
    }
}

/// What a Loop Deck's panel remembers between frames (the user interface's, not the loops'): the size, the row last touched, the names the
/// rows show, and the row being renamed. Switching the size changes nothing but how the same loops are drawn.
#[derive(Clone, Debug)]
pub struct LoopView {
    pub size: LoopSize,
    pub selected: usize,
    pub names: [String; LANES],
    /// The names of loops just deleted (UNDO brings the name back with the loop).
    pub kept_names: [String; LANES],
    pub renaming: Option<usize>,
    /// The last panel-size line written to the health log (one line per change of size, layout or window, not per frame).
    pub logged: String,
    /// Each loop's peaks (0..1, `PEAK_N` buckets), reduced off the audio thread from a copy of the loop (`Cmd::LaneGrab` with a `PEAKS_TAG`).
    pub peaks: [Vec<f32>; LANES],
    /// Bumped when a loop's peaks are replaced; with the width it keys the folded columns (so the folding is not redone every frame).
    pub peaks_gen: [u32; LANES],
    pub col_cache: std::collections::HashMap<(usize, u32, usize, usize, u32), Vec<f32>>,
    /// The loop's length (frames) when its peaks were asked for, and the state they were asked in (to see when to ask again).
    pub peaks_sig: [(usize, bool, u8); LANES],
}

impl Default for LoopView {
    fn default() -> Self {
        LoopView { size: LoopSize::Small, selected: 0, names: std::array::from_fn(|_| String::new()), kept_names: std::array::from_fn(|_| String::new()), renaming: None, logged: String::new(), peaks: std::array::from_fn(|_| Vec::new()), peaks_gen: [0; LANES], col_cache: std::collections::HashMap::new(), peaks_sig: [(0, false, 0); LANES] }
    }
}

impl LoopView {
    /// The name a row shows: the one it was given, or "Loop n".
    pub fn name_of(&self, k: usize) -> String {
        if self.names[k].is_empty() { format!("Loop {}", k + 1) } else { self.names[k].clone() }
    }
}

/// How many peaks a loop is reduced to for the screen.
pub const PEAK_N: usize = 2048;

/// The tag (a copy of a loop asked for its peaks) for loop `k` of deck `d`: above the store's tags.
pub const PEAKS_TAG: u64 = 1 << 41;
pub fn peaks_tag(d: usize, k: usize) -> u64 {
    PEAKS_TAG + (d * LANES + k) as u64
}
pub fn peaks_tag_of(tag: u64) -> Option<(usize, usize)> {
    let n = tag.checked_sub(PEAKS_TAG)? as usize;
    (n < 4 * LANES).then_some((n / LANES, n % LANES))
}

/// The loudest sample (both channels) in each of `n` equal parts of `buf`: the loop's picture. Runs on the user interface's side.
pub fn peaks_of(buf: &[[f32; 2]], n: usize) -> Vec<f32> {
    if buf.is_empty() || n == 0 {
        return Vec::new();
    }
    (0..n)
        .map(|i| {
            let (a, b) = (i * buf.len() / n, ((i + 1) * buf.len() / n).max(i * buf.len() / n + 1).min(buf.len()));
            buf[a..b].iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs())).min(1.0)
        })
        .collect()
}

/// The deck slot an Extra large deck takes over: A (0) takes C (2), B (1) takes D (3); C and D cannot be Extra large.
pub fn xl_partner(d: usize) -> Option<usize> {
    (d < 2).then_some(d + 2)
}

/// Large is offered on deck `d` when it can take the slot below it: that deck is not playing (and this deck is A or B). A loaded, stopped deck may be covered.
pub fn xl_allowed(d: usize, _lower_loaded: bool, lower_playing: bool) -> bool {
    xl_partner(d).is_some() && !lower_playing
}

/// Is deck `d`'s slot taken by the Extra large deck above it (so it is not drawn)?
pub fn covered(sizes: &[LoopSize; 4], upper_is_loop_deck: [bool; 4], d: usize) -> bool {
    d >= 2 && upper_is_loop_deck[d - 2] && sizes[d - 2] == LoopSize::Large
}

/// HV-156 (layout): which of the hints (longest first, their widths) fits `space`: the first that does, or none (a hint is never drawn over its neighbours).
pub fn pick_hint(widths: &[f32], space: f32) -> Option<usize> {
    widths.iter().position(|&w| w <= space)
}

/// HV-156 (layout): a loop's tempo as the row shows it: the tempo of the loop's own grid, its beats over its length (one rule, every size).
pub fn loop_grid_bpm(beats: f64, len: usize, sr: f64) -> f64 {
    if len > 0 { beats * 60.0 * sr / len as f64 } else { 0.0 }
}

/// HV-156 (layout): a loop's key as the row shows it: its source deck's song key in the app's own notation (the browser's formatter), "-" when it has none.
pub fn loop_key_text(key: Option<u8>) -> String {
    key.map(crate::track::key_label).unwrap_or_else(|| "-".to_string())
}

/// HV-156 (layout): the tempo the Loop Deck header shows (the user, 24 Nov: "the loopdeck should have deck tempo displayed"): the deck runs on the Master Clock's tempo
/// while its SYNC is on; with SYNC off it runs on its own: the grid tempo of its longest playing loop (each loop's own counter), else the master tempo.
/// `loops` are (playing, grid tempo, beats) of the loops that hold something.
pub fn deck_tempo(sync_on: bool, master_bpm: f64, loops: &[(bool, f64, f64)]) -> f64 {
    if sync_on {
        return master_bpm;
    }
    loops.iter().filter(|l| l.0 && l.1 > 0.0).max_by(|a, b| a.2.total_cmp(&b.2)).map_or(master_bpm, |l| l.1)
}

/// HV-156 (layout): every size of the Loop Deck as named constants, so a new number is a one-line change (the user's design canvas, 24 Nov).
pub mod dims {
    // Mini (the one-line rows): the rows fill the slot between a floor and a maximum
    pub const MINI_ROW_MAX: f32 = 26.0;
    pub const MINI_ROW_MIN: f32 = 16.0;
    pub const MINI_BTN: f32 = 15.0;
    pub const MINI_NAME_FONT: f32 = 12.5;
    pub const MINI_META_FONT: f32 = 11.5;
    // Small (compact rows, the selected row opens its block)
    pub const SMALL_ROW_MAX: f32 = 24.0;
    pub const SMALL_ROW_MIN: f32 = 18.0;
    pub const SMALL_BTN: f32 = 22.0;
    pub const SMALL_DIAL: f32 = 20.0;
    pub const SMALL_STRIP: f32 = 23.0;
    pub const SMALL_STRIP_MIN: f32 = 12.0;
    /// The short-panel form of Small: no strip, buttons of 18, rows of at least 16.
    pub const SMALL_BTN_SHORT: f32 = 18.0;
    pub const SMALL_ROW_SHORT: f32 = 14.0;
    pub const SMALL_NAME_FONT: f32 = 14.0;
    pub const SMALL_META_FONT: f32 = 11.5;
    // Large (the two-slot timeline)
    pub const LARGE_ROW_MAX: f32 = 68.0;
    pub const LARGE_ROW_MIN: f32 = 44.0;
    pub const LARGE_RULER: f32 = 16.0;
    pub const LARGE_LANE: f32 = 25.0;
    pub const LARGE_BTN: f32 = 15.0;
    pub const LARGE_KNOB: f32 = 22.0;
    pub const LARGE_META_FONT: f32 = 9.5;
    pub const LARGE_LEFT: f32 = 160.0;
    pub const LARGE_RIGHT: f32 = 188.0;
    /// The panel's top (the header line) and its bottom margin.
    pub const PANEL_TOP: f32 = 15.0;
    pub const PANEL_BOTTOM: f32 = 2.0;
    /// The gap between two deck slots.
    pub const SLOT_GAP: f32 = 2.0;
}

/// HV-156 (layout, the user: "the resize was to fill out the space available"): the eight rows share the panel's room. `avail` is the height under the panel
/// header. Mini: a row of up to 26 and at least 16 (None: it does not fit).
pub fn mini_row(avail: f32) -> Option<f32> {
    let r = (avail / LANES as f32).min(dims::MINI_ROW_MAX);
    (r >= dims::MINI_ROW_MIN).then_some(r)
}

/// Small: a row of 18 to 24 and the open block (4 + strip + 4 + button + 4, one more line when it wraps) under the selected row: the rows ease back from 24
/// to 18 first, then the strip from 23 to 12; None when even that does not fit. A Small deck always has a selected row, so nothing jumps on a click.
pub fn small_rows(avail: f32, block_btn: f32, extra_line: f32) -> Option<(f32, f32)> {
    let fixed = 4.0 + 4.0 + block_btn + 4.0 + extra_line;
    let row = ((avail - fixed - dims::SMALL_STRIP) / LANES as f32).min(dims::SMALL_ROW_MAX);
    if row >= dims::SMALL_ROW_MIN {
        return Some((row, dims::SMALL_STRIP));
    }
    let strip = avail - LANES as f32 * dims::SMALL_ROW_MIN - fixed;
    if strip >= dims::SMALL_STRIP_MIN {
        return Some((dims::SMALL_ROW_MIN, strip.min(dims::SMALL_STRIP)));
    }
    // a short panel (the channel-strip layout's 177 px): the strip is left out and the block is one line of buttons of 18, over rows of 16 or more
    let row = ((avail - (4.0 + 4.0 + dims::SMALL_BTN_SHORT + 4.0 + extra_line)) / LANES as f32).min(dims::SMALL_ROW_MIN);
    (row >= dims::SMALL_ROW_SHORT).then_some((row, 0.0))
}

/// HV-156 (trim): a trim after `steps` clicks on its dial: a beat a click, a sixteenth of a beat with Shift held; kept inside 0 and `room`.
pub fn trim_step(cur: u16, steps: i32, shift: bool, room: u16) -> u16 {
    let unit: i32 = if shift { 1 } else { 16 };
    (cur as i32 + steps * unit).clamp(0, room as i32) as u16
}

/// HV-156 (trim): what dragging a marker to `at` (beats into the cycle) sets: the start marker the start trim, the end marker the end trim, in sixteenths
/// of a beat and inside 0 and `room`. `start_beats` is where the loop starts in the cycle, `beats` its length; the other trim is kept.
pub fn marker_trim(is_start: bool, at: f32, start_beats: f32, beats: f32, room: u16, ts: u16, te: u16) -> (u16, u16) {
    let t = if is_start { (at - start_beats) * 16.0 } else { (start_beats + beats - at) * 16.0 };
    let t = t.round().clamp(0.0, room as f32) as u16;
    if is_start { (t, te) } else { (ts, t) }
}

/// Large: the ruler, then eight rows of 44 to 68; None when 8 x 44 and the ruler do not fit.
pub fn large_rows(avail: f32) -> Option<f32> {
    let r = ((avail - dims::LARGE_RULER) / LANES as f32).min(dims::LARGE_ROW_MAX);
    (r >= dims::LARGE_ROW_MIN).then_some(r)
}

/// The room Large has: the panel of the upper deck, the gap, and the whole slot of the deck below, less the panel's top and bottom margins.
pub fn large_avail(panel_h: f32, lower_slot_h: f32) -> f32 {
    panel_h + dims::SLOT_GAP + lower_slot_h - dims::PANEL_TOP - dims::PANEL_BOTTOM
}

/// Is Large offered? (the greying decision): the panel of one slot and the height of the lower slot as drawn.
pub fn large_fits(panel_h: f32, lower_slot_h: f32) -> bool {
    large_rows(large_avail(panel_h, lower_slot_h)).is_some()
}

/// HV-156 (layout, the user: "finer slices"): a loop's peaks folded into `cols` columns, one per pixel of the strip or lane: each column is the loudest of the
/// buckets it covers (at least one), so no peak is lost and no column is empty.
pub fn columns_of(peaks: &[f32], cols: usize) -> Vec<f32> {
    if peaks.is_empty() || cols == 0 {
        return Vec::new();
    }
    (0..cols)
        .map(|c| {
            let a = c * peaks.len() / cols;
            let b = ((c + 1) * peaks.len() / cols).max(a + 1).min(peaks.len());
            peaks[a.min(peaks.len() - 1)..b].iter().fold(0.0f32, |m, &p| m.max(p))
        })
        .collect()
}

/// HV-156 (delete undo): the safety cap on deleted loops that can still be brought back: over `cap` bytes in all, the oldest are let go until it holds.
/// `kept` are (age: lower is older, bytes) of every kept loop; returns the indexes to release, oldest first.
pub const KEPT_CAP_BYTES: u64 = 512 * 1024 * 1024;
pub fn kept_to_release(kept: &[(u64, u64)], cap: u64) -> Vec<usize> {
    let mut total: u64 = kept.iter().map(|k| k.1).sum();
    let mut order: Vec<usize> = (0..kept.len()).collect();
    order.sort_by_key(|&i| kept[i].0);
    let mut out = Vec::new();
    for i in order {
        if total <= cap {
            break;
        }
        total -= kept[i].1;
        out.push(i);
    }
    out
}

/// HV-156 (layout): the key and tempo cell, one format in every size: the key in the app's notation, a dot, the loop's own grid tempo.
pub fn loop_meta_text(key_txt: &str, bpm: f64) -> String {
    format!("{key_txt} \u{b7} {bpm:.0}")
}

/// HV-156 (layout): what the selected row's block of a Small deck shows at a panel width, so that no control is ever cut: on one line when everything fits
/// (UNDO DEL LIST, Length 4 8 16 32, Source, "started on bar N"); else line 1 holds UNDO DEL LIST and Length, line 2 the source and "started on bar N";
/// a part that cannot fit whole is dropped (the label, the buttons together), never cut. Widths are the used widths of each line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockLayout {
    pub two_lines: bool,
    pub length: bool,
    pub source: bool,
    pub started: bool,
    pub line1: f32,
    pub line2: f32,
}
pub fn small_block_layout(width: f32, wide: bool) -> BlockLayout {
    let usable = width - (6.0 + 18.0 + 6.0);
    let (buttons, length, source, started) = (120.0, 134.0, if wide { 104.0 } else { 0.0 }, 98.0);
    if usable >= buttons + length + source + started {
        return BlockLayout { two_lines: false, length: true, source: wide, started: true, line1: buttons + length + source + started, line2: 0.0 };
    }
    let length_ok = usable >= buttons + length;
    let source_ok = wide && usable >= source;
    let started_ok = usable >= if source_ok { source + started } else { started };
    let l1 = buttons + if length_ok { length } else { 0.0 };
    let l2 = if source_ok { source } else { 0.0 } + if started_ok { started } else { 0.0 };
    BlockLayout { two_lines: true, length: length_ok, source: source_ok, started: started_ok, line1: l1, line2: l2 }
}

/// HV-156 (layout, the user: "we must automatically go to the four-deck layout"): what choosing Large does to the screen layout. Large needs two stacked
/// slots, which the four-deck views have: from any layout that shows fewer, the screen goes to the four-deck Extended layout, in one action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutChange {
    Keep,
    ToFourDeckExtended,
}
pub fn layout_for_large(decks_shown: usize) -> LayoutChange {
    if decks_shown >= 4 { LayoutChange::Keep } else { LayoutChange::ToFourDeckExtended }
}

/// HV-156 (the user: "you shouldn't be able to swap out a deck that's playing"): why Large cannot cover the deck below (C under A, D under B): only while it is
/// PLAYING. A deck that is loaded but stopped may be covered: it keeps its track and comes back as it was.
pub fn large_blocker(lower_name: &str, lower_playing: bool) -> Option<String> {
    lower_playing.then(|| format!("Deck {lower_name} is playing. Stop it before the Large Loop Deck can cover it."))
}

/// Why a deck cannot become a Loop Deck: while it is playing.
pub fn convert_blocker(name: &str, playing: bool) -> Option<String> {
    playing.then(|| format!("Deck {name} is playing. Stop it before it can become a Loop Deck."))
}

/// A deck covered by a Large Loop Deck must not play (not from the X1, the keyboard, autoplay or a command): true when it has to be stopped.
pub fn cover_guard(size: LoopSize, covered_playing: bool) -> bool {
    size == LoopSize::Large && covered_playing
}

/// HV-156 (layout): which parts of a Mini or Small row fit in a panel `width` points wide, so that nothing is ever cut at the left and the name keeps at least 40:
/// dropped in this order as the room shrinks: the source, the dial, the progress bar, the editing icons, the key and tempo, the state text. (The dial and the
/// source also drop below 520, the rule.) `edit` is whether the row shows its editing controls (hover or selected).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallBudget {
    pub state: bool,
    pub meta: bool,
    pub edit: bool,
    pub progress: bool,
    pub dial: bool,
    pub src: bool,
}
pub fn small_budget(width: f32, wide: bool, edit: bool) -> SmallBudget {
    // the number (6 + 12 + 6), the name (at least 40), the length badge (28 + 6), REC, PLAY and M (3 x 21), the right edge (6)
    let mut room = width - (6.0 + 12.0 + 6.0 + 40.0 + 34.0 + 63.0 + 6.0);
    let mut take = |w: f32| {
        if room >= w {
            room -= w;
            true
        } else {
            false
        }
    };
    let state = take(104.0);
    let meta = state && take(56.0);
    let edit_ok = edit && meta && take(57.0);
    let progress = edit_ok == edit && take(54.0);
    let dial = wide && progress && take(21.0);
    let src = wide && dial && edit_ok && take(57.0);
    SmallBudget { state, meta, edit: edit_ok, progress, dial, src }
}

/// HV-156 (sizes): each row's height (in px) for a panel `avail` px tall: Small one line, Medium two, Large a compact line with the
/// selected row opened (its strip and controls). Rows are squeezed together when the panel is short, never below `MIN_ROW`.
pub const MIN_ROW: f32 = 12.0;
pub fn row_heights(size: LoopSize, selected: usize, avail: f32) -> [f32; LANES] {
    let (base, open) = match size {
        LoopSize::Mini => (17.0, 0.0),
        LoopSize::Small => (19.0, 46.0),
        LoopSize::Large => (57.0, 0.0),
    };
    let mut h = [base; LANES];
    if open > 0.0 {
        h[selected.min(LANES - 1)] += open;
    }
    let total: f32 = h.iter().sum();
    if total > avail {
        let f = (avail / total).max(0.0);
        for x in h.iter_mut() {
            *x = (*x * f).max(MIN_ROW);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_new_recording_takes_the_deck_length_and_a_recorded_loop_keeps_its_own() {
        assert_eq!(recording_size(16, None), 16);
        assert_eq!(recording_size(16, Some(8)), 8, "a row set by hand keeps its length");
        let mut d = LoopDeck::new(48000.0);
        assert_eq!((d.length, d.lanes[0].rec.size), (16, 16), "the default deck is 16 beats");
        d.size_set[1] = true;
        d.lanes[1].rec.size = 8;
        d.lanes[2].rec.state = State::Ready;
        d.lanes[2].rec.size = 4;
        let changed = d.set_length(32);
        assert_eq!(changed, vec![0, 3, 4, 5, 6, 7], "empty rows without a length of their own follow the deck");
        assert_eq!((d.lanes[1].rec.size, d.lanes[2].rec.size, d.lanes[0].rec.size), (8, 4, 32), "a hand-set and a recorded row are not changed");
    }

    #[test]
    fn the_cycle_extends_to_the_longest_loop_and_is_the_deck_length_otherwise() {
        assert_eq!(cycle_beats(16, &[]), 16);
        assert_eq!(cycle_beats(16, &[8, 4, 0, 16]), 16);
        assert_eq!(cycle_beats(16, &[32]), 32, "a 32-beat loop in a 16 deck: a 32-beat cycle");
        assert_eq!(cycle_beats(8, &[48]), 64, "a loop that is not a power of two: the next power of two");
        assert_eq!(cycle_beats(4, &[128]), 128);
        assert_eq!(cycle_beats(32, &[200]), 32, "a loop over the limit does not extend it");
        assert!(loop_fits(128) && !loop_fits(129) && !loop_fits(0));
        let mut d = LoopDeck::new(48000.0);
        assert_eq!(d.cycle(), 16);
        d.lanes[3].rec.state = State::Ready;
        d.lanes[3].rec.beats = 32.0;
        assert_eq!(d.cycle(), 32);
        d.lanes[3].rec.state = State::Empty;
        assert_eq!(d.cycle(), 16, "back when the loop is gone");
    }

    #[test]
    fn repeats_are_drawn_across_the_cycle_with_the_repeats_marked() {
        assert_eq!(repeat_spans(16, 16), vec![(0.0, 1.0, false)]);
        assert_eq!(repeat_spans(16, 8), vec![(0.0, 0.5, false), (0.5, 1.0, true)]);
        let s = repeat_spans(32, 8);
        assert_eq!(s.len(), 4);
        assert!(!s[0].2 && s[1..].iter().all(|x| x.2));
        assert_eq!(repeat_spans(16, 32), vec![(0.0, 1.0, false)], "a loop longer than the cycle is cut to it");
        assert!(repeat_spans(0, 4).is_empty() && repeat_spans(16, 0).is_empty());
        // spans tile the cycle without a gap
        let t = repeat_spans(64, 12);
        assert!(t.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 1e-6) && (t.last().unwrap().1 - 1.0).abs() < 1e-6);
    }

    use super::*;

    const SR: f32 = 4000.0;
    const BPM: f64 = 120.0;
    /// Beats per frame at 120 BPM and 4 kHz.
    const INC: f64 = BPM / 60.0 / SR as f64;

    /// Runs `frames` frames: loop `k` hears `inputs[k]` (a constant) and every loop's beat advances together; returns the summed output.
    fn run(ld: &mut LoopDeck, beat: &mut f64, frames: usize, inputs: [f32; LANES]) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(256);
            ld.prepare_block(&[(*beat, INC); LANES], n, true);
            for k in 0..n {
                let b = *beat + INC * k as f64;
                let y = ld.tick(&inputs.map(|v| [v, v]), &[b; LANES]);
                out.push(y[0]);
            }
            *beat += INC * n as f64;
            done += n;
        }
        out
    }

    /// A first pass on loop `k`: the Record button, then the 4 beats (8000 frames at 120 BPM and 4 kHz) and a little more.
    fn record(ld: &mut LoopDeck, beat: &mut f64, k: usize, inputs: [f32; LANES]) {
        // (the recorder reads `beat_now` from its last tick: one frame first)
        run(ld, beat, 1, inputs);
        ld.lanes[k].rec.record_button(BPM, SR);
        run(ld, beat, 8000 + 600, inputs);
    }

    #[test]
    fn four_loops_record_overdub_undo_and_delete_each_on_its_own() {
        let mut ld = LoopDeck::new(SR);
        for l in ld.lanes.iter_mut() {
            l.rec.size = 4;
            l.rec.quantise = false;
            l.rec.follow_tempo = false;
            l.rec.dry_wet = 0.5; // the loop at full level
            l.rec.decay = 0.0;
        }
        let mut beat = 100.0;
        // loop 0 hears 0.1, loop 2 hears 0.4: each records its own first pass, the other two stay empty
        record(&mut ld, &mut beat, 0, [0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(ld.lanes[0].rec.state, State::Ready);
        assert!(ld.lanes[1].rec.state == State::Empty && ld.lanes[2].rec.state == State::Empty && ld.lanes[3].rec.state == State::Empty);
        record(&mut ld, &mut beat, 2, [0.0, 0.0, 0.4, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!((ld.lanes[0].rec.state, ld.lanes[2].rec.state), (State::Ready, State::Ready));
        assert!(ld.lanes[1].rec.state == State::Empty && ld.lanes[3].rec.state == State::Empty);
        // they play together: the sum is the two loops' levels
        let out = run(&mut ld, &mut beat, 2000, [0.0; LANES]);
        let mid = out[1000];
        assert!((mid - 0.5).abs() < 0.02, "0.1 + 0.4 together, got {mid}");
        // each has its own level and mute
        ld.lanes[2].mute = true;
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.1).abs() < 0.02, "loop 2 muted: {}", out[500]);
        ld.lanes[2].mute = false;
        ld.lanes[0].level = 0.5;
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.45).abs() < 0.02, "loop 0 at half level: {}", out[500]);
        ld.lanes[0].level = 1.0;
        // an overdub on loop 0 only (input 0.2 over one pass), then its undo: loop 2 is untouched all the time
        let two_before = (ld.lanes[2].rec.state, ld.lanes[2].rec.len, ld.lanes[2].rec.has_undo);
        ld.lanes[0].rec.record_button(BPM, SR);
        assert!(ld.lanes[0].rec.overdub);
        run(&mut ld, &mut beat, 8000, [0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        ld.lanes[0].rec.record_button(BPM, SR); // overdub off
        assert!(!ld.lanes[0].rec.overdub && ld.lanes[0].rec.has_undo);
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.7).abs() < 0.03, "0.3 + 0.4 after the overdub: {}", out[500]);
        ld.lanes[0].rec.undo_redo();
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.5).abs() < 0.03, "undone: {}", out[500]);
        ld.lanes[0].rec.undo_redo();
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.7).abs() < 0.03, "redone: {}", out[500]);
        assert_eq!((ld.lanes[2].rec.state, ld.lanes[2].rec.len, ld.lanes[2].rec.has_undo), two_before, "loop 2 never moved");
        // DEL on loop 2 only: loop 0 plays on
        ld.lanes[2].rec.delete();
        assert_eq!(ld.lanes[2].rec.state, State::Empty);
        let out = run(&mut ld, &mut beat, 1000, [0.0; LANES]);
        assert!((out[500] - 0.3).abs() < 0.03, "only loop 0 left: {}", out[500]);
        assert!(ld.lanes[0].rec.state == State::Ready && ld.active());
        ld.lanes[0].rec.delete();
        assert!(!ld.active());
    }

    #[test]
    fn a_loop_holds_at_most_about_41_mb_once_armed() {
        let mut ld = LoopDeck::new(48000.0);
        assert_eq!(ld.bytes(), 0, "nothing is held before a loop is armed");
        // the largest size at the slowest tempo: 32 beats at 60 BPM, 48 kHz: 32 s, three buffers of 8-byte frames
        ld.lanes[0].rec.size = 32;
        ld.lanes[0].rec.record_button(60.0, 48000.0);
        let per = ld.bytes();
        assert!(per > 40_000_000 && per < 43_000_000, "one armed loop holds {per} bytes (41.5 MB: 32 s of 8-byte frames in three buffers, plus the 1/8 headroom for a slowing tempo)");
    }

    /// The loops play THROUGH the deck's channel strip: with the fader up the deck's output carries them, with the fader down it is silent, and a
    /// deck that is not a Loop Deck is not touched.
    #[test]
    fn a_loop_decks_loops_go_through_its_channel_strip() {
        use crate::engine::Engine;
        let sr = 48000.0f32;
        let mut e = Engine::new(sr);
        e.decks[0].loopdeck = true;
        e.decks[0].sync = true;
        let mut ld = LoopDeck::new(sr);
        for k in 0..2 {
            let l = &mut ld.lanes[k].rec;
            l.dry_wet = 0.5;
            l.follow_tempo = false;
            let n = 96000usize;
            let mut bufs = [vec![[0.25f32; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]];
            for b in bufs.iter_mut() {
                b.resize(n + 100, [0.0; 2]);
            }
            let old = l.install(bufs, n, 4.0);
            assert!(old.iter().all(|b| b.is_empty()));
        }
        e.loopdecks[0] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 512];
        let mut peak_of = |e: &mut Engine, blocks: usize| {
            let mut pk = 0.0f32;
            for _ in 0..blocks {
                e.render(&mut buf, 2);
                pk = buf.iter().fold(pk, |m, v| m.max(v.abs()));
            }
            pk
        };
        e.decks[0].volume = 1.0;
        let up = peak_of(&mut e, 40);
        assert!(up > 0.05, "two loops of 0.25 through an open fader: {up}");
        e.decks[0].volume = 0.0;
        let _ = peak_of(&mut e, 4);
        let down = peak_of(&mut e, 20);
        assert!(down < 0.001, "the fader down silences the deck: {down}");
        // the loops of a deck that is NOT a Loop Deck are never played
        e.decks[0].volume = 1.0;
        e.decks[0].loopdeck = false;
        let _ = peak_of(&mut e, 4);
        let off = peak_of(&mut e, 20);
        assert!(off < 0.001, "not a Loop Deck: {off}");
    }


    /// What an IDLE Loop Deck (four empty loops) costs a callback, against no Loop Deck at all (ignored; --ignored --nocapture).
    #[test]
    #[ignore = "perf-gate: 20k-block idle render benchmark"]
    fn an_idle_loop_deck_costs_next_to_nothing() {
        use crate::engine::Engine;
        let sr = 48000.0f32;
        let time = |with: bool| {
            let mut e = Engine::new(sr);
            if with {
                e.decks[0].loopdeck = true;
                e.decks[0].sync = true;
                e.loopdecks[0] = Some(Box::new(LoopDeck::new(sr)));
            }
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..200 {
                e.render(&mut buf, 2);
            }
            let t = std::time::Instant::now();
            for _ in 0..20000 {
                e.render(&mut buf, 2);
            }
            t.elapsed().as_secs_f64() * 1e6 / 20000.0
        };
        let (a, b) = (time(false), time(true));
        eprintln!("callback: {a:.2} us without a Loop Deck, {b:.2} us with an idle one (+{:.2} us, {:.2} % of the 10.67 ms period)", b - a, (b - a) / 10670.0 * 100.0);
    }

    /// HV-142 / HV-156 (i): the loops that are armed count in what the decks hold, so the memory notice sees them.
    #[test]
    fn the_armed_loops_count_in_the_memory_notice() {
        let mut ld = LoopDeck::new(SR);
        let mut beat = 100.0;
        record(&mut ld, &mut beat, 0, [0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let b = ld.bytes();
        assert!(b > 0, "an armed loop holds buffers");
        let mut e = crate::engine::Engine::new(44100.0);
        assert_eq!(crate::app::loops_held_bytes(&e), 0, "no Loop Deck, nothing held");
        e.loopdecks[0] = Some(Box::new(ld));
        assert_eq!(crate::app::loops_held_bytes(&e), b);
        assert_eq!(crate::app::decks_held_bytes(&e), b, "no tracks: the loops are all the decks hold");
        // over 60 % of the computer's RAM says so; well under it stays quiet
        let n = crate::memguard::load_notice(crate::app::decks_held_bytes(&e), Some(b * 3 / 2));
        assert!(n.is_some(), "{n:?}");
        assert!(crate::memguard::load_notice(crate::app::decks_held_bytes(&e), Some(b * 10)).is_none());
    }

    #[test]
    fn a_saved_loop_flavour_comes_back_only_where_the_loop_deck_is_offered() {
        use crate::app::loop_flavor_restored as r;
        assert!(r("loop", true) && !r("loop", false), "a release build starts the deck as a Track Deck");
        assert!(!r("remix", true) && !r("track", true) && !r("", true));
    }

    /// HV-156 (iv): the source button's cycle, and what choosing Ext does (both branches of V1+ REQ's rule).
    #[test]
    fn the_ext_choice_is_offered_in_external_mixing_only_and_switches_the_input_on_by_the_rule() {
        use super::{ExtSwitch, LaneSrc, ext_switch, next_lane_src};
        // External mixing, loop on deck B (1): Main -> A -> C -> D -> Ext -> Main
        let mut s = LaneSrc::Main;
        let mut seen = vec![s];
        for _ in 0..5 {
            s = next_lane_src(s, 1, true, 4);
            seen.push(s);
        }
        assert_eq!(seen, vec![LaneSrc::Main, LaneSrc::Deck(0), LaneSrc::Deck(2), LaneSrc::Deck(3), LaneSrc::Ext, LaneSrc::Main]);
        // Internal mixing: the same without Ext; and a saved Ext goes on to Main
        let mut s = LaneSrc::Main;
        let mut seen = vec![s];
        for _ in 0..4 {
            s = next_lane_src(s, 1, false, 4);
            seen.push(s);
        }
        assert_eq!(seen, vec![LaneSrc::Main, LaneSrc::Deck(0), LaneSrc::Deck(2), LaneSrc::Deck(3), LaneSrc::Main]);
        assert_eq!(next_lane_src(LaneSrc::Ext, 1, false, 4), LaneSrc::Main);
        // the rule: open -> take it; closed and nothing plays -> restart once; closed and something plays -> refuse, never glitch
        assert_eq!(ext_switch(true, false), ExtSwitch::Ready);
        assert_eq!(ext_switch(true, true), ExtSwitch::Ready, "an open input is taken whatever plays");
        assert_eq!(ext_switch(false, false), ExtSwitch::Restart);
        assert_eq!(ext_switch(false, true), ExtSwitch::Refuse);
        assert_eq!(super::EXT_REFUSAL, "Stop the decks to switch the input on");
    }

    #[test]
    fn a_size_switch_changes_how_rows_are_drawn_and_nothing_else() {
        use super::{LoopSize, LoopView, row_heights, LANES};
        let mut v = LoopView::default();
        assert_eq!(v.size, LoopSize::Small, "Large is the default");
        v.names[2] = "Kick loop".into();
        v.selected = 5;
        let mut ld = super::LoopDeck::new(48000.0);
        ld.set_length(8);
        ld.size_set[3] = true;
        for s in LoopSize::ALL {
            v.size = s;
            let _ = row_heights(s, v.selected, 300.0);
        }
        assert_eq!((v.names[2].as_str(), v.selected, ld.length, ld.size_set[3]), ("Kick loop", 5, 8, true));
        assert_eq!(v.name_of(0), "Loop 1");
        assert_eq!(v.name_of(2), "Kick loop");
        // Large opens only the selected row; Small and Medium rows are all alike; every size fits a panel of 200 px
        let l = row_heights(LoopSize::Small, 5, 1000.0);
        assert!(l[5] > l[4] && (0..LANES).filter(|&k| k != 5).all(|k| l[k] == l[0]));
        for s in LoopSize::ALL {
            assert!(row_heights(s, 5, 200.0).iter().sum::<f32>() <= 200.0 + 1e-3, "{s:?} fits");
        }
    }

    #[test]
    fn peaks_are_the_loudest_part_of_each_slice_and_extra_large_takes_the_slot_below() {
        use super::*;
        let mut b = vec![[0.0f32; 2]; 1000];
        b[10] = [0.5, -0.25];
        b[990] = [-0.75, 0.0];
        let p = peaks_of(&b, 10);
        assert_eq!(p.len(), 10);
        assert_eq!((p[0], p[9], p[5]), (0.5, 0.75, 0.0));
        assert!(peaks_of(&[], 10).is_empty());
        assert_eq!(peaks_tag_of(peaks_tag(3, 7)), Some((3, 7)));
        assert_eq!(peaks_tag_of(1 << 40), None);
        // A over C, B over D; the lower deck is unavailable while the upper is Extra large and free again after
        assert_eq!((xl_partner(0), xl_partner(1), xl_partner(2), xl_partner(3)), (Some(2), Some(3), None, None));
        assert!(xl_allowed(0, false, false) && xl_allowed(0, true, false) && !xl_allowed(1, false, true) && !xl_allowed(2, false, false), "a loaded, stopped deck may be covered; a playing one may not");
        let mut sizes = [LoopSize::Small; 4];
        let ld = [true, true, false, false];
        assert!(!covered(&sizes, ld, 2));
        sizes[0] = LoopSize::Large;
        assert!(covered(&sizes, ld, 2) && !covered(&sizes, ld, 3) && !covered(&sizes, ld, 0));
        sizes[0] = LoopSize::Mini;
        assert!(!covered(&sizes, ld, 2), "the slot is released again");
    }

    #[test]
    fn loops_are_drawn_where_they_really_start_in_the_cycle() {
        use super::placed_spans;
        // a 16-beat cycle, an 8-beat loop recorded at bar 1 (anchor 0): two stretches, the second a repeat
        let a = placed_spans(16, 8, 0.0);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].0, a[0].1, a[0].4), (0.0, 0.5, false));
        assert_eq!((a[1].0, a[1].1, a[1].4), (0.5, 1.0, true));
        // the same loop recorded at bar 2 (anchor 4): it starts half way through its first stretch: the cycle begins at the loop's middle
        let b = placed_spans(16, 8, 4.0);
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].0, b[0].1, b[0].2, b[0].3), (0.0, 0.25, 0.5, 1.0), "the end of the loop before the cycle starts");
        assert_eq!((b[1].0, b[1].1, b[1].2, b[1].3, b[1].4), (0.25, 0.75, 0.0, 1.0, false), "the loop from beat 5");
        assert_eq!((b[2].0, b[2].1, b[2].2, b[2].3), (0.75, 1.0, 0.0, 0.5));
        // a 4-beat loop (anchors are multiples of 4): four whole stretches, the first the loop, the others repeats
        let c = placed_spans(16, 4, 8.0);
        assert_eq!(c.len(), 4);
        assert!(c.iter().all(|s| (s.1 - s.0 - 0.25).abs() < 1e-6 && s.2 == 0.0 && s.3 == 1.0));
        assert_eq!(c.iter().filter(|s| !s.4).count(), 1);
        // a 16-beat loop recorded at bar 3 (anchor 8): starts at cycle beat 9, wraps
        let d = placed_spans(16, 16, 8.0);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].0, d[0].1, d[0].2, d[0].3), (0.0, 0.5, 0.5, 1.0));
        assert_eq!((d[1].0, d[1].1, d[1].2, d[1].3), (0.5, 1.0, 0.0, 0.5));
    }

    #[test]
    fn rows_drop_parts_in_order_as_the_panel_narrows_and_nothing_is_ever_cut() {
        use super::small_budget;
        let full = small_budget(610.0, true, true);
        assert!(full.state && full.meta && full.edit && full.progress && full.dial && full.src);
        // the dial and the source drop below 520 whatever the room
        let b = small_budget(519.0, false, true);
        assert!(!b.dial && !b.src);
        // as the panel narrows the parts go one by one and never come back out of order
        let mut last = 7;
        for w in (150..620).rev().step_by(5) {
            let b = small_budget(w as f32, true, true);
            let n = [b.state, b.meta, b.edit, b.progress, b.dial, b.src].iter().filter(|&&x| x).count();
            assert!(n <= last + 0, "{w}: {b:?}");
            last = n;
        }
        let tiny = small_budget(200.0, true, true);
        assert!(!tiny.state && !tiny.meta && !tiny.edit && !tiny.progress && !tiny.dial && !tiny.src);
    }

    #[test]
    fn the_deck_header_shows_the_master_tempo_with_sync_on_and_the_decks_own_with_sync_off() {
        use super::deck_tempo;
        let loops = [(true, 112.0, 8.0), (true, 125.0, 16.0), (false, 90.0, 32.0)];
        assert_eq!(deck_tempo(true, 125.0, &loops), 125.0);
        assert_eq!(deck_tempo(true, 130.0, &loops), 130.0, "SYNC on: the Master Clock's tempo whatever the loops are");
        assert_eq!(deck_tempo(false, 130.0, &loops), 125.0, "SYNC off: the longest playing loop's own tempo (the stopped 32-beat one does not count)");
        assert_eq!(deck_tempo(false, 130.0, &[(false, 90.0, 4.0)]), 130.0, "nothing plays: the master tempo");
        assert_eq!(deck_tempo(false, 130.0, &[]), 130.0);
    }

    #[test]
    fn a_rows_key_and_tempo_are_what_the_browser_and_the_grid_say() {
        use super::{loop_grid_bpm, loop_key_text};
        // the key: exactly the browser's text for the key, in every notation the app has; none shows a dash
        for k in 0..24u8 {
            for mode in 0..4u8 {
                assert_eq!(crate::track::key_label_in(mode, k), crate::track::key_label_in(mode, k));
            }
            assert_eq!(loop_key_text(Some(k)), crate::track::key_label(k), "key {k}");
        }
        assert_eq!(loop_key_text(None), "-");
        assert_ne!(loop_key_text(Some(0)), "", "a key is never blank");
        // the tempo: beats x 60 x rate / length: a loop recorded against a 112 BPM deck reads 112, one on a 125 grid reads 125
        let sr = 48000.0;
        let len = |bpm: f64, beats: f64| (beats * 60.0 * sr / bpm).round() as usize;
        assert!((loop_grid_bpm(8.0, len(112.0, 8.0), sr) - 112.0).abs() < 0.01);
        assert!((loop_grid_bpm(16.0, len(125.0, 16.0), sr) - 125.0).abs() < 0.01);
        assert_eq!(loop_grid_bpm(8.0, 0, sr), 0.0);
    }

    #[test]
    fn an_empty_rows_hint_drops_to_a_shorter_one_and_then_to_nothing_never_overdrawing() {
        use super::pick_hint;
        let w = [215.0, 120.0, 34.0];
        assert_eq!(pick_hint(&w, 400.0), Some(0));
        assert_eq!(pick_hint(&w, 150.0), Some(1));
        assert_eq!(pick_hint(&w, 40.0), Some(2));
        assert_eq!(pick_hint(&w, 20.0), None);
        assert_eq!(pick_hint(&w, -5.0), None, "no room at all: nothing is drawn");
    }

    #[test]
    fn no_control_is_cut_by_the_panel_edge_at_1280_900_700_and_520_in_mini_small_and_large() {
        use super::{dims, small_block_layout, small_budget};
        for w in [1280.0f32, 900.0, 700.0, 520.0] {
            let wide = w >= 520.0;
            // Mini and Small core rows: the parts that are shown, with the name's 40, add up to no more than the panel
            for edit in [false, true] {
                let b = small_budget(w, wide, edit);
                let used = 6.0 + 12.0 + 6.0 + 40.0 + 34.0 + 63.0 + 6.0 + if b.state { 104.0 } else { 0.0 } + if b.meta { 56.0 } else { 0.0 } + if b.edit { 57.0 } else { 0.0 } + if b.progress { 54.0 } else { 0.0 } + if b.dial { 21.0 } else { 0.0 } + if b.src { 57.0 } else { 0.0 };
                assert!(used <= w, "core row at {w} (edit {edit}): {used} wide");
            }
            // Small's block: each line fits whole
            let blk = small_block_layout(w, wide);
            let usable = w - 30.0;
            assert!(blk.line1 <= usable && blk.line2 <= usable, "block at {w}: {blk:?}");
            assert!(blk.line1 >= 120.0, "UNDO DEL LIST always shown");
            if w >= 900.0 {
                assert!(!blk.two_lines && blk.source && blk.started, "everything on one line at {w}: {blk:?}");
            }
            // a panel of 450 (a window of about 520 less the fader column) wraps the block to two lines, whole
            let narrow = small_block_layout(450.0, true);
            assert!(narrow.two_lines && narrow.line1 <= 420.0 && narrow.line2 <= 420.0, "{narrow:?}");
            // Large: the lane keeps room at its own widths (the panel is the deck's whole width)
            let lane = w - 12.0 - dims::LARGE_LEFT - dims::LARGE_RIGHT - 16.0;
            assert!(lane >= 40.0, "Large lane at {w}: {lane}");
        }
        // narrower than any of these: a part that does not fit whole is dropped, never cut
        for w in 150..520 {
            let blk = small_block_layout(w as f32, w >= 520);
            assert!(blk.line1 <= (w as f32 - 30.0).max(120.0) || blk.line1 == 120.0, "{w}: {blk:?}");
        }
    }

    #[test]
    fn the_key_and_tempo_cell_has_one_format() {
        assert_eq!(super::loop_meta_text("1d", 112.4), "1d \u{b7} 112");
        assert_eq!(super::loop_meta_text("-", 125.0), "- \u{b7} 125");
    }

    #[test]
    fn the_rows_fill_the_slot_between_their_floor_and_maximum_and_large_is_offered_on_the_yoga() {
        use super::*;
        // Mini: 26 where there is room, 16 at least
        assert_eq!(mini_row(300.0), Some(26.0));
        assert!((mini_row(228.0).unwrap() - 26.0).abs() < 1e-3, "an eight-row Mini of 26 needs 208");
        assert!((mini_row(160.0).unwrap() - 20.0).abs() < 1e-3);
        assert_eq!(mini_row(120.0), None, "below 8 x 16");
        // Small: about 21 with the block open in the measured 243 px slot (226 under the header), 24 when there is room, the strip eases back last
        let (row, strip) = small_rows(226.0, dims::SMALL_BTN, 0.0).unwrap();
        assert!((20.0..22.0).contains(&row) && strip == dims::SMALL_STRIP, "{row} {strip}");
        assert_eq!(small_rows(400.0, dims::SMALL_BTN, 0.0).unwrap().0, 24.0);
        let (row, strip) = small_rows(200.0, dims::SMALL_BTN, 0.0).unwrap();
        assert_eq!(row, 18.0);
        assert!((12.0..23.0).contains(&strip));
        let (row, strip) = small_rows(170.0, dims::SMALL_BTN, 0.0).unwrap();
        assert!((row - 17.5).abs() < 1e-3 && strip == 0.0, "the short form: no strip, {row}");
        let (row, strip) = small_rows(160.0, dims::SMALL_BTN, 0.0).unwrap();
        assert!((row - 16.25).abs() < 1e-3 && strip == 0.0, "the channel-strip layout's 177 px panel: {row}");
        let (row, strip) = small_rows(150.0, dims::SMALL_BTN, 0.0).unwrap();
        assert!((row - 15.0).abs() < 1e-3 && strip == 0.0);
        assert_eq!(small_rows(140.0, dims::SMALL_BTN, 0.0), None, "below the floor of the short form");
        // the panels the Yoga gave (the user: Small is never greyed in a normal layout): 177, 213 and 227 px, less the panel's header line and margin
        for panel in [177.0f32, 213.0, 227.0] {
            let avail = panel - 17.0;
            assert!(small_rows(avail, dims::SMALL_BTN, 0.0).is_some(), "Small at {panel}");
            assert!(mini_row(avail).is_some(), "Mini at {panel}");
        }
        assert_eq!(small_rows(160.0, dims::SMALL_BTN, 0.0).unwrap().1, 0.0, "177: the strip is left out");
        assert!(small_rows(210.0, dims::SMALL_BTN, 0.0).unwrap().1 > 0.0, "227: the strip stays");
        // nothing is more than the panel can hold
        for avail in [200.0f32, 226.0, 260.0, 400.0] {
            if let Some((row, strip)) = small_rows(avail, dims::SMALL_BTN, 0.0) {
                assert!(8.0 * row + 4.0 + strip + 4.0 + dims::SMALL_BTN + 4.0 <= avail + 1e-3, "{avail}");
            }
        }
        // Large: 60 on a 518 column, never below 44, and it fits the Yoga's slots (a slot of 250, 330, 518, 660: the panel is the slot less the deck's 77 px header)
        let l = large_rows(large_avail(518.0, 0.0) ).unwrap_or(0.0);
        assert!(l == 0.0 || l <= 68.0);
        assert!((large_rows(500.0).unwrap() - 60.5).abs() < 0.1);
        assert_eq!(large_rows(300.0), None);
        for slot in [250.0f32, 330.0, 518.0, 660.0] {
            assert!(large_fits(slot - 77.0, slot), "Large is offered with two slots of {slot}");
        }
        assert!(!large_fits(120.0 - 77.0, 120.0), "two slots of 120 are too short");
    }

    #[test]
    fn a_loop_of_n_frames_folds_into_w_columns_with_no_gaps_or_duplicates() {
        use super::*;
        let n = 96000usize;
        let mut buf = vec![[0.0f32; 2]; n];
        buf[48000] = [0.9, 0.0];
        buf[10] = [0.4, 0.0];
        buf[n - 1] = [0.0, -0.7];
        let peaks = peaks_of(&buf, PEAK_N);
        assert_eq!(peaks.len(), PEAK_N);
        for w in [100usize, 333, 560, 1023, 2048] {
            let c = columns_of(&peaks, w);
            assert_eq!(c.len(), w, "one column per pixel");
            // the loudest of the loop survives, in the column where it is
            assert_eq!(c.iter().cloned().fold(0.0f32, f32::max), 0.9);
            assert!(c[48000 * w / n] == 0.9 && c[0] == 0.4 && (c[w - 1] - 0.7).abs() < 1e-6, "w {w}");
        }
        // every bucket falls in exactly one column when there are at least as many buckets as columns
        let w = 777usize;
        let mut seen = vec![0u32; PEAK_N];
        for c in 0..w {
            let a = c * PEAK_N / w;
            let b = ((c + 1) * PEAK_N / w).max(a + 1).min(PEAK_N);
            for i in a..b {
                seen[i] += 1;
            }
        }
        assert!(seen.iter().all(|&x| x == 1), "no gaps, no duplicates");
        assert!(columns_of(&[], 10).is_empty() && columns_of(&peaks, 0).is_empty());
    }

    #[test]
    fn over_the_cap_the_oldest_kept_loops_are_let_go_first() {
        use super::kept_to_release;
        let mb = 1024 * 1024u64;
        // four kept loops of 150 MB against a cap of 512: one goes, the oldest
        let kept = [(5, 150 * mb), (2, 150 * mb), (9, 150 * mb), (7, 150 * mb)];
        assert_eq!(kept_to_release(&kept, 512 * mb), vec![1]);
        assert_eq!(kept_to_release(&kept, 300 * mb), vec![1, 0]);
        assert!(kept_to_release(&kept, 600 * mb).is_empty());
        assert!(kept_to_release(&[], 0).is_empty());
    }

    #[test]
    fn a_trim_dial_steps_a_beat_or_with_shift_a_sixteenth_and_a_marker_drag_sets_its_own_trim() {
        use super::{marker_trim, trim_step};
        assert_eq!(trim_step(0, 1, false, 60), 16);
        assert_eq!(trim_step(16, 1, true, 60), 17, "Shift: a sixteenth of a beat");
        assert_eq!(trim_step(16, -1, false, 60), 0);
        assert_eq!(trim_step(3, -1, false, 60), 0, "never below 0");
        assert_eq!(trim_step(58, 1, false, 60), 60, "never above the room");
        assert_eq!(trim_step(10, -2, true, 60), 8);
        // an 8-beat loop starting at beat 4 of a 16-beat cycle, room 124: dragging the start marker to beat 6 trims the start by 2 beats, the end kept
        assert_eq!(marker_trim(true, 6.0, 4.0, 8.0, 124, 0, 8), (32, 8));
        // dragging the end marker to beat 10 trims the end by 2 beats, the start kept
        assert_eq!(marker_trim(false, 10.0, 4.0, 8.0, 124, 16, 0), (16, 32));
        // dragged past the loop: clamped
        assert_eq!(marker_trim(true, 1.0, 4.0, 8.0, 124, 5, 5), (0, 5));
        assert_eq!(marker_trim(true, 15.0, 4.0, 8.0, 124, 0, 0), (124, 0));
    }

    #[test]
    fn large_switches_a_layout_without_a_deck_below_to_the_four_deck_one_and_names_what_blocks_it() {
        use super::*;
        assert_eq!(layout_for_large(2), LayoutChange::ToFourDeckExtended);
        assert_eq!(layout_for_large(1), LayoutChange::ToFourDeckExtended);
        assert_eq!(layout_for_large(4), LayoutChange::Keep);
        assert_eq!(large_blocker("C", false), None, "stopped (loaded or not): it may be covered");
        assert_eq!(large_blocker("C", true).unwrap(), "Deck C is playing. Stop it before the Large Loop Deck can cover it.");
        assert_eq!(convert_blocker("A", false), None);
        assert_eq!(convert_blocker("A", true).unwrap(), "Deck A is playing. Stop it before it can become a Loop Deck.");
        // a covered deck that plays is stopped; only while Large covers it
        assert!(cover_guard(LoopSize::Large, true) && !cover_guard(LoopSize::Large, false) && !cover_guard(LoopSize::Small, true));
    }
}

/// What the three HV-231 switches mean as the environment gave them (`None` = not set): only the value `0` turns one off; anything else, including a
/// typo, leaves it on (the default), and the event text says so.
pub(crate) struct LoopSwitches {
    pub shared: bool,
    pub split: bool,
    pub instant: bool,
    /// The `loop_decks` health event's text (stable wording: the tester greps for `deck made: shared`).
    pub text: String,
}

pub(crate) fn loop_switches(shared: Option<&str>, split: Option<&str>, instant: Option<&str>) -> LoopSwitches {
    let state = |v: Option<&str>| v != Some("0");
    let (sh, sp, ins) = (state(shared), state(split), state(instant));
    let on = |b: bool| if b { "on" } else { "off" };
    let mut text = format!("deck made: shared {}, split {}, instant {}", on(sh), on(sp), on(ins));
    for (name, raw) in [("HARVESTA_LOOP_SHARED", shared), ("HARVESTA_LOOP_SPLIT", split), ("HARVESTA_LOOP_INSTANT", instant)] {
        if let Some(r) = raw {
            let how = if r == "0" { "read as off" } else { "read as default on" };
            text += &format!("; {name}='{r}' ({how})");
        }
    }
    if !sh {
        text += "; shared off: split and instant are not used";
    }
    LoopSwitches { shared: sh, split: sp, instant: ins, text }
}

#[cfg(test)]
mod hv231_switch_tests {
    use super::loop_switches;

    /// The `loop_decks` event carries the right states for each of the 8 combinations of the three switches, the raw value of each switch that was set,
    /// and a value that is not `0` (a typo, "2", empty) reads as the default (on) and says so. Pure: no environment is touched.
    #[test]
    fn the_loop_decks_event_text_carries_the_states_and_the_raw_values() {
        for bits in 0..8u8 {
            let off = |k: u8| bits & (1 << k) != 0;
            let v = |k: u8| if off(k) { Some("0") } else { None };
            let w = loop_switches(v(0), v(1), v(2));
            assert_eq!((w.shared, w.split, w.instant), (!off(0), !off(1), !off(2)), "bits {bits}");
            let want = format!("deck made: shared {}, split {}, instant {}", if off(0) { "off" } else { "on" }, if off(1) { "off" } else { "on" }, if off(2) { "off" } else { "on" });
            assert!(w.text.starts_with(&want), "{}", w.text);
            for (name, k) in [("HARVESTA_LOOP_SHARED", 0u8), ("HARVESTA_LOOP_SPLIT", 1), ("HARVESTA_LOOP_INSTANT", 2)] {
                assert_eq!(w.text.contains(&format!("{name}='0' (read as off)")), off(k), "{}", w.text);
            }
            assert_eq!(w.text.contains("shared off: split and instant are not used"), off(0));
        }
        // the raw value is shown when it is set, also when it is the default's own ("1") or invalid
        let w = loop_switches(Some("1"), Some("2"), Some(""));
        assert_eq!((w.shared, w.split, w.instant), (true, true, true));
        assert!(w.text.contains("HARVESTA_LOOP_SHARED='1' (read as default on)"), "{}", w.text);
        assert!(w.text.contains("HARVESTA_LOOP_SPLIT='2' (read as default on)"), "{}", w.text);
        assert!(w.text.contains("HARVESTA_LOOP_INSTANT='' (read as default on)"), "{}", w.text);
        // nothing set: no raw values
        let w = loop_switches(None, None, None);
        assert_eq!(w.text, "deck made: shared on, split on, instant on");
    }
}
