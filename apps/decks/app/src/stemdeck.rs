//! HV-081: a deck playing its four stems (drums, bass, other, vocals), as Traktor 4's stem deck.
//!
//! Each stem has the controls Traktor 4 keeps per stem (`app.traktor.decks.N.stems.N`): volume,
//! mute, filter on and value, FX send on and amount. The deck reads the four stems at its own
//! play position (one playhead, the deck's loops, tempo and key lock), each through a key lock
//! stretcher of its own, then each stem's volume and filter apply, and the FX send splits it
//! between the deck's FX path (through the Insert FX units) and the dry path, which joins after
//! them. With every stem at full volume, unfiltered and fully sent, a stem deck sounds as the
//! song itself (the stems add up to it, stems.rs).
//!
//! The stems arrive off the audio thread: the user interface's deck holds them (`Deck::stems`),
//! and rt::Link makes the `StemPack` (stretchers and buffers) for the audio deck. Nothing here
//! allocates on the audio thread.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicI16, AtomicU8};

use combine_api::DeckId;
use combine_api::stems::{DrumSepMix, LookaheadStemStatus, StemMode};
use combine_engine::stems::{
    DeBleedPreset, LookaheadStemConfig, LookaheadStemRtQueue, LookaheadStemWorkerQueue,
    StemDebleeder, collapse_drum_sep_to_four_lanes, lookahead_stem_channel, mix_drum_sep_buffer,
};
use eframe::egui;

use crate::engine::MAX_BLOCK;
use crate::stretch::{Keylock, Source};
use crate::track::Track;

/// One stem, kept as 16-bit stereo (half the memory of the song's 32-bit samples: four stems of
/// a 6-minute song are 255 MB) at the song's rate and length.
///
/// HV-084 phase D: the samples are atomics (the same size, and a relaxed load is a plain load),
/// so live stems can be made better in place (`write`) while the deck plays them: the audio
/// thread never waits and never sees a torn sample, only the old or the new one.
pub struct StemAudio {
    pub sr: u32,
    pub frames: usize,
    data: Vec<AtomicI16>,
    /// The peak level per ENV_HOP frames, 0..255, for the Multi-Track Waveform.
    env: Vec<AtomicU8>,
    /// 4-Stem-Deck memory (14 Nov 2026): "other" of stems made here is the song less the other
    /// three, so it is worked out as it is read instead of being kept (a quarter of the stems'
    /// memory, about 10 MB a minute of song); `data` is then empty.
    rest: Option<Rest>,
    /// rc.40: the stem's name and colour on the deck (a Stems file's own, or STEM_NAMES /
    /// STEM_COLORS for stems made here).
    pub name: String,
    pub color: egui::Color32,
}

/// What a worked-out "other" is made of: the song and the three stems kept.
struct Rest {
    song: Arc<Track>,
    parts: [Arc<StemAudio>; 3],
}

/// Frames per point of a stem's waveform (the deck's waveform draws from it).
pub const ENV_HOP: usize = 128;

#[inline]
pub(crate) fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// A waveform point from the peak sample of its frames (0..1).
fn env_point(m: f32) -> u8 {
    let m = m.clamp(0.0, 1.0);
    // square-root scale: quiet parts stay visible, as on Traktor's stem rows (estimated)
    (m.sqrt() * 255.0).round().min(255.0) as u8
}

impl StemAudio {
    /// From interleaved stereo samples (-1..1).
    pub fn new(sr: u32, x: &[f32]) -> StemAudio {
        let data: Vec<AtomicI16> = x.iter().map(|&v| AtomicI16::new(to_i16(v))).collect();
        let frames = data.len() / 2;
        let s = StemAudio { sr, frames, data, env: (0..frames.div_ceil(ENV_HOP)).map(|_| AtomicU8::new(0)).collect(), rest: None, name: String::new(), color: egui::Color32::GRAY };
        s.refresh_env(0, frames);
        s
    }

    /// From 16-bit interleaved stereo samples already made (the streaming stems loader): no copy.
    pub fn from_i16(sr: u32, x: Vec<i16>) -> StemAudio {
        let frames = x.len() / 2;
        let data: Vec<AtomicI16> = {
            let mut v = std::mem::ManuallyDrop::new(x);
            // SAFETY: AtomicI16 has the size, alignment and representation of i16; the pointer,
            // length and capacity are those of the vector, which is not dropped
            unsafe { Vec::from_raw_parts(v.as_mut_ptr() as *mut AtomicI16, v.len(), v.capacity()) }
        };
        let s = StemAudio { sr, frames, data, env: (0..frames.div_ceil(ENV_HOP)).map(|_| AtomicU8::new(0)).collect(), rest: None, name: String::new(), color: egui::Color32::GRAY };
        s.refresh_env(0, frames);
        s
    }

    /// "Other" worked out from the song less `parts` (drums, bass, vocals) as it is read: no
    /// samples kept. The parts must be the song's length.
    pub fn remainder(song: Arc<Track>, parts: [Arc<StemAudio>; 3]) -> StemAudio {
        let (sr, frames) = (song.sr, song.frames);
        let s = StemAudio { sr, frames, data: Vec::new(), env: (0..frames.div_ceil(ENV_HOP)).map(|_| AtomicU8::new(0)).collect(), rest: Some(Rest { song, parts }), name: String::new(), color: egui::Color32::GRAY };
        s.refresh_env(0, frames);
        s
    }

    /// rc.53: `remainder` of three silent parts: the song itself, so its waveform comes from the
    /// song's samples directly (the general `refresh_env` reads every frame through the parts, and
    /// took 80-440 ms on the UI thread for a long song).
    pub fn remainder_of_silence(song: Arc<Track>, parts: [Arc<StemAudio>; 3]) -> StemAudio {
        let (sr, frames) = (song.sr, song.frames);
        let env: Vec<AtomicU8> = (0..frames.div_ceil(ENV_HOP))
            .map(|b| {
                let (a, e) = (2 * b * ENV_HOP, (2 * (b + 1) * ENV_HOP).min(2 * frames));
                let peak = song.data[a..e].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                AtomicU8::new(env_point(peak))
            })
            .collect();
        StemAudio { sr, frames, data: Vec::new(), env, rest: Some(Rest { song, parts }), name: String::new(), color: egui::Color32::GRAY }
    }

    /// Is this stem worked out from the others (nothing to write into it)?
    pub fn is_remainder(&self) -> bool {
        self.rest.is_some()
    }

    /// Silence, `frames` long (HV-084 live stems start so).
    pub fn silent(sr: u32, frames: usize) -> StemAudio {
        // HV-094 (overnight, the Yoga: 1.8 GB against the 1.5 GB budget): a zeroed allocation, so the
        // silence costs no memory (and no 70 ms memset on the user interface thread per stem) until
        // live stems write into it; filling it with AtomicI16::new(0) one by one touched every page
        let data: Vec<AtomicI16> = {
            let v = std::mem::ManuallyDrop::new(vec![0i16; 2 * frames]);
            let mut v = v;
            // SAFETY: AtomicI16 has the size, alignment and representation of i16; the pointer,
            // length and capacity are those of the vector, which is not dropped
            unsafe { Vec::from_raw_parts(v.as_mut_ptr() as *mut AtomicI16, v.len(), v.capacity()) }
        };
        StemAudio { sr, frames, data, env: (0..frames.div_ceil(ENV_HOP)).map(|_| AtomicU8::new(0)).collect(), rest: None, name: String::new(), color: egui::Color32::GRAY }
    }

    /// The waveform points over frames f0..f1 again from the samples (a worked-out "other" after
    /// the stems it comes from changed there, livestems.rs).
    pub fn refresh_env(&self, f0: usize, f1: usize) {
        let (b0, b1) = (f0 / ENV_HOP, f1.min(self.frames).div_ceil(ENV_HOP).min(self.env.len()));
        for b in b0..b1 {
            let peak = if self.rest.is_some() {
                (b * ENV_HOP..((b + 1) * ENV_HOP).min(self.frames)).map(|i| {
                    let (l, r) = self.frame(i);
                    l.abs().max(r.abs())
                }).fold(0.0f32, f32::max)
            } else {
                let (a, e) = (2 * b * ENV_HOP, (2 * (b + 1) * ENV_HOP).min(self.data.len()));
                self.data[a..e].iter().map(|v| v.load(Relaxed).unsigned_abs()).max().unwrap_or(0) as f32 / 32767.0
            };
            self.env[b].store(env_point(peak), Relaxed);
        }
    }

    /// HV-084 phase D: frames `at..` become `x` (interleaved stereo), cross-faded with what was
    /// there over `fade` frames at each end of the stretch that is not an end of the stem (no
    /// click for a stem heard alone). Off the audio thread; the deck may be playing the stem.
    pub fn write(&self, at: usize, x: &[f32], fade: usize) {
        let n = (x.len() / 2).min(self.frames.saturating_sub(at));
        // a worked-out "other" follows the stems it comes from by itself
        if n == 0 || self.rest.is_some() {
            return;
        }
        let fade = fade.min(n / 2);
        for i in 0..n {
            // the share of the new samples: up over the first `fade` frames, down over the last
            let mut w = 1.0f32;
            if fade > 0 {
                if at > 0 && i < fade {
                    w = (i as f32 + 0.5) / fade as f32;
                }
                if at + n < self.frames && i >= n - fade {
                    w = w.min(((n - i) as f32 - 0.5) / fade as f32);
                }
            }
            for c in 0..2 {
                let slot = &self.data[2 * (at + i) + c];
                let v = if w >= 1.0 { x[2 * i + c] } else { w * x[2 * i + c] + (1.0 - w) * slot.load(Relaxed) as f32 * (1.0 / 32767.0) };
                slot.store(to_i16(v), Relaxed);
            }
        }
        self.refresh_env(at, at + n);
    }

    /// The samples of frames `at..at + n` (interleaved stereo), for a test or a write's check.
    pub fn read(&self, at: usize, n: usize) -> Vec<f32> {
        (at..(at + n).min(self.frames)).flat_map(|i| {
            let (l, r) = self.frame(i);
            [l, r]
        }).collect()
    }

    /// rc.40: with its name and colour.
    pub fn labelled(mut self, l: &StemLabel) -> StemAudio {
        self.name = l.name.clone();
        self.color = l.color;
        self
    }

    /// The waveform's height (0..1) over frames f0..f1; None outside the stem.
    pub fn env_peak(&self, f0: f64, f1: f64) -> Option<f32> {
        if f1 < 0.0 || f0 >= self.frames as f64 || self.env.is_empty() {
            return None;
        }
        let b0 = (f0.max(0.0) as usize / ENV_HOP).min(self.env.len() - 1);
        let b1 = ((f1.max(0.0) as usize) / ENV_HOP).min(self.env.len() - 1).max(b0);
        Some(self.env[b0..=b1].iter().map(|v| v.load(Relaxed)).max().unwrap_or(0) as f32 / 255.0)
    }

    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        if i >= self.frames {
            return (0.0, 0.0);
        }
        if let Some(r) = &self.rest {
            let (mut l, mut rr) = (r.song.data[2 * i], r.song.data[2 * i + 1]);
            for p in &r.parts {
                let (a, b) = p.frame(i);
                l -= a;
                rr -= b;
            }
            return (l, rr);
        }
        (self.data[2 * i].load(Relaxed) as f32 * (1.0 / 32767.0), self.data[2 * i + 1].load(Relaxed) as f32 * (1.0 / 32767.0))
    }

    /// Bytes held (a worked-out "other" holds its waveform only).
    pub fn bytes(&self) -> usize {
        self.data.len() * 2 + self.env.len()
    }
}

impl Source for StemAudio {
    fn rate(&self) -> u32 {
        self.sr
    }
    fn len(&self) -> usize {
        self.frames
    }
    #[inline]
    fn frame(&self, i: usize) -> (f32, f32) {
        StemAudio::frame(self, i)
    }
    fn id(&self) -> usize {
        self as *const StemAudio as usize
    }
}

/// The four stems of a song, in stems.rs's order (drums, bass, other, vocals), or a Stems file's.
pub type Stems = Arc<StemSet>;

/// A song's four stems, and (rc.40) the mastering their sum goes through: a Stems file's own
/// (`mastering_dsp`), None for stems made here. Reads as the array of the four.
pub struct StemSet {
    pub parts: [Arc<StemAudio>; 4],
    pub mastering: Option<MasterParams>,
}

impl std::ops::Deref for StemSet {
    type Target = [Arc<StemAudio>; 4];
    fn deref(&self) -> &Self::Target {
        &self.parts
    }
}

// ---------------------------------------------------------------- a Stems file's mastering

/// rc.40: the compressor of NI's Stem mastering (`mastering_dsp.compressor`): times in seconds,
/// levels in dB, the side chain's high pass in Hz, dry/wet 0..1 (the file says 0..100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompParams {
    pub enabled: bool,
    pub ratio: f32,
    pub threshold_db: f32,
    pub attack_s: f32,
    pub release_s: f32,
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub hp_cutoff_hz: f32,
    pub dry_wet: f32,
}

/// rc.40: the limiter of NI's Stem mastering (`mastering_dsp.limiter`), read as a mastering
/// limiter's threshold and ceiling usually are (**estimated**: NI's implementation was not read):
/// the sum is raised by ceiling - threshold, and its peaks are held at the ceiling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimParams {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ceiling_db: f32,
    pub release_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct MasterParams {
    pub comp: CompParams,
    pub lim: LimParams,
}

impl Default for CompParams {
    /// A value the file leaves out (**estimated**, not from NI): a compressor that does nothing
    /// until the file gives it a threshold and ratio.
    fn default() -> Self {
        CompParams { enabled: false, ratio: 1.0, threshold_db: 0.0, attack_s: 0.003, release_s: 0.3, input_gain_db: 0.0, output_gain_db: 0.0, hp_cutoff_hz: 20.0, dry_wet: 1.0 }
    }
}

impl Default for LimParams {
    /// (**estimated**: a limiter at full scale that adds no gain).
    fn default() -> Self {
        LimParams { enabled: false, threshold_db: 0.0, ceiling_db: 0.0, release_s: 0.05 }
    }
}

fn from_db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

/// The compressor's static curve: the gain reduction in dB for a side-chain level in dB (hard
/// knee: none up to the threshold, above it the output rises 1 / ratio as fast as the input).
pub fn comp_reduction_db(level_db: f32, threshold_db: f32, ratio: f32) -> f32 {
    let over = level_db - threshold_db;
    if over <= 0.0 { 0.0 } else { over * (1.0 - 1.0 / ratio.max(1.0)) }
}

/// rc.40: a Stems file's mastering on its stems' sum, on the audio thread (no allocation): a
/// feed-forward compressor (input gain, a peak detector on the high-passed side chain, the static
/// curve smoothed by attack and release in dB, dry/wet, output gain), then a peak limiter with
/// no look-ahead (no added latency, so the stems stay on the grid): its gain drops at once to what
/// the frame needs and comes back over its release, so the ceiling is never passed. It returns a
/// gain, so the stems sent through the deck's FX and those round them get the same one.
pub struct StemMaster {
    p: MasterParams,
    ig: f32,
    og: f32,
    wet: f32,
    att: f32,
    rel: f32,
    hp: StemFilter,
    gr_db: f32,
    boost: f32,
    ceiling: f32,
    lim_rel: f32,
    lim_g: f32,
    /// The lowest gain of the compressor and of the limiter so far (tests; a meter later).
    pub min_comp: f32,
    pub min_lim: f32,
}

impl StemMaster {
    pub fn new(p: MasterParams, sr: f32) -> StemMaster {
        let coef = |t: f32| 1.0 - (-1.0 / (t.max(1e-5) * sr)).exp();
        let mut hp = StemFilter::default();
        hp.set_hp(p.comp.hp_cutoff_hz, sr);
        StemMaster {
            ig: from_db(p.comp.input_gain_db),
            og: from_db(p.comp.output_gain_db),
            wet: p.comp.dry_wet.clamp(0.0, 1.0),
            att: coef(p.comp.attack_s),
            rel: coef(p.comp.release_s),
            hp,
            gr_db: 0.0,
            boost: from_db(p.lim.ceiling_db - p.lim.threshold_db),
            ceiling: from_db(p.lim.ceiling_db).min(1.0),
            lim_rel: coef(p.lim.release_s),
            lim_g: 1.0,
            min_comp: 1.0,
            min_lim: 1.0,
            p,
        }
    }

    /// The gain for this frame of the stems' sum `x`.
    #[inline]
    pub fn gain(&mut self, x: [f32; 2]) -> f32 {
        let mut g = 1.0;
        if self.p.comp.enabled {
            let (l, r) = (self.hp.tick(0, x[0] * self.ig), self.hp.tick(1, x[1] * self.ig));
            let e = l.abs().max(r.abs());
            let target = comp_reduction_db(20.0 * e.max(1e-9).log10(), self.p.comp.threshold_db, self.p.comp.ratio);
            let a = if target > self.gr_db { self.att } else { self.rel };
            self.gr_db += (target - self.gr_db) * a;
            let gc = from_db(-self.gr_db);
            self.min_comp = self.min_comp.min(gc);
            g = self.ig * (self.wet * gc + 1.0 - self.wet) * self.og;
        }
        if self.p.lim.enabled {
            g *= self.boost;
            let peak = x[0].abs().max(x[1].abs()) * g;
            let need = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
            if need < self.lim_g {
                self.lim_g = need;
            } else {
                self.lim_g = (self.lim_g + (need - self.lim_g) * self.lim_rel).min(need);
            }
            self.min_lim = self.min_lim.min(self.lim_g);
            g *= self.lim_g;
        }
        g
    }
}

/// The stems' names and colours on the decks and in the browser (drums, bass, other, vocals;
/// shared canonical Suite palette).
pub const STEM_NAMES: [&str; 4] = ["DRUMS", "BASS", "OTHER", "VOCALS"];
pub const STEM_COLORS: [egui::Color32; 4] = [
    egui::Color32::from_rgb(0xE8, 0x60, 0x48),
    egui::Color32::from_rgb(0xE3, 0xB8, 0x4A),
    egui::Color32::from_rgb(0xB9, 0x8C, 0xF5),
    egui::Color32::from_rgb(0x5C, 0xC9, 0x8A),
];

/// rc.40: a stem's name and colour, per song (a Stems file says them in its metadata).
#[derive(Clone, PartialEq, Debug)]
pub struct StemLabel {
    pub name: String,
    pub color: egui::Color32,
}

/// Canonical 4-lane labels when 5-part DrumSep (`[Kick, Snare, Cymbals, Toms, Other]`)
/// is collapsed onto DECKS's `[D][B][O][V]` stem slots via `collapse_drum_sep_to_four_lanes`.
pub const DRUM_SEP_NAMES: [&str; 4] = ["KICK", "SNARE", "CYMBALS", "TOMS+OTH"];

pub fn drum_sep_labels() -> [StemLabel; 4] {
    std::array::from_fn(|k| StemLabel {
        name: DRUM_SEP_NAMES[k].to_string(),
        color: STEM_COLORS[k],
    })
}

pub fn is_drum_sep_set(stems: &StemSet) -> bool {
    stems[0].name == DRUM_SEP_NAMES[0] && stems[1].name == DRUM_SEP_NAMES[1]
}

/// Collapse 5-part DrumSep stereo interleaved stems `[Kick, Snare, Cymbals, Toms, Other]`
/// onto DECKS's 4 mixer lanes (`[Kick, Snare, Cymbals, Toms+Other]`) using `combine_engine::stems`.
pub fn stems_from_drum_sep(song: &Track, five_interleaved: [&[f32]; 5]) -> Stems {
    let four = collapse_drum_sep_to_four_lanes(five_interleaved);
    stems_labelled(song, four, &drum_sep_labels())
}

/// Map DECKS `[D][B][O][V]` `StemCtl` volume & mute controls onto a 5-part `DrumSepMix`.
pub fn drum_sep_mix_from_controls(ctl: &[StemCtl; 4]) -> DrumSepMix {
    DrumSepMix {
        gains: [ctl[0].gain(), ctl[1].gain(), ctl[2].gain(), ctl[3].gain(), ctl[3].gain()],
        mutes: [ctl[0].mute, ctl[1].mute, ctl[2].mute, ctl[3].mute, ctl[3].mute],
        solo_mask: 0,
    }
}

/// Mix 5-part DrumSep buffers directly according to DECKS's `[D][B][O][V]` controls with zero allocations.
pub fn render_drum_sep_mix(five: [&[f32]; 5], ctl: &[StemCtl; 4], out: &mut [f32]) {
    let mix = drum_sep_mix_from_controls(ctl);
    mix_drum_sep_buffer(five, &mix, out);
}

/// Real-time lock-free lookahead stem stream bridge backed by `combine_engine::stems::LookaheadStemRtQueue`.
pub struct LookaheadStemDeckStream {
    pub rt: LookaheadStemRtQueue,
    pub mode: StemMode,
}

impl LookaheadStemDeckStream {
    pub fn new(deck_idx: usize, mode: StemMode, sample_rate: u32) -> (Self, LookaheadStemWorkerQueue) {
        let cfg = LookaheadStemConfig::default_for_deck(
            DeckId::from_index(deck_idx).unwrap_or(DeckId::A),
            mode,
            sample_rate,
        );
        let (rt, worker) = lookahead_stem_channel(cfg);
        (Self { rt, mode }, worker)
    }

    pub fn pump(&mut self) {
        self.rt.pump_lookahead();
    }

    pub fn seek_to(&mut self, frame: u64) {
        self.rt.seek_to(frame);
    }

    pub fn status(&self) -> LookaheadStemStatus {
        self.rt.status()
    }
}

/// The names and colours of stems made here (drums, bass, other, vocals).
pub fn default_labels() -> [StemLabel; 4] {
    std::array::from_fn(|k| StemLabel { name: STEM_NAMES[k].to_string(), color: STEM_COLORS[k] })
}

/// One stem's controls (Traktor 4: volume, mute, filter_on/filter_value, fx_send_on/fx_send).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StemCtl {
    /// 0..1, 1 = as separated (a squared curve, like the cue volume: **estimated**).
    pub volume: f32,
    pub mute: bool,
    pub filter_on: bool,
    /// 0..1, 0.5 = flat; below a low pass, above a high pass (as the channel filter knob).
    pub filter: f32,
    /// rc.40: FX Send mode (the orange dot). Off, the stem is fully sent to the deck's FX as a
    /// Track Deck's song is; on, the FX Send knob sets how much of it is (manual: "By default, all
    /// Stems are fully sent to the FX Units"; "The FX Send button enables FX Send mode for the
    /// individual channel, whereby the FX Send knob determines the FX Send amount").
    pub fx_send_on: bool,
    /// 0..1 of the stem into the deck's FX in FX Send mode; the rest goes round them. Its
    /// default (and double-click reset) is the maximum (manual).
    pub fx_send: f32,
}

impl Default for StemCtl {
    /// A stem as it is in the song: full, unfiltered, through the deck's FX like the whole deck
    /// (volume and filter **estimated**; the FX Send button unlit with its knob at the maximum
    /// is the manual's, rc.40).
    fn default() -> Self {
        StemCtl { volume: 1.0, mute: false, filter_on: false, filter: 0.5, fx_send_on: false, fx_send: 1.0 }
    }
}

impl StemCtl {
    pub fn gain(&self) -> f32 {
        if self.mute { 0.0 } else { self.volume.clamp(0.0, 1.0).powi(2) }
    }
    /// The share of the stem that goes through the deck's FX: all of it unless FX Send mode is
    /// on, then the knob's (rc.40; before, the button off sent nothing).
    pub fn send(&self) -> f32 {
        if self.fx_send_on { self.fx_send.clamp(0.0, 1.0) } else { 1.0 }
    }
}

/// A stem's one-knob filter: a 2-pole state-variable filter (TPT form), low pass below the
/// centre (20 kHz down to 80 Hz), high pass above (20 Hz up to 8 kHz). **Estimated** ranges.
#[derive(Clone, Copy, Default)]
pub struct StemFilter {
    s1: [f32; 2],
    s2: [f32; 2],
    g: f32,
    k: f32,
    mode: u8,
}

impl StemFilter {
    /// rc.40: a plain 2-pole high pass at `fc` (the mastering compressor's side chain).
    pub fn set_hp(&mut self, fc: f32, sr: f32) {
        self.mode = 2;
        self.g = (std::f32::consts::PI * fc.clamp(1.0, sr * 0.45) / sr).tan();
        self.k = std::f32::consts::SQRT_2;
    }

    /// Set for a block: `on` and the knob, at the output rate.
    pub fn set(&mut self, on: bool, knob: f32, sr: f32) {
        let x = knob.clamp(0.0, 1.0);
        let (mode, fc) = if !on || (x - 0.5).abs() < 0.01 {
            (0, 1000.0)
        } else if x < 0.5 {
            // 0.5 -> 20 kHz, 0 -> 80 Hz, logarithmically
            (1, 80.0 * (20_000.0f32 / 80.0).powf(x * 2.0))
        } else {
            (2, 20.0 * (8_000.0f32 / 20.0).powf((x - 0.5) * 2.0))
        };
        if mode == 0 && self.mode != 0 {
            self.s1 = [0.0; 2];
            self.s2 = [0.0; 2];
        }
        self.mode = mode;
        self.g = (std::f32::consts::PI * fc.min(sr * 0.45) / sr).tan();
        self.k = std::f32::consts::SQRT_2;
    }

    #[inline]
    pub fn tick(&mut self, c: usize, x: f32) -> f32 {
        if self.mode == 0 {
            return x;
        }
        let (g, k) = (self.g, self.k);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.s2[c];
        let v1 = a1 * self.s1[c] + g * a1 * v3;
        let v2 = self.s2[c] + g * v1;
        self.s1[c] = 2.0 * v1 - self.s1[c];
        self.s2[c] = 2.0 * v2 - self.s2[c];
        let lp = v2;
        if self.mode == 1 { lp } else { x - k * v1 - lp }
    }
}

/// HV-096: a stem's mute, unmute and level reach the stem through this ramp, so they never click:
/// an S-shaped (raised-cosine) move to the new gain, a full 0-to-1 move in `STEM_RAMP_MS` (a
/// shorter move, less), a new target mid-way going on from where the gain is. The S shape starts
/// and ends without a corner, so a bass stem's pure low tone does not click either (a straight
/// ramp's corners did, on an 80 Hz sine). While nothing moves the gain is exactly the stem's
/// own, so the sound is bit for bit as before. After V2-T3's GainRamp (our own code,
/// v2-measure\t3-trellis-ramps, measured click-free).
#[derive(Clone, Copy, Debug)]
pub struct GainRamp {
    value: f32,
    from: f32,
    target: f32,
    /// How far along the move is (0..1), and how far it goes each sample frame (0: still).
    phase: f32,
    step: f32,
    len: f32,
    /// Not yet given a gain: the first one is taken as it is (a stem deck starts without a ramp).
    fresh: bool,
}

/// HV-096: the ramp time of a full stem mute or unmute (V2-T3: 7 ms is click-free).
pub const STEM_RAMP_MS: f32 = 7.0;

impl GainRamp {
    pub fn new(ms: f32, sr: f32) -> GainRamp {
        GainRamp { value: 0.0, from: 0.0, target: 0.0, phase: 0.0, step: 0.0, len: (ms * 0.001 * sr).max(1.0), fresh: true }
    }
    /// This block's gain for the stem: the ramp heads there (the first one is taken at once).
    pub fn set(&mut self, t: f32) {
        if self.fresh {
            self.fresh = false;
            self.value = t;
            self.target = t;
            self.step = 0.0;
            return;
        }
        if t == self.target {
            return;
        }
        self.from = self.value;
        self.target = t;
        self.phase = 0.0;
        // a full move takes the ramp time, a shorter one proportionally less
        self.step = if t == self.value { 0.0 } else { 1.0 / (self.len * (t - self.value).abs()).max(1.0) };
    }
    pub fn moving(&self) -> bool {
        self.step != 0.0
    }
    /// The gain now (what `next` returns while nothing moves).
    pub fn value(&self) -> f32 {
        self.value
    }
    /// The gain for the next sample frame.
    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.step != 0.0 {
            self.phase += self.step;
            if self.phase >= 1.0 {
                self.value = self.target;
                self.step = 0.0;
            } else {
                let s = 0.5 - 0.5 * (std::f32::consts::PI * self.phase).cos();
                self.value = self.from + (self.target - self.from) * s;
            }
        }
        self.value
    }
}

/// What the audio deck needs to play stems: the stems, a key lock stretcher and a block buffer
/// for each, and the filters. Made off the audio thread (`new`).
pub struct StemPack {
    pub stems: Stems,
    pub(crate) kl: [Box<Keylock>; 4],
    pub(crate) bufs: [Vec<[f32; 2]>; 4],
    pub(crate) filt: [StemFilter; 4],
    /// HV-096: each stem's gain ramp (mute, unmute, level).
    pub(crate) ramp: [GainRamp; 4],
    /// The output rate the stretchers were made for.
    pub(crate) sr: f32,
    /// rc.40: a Stems file's mastering on the stems' sum (None for stems made here).
    pub(crate) master: Option<StemMaster>,
    /// HV-145: the hand-over from the song's plain sound to the stems is a short crossfade at the same playhead: the frames
    /// left of it, of how many, and the song's own frames for the block being rendered.
    pub(crate) fade_left: usize,
    pub(crate) fade_total: usize,
    pub(crate) song: Vec<[f32; 2]>,
    /// Optional post-separation 4-stem de-bleeding & dereverb conditioning (`[L, R]` channels).
    pub(crate) debleed: [StemDebleeder; 2],
    pub(crate) debleed_preset: DeBleedPreset,
}

impl StemPack {
    pub fn new(stems: Stems, sr: f32) -> Box<StemPack> {
        let master = stems.mastering.map(|p| StemMaster::new(p, sr));
        Box::new(StemPack {
            stems,
            kl: std::array::from_fn(|_| Box::new(Keylock::new(sr))),
            bufs: std::array::from_fn(|_| Vec::with_capacity(MAX_BLOCK)),
            filt: [StemFilter::default(); 4],
            ramp: [GainRamp::new(STEM_RAMP_MS, sr); 4],
            sr,
            master,
            fade_left: 0,
            fade_total: 0,
            song: Vec::with_capacity(MAX_BLOCK),
            debleed: [StemDebleeder::new(sr), StemDebleeder::new(sr)],
            debleed_preset: DeBleedPreset::Off,
        })
    }

    /// Update the active 4-stem de-bleed preset (no-op if unchanged, zero allocations).
    pub fn set_debleed(&mut self, preset: DeBleedPreset) {
        if self.debleed_preset != preset {
            self.debleed_preset = preset;
            for db in &mut self.debleed {
                db.set_preset(preset);
            }
        }
    }

    /// Process one 4-stem stereo frame `[drums, bass, other, vocals]` through the active
    /// `DeBleedPreset` conditioning (`DeBleedPreset::Off` is a bit-exact bypass).
    #[inline]
    pub fn process_debleed_frame(&mut self, stems: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
        if self.debleed_preset == DeBleedPreset::Off {
            return stems;
        }
        // StemDebleeder processes [Vocals, Drums, Bass, Other]; DECKS stores [Drums, Bass, Other, Vocals].
        let mut out = [[0.0f32; 2]; 4];
        for c in 0..2 {
            let res = self.debleed[c].process_four_stem_frame([stems[3][c], stems[0][c], stems[1][c], stems[2][c]]);
            out[0][c] = res[1];
            out[1][c] = res[2];
            out[2][c] = res[3];
            out[3][c] = res[0];
        }
        out
    }

    /// The stems fit this song: the same rate and length.
    pub fn fits(&self, t: &Track) -> bool {
        self.stems.iter().all(|s| s.sr == t.sr && s.frames == t.frames)
    }
}

/// rc.37 (HV-081 idea "check alignment on every load"): the stems line up with the song. In three
/// one-second windows (a quarter, half and three quarters in), the stems' sum is compared with
/// the song at offsets of up to `MAX_LAG` frames either way: the best match must be at no offset
/// (within one frame) and close. Stems shifted against the song (made from another edit of the
/// file with the same length, a decoder's start padding) would play out of time with the beat
/// grid and phasey against the original. Windows too quiet to tell are skipped. Off the audio
/// thread (the stems loader).
pub fn aligned(song: &[f32], sr: u32, stems: &[Vec<f32>; 4]) -> Result<(), String> {
    aligned_with(song, sr, |i| stems.iter().map(|s| (s[2 * i] + s[2 * i + 1]) * 0.5).sum::<f32>())
}

/// `aligned` for stems kept as 16-bit samples (the streaming loader).
pub fn aligned_packed(song: &[f32], sr: u32, stems: &[Vec<i16>; 4]) -> Result<(), String> {
    aligned_with(song, sr, |i| stems.iter().map(|s| (s[2 * i] as f32 + s[2 * i + 1] as f32) * (0.5 / 32767.0)).sum::<f32>())
}

/// The alignment check on the stems' mono sum at frame `i` (`sum`).
fn aligned_with(song: &[f32], sr: u32, sum: impl Fn(usize) -> f32) -> Result<(), String> {
    const MAX_LAG: isize = 256;
    let frames = song.len() / 2;
    let win = sr as usize;
    if frames < 4 * win {
        return Ok(()); // too short to check against
    }
    let mono = |i: usize| (song[2 * i] + song[2 * i + 1]) * 0.5;
    let mut checked = 0;
    for q in [1usize, 2, 3] {
        let start = frames * q / 4;
        let (a, b) = (start, start + win);
        if b + MAX_LAG as usize >= frames || a < MAX_LAG as usize {
            continue;
        }
        let e_song: f64 = (a..b).map(|i| (mono(i) as f64).powi(2)).sum();
        let e_stem: f64 = (a..b).map(|i| (sum(i) as f64).powi(2)).sum();
        if e_song < 1e-4 * win as f64 || e_stem < 1e-4 * win as f64 {
            continue; // silence: nothing to line up
        }
        let corr = |lag: isize| -> f64 { (a..b).map(|i| mono(i) as f64 * sum((i as isize + lag) as usize) as f64).sum::<f64>() / (e_song * e_stem).sqrt() };
        let (best, at) = (-MAX_LAG..=MAX_LAG).map(|l| (corr(l), l)).fold((f64::MIN, 0), |m, x| if x.0 > m.0 { x } else { m });
        let at0 = corr(0);
        if at.abs() > 1 || at0 < 0.5 {
            return Err(format!("the stems do not line up with the song (best match {at} frames off, {:.0} % alike at none): make them again", 100.0 * at0.max(0.0)));
        }
        let _ = best;
        checked += 1;
    }
    let _ = checked;
    Ok(())
}

/// A song's four stems from the stems' store (interleaved stereo per stem, at the song's rate).
/// "Other" is kept as the song less the other three when that is what it is (always so for
/// stems made here, stems.rs; within the four stems' 16-bit rounding), else as it came.
pub fn stems_of(song: &Arc<Track>, data: [Vec<f32>; 4]) -> Stems {
    let is_rest = data.iter().all(|d| d.len() == song.data.len()) && (0..song.data.len()).all(|i| (song.data[i] - data[0][i] - data[1][i] - data[3][i] - data[2][i]).abs() <= 2.5 / 32767.0);
    if !is_rest {
        return stems_labelled(song, data, &default_labels());
    }
    let l = default_labels();
    // each 32-bit stem is freed as soon as its 16-bit one is made: the peak while a deck loads
    // stems (the overnight soak's 1.8 GB) is the four 32-bit stems plus one 16-bit, not plus three
    let [d, b, other, v] = data;
    drop(other);
    let make = |x: Vec<f32>, k: usize| Arc::new(StemAudio::new(song.sr, &x).labelled(&l[k]));
    let (d, b, v) = (make(d, 0), make(b, 1), make(v, 3));
    let other = Arc::new(StemAudio::remainder(song.clone(), [d.clone(), b.clone(), v.clone()]).labelled(&l[2]));
    Arc::new(StemSet { parts: [d, b, other, v], mastering: None })
}

/// `stems_of` for stems read as 16-bit samples (`stems::read_cache_packed`): the same set, made
/// without ever holding the four stems in 32-bit. The song's rate and length must match, and the
/// stems must line up with it (the checks the 32-bit path makes before `stems_of`).
pub fn stems_of_packed(song: &Arc<Track>, sr: u32, data: [Vec<i16>; 4]) -> Result<Stems, String> {
    if sr != song.sr || data.iter().any(|x| x.len() != song.data.len()) {
        return Err("the stems do not fit the song (made from another version of the file?)".into());
    }
    aligned_packed(&song.data, sr, &data)?;
    let l = default_labels();
    let tol = 2.5 / 32767.0;
    let is_rest = (0..song.data.len()).all(|i| (song.data[i] - (data[0][i] as f32 + data[1][i] as f32 + data[3][i] as f32 + data[2][i] as f32) / 32767.0).abs() <= tol);
    let [d, b, other, v] = data;
    let make = |x: Vec<i16>, k: usize| Arc::new(StemAudio::from_i16(sr, x).labelled(&l[k]));
    if is_rest {
        drop(other);
        let (d, b, v) = (make(d, 0), make(b, 1), make(v, 3));
        let other = Arc::new(StemAudio::remainder(song.clone(), [d.clone(), b.clone(), v.clone()]).labelled(&l[2]));
        return Ok(Arc::new(StemSet { parts: [d, b, other, v], mastering: None }));
    }
    Ok(Arc::new(StemSet { parts: [make(d, 0), make(b, 1), make(other, 2), make(v, 3)], mastering: None }))
}

/// rc.40: `stems_of` with the stems' own names and colours (a Stems file's).
pub fn stems_labelled(song: &Track, data: [Vec<f32>; 4], labels: &[StemLabel; 4]) -> Stems {
    stems_mastered(song, data, labels, None)
}

/// HV-084 phase D: the stems a song with none starts with on a Stem Deck: all of it in "other",
/// the rest silent, so the deck sounds as the song until live stems are written in.
pub fn stems_blank(song: &Arc<Track>) -> Stems {
    let l = default_labels();
    let silent = |k: usize| Arc::new(StemAudio::silent(song.sr, song.frames).labelled(&l[k]));
    let (d, b, v) = (silent(0), silent(1), silent(3));
    // "other" is the song less the three: all of the song while they are silent
    let other = Arc::new(StemAudio::remainder_of_silence(song.clone(), [d.clone(), b.clone(), v.clone()]).labelled(&l[2]));
    Arc::new(StemSet { parts: [d, b, other, v], mastering: None })
}

/// `stems_blank` using `DRUM_SEP_NAMES` when live separation runs in `DrumSep` mode.
pub fn stems_blank_drum_sep(song: &Arc<Track>) -> Stems {
    let l = drum_sep_labels();
    let silent = |k: usize| Arc::new(StemAudio::silent(song.sr, song.frames).labelled(&l[k]));
    let (d, b, v) = (silent(0), silent(1), silent(3));
    let other = Arc::new(StemAudio::remainder_of_silence(song.clone(), [d.clone(), b.clone(), v.clone()]).labelled(&l[2]));
    Arc::new(StemSet { parts: [d, b, other, v], mastering: None })
}

/// rc.40: `stems_labelled` with a Stems file's mastering.
pub fn stems_mastered(song: &Track, data: [Vec<f32>; 4], labels: &[StemLabel; 4], mastering: Option<MasterParams>) -> Stems {
    let mut k = 0;
    let parts = data.map(|d| {
        let s = Arc::new(StemAudio::new(song.sr, &d).labelled(&labels[k]));
        k += 1;
        s
    });
    Arc::new(StemSet { parts, mastering })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;

    const SR: u32 = 44100;

    #[test]
    fn stems_out_of_line_with_the_song_are_refused() {
        // rc.37: the alignment check on every load
        let (t, parts) = song();
        assert!(aligned(&t.data, SR, &parts).is_ok(), "the stems made from the song line up");
        // the same stems 100 frames late (as from a decoder's start padding)
        let late: [Vec<f32>; 4] = parts.clone().map(|p| {
            let mut v = vec![0.0f32; 200];
            v.extend_from_slice(&p[..p.len() - 200]);
            v
        });
        let e = aligned(&t.data, SR, &late).unwrap_err();
        assert!(e.contains("do not line up") && e.contains("100 frames"), "{e}");
        // stems of another song (none of these tones): refused too
        let other: [Vec<f32>; 4] = std::array::from_fn(|k| (0..t.data.len()).map(|i| 0.1 * ((i as f32) * 0.0113 * (k + 2) as f32).sin()).collect());
        assert!(aligned(&t.data, SR, &other).is_err());
        // silence in the song: nothing to check, not refused
        let quiet = vec![0.0f32; t.data.len()];
        assert!(aligned(&quiet, SR, &parts).is_ok());
    }

    fn comp_only(threshold_db: f32, ratio: f32, hp: f32) -> MasterParams {
        MasterParams { comp: CompParams { enabled: true, ratio, threshold_db, attack_s: 0.003, release_s: 0.1, hp_cutoff_hz: hp, ..CompParams::default() }, lim: LimParams::default() }
    }

    /// The gain the mastering settles on for a steady sine of `amp` at `f` Hz (its last 0.1 s).
    fn settled(p: MasterParams, f: f32, amp: f32) -> f32 {
        let mut m = StemMaster::new(p, SR as f32);
        let mut g = 1.0;
        let mut lo = f32::MAX;
        for i in 0..SR as usize {
            let v = amp * (std::f32::consts::TAU * f * i as f32 / SR as f32).sin();
            g = m.gain([v, v]);
            if i > SR as usize * 9 / 10 {
                lo = lo.min(g);
            }
        }
        let _ = g;
        lo
    }

    #[test]
    fn the_mastering_compressor_follows_its_static_curve() {
        // rc.40: hard knee: nothing below the threshold, 1 / ratio above it
        assert_eq!(comp_reduction_db(-30.0, -10.0, 4.0), 0.0);
        assert_eq!(comp_reduction_db(-10.0, -10.0, 4.0), 0.0);
        assert!((comp_reduction_db(-2.0, -10.0, 4.0) - 6.0).abs() < 1e-5, "8 dB over at 4:1: 6 dB less");
        assert!((comp_reduction_db(0.0, -12.0, 3.0) - 8.0).abs() < 1e-5);
        assert_eq!(comp_reduction_db(0.0, -12.0, 1.0), 0.0, "1:1 does nothing");
        assert_eq!(comp_reduction_db(0.0, -12.0, 0.5), 0.0, "a ratio below 1 is taken as 1");
        // a steady 1 kHz sine at 0 dBFS peak, threshold -12 dB, 3:1: settles near 8 dB down (the
        // peak detector rides the waveform, so a little less at its zero crossings)
        let g = settled(comp_only(-12.0, 3.0, 20.0), 1000.0, 1.0);
        let gr = -20.0 * g.log10();
        assert!((gr - 8.0).abs() < 0.6, "{gr} dB");
        // under the threshold: untouched
        assert!((settled(comp_only(-12.0, 3.0, 20.0), 1000.0, 0.1) - 1.0).abs() < 1e-4);
        // the side chain's high pass: a 40 Hz tone under a 175 Hz cutoff is compressed far less
        let low = -20.0 * settled(comp_only(-12.0, 3.0, 175.0), 40.0, 1.0).log10();
        assert!(low < 3.0, "{low} dB on 40 Hz");
        // input and output gain, dry/wet: the compressor's gain around the reduction
        let mut p = comp_only(0.0, 3.0, 20.0);
        p.comp.input_gain_db = 6.0;
        p.comp.output_gain_db = -3.0;
        let g = settled(p, 1000.0, 0.01);
        assert!((20.0 * g.log10() - 3.0).abs() < 0.01, "+6 in, -3 out, no reduction: +3 dB");
        let mut half = comp_only(-12.0, 3.0, 20.0);
        half.comp.dry_wet = 0.5;
        let g = settled(half, 1000.0, 1.0);
        let full = settled(comp_only(-12.0, 3.0, 20.0), 1000.0, 1.0);
        assert!((g - (0.5 * full + 0.5)).abs() < 0.03, "half wet: half way ({g}, {full})");
        // off: unity
        assert_eq!(settled(MasterParams::default(), 1000.0, 1.0), 1.0);
    }

    #[test]
    fn the_mastering_limiter_never_passes_its_ceiling() {
        // rc.40: AA_ArtificialIntelligence's limiter (-7.2 dB threshold, -0.35 dB ceiling, 1 ms)
        let p = MasterParams { comp: CompParams::default(), lim: LimParams { enabled: true, threshold_db: -7.2, ceiling_db: -0.35, release_s: 0.001 } };
        let ceiling = 10f32.powf(-0.35 / 20.0);
        let mut m = StemMaster::new(p, SR as f32);
        // noise and hits up to +12 dBFS: never above the ceiling
        let mut seed = 1u32;
        let mut top = 0f32;
        for i in 0..4 * SR as usize {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let hit = if i % 11025 < 200 { 4.0 } else { 0.3 };
            let x = [n * hit, -n * hit * 0.8];
            let g = m.gain(x);
            top = top.max(x[0].abs().max(x[1].abs()) * g);
        }
        assert!(top <= ceiling + 1e-6, "{top} over {ceiling}");
        assert!(top > ceiling * 0.99, "it reaches the ceiling");
        assert!(m.min_lim < 0.2);
        // quiet music: just the gain of ceiling - threshold (6.85 dB)
        let g = settled(p, 1000.0, 0.05);
        assert!((20.0 * g.log10() - 6.85).abs() < 0.01, "{}", 20.0 * g.log10());
    }

    #[test]
    fn a_stems_file_s_mastering_plays_on_its_stem_deck_only() {
        // rc.40: the stems' sum through the file's mastering; one gain on the stems sent through
        // the deck's FX and on those round them; stems made here, and the Track Deck, untouched
        let (s, parts) = song();
        let lim = MasterParams { comp: CompParams::default(), lim: LimParams { enabled: true, threshold_db: -12.0, ceiling_db: -1.0, release_s: 0.05 } };
        let mastered = |e: &mut Engine| {
            e.decks[0].stem_pack = Some(StemPack::new(stems_mastered(&s, parts.clone(), &default_labels(), Some(lim)), SR as f32));
        };
        let plain = play(&mut engine(&s, None), 100);
        let mut e = engine(&s, Some(&parts));
        mastered(&mut e);
        let out = play(&mut e, 100);
        let ceiling = 10f32.powf(-1.0 / 20.0);
        assert!(out.iter().all(|v| v.abs() <= ceiling + 1e-5));
        assert!(rms(&out) > rms(&plain) * 1.3, "raised by the limiter's gain: {} against {}", rms(&out), rms(&plain));
        // half the stems round the FX (no FX on): the same sound, so the same gain on both paths
        let mut split = engine(&s, Some(&parts));
        mastered(&mut split);
        for k in [0, 2] {
            split.decks[0].stem[k] = StemCtl { fx_send_on: true, fx_send: 0.0, ..StemCtl::default() };
        }
        assert!(worst(&play(&mut split, 100), &out) < 1e-4);
        // Track Deck: the song as it is
        let mut track = engine(&s, Some(&parts));
        mastered(&mut track);
        track.decks[0].stems_off = true;
        assert!(worst(&play(&mut track, 100), &plain) < 1e-6);
        // stems made here have no mastering
        assert!(stems_of(&s, parts.clone()).mastering.is_none());
        assert!(StemPack::new(stems_of(&s, parts), SR as f32).master.is_none());
    }

    #[test]
    fn stems_carry_their_own_names_and_colours_per_song() {
        // rc.40: stems made here are named as before; a Stems file's keep the file's labels
        let (t, parts) = song();
        let made = stems_of(&t, parts.clone());
        assert_eq!(made.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), STEM_NAMES);
        assert_eq!(made[3].color, STEM_COLORS[3]);
        let mut l = default_labels();
        l[2] = StemLabel { name: "Synths".into(), color: egui::Color32::from_rgb(0, 0xe8, 0xe8) };
        let file = stems_labelled(&t, parts, &l);
        assert_eq!((file[2].name.as_str(), file[2].color), ("Synths", egui::Color32::from_rgb(0, 0xe8, 0xe8)));
        assert_eq!(file[1].name, "BASS");
        // the global defaults are untouched
        assert_eq!(STEM_NAMES[2], "OTHER");
        assert_eq!(
            STEM_COLORS,
            [
                egui::Color32::from_rgb(0xE8, 0x60, 0x48),
                egui::Color32::from_rgb(0xE3, 0xB8, 0x4A),
                egui::Color32::from_rgb(0xB9, 0x8C, 0xF5),
                egui::Color32::from_rgb(0x5C, 0xC9, 0x8A),
            ]
        );
    }

    /// rc.37: the key lock's latency (Signalsmith Stretch), for the "mix the stems before the
    /// key lock" idea: printed, not asserted.
    #[test]
    fn signalsmith_latency_is_measured() {
        for sr in [44100.0f32, 48000.0] {
            let k = crate::stretch::Keylock::new(sr);
            let (i, o) = k.latencies_for_test();
            eprintln!("Signalsmith at {sr} Hz: input latency {i} frames, output {o} frames, together {:.1} ms", (i + o) as f32 / sr * 1000.0);
            assert!(i + o > 0);
        }
    }

    /// Four stems (a 55 Hz "kick", a 110 Hz bass, a 660 Hz chord tone, a 3 kHz "voice") of 6 s,
    /// and the song they add up to.
    fn song() -> (Arc<Track>, [Vec<f32>; 4]) {
        let n = SR as usize * 6;
        let tone = |f: f32, a: f32| -> Vec<f32> {
            (0..n).flat_map(|i| {
                let v = a * (std::f32::consts::TAU * f * i as f32 / SR as f32).sin();
                [v, 0.9 * v]
            }).collect()
        };
        let parts = [tone(55.0, 0.3), tone(110.0, 0.2), tone(660.0, 0.15), tone(3000.0, 0.1)];
        let mix: Vec<f32> = (0..2 * n).map(|i| parts.iter().map(|p| p[i]).sum()).collect();
        let t = Track { title: "s".into(), artist: String::new(), sr: SR, data: mix, frames: n, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None };
        (Arc::new(t), parts)
    }

    #[test]
    fn each_stems_level_and_the_decks_are_measured_for_the_script_log() {
        // rc.41 (Reqs' item 26): RMS and peak per stem after its volume, and the deck's output
        let (song, parts) = song();
        let mut e = engine(&song, Some(&parts));
        e.decks[0].stem[1].volume = 0.5; // gain 0.25 (the knob squared)
        let before = (e.decks[0].out_lv, e.decks[0].stem_lv);
        play(&mut e, 200);
        let (out, st) = (e.decks[0].out_lv, e.decks[0].stem_lv);
        // a sine of amplitude a on the left and 0.9 a on the right: mean square a^2 (1 + 0.81) / 4
        let want = |a: f32| 20.0 * (a * ((1.0 + 0.81) / 4.0f32).sqrt()).log10();
        for (k, a) in [(0, 0.3), (1, 0.2 * 0.25), (2, 0.15), (3, 0.1)] {
            let (rms, peak) = st[k].since(&before.1[k]);
            let rms = rms.unwrap();
            assert!((rms - want(a)).abs() < 0.3, "stem {k}: {rms:.2} dBFS, want {:.2}", want(a));
            assert!((peak - 20.0 * a.log10()).abs() < 0.3, "stem {k} peak {peak:.2}");
        }
        let (rms, peak) = out.since(&before.0);
        assert!(rms.unwrap() > -30.0 && peak > rms.unwrap(), "deck out {rms:?} {peak}");
        // the user interface read them: the peaks start again; the RMS counts on (HV-096: the mute
        // fades over 7 ms, inside the block after it)
        e.decks[0].stem[0].mute = true;
        play(&mut e, 1);
        let st = e.decks[0].stem_lv;
        e.level_epoch += 1;
        play(&mut e, 4);
        assert!(e.decks[0].stem_lv[0].peak < 1e-6, "a muted stem's peak since the read");
        assert!(e.decks[0].stem_lv[3].peak > 0.05);
        assert!(e.decks[0].stem_lv[3].frames > st[3].frames);
        let (r0, _) = e.decks[0].stem_lv[0].since(&st[0]);
        assert!(r0.unwrap() < -30.0, "the muted stem's level since: {r0:?}");
    }

    /// HV-179 measurement (ignored; run with --ignored --nocapture): what FOUR Stem Decks with key lock cost on ONE core (the circuit breaker's
    /// fallback): the time of each 512-frame callback against its period, over 3000 callbacks (the songs are 6 s long and loop through).
    #[test]
    #[ignore = "perf-gate: single-core 4-stem CPU budget probe"]
    fn four_stem_decks_with_key_lock_on_one_core_cost() {
        let (song, parts) = song();
        let mut e = Engine::new(SR as f32);
        e.multicore = false;
        for d in 0..4 {
            e.decks[d].load(song.clone(), Some(d));
            e.decks[d].playing = true;
            e.decks[d].loop_on = true;
            e.decks[d].loop_in = 0.0;
            e.decks[d].loop_out = song.frames as f64 - 1.0;
            e.decks[d].keylock = true;
            e.decks[d].tempo = 0.04 * (d as f32 + 1.0) / 4.0;
            e.decks[d].stem_pack = Some(StemPack::new(stems_of(&song, parts.clone()), SR as f32));
        }
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..200 {
            e.fx_prepare();
            e.render(&mut buf, 2);
        }
        let mut times = Vec::new();
        for _ in 0..3000 {
            e.fx_prepare();
            let t = std::time::Instant::now();
            e.render(&mut buf, 2);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(|a, b| a.total_cmp(b));
        let period = 512.0 / SR as f64 * 1000.0;
        let pct = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
        eprintln!("4 stem decks + key lock, one core, period {period:.2} ms: median {:.2} ms ({:.0} %), p99 {:.2} ms, max {:.2} ms", pct(0.5), pct(0.5) / period * 100.0, pct(0.99), times[times.len() - 1]);
    }

    fn engine(song: &Arc<Track>, stems: Option<&[Vec<f32>; 4]>) -> Engine {
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(song.clone(), Some(0));
        e.decks[0].playing = true;
        if let Some(p) = stems {
            e.decks[0].stem_pack = Some(StemPack::new(stems_of(song, p.clone()), SR as f32));
        }
        e
    }

    fn play(e: &mut Engine, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..blocks {
            e.fx_prepare();
            e.render(&mut buf, 2);
            all.extend_from_slice(&buf);
        }
        all
    }

    fn worst(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// the biggest jump between one sample and the one before it, per channel (the interleaved stereo: 2 apart)
    fn max_step(x: &[f32]) -> f32 {
        (2..x.len()).fold(0.0f32, |m, i| m.max((x[i] - x[i - 2]).abs()))
    }

    /// HV-145 (Wait for full): the stems come onto a deck that played the full mix. The hand-over is a short crossfade at the
    /// same playhead: no click, no gap; with the stems untouched it is inaudible (the sound is the song's within 16-bit
    /// rounding); a stem control moved while waiting takes effect at the hand-over.
    #[test]
    fn the_hand_over_from_the_full_mix_to_the_stems_is_a_crossfade_at_the_same_playhead() {
        let (s, parts) = song();
        let pack = || StemPack::new(stems_of(&s, parts.clone()), SR as f32);
        // 1) stem controls at their defaults: installing the stems changes nothing audible
        let mut e = engine(&s, None);
        let mut all = play(&mut e, 39);
        assert!(e.decks[0].install_stems(Some(pack())).is_none());
        assert!(e.decks[0].stem_pack.as_ref().is_some_and(|p| p.fade_left > 0), "the hand-over fade is running");
        all.extend(play(&mut e, 61));
        let reference = play(&mut engine(&s, Some(&parts)), 100);
        assert_eq!(all.len(), reference.len(), "no gap: the same number of samples, the playhead did not move");
        assert!(worst(&all, &reference) < 2e-4, "inaudible at the defaults: {}", worst(&all, &reference));
        assert!(e.decks[0].stem_pack.as_ref().is_some_and(|p| p.fade_left == 0), "the fade is over");
        // 2) a control moved while waiting (the bass muted) takes effect AT the hand-over, as a crossfade, not a click
        let mut e = engine(&s, None);
        e.decks[0].stem[0].mute = true;
        let before = play(&mut e, 39);
        assert!(rms(&before) > 0.1, "while waiting the full mix plays, the mute has no effect yet");
        e.decks[0].install_stems(Some(pack()));
        let after = play(&mut e, 61);
        let nat = max_step(&before);
        let across: Vec<f32> = before[before.len() - 2 * 64..].iter().chain(after[..2 * 2400].iter()).copied().collect();
        assert!(max_step(&across) < 1.5 * nat, "the hand-over steps by {:.4}, the music itself by {nat:.4}", max_step(&across));
        let mut r = engine(&s, Some(&parts));
        r.decks[0].stem[0].mute = true;
        let rr = play(&mut r, 100);
        let n = 2 * 512 * 20;
        assert!(worst(&after[after.len() - n..], &rr[rr.len() - n..]) < 2e-4, "after the hand-over the stems play as a deck with its stems from the start");
        // the control (installed where the muted bass is near its peak): the same install WITHOUT the crossfade does click (so this test would catch a missing fade)
        let mut e = engine(&s, None);
        e.decks[0].stem[0].mute = true;
        let before = play(&mut e, 39);
        e.decks[0].stem_pack = Some(pack());
        let after = play(&mut e, 61);
        let across: Vec<f32> = before[before.len() - 2 * 64..].iter().chain(after[..2 * 2400].iter()).copied().collect();
        assert!(max_step(&across) > 2.0 * nat, "without the fade the install is a click: {:.4} against {nat:.4}", max_step(&across));
    }

    #[test]
    fn a_stems_waveform_follows_its_level_and_is_silent_where_it_is() {
        // 1 s of a full-scale tone, then 1 s of silence
        let n = SR as usize;
        let x: Vec<f32> = (0..2 * n).flat_map(|i| {
            let v = if i < n { (std::f32::consts::TAU * 440.0 * i as f32 / SR as f32).sin() } else { 0.0 };
            [v, v]
        }).collect();
        let s = StemAudio::new(SR, &x);
        assert!(s.env_peak(1000.0, 2000.0).unwrap() > 0.99);
        assert_eq!(s.env_peak(1.5 * n as f64, 1.6 * n as f64), Some(0.0));
        assert_eq!(s.env_peak(-500.0, -1.0), None);
        assert_eq!(s.env_peak(2.0 * n as f64, 3.0 * n as f64), None);
        assert!(s.bytes() >= 4 * 2 * n);
    }

    #[test]
    fn a_stem_deck_with_its_stems_untouched_sounds_as_the_song() {
        let (s, parts) = song();
        let plain = play(&mut engine(&s, None), 100);
        let stems = play(&mut engine(&s, Some(&parts)), 100);
        assert!(rms(&plain) > 0.05);
        // the stems are 16-bit: within their rounding
        assert!(worst(&plain, &stems) < 2e-4, "{}", worst(&plain, &stems));
        // and at another tempo, the same playhead
        let mut a = engine(&s, None);
        let mut b = engine(&s, Some(&parts));
        for e in [&mut a, &mut b] {
            e.decks[0].tempo = 0.3;
        }
        assert!(worst(&play(&mut a, 60), &play(&mut b, 60)) < 2e-4);
    }

    #[test]
    fn muting_a_stem_takes_just_that_stem_out() {
        let (s, parts) = song();
        let mut e = engine(&s, Some(&parts));
        e.decks[0].stem[3].mute = true;
        let without: Vec<f32> = (0..parts[0].len()).map(|i| parts[0][i] + parts[1][i] + parts[2][i]).collect();
        let t = Track { title: "s".into(), artist: String::new(), sr: SR, data: without, frames: s.frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None };
        let rest = play(&mut engine(&Arc::new(t), None), 80);
        assert!(worst(&play(&mut e, 80), &rest) < 2e-4);
        // a stem's volume at half: a quarter of its level (the squared curve)
        let mut half = engine(&s, Some(&parts));
        half.decks[0].stem = [StemCtl { mute: true, ..StemCtl::default() }; 4];
        half.decks[0].stem[1] = StemCtl { volume: 0.5, ..StemCtl::default() };
        let mut full = engine(&s, Some(&parts));
        full.decks[0].stem = [StemCtl { mute: true, ..StemCtl::default() }; 4];
        full.decks[0].stem[1] = StemCtl::default();
        let (h, f) = (play(&mut half, 60), play(&mut full, 60));
        assert!((rms(&h) / rms(&f) - 0.25).abs() < 0.01, "{}", rms(&h) / rms(&f));
    }

    #[test]
    fn a_stem_gain_that_does_not_move_is_used_exactly_as_it_is() {
        // HV-096: no change in progress, the bits of today: the first gain is taken at once, and
        // a gain that stays is returned exactly (so x * gain is the same product as before)
        let mut r = GainRamp::new(STEM_RAMP_MS, 48_000.0);
        let g = StemCtl { volume: 0.731, ..StemCtl::default() }.gain();
        r.set(g);
        assert!(!r.moving());
        for _ in 0..1000 {
            r.set(g);
            assert_eq!(r.next().to_bits(), g.to_bits());
        }
        // a full move takes the ramp time; a half move half of it; a move turned round goes on
        // from where it is
        r.set(0.0);
        let n = (0..10_000).take_while(|_| r.next() != 0.0).count() + 1;
        assert!((n as f32 - g * STEM_RAMP_MS * 48.0).abs() <= 2.0, "{n} frames for {g}");
        r.set(1.0);
        for _ in 0..100 {
            r.next();
        }
        let mid = r.value();
        r.set(0.2);
        assert!((r.next() - mid).abs() < 0.01, "no jump when turned round");
        // and in a stem deck, gains that stay keep every ramp still, block after block
        let (song_t, parts) = song();
        let mut e = engine(&song_t, Some(&parts));
        e.decks[0].stem[1].volume = 0.4;
        e.decks[0].stem[2].mute = true;
        play(&mut e, 20);
        let pack = e.decks[0].stem_pack.as_ref().unwrap();
        for k in 0..4 {
            assert!(!pack.ramp[k].moving());
            assert_eq!(pack.ramp[k].value().to_bits(), e.decks[0].stem[k].gain().to_bits(), "stem {k}");
        }
    }

    /// V2-T3's click measures over a stretch: the largest step from one sample to the next and
    /// the largest second difference (a click is a burst of highs).
    fn click_measures(x: &[f32], a: usize, b: usize) -> (f32, f32) {
        let (mut d1, mut d2) = (0.0f32, 0.0f32);
        for i in (2 * a.max(2))..(2 * b).min(x.len()) {
            d1 = d1.max((x[i] - x[i - 2]).abs());
            d2 = d2.max((x[i] - 2.0 * x[i - 2] + x[i - 4]).abs());
        }
        (d1, d2)
    }

    #[test]
    fn a_stem_mute_an_unmute_and_a_fast_level_move_do_not_click() {
        stem_moves_stay_click_free(false);
    }

    #[test]
    fn a_bass_stem_s_pure_low_tone_does_not_click_on_a_mute_or_a_level_move() {
        // Packaging: bass stems carry pure low tones; an 80 Hz sine, the strictest case
        stem_moves_stay_click_free(true);
    }

    fn stem_moves_stay_click_free(low_sine: bool) {
        // HV-096, offline: one loud stem of V2-T3's music-like passage (bass, mids, a bright top, a
        // little noise; peaks near 0.8); mute, unmute and a fast level move, each at a block start;
        // the output's steps stay within V2-T3's limit (the same passage's own measures plus 6 dB),
        // where the step of a gain jumped in one go would not
        let n = SR as usize * 4;
        let mut seed: u64 = 12345;
        let tone: Vec<f32> = (0..n).flat_map(|i| {
            let t = i as f32 / SR as f32;
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let nz = ((seed % 2001) as f32 / 1000.0 - 1.0) * 0.01;
            let tau = std::f32::consts::TAU;
            let v = if low_sine { 0.8 * (tau * 80.0 * t).sin() } else { 0.35 * (tau * 55.0 * t).sin() + 0.2 * (tau * 220.0 * t).sin() + 0.12 * (tau * 880.0 * t).sin() + 0.06 * (tau * 3100.0 * t).sin() + nz };
            [v, v * 0.97]
        }).collect();
        let quiet = vec![0.0f32; 2 * n];
        let parts = [tone.clone(), quiet.clone(), quiet.clone(), quiet];
        let t = Arc::new(Track { title: "t".into(), artist: String::new(), sr: SR, data: tone.clone(), frames: n, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None });
        let mut e = engine(&t, Some(&parts));
        let mut out = play(&mut e, 40);
        let clean = click_measures(&out, 10 * 512, 40 * 512);
        let limit = (clean.0 * 2.0, clean.1 * 2.0);
        let mut changes = Vec::new();
        for (what, f) in [("mute", (|c: &mut StemCtl| c.mute = true) as fn(&mut StemCtl)), ("unmute", |c: &mut StemCtl| c.mute = false), ("level 1 to 0.3", |c: &mut StemCtl| c.volume = 0.3), ("level 0.3 to 1", |c: &mut StemCtl| c.volume = 1.0)] {
            f(&mut e.decks[0].stem[0]);
            changes.push((what, out.len() / 2));
            out.extend(play(&mut e, 20));
        }
        for (what, at) in changes {
            let m = click_measures(&out, at.saturating_sub(64), at + 1024);
            assert!(m.0 <= limit.0 && m.1 <= limit.1, "{what}: {m:?} over the limit {limit:?}");
        }
        // the mute is complete within the ramp (and a block): silence after it
        let mute_at = 40 * 512;
        let after = (mute_at + (STEM_RAMP_MS as usize * SR as usize / 1000) + 600)..(mute_at + 20 * 512);
        let left = out[2 * after.start..2 * after.end].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let last = (2 * mute_at..2 * (mute_at + 20 * 512)).rev().find(|&i| out[i].abs() >= 1e-6).map(|i| i / 2 - mute_at);
        // (what is left is the muted stem's 16-bit rounding, which "other", the song less the kept
        // stems, carries: about -99 dBFS)
        assert!(left < 1e-4, "muted after the ramp: peak {left} there, last sound {last:?} frames after the mute");
        // a gain jumped in one go at a loud sample is a step far over that limit (what HV-096 fixes)
        let i = (mute_at..mute_at + 4000).find(|&i| tone[2 * (i % n)].abs() > 0.6).unwrap();
        assert!(tone[2 * i].abs() > 2.0 * limit.0, "a one-step mute would click");
    }

    #[test]
    fn a_deck_set_to_track_flavour_plays_the_song_whatever_its_stems_are_set_to() {
        // HV-081 step 5: Deck Flavor Track Deck; the stems' controls then do nothing
        let (s, parts) = song();
        let plain = play(&mut engine(&s, None), 60);
        let mut e = engine(&s, Some(&parts));
        e.decks[0].stem = [StemCtl { mute: true, ..StemCtl::default() }; 4];
        e.decks[0].stems_off = true;
        assert!(worst(&plain, &play(&mut e, 60)) < 1e-6);
        // back to Stem Deck: all muted, silence
        e.decks[0].stems_off = false;
        let back = play(&mut e, 20);
        assert!(rms(&back[back.len() / 2..]) < 1e-4, "{}", rms(&back));
    }

    /// HV-094 (overnight, the Yoga): a stem deck coming on with key lock at work starts one stretcher
    /// per block, not four in one callback (four primes took 20 ms of a 10.7 ms period); all four are
    /// running a few blocks later, and the sound meanwhile is the same level.
    #[test]
    fn a_stem_deck_starts_one_stretcher_per_block() {
        let (s, parts) = song();
        let mut e = engine(&s, Some(&parts));
        e.stretch_prepare();
        e.decks[0].keylock = true;
        e.decks[0].tempo = 0.08;
        let primes = |e: &Engine| e.decks[0].stem_pack.as_ref().unwrap().kl.iter().map(|k| k.primes).sum::<u64>();
        let mut per_block = Vec::new();
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..12 {
            e.fx_prepare();
            let before = primes(&e);
            e.render(&mut buf, 2);
            per_block.push(primes(&e) - before);
            out.extend_from_slice(&buf);
        }
        assert!(per_block.iter().all(|n| *n <= 1), "primes per block {per_block:?}");
        assert_eq!(per_block.iter().sum::<u64>(), 4, "all four stems primed once: {per_block:?}");
        // one stem plain and three locked is not louder or quieter than the song (the levels agree within 2 dB)
        let r = |a: usize, b: usize| rms(&out[2 * a..2 * b]);
        let (early, late) = (r(0, 4 * 512), r(8 * 512, 12 * 512));
        assert!(early > 0.0 && (20.0 * (early / late).log10()).abs() < 2.0, "level {early} then {late}");
    }

    /// Measurement: process memory taken by a silent stem of 7 minutes, built two ways.
    #[test]
    #[ignore = "perf-gate: RSS memory probe"]
    fn measure_silent_stem_memory() {
        let mb = || crate::sys::process_rss_bytes().unwrap_or(0) as f64 / 1e6;
        let frames = 44100 * 60 * 7;
        let b0 = mb();
        let a = StemAudio::silent(44100, frames);
        let b1 = mb();
        let z: Vec<AtomicI16> = {
            let v = vec![0i16; 2 * frames];
            let mut v = std::mem::ManuallyDrop::new(v);
            // SAFETY: AtomicI16 has the size, alignment and representation of i16
            unsafe { Vec::from_raw_parts(v.as_mut_ptr() as *mut AtomicI16, v.len(), v.capacity()) }
        };
        let b2 = mb();
        println!("silent(): +{:.0} MB, zeroed vec: +{:.0} MB (of {:.0} MB)", b1 - b0, b2 - b1, 2.0 * frames as f64 * 2.0 / 1e6);
        drop((a, z));
    }

    #[test]
    fn a_stem_s_filter_cuts_its_highs_or_its_lows() {
        let (s, parts) = song();
        let only_voice = |ctl: StemCtl| {
            let mut e = engine(&s, Some(&parts));
            e.decks[0].stem = [StemCtl { mute: true, ..StemCtl::default() }; 4];
            e.decks[0].stem[3] = ctl;
            let out = play(&mut e, 80);
            rms(&out[out.len() / 2..])
        };
        let open = only_voice(StemCtl::default());
        let low = only_voice(StemCtl { filter_on: true, filter: 0.2, ..StemCtl::default() });
        let high = only_voice(StemCtl { filter_on: true, filter: 0.8, ..StemCtl::default() });
        let off = only_voice(StemCtl { filter_on: false, filter: 0.2, ..StemCtl::default() });
        assert!(low < open * 0.1, "a low pass takes the 3 kHz voice away: {low} of {open}");
        assert!(high > open * 0.8, "a high pass leaves it: {high} of {open}");
        assert!((off - open).abs() < 1e-4, "filter off: untouched");
    }

    #[test]
    fn a_stem_s_fx_send_decides_how_much_of_it_goes_through_the_deck_s_fx() {
        // rc.40, the manual's Stem Deck: by default every stem is fully sent (the FX Send button
        // unlit); in FX Send mode the knob decides, 0 round the FX, 1 all through them
        let (s, parts) = song();
        let with_delay = |e: &mut Engine| {
            e.fx.select(0, 0, crate::fx::FxKind::Delay);
            e.fx.units[0].dw = 0.7;
            e.fx.units[0].on = true;
            e.decks[0].fx[0] = true;
        };
        let run = |ctl: Option<StemCtl>, delay: bool| {
            let mut e = engine(&s, Some(&parts));
            if delay {
                with_delay(&mut e);
            }
            if let Some(c) = ctl {
                e.decks[0].stem = [c; 4];
            }
            play(&mut e, 100)
        };
        let dry = play(&mut engine(&s, None), 100);
        let mut song_fx = engine(&s, None);
        with_delay(&mut song_fx);
        let song_fx = play(&mut song_fx, 100);
        assert!(worst(&song_fx, &dry) > 0.01, "the delay is heard on the song");
        // default: unlit, fully sent, as the song through the delay
        assert!(!StemCtl::default().fx_send_on && StemCtl::default().fx_send == 1.0);
        assert!(worst(&run(None, true), &song_fx) < 2e-4, "{}", worst(&run(None, true), &song_fx));
        // FX Send mode at 0: round the FX, as if the delay were off
        let none = run(Some(StemCtl { fx_send_on: true, fx_send: 0.0, ..StemCtl::default() }), true);
        assert!(worst(&none, &dry) < 2e-4, "send 0: no delay ({})", worst(&none, &dry));
        // at 1: all through them
        let all = run(Some(StemCtl { fx_send_on: true, fx_send: 1.0, ..StemCtl::default() }), true);
        assert!(worst(&all, &song_fx) < 2e-4, "send 1: as the song through the delay");
        // the knob does nothing while the mode is off
        let off = run(Some(StemCtl { fx_send_on: false, fx_send: 0.0, ..StemCtl::default() }), true);
        assert!(worst(&off, &song_fx) < 2e-4);
        // half way: between the two, and only one stem sent round leaves the others in the delay
        let half = run(Some(StemCtl { fx_send_on: true, fx_send: 0.5, ..StemCtl::default() }), true);
        assert!(worst(&half, &dry) > 0.002 && worst(&half, &song_fx) > 0.002);
        assert_eq!(StemCtl { fx_send_on: true, fx_send: 0.25, ..StemCtl::default() }.send(), 0.25);
        let mut e = engine(&s, Some(&parts));
        with_delay(&mut e);
        e.decks[0].stem[3] = StemCtl { fx_send_on: true, fx_send: 0.0, ..StemCtl::default() };
        let vocal_dry = play(&mut e, 100);
        assert!(worst(&vocal_dry, &dry) > 0.01 && worst(&vocal_dry, &song_fx) > 1e-3);
        // with no FX on the deck the send changes nothing
        assert!(worst(&run(Some(StemCtl { fx_send_on: true, fx_send: 0.3, ..StemCtl::default() }), false), &dry) < 2e-4);
    }

    /// The audio thread's cost of a stem deck against the song's deck, key lock on and off:
    /// microseconds per 512-frame block (10.7 ms of sound at 48 kHz).
    #[test]
    #[ignore = "perf-gate: stem deck CPU cost probe"]
    fn stem_deck_cost() {
        let (s, parts) = song();
        for keylock in [false, true] {
            for stems in [false, true] {
                let mut e = engine(&s, stems.then_some(&parts));
                e.stretch_prepare();
                e.decks[0].keylock = keylock;
                e.decks[0].tempo = 0.3;
                let mut out = vec![0.0f32; 2 * 512];
                for _ in 0..50 {
                    e.render(&mut out, 2);
                }
                let t0 = std::time::Instant::now();
                for _ in 0..400 {
                    e.render(&mut out, 2);
                }
                println!("key lock {keylock}, stems {stems}: {:.0} us per block", t0.elapsed().as_secs_f64() * 1e6 / 400.0);
            }
        }
    }

    #[test]
    fn a_stem_deck_does_not_allocate_on_the_audio_thread() {
        let _w = crate::rt::tests::alloc::watch_lock();
        let (s, parts) = song();
        let mut e = engine(&s, Some(&parts));
        e.stretch_prepare();
        e.decks[0].keylock = true;
        e.decks[0].tempo = 0.4;
        let mut out = vec![0.0f32; 2 * 512];
        for _ in 0..40 {
            e.render(&mut out, 2);
        }
        let mut total = 0;
        let mut counted = false;
        for b in 0..1500 {
            match b {
                100 => e.decks[0].stem[3].mute = true,
                200 => e.decks[0].stem[0] = StemCtl { filter_on: true, filter: 0.15, ..StemCtl::default() },
                300 => e.decks[0].stem[1] = StemCtl { fx_send_on: true, fx_send: 0.3, ..StemCtl::default() },
                400 => e.decks[0].stem[2].volume = 0.3,
                500 => e.decks[0].keylock = false,
                600 => e.decks[0].keylock = true,
                700 => e.decks[0].pos = 1.0 * SR as f64,
                800 => e.decks[0].playing = false,
                900 => e.decks[0].playing = true,
                _ => {}
            }
            if let Some(n) = crate::rt::tests::alloc::count_on_this_thread(|| e.render(&mut out, 2)) {
                total += n;
                counted = true;
            }
            assert!(out.iter().all(|x| x.is_finite()));
        }
        assert!(counted, "the allocation counter is not installed");
        assert_eq!(total, 0, "allocations while a stem deck played");
    }

    #[test]
    fn other_is_worked_out_from_the_song_and_keeps_no_samples_of_its_own() {
        // 4-Stem-Deck memory: stems made here keep three stems; "other" plays the song less them
        let (s, parts) = song();
        let set = stems_of(&s, parts.clone());
        assert!(set[2].is_remainder() && !set[0].is_remainder());
        let held: usize = set.iter().map(|p| p.bytes()).sum();
        let four: usize = 4 * (parts[0].len() * 2);
        assert!(held < four * 3 / 4 + four / 50, "{held} of {four}");
        // it plays as the stored "other" did (16-bit steps aside), and the four add up to the song
        for i in (0..s.frames).step_by(97) {
            let (l, _) = set[2].frame(i);
            assert!((l - parts[2][2 * i]).abs() <= 2.0 / 32767.0, "frame {i}");
            let sum: f32 = (0..4).map(|k| set[k].frame(i).0).sum();
            assert!((sum - s.data[2 * i]).abs() < 1e-5);
        }
        assert!(set[2].env_peak(0.0, s.frames as f64).unwrap() > 0.1, "its waveform is there");
        // stems whose "other" is not the rest (a Stems file's, mastered) keep it as it came
        let mut odd = parts.clone();
        odd[2].iter_mut().for_each(|v| *v *= 0.5);
        assert!(!stems_of(&s, odd)[2].is_remainder());
        // writing into a worked-out "other" does nothing; it follows the stems it comes from
        let blank = stems_blank(&s);
        blank[2].write(0, &vec![0.9f32; 200], 0);
        assert!((blank[2].frame(10).0 - s.data[20]).abs() < 1e-6, "still the song");
        blank[0].write(0, &s.data[..2000], 0);
        assert!(blank[2].frame(10).0.abs() <= 1.0 / 32767.0, "the song went to the drums");
    }

    /// The 4-Stem-Deck memory (Harvesta-test, rc.44: 1,502 MB with four Stem Decks): HARVESTA_FILES
    /// (four songs, separated by ';') each loaded as a deck loads it, given four stems (blank ones,
    /// the same size as made ones) and the audio deck's stretchers; the process's memory after
    /// each step.
    #[test]
    #[ignore = "env: requires HARVESTA_FILES"]
    fn four_stem_decks_memory() {
        let files: Vec<String> = std::env::var("HARVESTA_FILES").expect("HARVESTA_FILES").split(';').map(String::from).collect();
        let mb = || crate::sys::process_rss_bytes().unwrap_or(0) as f64 / 1e6;
        let base = mb();
        let mut songs = Vec::new();
        let mut minutes = 0.0;
        for f in &files {
            let t = crate::track::load_file_quiet(std::path::Path::new(f), "t".into(), String::new()).expect("load");
            minutes += t.frames as f64 / t.sr as f64 / 60.0;
            songs.push(Arc::new(t));
        }
        let after_songs = mb();
        let stems: Vec<Stems> = songs.iter().map(|t| stems_blank(t)).collect();
        let after_stems = mb();
        let packs: Vec<Box<StemPack>> = stems.iter().map(|s| StemPack::new(s.clone(), 48_000.0)).collect();
        let after_packs = mb();
        let wave: usize = songs.iter().map(|t| t.wave.len() * 24).sum();
        let samples: usize = songs.iter().map(|t| t.data.len() * 4).sum();
        let stem_bytes: usize = stems.iter().map(|s| s.iter().map(|p| p.bytes()).sum::<usize>()).sum();
        println!("{} songs, {minutes:.1} minutes: base {base:.0} MB; songs +{:.0} MB (samples {:.0} MB, waveform {:.1} MB); stems +{:.0} MB ({:.0} MB held); stretchers +{:.0} MB ({:.1} MB a stem); total {:.0} MB, {:.0} MB a minute of song",
            songs.len(), after_songs - base, samples as f64 / 1e6, wave as f64 / 1e6, after_stems - after_songs, stem_bytes as f64 / 1e6, after_packs - after_stems, (after_packs - after_stems) / (4.0 * songs.len() as f64), after_packs, (after_packs - base) / minutes);
        drop(packs);
    }

    /// rc.53: the blank stems' "other" shows the song's own waveform, as the general path made it.
    #[test]
    fn blank_stems_other_has_the_songs_waveform() {
        let (t, _) = song();
        let st = stems_blank(&t);
        let general = StemAudio::remainder(t.clone(), [st.parts[0].clone(), st.parts[1].clone(), st.parts[3].clone()]);
        assert!(!st.parts[2].env.is_empty());
        for (a, b) in st.parts[2].env.iter().zip(general.env.iter()) {
            let (a, b) = (a.load(Relaxed) as i32, b.load(Relaxed) as i32);
            assert!((a - b).abs() <= 1, "{a} vs {b}");
        }
    }

    /// HV-094: the packed (one stem at a time, 16-bit) loader makes the same stems as the 32-bit one,
    /// and refuses what does not fit or line up.
    #[test]
    fn packed_stems_equal_the_32_bit_ones_and_the_checks_hold() {
        let (s, parts) = song();
        let packed: [Vec<i16>; 4] = parts.clone().map(|p| p.iter().map(|&v| to_i16(v)).collect());
        let a = stems_of(&s, parts.clone());
        let b = stems_of_packed(&s, SR, packed.clone()).expect("fits");
        for k in 0..4 {
            assert_eq!(a[k].is_remainder(), b[k].is_remainder(), "stem {k}");
            for i in (0..s.frames).step_by(997) {
                let (x, y) = (a[k].frame(i), b[k].frame(i));
                assert!((x.0 - y.0).abs() < 1e-3 && (x.1 - y.1).abs() < 1e-3, "stem {k} frame {i}: {x:?} {y:?}");
            }
        }
        // another rate or length is refused
        assert!(stems_of_packed(&s, SR + 1, packed.clone()).is_err());
        let mut short = packed.clone();
        short[2].pop();
        assert!(stems_of_packed(&s, SR, short).is_err());
        // stems 100 frames late do not line up
        let late: [Vec<i16>; 4] = packed.clone().map(|p| {
            let mut v = vec![0i16; 200];
            v.extend_from_slice(&p[..p.len() - 200]);
            v
        });
        assert!(aligned_packed(&s.data, SR, &late).unwrap_err().contains("do not line up"));
        assert!(aligned_packed(&s.data, SR, &packed).is_ok());
    }
}

/// One Stem Deck load at a time (HV-021, the Yoga's 3-hour soak of 16 Nov: two loads in the same second
/// committed 750 MB at once and four audio callbacks came late, the first 19.9 ms of wall time for 1.7 ms
/// of work: blocked, not starved). A second load waits until the first has finished; its stems come a
/// moment later.
#[derive(Default)]
pub struct LoadGate {
    active: Option<usize>,
    waiting: std::collections::VecDeque<(usize, bool, std::time::Instant)>,
}

impl LoadGate {
    /// Deck `d` wants its stems loaded (`as_stem`: it was loaded as a stem). true: go now. false: it waits
    /// for the load that is running; ask nothing more, `finish` hands it back.
    pub fn request(&mut self, d: usize, as_stem: bool, now: std::time::Instant) -> bool {
        self.waiting.retain(|(w, _, _)| *w != d);
        match self.active {
            None => {
                self.active = Some(d);
                true
            }
            Some(a) if a == d => true,
            Some(_) => {
                self.waiting.push_back((d, as_stem, now));
                false
            }
        }
    }

    /// Deck `d`'s load ended (or was dropped). The next waiting deck, its `as_stem`, and how long it waited.
    pub fn finish(&mut self, d: usize, now: std::time::Instant) -> Option<(usize, bool, std::time::Duration)> {
        if self.active != Some(d) {
            return None;
        }
        self.active = None;
        self.waiting.pop_front().map(|(w, a, t)| (w, a, now.saturating_duration_since(t)))
    }

    /// Deck `d` does not want its load any more (a new song, or no stems wanted): it leaves the line, and
    /// frees the slot if it held it.
    pub fn cancel(&mut self, d: usize) -> Option<(usize, bool)> {
        self.waiting.retain(|(w, _, _)| *w != d);
        if self.active == Some(d) {
            self.active = None;
            return self.waiting.pop_front().map(|(w, a, _)| (w, a));
        }
        None
    }

    /// Decks waiting (tests, the log).
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

#[cfg(test)]
mod load_gate_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Two decks loaded in the same second load their stems one after the other.
    #[test]
    fn stem_loads_go_one_at_a_time_and_the_waiting_one_follows() {
        let t0 = Instant::now();
        let mut g = LoadGate::default();
        assert!(g.request(2, true, t0), "the first goes at once");
        assert!(!g.request(3, true, t0), "the second waits");
        assert!(!g.request(0, false, t0 + Duration::from_millis(10)), "so does the third");
        assert_eq!(g.waiting(), 2);
        // the first ends: the second is handed back with its wait
        let (d, as_stem, waited) = g.finish(2, t0 + Duration::from_millis(600)).unwrap();
        assert_eq!((d, as_stem, waited), (3, true, Duration::from_millis(600)));
        assert!(g.request(3, true, t0 + Duration::from_millis(600)), "and now it goes");
        assert!(g.finish(2, t0).is_none(), "an end from a load that is not the active one changes nothing");
        let (d, as_stem, _) = g.finish(3, t0 + Duration::from_millis(900)).unwrap();
        assert_eq!((d, as_stem), (0, false));
    }

    #[test]
    fn a_deck_that_wants_nothing_any_more_leaves_the_line_and_frees_the_slot() {
        let t0 = Instant::now();
        let mut g = LoadGate::default();
        assert!(g.request(0, true, t0));
        assert!(!g.request(1, true, t0));
        assert!(!g.request(2, true, t0));
        // deck 1 got a new song and wants no stems: out of the line
        assert_eq!(g.cancel(1), None);
        assert_eq!(g.waiting(), 1);
        // the running one is cancelled: the next deck in line is handed over
        assert_eq!(g.cancel(0), Some((2, true)));
        // the same deck asking again replaces its place instead of doubling it
        assert!(g.request(2, true, t0));
        assert!(!g.request(3, true, t0));
        assert!(!g.request(3, false, t0));
        assert_eq!(g.waiting(), 1);
    }

}

#[cfg(test)]
mod debleed_tests {
    use super::*;

    #[test]
    fn debleed_off_preset_is_bit_exact_bypass_and_presets_process_stems() {
        let sr = 48_000.0;
        let frames = 256;
        let silence = vec![0.0f32; frames * 2];
        let t = Arc::new(Track {
            title: "db".into(),
            artist: String::new(),
            sr: sr as u32,
            data: silence.clone(),
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None,
            wave: Vec::new(),
            key: None,
        });
        let stems = stems_of(&t, [silence.clone(), silence.clone(), silence.clone(), silence]);
        let mut pack = StemPack::new(stems, sr);

        let sample = [[0.4f32, -0.3], [0.2, -0.1], [0.1, 0.05], [0.3, -0.2]];
        assert_eq!(pack.process_debleed_frame(sample), sample);

        // VocalFocus: 30 Hz sub-rumble on vocals (index 3 in DECKS) is attenuated, while drums (index 0) pass.
        pack.set_debleed(DeBleedPreset::VocalFocus);
        assert_eq!(pack.debleed_preset, DeBleedPreset::VocalFocus);
        let mut vocal_rumble_rms = 0.0f32;
        for i in 0..4800 {
            let sub = 0.5 * (std::f32::consts::TAU * 30.0 * i as f32 / sr).sin();
            let drum = 0.4 * (std::f32::consts::TAU * 200.0 * i as f32 / sr).sin();
            let out = pack.process_debleed_frame([[drum, drum], [0.0, 0.0], [0.0, 0.0], [sub, sub]]);
            if i >= 2400 {
                vocal_rumble_rms += out[3][0] * out[3][0];
            }
            assert!(out.iter().flatten().all(|x| x.is_finite() && x.abs() <= 1.0));
        }
        vocal_rumble_rms = (vocal_rumble_rms / 2400.0).sqrt();
        assert!(vocal_rumble_rms < 0.1, "expected VocalFocus to filter vocal rumble, got {vocal_rumble_rms}");

        // Switching back to Off restores bit-exact bypass.
        pack.set_debleed(DeBleedPreset::Off);
        assert_eq!(pack.process_debleed_frame(sample), sample);
    }
}
