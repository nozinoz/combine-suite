//! HV-020: the Remix Deck, as Traktor Pro 4's: 4 sample slots of 16 cells each. A cell holds a
//! sample (a loop or a one-shot); one cell per slot plays at a time. Triggering a cell starts it
//! on the next quantise boundary of the master clock (the effects' clock: the tempo master's beat
//! grid, else the free-running Master Clock), and synced loops are read from the clock's beat, so
//! they stay in phase with the tempo master through tempo changes. Each slot has a volume, a mute
//! and a one-knob filter (low pass left, high pass right; stemdeck.rs's).
//!
//! What only the user interface changes is `RemixCtl` (plain values the real-time link copies to
//! the audio thread, rt.rs). The samples (`RemixSet`) are made off the audio thread and handed
//! over in an `Arc`; the audio thread only reads them. `RemixRt` is the audio thread's running
//! state and `SlotState` what it reports back (the cell playing or waiting, the loop's progress).
//! Nothing here allocates on the audio thread.
//!
//! Samples are the user's own (the browser, a Remix Set's files, or captured from a deck); none
//! are bundled (never NI's).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::stemdeck::StemFilter;

pub const NSLOTS: usize = 4;
pub const NCELLS: usize = 16;

/// Quantize Selector values in beats, as Traktor's Remix Deck (1/4 beat to 4 bars).
pub const QUANT_BEATS: [f64; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
pub const QUANT_NAMES: [&str; 7] = ["1/4", "1/2", "1", "2", "1 Bar", "2 Bars", "4 Bars"];
/// Default quantise: one beat (the manual's example, 3249).
pub const QUANT_DEFAULT: u8 = 2;
/// A trigger this late after a boundary (in beats) still starts on that boundary, in phase,
/// instead of waiting for the next one.
const LATE_BEATS: f64 = 1.0 / 16.0;
/// Fade in and out of a cell, so starting and stopping does not click.
const FADE_SECS: f32 = 0.004;

/// Play Mode of a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PlayMode {
    #[default]
    Loop,
    OneShot,
}

/// One cell's sample: interleaved stereo at its own rate.
pub struct Cell {
    pub name: String,
    pub path: Option<PathBuf>,
    pub sr: f32,
    pub data: Vec<f32>,
    pub frames: usize,
    /// Length in beats (synced cells are played over this many beats of the master clock).
    pub beats: f64,
    pub mode: PlayMode,
    /// Synced to the master tempo (else played at its own speed).
    pub sync: bool,
}

impl Cell {
    /// From interleaved stereo samples; the length in beats is guessed (`guess_beats`), or taken
    /// from `bpm` when the sample's tempo is known.
    pub fn new(name: String, path: Option<PathBuf>, sr: f32, data: Vec<f32>, bpm: Option<f64>) -> Cell {
        let frames = data.len() / 2;
        let secs = frames as f64 / sr.max(1.0) as f64;
        let beats = match bpm.filter(|b| (40.0..=250.0).contains(b)) {
            Some(b) => snap_beats(secs * b / 60.0),
            None => guess_beats(secs),
        };
        // short sounds are one-shots (Traktor: samples under a beat; **estimated** threshold)
        let mode = if beats < 1.0 { PlayMode::OneShot } else { PlayMode::Loop };
        Cell { name, path, sr, data, frames, beats: beats.max(0.25), mode, sync: true }
    }

    /// A copy with another Play Mode and Sync (the sample copied: off the audio thread).
    pub fn with(&self, mode: PlayMode, sync: bool) -> Cell {
        Cell { name: self.name.clone(), path: self.path.clone(), sr: self.sr, data: self.data.clone(), frames: self.frames, beats: self.beats, mode, sync }
    }

    /// The tempo the sample has at its length in beats.
    pub fn bpm(&self) -> f64 {
        let secs = self.frames as f64 / self.sr.max(1.0) as f64;
        if secs <= 0.0 { 0.0 } else { self.beats * 60.0 / secs }
    }

    #[inline]
    fn at(&self, f: f64, wrap: bool) -> [f32; 2] {
        let n = self.frames;
        if n < 2 || f < 0.0 {
            return [0.0; 2];
        }
        let i = f.floor() as usize;
        if i >= n {
            return [0.0; 2];
        }
        let j = if i + 1 < n { i + 1 } else if wrap { 0 } else { i };
        let fr = (f - i as f64) as f32;
        let d = &self.data;
        [d[2 * i] + (d[2 * j] - d[2 * i]) * fr, d[2 * i + 1] + (d[2 * j + 1] - d[2 * i + 1]) * fr]
    }
}

/// A beat count snapped to a power of two when it is close to one (loops), else to whole beats.
pub fn snap_beats(b: f64) -> f64 {
    if b < 0.75 {
        return (b * 4.0).round().max(1.0) / 4.0;
    }
    let p = 2f64.powf(b.log2().round());
    if (b / p - 1.0).abs() < 0.06 { p } else { b.round().max(1.0) }
}

/// A sample's length in beats when its tempo is not known: the power of two of beats that puts
/// its tempo nearest 125 BPM within 80..170 (a 2 s loop is 4 beats at 120). Shorter than a beat
/// at 170 BPM: a one-shot, measured at 125 BPM.
pub fn guess_beats(secs: f64) -> f64 {
    if secs <= 0.0 {
        return 0.25;
    }
    let mut best: Option<(f64, f64)> = None;
    for k in 0..8 {
        let b = 2f64.powi(k);
        let bpm = b * 60.0 / secs;
        if (80.0..=170.0).contains(&bpm) {
            let d = (bpm - 125.0).abs();
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((b, d));
            }
        }
    }
    best.map(|(b, _)| b).unwrap_or_else(|| snap_beats(secs * 125.0 / 60.0))
}

/// The samples of a Remix Deck: 4 slots of 16 cells.
#[derive(Clone, Default)]
pub struct RemixSet {
    pub name: String,
    pub cells: [[Option<Arc<Cell>>; NCELLS]; NSLOTS],
}

impl RemixSet {
    pub fn cell(&self, s: usize, c: usize) -> Option<&Arc<Cell>> {
        self.cells.get(s)?.get(c)?.as_ref()
    }
    /// A copy with cell (s, c) set (the other cells shared).
    pub fn with_cell(&self, s: usize, c: usize, cell: Option<Arc<Cell>>) -> RemixSet {
        let mut n = self.clone();
        if s < NSLOTS && c < NCELLS {
            n.cells[s][c] = cell;
        }
        n
    }
    /// The first empty cell of slot s.
    pub fn free_cell(&self, s: usize) -> Option<usize> {
        self.cells.get(s)?.iter().position(|c| c.is_none())
    }
    pub fn is_empty(&self) -> bool {
        self.cells.iter().flatten().all(|c| c.is_none())
    }
    /// Samples placed in order: slot by slot, 16 cells each (a Remix Set's files, `place`).
    pub fn from_cells(name: String, cells: Vec<Cell>) -> RemixSet {
        let mut s = RemixSet { name, ..Default::default() };
        for (k, c) in cells.into_iter().take(NSLOTS * NCELLS).enumerate() {
            s.cells[k / NCELLS][k % NCELLS] = Some(Arc::new(c));
        }
        s
    }
}

/// A slot's controls (the user interface's).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SlotCtl {
    /// 0..1, gain is the square.
    pub volume: f32,
    pub mute: bool,
    pub filter_on: bool,
    /// 0..1, centre 0.5 = off.
    pub filter: f32,
    /// The cell asked for (-1: stop), and a count of presses: each new count is one trigger.
    pub want: i8,
    pub seq: u32,
}

impl Default for SlotCtl {
    fn default() -> Self {
        SlotCtl { volume: 0.8, mute: false, filter_on: true, filter: 0.5, want: -1, seq: 0 }
    }
}

/// A Remix Deck's controls.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RemixCtl {
    /// The deck is a Remix Deck (its flavour).
    pub on: bool,
    pub quant: bool,
    pub quant_idx: u8,
    pub slot: [SlotCtl; NSLOTS],
}

impl Default for RemixCtl {
    fn default() -> Self {
        RemixCtl { on: false, quant: true, quant_idx: QUANT_DEFAULT, slot: [SlotCtl::default(); NSLOTS] }
    }
}

impl RemixCtl {
    pub fn quant_beats(&self) -> f64 {
        QUANT_BEATS[(self.quant_idx as usize).min(QUANT_BEATS.len() - 1)]
    }
    /// Press cell c of slot s: it plays (on the next boundary); pressing the cell already playing
    /// starts it again (Traktor's Trigger, Retrigger).
    pub fn trigger(&mut self, s: usize, c: usize) {
        if let Some(sl) = self.slot.get_mut(s) {
            sl.want = c.min(NCELLS - 1) as i8;
            sl.seq = sl.seq.wrapping_add(1);
        }
    }
    /// Stop slot s (on the next boundary).
    pub fn stop(&mut self, s: usize) {
        if let Some(sl) = self.slot.get_mut(s) {
            sl.want = -1;
            sl.seq = sl.seq.wrapping_add(1);
        }
    }
    pub fn stop_all(&mut self) {
        for s in 0..NSLOTS {
            if self.slot[s].want >= 0 {
                self.stop(s);
            }
        }
    }
}

/// What a slot is doing, reported by the audio thread.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SlotState {
    /// The cell sounding (-1: none) and the one waiting for its boundary (-1: none; -2: a stop).
    pub playing: i8,
    pub pending: i8,
    /// How far through the cell, 0..1.
    pub progress: f32,
    /// The clock beat the sounding cell started on (-1: none). Test runs log it, so the
    /// quantise can be checked from the log.
    pub start_beat: f64,
    /// The quantise in beats that was in force when the sounding cell was triggered (0: off),
    /// so the log measures the start against the boundary it waited for, not today's setting.
    pub start_quant: f64,
}

impl Default for SlotState {
    fn default() -> Self {
        SlotState { playing: -1, pending: -1, progress: 0.0, start_beat: -1.0, start_quant: 0.0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    cell: i8,
    /// Clock beat where the cell started (synced), or frames into it (unsynced).
    start: f64,
    pos: f64,
    /// The quantise (beats, 0: off) it waited for.
    quant: f64,
    /// Gain of the fade, and its step per frame (+ in, - out).
    g: f32,
    dg: f32,
}

#[derive(Clone, Copy, Default)]
struct SlotRt {
    seen: u32,
    /// The cell waiting, the clock beat it starts on, and the quantise it waits with.
    pending: Option<(i8, f64, f64)>,
    cur: Voice,
    old: Voice,
    filt: StemFilter,
}

/// The audio thread's running state of a Remix Deck. Plain values only.
#[derive(Clone, Copy, Default)]
pub struct RemixRt {
    slots: [SlotRt; NSLOTS],
    pub hits: u32,
    /// Clock beat of the last cell start (the tests check it lies on the boundary).
    pub last_start: f64,
}

/// The master clock over a block: tempo, beat at the first frame, beats per frame.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct BlockClock {
    pub bpm: f64,
    pub beat0: f64,
    pub inc: f64,
}

/// Where a trigger at clock beat `b` starts with quantise `q` (0: now).
pub fn fire_beat(b: f64, q: f64) -> f64 {
    if q <= 0.0 {
        return b;
    }
    let fl = (b / q).floor() * q;
    if b - fl <= LATE_BEATS.min(q * 0.25) { fl } else { fl + q }
}

impl RemixRt {
    /// One block into `buf` (cleared, then `frames` frames). `playing`: the deck's play state (a
    /// stopped Remix Deck is silent; its slots keep their cells and come back in phase).
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, set: Option<&RemixSet>, ctl: &RemixCtl, st: &mut [SlotState; NSLOTS], playing: bool, clk: BlockClock, out_sr: f32, buf: &mut Vec<[f32; 2]>, frames: usize) {
        buf.clear();
        buf.resize(frames, [0.0; 2]);
        let q = if ctl.quant { ctl.quant_beats() } else { 0.0 };
        let fade = 1.0 / (FADE_SECS * out_sr).max(1.0);
        for (s, sl) in self.slots.iter_mut().enumerate() {
            let c = &ctl.slot[s];
            if c.seq != sl.seen {
                sl.seen = c.seq;
                sl.pending = Some((c.want, fire_beat(clk.beat0, q), q));
            }
            // the clock went back (the tempo master jumped): a waiting cell takes the next boundary
            if let Some((w, at, pq)) = sl.pending {
                if at > clk.beat0 + pq + LATE_BEATS {
                    sl.pending = Some((w, fire_beat(clk.beat0, pq), pq));
                }
            }
            sl.filt.set(c.filter_on, c.filter, out_sr);
            let vol = if c.mute { 0.0 } else { c.volume.clamp(0.0, 1.0).powi(2) };
            for (n, out) in buf.iter_mut().enumerate() {
                let beat = clk.beat0 + clk.inc * n as f64;
                if let Some((want, at, pq)) = sl.pending {
                    if beat >= at {
                        sl.pending = None;
                        if sl.cur.cell >= 0 && sl.cur.g > 0.0 {
                            sl.old = sl.cur;
                            sl.old.dg = -fade;
                        }
                        let ok = want >= 0 && set.and_then(|x| x.cell(s, want as usize)).is_some();
                        sl.cur = if ok {
                            self.hits = self.hits.wrapping_add(1);
                            self.last_start = at;
                            // started late on its boundary: read from where the boundary was
                            let unsynced = ((beat - at) * 60.0 / clk.bpm.max(1.0) * out_sr as f64).max(0.0);
                            Voice { cell: want, start: at, pos: unsynced, quant: pq, g: 0.0, dg: fade }
                        } else {
                            Voice { cell: -1, ..Default::default() }
                        };
                    }
                }
                if !playing {
                    continue;
                }
                let mut y = [0.0f32; 2];
                for v in [&mut sl.cur, &mut sl.old] {
                    if v.cell < 0 {
                        continue;
                    }
                    let Some(cell) = set.and_then(|x| x.cell(s, v.cell as usize)) else {
                        v.cell = -1;
                        continue;
                    };
                    let looped = cell.mode == PlayMode::Loop;
                    let f = if cell.sync {
                        let b = beat - v.start;
                        let ph = if looped { b.rem_euclid(cell.beats) } else { b };
                        ph / cell.beats * cell.frames as f64
                    } else {
                        let rate = cell.sr as f64 / out_sr.max(1.0) as f64;
                        let p = v.pos * rate;
                        v.pos += 1.0;
                        if looped { p.rem_euclid(cell.frames.max(1) as f64) } else { p }
                    };
                    if !looped && f >= cell.frames as f64 {
                        v.cell = -1;
                        continue;
                    }
                    v.g = (v.g + v.dg).clamp(0.0, 1.0);
                    if v.dg < 0.0 && v.g <= 0.0 {
                        v.cell = -1;
                        continue;
                    }
                    let x = cell.at(f, looped);
                    y[0] += x[0] * v.g;
                    y[1] += x[1] * v.g;
                }
                for ch in 0..2 {
                    out[ch] += sl.filt.tick(ch, y[ch]) * vol;
                }
            }
            // the status
            let cur = sl.cur.cell;
            st[s].playing = cur;
            st[s].start_beat = if cur >= 0 { sl.cur.start } else { -1.0 };
            st[s].start_quant = if cur >= 0 { sl.cur.quant } else { 0.0 };
            st[s].pending = match sl.pending {
                Some((w, _, _)) if w >= 0 => w,
                Some(_) => -2,
                None => -1,
            };
            st[s].progress = match set.and_then(|x| (cur >= 0).then(|| x.cell(s, cur as usize)).flatten()) {
                Some(cell) if cell.sync => {
                    let b = clk.beat0 + clk.inc * frames as f64 - sl.cur.start;
                    let ph = if cell.mode == PlayMode::Loop { b.rem_euclid(cell.beats) } else { b.min(cell.beats) };
                    (ph / cell.beats) as f32
                }
                Some(cell) => ((sl.cur.pos * cell.sr as f64 / out_sr as f64) / cell.frames.max(1) as f64).rem_euclid(1.0) as f32,
                None => 0.0,
            };
        }
    }

    /// Anything sounding or waiting to (the deck's channel must keep running).
    pub fn busy(&self) -> bool {
        self.slots.iter().any(|s| s.cur.cell >= 0 || s.old.cell >= 0 || s.pending.is_some())
    }
}

// ---- loading samples (off the audio thread) -----------------------------------------------------

/// A sample file decoded into a cell (the whole file; a song is a long loop).
pub fn load_cell(path: &Path) -> Result<Cell, String> {
    let d = crate::track::decode_file(path, crate::track::Timeline::Gapless)?;
    if d.data.len() < 4 {
        return Err("no audio".into());
    }
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let bpm = bpm_in_name(&name);
    Ok(Cell::new(name, Some(path.to_path_buf()), d.sr as f32, d.data, bpm))
}

/// A tempo written in a sample's name ("drum loop 124bpm", "Bass_128_BPM"), as sample packs do.
pub fn bpm_in_name(name: &str) -> Option<f64> {
    let l = name.to_ascii_lowercase();
    let i = l.find("bpm")?;
    let head = l[..i].trim_end_matches([' ', '_', '-']);
    let digits: String = head.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<f64>().ok().filter(|b| (40.0..=250.0).contains(b))
}

/// A Remix Set (.trak): its sample files decoded into cells, in order (the files that cannot be
/// read are skipped and named in the second list).
pub fn load_set(path: &Path) -> Result<(RemixSet, Vec<String>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let files = crate::collection::parse_trak(&text);
    if files.is_empty() {
        return Err("no samples in the Remix Set".into());
    }
    let mut cells = Vec::new();
    let mut bad = Vec::new();
    for f in files {
        match load_cell(&f) {
            Ok(c) => cells.push(c),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    Ok((RemixSet::from_cells(name, cells), bad))
}

/// A deck's loop (track frames `a..b`, `beats` long) copied into a cell (Capture).
pub fn capture(t: &crate::track::Track, a: f64, b: f64, beats: f64, name: String) -> Option<Cell> {
    let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize).min(t.frames));
    if b <= a + 1 || beats <= 0.0 {
        return None;
    }
    // (a streamed song has no whole buffer: its frames are read through the stream, in memory only near the playhead)
    let data: Vec<f32> = if t.stream.is_some() { (a..b).flat_map(|i| { let (l, r) = t.frame(i); [l, r] }).collect() } else { t.data[2 * a..2 * b].to_vec() };
    let mut c = Cell::new(name, None, t.sr as f32, data, None);
    c.beats = beats;
    c.mode = PlayMode::Loop;
    Some(c)
}

// ---- Traktor Pak (HV-058) -------------------------------------------------------------------------
//
// From reference/parity/rea/pak-and-link-playlists.md (static trace of Traktor Pro 4.4.1). A Pak is
// a Remix Set package in NI's sound repository: frames of
//   u64 length (from this field), u32 magic 0x4e495344 ("DSIN" on disk), u32 item type,
//   u32 version (1), u32 1, then the body, which may hold child frames.
// Traktor's items (TraktorSet, TraktorSlot, TraktorCell, TraktorOrphan) carry, after a header of
// u64 + 3 × u32, one property blob: u32 version (1), u32 format, u32 storage (0 plain, 1 zlib),
// u32 size, then a string (u32 length + bytes) or u32 compressed size + a zlib stream; the text is
// a boost property tree. Not in the trace, so read here without assuming them: the item type ids
// (items are told apart by their keys), the tree syntax (XML, JSON and INFO are read), the byte
// order flag (little endian, as on this PC), and the audio inside a Pak (cells are resolved by
// RelativeFilename next to the Pak; samples stored only inside it are reported, not decoded).
// There is no NML in a Pak. No real Pak has been seen: tests use synthetic ones.

/// The repository frame magic.
pub const PAK_MAGIC: u32 = 0x4e49_5344;

fn le32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn le64(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// Is this a Traktor Pak (an NI sound repository)? By the first frame's magic, not the name.
pub fn is_pak(b: &[u8]) -> bool {
    le32(b, 8) == Some(PAK_MAGIC) && le32(b, 16) == Some(1) && le32(b, 20) == Some(1) && le64(b, 0).is_some_and(|n| n >= 24 && n as usize <= b.len())
}

/// Is this file a Traktor Pak? By its first frame (24 bytes), not its name.
pub fn file_is_pak(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 24];
    let Ok(mut f) = std::fs::File::open(p) else { return false };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    // the magic, version 1 and the 1 after it, and a first frame that fits the file
    let n = u64::from_le_bytes(head[..8].try_into().unwrap());
    le32(&head, 8) == Some(PAK_MAGIC) && le32(&head, 16) == Some(1) && le32(&head, 20) == Some(1) && (24..=len).contains(&n)
}

/// A Remix Set file of either kind (a .trak, or a Traktor Pak known by its content).
pub fn load_any_set(path: &Path) -> Result<(RemixSet, Vec<String>), String> {
    if file_is_pak(path) { load_pak(path) } else { load_set(path) }
}

/// One property of a Pak item (as written: name and text).
pub type Props = Vec<(String, String)>;

fn prop<'a>(p: &'a Props, k: &str) -> Option<&'a str> {
    p.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PakCell {
    pub props: Props,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PakSlot {
    pub props: Props,
    pub cells: Vec<PakCell>,
}
/// A Remix Set read from a Pak.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PakSet {
    pub props: Props,
    pub slots: Vec<PakSlot>,
    /// Samples in the Pak that no cell uses (TraktorOrphan FileName).
    pub orphans: Vec<String>,
    /// The samples stored in the Pak (AudioSampleItem), in file order.
    pub samples: Vec<PakSample>,
    /// Items left unread under a locked EncryptionItem.
    pub locked: usize,
}

impl PakCell {
    pub fn get(&self, k: &str) -> Option<&str> {
        prop(&self.props, k)
    }
}
impl PakSlot {
    pub fn get(&self, k: &str) -> Option<&str> {
        prop(&self.props, k)
    }
}
impl PakSet {
    pub fn get(&self, k: &str) -> Option<&str> {
        prop(&self.props, k)
    }
    pub fn title(&self) -> String {
        self.get("Title").filter(|t| !t.trim().is_empty()).unwrap_or("Traktor Pak").to_string()
    }
}

/// The key/value pairs of a property tree's text: XML (`<Key>value</Key>`), JSON (`"Key": value`)
/// or INFO (`Key value` lines). Nesting is flattened; the leaf names are kept.
pub fn pak_props(text: &str) -> Props {
    let t = text.trim_start_matches('\u{feff}').trim();
    let mut out = Vec::new();
    if t.starts_with('<') {
        let mut rest = t;
        while let Some(i) = rest.find('<') {
            rest = &rest[i + 1..];
            if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('!') {
                continue;
            }
            let Some(gt) = rest.find('>') else { break };
            let name = rest[..gt].split_whitespace().next().unwrap_or("").trim_end_matches('/').to_string();
            let body = &rest[gt + 1..];
            if let Some(end) = body.find('<') {
                if body[end..].starts_with(&format!("</{name}>")) && !name.is_empty() {
                    out.push((name, xml_text(&body[..end])));
                }
            }
        }
    } else if t.starts_with('{') {
        let mut rest = t;
        while let Some(i) = rest.find('"') {
            rest = &rest[i + 1..];
            let Some(j) = rest.find('"') else { break };
            let key = rest[..j].to_string();
            let after = rest[j + 1..].trim_start();
            let Some(after) = after.strip_prefix(':') else {
                rest = &rest[j + 1..];
                continue;
            };
            let after = after.trim_start();
            if let Some(s) = after.strip_prefix('"') {
                let e = s.find('"').unwrap_or(s.len());
                out.push((key, s[..e].to_string()));
                rest = &s[(e + 1).min(s.len())..];
            } else if after.starts_with('{') || after.starts_with('[') {
                rest = after;
            } else {
                let e = after.find([',', '}', ']', '\n']).unwrap_or(after.len());
                out.push((key, after[..e].trim().to_string()));
                rest = &after[e..];
            }
        }
    } else {
        for line in t.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with(';') || l == "{" || l == "}" {
                continue;
            }
            let (k, v) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
            let v = v.trim().trim_end_matches('{').trim();
            out.push((k.to_string(), v.trim_matches('"').to_string()));
        }
    }
    out
}

fn xml_text(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// What a Pak item is, by its keys (the item type ids are not in the trace).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PakKind {
    Set,
    Slot,
    Cell,
    Orphan,
}

fn pak_kind(p: &Props) -> Option<PakKind> {
    let has = |k: &str| prop(p, k).is_some();
    Some(if has("RelativeFilename") || has("TriggerType") || has("PlayType") {
        PakKind::Cell
    } else if has("FileName") && p.len() <= 2 {
        PakKind::Orphan
    } else if has("FxEnable") || has("PunchEnable") || has("Keylock") {
        PakKind::Slot
    } else if has("Title") || has("QuantValue") || has("QuantState") {
        PakKind::Set
    } else {
        return None;
    })
}

/// The property blob at `i` (after a Traktor item's 20-byte header), as text.
fn pak_blob(b: &[u8], i: usize, end: usize) -> Option<String> {
    let (ver, _format, storage, size) = (le32(b, i)?, le32(b, i + 4)?, le32(b, i + 8)?, le32(b, i + 12)? as usize);
    if ver != 1 || storage > 1 || size > 16 << 20 {
        return None;
    }
    let n = le32(b, i + 16)? as usize;
    let data = b.get(i + 20..(i + 20 + n).min(end))?;
    if data.len() != n {
        return None;
    }
    let raw = if storage == 0 { data.to_vec() } else { inflate_zlib(data)? };
    (storage == 0 || raw.len() == size).then(|| String::from_utf8_lossy(&raw).trim_end_matches('\0').to_string())
}

/// A sample stored inside a Pak (AudioSampleItem, item type 0x70): 32-bit float PCM, planar
/// in the file, interleaved here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PakSample {
    pub rate: u32,
    pub channels: u32,
    /// Interleaved frames (channels × frames values).
    pub data: Vec<f32>,
    /// The item's base body (where its name sits; its layout is not traced), for matching a
    /// cell's RelativeFilename.
    base: Vec<u8>,
}

impl PakSample {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels.max(1) as usize
    }
    /// Does its base body hold this file name (UTF-8 or UTF-16LE)?
    fn named(&self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        let u8s = name.as_bytes();
        let u16s: Vec<u8> = name.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        self.base.windows(u8s.len()).any(|w| w == u8s) || self.base.windows(u16s.len()).any(|w| w == u16s.as_slice())
    }
    /// As stereo interleaved (a mono sample doubled; more than 2 channels: the first 2).
    pub fn stereo(&self) -> Vec<f32> {
        let ch = self.channels.max(1) as usize;
        (0..self.frames()).flat_map(|f| [self.data[f * ch], self.data[f * ch + (ch > 1) as usize]]).collect()
    }
}

/// AudioSampleItem, ExternalFileReference and EncryptionItem type ids (trace section 3).
pub const PAK_AUDIO: u32 = 0x70;
pub const PAK_EXTREF: u32 = 0x6e;
pub const PAK_CRYPT: u32 = 0x74;

/// A derived item (0x70 / 0x6e / 0x74) at `p`: the outer header (u64 length, magic, id, version
/// 1), then an inner base frame (u64 length, magic, id 1, version 1, 1), then the derived body.
/// Returns (outer end, base body, derived body start).
fn pak_derived(b: &[u8], p: usize) -> Option<(usize, std::ops::Range<usize>, usize)> {
    let n = le64(b, p)? as usize;
    let q = p + 20;
    if n < 44 || p + n > b.len() || le32(b, q + 8)? != PAK_MAGIC || le32(b, q + 12)? != 1 || le32(b, q + 16)? != 1 || le32(b, q + 20)? != 1 {
        return None;
    }
    let ni = le64(b, q)? as usize;
    (ni >= 24 && q + ni <= p + n).then_some((p + n, q + 24..q + ni, q + ni))
}

/// The samples of an AudioSampleItem's derived body at `d` (up to `end`).
fn pak_audio(b: &[u8], d: usize, end: usize, base: &[u8]) -> Option<PakSample> {
    if le32(b, d)? != 1 || le32(b, d + 8)? != 1 {
        return None;
    }
    let (rate, n, ch) = (le32(b, d + 4)?, le32(b, d + 12)? as usize, le32(b, d + 16)?);
    if !(1..=32).contains(&ch) || rate == 0 || n > 64 << 20 {
        return None;
    }
    let start = d + 20;
    let words = n.checked_mul(ch as usize)?;
    if start + words * 4 > end {
        return None;
    }
    let at = |i: usize| f32::from_le_bytes(b[start + 4 * i..start + 4 * i + 4].try_into().unwrap());
    // planar in the file (channel 0's samples, then channel 1's ...), interleaved here
    let data = (0..n).flat_map(|f| (0..ch as usize).map(move |c| (c, f))).map(|(c, f)| at(c * n + f)).collect();
    Some(PakSample { rate, channels: ch, data, base: base.to_vec() })
}

/// Read a Pak: its Remix Sets with their slots, cells, orphan samples and the samples stored in
/// it. Frames are found by their magic and nested by their byte ranges; a cell outside any slot
/// goes to the slots in order, 16 to a slot. Items under an EncryptionItem whose flag is set are
/// skipped and counted (Traktor's own reader leaves them unread).
pub fn read_pak(b: &[u8]) -> Result<Vec<PakSet>, String> {
    if !is_pak(b) {
        return Err("not a Traktor Pak (no NI repository frame at the start)".into());
    }
    // every Traktor item: (start, end, kind, props); samples: (start, end, sample); locked ranges
    let mut items: Vec<(usize, usize, PakKind, Props)> = Vec::new();
    let mut samples: Vec<(usize, usize, PakSample)> = Vec::new();
    let mut locked: Vec<(usize, usize)> = Vec::new();
    let mut p = 0;
    while p + 24 <= b.len() {
        if le32(b, p + 8) == Some(PAK_MAGIC) && le32(b, p + 16) == Some(1) {
            let id = le32(b, p + 12).unwrap_or(0);
            if matches!(id, PAK_AUDIO | PAK_EXTREF | PAK_CRYPT | 0x73) {
                if let Some((end, base, d)) = pak_derived(b, p) {
                    match id {
                        PAK_AUDIO => {
                            if let Some(s) = pak_audio(b, d, end, &b[base]) {
                                samples.push((p, end, s));
                            }
                        }
                        PAK_EXTREF => {}
                        _ => {
                            if le32(b, d) == Some(1) && b.get(d + 4).is_some_and(|f| *f != 0) {
                                locked.push((p, end));
                            }
                        }
                    }
                }
            } else if le32(b, p + 20) == Some(1) {
                let n = le64(b, p).unwrap_or(0) as usize;
                if n >= 24 && p + n <= b.len() {
                    if let Some(text) = pak_blob(b, p + 24 + 20, p + n) {
                        let props = pak_props(&text);
                        if let Some(k) = pak_kind(&props) {
                            items.push((p, p + n, k, props));
                        }
                    }
                }
            }
        }
        p += 1;
    }
    let is_locked = |s: usize, e: usize| locked.iter().any(|l| l.0 < s && e <= l.1);
    let hidden = items.iter().filter(|i| is_locked(i.0, i.1)).count() + samples.iter().filter(|s| is_locked(s.0, s.1)).count();
    items.retain(|i| !is_locked(i.0, i.1));
    samples.retain(|s| !is_locked(s.0, s.1));
    let mut sets: Vec<(usize, usize, PakSet)> = items.iter().filter(|i| i.2 == PakKind::Set).map(|i| (i.0, i.1, PakSet { props: i.3.clone(), ..Default::default() })).collect();
    if sets.is_empty() {
        sets.push((0, b.len(), PakSet::default()));
    }
    let set_of = |s: usize, e: usize, sets: &[(usize, usize, PakSet)]| sets.iter().rposition(|x| x.0 < s && e <= x.1).unwrap_or(0);
    // slots, with their place in the file
    let mut slots: Vec<(usize, usize, usize)> = Vec::new(); // (start, end, set)
    for it in items.iter().filter(|i| i.2 == PakKind::Slot) {
        let s = set_of(it.0, it.1, &sets);
        sets[s].2.slots.push(PakSlot { props: it.3.clone(), cells: Vec::new() });
        slots.push((it.0, it.1, s));
    }
    for it in items.iter().filter(|i| i.2 == PakKind::Cell) {
        let cell = PakCell { props: it.3.clone() };
        match slots.iter().enumerate().filter(|(_, sl)| sl.0 < it.0 && it.1 <= sl.1).max_by_key(|(_, sl)| sl.0) {
            Some((k, sl)) => {
                let idx = slots[..k].iter().filter(|o| o.2 == sl.2).count();
                sets[sl.2].2.slots[idx].cells.push(cell);
            }
            None => {
                let si = set_of(it.0, it.1, &sets);
                let set = &mut sets[si].2;
                if set.slots.last().is_none_or(|s| s.cells.len() >= NCELLS) {
                    set.slots.push(PakSlot::default());
                }
                set.slots.last_mut().unwrap().cells.push(cell);
            }
        }
    }
    for it in items.iter().filter(|i| i.2 == PakKind::Orphan) {
        let s = set_of(it.0, it.1, &sets);
        if let Some(f) = prop(&it.3, "FileName") {
            sets[s].2.orphans.push(f.to_string());
        }
    }
    // samples belong to the set they sit in, else to the first set
    for (s, e, smp) in samples {
        let k = set_of(s, e, &sets);
        sets[k].2.samples.push(smp);
    }
    if let Some(first) = sets.first_mut() {
        first.2.locked = hidden;
    }
    Ok(sets.into_iter().map(|s| s.2).filter(|s| !s.props.is_empty() || !s.slots.is_empty() || !s.orphans.is_empty() || !s.samples.is_empty()).collect())
}

/// Which stored sample each cell uses, in slot and cell order: the one whose item holds the cell's
/// file name; cells with no match take the samples no name matched, in order. (How an item's name
/// maps to RelativeFilename is not traced.)
pub fn pak_cell_samples(set: &PakSet) -> Vec<Option<usize>> {
    let cells: Vec<&PakCell> = set.slots.iter().flat_map(|s| s.cells.iter()).collect();
    let base = |c: &PakCell| c.get("RelativeFilename").map(|r| r.rsplit(['/', '\\']).next().unwrap_or(r).to_string()).unwrap_or_default();
    let mut used = vec![false; set.samples.len()];
    let mut out: Vec<Option<usize>> = cells
        .iter()
        .map(|c| {
            let n = base(c);
            let i = set.samples.iter().enumerate().position(|(i, s)| !used[i] && s.named(&n));
            if let Some(i) = i {
                used[i] = true;
            }
            i
        })
        .collect();
    let mut free = (0..set.samples.len()).filter(|i| !used[*i]).collect::<Vec<_>>().into_iter();
    for o in out.iter_mut().filter(|o| o.is_none()) {
        *o = free.next();
    }
    out
}

/// A cell's sample file: its RelativeFilename next to the Pak.
pub fn pak_cell_file(dir: &Path, c: &PakCell) -> Option<PathBuf> {
    let rel = c.get("RelativeFilename").filter(|r| !r.trim().is_empty())?;
    let parts: Vec<&str> = rel.split(['/', '\\']).filter(|s| !s.is_empty() && *s != "." && *s != "..").collect();
    Some(parts.iter().fold(dir.to_path_buf(), |p, s| p.join(s)))
}

/// Write a stored sample as a 32-bit float WAV (stereo).
pub fn write_wav_f32(path: &Path, rate: u32, stereo: &[f32]) -> std::io::Result<()> {
    let data = stereo.len() * 4;
    let mut d: Vec<u8> = Vec::with_capacity(44 + data);
    d.extend(b"RIFF");
    d.extend(((36 + data) as u32).to_le_bytes());
    d.extend(b"WAVEfmt ");
    d.extend(16u32.to_le_bytes());
    d.extend(3u16.to_le_bytes()); // IEEE float
    d.extend(2u16.to_le_bytes());
    d.extend(rate.to_le_bytes());
    d.extend((rate * 8).to_le_bytes());
    d.extend(8u16.to_le_bytes());
    d.extend(32u16.to_le_bytes());
    d.extend(b"data");
    d.extend((data as u32).to_le_bytes());
    for v in stereo {
        d.extend(v.to_le_bytes());
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, d)
}

/// The sample files of a Pak's sets, in slot and cell order, each once (for the Collection): a
/// cell's file next to the Pak, else its sample stored in the Pak, written as a WAV into
/// `extract` (a folder for this set). Also how many cells had neither.
pub fn pak_files_into(path: &Path, extract: &Path) -> Result<(String, Vec<PathBuf>, usize), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let sets = read_pak(&b)?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut files: Vec<PathBuf> = Vec::new();
    let mut none = 0;
    for s in &sets {
        let stored = pak_cell_samples(s);
        for (c, smp) in s.slots.iter().flat_map(|sl| sl.cells.iter()).zip(stored) {
            let on_disk = pak_cell_file(dir, c).filter(|f| f.is_file());
            let f = match (on_disk, smp) {
                (Some(f), _) => Some(f),
                (None, Some(i)) => {
                    // the last part of RelativeFilename as written, without its extension (never a
                    // path: the file goes into `extract` only)
                    let raw = c.get("RelativeFilename").unwrap_or("");
                    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
                    let stem = last.rsplit_once('.').map(|(a, _)| a).filter(|a| !a.is_empty()).unwrap_or(last);
                    let name = safe_file_name(stem, &format!("sample {}", i + 1));
                    let out = extract.join(format!("{name}.wav"));
                    let smp = &s.samples[i];
                    write_wav_f32(&out, smp.rate, &smp.stereo()).map_err(|e| e.to_string())?;
                    Some(out)
                }
                (None, None) => {
                    none += 1;
                    pak_cell_file(dir, c)
                }
            };
            if let Some(f) = f.filter(|f| !files.contains(f)) {
                files.push(f);
            }
        }
    }
    let name = sets.first().map(|s| s.title()).unwrap_or_else(|| "Traktor Pak".into());
    Ok((name, files, none))
}

/// `pak_files_into` with the stored samples written to Harvesta's data folder (Remix Sets/<set>).
pub fn pak_files(path: &Path) -> Result<(String, Vec<PathBuf>), String> {
    pak_files_into(path, &pak_extract_dir(path)).map(|(n, f, _)| (n, f))
}

/// Where a Pak's stored samples are written (HV-050: never in the user's music folders): the data
/// folder's "Remix Sets", in a folder named after the Pak.
pub fn pak_extract_dir(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    crate::library::data_dir().join("Remix Sets").join(safe_file_name(&stem, "pak"))
}

/// A name Windows takes as one file name: `: * ? " < > | / \` and control characters become `_`,
/// trailing dots and spaces go, and an empty or dots-only name becomes `fallback`.
pub fn safe_file_name(s: &str, fallback: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '/' | '\\') { '_' } else { c }).collect();
    let t = t.trim_end_matches(['.', ' ']).trim_start().to_string();
    if t.is_empty() || t.chars().all(|c| c == '.') { fallback.to_string() } else { t }
}

/// A Pak's first Remix Set as a Remix Deck's samples: each cell in its slot and place, with its
/// name, sync and tempo from the Pak; the sample from a file next to the Pak, else the one stored
/// in it (the files that cannot be read are named in the second list).
pub fn load_pak(path: &Path) -> Result<(RemixSet, Vec<String>), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let sets = read_pak(&b)?;
    let set = sets.into_iter().next().ok_or("no Remix Set in the Traktor Pak")?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let stored = pak_cell_samples(&set);
    let mut rs = RemixSet { name: set.title(), ..Default::default() };
    let mut bad = Vec::new();
    let mut k_all = 0;
    for (s, slot) in set.slots.iter().enumerate() {
        for (k, c) in slot.cells.iter().enumerate() {
            let smp = stored.get(k_all).copied().flatten();
            k_all += 1;
            if s >= NSLOTS || k >= NCELLS {
                continue;
            }
            let file = pak_cell_file(dir, c);
            let got = match (&file, smp) {
                (Some(f), _) if f.is_file() => load_cell(f).map_err(|e| format!("{}: {e}", f.display())),
                (_, Some(i)) => {
                    let p = &set.samples[i];
                    Ok(Cell::new(c.get("Name").unwrap_or("Sample").to_string(), None, p.rate as f32, p.stereo(), None))
                }
                (Some(f), None) => Err(format!("{}: not next to the Pak and not stored in it", f.display())),
                (None, None) => continue,
            };
            match got {
                Ok(mut cell) => {
                    if let Some(n) = c.get("Name").filter(|n| !n.trim().is_empty()) {
                        cell.name = n.to_string();
                    }
                    if let Some(bpm) = c.get("BPM").and_then(|v| v.trim().parse::<f64>().ok()).filter(|b| (40.0..=250.0).contains(b)) {
                        let secs = cell.frames as f64 / cell.sr.max(1.0) as f64;
                        cell.beats = snap_beats(secs * bpm / 60.0).max(0.25);
                    }
                    if let Some(v) = c.get("Synced") {
                        cell.sync = matches!(v.trim(), "1" | "true" | "True");
                    }
                    rs.cells[s][k] = Some(Arc::new(cell));
                }
                Err(e) => bad.push(e),
            }
        }
    }
    for o in &set.orphans {
        bad.push(format!("{o}: a sample with no cell (kept in the Pak, not loaded)"));
    }
    if set.locked > 0 {
        bad.push(format!("{} items are locked (encrypted) in the Pak and were not read", set.locked));
    }
    Ok((rs, bad))
}

// ---- zlib inflate (RFC 1950 / 1951) for the Pak's property blobs ------------------------------

/// Inflate a zlib stream (the Adler-32 at its end is not checked). None for a bad stream.
pub fn inflate_zlib(d: &[u8]) -> Option<Vec<u8>> {
    if d.len() < 2 || d[0] & 0x0F != 8 || (((d[0] as u16) << 8) | d[1] as u16) % 31 != 0 || d[1] & 0x20 != 0 {
        return None;
    }
    inflate(&d[2..])
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    n: u32,
}

impl Bits<'_> {
    fn need(&mut self, k: u32) -> Option<u32> {
        while self.n < k {
            self.buf |= (*self.d.get(self.pos)? as u32) << self.n;
            self.pos += 1;
            self.n += 8;
        }
        let v = self.buf & ((1u32 << k) - 1);
        self.buf = if k >= 32 { 0 } else { self.buf >> k };
        self.n -= k;
        Some(v)
    }
    fn decode(&mut self, h: &Huff) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= self.need(1)? as i32;
            let count = h.count[len] as i32;
            if code - count < first {
                return h.sym.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

struct Huff {
    count: [u16; 16],
    sym: Vec<u16>,
}

impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let mut offs = [0u16; 16];
        for l in 1..16 {
            offs[l] = offs[l - 1] + count[l - 1];
        }
        let mut sym = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                sym[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, sym }
    }
}

const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// Inflated output stops here (a property blob is small).
const INFLATE_MAX: usize = 64 << 20;

/// Inflate a raw deflate stream.
pub fn inflate(d: &[u8]) -> Option<Vec<u8>> {
    let mut bits = Bits { d, pos: 0, buf: 0, n: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bits.need(1)?;
        match bits.need(2)? {
            0 => {
                // stored: from the next byte boundary
                bits.buf = 0;
                bits.n = 0;
                let p = bits.pos;
                let len = u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]) as usize;
                let nlen = u16::from_le_bytes([*d.get(p + 2)?, *d.get(p + 3)?]) as usize;
                if len != !nlen & 0xFFFF {
                    return None;
                }
                out.extend_from_slice(d.get(p + 4..p + 4 + len)?);
                bits.pos = p + 4 + len;
            }
            1 => {
                let mut l = [0u8; 288];
                l[..144].fill(8);
                l[144..256].fill(9);
                l[256..280].fill(7);
                l[280..].fill(8);
                codes(&mut bits, &mut out, &Huff::new(&l), &Huff::new(&[5u8; 30]))?;
            }
            2 => {
                let hlit = bits.need(5)? as usize + 257;
                let hdist = bits.need(5)? as usize + 1;
                let hclen = bits.need(4)? as usize + 4;
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for &o in ORDER.iter().take(hclen) {
                    cl[o] = bits.need(3)? as u8;
                }
                let ch = Huff::new(&cl);
                let mut lens: Vec<u8> = Vec::with_capacity(hlit + hdist);
                while lens.len() < hlit + hdist {
                    let s = bits.decode(&ch)?;
                    match s {
                        0..=15 => lens.push(s as u8),
                        16 => {
                            let prev = *lens.last()?;
                            let r = 3 + bits.need(2)? as usize;
                            lens.extend(std::iter::repeat_n(prev, r));
                        }
                        17 => {
                            let r = 3 + bits.need(3)? as usize;
                            lens.extend(std::iter::repeat_n(0, r));
                        }
                        _ => {
                            let r = 11 + bits.need(7)? as usize;
                            lens.extend(std::iter::repeat_n(0, r));
                        }
                    }
                }
                if lens.len() > hlit + hdist {
                    return None;
                }
                codes(&mut bits, &mut out, &Huff::new(&lens[..hlit]), &Huff::new(&lens[hlit..]))?;
            }
            _ => return None,
        }
        if out.len() > INFLATE_MAX {
            return None;
        }
        if last == 1 {
            return Some(out);
        }
    }
}

fn codes(bits: &mut Bits, out: &mut Vec<u8>, lit: &Huff, dist: &Huff) -> Option<()> {
    loop {
        let s = bits.decode(lit)? as usize;
        if s < 256 {
            out.push(s as u8);
        } else if s == 256 {
            return Some(());
        } else {
            let i = s - 257;
            let len = *LBASE.get(i)? as usize + bits.need(*LEXT.get(i)? as u32)? as usize;
            let di = bits.decode(dist)? as usize;
            let back = *DBASE.get(di)? as usize + bits.need(*DEXT.get(di)? as u32)? as usize;
            if back > out.len() || out.len() > INFLATE_MAX {
                return None;
            }
            let start = out.len() - back;
            for k in 0..len {
                out.push(out[start + k]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 44100.0;

    /// A loop of `beats` beats at `bpm`: a click at each beat, its level rising with the beat
    /// number (so the phase can be read from the output).
    fn click_cell(beats: f64, bpm: f64) -> Cell {
        let frames = (beats * 60.0 / bpm * SR as f64).round() as usize;
        let bf = 60.0 / bpm * SR as f64;
        let mut d = vec![0.0f32; frames * 2];
        for k in 0..beats as usize {
            let i = (k as f64 * bf) as usize;
            for j in 0..20 {
                d[2 * (i + j)] = 0.1 * (k + 1) as f32;
                d[2 * (i + j) + 1] = 0.1 * (k + 1) as f32;
            }
        }
        Cell::new("click".into(), None, SR, d, Some(bpm))
    }

    fn run(rt: &mut RemixRt, set: &RemixSet, ctl: &RemixCtl, st: &mut [SlotState; 4], beat: &mut f64, bpm: f64, n: usize) -> Vec<[f32; 2]> {
        let inc = bpm / 60.0 / SR as f64;
        let mut out = Vec::new();
        let mut buf = Vec::new();
        let mut left = n;
        while left > 0 {
            let f = left.min(512);
            rt.render(Some(set), ctl, st, true, BlockClock { bpm, beat0: *beat, inc }, SR, &mut buf, f);
            out.extend_from_slice(&buf);
            *beat += inc * f as f64;
            left -= f;
        }
        out
    }

    #[test]
    fn beats_are_guessed_from_length_and_name() {
        assert_eq!(guess_beats(2.0), 4.0, "2 s at 120");
        assert_eq!(guess_beats(60.0 / 128.0 * 16.0), 16.0);
        assert_eq!(guess_beats(60.0 / 174.0 * 4.0), 2.0, "drum and bass: 87 BPM half time");
        assert!(guess_beats(0.2) < 1.0, "a hit");
        assert_eq!(snap_beats(7.9), 8.0);
        assert_eq!(snap_beats(3.0), 3.0);
        assert_eq!(bpm_in_name("Drum Loop 124bpm"), Some(124.0));
        assert_eq!(bpm_in_name("Bass_128_BPM_Am"), Some(128.0));
        assert_eq!(bpm_in_name("kick"), None);
        let c = Cell::new("x".into(), None, SR, vec![0.0; 2 * 44100], Some(120.0));
        assert_eq!((c.beats, c.mode), (2.0, PlayMode::Loop));
        assert!((c.bpm() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn triggers_wait_for_the_quantise_boundary() {
        assert_eq!(fire_beat(4.5, 4.0), 8.0);
        assert_eq!(fire_beat(8.01, 4.0), 8.0, "a little late: on the boundary just gone");
        assert_eq!(fire_beat(8.5, 1.0), 9.0);
        assert_eq!(fire_beat(3.3, 0.0), 3.3, "quantise off");
        let set = RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0)]);
        let mut ctl = RemixCtl::default();
        ctl.quant_idx = 4;
        assert_eq!(ctl.quant_beats(), 4.0, "1 Bar");
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 1.3;
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 512);
        ctl.trigger(0, 0);
        let out = run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 1024);
        assert_eq!(st[0].pending, 0, "waits for the bar");
        assert!(out.iter().all(|x| x[0] == 0.0));
        // the bar comes at beat 4: 2.7 beats at 120 BPM
        let out = run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 2 * 44100);
        assert_eq!((st[0].playing, st[0].pending), (0, -1));
        assert_eq!(rt.last_start, 4.0);
        let first = out.iter().position(|x| x[0].abs() > 1e-4).unwrap();
        let at = 1.3 + 512.0 * 2.0 / SR as f64 + 1024.0 * 2.0 / SR as f64 + first as f64 * 2.0 / SR as f64;
        assert!((at - 4.0).abs() < 2.0 / SR as f64 * 2.0, "starts on beat 4, got {at}");
    }

    #[test]
    fn the_status_keeps_the_quantise_a_cell_waited_for() {
        // started on beat 7 with quantise 1 beat; quantise then set to 1 Bar while it plays
        let set = RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0)]);
        let mut ctl = RemixCtl::default();
        ctl.quant_idx = 2;
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 6.4;
        ctl.trigger(0, 0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 44100);
        assert_eq!((st[0].playing, st[0].start_beat, st[0].start_quant), (0, 7.0, 1.0));
        ctl.quant_idx = 4;
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 4096);
        assert_eq!((st[0].start_beat, st[0].start_quant), (7.0, 1.0), "the 1 Bar set later does not change it");
        // the next trigger waits with 1 Bar, and says so
        ctl.trigger(0, 0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 3 * 44100);
        assert_eq!((st[0].start_beat, st[0].start_quant), (12.0, 4.0));
        // quantise off: 0
        ctl.quant = false;
        ctl.trigger(0, 0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 512);
        assert_eq!(st[0].start_quant, 0.0);
    }

    #[test]
    fn loops_stay_in_phase_with_the_clock_through_tempo_changes() {
        // a 4-beat loop made at 120 BPM, the master at 130: each beat's click still falls on the
        // clock's beat, the second click on beat 1 of the loop
        let set = RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0)]);
        let mut ctl = RemixCtl::default();
        ctl.quant = false;
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 0.0;
        ctl.trigger(0, 0);
        let bpm = 130.0;
        let out = run(&mut rt, &set, &ctl, &mut st, &mut beat, bpm, (60.0 / bpm * 9.0 * SR as f64) as usize);
        let bf = 60.0 / bpm * SR as f64;
        for k in 0..9usize {
            let i = (k as f64 * bf).round() as usize + 3;
            let want = 0.1 * ((k % 4) + 1) as f32 * 0.64 * 1.0;
            let got = out[i][0];
            // fade-in only on the first click
            if k > 0 {
                assert!((got - want).abs() < 0.02, "beat {k}: {got} vs {want}");
            }
        }
    }

    #[test]
    fn a_waiting_cell_follows_the_clock_back() {
        let set = RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0)]);
        let mut ctl = RemixCtl::default();
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 100.5;
        ctl.trigger(0, 0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 64);
        assert_eq!(st[0].pending, 0);
        // the master cued back to beat 3.2: the cell starts on beat 4, not 101
        beat = 3.2;
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 44100);
        assert_eq!((st[0].playing, rt.last_start), (0, 4.0));
    }

    #[test]
    fn one_cell_per_slot_stop_mute_and_volume() {
        let set = RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0), click_cell(4.0, 120.0)]);
        let mut ctl = RemixCtl::default();
        ctl.quant = false;
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 0.0;
        ctl.trigger(0, 0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 4096);
        ctl.trigger(0, 1);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 4096);
        assert_eq!(st[0].playing, 1, "the second cell replaced the first");
        ctl.slot[0].mute = true;
        let out = run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 44100);
        assert!(out.iter().all(|x| x[0] == 0.0), "muted");
        ctl.slot[0].mute = false;
        ctl.stop(0);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 4096);
        assert_eq!(st[0].playing, -1);
        assert!(!rt.busy());
        // an empty cell plays nothing
        ctl.trigger(1, 5);
        run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 512);
        assert_eq!(st[1].playing, -1);
    }

    #[test]
    fn one_shots_end_and_unsynced_cells_play_at_their_own_speed() {
        let mut c = Cell::new("hit".into(), None, SR, vec![0.5; 2 * 2000], None);
        assert_eq!(c.mode, PlayMode::OneShot);
        c.sync = false;
        let set = RemixSet::from_cells("t".into(), vec![c]);
        let mut ctl = RemixCtl::default();
        ctl.quant = false;
        ctl.slot[0].filter_on = false;
        let mut rt = RemixRt::default();
        let mut st = [SlotState::default(); 4];
        let mut beat = 0.0;
        ctl.trigger(0, 0);
        let out = run(&mut rt, &set, &ctl, &mut st, &mut beat, 120.0, 4000);
        let loud = out.iter().filter(|x| x[0].abs() > 0.1).count();
        assert!((1800..=2000).contains(&loud), "{loud} frames sounded");
        assert_eq!(st[0].playing, -1, "ended");
    }

    #[test]
    fn capture_takes_the_loop() {
        let t = crate::rt::tests::clicks(10.0, 120.0);
        let c = capture(&t, 44100.0, 44100.0 * 3.0, 4.0, "cap".into()).unwrap();
        assert_eq!((c.frames, c.beats, c.mode), (88200, 4.0, PlayMode::Loop));
        assert!(capture(&t, 100.0, 50.0, 4.0, "x".into()).is_none());
        let set = RemixSet::default().with_cell(2, 3, Some(Arc::new(c)));
        assert!(set.cell(2, 3).is_some() && !set.is_empty());
        assert_eq!(set.free_cell(2), Some(0));
    }

    #[test]
    fn a_remix_deck_plays_through_the_link_and_the_mixer() {
        use crate::engine::Engine;
        let mut ui = Engine::new(SR);
        let (mut link, mut rt) = crate::rt::pair(Engine::new(SR));
        let d = &mut ui.decks[1];
        d.rmx.on = true;
        d.remix = Some(Arc::new(RemixSet::from_cells("t".into(), vec![click_cell(4.0, 120.0)])));
        d.rmx.quant = false;
        d.rmx.slot[0].filter_on = false;
        d.rmx.trigger(0, 0);
        d.playing = true;
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 4096];
        let mut loud = false;
        for _ in 0..12 {
            rt.process(&mut buf, 2);
            loud |= buf.iter().any(|x| x.abs() > 0.01);
        }
        assert!(rt.engine.decks[1].remix.is_some() && rt.engine.decks[1].rmx.on);
        assert!(loud, "the cell is heard in the main mix");
        link.pull(&mut ui);
        assert_eq!(ui.decks[1].rmx_st[0].playing, 0, "the status reached the user interface");
        // stopped deck: silent
        ui.decks[1].playing = false;
        link.push(&mut ui);
        for _ in 0..4 {
            rt.process(&mut buf, 2);
        }
        rt.process(&mut buf, 2);
        assert!(buf.iter().all(|x| x.abs() < 1e-3), "a stopped Remix Deck is silent");
    }

    #[test]
    fn a_live_input_deck_plays_the_aux_input_on_its_channel() {
        use crate::engine::Engine;
        let mut e = Engine::new(SR);
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(44100);
        e.aux_ring = Some(rx);
        e.decks[2].live = true;
        let frames = 1024;
        for _ in 0..frames {
            let _ = tx.push(0.25);
            let _ = tx.push(-0.25);
        }
        let mut out = vec![0.0f32; 2 * frames];
        e.render(&mut out, 2);
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.05, "the input is heard through deck C, peak {peak}");
        // the deck's fader closes it: the input no longer goes to the main mix directly
        e.decks[2].volume = 0.0;
        for _ in 0..frames {
            let _ = tx.push(0.25);
            let _ = tx.push(-0.25);
        }
        let mut out2 = vec![0.0f32; 2 * frames];
        e.render(&mut out2, 2);
        let peak2 = out2[2 * 256..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak2 < 0.01, "fader down: silent, peak {peak2}");
    }
}

#[cfg(test)]
mod pak_tests {
    use super::*;

    /// zlib.compress(b"<Title>Pak test</Title>", 9) from Python (fixed Huffman codes).
    const Z_FIXED: &[u8] = &[0x78,0xda,0xb3,0x09,0xc9,0x2c,0xc9,0x49,0xb5,0x0b,0x48,0xcc,0x56,0x28,0x49,0x2d,0x2e,0xb1,0xd1,0x87,0xf0,0x01,0x61,0x68,0x08,0x24];
    /// zlib.compress of 40 property lines, level 9 (dynamic Huffman codes), from Python.
    const Z_DYN: &[u8] = &[0x78,0xda,0x9d,0xd6,0x4d,0x4a,0x03,0x41,0x18,0x84,0xe1,0xbd,0xa7,0xf0,0x04,0xc6,0xaa,0x9a,0x5f,0x18,0xb2,0x70,0xe1,0x4a,0x45,0xf4,0x04,0xb3,0x98,0x45,0x60,0x62,0x02,0x91,0x78,0x7d,0x4d,0x76,0x8d,0x68,0x17,0xb5,0x69,0xfa,0x83,0xe6,0xdd,0x3d,0x7c,0x3d,0xbd,0x2d,0xeb,0xfc,0xb9,0x3b,0x2f,0x8f,0xbb,0x75,0xf9,0x98,0xf7,0xcb,0xf6,0x7d,0xde,0x1f,0xd7,0xe5,0xb4,0x59,0x0f,0x87,0xe3,0xed,0xfd,0xdd,0xd7,0x7c,0x9e,0x36,0xbf,0x1e,0x4d,0x2f,0x97,0xf3,0xe9,0xfa,0x64,0xda,0x5c,0x87,0xe9,0xe1,0xf5,0x79,0x0b,0xfe,0x8c,0x97,0xcb,0xcd,0xf4,0x7f,0x18,0xf5,0x30,0xca,0x30,0xbc,0x30,0xeb,0x61,0x96,0x61,0x7a,0x61,0xd5,0xc3,0x2a,0xc3,0xf2,0xc2,0x4d,0x3d,0xdc,0x94,0xe1,0xc6,0x0b,0xb7,0xf5,0x70,0x5b,0x86,0x5b,0x2f,0xdc,0xd5,0xc3,0x5d,0x19,0xee,0xbc,0x70,0x5f,0x0f,0xf7,0x65,0xb8,0xf7,0xc2,0x43,0x3d,0x3c,0x94,0xe1,0xc1,0x0b,0x8f,0xf5,0xf0,0x58,0x86,0x47,0x13,0x88,0x41,0x0f,0xa1,0x3d,0x07,0x5f,0xa6,0x0f,0x06,0x3f,0x64,0xfe,0x60,0x00,0x44,0x26,0x10,0x06,0x41,0x64,0x06,0x61,0x20,0x44,0xa6,0x10,0x06,0x43,0x64,0x0e,0x61,0x40,0x44,0x26,0x11,0x06,0x45,0x64,0x16,0x61,0x60,0x44,0xa6,0x91,0x86,0x46,0x66,0x1a,0x69,0x68,0x64,0xb8,0x0b,0x9d,0x65,0x98,0x69,0xa4,0xa1,0x91,0x99,0x46,0x1a,0x1a,0x99,0x69,0xa4,0xa1,0x91,0x99,0x46,0x1a,0x1a,0x99,0x69,0xa4,0xa1,0x91,0x99,0x46,0x1a,0x1a,0x99,0x69,0xa4,0xa1,0x91,0x99,0x46,0x19,0x1a,0x95,0x69,0x94,0xa1,0x51,0x99,0x46,0x19,0x1a,0x15,0xfe,0x4d,0x9d,0xcf,0x69,0xa6,0x51,0x86,0x46,0x65,0x1a,0x65,0x68,0x54,0xa6,0x51,0x86,0x46,0x65,0x1a,0x65,0x68,0x54,0xa6,0x51,0x86,0x46,0x65,0x1a,0x65,0x68,0xd4,0x1f,0x1a,0xbf,0x01,0x4d,0xab,0xbc,0x31];

    fn dyn_text() -> Vec<u8> {
        (0..40).flat_map(|i| format!("<RelativeFilename>Samples/loop {i}.wav</RelativeFilename><Name>Loop {i}</Name><BPM>12{}</BPM>\n", i % 10).into_bytes()).collect()
    }

    #[test]
    fn inflate_reads_zlib_streams_of_every_block_type() {
        assert_eq!(inflate_zlib(Z_FIXED).unwrap(), b"<Title>Pak test</Title>");
        assert_eq!(inflate_zlib(Z_DYN).unwrap(), dyn_text());
        let st = zlib_stored(b"stored block");
        assert_eq!(inflate_zlib(&st).unwrap(), b"stored block");
        assert_eq!(inflate_zlib(b"\x00\x01garbage"), None);
        assert_eq!(inflate_zlib(&Z_DYN[..40]), None, "a cut stream is refused");
    }

    #[test]
    fn property_trees_in_xml_json_and_info() {
        let x = pak_props("<?xml version=\"1.0\"?><Set><Title>A &amp; B</Title><BPM>124</BPM></Set>");
        assert_eq!(x, vec![("Title".to_string(), "A & B".to_string()), ("BPM".to_string(), "124".to_string())]);
        let j = pak_props("{\"FxEnable\": true, \"Keylock\": \"0\", \"inner\": {\"PunchEnable\": 1}}");
        assert_eq!(prop(&j, "FxEnable"), Some("true"));
        assert_eq!(prop(&j, "Keylock"), Some("0"));
        assert_eq!(prop(&j, "PunchEnable"), Some("1"));
        let i = pak_props("Cell\n{\n  RelativeFilename \"Samples/a b.wav\"\n  Gain 0.5\n}\n");
        assert_eq!(prop(&i, "RelativeFilename"), Some("Samples/a b.wav"));
        assert_eq!(prop(&i, "Gain"), Some("0.5"));
    }

    fn adler(d: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in d {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn zlib_stored(d: &[u8]) -> Vec<u8> {
        let mut v = vec![0x78, 0x01, 0x01];
        v.extend((d.len() as u16).to_le_bytes());
        v.extend((!(d.len() as u16)).to_le_bytes());
        v.extend(d);
        v.extend(adler(d).to_be_bytes());
        v
    }
    /// A repository frame (the traced layout).
    fn frame(id: u32, body: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(((24 + body.len()) as u64).to_le_bytes());
        for x in [PAK_MAGIC, id, 1, 1] {
            v.extend(x.to_le_bytes());
        }
        v.extend(body);
        v
    }
    /// A Traktor item: header, one property blob (plain or zlib), then its child frames.
    fn item(id: u32, text: &str, zlib: bool, kids: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(0u64.to_le_bytes());
        for _ in 0..3 {
            b.extend(0u32.to_le_bytes());
        }
        for x in [1u32, 1, zlib as u32, text.len() as u32] {
            b.extend(x.to_le_bytes());
        }
        let data = if zlib { zlib_stored(text.as_bytes()) } else { text.as_bytes().to_vec() };
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        for k in kids {
            b.extend(k);
        }
        frame(id, &b)
    }
    /// A synthetic Pak: a root, a set with two slots (cells nested in them, one blob zlib, the
    /// trees in XML, JSON and INFO), an audio item the reader skips, and an orphan.
    fn synthetic_pak() -> Vec<u8> {
        let cell = |f: &str, name: &str, extra: &str| format!("<Cell><RelativeFilename>{f}</RelativeFilename><Name>{name}</Name>{extra}</Cell>");
        let slot1 = item(0x101, "{\"FxEnable\": 1, \"Keylock\": 0, \"PunchEnable\": 0}", false, &[
            item(0x102, &cell("Samples/kick.wav", "Kick", "<BPM>120</BPM><Synced>1</Synced>"), true, &[]),
            item(0x102, &cell("Samples/hat.wav", "Hat", "<Synced>0</Synced>"), false, &[]),
        ]);
        let slot2 = item(0x101, "Slot\n{\n FxEnable 0\n Keylock 1\n}\n", false, &[item(0x102, &cell("Samples/missing.wav", "Gone", ""), false, &[])]);
        let audio = frame(0x200, b"not a property blob, an audio sample item");
        let set = item(0x100, "<Set><Title>Pak test</Title><BPM>120</BPM><Artist>Me</Artist></Set>", false, &[slot1, slot2, audio]);
        let orphan = item(0x103, "<FileName>Samples/spare.wav</FileName>", false, &[]);
        let mut root_body = vec![0u8; 40];
        root_body.extend(set);
        root_body.extend(orphan);
        frame(0x76, &root_body)
    }

    fn write_wav(p: &Path, frames: usize) {
        let mut d: Vec<u8> = Vec::new();
        let data = frames * 4;
        d.extend(b"RIFF");
        d.extend(((36 + data) as u32).to_le_bytes());
        d.extend(b"WAVEfmt ");
        d.extend(16u32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(2u16.to_le_bytes());
        d.extend(44100u32.to_le_bytes());
        d.extend((44100u32 * 4).to_le_bytes());
        d.extend(4u16.to_le_bytes());
        d.extend(16u16.to_le_bytes());
        d.extend(b"data");
        d.extend((data as u32).to_le_bytes());
        for i in 0..frames {
            let v = (((i as f32) * 0.05).sin() * 8000.0) as i16;
            d.extend(v.to_le_bytes());
            d.extend(v.to_le_bytes());
        }
        std::fs::write(p, d).unwrap();
    }

    #[test]
    fn a_pak_is_known_by_its_magic_and_read_into_sets_slots_cells_and_orphans() {
        let b = synthetic_pak();
        assert!(is_pak(&b));
        assert!(!is_pak(b"<?xml version=\"1.0\"?><NML/>"));
        assert!(!is_pak(&b[..20]));
        let sets = read_pak(&b).unwrap();
        assert_eq!(sets.len(), 1);
        let s = &sets[0];
        assert_eq!((s.title(), s.get("Artist")), ("Pak test".to_string(), Some("Me")));
        assert_eq!(s.slots.len(), 2);
        assert_eq!(s.slots[0].get("FxEnable"), Some("1"));
        assert_eq!(s.slots[1].get("Keylock"), Some("1"));
        let names: Vec<Vec<&str>> = s.slots.iter().map(|sl| sl.cells.iter().map(|c| c.get("Name").unwrap()).collect()).collect();
        assert_eq!(names, vec![vec!["Kick", "Hat"], vec!["Gone"]]);
        assert_eq!(s.slots[0].cells[0].get("BPM"), Some("120"), "the zlib blob");
        assert_eq!(s.orphans, vec!["Samples/spare.wav"]);
        assert!(read_pak(b"plain text").is_err());
        // cells outside any slot go to the slots in order, 16 to a slot
        let loose: Vec<Vec<u8>> = (0..18).map(|i| item(9, &format!("<C><RelativeFilename>s{i}.wav</RelativeFilename></C>"), false, &[])).collect();
        let set = item(8, "<S><Title>Loose</Title></S>", false, &loose);
        let r = read_pak(&frame(0x76, &set)).unwrap();
        assert_eq!(r[0].slots.iter().map(|s| s.cells.len()).collect::<Vec<_>>(), vec![16, 2]);
    }

    #[test]
    fn a_pak_imports_as_a_remix_set_with_its_samples_in_their_cells() {
        let dir = std::env::temp_dir().join(format!("hv-pak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Samples")).unwrap();
        write_wav(&dir.join("Samples/kick.wav"), 88200);
        write_wav(&dir.join("Samples/hat.wav"), 4410);
        // any name: it is known by its magic
        let pak = dir.join("my set.bin");
        std::fs::write(&pak, synthetic_pak()).unwrap();
        let (name, files) = pak_files(&pak).unwrap();
        assert_eq!(name, "Pak test");
        assert_eq!(files, vec![dir.join("Samples").join("kick.wav"), dir.join("Samples").join("hat.wav"), dir.join("Samples").join("missing.wav")]);
        let (rs, bad) = load_pak(&pak).unwrap();
        assert_eq!(rs.name, "Pak test");
        let kick = rs.cell(0, 0).unwrap();
        assert_eq!((kick.name.as_str(), kick.sync, kick.beats), ("Kick", true, 4.0), "2 s at the Pak's 120 BPM");
        let hat = rs.cell(0, 1).unwrap();
        assert_eq!((hat.name.as_str(), hat.sync), ("Hat", false));
        assert!(rs.cell(1, 0).is_none());
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(bad[0].contains("missing.wav") && bad[1].contains("spare.wav"));
        // known by content: load_any_set takes the Pak, file_is_pak a header that fits
        assert!(file_is_pak(&pak));
        assert!(!file_is_pak(&dir.join("Samples/kick.wav")));
        assert_eq!(load_any_set(&pak).unwrap().0.name, "Pak test");
        // a cell path never leaves the Pak's folder
        let c = PakCell { props: vec![("RelativeFilename".into(), "../../etc/x.wav".into())] };
        assert_eq!(pak_cell_file(&dir, &c), Some(dir.join("etc").join("x.wav")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A derived item (trace section 3): outer header (u64 length, magic, id, version 1), an inner
    /// base frame (u64 length, magic, id 1, version 1, 1, then its base body), the derived body.
    fn derived(id: u32, base: &[u8], body: &[u8]) -> Vec<u8> {
        let inner = frame(1, base);
        let mut v = Vec::new();
        v.extend(((20 + inner.len() + body.len()) as u64).to_le_bytes());
        for x in [PAK_MAGIC, id, 1] {
            v.extend(x.to_le_bytes());
        }
        v.extend(inner);
        v.extend(body);
        v
    }
    /// An AudioSampleItem (0x70): its name in the base body, then 1, rate, 1, frames, channels and
    /// the samples planar (channel 0's, then channel 1's).
    fn audio_item(name: &str, rate: u32, planar: &[Vec<f32>]) -> Vec<u8> {
        let mut base = (name.len() as u32).to_le_bytes().to_vec();
        base.extend(name.as_bytes());
        let mut body = Vec::new();
        for x in [1u32, rate, 1, planar[0].len() as u32, planar.len() as u32] {
            body.extend(x.to_le_bytes());
        }
        for ch in planar {
            for v in ch {
                body.extend(v.to_le_bytes());
            }
        }
        derived(PAK_AUDIO, &base, &body)
    }

    /// The test Pak of the acceptance: a RepositoryRoot holding one TraktorSet with two slots and
    /// their cells, one sample stored in the Pak, and a locked EncryptionItem around another cell.
    fn repository_pak(left: &[f32], right: &[f32]) -> Vec<u8> {
        let cell = |f: &str, name: &str| format!("<Cell><RelativeFilename>{f}</RelativeFilename><Name>{name}</Name><Synced>1</Synced></Cell>");
        let slot1 = item(0x101, "<Slot><FxEnable>0</FxEnable></Slot>", false, &[item(0x102, &cell("Samples/kick.wav", "Kick"), false, &[]), item(0x102, &cell("Samples/snare.wav", "Snare"), true, &[])]);
        let slot2 = item(0x101, "<Slot><Keylock>1</Keylock></Slot>", false, &[item(0x102, &cell("Samples/kick.wav", "Kick again"), false, &[])]);
        let secret = derived(PAK_CRYPT, &item(0x102, &cell("Samples/secret.wav", "Secret"), false, &[]), &[1, 0, 0, 0, 1]);
        let set = item(0x100, "<Set><Title>Drums</Title></Set>", true, &[slot1, slot2, audio_item("snare.wav", 48000, &[left.to_vec(), right.to_vec()]), secret]);
        let mut root = vec![0u8; 32];
        root.extend(set);
        frame(0x76, &root)
    }

    #[test]
    fn a_repository_pak_round_trips_with_its_stored_sample_decoded() {
        let dir = std::env::temp_dir().join(format!("hv-pak-repo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Samples")).unwrap();
        write_wav(&dir.join("Samples/kick.wav"), 22050);
        let left: Vec<f32> = (0..300).map(|i| (i as f32 * 0.07).sin() * 0.5).collect();
        let right: Vec<f32> = (0..300).map(|i| -(i as f32 * 0.03).cos() * 0.25).collect();
        let pak = dir.join("drums.tpak");
        std::fs::write(&pak, repository_pak(&left, &right)).unwrap();
        // read: the set, its slots and cells, the stored sample (planar -> interleaved), the lock
        let sets = read_pak(&std::fs::read(&pak).unwrap()).unwrap();
        let s = &sets[0];
        assert_eq!(s.title(), "Drums");
        assert_eq!(s.slots.iter().map(|x| x.cells.len()).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(s.slots[1].get("Keylock"), Some("1"));
        assert_eq!(s.samples.len(), 1);
        let smp = &s.samples[0];
        assert_eq!((smp.rate, smp.channels, smp.frames()), (48000, 2, 300));
        assert_eq!((smp.data[0], smp.data[1], smp.data[2 * 299 + 1]), (left[0], right[0], right[299]));
        assert_eq!(s.locked, 1, "the cell under the locked EncryptionItem is not read");
        assert_eq!(pak_cell_samples(s), vec![None, Some(0), None], "matched by its file name");
        // import: the file next to the Pak, the stored one written out as a WAV, each once
        let extract = dir.join("extract");
        let (name, files, none) = pak_files_into(&pak, &extract).unwrap();
        assert_eq!((name.as_str(), none), ("Drums", 0));
        assert_eq!(files, vec![dir.join("Samples").join("kick.wav"), extract.join("snare.wav")]);
        let back = load_cell(&files[1]).unwrap();
        assert_eq!((back.sr, back.frames), (48000.0, 300));
        assert!(back.data.iter().zip(smp.data.iter()).all(|(a, b)| (a - b).abs() < 1e-6), "the written WAV holds the decoded samples");
        // Load Pak: every cell in its place, the stored sample decoded into its cell
        let (rs, bad) = load_pak(&pak).unwrap();
        assert_eq!(rs.name, "Drums");
        assert_eq!(rs.cell(0, 0).unwrap().name, "Kick");
        let snare = rs.cell(0, 1).unwrap();
        assert_eq!((snare.name.as_str(), snare.sr, snare.frames, snare.path.is_none()), ("Snare", 48000.0, 300, true));
        assert_eq!(snare.data, smp.data);
        assert_eq!(rs.cell(1, 0).unwrap().name, "Kick again");
        assert!(bad.iter().any(|b| b.contains("locked")), "{bad:?}");
        // the "already exists" path: a second import of a set of the same name is renamed
        let mut t = crate::collection::Playlists::default();
        let id = t.add(None, "Drums", crate::collection::NodeKind::Playlist(Vec::new()));
        t.remix_sets.push((id, pak.clone()));
        assert_eq!(t.remix_set_name("Drums"), ("Drums 2".to_string(), true));
        assert_eq!(t.remix_set_name("Other"), ("Other".to_string(), false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-050 (never create files in the user's music folders): a Pak's stored samples are written
    /// only inside data_dir()/"Remix Sets"/<stem>, whatever its cells' RelativeFilename say, with
    /// names Windows takes.
    #[test]
    fn pak_samples_are_extracted_only_into_the_data_folder() {
        let pid = std::process::id();
        let music = std::env::temp_dir().join(format!("hv-pak-music-{pid}"));
        let _ = std::fs::remove_dir_all(&music);
        let deep = music.join("Crate").join("Packs");
        std::fs::create_dir_all(&deep).unwrap();
        let evil = format!("evil-{pid}");
        let x = format!("x-{pid}");
        let cell = |f: &str| format!("<Cell><RelativeFilename>{f}</RelativeFilename><Name>{f}</Name></Cell>");
        let one = |v: f32| vec![vec![v; 64], vec![-v; 64]];
        let slot = item(0x101, "<Slot><FxEnable>0</FxEnable></Slot>", false, &[
            item(0x102, &cell(&format!("..\\..\\{evil}.wav")), false, &[]),
            item(0x102, &cell(&format!("../{x}.wav")), false, &[]),
            item(0x102, &cell("a:b?.wav"), false, &[]),
        ]);
        let set = item(0x100, "<Set><Title>Safe</Title></Set>", false, &[slot, audio_item("s1", 44100, &one(0.1)), audio_item("s2", 44100, &one(0.2)), audio_item("s3", 44100, &one(0.3))]);
        let pak = deep.join("drums set.tpak");
        std::fs::write(&pak, frame(0x76, &set)).unwrap();
        let before: Vec<PathBuf> = walk(&music);
        let (name, files) = pak_files(&pak).unwrap();
        assert_eq!(name, "Safe");
        let extract = pak_extract_dir(&pak);
        assert_eq!(extract, crate::library::data_dir().join("Remix Sets").join("drums set"));
        assert_eq!(files.len(), 3, "{files:?}");
        for f in &files {
            assert!(f.starts_with(&extract) && f.is_file(), "{} is outside {}", f.display(), extract.display());
        }
        let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec![format!("{evil}.wav"), format!("{x}.wav"), "a_b_.wav".to_string()]);
        // nothing new next to the Pak or anywhere in the music folder, nor above it
        assert_eq!(walk(&music), before);
        for up in [music.clone(), std::env::temp_dir()] {
            assert!(!up.join(format!("{evil}.wav")).exists() && !up.join(format!("{x}.wav")).exists());
        }
        // stems Windows would refuse are cleaned
        assert_eq!(safe_file_name("a:b*c?d\"e<f>g|h", "pak"), "a_b_c_d_e_f_g_h");
        assert_eq!(safe_file_name("..", "pak"), "pak");
        assert_eq!(safe_file_name("name. ", "pak"), "name");
        assert_eq!(pak_extract_dir(Path::new(r"D:\Music\what?.tpak")).file_name().unwrap(), "what_");
        let _ = std::fs::remove_dir_all(&extract);
        let _ = std::fs::remove_dir_all(&music);
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.extend(walk(&p));
                }
                out.push(p);
            }
        }
        out.sort();
        out
    }
}
