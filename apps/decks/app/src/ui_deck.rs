//! Track decks: the five deck sizes, the configurable deck header, transport, loop controls,
//! key lock, waveform and stripe, and the Advanced Panel with its CUE, MOVE and GRID pages.
//! Rules and manual line numbers: MECHANICS.md, "Decks and transport (manual)".

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::{App, Layout, deck_name};
use crate::engine::{BEND_AMOUNT, Deck, Engine, HOTCUES, LOOP_LABELS, LOOP_SIZES, NDECKS, TEMPO_RANGES};
use crate::grid::{self, CueType};
use crate::track::key_label;
use crate::transport::{MOVE_MODES, MoveMode, MoveSize};
use crate::wave::{StemRows, WaveOpts, draw_overview, draw_waveform, draw_waveform_with, fmt_time};
use crate::widgets::*;

// ---------------------------------------------------------------- deck sizes

/// Deck sizes per deck pair (manual 440-526, 6896-6900).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeckSize {
    Micro,
    Small,
    Essential,
    Full,
    Advanced,
    /// Small deck whose waveform sits in the stack above the decks (manual 528-543).
    ParallelSlim,
    /// Full deck whose waveform sits in the stack above the decks (manual 545-560).
    ParallelFull,
}
/// The seven deck sizes in the order of the Decks Layout list (manual 443).
pub const DECK_SIZES: [DeckSize; 7] =
    [DeckSize::Micro, DeckSize::Small, DeckSize::Essential, DeckSize::Full, DeckSize::Advanced, DeckSize::ParallelSlim, DeckSize::ParallelFull];
impl DeckSize {
    pub fn name(self) -> &'static str {
        match self {
            DeckSize::Micro => "Micro",
            DeckSize::Small => "Small",
            DeckSize::Essential => "Essential",
            DeckSize::Full => "Full",
            DeckSize::Advanced => "Advanced",
            DeckSize::ParallelSlim => "Parallel Slim",
            DeckSize::ParallelFull => "Parallel Full",
        }
    }
    pub fn from_name(s: &str) -> Option<DeckSize> {
        DECK_SIZES.iter().copied().find(|d| d.name() == s)
    }
    /// Double-click in the deck header: the next size (manual 431-435).
    pub fn next(self) -> DeckSize {
        DECK_SIZES[(DECK_SIZES.iter().position(|&d| d == self).unwrap_or(0) + 1) % DECK_SIZES.len()]
    }
    /// Waveform inside the deck: Essential, Full and Advanced only (manual 2453-2456); the
    /// Parallel sizes show it in the stack above the decks.
    pub fn has_wave(self) -> bool {
        matches!(self, DeckSize::Essential | DeckSize::Full | DeckSize::Advanced)
    }
    /// The waveform stacks above the decks (Parallel Slim, Parallel Full).
    pub fn is_parallel(self) -> bool {
        matches!(self, DeckSize::ParallelSlim | DeckSize::ParallelFull)
    }
    /// Full deck header with all three rows (Full, Advanced, Parallel Full); the others show the
    /// first row (Parallel Slim, manual 528-543).
    pub fn full_header(self) -> bool {
        matches!(self, DeckSize::Full | DeckSize::Advanced | DeckSize::ParallelFull)
    }
    /// The loop controls are part of the full deck (manual 990-1025); Small, Micro and Parallel
    /// Slim hide them.
    pub fn has_loops(self) -> bool {
        self.has_wave() || matches!(self, DeckSize::ParallelFull | DeckSize::Small)
    }
}
/// Default deck size of each screen layout, as Traktor saves them (review 1.F1, 5.F3):
/// Essential = Essential, Extended = Advanced, Mixer = Full, Parallel = Parallel Full (a Full
/// deck whose waveform sits above the decks), Preparation = one Full deck, Browser = Micro.
pub fn default_sizes(l: Layout) -> [DeckSize; 2] {
    match l {
        Layout::Essential => [DeckSize::Essential; 2],
        Layout::Extended => [DeckSize::Advanced; 2],
        // HV-290 (user's screenshot, 29 Nov): the Mixer layout's decks are Advanced (324 px), so the mixer is tall enough for PAN under the headphone button
        Layout::Mixer => [DeckSize::Advanced; 2],
        Layout::Parallel => [DeckSize::ParallelFull; 2],
        Layout::Preparation => [DeckSize::Full; 2],
        Layout::Browser => [DeckSize::Micro; 2],
        Layout::Vinyl => [DeckSize::Essential; 2],
    }
}

/// The deck letter menu (review 1.F2): deck flavours and playback sources, with `false` where
/// Harvesta has no such thing (greyed). Track and Stem Deck (rc.33) on Internal Playback.
pub const DECK_FLAVORS: [(&str, bool); 5] = [("Track Deck", true), ("Remix Deck", true), ("Stem Deck", true), ("Live Input", true), ("Loop Deck", true)];
pub const DECK_SOURCES: [(&str, bool); 2] = [("Internal Playback", true), ("Scratch Control", false)];
/// Menu text with the diamond of a checked item.
fn menu_check(on: bool, name: &str) -> String {
    if on { format!("\u{25C6} {name}") } else { format!("    {name}") }
}

/// Deck geometry in pixels, Traktor Pro 4.4.1 at 96 dpi (reference/visual/review.md section 1.2).
/// Traktor does not scale its deck with the window, so these are fixed pixel sizes.
/// Header with one row (Micro, Small, Essential).
const HDR1: f32 = 30.0;
/// Full header: cover and three rows of fields.
const HDR3: f32 = 76.0;
/// Essential deck (Traktor's Essential layout, reference/visual/traktor-4.4.1/05-layouts/essential.png):
/// a 40 px header, a 121 px waveform and a 43 px stripe, so it is as tall as a Full deck (274).
const HDR_ESS: f32 = 40.0;
const STRIPE_ESS: f32 = 43.0;
const STRIPE_SMALL: f32 = 55.0;
const WAVE_ESS: f32 = 121.0;
/// Micro deck (Traktor's Browser layout, reference/picture-26.jpg): 74 px, a 38 px header, the
/// play button and stripe in a 29 px row, and 7 px under it.
const HDR_MICRO: f32 = 38.0;
const STRIPE_MICRO: f32 = 29.0;
const MICRO_H: f32 = 74.0;
/// Micro play button: 59 px wide, the stripe 3 px after it.
const MICRO_PLAY_W: f32 = 59.0;
const MICRO_PLAY_BG: Color32 = Color32::from_rgb(0x32, 0x32, 0x32);
/// SYNC / MASTER row.
const ROW: f32 = 19.0;
/// HV-156 (layout): the height of a Loop Deck's header line (SYNC, MASTER, the info, the loop length and the deck letter).
const LOOP_HDR: f32 = 26.0;
/// HV-122: the STEM button's width in the SYNC row (SYNC and MASTER are 59).
const STEM_BTN_W: f32 = 50.0;
/// HV-230 stage 2: the Loop Deck's key lock button (the note).
const LOOP_KEY_W: f32 = 50.0;

/// HV-122: what a press of STEM asks for: a Stem Deck becomes a Track Deck, anything else a Stem Deck.
pub fn stem_toggle_target(is_stem: bool) -> crate::ui_remix::Flavor {
    if is_stem { crate::ui_remix::Flavor::Track } else { crate::ui_remix::Flavor::Stem }
}
/// HV-064 (Traktor 4.4.1 Parallel capture): without a waveform between them, the SYNC row and the
/// stripe of a full-header deck are 4 px apart.
const NOWAVE_GAP: f32 = 4.0;
/// Overview stripe.
const STRIPE_H: f32 = 33.0;
/// Transport buttons.
const BTN_H: f32 = 31.0;
/// Gap between the stripe and the block with the transport.
const GAP: f32 = 12.0;
/// Space above and below the transport buttons.
const BTN_PAD: f32 = 4.0;
/// The block under the stripe without the Advanced Panel: transport buttons and their padding.
const BLOCK_H: f32 = BTN_PAD + BTN_H + BTN_PAD;
/// Extra height of the Advanced Panel below the transport: gap 11 + hotcue bar 17 + cue row 26
/// replace the 4 px of padding under the buttons.
const ADV_H: f32 = 50.0;
/// Space between the transport buttons and the hotcue bar.
const ADV_GAP: f32 = 11.0;
/// Hotcue bar and cue row of the CUE page.
const HOTCUE_H: f32 = 17.0;
const CUEROW_H: f32 = 26.0;
/// Smallest waveform the layout allows.
const WAVE_MIN: f32 = 40.0;
/// Waveform height a deck asks for (the rest of the panel is added to it).
const WAVE_WANT: f32 = 95.0;
/// Left margin of the deck content, and the column at the right that holds the deck letter,
/// the tempo fader and the Advanced Panel button and tabs.
const PAD_L: f32 = 14.0;
const RCOL: f32 = 46.0;
/// Gap between the content and the right column.
const RGAP: f32 = 3.0;
/// Margin between the right column and the deck's right edge (Traktor: the tempo fader handle
/// ends 11 px before the line that ends the deck, in every layout).
const RMARGIN: f32 = 11.0;
/// The black lines between the decks and the mixer, and above and below them (Traktor: 2 px).
pub const DECKS_GAP: f32 = 2.0;
/// Traktor's window has a 3 px black frame inside its border, round every section.
pub const WINDOW_EDGE: f32 = 3.0;
/// Tempo fader track: 126 px, from 1 px below the header (Traktor y 238-363).
const TEMPO_H: f32 = 126.0;
/// The Essential deck's tempo fader is longer (Traktor 4.4.1: 162 px from just under the header).
const TEMPO_H_ESSENTIAL: f32 = 162.0;
/// Width of the Advanced Panel button and of its MOVE / CUE / GRID tabs (Traktor x 1808-1846).
const ADV_TAB_W: f32 = 38.0;
/// Key Lock control at the right of the stripe: semitone arrows around the key block.
const KEY_W: f32 = 60.0;
/// The dim ‹ › of the Key Lock control (#5a5a5a).
const KEY_ARROW: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
/// Distance between the two right-hand header columns.
const HDR_COL_GAP: f32 = 88.0;
/// FLX while the Flux timeline runs: the box pulses between the accent blue and this (#3460a3).
const FLUX_PULSE: Color32 = Color32::from_rgb(0x34, 0x60, 0xa3);
/// The PLAY button lights only while the deck really plays, not during a CUE or hotcue hold.
fn real_play(deck: &Deck) -> bool {
    deck.playing && deck.hold.is_none()
}

/// Cap height of the default font as a part of its size. Traktor's text is specified by cap
/// height (review.md 1.2), egui's by font size.
const CAP_RATIO: f32 = 0.693;
fn cap_fs(cap: f32) -> f32 {
    cap / CAP_RATIO
}
/// Anchor y that puts the caps of a text of size `fs` centred on `cap_center` when the text is
/// drawn with a vertical-centre alignment (the caps sit a little below the middle of the row).
fn cap_y(cap_center: f32, fs: f32) -> f32 {
    cap_center - 0.025 * fs
}

/// Height a deck of this size needs.
pub fn deck_height(size: DeckSize, wave: bool) -> f32 {
    let hdr = hdr_h(size);
    match size {
        DeckSize::Micro => MICRO_H,
        DeckSize::Small | DeckSize::ParallelSlim => hdr + ROW + stripe_h(size) + GAP + BLOCK_H,
        _ => {
            let want = if size == DeckSize::Essential { WAVE_ESS } else { WAVE_WANT };
            hdr + ROW + if wave && size.has_wave() { want } else if size.full_header() { NOWAVE_GAP } else { 0.0 } + stripe_h(size) + GAP + BLOCK_H + if size == DeckSize::Advanced { ADV_H } else { 0.0 }
        }
    }
}

/// Header height of a deck size.
fn hdr_h(size: DeckSize) -> f32 {
    if size.full_header() {
        HDR3
    } else if size == DeckSize::Micro {
        HDR_MICRO
    } else if matches!(size, DeckSize::Essential | DeckSize::Small) {
        HDR_ESS
    } else {
        HDR1
    }
}

/// Stripe height of a deck size.
fn stripe_h(size: DeckSize) -> f32 {
    match size {
        DeckSize::Essential => STRIPE_ESS,
        // Traktor 4.4.1 4-deck Small (HV-064): 4 px gap + 51 px strip under the SYNC row
        DeckSize::Small => STRIPE_SMALL,
        _ => STRIPE_H,
    }
}

/// Row boundaries inside a deck (y from the deck's top edge).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DeckRows {
    pub hdr: f32,
    /// SYNC row: top and bottom.
    pub sync: (f32, f32),
    /// Waveform, if the deck shows one.
    pub wave: Option<(f32, f32)>,
    pub stripe: (f32, f32),
    /// Top of the block with the transport (it runs to the bottom of the deck).
    pub block: f32,
    pub btn: (f32, f32),
    /// Hotcue bar and cue row of the Advanced Panel (Advanced only).
    pub hotcue: (f32, f32),
    pub cue_row: (f32, f32),
}

/// Rows of a deck `h` pixels high. The bottom block is anchored to the bottom edge; the waveform
/// takes the space between the SYNC row and the stripe.
pub fn deck_rows(size: DeckSize, wave: bool, h: f32) -> DeckRows {
    let hdr = hdr_h(size);
    let adv = size == DeckSize::Advanced;
    let block_h = BLOCK_H + if adv { ADV_H } else { 0.0 };
    if size == DeckSize::Micro {
        let s = (hdr, hdr + STRIPE_MICRO);
        return DeckRows { hdr, sync: (hdr, hdr), wave: None, stripe: s, block: h, btn: (h, h), hotcue: (h, h), cue_row: (h, h) };
    }
    let block = h - block_h;
    let sh_want = stripe_h(size);
    let sync = (hdr, hdr + ROW);
    let tight_wave = wave && size.has_wave() && h < hdr + ROW + WAVE_MIN + sh_want + GAP + block_h;
    let (stripe, wave) = if tight_wave {
        let sb = (block - 4.0).max(hdr + ROW + 20.0);
        let sh_avail = (sb - (hdr + ROW + 20.0)).max(16.0);
        let sh = sh_want.min(sh_avail);
        let st = (sb - sh, sb);
        let wv = (st.0 >= sync.1 + 14.0).then_some((sync.1, st.0));
        (st, wv)
    } else {
        let st = (block - GAP - sh_want, block - GAP);
        let wv = (wave && size.has_wave()).then(|| (sync.1, st.0.max(sync.1 + WAVE_MIN)));
        (st, wv)
    };
    let btn = (block + BTN_PAD, block + BTN_PAD + BTN_H);
    let hotcue = (btn.1 + ADV_GAP, btn.1 + ADV_GAP + HOTCUE_H);
    let cue_row = (hotcue.1, hotcue.1 + CUEROW_H);
    DeckRows { hdr, sync, wave, stripe, block, btn, hotcue, cue_row }
}

/// Width of the cells of the hotcue bar: `n` cells across `w` pixels with 2 px gaps.
pub fn hotcue_cell_w(w: f32, n: usize) -> f32 {
    (w - 2.0 * (n as f32 - 1.0)) / n as f32
}

// ---------------------------------------------------------------- deck header fields

/// Fields for the deck header rows (Preferences > Track Decks > Deck Header, manual 6938-6943;
/// names after the original's field list and the task: Beats / Beats to Cue use Bars per Phrase).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeaderField {
    Nothing,
    Title,
    Artist,
    Album,
    Genre,
    Label,
    Comment,
    Remixer,
    Mix,
    CatNo,
    KeyText,
    Key,
    ResultingKey,
    Bpm,
    /// BPM without the tempo bend (Traktor's "Stable BPM").
    StableBpm,
    BaseTempo,
    Tempo,
    /// Tempo offset without the tempo bend (Traktor's "Stable Tempo").
    StableTempo,
    TempoRange,
    Elapsed,
    Remaining,
    TotalTime,
    Beats,
    BeatsToCue,
    Gain,
}
pub const HEADER_FIELDS: [HeaderField; 25] = [
    HeaderField::Nothing,
    HeaderField::Title,
    HeaderField::Artist,
    HeaderField::Album,
    HeaderField::Genre,
    HeaderField::Label,
    HeaderField::Comment,
    HeaderField::Remixer,
    HeaderField::Mix,
    HeaderField::CatNo,
    HeaderField::KeyText,
    HeaderField::Key,
    HeaderField::ResultingKey,
    HeaderField::Bpm,
    HeaderField::StableBpm,
    HeaderField::BaseTempo,
    HeaderField::Tempo,
    HeaderField::StableTempo,
    HeaderField::TempoRange,
    HeaderField::Elapsed,
    HeaderField::Remaining,
    HeaderField::TotalTime,
    HeaderField::Beats,
    HeaderField::BeatsToCue,
    HeaderField::Gain,
];
impl HeaderField {
    pub fn name(self) -> &'static str {
        match self {
            HeaderField::Nothing => "Off",
            HeaderField::Title => "Title",
            HeaderField::Artist => "Artist",
            HeaderField::Album => "Release",
            HeaderField::Genre => "Genre",
            HeaderField::Label => "Label",
            HeaderField::Comment => "Comment",
            HeaderField::Remixer => "Remixer",
            HeaderField::Mix => "Mix",
            HeaderField::CatNo => "Catalog No",
            HeaderField::KeyText => "Key Text",
            HeaderField::Key => "Key",
            HeaderField::ResultingKey => "Resulting Key",
            HeaderField::Bpm => "BPM",
            HeaderField::StableBpm => "Stable BPM",
            HeaderField::BaseTempo => "Base Tempo",
            HeaderField::Tempo => "Tempo",
            HeaderField::StableTempo => "Stable Tempo",
            HeaderField::TempoRange => "Tempo Range",
            HeaderField::Elapsed => "Elapsed Time",
            HeaderField::Remaining => "Remaining Time",
            HeaderField::TotalTime => "Total Time",
            HeaderField::Beats => "Beats",
            HeaderField::BeatsToCue => "Beats to Cue",
            HeaderField::Gain => "Gain",
        }
    }
    pub fn from_name(s: &str) -> Option<HeaderField> {
        // the names of before B19: Album is Traktor's Release, Nothing its Off
        let s = match s {
            "Album" => "Release",
            "Nothing" => "Off",
            s => s,
        };
        HEADER_FIELDS.iter().copied().find(|f| f.name() == s)
    }
}
/// Default header, a 3x3 grid as in Traktor Pro 4.4.1 (review.md 1.V2, 6.F4): title, artist,
/// release on the left; remaining time and stable BPM, total time and stable tempo, then the
/// label across both right columns (a row whose last field is Off gives its middle field the
/// right edge).
pub const DEFAULT_HEADER: [[HeaderField; 3]; 3] = [
    [HeaderField::Title, HeaderField::Remaining, HeaderField::StableBpm],
    [HeaderField::Artist, HeaderField::TotalTime, HeaderField::StableTempo],
    [HeaderField::Album, HeaderField::Label, HeaderField::Nothing],
];
/// Saved header rows of the earlier default (names as `deck_header{row}` stores them): they are
/// replaced by the new default when preferences load, so existing installs get the new header.
pub fn is_old_default_header_row(row: usize, saved: &str) -> bool {
    matches!(
        (row, saved),
        (1, "Artist,Elapsed Time,Tempo") | (2, "Album,Resulting Key,Base Tempo")
    )
}

/// What the deck says about its song's stems: the status's own words while they are queued or running, nothing
/// when they are ready or not asked for (HV-098).
pub fn stems_note_text(st: &crate::stemjobs::StemStatus) -> Option<String> {
    use crate::stemjobs::StemStatus;
    match st {
        StemStatus::Queued { .. } | StemStatus::Running { .. } => st.words(),
        StemStatus::None | StemStatus::Ready => None,
    }
}

/// What the deck itself says about its stems, on its waveform (the user, 25 Nov: "a minute with no status"; the look54 log: no
/// model installed, rough stems heard, nothing said): a first line with the state and a second with what to expect or do.
/// `st` is the deck's live job (None when there is none), `elapsed` the seconds since the press, `eta` the time left once the
/// pass has moved far enough to tell, `model_missing` the stems model or runtime is not installed, `wants_stems` the deck is a
/// stem deck that has no stems (nothing to show otherwise). None says nothing. Drawn at the busy tier only; nothing polls for it.
pub fn stems_banner_lines(st: Option<&crate::livestems::LiveState>, elapsed: f64, eta: Option<f64>, model_missing: bool, wants_stems: bool) -> Option<[String; 2]> {
    const GET: &str = "Get it in Preferences > Stems model or Combine Package Manager -> Stems & Packs.";
    let Some(st) = st else {
        // a stem deck with no stems and no job: nothing is being made, and it must not look like a success
        return (wants_stems && model_missing).then(|| ["Stems model not installed: the full song plays".to_string(), GET.to_string()]);
    };
    if model_missing {
        // the rough stems are what plays: said as long as they are on the deck, finished or not
        return Some(["Stems model not installed: rough stems only".to_string(), GET.to_string()]);
    }
    if st.finished {
        return None;
    }
    let expect = "About 1 to 2 minutes; the song keeps playing".to_string();
    let first = if st.ml <= 0.0 && st.rough <= 0.0 {
        format!("Making the stems: starting, {} s", elapsed.max(0.0) as u64)
    } else if st.ml <= 0.0 {
        format!("Rough stems playing; the full stems are on their way, {} s", elapsed.max(0.0) as u64)
    } else {
        let at = match eta {
            Some(s) => format!("{:.0} %, {}", st.ml * 100.0, crate::stemjobs::eta_words(s)),
            None => format!("{:.0} %", st.ml * 100.0),
        };
        if st.rough > 0.0 { format!("Rough stems playing; the full stems: {at}") } else { format!("Making the stems: {at}") }
    };
    Some([first, expect])
}

/// Why the stems model check ran (it is event-based: nothing polls the disk).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModelCheck {
    /// The first time the deck needs the answer (the start).
    Start,
    /// STEM was pressed.
    StemPress,
    /// A model download finished.
    DownloadDone,
    /// Preferences closed (the model may have been put in place by hand).
    PrefsClosed,
}

/// 0 = not checked yet, 1 = the model and runtime are there, 2 = missing.
static MODEL_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// How many checks have run (the tests count them).
static MODEL_CHECKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Looks at the stems model and runtime now (two file checks), because `why` happened.
pub fn recheck_stems_model(_why: ModelCheck) {
    use std::sync::atomic::Ordering::Relaxed;
    MODEL_CHECKS.fetch_add(1, Relaxed);
    MODEL_STATE.store(if crate::stems::can_separate() { 1 } else { 2 }, Relaxed);
}

/// The last answer: the stems model or runtime is not installed.
fn stems_model_missing() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    if MODEL_STATE.load(Relaxed) == 0 {
        recheck_stems_model(ModelCheck::Start);
    }
    MODEL_STATE.load(Relaxed) == 2
}

/// A download that finished while the model was marked missing: look again (one atomic read per frame the page is open).
pub fn model_download_may_have_finished() {
    if MODEL_STATE.load(std::sync::atomic::Ordering::Relaxed) == 2 {
        recheck_stems_model(ModelCheck::DownloadDone);
    }
}

/// Does this deck have its own waveform inside it (where the big banner is drawn)? Micro, Small and the Parallel sizes have none:
/// their stems say go on the overview stripe.
pub fn deck_has_own_wave(size: DeckSize, stacked: bool, loop_deck: bool) -> bool {
    loop_deck || (size.has_wave() && !stacked)
}

/// Where to get the stems model (said after the main line when the stripe has room).
pub const STEMS_WHERE: &str = "Preferences > Stems model or Packs";

/// The one-line form of `stems_banner_lines` for a deck's overview stripe (Micro, Small, Parallel): every state of the banner, as
/// short as it can be said, and where to get the model for the missing-model states (drawn after it when it fits).
pub fn stems_short_line(st: Option<&crate::livestems::LiveState>, elapsed: f64, eta: Option<f64>, model_missing: bool, wants_stems: bool) -> Option<(String, Option<&'static str>)> {
    let Some(st) = st else {
        return (wants_stems && model_missing).then(|| ("Stems model missing: the full song plays".to_string(), Some(STEMS_WHERE)));
    };
    if model_missing {
        return Some(("Stems model missing: rough stems only".to_string(), Some(STEMS_WHERE)));
    }
    if st.finished {
        return None;
    }
    let secs = elapsed.max(0.0) as u64;
    let left = |eta: Option<f64>| eta.map(|s| format!(", {}", crate::stemjobs::eta_words(s))).unwrap_or_default();
    let line = if st.ml <= 0.0 && st.rough <= 0.0 {
        format!("Making stems: starting, {secs} s (1 to 2 min)")
    } else if st.ml <= 0.0 {
        format!("Rough stems playing; full ones coming, {secs} s")
    } else if st.rough > 0.0 {
        format!("Rough stems playing; full: {:.0} %{}", st.ml * 100.0, left(eta))
    } else {
        format!("Making stems: {:.0} %{}", st.ml * 100.0, left(eta))
    };
    Some((line, None))
}

/// The progress line's length, 0..1, of a running pass.
pub fn stems_note_progress(st: &crate::stemjobs::StemStatus) -> Option<f32> {
    match st {
        crate::stemjobs::StemStatus::Running { pct, .. } => Some((*pct as f32).clamp(0.0, 1.0)),
        _ => None,
    }
}

// ---------------------------------------------------------------- advanced panel

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AdvPage {
    Move,
    Cue,
    Grid,
}
pub const ADV_PAGES: [AdvPage; 3] = [AdvPage::Move, AdvPage::Cue, AdvPage::Grid];
impl AdvPage {
    pub fn name(self) -> &'static str {
        match self {
            AdvPage::Move => "MOVE",
            AdvPage::Cue => "CUE",
            AdvPage::Grid => "GRID",
        }
    }
    pub fn from_name(s: &str) -> Option<AdvPage> {
        ADV_PAGES.iter().copied().find(|p| p.name() == s)
    }
}

/// Per-deck user interface state.
pub struct DeckUi {
    /// Waveform zoom -1..+1 (Deck.Default.Zoom = -0.75, sub_140c04fe0).
    pub zoom: [f32; NDECKS],
    pub adv_page: [AdvPage; NDECKS],
    /// Per deck pair: the Advanced Panel was opened from Parallel Full (the waveform stays in the stack).
    pub adv_from_parallel: [bool; 2],
    pub move_mode: [MoveMode; NDECKS],
    pub move_size: [MoveSize; NDECKS],
    pub map_mode: [bool; NDECKS],
    /// First loop size shown in the loop size control.
    pub loop_win: [usize; NDECKS],
    /// The loop size window was first placed (it then opens with the selected size in view).
    pub loop_win_set: [bool; NDECKS],
    pub rename: Option<(usize, String)>,
    pub bpm_edit: Option<(usize, String)>,
    pub taps: [Vec<f64>; NDECKS],
    /// Seconds a tempo bend button has been held (Tempo Bend Progressive Sensitivity).
    pub bend_held: [f32; NDECKS],
    /// Deck header dragged onto another deck (Duplicate Deck).
    pub drag_from: Option<usize>,
    /// Cue / grid edits already written to the collection.
    pub edits_seen: [u64; NDECKS],
    /// A deck size changed: save the preferences.
    pub save: bool,
    /// HV-081: a stem deck's stem controls hidden (Traktor 4's small arrow button).
    pub stem_ctl_hidden: [bool; NDECKS],
}
impl Default for DeckUi {
    fn default() -> Self {
        DeckUi {
            zoom: [DEFAULT_ZOOM; NDECKS],
            adv_page: [AdvPage::Cue; NDECKS],
            adv_from_parallel: [false; 2],
            move_mode: [MoveMode::BeatJump; NDECKS],
            move_size: [MoveSize::Beats(7); NDECKS],
            map_mode: [false; NDECKS],
            loop_win: [4; NDECKS],
            loop_win_set: [false; NDECKS],
            rename: None,
            bpm_edit: None,
            taps: Default::default(),
            bend_held: [0.0; NDECKS],
            drag_from: None,
            edits_seen: [0; NDECKS],
            save: false,
            stem_ctl_hidden: [false; NDECKS],
        }
    }
}
pub const DEFAULT_ZOOM: f32 = combine_wave::DEFAULT_ZOOM;
/// Zoom step of the + and - buttons (**estimated**).
pub const ZOOM_STEP: f32 = 0.25;
/// The centred transport row of a deck alone across the window: its width and loop sizes.
const SINGLE_ROW_W: f32 = 719.0;
const SINGLE_LOOP_SIZES: usize = 6;
/// Most loop sizes shown at once: the 1/32..32 row of Traktor's deck. 64 (HV-067) is one step of
/// the arrows beyond it, so the row looks exactly as before; the arrows flash when 64 is selected.
const MAX_LOOP_CELLS: usize = 11;

/// First size of a loop size window of `vis` sizes (of `n`) that opens with `sel` in the middle
/// (Traktor's narrow deck shows ‹ 2 4 8 › with the 4 selected).
fn loop_window_start(sel: usize, vis: usize, n: usize) -> usize {
    // with only the largest size (64, HV-067) left out, the window opens on the 1/32 end as it
    // did when 1/32..32 was the whole row; the right arrow reaches 64
    if vis + 1 == n && sel < vis {
        return 0;
    }
    sel.saturating_sub(vis / 2).min(n.saturating_sub(vis))
}
/// The narrowest transport row at full button sizes.
const NARROWEST_ROW: f32 = 371.0;
/// Tempo Bend Progressive: the bend grows while held, up to this many times (**estimated**).
const PROGRESSIVE_MAX: f32 = 4.0;
const PROGRESSIVE_RATE: f32 = 1.5;
/// Track End Warning flash rate: Traktor 4.4.1 is on for about 835 ms and off for about 835 ms
/// (0.6 Hz, measured at 30 frames a second on the mini PC, rc.33; it was 2 Hz, "much faster").
const WARN_HZ: f64 = 0.6;

/// Track End Warning: the stripe's red flash is lit now. HV-073: only while the deck plays (a
/// deck stopped at its end does not flash); 0 s switches the warning off.
/// Screenshot runs only (`--end-flash`): the Track End Warning is held lit on every playing deck, for the dark-booth pictures.
pub static SHOT_FORCE_WARN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn end_warning_lit(warning_secs: u32, playing: bool, remaining: f64, time: f64) -> bool {
    if SHOT_FORCE_WARN.load(std::sync::atomic::Ordering::Relaxed) {
        return playing;
    }
    warning_secs > 0 && playing && remaining <= warning_secs as f64 && (time * WARN_HZ * 2.0).floor() as i64 % 2 == 0
}

/// Minimum heights of the mixer between the decks (the full mixer's height in the Mixer and
/// Parallel layouts before deck sizes, reference pictures 2 and 31).
const FULL_MIXER_MIN: f32 = 252.0;
const PARALLEL_MIXER_MIN: f32 = 237.0;
const MIXER4_MIN: f32 = 260.0;

impl App {
    /// Deck size of deck d in the current screen layout.
    pub fn size_of(&self, d: usize) -> DeckSize {
        self.prefs.deck_size(self.layout, d / 2)
    }
    /// The waveform of deck d sits in the stack above the decks: always in the Parallel layout,
    /// and in any layout for the Parallel Slim / Parallel Full sizes (an Advanced Panel opened
    /// from Parallel Full keeps its waveform there too).
    pub fn wave_stacked(&self, d: usize) -> bool {
        let size = self.size_of(d);
        self.layout == Layout::Parallel || size.is_parallel() || (size == DeckSize::Advanced && self.dui.adv_from_parallel[(d / 2).min(1)])
    }
    /// Decks whose waveform is in the stack above the decks (the stack has a row for each).
    pub fn stacked_decks(&self) -> Vec<usize> {
        let n = if self.layout == Layout::Parallel {
            if self.four_decks { 4 } else { 2 }
        } else {
            self.shown_decks()
        };
        (0..n).filter(|&d| self.wave_stacked(d)).collect()
    }
    /// Height of the decks area for the current layout and deck sizes.
    pub fn decks_panel_h(&self) -> f32 {
        let l = self.layout;
        let wave = |pair: usize| !self.wave_stacked(pair * 2);
        let g = DECKS_GAP;
        let h0 = deck_height(self.prefs.deck_size(l, 0), wave(0));
        // four decks: two rows, sized by Size A & B and Size C & D
        let two_rows = h0 + deck_height(self.prefs.deck_size(l, 1), wave(1)) + 3.0 * g;
        let base = match l {
            _ if self.four_decks && l.has_mixer() => two_rows.max(MIXER4_MIN),
            _ if self.four_decks => two_rows,
            Layout::Parallel => (h0 + 2.0 * g).max(PARALLEL_MIXER_MIN),
            Layout::Mixer | Layout::Extended => (h0 + 2.0 * g).max(FULL_MIXER_MIN),
            _ => h0 + 2.0 * g,
        };
        base + self.hybrid_strip_h()
    }
    pub fn wave_opts(&self, d: usize, size: DeckSize, deck: &Deck, time: f64, master_beat: Option<f64>) -> WaveOpts {
        let p = &self.prefs;
        let adv = size == DeckSize::Advanced;
        let page = self.dui.adv_page[d];
        let warn_on = deck.track.is_some() && end_warning_lit(p.warning_secs, deck.playing, deck.remaining_secs(), time);
        WaveOpts {
            zoom: self.dui.zoom[d],
            playmarker: p.playmarker as f32 / 100.0,
            grid_mode: p.grid_mode,
            bar_markers: p.bar_markers,
            minute_markers: p.minute_markers,
            grid_reset_downbeat: p.grid_reset_downbeat,
            grid_edit: (adv && page == AdvPage::Grid).then_some(p.grid_contrast),
            stripe_cues: if adv && page == AdvPage::Grid { p.stripe_cue_vis } else { 0 },
            stripe_grid: if adv && matches!(page, AdvPage::Cue | AdvPage::Move) { p.stripe_grid_vis } else { 0 },
            mouse_snap: p.mouse_snap,
            master_beat: master_beat.filter(|_| p.touch_master),
            phrase_beats: if p.touch_phrase16 { 16.0 } else { 32.0 },
            jump_step: [16.0, 8.0, 4.0, 2.0].into_iter().find(|&s| s <= deck.move_beats(self.dui.move_size[d])).unwrap_or(1.0),
            warn: warn_on,
        }
    }

    /// Text and colour of a deck header field.
    fn field_text(&self, f: HeaderField, deck: &Deck) -> Option<(String, Color32)> {
        let t = deck.track.as_ref()?;
        let e = deck.lib_idx.and_then(|i| self.entries.get(i));
        let tag = |s: Option<&String>| s.filter(|s| !s.is_empty()).map(|s| (s.clone(), DECK_TEXT));
        let key = e.and_then(|e| e.key).or(t.key);
        let p = &self.prefs;
        Some(match f {
            HeaderField::Nothing => return None,
            HeaderField::Title => (t.title.clone(), DECK_TEXT),
            HeaderField::Artist => (t.artist.clone(), DECK_TEXT),
            HeaderField::Album => return tag(e.map(|e| &e.album)),
            HeaderField::Genre => return tag(e.map(|e| &e.genre)),
            HeaderField::Label => return tag(e.map(|e| &e.label)),
            HeaderField::Comment => return tag(e.map(|e| &e.comment)),
            HeaderField::Remixer => return tag(e.map(|e| &e.remixer)),
            HeaderField::Mix => return tag(e.map(|e| &e.mix)),
            HeaderField::CatNo => return tag(e.map(|e| &e.catalog_no)),
            HeaderField::KeyText => return tag(e.map(|e| &e.key_text)),
            HeaderField::Key => {
                let k = key?;
                (key_label(k), key_color(k))
            }
            HeaderField::ResultingKey => {
                // the nearest key and the cents away from it, with or without Key Lock (manual 2408-2416)
                let k = key?;
                let (rk, cents) = grid::resulting_key(k, deck.pitch_semitones());
                (format!("{} {:+}c", key_label(rk), cents), key_color(rk))
            }
            HeaderField::Bpm | HeaderField::StableBpm | HeaderField::BaseTempo if deck.analysing => ("--".to_string(), DECK_TEXT),
            HeaderField::Bpm => (format!("{:.2}", deck.bpm()?), DECK_TEXT),
            HeaderField::StableBpm => (format!("{:.2}", deck.track_bpm()? * deck.stable_speed()), DECK_TEXT),
            HeaderField::StableTempo => (format!("{:+.1}%", (deck.stable_speed() - 1.0) * 100.0), DECK_TEXT),
            HeaderField::BaseTempo => (format!("{:.2}", deck.track_bpm()?), DECK_TEXT),
            HeaderField::Tempo => (format!("{:+.1}%", (deck.speed() - 1.0) * 100.0), DECK_TEXT),
            HeaderField::TempoRange => (format!("±{}%", deck.range as i32), DECK_TEXT),
            HeaderField::Elapsed => (fmt_time(deck.elapsed_secs()), DECK_TEXT),
            // HV-076: Traktor rounds the remaining time up (73.1 s of 180 s shows -01:47)
            HeaderField::Remaining => {
                // HV-136: in booth mode the Track End Warning (a colour flash) also puts "END" by the time
                let end = crate::darkbooth::active() && deck.playing && ((p.warning_secs > 0 && deck.remaining_secs() <= p.warning_secs as f64) || SHOT_FORCE_WARN.load(std::sync::atomic::Ordering::Relaxed));
                (format!("{}-{}", if end { "END " } else { "" }, fmt_time(deck.remaining_secs().ceil())), DECK_TEXT)
            }
            HeaderField::TotalTime => (fmt_time(t.seconds()), DECK_TEXT),
            HeaderField::Beats => (grid::beats_text(deck.grid.beats(deck.pos), p.bars_per_phrase).trim().to_string(), DECK_TEXT),
            HeaderField::BeatsToCue => {
                // beats left to the next cue point ahead (stored cues, then the floating cue)
                let ahead = deck.cues.iter().map(|c| c.pos).chain(std::iter::once(deck.cue)).filter(|&c| c > deck.pos + 1.0).min_by(|a, b| a.total_cmp(b))?;
                let n = deck.grid.beats(ahead) - deck.grid.beats(deck.pos);
                (grid::beats_text(-n, p.bars_per_phrase), DECK_TEXT)
            }
            HeaderField::Gain => (format!("{:.1} db", e.and_then(|e| e.gain_db)?), DECK_TEXT),
        })
    }

    /// One track deck in its deck size.
    /// HV-098: while the stems of the deck's song are queued or being made, the stripe says so ("preparing
    /// stems 42 %, about 3:45 left") in a small dark pill, with the progress as a thin line along its foot.
    fn stems_note(&self, ui: &Ui, stripe: Rect, lib_idx: Option<usize>) {
        let Some(path) = lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.as_ref()) else { return };
        let st = self.stems_status(path);
        let Some(text) = stems_note_text(&st) else { return };
        let p = ui.painter().with_clip_rect(stripe);
        if let Some(f) = stems_note_progress(&st) {
            let bar = Rect::from_min_size(pos2(stripe.left(), stripe.bottom() - 2.0), vec2(stripe.width() * f, 2.0));
            p.rect_filled(bar, CornerRadius::ZERO, DECK_BLUE);
        }
        let font = font(11.0);
        let galley = ui.painter().layout_no_wrap(text, font, DECK_TEXT);
        let pill = Rect::from_center_size(stripe.center(), galley.size() + vec2(14.0, 4.0));
        p.rect_filled(pill, CornerRadius::from(2.0), Color32::from_black_alpha(190));
        p.galley(pill.center() - galley.size() / 2.0, galley, DECK_TEXT);
    }

    /// A deck's stems on its overview stripe. With a waveform in the deck the stripe keeps its small status pill (the big banner is
    /// on the waveform); without one (Micro, Small, Parallel) the stripe says every state of the banner in one line.
    fn stems_stripe(&self, ui: &Ui, stripe: Rect, d: usize, lib_idx: Option<usize>, wave_in_deck: bool, wants_stems: bool) {
        if wave_in_deck {
            return self.stems_note(ui, stripe, lib_idx);
        }
        let job = self.live_stems[d].as_ref();
        let st = job.map(|j| j.state());
        let eta = st.as_ref().and_then(|s| self.live_eta[d].secs_left(s.ml));
        let Some((main, where_)) = stems_short_line(st.as_ref(), job.map_or(0.0, |j| j.elapsed_secs()), eta, stems_model_missing(), wants_stems) else {
            return self.stems_note(ui, stripe, lib_idx);
        };
        let p = ui.painter().with_clip_rect(stripe);
        let ml = st.as_ref().map_or(0.0, |s| s.ml);
        if ml > 0.0 {
            let bar = Rect::from_min_size(pos2(stripe.left(), stripe.bottom() - 2.0), vec2(stripe.width() * ml.clamp(0.0, 1.0), 2.0));
            p.rect_filled(bar, CornerRadius::ZERO, DECK_BLUE);
        }
        let font = font(11.0);
        let room = stripe.width() - 18.0;
        let mut text = main.clone();
        if let Some(w) = where_ {
            let both = format!("{main}. {w}");
            if ui.painter().layout_no_wrap(both.clone(), font.clone(), DECK_TEXT).size().x <= room {
                text = both;
            }
        }
        let galley = ui.painter().layout_no_wrap(text, font, DECK_TEXT);
        let pill = Rect::from_center_size(stripe.center(), vec2(galley.size().x.min(room) + 14.0, galley.size().y + 4.0));
        p.rect_filled(pill, CornerRadius::from(2.0), Color32::from_black_alpha(205));
        p.galley(pill.center() - galley.size() / 2.0, galley, DECK_TEXT);
    }

    /// The stems being made (or missing) for this deck, said on its waveform where the eye is (see `stems_banner_lines`).
    fn stems_banner(&self, ui: &Ui, wave: Rect, d: usize, wants_stems: bool) {
        let job = self.live_stems[d].as_ref();
        let st = job.map(|j| j.state());
        let eta = st.as_ref().and_then(|s| self.live_eta[d].secs_left(s.ml));
        let Some(lines) = stems_banner_lines(st.as_ref(), job.map_or(0.0, |j| j.elapsed_secs()), eta, stems_model_missing(), wants_stems) else { return };
        let ml = st.as_ref().map_or(0.0, |s| s.ml);
        let p = ui.painter().with_clip_rect(wave);
        let galleys: Vec<_> = lines.iter().enumerate().map(|(i, t)| ui.painter().layout_no_wrap(t.clone(), font(if i == 0 { 13.0 } else { 11.0 }), DECK_TEXT)).collect();
        let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 24.0;
        let h = galleys.iter().map(|g| g.size().y).sum::<f32>() + 14.0;
        let pill = Rect::from_center_size(pos2(wave.center().x, wave.top() + h * 0.5 + 6.0), vec2(w, h));
        p.rect_filled(pill, CornerRadius::from(3.0), Color32::from_black_alpha(205));
        let mut y = pill.top() + 7.0;
        for g in galleys {
            let x = pill.center().x - g.size().x / 2.0;
            let hgt = g.size().y;
            p.galley(pos2(x, y), g, DECK_TEXT);
            y += hgt;
        }
        if ml > 0.0 {
            let bar = Rect::from_min_size(pos2(pill.left(), pill.bottom() - 2.0), vec2(pill.width() * ml.clamp(0.0, 1.0), 2.0));
            p.rect_filled(bar, CornerRadius::ZERO, DECK_BLUE);
        }
    }

    pub fn deck(&mut self, ui: &mut Ui, r: Rect, d: usize, eng: &mut Engine) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, DECK_BG);
        // tracks dragged from the browser load when dropped here
        self.lib.ui.deck_rects[d] = Some(r);
        self.mx.slot_h[d] = r.height();
        let size = self.size_of(d);
        let time = ui.input(|i| i.time);
        let dt = crate::screen_rate::frame_dt() as f32;
        // HV-156: a Loop Deck shows its loops, SYNC and MASTER only: no tempo fader, STEM button, stripe, jump, transport or hotcue rows
        let loopd = eng.decks[d].loopdeck;
        let show_tempo = self.prefs.tempo_fader[d] && size != DeckSize::Micro && !loopd;
        // a Loop Deck always has its panel in the deck, in every layout (in the two-deck layouts the waveform of a track deck sits in a stack above the decks)
        let wave_in_deck = deck_has_own_wave(size, self.wave_stacked(d), loopd);
        let mut rows = deck_rows(size, wave_in_deck, r.height());
        if loopd {
            // HV-156 (layout): SYNC and MASTER sit on the header line with the loop length, the panel starts right under it (the empty band is gone)
            rows.hdr = LOOP_HDR;
            rows.sync = (3.0, 3.0 + ROW);
            rows.wave = Some((LOOP_HDR + 2.0, r.height() - 2.0));
        }
        // the content, and the column at the right with the deck letter, the tempo fader and the
        // Advanced Panel button and tabs
        let cr = Rect::from_min_max(pos2(r.left() + PAD_L, r.top()), pos2(r.right() - RMARGIN - RCOL - RGAP, r.bottom()));
        let rc = Rect::from_min_max(pos2(r.right() - RMARGIN - RCOL, r.top()), pos2(r.right() - RMARGIN, r.bottom()));
        // without its tempo fader the SYNC row, the waveform and the stripe take the right column
        // too (HV-025); the deck letter above and the Advanced Panel button below keep their place
        let cm = widened_content(cr, r.right() - RMARGIN, show_tempo);
        let at = |y: f32| r.top() + y;
        if ui.rect_contains_pointer(r) && ui.input(|i| i.pointer.any_pressed()) && !self.prefs.deck_focus_hw {
            self.lib.focus_deck = d;
        }
        let master_phase = eng.master_deck.filter(|&m| m != d && eng.decks[m].track.is_some()).map(|m| eng.decks[m].phase());
        let is_master = eng.master_deck == Some(d);
        let mut do_sync = false;
        let mut make_master = false;
        let mut key_match = false;
        let bend_sens = eng.bend_sens;
        let opts = self.wave_opts(d, size, &eng.decks[d], time, eng.master_beats_for(d));
        // ---- header
        let hr = Rect::from_min_size(r.min, vec2(r.width(), rows.hdr));
        self.deck_header(ui, hr, cr, d, size, eng, time);
        crate::frameprof::mark("deck: header");
        // HV-156 (layout): a Loop Deck's loop length (4, 8, 16, 32 beats) in the deck's top strip, at the right before the deck letter
        if loopd {
            let cur = eng.loopdecks[d].as_ref().map_or(crate::loopdeck::DEFAULT_DECK_LENGTH, |l| l.length);
            if self.mx.lview[d].size == crate::loopdeck::LoopSize::Large {
                let txt = self.loop_info_text(d, eng);
                ui.painter().with_clip_rect(Rect::from_min_max(pos2(cr.left(), r.top()), pos2(rc.left() - 8.0 - 4.0 * 24.0 - 70.0, r.top() + 36.0))).text(pos2(cr.left() + 128.0, r.top() + 13.0), Align2::LEFT_CENTER, txt, egui::FontId::proportional(11.0), DECK_TEXT);
            }
            let mut x = rc.left() - 8.0 - 4.0 * 22.0 - 3.0 * 2.0;
            let y = r.top() + 3.5;
            ui.painter().text(pos2(x - 6.0, y + 9.0), Align2::RIGHT_CENTER, "Loop length", egui::FontId::proportional(10.0), DECK_TEXT);
            for n in crate::loopdeck::DECK_LENGTHS {
                let br = Rect::from_min_size(pos2(x, y), vec2(22.0, 18.0));
                if deck_btn(ui, br, &format!("ld{d}_deck_len{n}"), &format!("{n}"), cur == n, DeckBtn::Text, DECK_BLUE, 10.0).on_hover_text("Every new recording on this deck is this many beats; a recorded loop keeps its own length, and a longer loop makes the deck's cycle longer").clicked() {
                    self.set_loop_deck_length(d, n, eng);
                }
                x += 24.0;
            }
        }
        // a 1 px line under the track information (HV-024)
        ui.painter().hline(r.x_range(), hr.bottom() - 0.5, egui::Stroke::new(1.0, DECK_DIVIDER));
        if show_tempo {
            let top = at(rows.hdr + 1.0);
            let tempo_h = if size == DeckSize::Essential { TEMPO_H_ESSENTIAL } else { TEMPO_H };
            let bottom = (top + tempo_h).min(at(rows.stripe.1 - 20.0)).max(top + 40.0);
            let tr = Rect::from_min_max(pos2(rc.left(), top), pos2(rc.right(), bottom));
            tempo_strip(ui, tr, d, &mut eng.decks[d], is_master);
        }
        let deck = &mut eng.decks[d];
        let has = deck.track.is_some();
        if size == DeckSize::Micro {
            // Micro: play button and stripe (manual 448-459)
            let (y0, y1) = (at(rows.stripe.0), at(rows.stripe.1));
            let pr = Rect::from_min_max(pos2(cr.left(), y0), pos2(cr.left() + MICRO_PLAY_W, y1));
            // a #323232 box without a border (Traktor), lime while playing
            ui.painter().rect_filled(pr, CornerRadius::ZERO, MICRO_PLAY_BG);
            if deck_btn(ui, pr, &format!("play{d}"), "@play", real_play(deck), DeckBtn::Lit, DECK_LIME, 14.0).clicked() {
                crate::playdiag::from("a click on the screen", || deck.toggle_play());
            }
            let or = Rect::from_min_max(pos2(pr.right() + 3.0, y0), pos2(cr.right(), y1));
            draw_overview(ui, or, d, deck, &opts);
            self.stems_stripe(ui, or, d, deck.lib_idx, wave_in_deck, self.prefs.stem_flavor[d] && deck.track.is_some() && deck.stems.is_none());
            return;
        }
        // ---- SYNC, MASTER, phase meter, tempo bend
        let y = at(rows.sync.0);
        let sync_r = Rect::from_min_size(pos2(cr.left(), y), vec2(59.0, ROW));
        // the SYNC button turns dim when the phase is shifted (manual 6798-6806)
        let off_phase = deck.sync
            && master_phase
                .map(|mp| {
                    let mut df = deck.phase() - mp;
                    if df > 0.5 {
                        df -= 1.0;
                    }
                    if df < -0.5 {
                        df += 1.0;
                    }
                    df.abs() > 0.03
                })
                .unwrap_or(false);
        let sync_col = if off_phase { crate::darkbooth::lit(DECK_BLUE).gamma_multiply(0.5) } else { crate::darkbooth::lit(DECK_BLUE) };
        // two lit states (review 1.V19): blue text while the deck only follows the tempo (stopped,
        // or out of phase), a filled box once it plays phase-locked
        let sync_style = if deck.sync && real_play(deck) && !off_phase { DeckBtn::Lit } else { DeckBtn::Text };
        if deck_btn(ui, sync_r, &format!("sync{d}"), "SYNC", deck.sync, sync_style, sync_col, 14.0).on_hover_text("Synchronizes the deck to the tempo master").clicked() {
            // while the song is analysing SYNC only arms: no tempo or phase action, and it goes off at the landing
            deck.sync = !deck.sync;
            do_sync = deck.sync && !deck.analysing;
        }
        let mr = Rect::from_min_size(pos2(sync_r.right() + 2.0, y), vec2(59.0, ROW));
        // off, MASTER is a box like SYNC (Traktor: #262626 with white text)
        let mst_style = if is_master { DeckBtn::Lit } else { DeckBtn::Text };
        if deck_btn(ui, mr, &format!("mst{d}"), "MASTER", is_master, mst_style, DECK_BLUE, 14.0).on_hover_text("Defines the deck as the tempo master").clicked() {
            make_master = true;
        }
        // HV-230 stage 2: a Loop Deck's key lock, in the slot the STEM button has on the other decks, drawn as the note of the track decks' key
        // lock (`draw_note`). Lit: every loop of the deck keeps its pitch when the tempo changes (it uses more of the computer); dark: the loops
        // follow the tempo by plain speed change, so their pitch moves with it; amber: on, at the limit set in Preferences > Transport > Sync Mode.
        if loopd {
            let kr = Rect::from_min_size(pos2(mr.right() + 2.0, y), vec2(LOOP_KEY_W, ROW));
            let on = deck.loop_keylock;
            let col = if on && deck.loop_kl_full { Color32::from_rgb(0xe8, 0xa8, 0x30) } else { DECK_BLUE };
            let resp = deck_btn(ui, kr, &format!("lkl{d}"), "", on, if on { DeckBtn::Lit } else { DeckBtn::Text }, col, 14.0).on_hover_text("Key lock for this Loop Deck's loops: lit, every loop keeps its pitch when the tempo changes (it uses more of the computer); dark, the loops follow the tempo by plain speed change and their pitch moves with it; amber, on and at the limit set in Preferences. The button is on the deck's SYNC row; it is not shown on Micro decks (the automatic change and the saved state still apply there).");
            draw_note(ui, kr.center(), if on { Color32::WHITE } else { DECK_BTN_TEXT });
            if resp.clicked() {
                // the user's switch always wins: turned on by hand, no automatic switch takes it away; the settings keep this choice
                self.press_loop_keylock(d, deck);
            }
        }
        // HV-122: STEM beside MASTER turns the deck into a Stem Deck and back (the deck letter menu's Deck Flavor), lit
        // while it is one; the request goes through the same path as the menu's (a Remix or Live Input deck ends first)
        let stem_r = Rect::from_min_size(pos2(mr.right() + 2.0, y), vec2(STEM_BTN_W, ROW));
        let is_stem = self.deck_flavor(d) == crate::ui_remix::Flavor::Stem;
        let stem_style = if is_stem { DeckBtn::Lit } else { DeckBtn::Text };
        if !loopd && deck_btn(ui, stem_r, &format!("stem{d}"), "STEM", is_stem, stem_style, DECK_BLUE, 14.0).on_hover_text("Turns the deck into a Stem Deck and back to a Track Deck").clicked() {
            self.rmx_ui.flavor_req.push((d, stem_toggle_target(is_stem)));
        }
        let bend_w = 58.0;
        // a Loop Deck has no tempo bend (the user, 23 Nov: no jumps): its buttons are placed out of sight and never pressed
        let (n1r, n2r) = if loopd {
            (Rect::from_min_size(pos2(-1000.0, -1000.0), vec2(1.0, 1.0)), Rect::from_min_size(pos2(-1000.0, -1000.0), vec2(1.0, 1.0)))
        } else {
            (Rect::from_min_size(pos2(cm.right() - 2.0 * bend_w - 3.0, y), vec2(bend_w, ROW)), Rect::from_min_size(pos2(cm.right() - bend_w, y), vec2(bend_w, ROW)))
        };
        let ph = Rect::from_min_max(pos2((if loopd { mr.right() + 2.0 + LOOP_KEY_W } else { stem_r.right() }) + 4.0, y), pos2(n1r.left() - 4.0, y + ROW));
        if self.prefs.show_phase && !loopd {
            // the whole row width, with ticks at 1/4, 1/2 and 3/4 (the middle one is in phase)
            ui.painter().rect_filled(ph, CornerRadius::ZERO, DECK_ROW_BG);
            for k in 1..=3 {
                let x = ph.left() + ph.width() * k as f32 / 4.0;
                ui.painter().line_segment([pos2(x, ph.center().y - 4.0), pos2(x, ph.center().y + 4.0)], Stroke::new(1.0, Color32::from_rgb(0xe4, 0xe4, 0xe4)));
            }
            if let (true, Some(mp)) = (has, master_phase) {
                let mut diff = (deck.phase() - mp) as f32;
                if diff > 0.5 {
                    diff -= 1.0;
                }
                if diff < -0.5 {
                    diff += 1.0;
                }
                let x = ph.center().x + diff * ph.width();
                let bar = Rect::from_min_max(pos2(ph.center().x.min(x), ph.top() + 5.0), pos2(ph.center().x.max(x), ph.bottom() - 5.0));
                ui.painter().rect_filled(bar, CornerRadius::ZERO, if diff.abs() < 0.03 { GREEN } else { LETTER_ORANGE });
            }
        }
        let base = BEND_AMOUNT * bend_sens / 100.0;
        let n1 = deck_btn(ui, n1r, &format!("nm{d}"), "@bendl", false, DeckBtn::Text, DECK_BLUE, 14.0).on_hover_text("Tempo bend: slows the deck down while held");
        let n2 = deck_btn(ui, n2r, &format!("np{d}"), "@bendr", false, DeckBtn::Text, DECK_BLUE, 14.0).on_hover_text("Tempo bend: speeds the deck up while held");
        let held = n1.is_pointer_button_down_on() || n2.is_pointer_button_down_on();
        self.dui.bend_held[d] = bend_held_next(self.dui.bend_held[d], held, dt);
        // Tempo Bend Progressive Sensitivity: the bend grows the longer it is held (manual 6789-6792)
        let amt = if self.prefs.bend_progressive { base * (1.0 + PROGRESSIVE_RATE * self.dui.bend_held[d]).min(PROGRESSIVE_MAX) } else { base };
        deck.bend = if n1.is_pointer_button_down_on() {
            -amt
        } else if n2.is_pointer_button_down_on() {
            amt
        } else {
            0.0
        };
        // ---- waveform
        let mut remix_rect = None;
        if let (true, Some((y0, y1))) = (wave_in_deck, rows.wave) {
            // (a Loop Deck takes the room of the rows it has not got, down to the bottom)
            let y1 = if loopd { r.height() - 2.0 } else { y1 };
            let wr = Rect::from_min_max(pos2(cm.left(), at(y0)), pos2(cm.right(), at(y1)));
            let dz = self.prefs.default_zoom;
            if deck.rmx.on || deck.live || deck.loopdeck {
                // HV-020: a Remix Deck's Sample Grid (drawn below, it needs the engine)
                remix_rect = Some(wr);
            } else if let Some(stems) = deck.stems.clone().filter(|_| !deck.stems_off) {
                // HV-081: a stem deck's Multi-Track Waveform, its stem controls at the left
                crate::frameprof::mark("deck: header and buttons");
                let wave_r = stem_controls(ui, wr, d, deck, &mut self.dui.stem_ctl_hidden[d]);
                let level = std::array::from_fn(|k| deck.stem[k].gain().sqrt());
                draw_waveform_with(ui, wave_r, d, deck, &opts, &mut self.dui.zoom[d], dz, Some(&StemRows { stems: &stems, level }));
                self.stems_banner(ui, wave_r, d, self.prefs.stem_flavor[d] && deck.track.is_some() && deck.stems.is_none());
            } else {
                crate::frameprof::mark("deck: header and buttons");
                draw_waveform(ui, wr, d, deck, &opts, &mut self.dui.zoom[d], dz);
                self.stems_banner(ui, wr, d, self.prefs.stem_flavor[d] && deck.track.is_some() && deck.stems.is_none());
            }
            crate::frameprof::mark("deck: waveform");
        }
        if !loopd {
        // ---- jump to start, stripe, Key Lock
        let (sy0, sy1) = (at(rows.stripe.0), at(rows.stripe.1));
        let show_rk = self.prefs.show_result_key;
        let key = deck.track.as_ref().and_then(|t| deck.lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.key).or(t.key));
        let kr = Rect::from_min_max(pos2(cm.right() - KEY_W, sy0), pos2(cm.right(), sy1));
        key_control(ui, kr, d, deck, key, show_rk, &mut key_match);
        // Traktor (HV-076): a 22 px button with a small grey 10 px icon, the stripe 1 px after it
        let js = Rect::from_min_max(pos2(cr.left(), sy0), pos2(cr.left() + 22.0, sy1));
        let jresp = ui.interact(js, ui.scope_id().with(format!("jts{d}")), Sense::click());
        ui.painter().rect_filled(js, CornerRadius::from(1.0), if jresp.hovered() { DECK_BTN_HOVER } else { DECK_BLOCK_BG });
        draw_icon(ui, js.center(), 5.0, "jump", if jresp.hovered() { DECK_BTN_TEXT } else { grey(0x99) });
        if jresp.on_hover_text("Jump to track start").clicked() {
            deck.jump_to_start();
        }
        let or = Rect::from_min_max(pos2(js.right() + 1.0, sy0), pos2(kr.left() - 3.0, sy1));
        crate::frameprof::mark("deck: key and jump");
        draw_overview(ui, or, d, deck, &opts);
        crate::frameprof::mark("deck: overview");
        self.stems_stripe(ui, or, d, deck.lib_idx, wave_in_deck, self.prefs.stem_flavor[d] && deck.track.is_some() && deck.stems.is_none());
        // ---- transport and loop controls, on the block under the stripe
        let by = at(rows.block);
        ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), by), r.right_bottom()), CornerRadius::ZERO, DECK_BLOCK_BG);
        let tr = Rect::from_min_max(pos2(cr.left(), at(rows.btn.0)), pos2(cr.right(), at(rows.btn.1)));
        self.transport_row(ui, tr, rc, d, size, deck, time);
        if size == DeckSize::Advanced {
            let ar = Rect::from_min_max(pos2(cr.left(), at(rows.hotcue.0)), pos2(cr.right(), at(rows.cue_row.1)));
            self.advanced_panel(ui, ar, rc, d, deck, time);
        }
        }
        if let Some(wr) = remix_rect {
            if eng.decks[d].live {
                self.live_panel(ui, wr, d, eng);
            } else if eng.decks[d].loopdeck {
                self.loop_panel(ui, wr, d, eng);
            } else {
                self.remix_panel(ui, wr, d, eng);
            }
        }
        if make_master {
            // AUTO ignores a manual MASTER on a stopped deck (1.F3)
            eng.set_master_deck(d);
        }
        if do_sync {
            eng.sync_deck(d, true);
        }
        if key_match {
            self.key_match(d, eng);
        }
    }

    /// Change the deck size of a deck pair; opening Advanced shows each deck's chosen page
    /// (Preferences > Track Decks > Advanced Tabs).
    pub fn set_pair_size(&mut self, pair: usize, sz: DeckSize) {
        self.prefs.set_deck_size(self.layout, pair, sz);
        if sz == DeckSize::Advanced {
            for d in pair * 2..(pair * 2 + 2).min(NDECKS) {
                self.dui.adv_page[d] = self.prefs.adv_tabs[d];
            }
        }
        self.dui.save = true;
    }

    /// Deck header: cover art, the configured rows of fields, the Flux indicator and the deck
    /// letter (deck focus, with its menu). Traktor's header is a 3x3 grid: cover, then title /
    /// artist / album at the left, and two right-aligned columns (review.md 1.V2). `hr` spans the
    /// deck; `cr` is the content column, whose right edge the field columns align to.
    fn deck_header(&mut self, ui: &mut Ui, hr: Rect, cr: Rect, d: usize, size: DeckSize, eng: &mut Engine, _time: f64) {
        let resp = ui.interact(hr, ui.scope_id().with(("dhdr", d)), Sense::click_and_drag());
        // double-click: the next deck size for this deck pair (manual 431-435)
        if resp.double_clicked() {
            self.set_pair_size(d / 2, size.next());
        }
        // drag from the deck header onto another deck: Duplicate Deck (manual 6729-6732)
        if resp.drag_started() && self.prefs.duplicate_same && eng.decks[d].track.is_some() {
            self.dui.drag_from = Some(d);
        }
        let has = eng.decks[d].track.is_some();
        let tall = hr.height() >= HDR3;
        let cover = self.prefs.show_cover && matches!(size, DeckSize::Small | DeckSize::Full | DeckSize::Advanced | DeckSize::ParallelSlim | DeckSize::ParallelFull);
        // cover 55x55 at (+14, +13) in the full header
        let cs = if tall { 55.0 } else { hr.height() - 4.0 };
        let cv = Rect::from_min_size(pos2(cr.left(), hr.top() + if tall { 13.0 } else { 2.0 }), if cover { vec2(cs, cs) } else { vec2(0.0, cs) });
        if cover {
            if has {
                // the track's embedded cover art (a pattern for the demo grooves)
                self.draw_cover(ui, cv, eng.decks[d].lib_idx);
            } else {
                ui.painter().rect_filled(cv, CornerRadius::from(2.0), DECK_BLOCK_BG);
                // Traktor's empty-deck slot: a 20 px disc of #181818 in the 55 px cover (Preparation capture)
                ui.painter().circle_filled(cv.center(), cs * 0.182, grey(24));
            }
        }
        // deck letter: the focused deck's in orange (manual 1012-1014); a click opens the menu
        // full header: big letter (caps 24 px) ending 5 px before the right column's edge; one-row header
        // (Essential): caps 16 px high, centred over the tempo fader handle
        // Micro (picture 26): caps 23 px high, 7 px before the column's edge, centred 25 px down
        let micro = size == DeckSize::Micro;
        let big = if tall {
            cap_fs(24.0)
        } else if micro {
            cap_fs(23.0)
        } else {
            cap_fs(16.0)
        };
        let cap_cy = if tall {
            // HV-076: Traktor's A is 1 px higher (caps 175-197 against 176-198)
            hr.top() + 24.0
        } else if micro {
            hr.top() + 25.0
        } else {
            hr.center().y
        };
        let col_r = hr.right() - RMARGIN;
        let letter_r = Rect::from_min_max(pos2(col_r - 47.0, hr.top()), pos2(col_r, hr.top() + hr.height().min(51.0)));
        let lresp = ui.interact(letter_r, ui.scope_id().with(("dletter", d)), Sense::click());
        // Global Settings > Deck Focus: None shows no focus
        let focus = self.lib.focus_deck == d && self.prefs.deck_focus;
        let (lx, la) = if tall {
            (col_r - 5.0, Align2::RIGHT_CENTER)
        } else if micro {
            (col_r - 7.0, Align2::RIGHT_CENTER)
        } else { (col_r - TEMPO_HANDLE_W * 0.5, Align2::CENTER_CENTER) };
        label(ui, pos2(lx, cap_y(cap_cy, big)), la, crate::app::deck_bank_name(d, self.deck_bank_eh), big, if focus { DECK_FOCUS } else { DECK_TEXT });
        // the letter menu (1.F2): flavour | playback source | Flux Mode. Flavours Harvesta does
        // not have are greyed; the deck size is on the header double-click and in Preferences.
        let mut toggle_flux = false;
        let flux_on = eng.decks[d].flux;
        egui::Popup::menu(&lresp.on_hover_text("Deck focus: deck flavor, playback source, Flux Mode")).show(|ui| {
            use crate::ui_remix::Flavor;
            let now = self.deck_flavor(d);
            for (name, avail) in DECK_FLAVORS {
                // HV-156: the Loop Deck is offered in test builds only until the 1.1 closing run accepts it
                if name == "Loop Deck" && !crate::build_info::loop_deck_offered() {
                    continue;
                }
                let f = match name {
                    "Track Deck" => Flavor::Track,
                    "Remix Deck" => Flavor::Remix,
                    "Stem Deck" => Flavor::Stem,
                    "Loop Deck" => Flavor::Loop,
                    _ => Flavor::Live,
                };
                let on = f == now;
                // a deck that is playing cannot become a Loop Deck: greyed, with the reason on hover and in the status line on a click
                if let (Flavor::Loop, Some(why)) = (f, crate::loopdeck::convert_blocker(&deck_name(d), eng.decks[d].playing)) {
                    let r_ = ui.selectable_label(false, egui::RichText::new(menu_check(false, name)).color(DECK_EMPTY_CUE.gamma_multiply(2.0))).on_hover_text(why.clone());
                    if r_.clicked() {
                        self.message = why;
                    }
                    continue;
                }
                let clicked = ui.add_enabled_ui(avail, |ui| ui.selectable_label(on, menu_check(on, name))).inner.clicked();
                if clicked && avail && !on {
                    self.rmx_ui.flavor_req.push((d, f));
                }
            }
            ui.separator();
            for (name, avail) in DECK_SOURCES {
                ui.add_enabled_ui(avail, |ui| {
                    let _ = ui.selectable_label(avail, menu_check(avail, name));
                });
            }
            ui.separator();
            if ui.selectable_label(flux_on, menu_check(flux_on, "Flux Mode")).clicked() {
                toggle_flux = true;
            }
        });
        if toggle_flux {
            eng.decks[d].set_flux(!flux_on);
        }
        // right-click on the header: Unload
        let mut unload = false;
        resp.context_menu(|ui| {
            if ui.button("Unload").clicked() {
                unload = true;
                ui.close();
            }
        });
        if unload {
            if eng.decks[d].playing {
                self.message = format!("Deck {} is playing. Stop it before unloading.", deck_name(d));
            } else {
                eng.decks[d].eject();
            }
        }
        let deck = &eng.decks[d];
        // right-hand columns: the second ends at the content edge, the first 88 px before it
        // Micro: the second ends with the stripe, the first 80 px before it, the title 3 px in
        let x2 = if micro { cr.right() } else { cr.right() - 3.0 };
        let x1 = x2 - if micro { 80.0 } else { HDR_COL_GAP };
        let right = x1 - 78.0;
        let tx = if cover {
            cv.right() + 13.0
        } else if micro {
            cr.left() + 3.0
        } else {
            cr.left()
        };
        let w = (right - tx).max(10.0);
        let rows = if size.full_header() { 3 } else { 1 };
        // text centres: caps at 177 / 198 / 215 in a header starting at 161 (layouts/mixer.png)
        let centers = if rows == 3 {
            [22.0, 41.0, 58.5]
        } else if micro {
            [22.0; 3]
        } else {
            [hr.height() * 0.5; 3]
        };
        // sizes from the measured cap heights: left 12 / 11 / 11, right 14 / 11 / 11
        let left_fs = [cap_fs(12.0), cap_fs(11.0), cap_fs(11.0)];
        let right_fs = [cap_fs(14.0), cap_fs(11.0), cap_fs(11.0)];
        match (&deck.track, &self.loading[d]) {
            (_, Some(p)) => {
                let t = format!("Loading {}…", self.entries.get(p.idx).map(|e| e.title.as_str()).unwrap_or(""));
                let c = Rect::from_min_max(pos2(tx, hr.top()), pos2(right, hr.bottom()));
                let y = hr.top() + centers[0];
                ui.painter().with_clip_rect(c).text(pos2(tx, cap_y(y, left_fs[0])), Align2::LEFT_CENTER, t, font(left_fs[0]), DECK_TEXT);
            }
            // an empty deck shows only the placeholder cover (Traktor writes no text)
            (None, None) => {}
            (Some(_), None) => {
                for (ri, fields) in self.prefs.header.iter().take(rows).enumerate() {
                    let cy = hr.top() + centers[ri];
                    // left field (clipped), then two right-aligned fields; a row with nothing
                    // in its last field gives the middle one the right edge (the label line)
                    if let Some((t, c)) = self.field_text(fields[0], deck) {
                        let clip = Rect::from_min_max(pos2(tx, hr.top()), pos2(tx + w, hr.bottom()));
                        ui.painter().with_clip_rect(clip).text(pos2(tx, cap_y(cy, left_fs[ri])), Align2::LEFT_CENTER, t, font(left_fs[ri]), c);
                    }
                    let wide = fields[2] == HeaderField::Nothing;
                    if let Some((t, c)) = self.field_text(fields[1], deck) {
                        label(ui, pos2(if wide { x2 } else { x1 }, cap_y(cy, right_fs[ri])), Align2::RIGHT_CENTER, t, right_fs[ri], c);
                    }
                    if let Some((t, c)) = self.field_text(fields[2], deck) {
                        label(ui, pos2(x2, cap_y(cy, right_fs[ri])), Align2::RIGHT_CENTER, t, right_fs[ri], c);
                    }
                }
            }
        }
    }

    /// PLAY, CUE, CUP, FLUX, REV, then the loop controls, and in the right column the Advanced
    /// Panel button. Widths are Traktor's at its full deck width (play 60, text buttons 40 in two
    /// pairs 8 px apart, loop sizes 40, IN / OUT / loop 40); narrower decks scale them down. The
    /// Essential deck has only a compact loop size selector (‹ size ›) under the tempo fader.
    fn transport_row(&mut self, ui: &mut Ui, rr: Rect, rc: Rect, d: usize, size: DeckSize, deck: &mut Deck, time: f64) {
        let bh = rr.height();
        let loops = size.has_loops();
        // one deck across the window (Preparation, picture 32): Traktor centres the whole row,
        // 719 px with six loop sizes, the loop buttons and the Advanced Panel button inline
        let single = loops && size != DeckSize::Essential && self.shown_decks() == 1;
        // Traktor keeps its button sizes and shows fewer loop sizes on a narrower deck (picture
        // 31); only a row too narrow for the smallest set (play, four buttons, one loop size and
        // the loop button: 371 px) shrinks
        let f = if loops && !single { ((rr.width() + 1.0) / NARROWEST_ROW).clamp(0.55, 1.0) } else { 1.0 };
        let fs = (15.0 * f).clamp(10.0, 15.0);
        let x0 = if single { (((rr.left() - PAD_L) + (rc.right() + RMARGIN)) * 0.5 - SINGLE_ROW_W * 0.5).floor() } else { rr.left() - 1.0 };
        let mut lay = RowLay { x: x0, y: rr.top(), h: bh };
        let mut adv_x = rc.right() - ADV_TAB_W;
        if deck_btn(ui, lay.next(60.0 * f, 0.0), &format!("play{d}"), "@play", real_play(deck), DeckBtn::Outline, DECK_LIME, 14.0)
            .on_hover_text("Play / pause")
            .clicked()
        {
            crate::playdiag::from("a click on the screen", || deck.toggle_play());
        }
        let tw = 40.0 * f;
        let (resp, p, r) = deck_hold_btn(ui, lay.next(tw, 0.0), &format!("cue{d}"), "CUE", deck.hold.is_some(), DeckBtn::Lit, DECK_BLUE, fs);
        resp.on_hover_text("CUE: playing, back to the cue point and pause. Paused, a new cue point here; hold to play from it.");
        if p {
            deck.cue_down();
        }
        if r {
            deck.cue_up();
        }
        let (resp, p, r) = deck_hold_btn(ui, lay.next(tw, 8.0 * f), &format!("cup{d}"), "CUP", deck.cup_held, DeckBtn::Lit, DECK_BLUE, fs);
        resp.on_hover_text("CUP (Cue Play): jumps to the cue point and plays");
        if p {
            deck.cup_down();
        }
        if r {
            deck.cup_up();
        }
        // lit in the accent blue; the box pulses while the Flux timeline runs (1.V21)
        let flx_col = if deck.flux_pos.is_some() {
            ui.ctx().request_repaint();
            DECK_BLUE.lerp_to_gamma(FLUX_PULSE, ((time * 3.0 * std::f64::consts::TAU).sin() as f32 * 0.5 + 0.5).clamp(0.0, 1.0))
        } else {
            DECK_BLUE
        };
        let fl = deck_btn(ui, lay.next(tw, 0.0), &format!("flux{d}"), "FLX", deck.flux || deck.flux_pos.is_some(), DeckBtn::Lit, flx_col, fs);
        if fl.on_hover_text("Flux mode: loops, hotcues and jumps work in a momentary fashion; the track goes on where it would have been").clicked() {
            let on = !deck.flux;
            deck.set_flux(on);
        }
        let (resp, p, r) = deck_hold_btn(ui, lay.next(tw, 27.0 * f), &format!("rev{d}"), "REV", deck.reverse, DeckBtn::Lit, DECK_BLUE, fs);
        resp.on_hover_text("Reverse: plays backwards while held, with Flux mode engaged");
        if p {
            deck.reverse_down();
        }
        if r {
            deck.reverse_up();
        }
        if loops && size == DeckSize::Essential {
            // Essential: ‹ size › at the right, under the tempo fader (Traktor 1837-1907); the
            // arrows change the size, the size switches the loop on and off
            let n = LOOP_SIZES.len();
            let x1 = rc.right();
            let ar = Rect::from_min_size(pos2(x1 - 71.0, rr.top()), vec2(15.0, bh));
            let sr = Rect::from_min_size(pos2(ar.right(), rr.top()), vec2(40.0, bh));
            let br = Rect::from_min_size(pos2(sr.right(), rr.top()), vec2(15.0, bh));
            if deck_btn(ui, ar, &format!("lcl{d}"), "@loopleft", false, DeckBtn::Lit, DECK_BLUE, 12.0).on_hover_text("Smaller loop size").clicked() {
                deck.set_loop_idx(deck.loop_idx.saturating_sub(1));
            }
            let i = deck.loop_idx.min(n - 1);
            let resp = ui.interact(sr, ui.scope_id().with(("lcs", d)), Sense::click());
            let (fill, tc) = if deck.loop_on { (DECK_LIME, text_on(DECK_LIME)) } else { (DECK_BTN_HOVER, DECK_LOOP_TEXT) };
            ui.painter().rect_filled(sr, CornerRadius::ZERO, fill);
            label(ui, pos2(sr.center().x, sr.center().y - 2.0), Align2::CENTER_CENTER, LOOP_LABELS[i], fs, tc);
            if resp.on_hover_text("Loop on / off at this size").clicked() {
                deck.loop_size_click(i);
            }
            if deck_btn(ui, br, &format!("lcr{d}"), "@loopright", false, DeckBtn::Lit, DECK_BLUE, 12.0).on_hover_text("Larger loop size").clicked() {
                deck.set_loop_idx((deck.loop_idx + 1).min(n - 1));
            }
            ui.painter().rect_stroke(Rect::from_min_max(ar.min, br.max), CornerRadius::ZERO, Stroke::new(1.0, DECK_BTN_HOVER), StrokeKind::Inside);
        } else if loops {
            // loop size control: a window of sizes with arrows; the arrows flash when the selected
            // size is out of view (manual 1161-1175). Up to 11 sizes show when the deck is wide.
            let gw = 40.0 * f;
            let aw = (15.0 * f).max(10.0);
            let n = LOOP_SIZES.len();
            let fit = |group_x: f32| ((group_x - 6.0 - lay.x - 2.0 * aw).max(1.0) / (40.0 * f)).floor() as usize;
            // IN and OUT go when fewer than three loop sizes would fit beside them; the loop
            // button stays at the right (Traktor's narrow deck: ‹ 2 4 8 › and the loop button)
            let in_out = single || fit(rr.right() - 3.0 * gw) >= 3;
            let mut group_x = rr.right() - if in_out { 3.0 } else { 1.0 } * gw;
            let avail = (group_x - 6.0 - lay.x - 2.0 * aw).max(1.0);
            let vis = if single { SINGLE_LOOP_SIZES.min(n) } else { fit(group_x).clamp(1, n.min(MAX_LOOP_CELLS)) };
            let sw = if single { 40.0 } else { (40.0 * f).min(avail / vis as f32).max(12.0) };
            if !std::mem::replace(&mut self.dui.loop_win_set[d], true) {
                self.dui.loop_win[d] = loop_window_start(deck.loop_idx, vis, n);
            }
            let win = self.dui.loop_win[d].min(n - vis);
            let out = deck.loop_idx < win || deck.loop_idx >= win + vis;
            let blink = out && (time * 3.0).floor() as i64 % 2 == 0;
            if deck_btn(ui, lay.next(aw, 0.0), &format!("lwl{d}"), "@chevleft", blink, DeckBtn::Outline, DECK_BLUE, 12.0).clicked() {
                self.dui.loop_win[d] = win.saturating_sub(1);
            }
            for i in win..win + vis {
                let rr = lay.next(sw, 0.0);
                let sel = deck.loop_idx == i;
                let col = if deck.loop_on { DECK_LIME } else { DECK_BTN_HOVER };
                let resp = deck_btn_ink(ui, rr, &format!("lsz{d}_{i}"), LOOP_LABELS[i], sel, DeckBtn::Outline, col, fs, DECK_LOOP_TEXT)
                    .on_hover_text(format!("Loop {} beat{} at the playhead (right-click: backward loop)", LOOP_LABELS[i], if LOOP_SIZES[i] > 1.0 { "s" } else { "" }));
                if resp.clicked() {
                    deck.loop_size_click(i);
                }
                if resp.secondary_clicked() {
                    deck.backward_loop(i);
                }
            }
            if deck_btn(ui, lay.next(aw, 0.0), &format!("lwr{d}"), "@chevright", blink, DeckBtn::Outline, DECK_BLUE, 12.0).clicked() {
                self.dui.loop_win[d] = (win + 1).min(n - vis);
            }
            if single {
                // IN 28 px after the arrow, the Advanced Panel button 9 px after the loop button
                group_x = lay.x + 28.0;
                adv_x = group_x + 3.0 * gw + 9.0;
            }
            let gr = |i: usize| Rect::from_min_size(pos2(group_x + i as f32 * gw, rr.top()), vec2(gw, bh));
            if in_out {
                if deck_btn(ui, gr(0), &format!("lin{d}"), "IN", false, DeckBtn::Outline, DECK_LIME, fs).on_hover_text("Loop In (also sets the cue point)").clicked() {
                    deck.loop_in_press();
                }
                if deck_btn(ui, gr(1), &format!("lout{d}"), "OUT", false, DeckBtn::Outline, DECK_LIME, fs).on_hover_text("Loop Out: sets the end and activates the loop").clicked() {
                    deck.loop_out_press();
                }
            }
            if deck_btn(ui, gr(if in_out { 2 } else { 0 }), &format!("loop{d}"), "@loop", deck.loop_on, DeckBtn::Outline, DECK_LIME, 14.0)
                .on_hover_text("Loop on / off; with no loop running, the next stored loop")
                .clicked()
            {
                deck.toggle_loop();
            }
        }
        if matches!(size, DeckSize::Full | DeckSize::Advanced | DeckSize::ParallelFull) {
            // Advanced Panel button (manual 1032-1034, 1339-1344): shows / hides it for the pair
            let b = Rect::from_min_size(pos2(adv_x, rr.top()), vec2(ADV_TAB_W, bh));
            let open = size == DeckSize::Advanced;
            let pair = d / 2;
            let resp = deck_btn(ui, b, &format!("adv{d}"), if open { "@chevup" } else { "@chevdown" }, false, DeckBtn::Lit, DECK_BLUE, 12.0).on_hover_text("Opens or closes the Advanced Panel");
            if resp.clicked() {
                // a Parallel Full deck goes back to Parallel Full when the panel closes
                let back = if self.dui.adv_from_parallel[pair] { DeckSize::ParallelFull } else { DeckSize::Full };
                if !open {
                    self.dui.adv_from_parallel[pair] = size == DeckSize::ParallelFull;
                }
                self.set_pair_size(pair, if open { back } else { DeckSize::Advanced });
            }
        }
    }

    /// The Advanced Panel (hotcue bar and cue row; 43 px) with its page selector in the right
    /// column (manual 1326-1451).
    fn advanced_panel(&mut self, ui: &mut Ui, ar: Rect, rc: Rect, d: usize, deck: &mut Deck, time: f64) {
        // Traktor (HV-076): the three tabs are 40 x 13 px at a 13 px pitch, 1 px above the panel's
        // top row (MOVE, CUE, GRID text centres 447.5 / 460.5 / 473.5 against the panel top at 441)
        let (tab_w, tab_h) = (ADV_TAB_W + 2.0, 13.0);
        for (i, pg) in ADV_PAGES.iter().enumerate() {
            let r = Rect::from_min_size(pos2(rc.right() - ADV_TAB_W - 1.0, ar.top() + 0.5 + i as f32 * tab_h), vec2(tab_w, tab_h));
            let tip = match pg {
                AdvPage::Move => "MOVE: loop move and beat jump",
                AdvPage::Cue => "CUE: cue point and loop management",
                AdvPage::Grid => "GRID: beatgrid",
            };
            if deck_btn_ink(ui, r, &format!("advp{d}_{i}"), pg.name(), self.dui.adv_page[d] == *pg, DeckBtn::Lit, Color32::from_rgb(0x5a, 0x5a, 0x5a), 11.0, DECK_PAGE_TEXT).on_hover_text(tip).clicked() {
                self.dui.adv_page[d] = *pg;
            }
        }
        match self.dui.adv_page[d] {
            AdvPage::Cue => self.adv_cue(ui, ar, d, deck),
            // the MOVE and GRID pages are one row of 38 px controls in the same space
            AdvPage::Move => self.adv_move(ui, ar, d, deck),
            AdvPage::Grid => self.adv_grid(ui, ar, d, deck, time),
        }
    }

    /// CUE page: the hotcue bar, then the cue row as Traktor lays it out (1.V13). From the left:
    /// Prev / Next Cue, the Cue List arrow, the cue number and position, the name. From the
    /// right: the Cue Type menu, ‹ Store › (Move Cue BWD, Store, Move Cue FWD), Delete and MAP
    /// (manual 1358-1384, 2551-2633).
    fn adv_cue(&mut self, ui: &mut Ui, c: Rect, d: usize, deck: &mut Deck) {
        // `c` is the 43 px block: the hotcue bar (17 px, the full width, 2 px gaps) and the cue
        // row (26 px) with its 20 px buttons
        let hw = hotcue_cell_w(c.width(), HOTCUES);
        for i in 0..HOTCUES {
            let r = Rect::from_min_size(pos2(c.left() + i as f32 * (hw + 2.0), c.top()), vec2(hw, HOTCUE_H));
            let resp = ui.interact(r, ui.scope_id().with(("hc", d, i)), Sense::click_and_drag());
            let ci = deck.hotcue_index(i);
            let (fill, tc) = match ci.map(|k| deck.cues[k].kind) {
                Some(t) => (hotcue_fill(t), if matches!(t, CueType::Load | CueType::Grid | CueType::Loop) { Color32::BLACK } else { Color32::from_rgb(0x10, 0x10, 0x10) }),
                None => (if resp.hovered() { DECK_BTN_HOVER } else { DECK_EMPTY_CUE }, grey(0xab)),
            };
            ui.painter().rect_filled(r, CornerRadius::ZERO, fill);
            if ci.is_some() && ci == deck.sel_cue {
                ui.painter().rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
            }
            // the number sits at the top left of the cell (Traktor, HV-076: glyph x +7, 1 px higher, #ababab)
            ui.painter().text(pos2(r.left() + 7.0, r.top()), Align2::LEFT_TOP, format!("{}", i + 1), font(11.0), tc);
            let tip = match ci {
                Some(k) => format!("Hotcue {}: {} \"{}\". Click to jump (stopped: hold to play from it).", i + 1, deck.cues[k].kind.name(), deck.cues[k].name),
                None => format!("Hotcue {}: empty. Click to store a cue point (or the active loop) here.", i + 1),
            };
            let (p, rel) = press_edges(ui, &resp.on_hover_text(tip));
            if p {
                if self.dui.map_mode[d] {
                    // MAP: the displayed cue goes onto this button (manual 2280-2288)
                    if let Some(s) = deck.sel_cue {
                        deck.map_hotcue(s, i);
                    }
                    self.dui.map_mode[d] = false;
                } else {
                    deck.hotcue_down(i);
                }
            }
            if rel {
                deck.hotcue_up(i);
            }
        }
        // ---- cue row (26 px, buttons 20 px high, no boxes until hovered)
        let ry = c.top() + HOTCUE_H + 3.0;
        let rh = CUEROW_H - 6.0;
        let sr = deck.sr();
        let sel_pos = match (deck.sel_cue, deck.sel_grid) {
            (Some(i), _) => deck.cues.get(i).map(|c| c.pos),
            (None, Some(z)) => deck.grid.markers.get(z).map(|m| m.pos),
            _ => None,
        };
        // left: Prev / Next Cue, the cue list arrow
        let pr = Rect::from_min_size(pos2(c.left(), ry), vec2(42.0, rh));
        let have_cues = !deck.cues.is_empty();
        if adv_btn(ui, pr, &format!("pcue{d}"), "markerl", "", false, have_cues).on_hover_text("Previous stored cue point").clicked() {
            deck.prev_cue();
        }
        let nr = Rect::from_min_size(pos2(pr.right(), ry), vec2(42.0, rh));
        if adv_btn(ui, nr, &format!("ncue{d}"), "markerr", "", false, have_cues).on_hover_text("Next stored cue point").clicked() {
            deck.next_cue();
        }
        let ar = Rect::from_min_size(pos2(nr.right(), ry), vec2(20.0, rh));
        let aresp = adv_btn(ui, ar, &format!("clist{d}"), "chevdown", "", false, true).on_hover_text("Cue list: choose a stored cue point");
        // number of the cue's hotcue and its position (mm:ss:ms), then the name
        let num = deck.sel_cue.and_then(|i| deck.cues.get(i)).and_then(|c| c.hotcue).map(|h| format!("{}", h + 1)).unwrap_or_default();
        let tx = ar.right() + 3.0;
        let no_num = num.is_empty();
        label(ui, pos2(tx, ry + rh * 0.5), Align2::LEFT_CENTER, num, 12.0, Color32::WHITE);
        let pos_txt = match sel_pos {
            Some(p) => crate::wave::fmt_msms(p / sr),
            None => "---".to_string(),
        };
        // HV-064 (Traktor 4.4.1 Parallel capture): without a hotcue number the position sits right
        // after the arrow, and "---" is as white as a position
        let pos_r = Rect::from_min_size(pos2(tx + if no_num { 1.0 } else { 12.0 }, ry), vec2(66.0, rh));
        label(ui, pos_r.left_center(), Align2::LEFT_CENTER, &pos_txt, 12.0, Color32::WHITE);
        ui.interact(pos_r, ui.scope_id().with(("cpos", d)), Sense::hover()).on_hover_text("Cue position (mm:ss:ms)");
        // right: MAP, Delete, ‹ Store ›, the type menu
        let rr = c.right();
        // HV-064 (Traktor 4.4.1 Parallel capture): MAP is 3 px, the bin 9 px and the store box
        // (with the type menu before it) 12 px further right than this panel had them
        let map_r = Rect::from_min_size(pos2(rr - 33.0, ry), vec2(36.0, rh));
        let del_r = Rect::from_min_size(pos2(rr - 51.0, ry), vec2(22.0, rh));
        let box_r = Rect::from_min_size(pos2(rr - 122.0, ry), vec2(66.0, rh));
        let type_r = Rect::from_min_size(pos2(box_r.left() - 8.0 - 72.0, ry), vec2(72.0, rh));
        let name_r = Rect::from_min_max(pos2(pos_r.right() + 6.0, ry), pos2((type_r.left() - 6.0).max(pos_r.right() + 40.0), ry + rh));
        let renaming = matches!(&self.dui.rename, Some((rd, _)) if *rd == d);
        if renaming {
            let mut done = false;
            if let Some((_, buf)) = &mut self.dui.rename {
                let te = ui.put(name_r, egui::TextEdit::singleline(buf).font(font(11.0)));
                te.request_focus();
                if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = true;
                }
            }
            if done {
                if let (Some((_, buf)), Some(i)) = (self.dui.rename.take(), deck.sel_cue) {
                    deck.rename_cue(i, &buf);
                }
            }
        } else {
            let name = match (deck.sel_cue, deck.sel_grid) {
                (Some(i), _) => deck.cues.get(i).map(|c| c.name.clone()).unwrap_or_default(),
                (None, Some(_)) => grid::BEAT_MARKER_NAME.to_string(),
                _ => String::new(),
            };
            ui.painter().with_clip_rect(name_r).text(pos2(name_r.left(), name_r.center().y), Align2::LEFT_CENTER, &name, font(12.0), Color32::WHITE);
            let resp = ui.interact(name_r, ui.scope_id().with(("cname", d)), Sense::click()).on_hover_text("Cue name: click to rename");
            if resp.clicked() {
                if let Some(i) = deck.sel_cue {
                    self.dui.rename = Some((d, deck.cues[i].name.clone()));
                }
            }
        }
        // the list: stored cues and grid markers in track order
        let mut items: Vec<(f64, Option<usize>, Option<usize>)> = deck.cues.iter().enumerate().map(|(i, c)| (c.pos, Some(i), None)).collect();
        items.extend(deck.grid.markers.iter().enumerate().map(|(z, m)| (m.pos, None, Some(z))));
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut chosen: Option<(Option<usize>, Option<usize>)> = None;
        egui::Popup::menu(&aresp).show(|ui| {
            if items.is_empty() {
                ui.label("No stored cue points");
            }
            for (pos, ci, gz) in &items {
                let (name, kind, hot) = match (ci, gz) {
                    (Some(i), _) => (deck.cues[*i].name.clone(), deck.cues[*i].kind.name(), deck.cues[*i].hotcue),
                    _ => (grid::BEAT_MARKER_NAME.to_string(), CueType::Grid.name(), None),
                };
                let hs = hot.map(|h| format!("[{}] ", h + 1)).unwrap_or_default();
                let sel = (ci.is_some() && *ci == deck.sel_cue) || (gz.is_some() && *gz == deck.sel_grid);
                if ui.selectable_label(sel, format!("{hs}{name}  {kind}  {}", crate::wave::fmt_msms(pos / sr))).clicked() {
                    chosen = Some((*ci, *gz));
                }
            }
        });
        match chosen {
            Some((Some(i), _)) => deck.select_cue(i),
            Some((None, Some(z))) => deck.select_grid_marker(z),
            _ => {}
        }
        // Cue Type menu: "v Cue"
        let cur = match (deck.sel_cue, deck.sel_grid) {
            (Some(i), _) => deck.cues.get(i).map(|c| c.kind),
            (None, Some(_)) => Some(CueType::Grid),
            _ => None,
        };
        let tresp = adv_btn(ui, type_r, &format!("ctype{d}"), "", "", false, true).on_hover_text("Cue type");
        adv_icon(ui, pos2(type_r.left() + 11.0, type_r.center().y), "chevdown", DECK_BTN_TEXT);
        label(ui, pos2(type_r.left() + 24.0, type_r.center().y), Align2::LEFT_CENTER, grid::cue_menu_name(cur.or(Some(CueType::Cue))), 13.0, Color32::WHITE);
        let mut new_type: Option<CueType> = None;
        let mut deselect = false;
        egui::Popup::menu(&tresp).show(|ui| {
            for t in grid::CUE_MENU {
                if ui.selectable_label(cur == t, grid::cue_menu_name(t)).clicked() {
                    match t {
                        Some(t) => new_type = Some(t),
                        // "---": no cue point selected
                        None => deselect = true,
                    }
                }
            }
        });
        if deselect {
            deck.sel_cue = None;
            deck.sel_grid = None;
        }
        if let Some(t) = new_type {
            match (deck.sel_cue, deck.sel_grid) {
                (Some(i), _) => deck.set_cue_type(i, t),
                (None, Some(z)) if t != CueType::Grid && !deck.grid_locked && z < deck.grid.markers.len() => {
                    // a grid marker becomes a stored cue point of that type
                    let p = deck.grid.markers[z].pos;
                    deck.grid.delete_marker(z);
                    deck.grid_user = true;
                    let mut c = grid::CuePoint::new(CueType::Cue, p, 0.0);
                    c.kind = CueType::Cue;
                    deck.cues.push(c);
                    let i = deck.cues.len() - 1;
                    deck.sel_grid = None;
                    deck.sel_cue = Some(i);
                    deck.set_cue_type(i, t);
                }
                _ => {}
            }
        }
        // ‹ Store ›: Move Cue BWD / FWD by the MOVE page's size, and Store in the middle
        ui.painter().rect_stroke(box_r, CornerRadius::from(1.0), Stroke::new(1.0, DECK_BTN_BORDER), egui::StrokeKind::Inside);
        let step = deck.move_beats(self.dui.move_size[d]) * deck.beat_len();
        let cell = |i: usize| Rect::from_min_size(pos2(box_r.left() + i as f32 * 22.0, box_r.top()), vec2(22.0, rh));
        if adv_btn(ui, cell(0), &format!("cmb{d}"), "chevl", "", false, true).on_hover_text("Move Cue BWD (by the MOVE page's size)").clicked() {
            if let Some(i) = deck.sel_cue {
                deck.move_cue(i, -step);
            }
        }
        if adv_btn(ui, cell(1), &format!("store{d}"), "marker", "", false, true)
            .on_hover_text("Stores the current cue point (or the active loop) and maps it to the next free hotcue")
            .clicked()
        {
            deck.store_cue();
        }
        if adv_btn(ui, cell(2), &format!("cmf{d}"), "chevr", "", false, true).on_hover_text("Move Cue FWD (by the MOVE page's size)").clicked() {
            if let Some(i) = deck.sel_cue {
                deck.move_cue(i, step);
            }
        }
        // Delete (bin)
        if adv_btn(ui, del_r, &format!("cdel{d}"), "trash", "", false, true).on_hover_text("Deletes the selected cue point or loop").clicked() {
            match (deck.sel_cue, deck.sel_grid) {
                (Some(i), _) => deck.delete_cue(i),
                (None, Some(z)) if !deck.grid_locked => {
                    deck.grid.delete_marker(z);
                    deck.grid_user = true;
                    deck.sel_grid = None;
                    deck.edits += 1;
                }
                _ => {}
            }
        }
        // MAP
        if adv_btn(ui, map_r, &format!("map{d}"), "", "MAP", self.dui.map_mode[d], true)
            .on_hover_text("Hotcue mapping: the next hotcue pressed gets the displayed cue point")
            .clicked()
        {
            self.dui.map_mode[d] = !self.dui.map_mode[d];
        }
    }

    /// MOVE page, one row (1.V15, 1.F14): the Move Mode menu "BeatJump v", ‹, xFNE, FINE, 1/16 to
    /// 32, LOOP, ›; at the right the stacked LOOP / FINE labels and the move arrows
    /// (manual 1386-1405, 2740-2774). Modes: BeatJump, Loop, Loop In, Loop Out.
    fn adv_move(&mut self, ui: &mut Ui, c: Rect, d: usize, deck: &mut Deck) {
        let h = ADV_ROW_H;
        let mode = self.dui.move_mode[d];
        // the mode menu: plain text with a chevron
        let mr = Rect::from_min_size(c.min, vec2(90.0, h));
        let mresp = adv_btn(ui, mr, &format!("mmode{d}"), "", "", false, true).on_hover_text("Move mode: BeatJump, Loop, Loop In, Loop Out");
        label(ui, pos2(mr.left() + 7.0, mr.center().y), Align2::LEFT_CENTER, mode.name(), 13.0, Color32::WHITE);
        adv_icon(ui, pos2(mr.right() - 12.0, mr.center().y), "chevdown", DECK_BTN_TEXT);
        egui::Popup::menu(&mresp).show(|ui| {
            for m in MOVE_MODES {
                if ui.selectable_label(mode == m, m.name()).clicked() {
                    self.dui.move_mode[d] = m;
                }
            }
        });
        // sizes: xFNE, FINE, 1/16 ... 64, LOOP
        let mut sizes: Vec<(MoveSize, String)> = vec![(MoveSize::XFine, "xFNE".into()), (MoveSize::Fine, "FINE".into())];
        sizes.extend((1..LOOP_SIZES.len()).map(|i| (MoveSize::Beats(i), LOOP_LABELS[i].to_string())));
        sizes.push((MoveSize::Loop, "LOOP".into()));
        let size = self.dui.move_size[d];
        let right_w = 118.0;
        let (aw, x0) = (15.0, mr.right());
        let avail = (c.right() - right_w - 6.0 - x0 - 2.0 * aw).max(13.0 * 14.0);
        let cw = (avail / sizes.len() as f32).min(42.0);
        let cur = sizes.iter().position(|(s, _)| *s == size).unwrap_or(0);
        let ar = Rect::from_min_size(pos2(x0, c.top()), vec2(aw, h));
        if adv_cell(ui, ar, &format!("mszl{d}"), "chevl", "", false, 11.0).on_hover_text("Smaller move size").clicked() {
            self.dui.move_size[d] = sizes[cur.saturating_sub(1)].0;
        }
        for (i, (s, name)) in sizes.iter().enumerate() {
            let r = Rect::from_min_size(pos2(ar.right() + i as f32 * cw, c.top()), vec2(cw, h));
            let fs = if name.chars().next().is_some_and(|ch| ch.is_alphabetic()) { 10.0 } else { 13.0 };
            let tip = match s {
                MoveSize::Beats(_) => format!("Move by {} beat{}", name, if name == "1" { "" } else { "s" }),
                MoveSize::Loop => "Move by the current loop size".to_string(),
                MoveSize::Fine => "Fine step for exact adjustments".to_string(),
                MoveSize::XFine => "Extra fine step for exact adjustments".to_string(),
            };
            if adv_cell(ui, r, &format!("msz{d}_{i}"), "", name, size == *s, fs).on_hover_text(tip).clicked() {
                self.dui.move_size[d] = *s;
            }
        }
        let rr = Rect::from_min_size(pos2(ar.right() + sizes.len() as f32 * cw, c.top()), vec2(aw, h));
        if adv_cell(ui, rr, &format!("mszr{d}"), "chevr", "", false, 11.0).on_hover_text("Larger move size").clicked() {
            self.dui.move_size[d] = sizes[(cur + 1).min(sizes.len() - 1)].0;
        }
        // right: the stacked LOOP / FINE labels show the size kind; the arrows move BWD / FWD
        let lit = |on: bool| if on { Color32::WHITE } else { grey(0x80) };
        let lx = c.right() - 107.0;
        label(ui, pos2(lx, c.top() + h * 0.3), Align2::CENTER_CENTER, "LOOP", 11.0, lit(size == MoveSize::Loop));
        label(ui, pos2(lx, c.top() + h * 0.78), Align2::CENTER_CENTER, "FINE", 11.0, lit(matches!(size, MoveSize::Fine | MoveSize::XFine)));
        let beats = deck.move_beats(size);
        for (i, (icon, dir)) in [("arrowl", -1.0f64), ("arrowr", 1.0)].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(c.right() - 80.0 + i as f32 * 42.0, c.top()), vec2(38.0, h));
            let (resp, p, rel) = adv_hold_btn(ui, r, &format!("mv{d}_{i}"), icon);
            resp.on_hover_text(format!("{} {} by {}", mode.name(), if dir < 0.0 { "backward" } else { "forward" }, beats_label(beats)));
            if p {
                if mode == MoveMode::BeatJump {
                    deck.beat_jump_down(beats * dir);
                } else {
                    deck.move_by(mode, size, dir);
                }
            }
            if rel {
                deck.beat_jump_up();
            }
        }
    }

    /// GRID page (1.V16, manual 1407-1451, 3507-3612), icons as Traktor lays them out. Left, 2 x 3:
    /// move marker BWD / FWD, BPM down / up, Lock, beat tick. Centre: the wide BPM display.
    /// Right: ‹ set marker ›, reset grid, delete, /2, x2, reset BPM, TAP. With the grid locked
    /// everything but the lock is greyed and inert. HV-069 adds what Traktor's GRID page has no
    /// button for: Move Grid Left / Right right of the Move Grid Marker pair, Set Downbeat left of
    /// Set Grid Marker and x2/3 left of the /2 x2 row; the BPM display gives up the room.
    fn adv_grid(&mut self, ui: &mut Ui, c: Rect, d: usize, deck: &mut Deck, time: f64) {
        let top = c.top();
        let locked = deck.grid_locked;
        let ok = !locked;
        // left 2 x 3 icons: columns centred 21, 61 and 100 px from the left edge, rows 19 px apart
        let cell = |col: f32, row: usize, w: f32| Rect::from_min_size(pos2(c.left() + col - w * 0.5, top + 1.0 + row as f32 * 20.0), vec2(w, 18.0));
        if adv_btn(ui, cell(21.0, 0, 34.0), &format!("gmb{d}"), "markerl", "", false, ok).on_hover_text("Move the Grid Marker left of the playhead backward").clicked() {
            deck.grid_move(-1.0);
        }
        if adv_btn(ui, cell(61.0, 0, 34.0), &format!("gmf{d}"), "markerr", "", false, ok).on_hover_text("Move the Grid Marker left of the playhead forward").clicked() {
            deck.grid_move(1.0);
        }
        for (i, (icon, k, tip)) in [("beatl", -1.0, "BPM Decrease: one beat line less (right-click: 4)"), ("beatr", 1.0, "BPM Increase: one beat line more (right-click: 4)")].into_iter().enumerate() {
            let resp = adv_btn(ui, cell(21.0 + 40.0 * i as f32, 1, 34.0), &format!("gb{d}{i}"), icon, "", false, ok).on_hover_text(tip);
            if resp.clicked() {
                deck.grid_bpm_step(k);
            }
            if resp.secondary_clicked() {
                deck.grid_bpm_step(4.0 * k);
            }
        }
        if adv_btn(ui, cell(100.0, 0, 20.0), &format!("glock{d}"), "lock", "", locked, true)
            .on_hover_text("Analysis Lock: tempo, beatgrid, key and gain are locked against the analysis and the user")
            .clicked()
        {
            deck.toggle_grid_lock();
        }
        if adv_btn(ui, cell(100.0, 1, 20.0), &format!("gtick{d}"), "phones", "", deck.beat_tick, true).on_hover_text("Beat Tick: a tick on every beat, in the headphones").clicked() {
            deck.beat_tick = !deck.beat_tick;
        }
        // right block, from the right edge
        let rr = c.right();
        let tap_r = Rect::from_min_size(pos2(rr - 40.0, top + 1.0), vec2(40.0, 38.0));
        let reset_x = rr - 82.0;
        let box_r = Rect::from_min_size(pos2(rr - 152.0, top + 1.0), vec2(66.0, 16.0));
        // HV-069: Move Grid Left / Right (whole beats), Set Downbeat and x2/3
        let gm = |i: usize| Rect::from_min_size(pos2(c.left() + 113.0 + i as f32 * 22.0, top + 1.0), vec2(22.0, 18.0));
        if adv_btn(ui, gm(0), &format!("ggl{d}"), "gridl", "", false, ok).on_hover_text("Move Grid Left: the whole beatgrid one beat earlier, BPM kept").clicked() {
            deck.grid_move_beat(-1.0);
        }
        if adv_btn(ui, gm(1), &format!("ggr{d}"), "gridr", "", false, ok).on_hover_text("Move Grid Right: the whole beatgrid one beat later, BPM kept").clicked() {
            deck.grid_move_beat(1.0);
        }
        let ex = |y: f32| Rect::from_min_size(pos2(box_r.left() - 34.0, y), vec2(30.0, 18.0));
        if adv_btn(ui, ex(top + 1.0), &format!("gdb{d}"), "marker", "1", false, ok)
            .on_hover_text("Set Downbeat: the beat nearest the playhead becomes beat 1 of a bar, BPM kept")
            .clicked()
        {
            deck.grid_set_downbeat();
        }
        if adv_btn(ui, ex(top + 21.0), &format!("g23{d}"), "", "\u{00d7}2/3", false, ok).on_hover_text("BPM x2/3 for this tempo zone").clicked() {
            deck.grid_scale(2.0 / 3.0);
        }
        // the wide BPM display: double-click to type a tempo, drag up / down to change it
        let br = Rect::from_min_max(pos2(c.left() + 161.0, top + 1.0), pos2(rr - 190.0, top + 39.0));
        let z = deck.grid_zone();
        let zb = deck.grid.zone_bpm(z);
        let editing = matches!(&self.dui.bpm_edit, Some((ed, _)) if *ed == d);
        // Traktor's BPM field is the empty hotcue cell's #323232 (HV-076)
        ui.painter().rect_filled(br, CornerRadius::from(3.0), DECK_EMPTY_CUE);
        if editing {
            let mut done = false;
            if let Some((_, buf)) = &mut self.dui.bpm_edit {
                let te = ui.put(br.shrink2(vec2(br.width() * 0.4, 8.0)), egui::TextEdit::singleline(buf).font(font(14.0)));
                te.request_focus();
                if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = true;
                }
            }
            if done {
                if let Some((_, buf)) = self.dui.bpm_edit.take() {
                    if let Ok(b) = buf.trim().replace(',', ".").parse::<f64>() {
                        deck.grid_set_bpm(b);
                    }
                }
            }
        } else {
            let txt = if deck.track.is_some() { format!("{zb:.3}") } else { "-".into() };
            label(ui, br.center(), Align2::CENTER_CENTER, txt, 14.0, if locked { grey(0x90) } else { Color32::WHITE });
            let resp = ui.interact(br, ui.scope_id().with(("gbpm", d)), if locked { Sense::hover() } else { Sense::click_and_drag() });
            let resp = resp.on_hover_text("BPM of this tempo zone: double-click to type, drag up / down to change");
            if ok {
                if resp.double_clicked() {
                    self.dui.bpm_edit = Some((d, format!("{zb:.3}")));
                } else if resp.dragged() {
                    let dy = resp.drag_delta().y as f64;
                    if dy != 0.0 {
                        deck.grid_set_bpm(zb - dy * 0.01);
                    }
                }
            }
        }
        // ‹ set marker ›: select the previous / next Grid Marker, set one at the playhead
        ui.painter().rect_stroke(box_r, CornerRadius::from(1.0), Stroke::new(1.0, DECK_BTN_BORDER), egui::StrokeKind::Inside);
        let bc = |i: usize| Rect::from_min_size(pos2(box_r.left() + i as f32 * 22.0, box_r.top()), vec2(22.0, 16.0));
        if adv_btn(ui, bc(0), &format!("gprev{d}"), "chevl", "", false, ok).on_hover_text("Previous Grid Marker").clicked() {
            deck.grid_prev();
        }
        if adv_btn(ui, bc(1), &format!("gset{d}"), "marker", "", false, ok).on_hover_text("Set Grid Marker at the playhead").clicked() {
            deck.grid_set_marker();
        }
        if adv_btn(ui, bc(2), &format!("gnext{d}"), "chevr", "", false, ok).on_hover_text("Next Grid Marker").clicked() {
            deck.grid_next();
        }
        let row2 = top + 21.0;
        let r2 = |i: usize| Rect::from_min_size(pos2(box_r.left() + i as f32 * 22.0, row2), vec2(22.0, 18.0));
        if adv_btn(ui, r2(0), &format!("gdel{d}"), "trash", "", false, ok).on_hover_text("Delete the Grid Marker on or left of the playhead").clicked() {
            deck.grid_delete_marker();
        }
        if adv_btn(ui, r2(1), &format!("gh{d}"), "", "/2", false, ok).on_hover_text("Halves the BPM of this tempo zone").clicked() {
            deck.grid_scale(0.5);
        }
        if adv_btn(ui, r2(2), &format!("gx2{d}"), "", "\u{00d7}2", false, ok).on_hover_text("Doubles the BPM of this tempo zone").clicked() {
            deck.grid_scale(2.0);
        }
        if adv_btn(ui, Rect::from_min_size(pos2(reset_x, top + 1.0), vec2(40.0, 18.0)), &format!("grg{d}"), "reset", "GRID", false, ok)
            .on_hover_text("Back to the analysed tempo and grid; manual markers are removed")
            .clicked()
        {
            deck.grid_reset();
        }
        if adv_btn(ui, Rect::from_min_size(pos2(reset_x, row2), vec2(40.0, 18.0)), &format!("grb{d}"), "reset", "BPM", false, ok)
            .on_hover_text("The analysed tempo for this zone; the markers stay")
            .clicked()
        {
            deck.grid_reset_bpm();
        }
        // TAP: a large box
        let taps = &self.dui.taps[d];
        let tapping = ok && taps.last().map(|&t| time - t < grid::TAP_RESET_SECS).unwrap_or(false);
        ui.painter().rect_stroke(tap_r, CornerRadius::from(1.0), Stroke::new(1.0, DECK_BTN_BORDER), egui::StrokeKind::Inside);
        if adv_btn(ui, tap_r, &format!("gtap{d}"), "", "TAP", tapping, ok).on_hover_text("Tap the beat; the BPM is set after the fourth tap").clicked() {
            let v = &mut self.dui.taps[d];
            if v.last().map(|&t| time - t > grid::TAP_RESET_SECS).unwrap_or(false) {
                v.clear();
            }
            v.push(time);
            if v.len() > grid::TAP_KEEP {
                v.remove(0);
            }
            if let Some(b) = grid::tap_bpm(v) {
                deck.grid_set_bpm((b * 100.0).round() / 100.0);
            }
        }
    }
}

// ---------------------------------------------------------------- Advanced Panel controls

/// Height of the one row of the MOVE and GRID pages (Traktor: 38 px).
const ADV_ROW_H: f32 = 38.0;

/// Icons of the Advanced Panel, drawn centred on `c` in about 14 px: chevrons, the cue marker pin,
/// prev / next cue and beat-grid marks, the bin, arrows, lock, headphones and the reset arrow.
/// The names `left`, `right`, `rw`, `ff` and the like fall through to the shared deck icons.
fn adv_icon(ui: &Ui, c: egui::Pos2, name: &str, col: Color32) {
    let p = ui.painter();
    let st = Stroke::new(1.5, col);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| pos2(c.x + x, c.y + y)).collect(), st));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_filled(Rect::from_min_max(pos2(c.x + x0, c.y + y0), pos2(c.x + x1, c.y + y1)), CornerRadius::ZERO, col);
    };
    // the pin (Traktor 4.4.1): a funnel head narrowing into a thin stem, drawn at horizontal offset `dx`
    let pin = |dx: f32| {
        p.add(egui::Shape::convex_polygon(
            vec![pos2(c.x + dx - 4.0, c.y - 6.0), pos2(c.x + dx + 4.0, c.y - 6.0), pos2(c.x + dx + 0.6, c.y - 1.5), pos2(c.x + dx - 0.6, c.y - 1.5)],
            col,
            Stroke::NONE,
        ));
        p.rect_filled(Rect::from_min_max(pos2(c.x + dx - 0.6, c.y - 2.0), pos2(c.x + dx + 0.6, c.y + 6.0)), CornerRadius::ZERO, col);
    };
    let head = |x_base: f32, x_tip: f32| {
        p.add(egui::Shape::convex_polygon(vec![pos2(c.x + x_base, c.y - 3.5), pos2(c.x + x_base, c.y + 3.5), pos2(c.x + x_tip, c.y)], col, Stroke::NONE));
    };
    match name {
        "chevdown" => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        "chevl" => line(&[(2.5, -5.0), (-2.0, 0.0), (2.5, 5.0)]),
        "chevr" => line(&[(-2.5, -5.0), (2.0, 0.0), (-2.5, 5.0)]),
        "marker" => pin(0.0),
        "markerl" => {
            pin(-3.5);
            head(4.5, 0.5);
        }
        "markerr" => {
            pin(-3.5);
            head(0.5, 4.5);
        }
        "beatl" | "beatr" => {
            for k in 0..3 {
                rect(-9.0 + 3.0 * k as f32, -6.0, -8.0 + 3.0 * k as f32, 6.0);
            }
            if name == "beatl" {
                head(4.5, 0.5);
            } else {
                head(0.5, 4.5);
            }
        }
        // Move Grid Left / Right (HV-069): three beat lines over an arrow
        "gridl" | "gridr" => {
            for k in 0..3 {
                rect(-4.5 + 4.0 * k as f32, -6.0, -3.5 + 4.0 * k as f32, 1.5);
            }
            line(&[(-6.0, 4.5), (6.0, 4.5)]);
            if name == "gridl" {
                line(&[(-3.0, 2.0), (-6.0, 4.5), (-3.0, 7.0)]);
            } else {
                line(&[(3.0, 2.0), (6.0, 4.5), (3.0, 7.0)]);
            }
        }
        "trash" => {
            rect(-5.0, -5.0, 5.0, -3.8);
            rect(-1.8, -7.0, 1.8, -5.0);
            rect(-3.8, -3.0, 3.8, 6.0);
        }
        "arrowl" => {
            line(&[(-9.0, 0.0), (9.0, 0.0)]);
            line(&[(-3.0, -6.0), (-9.0, 0.0), (-3.0, 6.0)]);
        }
        "arrowr" => {
            line(&[(-9.0, 0.0), (9.0, 0.0)]);
            line(&[(3.0, -6.0), (9.0, 0.0), (3.0, 6.0)]);
        }
        "lock" => {
            rect(-6.0, -1.0, 6.0, 6.0);
            line(&[(-3.5, -1.0), (-3.5, -5.0), (3.5, -5.0), (3.5, -1.0)]);
        }
        "phones" => {
            let arc: Vec<(f32, f32)> = (0..=8).map(|i| {
                let a = std::f32::consts::PI * (1.0 + i as f32 / 8.0);
                (6.0 * a.cos(), 1.0 + 6.0 * a.sin())
            }).collect();
            line(&arc);
            rect(-7.5, 0.5, -4.0, 6.0);
            rect(4.0, 0.5, 7.5, 6.0);
        }
        "reset" => {
            // a 3/4 circle with an arrowhead: the reset sign in front of GRID and BPM
            let arc: Vec<(f32, f32)> = (0..=10).map(|i| {
                let a = std::f32::consts::TAU * (0.1 + 0.75 * i as f32 / 10.0);
                (4.5 * a.cos(), 4.5 * a.sin())
            }).collect();
            line(&arc);
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x + 4.6, c.y - 4.0), pos2(c.x + 8.2, c.y - 1.0), pos2(c.x + 1.5, c.y - 1.5)], col, Stroke::NONE));
        }
        other => draw_icon(ui, c, 5.0, other, col),
    }
}

/// A borderless Advanced Panel button: an icon and / or a label, a box only while hovered or on
/// (on = accent blue). Greyed and inert when not `enabled`.
fn adv_btn(ui: &mut Ui, rect: Rect, id: &str, icon: &str, text: &str, on: bool, enabled: bool) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), if enabled { Sense::click() } else { Sense::hover() });
    if on {
        ui.painter().rect_filled(rect, CornerRadius::from(1.0), DECK_BLUE);
    } else if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::from(1.0), DECK_BTN_HOVER);
    }
    let col = if !enabled {
        grey(0x55)
    } else if on {
        Color32::from_rgb(0x10, 0x10, 0x10)
    } else {
        DECK_TEXT
    };
    match (icon.is_empty(), text.is_empty()) {
        (false, false) => {
            adv_icon(ui, pos2(rect.left() + 8.0, rect.center().y), icon, col);
            label(ui, pos2(rect.left() + 17.0, rect.center().y), Align2::LEFT_CENTER, text, 11.0, col);
        }
        (false, true) => adv_icon(ui, rect.center(), icon, col),
        (true, false) => label(ui, rect.center(), Align2::CENTER_CENTER, text, 11.0, col),
        _ => {}
    }
    resp
}

/// A cell of the Move Size row: a #262626 box with a 1 px border, accent blue when selected.
fn adv_cell(ui: &mut Ui, rect: Rect, id: &str, icon: &str, text: &str, on: bool, fs: f32) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let p = ui.painter();
    let fill = if on { DECK_BLUE } else if resp.hovered() { DECK_BTN_HOVER } else { DECK_BLOCK_BG };
    p.rect_filled(rect, CornerRadius::ZERO, fill);
    if !on {
        p.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, DECK_BTN_HOVER), egui::StrokeKind::Inside);
    }
    let col = if on { Color32::WHITE } else { DECK_BTN_TEXT };
    if icon.is_empty() {
        label(ui, rect.center(), Align2::CENTER_CENTER, text, fs, col);
    } else {
        adv_icon(ui, rect.center(), icon, col);
    }
    resp
}

/// An icon button that reports press and release (the Move arrows).
fn adv_hold_btn(ui: &mut Ui, rect: Rect, id: &str, icon: &str) -> (egui::Response, bool, bool) {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let held = resp.is_pointer_button_down_on();
    if held {
        ui.painter().rect_filled(rect, CornerRadius::from(1.0), DECK_BTN_HOVER);
    }
    adv_icon(ui, rect.center(), icon, if held || resp.hovered() { Color32::WHITE } else { DECK_TEXT });
    let (a, b) = press_edges(ui, &resp);
    (resp, a, b)
}

/// Buttons laid out left to right in a row.
struct RowLay {
    x: f32,
    y: f32,
    h: f32,
}
impl RowLay {
    fn next(&mut self, w: f32, gap: f32) -> Rect {
        let r = Rect::from_min_size(pos2(self.x, self.y), vec2(w, self.h));
        self.x += w + gap;
        r
    }
}

fn beats_label(b: f64) -> String {
    if b >= 1.0 {
        format!("{} beat{}", b, if b == 1.0 { "" } else { "s" })
    } else {
        format!("1/{} beat", (1.0 / b).round())
    }
}

/// Fill of a hotcue cell by cue type: set cues #448bf6 and loops #bdf164 as in Traktor, the
/// other types keep their marker colours.
fn hotcue_fill(t: CueType) -> Color32 {
    match t {
        CueType::Cue => DECK_BLUE,
        CueType::Loop => DECK_LIME,
        _ => {
            let [r, g, b] = t.rgb();
            Color32::from_rgb(r, g, b)
        }
    }
}

/// The ♪ of the key lock button.
fn draw_note(ui: &Ui, c: egui::Pos2, col: Color32) {
    let p = ui.painter();
    p.circle_filled(pos2(c.x - 2.0, c.y + 5.0), 3.0, col);
    p.rect_filled(Rect::from_min_max(pos2(c.x + 0.2, c.y - 7.0), pos2(c.x + 1.8, c.y + 5.0)), CornerRadius::ZERO, col);
    p.add(egui::Shape::convex_polygon(vec![pos2(c.x + 1.8, c.y - 7.0), pos2(c.x + 5.0, c.y - 3.5), pos2(c.x + 1.8, c.y - 3.0)], col, Stroke::NONE));
}

/// Key Lock block at the right of the stripe: ‹ ♪ ›. Key lock off shows the ♪; on it shows the
/// key in its own colour on a dark tint of it, with a "+n" line when transposed (1.F4, 1.V22).
/// The arrows shift the locked key by a semitone (manual 1785-1806, 6839-6842).
fn key_control(ui: &mut Ui, kr: Rect, d: usize, deck: &mut Deck, key: Option<u8>, show_rk: bool, match_req: &mut bool) {
    // Traktor: 16 px arrow, 31 px key box, 13 px arrow; the arrows are dim chevrons on the deck
    let dn = Rect::from_min_size(kr.min, vec2(16.0, kr.height()));
    let mid = Rect::from_min_size(pos2(dn.right(), kr.top()), vec2(31.0, kr.height()));
    let up = Rect::from_min_max(pos2(mid.right(), kr.top()), kr.max);
    let arrow = |ui: &mut Ui, r: Rect, id: String, icon: &str| {
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        draw_icon(ui, r.center(), 6.0, icon, if resp.hovered() { DECK_BTN_TEXT } else { KEY_ARROW });
        resp
    };
    if arrow(ui, dn, format!("kdn{d}"), "chevleft").on_hover_text("Transpose the locked key one semitone down").clicked() {
        deck.key_semitone(-1);
    }
    if arrow(ui, up, format!("kup{d}"), "chevright").on_hover_text("Transpose the locked key one semitone up").clicked() {
        deck.key_semitone(1);
    }
    let resp = ui.interact(mid, ui.scope_id().with(("klock", d)), Sense::click());
    let shift = deck.key_shift;
    if deck.keylock {
        // the key's colour; without a key (or with Appearance > key unchecked) the accent blue
        let (kc, name) = match (show_rk, key) {
            (true, Some(k)) => {
                let rk = grid::transpose_key(k, shift);
                (key_color(rk), key_label(rk))
            }
            _ => (DECK_BLUE, "KEY".to_string()),
        };
        // fill #0f3c0f for green (0,255,0): 15 + 0.176 * colour; text lifted 25 % toward white
        let tint = |v: u8| 15 + (v as f32 * 0.176) as u8;
        let fill = Color32::from_rgb(tint(kc.r()), tint(kc.g()), tint(kc.b()));
        let tc = kc.lerp_to_gamma(Color32::WHITE, 0.25);
        ui.painter().rect_filled(mid, CornerRadius::ZERO, fill);
        if shift != 0 {
            label(ui, pos2(mid.center().x, mid.center().y - 7.5), Align2::CENTER_CENTER, name, 12.0, tc);
            label(ui, pos2(mid.center().x, mid.center().y + 7.5), Align2::CENTER_CENTER, format!("{shift:+}"), 12.0, tc);
        } else {
            label(ui, mid.center(), Align2::CENTER_CENTER, name, 13.0, tc);
        }
    } else {
        ui.painter().rect_filled(mid, CornerRadius::ZERO, if resp.hovered() { DECK_BTN_HOVER } else { DECK_BLOCK_BG });
        draw_note(ui, mid.center(), DECK_BTN_TEXT);
    }
    // HV-129: right-click the key box to fit the playing deck's key
    egui::Popup::context_menu(&resp).show(|ui| {
        if ui.button("Match key to the playing deck").clicked() {
            *match_req = true;
            ui.close();
        }
    });
    if resp.on_hover_text("Key Lock: keeps the key when the tempo changes. Off and on again resets a transposition. Right-click: match the key to the playing deck.").clicked() {
        deck.toggle_keylock();
    }
}

/// Tempo fader in the deck's right column (top = slower, bottom = faster). The fader itself is
/// `r` (46 px wide, track 126 px); the tempo range and the reset are in its right-click menu
/// (Traktor has no range or reset buttons on the deck). A synced deck's fader is held, except on
/// the tempo master, which follows nobody (its SYNC can stay lit, HV-033).
pub fn tempo_strip(ui: &mut Ui, r: Rect, d: usize, deck: &mut Deck, is_master: bool) {
    let fr = r;
    let mut v = (1.0 - deck.tempo) * 0.5;
    let held = deck.sync && !is_master;
    let resp = if held {
        tempo_vfader(ui, fr, &format!("tmp{d}"), &mut v.clone(), 0.5)
    } else {
        let resp = tempo_vfader(ui, fr, &format!("tmp{d}"), &mut v, 0.5).on_hover_text(format!("Tempo ±{}% (double-click to reset, right-click: range)", deck.range as i32));
        deck.tempo = (1.0 - 2.0 * v).clamp(-1.0, 1.0);
        // + / - buttons on hover, wheel steps, right-click jump (manual 4940-4976): + is faster
        let cx = fr.right() - TEMPO_HANDLE_W * 0.5;
        let bw = 30.0;
        let buttons = [
            Rect::from_center_size(pos2(cx, fr.top() + 6.0), vec2(bw, 11.0)),
            Rect::from_center_size(pos2(cx, fr.bottom() - 6.0), vec2(bw, 11.0)),
        ];
        let id = ui.scope_id().with(("tmpx", d));
        let mut t = deck.tempo;
        let track = Rect::from_min_max(pos2(fr.left(), fr.top()), pos2(fr.right(), fr.bottom()));
        if let Some(g) = mouse_extras(ui, id, track, buttons, &mut t, -1.0, 1.0, 0.0, false) {
            let y = fr.top() + 8.0 + (g + 1.0) * 0.5 * (fr.height() - 16.0);
            ui.painter().line_segment([pos2(cx - 16.0, y), pos2(cx + 16.0, y)], Stroke::new(2.0, grey(150)));
        }
        deck.tempo = t;
        resp
    };
    // the range and the reset used to be buttons on the strip
    let mut range = None;
    let mut reset = false;
    egui::Popup::context_menu(&resp).show(|ui| {
        ui.label(egui::RichText::new("Tempo Range").small().color(TEXT_DIM));
        for rg in TEMPO_RANGES {
            let name = if rg >= 100.0 { "±100% (Wide)".to_string() } else { format!("±{}%", rg as i32) };
            if ui.selectable_label(deck.range == rg, name).clicked() {
                range = Some(rg);
            }
        }
        ui.separator();
        if ui.add_enabled(!held, egui::Button::new("Reset Tempo")).clicked() {
            reset = true;
        }
    });
    if let Some(rg) = range {
        deck.range = rg;
    }
    if reset && !held {
        deck.tempo = 0.0;
    }
}

/// The content column the SYNC row, waveform and stripe use: with the tempo fader off it grows
/// into the fader's column up to the deck's right edge (HV-025).
fn widened_content(cr: Rect, deck_right: f32, show_tempo: bool) -> Rect {
    if show_tempo { cr } else { Rect::from_min_max(cr.min, pos2(deck_right - RGAP, cr.max.y)) }
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_deck_says_when_its_songs_stems_are_queued_or_running() {
        use crate::stemjobs::StemStatus;
        let run = StemStatus::Running { pct: 0.42, eta_secs: Some(225.0), paused: false };
        assert_eq!(stems_note_text(&run).as_deref(), Some("preparing stems 42 %, about 3:45 left"));
        assert_eq!(stems_note_progress(&run), Some(0.42));
        assert_eq!(stems_note_text(&StemStatus::Running { pct: 0.05, eta_secs: None, paused: false }).as_deref(), Some("preparing stems 5 %"));
        assert_eq!(stems_note_text(&StemStatus::Queued { position: 1 }).as_deref(), Some("waiting for stems (next)"));
        assert_eq!(stems_note_progress(&StemStatus::Queued { position: 1 }), None);
        assert!(stems_note_text(&StemStatus::Ready).is_none() && stems_note_text(&StemStatus::None).is_none());
        // the progress line never leaves the stripe
        assert_eq!(stems_note_progress(&StemStatus::Running { pct: 1.7, eta_secs: None, paused: false }), Some(1.0));
    }
    #[test]
    fn the_track_end_warning_flashes_only_while_the_deck_plays() {
        // HV-073: lit at some moment of the flash while playing within the warning time
        let lit = |secs, playing, remaining| (0..8).any(|i| super::end_warning_lit(secs, playing, remaining, i as f64 * 0.125));
        assert!(lit(30, true, 10.0));
        assert!(!lit(30, true, 40.0), "not yet in the warning time");
        assert!(!lit(30, false, 10.0), "a stopped deck does not flash");
        assert!(!lit(30, false, 0.0), "nor one stopped at its end");
        assert!(!lit(0, true, 0.0), "0 s switches it off");
        // Traktor 4.4.1's rate (rc.33): about 835 ms on, 835 ms off
        let at = |t: f64| super::end_warning_lit(30, true, 10.0, t);
        assert!(at(0.0) && at(0.8) && !at(0.86) && !at(1.6) && at(1.7));
    }

    #[test]
    fn the_warning_adds_red_and_leaves_green_and_blue() {
        // premultiplied with alpha 0: egui adds it to what is under it
        let c = crate::wave::WARN_RED;
        assert_eq!((c.r(), c.g(), c.b(), c.a()), (150, 0, 0, 0));
    }

    #[test]
    fn loop_size_window_opens_with_the_selected_size_in_view() {
        // default size 4 (index 7) in a 3-size window: 2 4 8
        assert_eq!(loop_window_start(7, 3, 11), 6);
        // at the ends the window stays inside the list
        assert_eq!(loop_window_start(0, 3, 11), 0);
        assert_eq!(loop_window_start(10, 3, 11), 8);
        for sel in 0..11 {
            for vis in 1..=11 {
                let w = loop_window_start(sel, vis, 11);
                assert!(sel >= w && sel < w + vis && w + vis <= 11);
            }
        }
    }

    use super::*;

    #[test]
    fn tempo_fader_off_widens_the_deck() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 300.0));
        let cr = Rect::from_min_max(pos2(PAD_L, 0.0), pos2(r.right() - RCOL - RGAP, 300.0));
        assert_eq!(widened_content(cr, r.right(), true), cr);
        let w = widened_content(cr, r.right(), false);
        assert_eq!(w.left(), cr.left());
        assert_eq!(w.right() - cr.right(), RCOL);
        assert_eq!(w.height(), cr.height());
    }

    #[test]
    fn deck_heights_match_traktor() {
        // Traktor Pro 4.4.1 deck A: 161-484 (324) with the Advanced Panel, 274 without it
        assert_eq!(deck_height(DeckSize::Advanced, true), 324.0);
        assert_eq!(deck_height(DeckSize::Full, true), 274.0);
        // Essential layout: 78-351 (274), header 40, SYNC row 19, waveform 121, stripe 43
        assert_eq!(deck_height(DeckSize::Essential, true), 274.0);
        let e = deck_rows(DeckSize::Essential, true, 274.0);
        assert_eq!(e.sync, (40.0, 59.0));
        assert_eq!(e.wave, Some((59.0, 180.0)));
        assert_eq!(e.stripe, (180.0, 223.0));
        assert_eq!(e.btn, (239.0, 270.0));
        // Browser layout (picture 26): the Micro deck 88-161 (74), stripe row 126-154
        assert_eq!(deck_height(DeckSize::Micro, false), 74.0);
        let m = deck_rows(DeckSize::Micro, false, 74.0);
        assert_eq!(m.hdr, 38.0);
        assert_eq!(m.stripe, (38.0, 67.0));
    }

    #[test]
    fn row_boundaries_match_traktor() {
        // y relative to the deck top (Traktor: 161); header 161-236, SYNC row 237-255,
        // waveform 256-350, stripe 351-383, gap 384-395, block 396-484
        let r = deck_rows(DeckSize::Advanced, true, 324.0);
        assert_eq!(r.hdr, 76.0);
        assert_eq!(r.sync, (76.0, 95.0));
        assert_eq!(r.wave, Some((95.0, 190.0)));
        assert_eq!(r.stripe, (190.0, 223.0));
        assert_eq!(r.block, 235.0);
        // transport buttons 400-430, hotcue bar 442-458, cue row 459-484
        assert_eq!(r.btn, (239.0, 270.0));
        assert_eq!(r.hotcue, (281.0, 298.0));
        assert_eq!(r.cue_row, (298.0, 324.0));
        let f = deck_rows(DeckSize::Full, true, 274.0);
        assert_eq!(f.wave, Some((95.0, 190.0)));
        assert_eq!(f.stripe, (190.0, 223.0));
        assert_eq!(f.block, 235.0);
        assert_eq!(f.btn, (239.0, 270.0));
    }

    #[test]
    fn taller_deck_gives_the_extra_height_to_the_waveform() {
        let r = deck_rows(DeckSize::Full, true, 300.0);
        let (y0, y1) = r.wave.unwrap();
        assert_eq!(y1 - y0, 95.0 + 26.0);
        assert_eq!(r.block + BLOCK_H, 300.0);
    }

    #[test]
    fn deck_without_wave_has_no_wave_rows() {
        let r = deck_rows(DeckSize::Small, false, deck_height(DeckSize::Small, false));
        assert_eq!(r.wave, None);
        assert_eq!(r.stripe.1 + GAP + BLOCK_H, deck_height(DeckSize::Small, false));
    }

    #[test]
    fn hotcue_cells_fill_the_width() {
        // 8 cells of (W - 14) / 8 with 2 px gaps: 1780 px content gives 220.75
        let w = 1780.0;
        let c = hotcue_cell_w(w, 8);
        assert!((c - (w - 14.0) / 8.0).abs() < 1e-4);
        assert!((8.0 * c + 7.0 * 2.0 - w).abs() < 1e-3);
    }

    #[test]
    fn default_header_is_a_three_by_three_grid() {
        use HeaderField::*;
        assert_eq!(DEFAULT_HEADER[0], [Title, Remaining, StableBpm]);
        assert_eq!(DEFAULT_HEADER[1], [Artist, TotalTime, StableTempo]);
        assert_eq!(DEFAULT_HEADER[2], [Album, Label, Nothing]);
        // Traktor's names: Release for the album, Off for no field; saved older names still read
        assert_eq!(Album.name(), "Release");
        assert_eq!(Nothing.name(), "Off");
        assert_eq!(HeaderField::from_name("Album"), Some(Album));
        assert_eq!(HeaderField::from_name("Nothing"), Some(Nothing));
        assert_eq!(HeaderField::from_name("Stable BPM"), Some(StableBpm));
        assert_eq!(HeaderField::from_name("Stable Tempo"), Some(StableTempo));
    }

    #[test]
    fn old_default_header_rows_are_replaced() {
        let row = |r: usize| DEFAULT_HEADER[r].iter().map(|f| f.name()).collect::<Vec<_>>().join(",");
        assert!(is_old_default_header_row(1, "Artist,Elapsed Time,Tempo"));
        assert!(is_old_default_header_row(2, "Album,Resulting Key,Base Tempo"));
        assert!(!is_old_default_header_row(0, "Title,Remaining Time,BPM"));
        for r in 0..3 {
            assert!(!is_old_default_header_row(r, &row(r)));
        }
    }

    #[test]
    fn parallel_sizes_draw_like_small_and_full_without_a_waveform_in_the_deck() {
        use DeckSize::*;
        // Parallel Slim = the Small deck (one header row), Parallel Full = the Full deck minus
        // its waveform (the waveforms are in the stack above the decks)
        // (Small itself follows Traktor's 4-deck Small capture since HV-064: 165 px; Parallel Slim keeps 133)
        assert_eq!(deck_height(Small, false), 165.0);
        assert_eq!(deck_height(ParallelSlim, true), 133.0);
        assert_eq!(deck_height(ParallelFull, true), deck_height(Full, false));
        assert_eq!(deck_height(ParallelFull, true), HDR3 + ROW + NOWAVE_GAP + STRIPE_H + GAP + BLOCK_H);
        assert!(!ParallelSlim.full_header() && ParallelFull.full_header());
        assert!(!ParallelSlim.has_loops() && ParallelFull.has_loops());
        assert!(!ParallelSlim.has_wave() && !ParallelFull.has_wave());
        assert_eq!(deck_rows(ParallelFull, true, deck_height(ParallelFull, true)).wave, None);
        assert_eq!(DeckSize::from_name("Parallel Slim"), Some(ParallelSlim));
        // the double-click cycle goes through all seven sizes
        let mut s = Micro;
        let mut seen = vec![];
        for _ in 0..7 {
            seen.push(s.name());
            s = s.next();
        }
        assert_eq!(seen, ["Micro", "Small", "Essential", "Full", "Advanced", "Parallel Slim", "Parallel Full"]);
        assert_eq!(s, Micro);
    }

    #[test]
    fn overview_stripe_visibility_saves_loads_and_old_files_keep_always() {
        // rc.33 HV-077: Traktor's default is Always (Wavedisplay.Stripe.*Visibility = 0)
        use crate::app::Prefs;
        let p = Prefs::default();
        assert_eq!((p.stripe_cue_vis, p.stripe_grid_vis), (0, 0));
        let mut q = Prefs::default();
        q.stripe_cue_vis = 2;
        q.stripe_grid_vis = 1;
        let mut r = Prefs::default();
        for (k, v) in q.deck_kv() {
            r.load_deck_kv(&k, &v);
        }
        assert_eq!((r.stripe_cue_vis, r.stripe_grid_vis), (2, 1));
        r.load_deck_kv("deck_stripe_cues", "9");
        assert_eq!(r.stripe_cue_vis, 2, "out of range is clamped");
        // an rc.32 file has no stripe keys: the stripe shows everything, as in Traktor
        let mut old = Prefs::default();
        for (k, v) in p.deck_kv().into_iter().filter(|(k, _)| !k.starts_with("deck_stripe")) {
            old.load_deck_kv(&k, &v);
        }
        assert_eq!((old.stripe_cue_vis, old.stripe_grid_vis), (0, 0));
    }

    #[test]
    fn parallel_sizes_save_and_load_in_any_layout_and_old_names_still_read() {
        use crate::app::{LAYOUTS, Prefs};
        let mut p = Prefs::default();
        p.set_deck_size(Layout::Mixer, 0, DeckSize::ParallelSlim);
        p.set_deck_size(Layout::Mixer, 1, DeckSize::ParallelFull);
        p.set_deck_size(Layout::Essential, 0, DeckSize::ParallelFull);
        let mut q = Prefs::default();
        for (k, v) in p.deck_kv() {
            q.load_deck_kv(&k, &v);
        }
        for l in LAYOUTS {
            for pair in 0..2 {
                assert_eq!(q.deck_size(l, pair), p.deck_size(l, pair), "{} {pair}", l.name());
            }
        }
        assert_eq!(q.deck_size(Layout::Mixer, 0), DeckSize::ParallelSlim);
        assert_eq!(q.deck_size(Layout::Essential, 0), DeckSize::ParallelFull);
        // a file from before the real variants: Small / Full in the Parallel layout stay as they were
        q.load_deck_kv("deck_size_Parallel", "Small,Full");
        assert_eq!([q.deck_size(Layout::Parallel, 0), q.deck_size(Layout::Parallel, 1)], [DeckSize::Small, DeckSize::Full]);
        // an unknown name leaves the size alone
        q.load_deck_kv("deck_size_Parallel", "Bogus,Parallel Slim");
        assert_eq!([q.deck_size(Layout::Parallel, 0), q.deck_size(Layout::Parallel, 1)], [DeckSize::Small, DeckSize::ParallelSlim]);
    }

    #[test]
    fn default_deck_sizes_follow_traktors_saved_layouts() {
        // 1.F1, 5.F3: Essential, Extended = Advanced, Mixer = Advanced since HV-290 (it was Full), Parallel = Parallel Full,
        // Preparation = one Full deck, Browser = Micro
        let want = [DeckSize::Essential, DeckSize::Advanced, DeckSize::Micro, DeckSize::Advanced, DeckSize::ParallelFull, DeckSize::Full];
        for (l, w) in crate::app::LAYOUTS.into_iter().zip(want) {
            assert_eq!(default_sizes(l), [w; 2], "{}", l.name());
        }
    }

    #[test]
    fn the_deck_letter_menu_greys_what_is_missing() {
        // 1.F2: Track Deck / Remix Deck / Stem Deck / Live Input, Internal Playback / Scratch Control
        assert_eq!(DECK_FLAVORS.map(|f| f.0), ["Track Deck", "Remix Deck", "Stem Deck", "Live Input", "Loop Deck"]);
        assert_eq!(DECK_FLAVORS.map(|f| f.1), [true; 5], "Track and Stem Deck (rc.33), Remix Deck, Live Input (HV-020) and Loop Deck (HV-156)");
        assert_eq!(DECK_SOURCES.map(|f| f.0), ["Internal Playback", "Scratch Control"]);
        assert_eq!(DECK_SOURCES.map(|f| f.1), [true, false]);
        assert!(menu_check(true, "Flux Mode").contains("Flux Mode") && menu_check(true, "x") != menu_check(false, "x"));
    }

    /// 1.V20: the play button lights only while the deck really plays, not during a CUE or hotcue hold.
    #[test]
    fn play_lights_only_on_real_play() {
        let mut e = Engine::new(44100.0);
        let d = &mut e.decks[0];
        assert!(!real_play(d));
        d.playing = true;
        assert!(real_play(d));
        d.hold = Some(0.0);
        assert!(!real_play(d));
    }

    #[test]
    fn move_sizes_follow_traktor() {
        // xFNE, FINE, 1/16 .. 64, LOOP: 14 cells (64 is HV-067) (the 1/32 size is not in Traktor's row)
        assert_eq!(LOOP_LABELS[1], "1/16");
        assert_eq!(2 + (LOOP_SIZES.len() - 1) + 1, 14);
    }

    #[test]
    fn cap_sizes() {
        // BPM: cap 14 px is a 20 px font, the 11 px caps of the second row 16 px
        assert!((cap_fs(14.0) - 20.2).abs() < 0.1);
        assert!((cap_fs(11.0) - 15.9).abs() < 0.1);
    }
}

/// rc.40: a stem's name as it fits its row (Stems files may name a stem at any length): upper
/// case, at most 8 characters, as the default names are drawn.
fn short_stem_name(n: &str) -> String {
    n.trim().to_uppercase().chars().take(8).collect()
}

/// True when the deck currently holds collapsed 5-part `DrumSep` stems (`[Kick, Snare, Cymbals, Toms+Other]`).
pub fn is_drum_sep_stems(deck: &Deck) -> bool {
    deck.stems
        .as_ref()
        .is_some_and(|s| crate::stemdeck::is_drum_sep_set(s))
}

/// Returns `true` when the deck is in Acapella solo state (only Vocals unmuted, or Kick+Snare in DrumSep).
pub fn is_aca(deck: &Deck) -> bool {
    if is_drum_sep_stems(deck) {
        !deck.stem[0].mute && !deck.stem[1].mute && deck.stem[2].mute && deck.stem[3].mute
    } else {
        deck.stem[0].mute && deck.stem[1].mute && deck.stem[2].mute && !deck.stem[3].mute
    }
}

/// Returns `true` when the deck is in Instrumental state (Drums/Bass/Other unmuted, Vocals muted,
/// or Cymbals+Toms/Other in DrumSep).
pub fn is_inst(deck: &Deck) -> bool {
    if is_drum_sep_stems(deck) {
        deck.stem[0].mute && deck.stem[1].mute && !deck.stem[2].mute && !deck.stem[3].mute
    } else {
        !deck.stem[0].mute && !deck.stem[1].mute && !deck.stem[2].mute && deck.stem[3].mute
    }
}

/// Toggles Vocals solo (ACA): mutes Drums/Bass/Other and unmutes Vocals (or Kick+Snare in DrumSep);
/// if already in ACA state, restores all four stems unmuted.
pub fn toggle_aca(deck: &mut Deck) {
    let restore = is_aca(deck);
    let drum_sep = is_drum_sep_stems(deck);
    for (k, st) in deck.stem.iter_mut().enumerate() {
        st.mute = if restore {
            false
        } else if drum_sep {
            k >= 2
        } else {
            k != 3
        };
    }
}

/// Toggles Instrumental (INST): mutes Vocals and unmutes Drums/Bass/Other (or Cymbals+Toms+Other in DrumSep);
/// if already in INST state, restores all four stems unmuted.
pub fn toggle_inst(deck: &mut Deck) {
    let restore = is_inst(deck);
    let drum_sep = is_drum_sep_stems(deck);
    for (k, st) in deck.stem.iter_mut().enumerate() {
        st.mute = if restore {
            false
        } else if drum_sep {
            k < 2
        } else {
            k == 3
        };
    }
}

/// Compact pill / chip button used in the stem control rail (`ACA`, `INST`, and `D`/`B`/`O`/`V`).
#[allow(clippy::too_many_arguments)]
fn stem_pill(ui: &mut Ui, rect: Rect, id: impl egui::AsIdSalt, label: &str, active: bool, active_col: Color32, font_size: f32, tip: &str) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let (fill, border, text_col) = if active {
        let base = active_col.gamma_multiply(if resp.hovered() { 0.42 } else { 0.30 });
        (base, active_col, Color32::WHITE)
    } else if resp.hovered() {
        (DECK_BTN_HOVER, grey(0x58), DECK_BTN_TEXT)
    } else {
        (grey(0x18), active_col.gamma_multiply(0.32), grey(0x88))
    };
    ui.painter().rect_filled(rect, CornerRadius::from(2.0), fill);
    ui.painter().rect_stroke(rect, CornerRadius::from(2.0), Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, egui::FontId::proportional(font_size), text_col);
    resp.on_hover_text(tip).clicked()
}

/// HV-081: width of a stem deck's controls column (Traktor 4's Multi-Track Waveform), and of its
/// folded left quick-toggle rail.
const STEM_CTL_W: f32 = 214.0;
const STEM_CTL_FOLDED_W: f32 = 46.0;

/// HV-081: the stem controls at the left of a stem deck's waveform, one row per stem (Traktor 4's
/// Multi-Track Waveform): a left quick-toggle rail (expand/collapse arrow, `ACA`/`INST` pills, and
/// `D|B|O|V` mute chips when folded) plus, when expanded, each stem's clickable name, its Volume
/// knob (white) with Mute dot, Filter dot and knob (blue), and FX Send dot and knob (orange).
/// Returns what is left of `r` for the waveform.
fn stem_controls(ui: &mut Ui, r: Rect, d: usize, deck: &mut Deck, hidden: &mut bool) -> Rect {
    use crate::stemdeck::{STEM_COLORS, STEM_NAMES};
    const FILTER_BLUE: Color32 = Color32::from_rgb(0x44, 0x8b, 0xf6);
    const SEND_ORANGE: Color32 = Color32::from_rgb(0xf0, 0x8c, 0x28);
    const STEM_LETTERS: [&str; 4] = ["D", "B", "O", "V"];
    let w = if *hidden { STEM_CTL_FOLDED_W } else { STEM_CTL_W };
    let cr = Rect::from_min_max(r.min, pos2((r.left() + w).min(r.right()), r.bottom()));
    let prev_clip = ui.clip_rect();
    ui.set_clip_rect(cr.intersect(prev_clip));
    ui.painter().rect_filled(cr, CornerRadius::ZERO, DECK_ROW_BG);
    let rail_w = STEM_CTL_FOLDED_W.min(cr.width());
    // the arrow: top left of the rail, pointing to where the controls go
    let ar = Rect::from_min_size(cr.min, vec2(rail_w, 12.0));
    let aresp = ui.interact(ar, ui.scope_id().with(("stem_fold", d)), Sense::click());
    let ac = if aresp.hovered() { DECK_BTN_TEXT } else { grey(0x99) };
    let (c, s) = (ar.center(), 3.0);
    let pts = if *hidden { vec![pos2(c.x - s * 0.6, c.y - s), pos2(c.x - s * 0.6, c.y + s), pos2(c.x + s * 0.8, c.y)] } else { vec![pos2(c.x + s * 0.6, c.y - s), pos2(c.x + s * 0.6, c.y + s), pos2(c.x - s * 0.8, c.y)] };
    ui.painter().add(egui::Shape::convex_polygon(pts, ac, Stroke::NONE));
    if aresp.on_hover_text(if *hidden { "Show the stem controls" } else { "Hide the stem controls" }).clicked() {
        *hidden = !*hidden;
    }
    // left rail quick-toggles: ACA (Vocals solo) & INST (Instrumental)
    let avail = (cr.height() - 14.0).max(0.0);
    let pill_h = if *hidden { ((avail - 6.0) / 3.8).clamp(11.0, 15.0) } else { ((avail - 4.0) / 2.2).clamp(11.0, 15.0) };
    let pill_w = (rail_w - 4.0).max(10.0);
    let drum_sep = is_drum_sep_stems(deck);
    let aca_tip = if drum_sep { "DrumSep Shells (Kick + Snare only)" } else { "Acapella solo (Vocals only)" };
    let inst_tip = if drum_sep { "DrumSep Tops (Cymbals + Toms/Other)" } else { "Instrumental (Drums + Bass + Other)" };
    let aca_r = Rect::from_min_size(pos2(cr.left() + 2.0, cr.top() + 13.0), vec2(pill_w, pill_h));
    if aca_r.bottom() <= cr.bottom() && stem_pill(ui, aca_r, ("staca", d), "ACA", is_aca(deck), STEM_COLORS[3], 9.0, aca_tip) {
        toggle_aca(deck);
    }
    let inst_r = Rect::from_min_size(pos2(cr.left() + 2.0, aca_r.bottom() + 2.0), vec2(pill_w, pill_h));
    if inst_r.bottom() <= cr.bottom() && stem_pill(ui, inst_r, ("stinst", d), "INST", is_inst(deck), DECK_BLUE, 9.0, inst_tip) {
        toggle_inst(deck);
    }
    if *hidden {
        // collapsed rail: clickable colored D | B | O | V mute/unmute letter chips in a 2x2 grid
        let chip_top = inst_r.bottom() + 4.0;
        let chip_w = ((pill_w - 2.0) * 0.5).max(8.0);
        let chip_h = ((cr.bottom() - chip_top - 4.0) * 0.5).clamp(11.0, 16.0);
        for k in 0..4 {
            let col = deck.stems.as_ref().map_or(STEM_COLORS[k], |st| st[k].color);
            let name = deck.stems.as_ref().map(|st| st[k].name.as_str()).filter(|n| !n.is_empty()).unwrap_or(STEM_NAMES[k]);
            let cx = cr.left() + 2.0 + (k % 2) as f32 * (chip_w + 2.0);
            let cy = chip_top + (k / 2) as f32 * (chip_h + 2.0);
            let chip_r = Rect::from_min_size(pos2(cx, cy), vec2(chip_w, chip_h));
            if chip_r.bottom() <= cr.bottom() {
                let tip = if deck.stem[k].mute { format!("Unmute {name}") } else { format!("Mute {name}") };
                if stem_pill(ui, chip_r, ("stchip", d, k), STEM_LETTERS[k], !deck.stem[k].mute, col, 9.5, &tip) {
                    deck.stem[k].mute = !deck.stem[k].mute;
                }
            }
        }
    } else {
        let rows_left = cr.left() + rail_w;
        ui.painter().vline(rows_left - 0.5, cr.y_range(), Stroke::new(1.0, grey(0x30)));
        let rh = cr.height() / 4.0;
        let row_w = (cr.right() - rows_left).max(0.0);
        let kr = (rh * 0.34).clamp(5.0, 9.0).min((row_w * 0.08).max(4.5));
        // a lit dot (a small round button) with a crisp dark well and active border ring
        let dot = |ui: &mut Ui, c: egui::Pos2, id: (&str, usize, usize), on: bool, col: Color32, tip: &str| -> bool {
            let hit = Rect::from_center_size(c, vec2(12.0, 12.0));
            let resp = ui.interact(hit, ui.scope_id().with(id), Sense::click());
            let fill = if on { col } else if resp.hovered() { grey(0x68) } else { grey(0x36) };
            let ring = if on { col.gamma_multiply(0.75) } else if resp.hovered() { grey(0x78) } else { grey(0x46) };
            ui.painter().circle_filled(c, 4.0, grey(0x12));
            ui.painter().circle_filled(c, 2.8, fill);
            ui.painter().circle_stroke(c, 4.0, Stroke::new(1.0, ring));
            resp.on_hover_text(tip).clicked()
        };
        for k in 0..4 {
            let row = Rect::from_min_size(pos2(rows_left, cr.top() + rh * k as f32), vec2(row_w, rh));
            let cy = row.center().y;
            if k > 0 {
                ui.painter().hline(rows_left..=cr.right(), row.top().round() + 0.5, Stroke::new(1.0, grey(0x30)));
            }
            // rc.40: the song's own stem names and colours (a Stems file's), else the defaults
            let (name, col) = deck.stems.as_ref().map_or((STEM_NAMES[k].to_string(), STEM_COLORS[k]), |s| (s[k].name.clone(), s[k].color));
            let name = if name.is_empty() { STEM_NAMES[k].to_string() } else { name };
            let st = &mut deck.stem[k];
            // Right-anchor the 3 rotary knobs + dots strictly inside cr.right() so they never touch or overlap waveforms.
            let skx = row.right() - kr - 4.0;
            let sx0 = skx - kr - 6.0;
            let fkx = sx0 - 8.0 - kr;
            let fx0 = fkx - kr - 6.0;
            let mx0 = fx0 - 10.0;
            let vx = mx0 - kr - 6.0;
            // clickable stem name label toggles mute
            let label_r = Rect::from_min_max(pos2(row.left() + 2.0, row.top() + 1.0), pos2((vx - kr - 3.0).max(row.left() + 10.0), row.bottom() - 1.0));
            let lresp = ui.interact(label_r, ui.scope_id().with(("stlbl", d, k)), Sense::click());
            if lresp.hovered() {
                ui.painter().rect_filled(label_r, CornerRadius::from(2.0), grey(0x2a));
            }
            let text_col = if st.mute { col.gamma_multiply(0.45) } else if lresp.hovered() { col.lerp_to_gamma(Color32::WHITE, 0.25) } else { col };
            ui.painter().text(pos2(row.left() + 4.0, cy), Align2::LEFT_CENTER, short_stem_name(&name), egui::FontId::proportional(9.5), text_col);
            let label_tip = if st.mute { format!("Unmute {name}") } else { format!("Mute {name}") };
            if lresp.on_hover_text(label_tip).clicked() {
                st.mute = !st.mute;
            }
            // Volume (white) and its Mute dot: lit while the stem is in the mix
            knob(ui, pos2(vx, cy), kr, &format!("stv{d}_{k}"), &mut st.volume, 1.0, "", Color32::WHITE, false);
            if dot(ui, pos2(mx0, cy), ("stm", d, k), !st.mute, Color32::WHITE, "Mute the stem") {
                st.mute = !st.mute;
            }
            // Filter: dot, then knob (bipolar, 0.5 flat)
            if dot(ui, pos2(fx0, cy), ("stf", d, k), st.filter_on, FILTER_BLUE, "Stem filter on/off") {
                st.filter_on = !st.filter_on;
            }
            knob(ui, pos2(fkx, cy), kr, &format!("stfk{d}_{k}"), &mut st.filter, 0.5, "", if st.filter_on { FILTER_BLUE } else { grey(0x60) }, true);
            // FX Send: dot, then knob
            if dot(ui, pos2(sx0, cy), ("sts", d, k), st.fx_send_on, SEND_ORANGE, "FX Send mode: the knob sets how much of the stem goes to the deck's FX (off: all of it)") {
                st.fx_send_on = !st.fx_send_on;
            }
            knob(ui, pos2(skx, cy), kr, &format!("stsk{d}_{k}"), &mut st.fx_send, 1.0, "", if st.fx_send_on { SEND_ORANGE } else { grey(0x60) }, false);
        }
    }
    ui.set_clip_rect(prev_clip);
    Rect::from_min_max(pos2((cr.right() + 2.0).min(r.right()), r.top()), r.max)
}

/// The seconds a tempo-bend button has been held, after a frame of `dt` seconds (Tempo Bend Progressive Sensitivity).
pub fn bend_held_next(prev: f32, held: bool, dt: f32) -> f32 {
    if held { prev + dt } else { 0.0 }
}

#[cfg(test)]
mod hv214_step6_tests {
    use super::*;
    use crate::screen_rate::{FrameClock, product_dt};
    use std::time::{Duration, Instant};

    /// Holding a bend button for 2 s ramps the same at 60, 40 and 10 frames a second.
    #[test]
    fn hv214s6_the_bend_ramp_follows_real_time_at_any_frame_rate() {
        for fps in [60u32, 40, 10] {
            let (t0, mut c, mut held) = (Instant::now(), FrameClock::default(), 0.0f32);
            for k in 0..=(2 * fps) {
                let dt = product_dt(c.tick(t0 + Duration::from_micros(k as u64 * 1_000_000 / fps as u64))) as f32;
                held = bend_held_next(held, true, dt);
            }
            assert!((held - 2.0).abs() < 0.05, "at {fps} fps a 2 s hold counted {held} s");
        }
        assert_eq!(bend_held_next(1.5, false, 0.1), 0.0, "letting go starts over");
    }
}

#[cfg(test)]
mod stems_banner_tests {
    use super::*;
    use crate::livestems::LiveState;

    fn lines(st: Option<&LiveState>, elapsed: f64, eta: Option<f64>, missing: bool, wants: bool) -> Option<[String; 2]> {
        stems_banner_lines(st, elapsed, eta, missing, wants)
    }

    /// The frame after the press: the pass has made no progress, and the deck already says so, with the expectation.
    #[test]
    fn the_deck_says_starting_with_the_expectation_from_the_press() {
        let st = LiveState::default();
        let l = lines(Some(&st), 0.4, None, false, false).expect("the banner is there at 0 %");
        assert_eq!(l[0], "Making the stems: starting, 0 s");
        assert!(l[1].contains("1 to 2 minutes") && l[1].contains("song keeps playing"), "{l:?}");
        assert_eq!(lines(Some(&st), 42.9, None, false, false).unwrap()[0], "Making the stems: starting, 42 s");
    }

    #[test]
    fn it_turns_into_percent_and_time_left_and_goes_when_the_stems_are_in() {
        let st = LiveState { ml: 0.42, ..Default::default() };
        assert_eq!(lines(Some(&st), 30.0, None, false, false).unwrap()[0], "Making the stems: 42 %");
        let with_eta = lines(Some(&st), 30.0, Some(105.0), false, false).unwrap()[0].clone();
        assert!(with_eta.starts_with("Making the stems: 42 %, ") && with_eta.contains("left"), "{with_eta}");
        assert!(lines(Some(&LiveState { finished: true, ..st }), 90.0, None, false, false).is_none());
    }

    /// The stripe's one-line form says every state of the big banner, and the sizes without a waveform of their own are the ones that use it.
    #[test]
    fn every_state_is_said_on_the_stripe_of_a_deck_without_its_own_waveform() {
        for size in [DeckSize::Micro, DeckSize::Small, DeckSize::ParallelSlim, DeckSize::ParallelFull] {
            assert!(!deck_has_own_wave(size, size.is_parallel(), false), "{size:?}: the stems go on the stripe");
        }
        for size in [DeckSize::Essential, DeckSize::Full, DeckSize::Advanced] {
            assert!(deck_has_own_wave(size, false, false), "{size:?} has its own waveform");
        }
        assert!(!deck_has_own_wave(DeckSize::Full, true, false), "a stacked waveform is not in the deck");
        let short = |st: Option<&LiveState>, miss: bool, wants: bool| stems_short_line(st, 7.0, Some(105.0), miss, wants);
        // the missing-model case: with and without a job, with where to get it
        let none = short(None, true, true).expect("missing model, no job");
        assert_eq!(none.0, "Stems model missing: the full song plays");
        assert_eq!(none.1, Some(STEMS_WHERE));
        let rough_only = short(Some(&LiveState { rough: 1.0, ..Default::default() }), true, false).unwrap();
        assert_eq!(rough_only.0, "Stems model missing: rough stems only");
        assert!(short(None, true, false).is_none() && short(None, false, true).is_none());
        // starting, percent, rough, done
        assert_eq!(short(Some(&LiveState::default()), false, false).unwrap().0, "Making stems: starting, 7 s (1 to 2 min)");
        let pct = short(Some(&LiveState { ml: 0.42, ..Default::default() }), false, false).unwrap().0;
        assert!(pct.starts_with("Making stems: 42 %, ") && pct.contains("left"), "{pct}");
        let rough = short(Some(&LiveState { rough: 1.0, ..Default::default() }), false, false).unwrap().0;
        assert!(rough.starts_with("Rough stems playing"), "{rough}");
        let mixed = short(Some(&LiveState { rough: 1.0, ml: 0.4, ..Default::default() }), false, false).unwrap().0;
        assert!(mixed.starts_with("Rough stems playing; full: 40 %"), "{mixed}");
        assert!(short(Some(&LiveState { ml: 1.0, full: true, finished: true, ..Default::default() }), false, false).is_none());
        // short enough for a Micro stripe: the main line about 45 characters, with where to get it under 80
        for (line, w) in [none, rough_only] {
            assert!(line.len() <= 46, "{line}");
            assert!(line.len() + 2 + w.map_or(0, |w| w.len()) <= 80);
        }
        // the one-line and the big banner agree on when there is something to say
        for (st, miss, wants) in [(None, true, true), (None, false, true), (Some(LiveState::default()), false, false), (Some(LiveState { finished: true, ..Default::default() }), false, false), (Some(LiveState { rough: 1.0, ..Default::default() }), true, false)] {
            assert_eq!(stems_short_line(st.as_ref(), 3.0, None, miss, wants).is_some(), stems_banner_lines(st.as_ref(), 3.0, None, miss, wants).is_some());
        }
    }

    /// The check runs on each event and not otherwise: the first read, the STEM press, a finished download, Preferences closing.
    #[test]
    fn the_model_check_runs_on_each_event_and_never_on_a_timer() {
        use std::sync::atomic::Ordering::Relaxed;
        for why in [ModelCheck::Start, ModelCheck::StemPress, ModelCheck::DownloadDone, ModelCheck::PrefsClosed] {
            let before = MODEL_CHECKS.load(Relaxed);
            recheck_stems_model(why);
            assert!(MODEL_CHECKS.load(Relaxed) > before, "{why:?} did not look at the model");
            assert_eq!(MODEL_STATE.load(Relaxed) == 2, !crate::stems::can_separate(), "{why:?}: the answer follows the files");
        }
        // reading the answer again and again does not look again
        let before = MODEL_CHECKS.load(Relaxed);
        for _ in 0..1000 {
            let _ = stems_model_missing();
        }
        assert!(MODEL_CHECKS.load(Relaxed) <= before + 1, "the answer is cached between events");
        // a download that has not finished leaves it alone when the model is there
        MODEL_STATE.store(1, Relaxed);
        let n = MODEL_CHECKS.load(Relaxed);
        model_download_may_have_finished();
        assert_eq!(MODEL_CHECKS.load(Relaxed), n, "no look when the model was already there");
        MODEL_STATE.store(2, Relaxed);
        model_download_may_have_finished();
        assert_eq!(MODEL_CHECKS.load(Relaxed), n + 1, "a finished download is looked at when the model was missing");
    }

    /// (1) no model: the deck says so, plainly, with where to get it; with and without a job; never a silent success.
    #[test]
    fn a_stem_deck_without_the_model_says_so_and_where_to_get_it() {
        let none = lines(None, 0.0, None, true, true).expect("no stems and no model: said on the deck");
        assert_eq!(none[0], "Stems model not installed: the full song plays");
        assert!(none[1].contains("Preferences > Stems model"), "{none:?}");
        assert!(none[1].contains("Combine Package Manager"), "{none:?}");
        assert!(lines(None, 0.0, None, true, false).is_none(), "a track deck that never asked says nothing");
        assert!(lines(None, 0.0, None, false, true).is_none(), "with the model there is nothing to apologise for");
        // rough stems playing (running or finished): labelled rough, with the way to the model
        for finished in [false, true] {
            let st = LiveState { rough: 1.0, finished, note: "rough stems only (no stems models here)".into(), ..Default::default() };
            let l = lines(Some(&st), 9.0, None, true, false).unwrap();
            assert_eq!(l[0], "Stems model not installed: rough stems only", "finished {finished}");
            assert!(l[1].contains("Preferences > Stems model"));
        }
    }

    /// (2) rough stems are labelled while they are what plays, and the label changes when the full result is in.
    #[test]
    fn rough_stems_are_labelled_until_the_full_result_is_in() {
        let rough = LiveState { rough: 1.0, ..Default::default() };
        let l = lines(Some(&rough), 12.0, None, false, false).unwrap();
        assert!(l[0].starts_with("Rough stems playing"), "{l:?}");
        let part = LiveState { rough: 1.0, ml: 0.4, ..Default::default() };
        let l = lines(Some(&part), 50.0, Some(80.0), false, false).unwrap();
        assert!(l[0].starts_with("Rough stems playing; the full stems: 40 %"), "{l:?}");
        let done = LiveState { rough: 1.0, ml: 1.0, full: true, finished: true, ..Default::default() };
        assert!(lines(Some(&done), 90.0, None, false, false).is_none(), "the label is gone when the full stems are in");
    }
}

#[cfg(test)]
mod stem_quick_toggle_tests {
    use super::*;

    fn mutes(d: &Deck) -> [bool; 4] {
        std::array::from_fn(|k| d.stem[k].mute)
    }

    #[test]
    fn toggle_aca_solos_vocals_and_restores_all_on_second_press() {
        let mut e = Engine::new(44100.0);
        let d = &mut e.decks[0];
        assert_eq!(mutes(d), [false, false, false, false]);
        assert!(!is_aca(d));

        toggle_aca(d);
        assert_eq!(mutes(d), [true, true, true, false]);
        assert!(is_aca(d));
        assert!(!is_inst(d));

        toggle_aca(d);
        assert_eq!(mutes(d), [false, false, false, false]);
        assert!(!is_aca(d));
    }

    #[test]
    fn toggle_inst_mutes_vocals_and_restores_all_on_second_press() {
        let mut e = Engine::new(44100.0);
        let d = &mut e.decks[0];
        assert_eq!(mutes(d), [false, false, false, false]);
        assert!(!is_inst(d));

        toggle_inst(d);
        assert_eq!(mutes(d), [false, false, false, true]);
        assert!(is_inst(d));
        assert!(!is_aca(d));

        toggle_inst(d);
        assert_eq!(mutes(d), [false, false, false, false]);
        assert!(!is_inst(d));
    }

    #[test]
    fn aca_and_inst_switch_cleanly_between_each_other_and_from_custom_mutes() {
        let mut e = Engine::new(44100.0);
        let d = &mut e.decks[0];
        // Custom mute state: Drums + Bass muted
        d.stem[0].mute = true;
        d.stem[1].mute = true;
        assert!(!is_aca(d) && !is_inst(d));

        toggle_aca(d);
        assert_eq!(mutes(d), [true, true, true, false]);

        toggle_inst(d);
        assert_eq!(mutes(d), [false, false, false, true]);

        toggle_aca(d);
        assert_eq!(mutes(d), [true, true, true, false]);
    }

    #[test]
    fn drum_sep_five_part_maps_cleanly_onto_deck_controls_and_aca_inst() {
        let frames = 64usize;
        let sr = 44_100u32;
        let t = std::sync::Arc::new(crate::track::Track {
            title: "drumsep".into(),
            artist: String::new(),
            sr,
            data: vec![0.0f32; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None,
            wave: Vec::new(),
            key: None,
        });
        let kick = vec![0.4f32; frames * 2];
        let snare = vec![0.2f32; frames * 2];
        let cymbals = vec![0.1f32; frames * 2];
        let toms = vec![0.05f32; frames * 2];
        let other = vec![0.03f32; frames * 2];
        let stems = crate::stemdeck::stems_from_drum_sep(
            &t,
            [&kick, &snare, &cymbals, &toms, &other],
        );
        let mut e = Engine::new(sr as f32);
        let d = &mut e.decks[0];
        d.load(t, None);
        d.stems = Some(stems.clone());

        assert!(is_drum_sep_stems(d));
        assert_eq!(stems[0].name, "KICK");
        assert_eq!(stems[1].name, "SNARE");
        assert_eq!(stems[2].name, "CYMBALS");
        assert_eq!(stems[3].name, "TOMS+OTH");
        assert!((stems[3].frame(0).0 - 0.08).abs() < 1e-4);

        // ACA isolates Kick+Snare [0, 1]; INST isolates Cymbals+Toms/Other [2, 3].
        toggle_aca(d);
        assert!(is_aca(d));
        assert_eq!(mutes(d), [false, false, true, true]);

        let mut mix = vec![0.0f32; frames * 2];
        crate::stemdeck::render_drum_sep_mix(
            [&kick, &snare, &cymbals, &toms, &other],
            &d.stem,
            &mut mix,
        );
        assert!((mix[0] - 0.6).abs() < 1e-4, "expected kick+snare = 0.6, got {}", mix[0]);

        toggle_inst(d);
        assert!(is_inst(d));
        assert_eq!(mutes(d), [true, true, false, false]);

        crate::stemdeck::render_drum_sep_mix(
            [&kick, &snare, &cymbals, &toms, &other],
            &d.stem,
            &mut mix,
        );
        assert!((mix[0] - 0.18).abs() < 1e-4, "expected cymbals+toms+other = 0.18, got {}", mix[0]);
    }
}
