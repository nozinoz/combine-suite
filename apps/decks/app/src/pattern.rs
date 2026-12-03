//! The Pattern Player (rc.41): an FX unit mode, next to Single and Group (manual 864-905,
//! 2796-2960). It plays one drum sample of a kit in a 16-step pattern (one bar of 16ths) locked
//! to the effects' master clock, with Volume, Pattern, Pitch, Decay, Ducking and Sample prev/next.
//!
//! The kit "808" is eight CC0 TR-808 samples by Michael Fischer (Technopolis, 1994), via
//! tidalcycles/sounds-tr808-fischer (app/assets/kits/tr808, CREDITS.md and LICENSE there). They are
//! built into the exe and decoded once, off the audio thread (`load`); the audio thread only
//! reads them (`get`, which never waits). The patterns are Harvesta's own.
//!
//! What only the user interface changes is `PpCtl` (plain values the real-time link copies to
//! the audio thread, rt.rs); `PpRt` is the audio thread's running state (voices, step counter,
//! ducking envelope) and never allocates.

use std::sync::OnceLock;

use crate::fx::Clock;

pub const NSTEPS: usize = 16;
pub const NSAMPLES: usize = 8;
pub const NPATTERNS: usize = 8;
/// The kits (one in v1).
pub const KITS: [&str; 1] = ["808"];
/// The default 808 kit's sounds, in the manual's order (manual 893-895).
pub const SAMPLE_NAMES: [&str; NSAMPLES] = ["Kick", "Clave", "Snare", "Clap", "Closed Hat", "Open Hat", "Shaker", "Ride"];

/// The kit's files, built into the exe.
static WAVS: [&[u8]; NSAMPLES] = [
    include_bytes!("../assets/kits/tr808/kick.wav"),
    include_bytes!("../assets/kits/tr808/clave.wav"),
    include_bytes!("../assets/kits/tr808/snare.wav"),
    include_bytes!("../assets/kits/tr808/clap.wav"),
    include_bytes!("../assets/kits/tr808/closed_hat.wav"),
    include_bytes!("../assets/kits/tr808/open_hat.wav"),
    include_bytes!("../assets/kits/tr808/shaker.wav"),
    include_bytes!("../assets/kits/tr808/ride.wav"),
];

/// Who made the kit (the About window shows it).
pub const KIT_CREDIT: &str = "Pattern Player kit 808: TR-808 samples by Michael Fischer (Technopolis, 1994), via tidalcycles/sounds-tr808-fischer, CC0 1.0.";

// ---- the kit ------------------------------------------------------------------------------------

/// One decoded sound: mono samples and their rate.
pub struct Sample {
    pub data: Vec<f32>,
    pub sr: f32,
}

pub struct Kit {
    pub samples: Vec<Sample>,
}

static KIT: OnceLock<Kit> = OnceLock::new();

/// The kit, decoded on the first call. Call it off the audio thread (FxRack::new does).
pub fn load() -> &'static Kit {
    KIT.get_or_init(|| {
        let samples = WAVS
            .iter()
            .enumerate()
            .map(|(i, w)| {
                decode_wav(w).unwrap_or_else(|e| {
                    crate::health::event("pattern_kit", &format!("{} could not be read: {e}", SAMPLE_NAMES[i]));
                    Sample { data: Vec::new(), sr: 44100.0 }
                })
            })
            .collect();
        Kit { samples }
    })
}

/// The kit if it was decoded; for the audio thread (an atomic read, never waits or decodes).
#[inline]
pub fn get() -> Option<&'static Kit> {
    KIT.get()
}

/// A PCM (16 / 24 / 32 bit) or float WAV file, mixed down to mono.
pub fn decode_wav(b: &[u8]) -> Result<Sample, String> {
    let u16le = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32le = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut i = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32le(i + 4) as usize;
        let body = i + 8;
        let end = (body + len).min(b.len());
        if id == b"fmt " && len >= 16 {
            fmt = Some((u16le(body), u16le(body + 2), u32le(body + 4), u16le(body + 14)));
        } else if id == b"data" {
            let (tag, ch, sr, bits) = fmt.ok_or("no fmt chunk before the data")?;
            let ch = ch.max(1) as usize;
            let bytes = (bits as usize).div_ceil(8);
            let float = tag == 3;
            if !(tag == 1 || tag == 3 || tag == 0xfffe) || bytes == 0 {
                return Err(format!("unsupported format {tag}"));
            }
            let frame = bytes * ch;
            let n = (end - body) / frame;
            let mut data = Vec::with_capacity(n);
            for f in 0..n {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let p = body + f * frame + c * bytes;
                    acc += match (bytes, float) {
                        (2, _) => i16::from_le_bytes([b[p], b[p + 1]]) as f32 / 32768.0,
                        (3, _) => (i32::from_le_bytes([0, b[p], b[p + 1], b[p + 2]]) >> 8) as f32 / 8_388_608.0,
                        (4, true) => f32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]),
                        (4, false) => i32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]) as f32 / 2_147_483_648.0,
                        (1, _) => (b[p] as f32 - 128.0) / 128.0,
                        _ => 0.0,
                    };
                }
                data.push(acc / ch as f32);
            }
            return Ok(Sample { data, sr: sr.max(1) as f32 });
        }
        // chunks are padded to an even length
        i = body + len + (len & 1);
    }
    Err("no data chunk".into())
}

// ---- the patterns -------------------------------------------------------------------------------

/// A 16-step pattern written as 'x' (a hit) and '.', step 1 first; bit i is step i + 1.
const fn pat(s: &str) -> u16 {
    let b = s.as_bytes();
    let mut m = 0u16;
    let mut i = 0;
    while i < b.len() && i < 16 {
        if b[i] == b'x' {
            m |= 1 << i;
        }
        i += 1;
    }
    m
}

/// Harvesta's own pattern bank: for each sound eight patterns, sorted by increasing activity
/// (as the manual says Traktor's are, manual 883-884); none comes from another product.
pub const FACTORY: [[u16; NPATTERNS]; NSAMPLES] = [
    // kick: four on the floor, then pushes and syncopations
    [
        pat("x...x...x...x..."),
        pat("x...x...x...x..x"),
        pat("x...x...x..xx..."),
        pat("x...x..xx...x..."),
        pat("x..xx...x..xx..."),
        pat("x...x.x.x...x.x."),
        pat("x..x..x.x..x..x."),
        pat("x..xx.x.x..xx.x."),
    ],
    // clave: offbeats, the 3-2 son and rumba claves, then busier figures
    [
        pat("..x...x...x...x."),
        pat("x..x..x...x.x..."),
        pat("x..x...x..x.x..."),
        pat("x..x..x.x..x..x."),
        pat("..xx..x...xx..x."),
        pat("x..x.x.x..x.x.x."),
        pat("x.x..xx.x.x..xx."),
        pat("x.xx.x.xx.xx.x.x"),
    ],
    // snare: 2 and 4, then ghost notes and fills
    [
        pat("....x.......x..."),
        pat("....x.......x..x"),
        pat("....x..x....x..."),
        pat("....x.......x.x."),
        pat("....x..x....x.x."),
        pat("....x...x...x.xx"),
        pat("..x.x..x..x.x.x."),
        pat("..x.x.x.x.x.xxxx"),
    ],
    // clap: 2 and 4, then pickups and a roll
    [
        pat("....x.......x..."),
        pat("....x.......x.x."),
        pat("....x..x....x..."),
        pat("....x...x...x..."),
        pat("....x.....x.x..."),
        pat("....x..x.x..x..."),
        pat("..x.x..x....x.x."),
        pat("x...x.x.x..xx.x."),
    ],
    // closed hi-hat: offbeats, 8ths, 16ths with gaps, all 16ths
    [
        pat("..x...x...x...x."),
        pat("..xx..x...xx..x."),
        pat("x.x.x.x.x.x.x.x."),
        pat("x.xx.xx.x.xx.xx."),
        pat("xx.xxx.xxx.xxx.x"),
        pat("xxx.xxx.xxx.xxx."),
        pat("xxxxxxx.xxxxxx.x"),
        pat("xxxxxxxxxxxxxxxx"),
    ],
    // open hi-hat: sparse offbeats first
    [
        pat("......x.......x."),
        pat("..x...x...x...x."),
        pat("..x...x...x..xx."),
        pat("..x..xx...x..xx."),
        pat("..xx..x...xx..x."),
        pat("x.x.x.x.x.x.x.x."),
        pat("..xx.xx...xx.xx."),
        pat("x.xxx.xxx.xxx.xx"),
    ],
    // shaker: offbeat to busy
    [
        pat("..x...x...x...x."),
        pat(".x.x.x.x.x.x.x.x"),
        pat("x.x.x.x.x.x.x.x."),
        pat("..xx..xx..xx..xx"),
        pat("x.xx.xx.x.xx.xx."),
        pat("x.xxx.xxx.xxx.xx"),
        pat("xxx.xxx.xxx.xxx."),
        pat("xxxxxxxxxxxxxxxx"),
    ],
    // ride: quarters, offbeats, 8ths, then busier
    [
        pat("x...x...x...x..."),
        pat("..x...x...x...x."),
        pat("x.x.x.x.x.x.x.x."),
        pat("x..xx..xx..xx..x"),
        pat("x.xx.xx.x.xx.xx."),
        pat("x.xxx.xxx.xxx.x."),
        pat("xxx.xxx.xxx.xxx."),
        pat("xxxxxxxxxxxxxxxx"),
    ],
];

// ---- the controls -------------------------------------------------------------------------------

/// A Pattern Player unit's controls (only the user interface changes them; rt.rs copies them).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PpCtl {
    /// Play / Stop.
    pub playing: bool,
    /// The beat (on the effects' master clock) that step 1 falls on: the nearest beat to Play.
    pub start: f64,
    pub kit: u8,
    /// The sound, 0-7 (`SAMPLE_NAMES`).
    pub sample: u8,
    /// The pattern of the sound's bank, 0-7.
    pub pattern: u8,
    /// Volume, 0..1: the sample's level and the ducking depth.
    pub volume: f32,
    /// Pitch knob, 0..1: -12 .. +12 semitones, 0.5 = as recorded.
    pub pitch: f32,
    /// Decay knob, 0..1: almost instant .. the full sample; the ducking release 200 .. 500 ms.
    pub decay: f32,
    pub ducking: bool,
    /// Every pattern's steps as edited (the factory bank until a step is clicked).
    pub steps: [[u16; NPATTERNS]; NSAMPLES],
}

impl Default for PpCtl {
    fn default() -> Self {
        PpCtl { playing: false, start: 0.0, kit: 0, sample: 0, pattern: 0, volume: 0.7, pitch: 0.5, decay: 1.0, ducking: false, steps: FACTORY }
    }
}

impl PpCtl {
    /// The pattern playing now.
    pub fn mask(&self) -> u16 {
        self.steps[(self.sample as usize).min(NSAMPLES - 1)][(self.pattern as usize).min(NPATTERNS - 1)]
    }
    pub fn step_on(&self, i: usize) -> bool {
        self.mask() & (1 << (i % NSTEPS)) != 0
    }
    /// Click on a grid square: the step on or off in the current pattern (kept per sound and
    /// pattern, so it comes back when the Pattern knob is turned back, manual 2933-2935).
    pub fn toggle_step(&mut self, i: usize) {
        let (s, p) = ((self.sample as usize).min(NSAMPLES - 1), (self.pattern as usize).min(NPATTERNS - 1));
        self.steps[s][p] ^= 1 << (i % NSTEPS);
    }
    /// The current pattern differs from the factory one.
    pub fn customized(&self) -> bool {
        let (s, p) = ((self.sample as usize).min(NSAMPLES - 1), (self.pattern as usize).min(NPATTERNS - 1));
        self.steps[s][p] != FACTORY[s][p]
    }
    pub fn semis(&self) -> f32 {
        (self.pitch.clamp(0.0, 1.0) - 0.5) * 24.0
    }
    /// The Pattern knob's position, 0..1.
    pub fn pattern_knob(&self) -> f32 {
        self.pattern as f32 / (NPATTERNS - 1) as f32
    }
    pub fn set_pattern_knob(&mut self, v: f32) {
        self.pattern = (v.clamp(0.0, 1.0) * (NPATTERNS - 1) as f32).round() as u8;
    }
    /// Sample next (`dir` 1) / previous (-1), wrapping round the kit.
    pub fn step_sample(&mut self, dir: i32) {
        self.sample = (self.sample as i32 + dir).rem_euclid(NSAMPLES as i32) as u8;
    }
    /// Play / Stop: a start restarts the pattern on step 1, which falls on the beat nearest to
    /// `beat` (the master clock now; manual 899-901).
    pub fn toggle_play(&mut self, beat: f64) {
        self.playing = !self.playing;
        if self.playing {
            self.start = beat.round();
        }
    }
    /// The step under the play marker (0-15) at clock beat `beat`; None when stopped or before
    /// step 1 has come.
    pub fn step_at(&self, beat: f64) -> Option<usize> {
        if !self.playing {
            return None;
        }
        let n = ((beat - self.start) * 4.0).floor();
        (n >= 0.0).then(|| (n as i64).rem_euclid(NSTEPS as i64) as usize)
    }
    /// The settings a snapshot keeps (not Play / Stop).
    pub fn snapshot(&self) -> PpCtl {
        PpCtl { playing: false, start: 0.0, ..*self }
    }

    /// One settings line: kit;sample;pattern;volume;pitch;decay;ducking;edits (edits as
    /// "sound.pattern=hex mask" for the patterns that differ from the factory bank).
    pub fn save_value(&self) -> String {
        let mut edits = Vec::new();
        for s in 0..NSAMPLES {
            for p in 0..NPATTERNS {
                if self.steps[s][p] != FACTORY[s][p] {
                    edits.push(format!("{s}.{p}={:04x}", self.steps[s][p]));
                }
            }
        }
        format!("{};{};{};{};{};{};{};{}", self.kit, self.sample, self.pattern, self.volume, self.pitch, self.decay, self.ducking as u8, edits.join(","))
    }
    pub fn load_value(val: &str) -> PpCtl {
        let mut c = PpCtl::default();
        let p: Vec<&str> = val.split(';').collect();
        let int = |i: usize, max: usize| p.get(i).and_then(|x| x.trim().parse::<usize>().ok()).map(|v| v.min(max) as u8);
        let fl = |i: usize, d: f32| p.get(i).and_then(|x| x.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0)).unwrap_or(d);
        c.kit = int(0, KITS.len() - 1).unwrap_or(0);
        c.sample = int(1, NSAMPLES - 1).unwrap_or(0);
        c.pattern = int(2, NPATTERNS - 1).unwrap_or(0);
        c.volume = fl(3, c.volume);
        c.pitch = fl(4, c.pitch);
        c.decay = fl(5, c.decay);
        c.ducking = p.get(6).is_some_and(|x| x.trim() == "1");
        if let Some(e) = p.get(7) {
            for item in e.split(',').filter(|x| !x.is_empty()) {
                let Some((sp, m)) = item.split_once('=') else { continue };
                let Some((s, pp)) = sp.split_once('.') else { continue };
                if let (Ok(s), Ok(pp), Ok(m)) = (s.trim().parse::<usize>(), pp.trim().parse::<usize>(), u16::from_str_radix(m.trim(), 16)) {
                    if s < NSAMPLES && pp < NPATTERNS {
                        c.steps[s][pp] = m;
                    }
                }
            }
        }
        c
    }
}

// ---- the sound (audio thread) -------------------------------------------------------------------

/// One sounding hit.
#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    sample: usize,
    /// Read position in the sample's frames, and the step per output frame (pitch by resampling).
    pos: f64,
    rate: f64,
    /// Output frames since the hit, and the decay envelope's length (0: no envelope, the full
    /// sample).
    t: f32,
    len: f32,
    /// 1 while it plays; falls to 0 over a few ms when a new hit takes over (no click).
    fade: f32,
}

/// Fade of a voice cut by the next hit.
const CHOKE_SECS: f32 = 0.003;
/// Ducking release at Decay 0 and 1 (manual 888-889).
pub const DUCK_REL_MIN: f32 = 0.2;
pub const DUCK_REL_MAX: f32 = 0.5;

/// The Pattern Player's running state on the audio thread. Plain values only: copying or
/// running it never allocates.
#[derive(Clone, Copy, Default)]
pub struct PpRt {
    voices: [Voice; 2],
    /// The 16th (counted from step 1) last seen, and whether step 1 has come since Play.
    last_n: i64,
    reached: bool,
    was_playing: bool,
    start: f64,
    /// Ducking envelope: 1 at a hit, back to 0 over the release.
    duck: f32,
    /// This frame's sample (both channels) and the gain for the signal passing the unit.
    pub out: f32,
    pub gain: f32,
    /// Hits so far (the tests count them; test runs log them, testrun.rs).
    pub hits: u32,
    /// The effects' clock beat of the last hit (test runs log how far it was off its 16th).
    pub last_hit_beat: f64,
}

impl PpRt {
    pub fn new() -> Self {
        PpRt { gain: 1.0, ..Default::default() }
    }

    fn trigger(&mut self, c: &PpCtl, sr: f32) {
        let Some(kit) = get() else { return };
        let si = (c.sample as usize).min(NSAMPLES - 1);
        let Some(s) = kit.samples.get(si) else { return };
        if s.data.len() < 2 {
            return;
        }
        // the sounding hit is cut short (a drum machine's one voice per sound)
        if self.voices[0].on {
            self.voices[1] = self.voices[0];
        }
        let rate = 2f64.powf(c.semis() as f64 / 12.0) * s.sr as f64 / sr.max(1.0) as f64;
        let out_len = (s.data.len() as f64 / rate) as f32;
        let d = c.decay.clamp(0.0, 1.0);
        let len = if d >= 0.999 { 0.0 } else { out_len * (0.02 + 0.98 * d * d) };
        self.voices[0] = Voice { on: true, sample: si, pos: 0.0, rate, t: 0.0, len, fade: 1.0 };
        if c.ducking {
            self.duck = 1.0;
        }
        self.hits = self.hits.wrapping_add(1);
    }

    /// One output frame: advance the sequencer on clock `clk`, play the voices, run the ducking
    /// envelope. Sets `out` and `gain`.
    #[inline]
    pub fn frame(&mut self, c: &PpCtl, clk: &Clock) {
        let sr = clk.sr;
        if c.playing {
            let pos = (clk.beat - c.start) * 4.0;
            let n = pos.floor() as i64;
            if !self.was_playing || self.start != c.start {
                self.was_playing = true;
                self.start = c.start;
                self.reached = false;
                // Play pressed within the first 16th after the nearest beat: step 1 sounds now;
                // otherwise the pattern comes in at the next step
                self.last_n = if n == 0 { -1 } else { n };
            }
            if n != self.last_n {
                self.last_n = n;
                if n >= 0 {
                    self.reached = true;
                }
                if self.reached && c.mask() & (1 << n.rem_euclid(NSTEPS as i64)) != 0 {
                    self.trigger(c, sr);
                    self.last_hit_beat = clk.beat;
                }
            }
        } else {
            self.was_playing = false;
        }
        // the voices
        let mut y = 0.0f32;
        if let Some(kit) = get() {
            let choke = 1.0 / (CHOKE_SECS * sr).max(1.0);
            for (k, v) in self.voices.iter_mut().enumerate() {
                if !v.on {
                    continue;
                }
                let data = &kit.samples[v.sample].data;
                let i = v.pos as usize;
                if i + 1 >= data.len() {
                    v.on = false;
                    continue;
                }
                let f = (v.pos - i as f64) as f32;
                let mut s = data[i] + (data[i + 1] - data[i]) * f;
                if v.len > 0.0 {
                    // decay: full level for the first half, then a fade to silence at `len`
                    let g = (2.0 * (1.0 - v.t / v.len)).clamp(0.0, 1.0);
                    if g <= 0.0 {
                        v.on = false;
                        continue;
                    }
                    s *= g;
                }
                if k == 1 {
                    v.fade -= choke;
                    if v.fade <= 0.0 {
                        v.on = false;
                        continue;
                    }
                    s *= v.fade;
                }
                y += s;
                v.pos += v.rate;
                v.t += 1.0;
            }
        }
        let vol = c.volume.clamp(0.0, 1.0);
        self.out = y * vol * vol;
        // ducking: the deck's signal lowered at each hit by the volume, back over the release
        if c.ducking {
            self.gain = 1.0 - vol * self.duck;
            let rel = (DUCK_REL_MIN + (DUCK_REL_MAX - DUCK_REL_MIN) * c.decay.clamp(0.0, 1.0)) * sr;
            self.duck = (self.duck - 1.0 / rel.max(1.0)).max(0.0);
        } else {
            self.duck = 0.0;
            self.gain = 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 44100.0;

    fn clk(frame: usize, bpm: f64, beat0: f64) -> Clock {
        Clock { bpm, beat: beat0 + frame as f64 * bpm / 60.0 / SR as f64, sr: SR }
    }

    /// Run `frames` frames from `beat0`; the frames each hit came on, and the output.
    fn run(c: &PpCtl, frames: usize, beat0: f64) -> (Vec<usize>, Vec<f32>, Vec<f32>) {
        load();
        let mut rt = PpRt::new();
        let (mut hits, mut out, mut gain) = (Vec::new(), Vec::new(), Vec::new());
        for n in 0..frames {
            let h = rt.hits;
            rt.frame(c, &clk(n, 120.0, beat0));
            if rt.hits != h {
                hits.push(n);
            }
            out.push(rt.out);
            gain.push(rt.gain);
        }
        (hits, out, gain)
    }

    /// The eight built-in sounds decode: 44.1 kHz mono, the lengths of the chosen files.
    #[test]
    fn the_bundled_808_kit_decodes() {
        let k = load();
        assert_eq!(k.samples.len(), NSAMPLES);
        // data chunk bytes / 2 of kick, clave, snare, clap, closed hat, open hat, shaker, ride
        let want = [66151, 11025, 22051, 88201, 11025, 22051, 11025, 110251];
        for (i, s) in k.samples.iter().enumerate() {
            assert_eq!(s.sr, 44100.0, "{}", SAMPLE_NAMES[i]);
            assert!((s.data.len() as i64 - want[i]).abs() <= 2, "{}: {} frames", SAMPLE_NAMES[i], s.data.len());
            let peak = s.data.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.05 && peak <= 1.0, "{} peak {peak}", SAMPLE_NAMES[i]);
        }
        let total: usize = WAVS.iter().map(|w| w.len()).sum();
        assert!(total < 2 * 1024 * 1024, "kit is {total} bytes");
    }

    /// Each sound's bank: eight patterns sorted by increasing activity, every one different.
    #[test]
    fn factory_patterns_are_sorted_by_activity() {
        for (s, bank) in FACTORY.iter().enumerate() {
            let n: Vec<u32> = bank.iter().map(|m| m.count_ones()).collect();
            assert!(n.windows(2).all(|w| w[0] <= w[1]), "{}: {n:?}", SAMPLE_NAMES[s]);
            for a in 0..NPATTERNS {
                for b in a + 1..NPATTERNS {
                    assert_ne!(bank[a], bank[b], "{} patterns {a} {b}", SAMPLE_NAMES[s]);
                }
            }
        }
        assert_eq!(FACTORY[0][0], 0x1111, "four on the floor");
    }

    /// At 120 BPM four on the floor hits every 22050 frames, the first on the nearest beat after
    /// Play (pressed at beat 3.8: step 1 on beat 4).
    #[test]
    fn four_on_the_floor_hits_on_the_master_clock_beats() {
        let mut c = PpCtl::default();
        c.toggle_play(3.8);
        assert_eq!(c.start, 4.0);
        let (hits, _, _) = run(&c, 22050 * 6, 3.8);
        // beat 4 is 0.2 beats (4410 frames) after the start
        assert!((hits[0] as i64 - 4410).abs() <= 1, "{hits:?}");
        for w in hits.windows(2) {
            assert!((w[1] - w[0]) as i64 - 22050 <= 1 && (w[1] - w[0]) as i64 >= 22049, "{hits:?}");
        }
        assert_eq!(hits.len(), 6);
        // pressed just after a beat: step 1 sounds at once
        let mut c = PpCtl::default();
        c.toggle_play(8.1);
        let (hits, _, _) = run(&c, 22050, 8.1);
        assert_eq!(hits[0], 0);
        // pressed a quarter past (not within the first 16th): the next hit is on the next beat
        let mut c = PpCtl::default();
        c.toggle_play(8.3);
        let (hits, _, _) = run(&c, 22050, 8.3);
        assert_eq!(hits.len(), 1);
        assert!((hits[0] as i64 - 15435).abs() <= 1, "{hits:?}");
    }

    /// The steps follow the pattern on the clock's 16ths (closed hats on the offbeats: the
    /// third 16th of each beat).
    #[test]
    fn steps_fire_on_sixteenths_of_the_pattern() {
        let mut c = PpCtl { sample: 4, pattern: 0, ..Default::default() };
        c.toggle_play(0.0);
        let (hits, _, _) = run(&c, 22050 * 4, 0.0);
        let sixteenth = 22050.0 / 4.0;
        let steps: Vec<usize> = hits.iter().map(|&h| (h as f64 / sixteenth).round() as usize).collect();
        assert_eq!(steps, vec![2, 6, 10, 14]);
        // the trigger plays the closed hat's own sample
        let k = load();
        let (_, out, _) = run(&c, 22050, 0.0);
        let at = hits[0];
        let v = 0.7f32 * 0.7;
        assert!((out[at + 10] - k.samples[4].data[10] * v).abs() < 1e-4);
    }

    /// Frames from the first hit to the last sound of it (stopped after the hit, so the next
    /// one does not cut it).
    fn sound_len(c: &PpCtl) -> usize {
        load();
        let mut c = *c;
        let mut rt = PpRt::new();
        let mut out = Vec::new();
        let mut h = None;
        for n in 0..44100 * 4 {
            rt.frame(&c, &clk(n, 120.0, 0.0));
            if rt.hits > 0 && h.is_none() {
                h = Some(n);
                c.playing = false;
            }
            out.push(rt.out);
        }
        let last = out.iter().rposition(|x| x.abs() > 1e-6).unwrap();
        last + 1 - h.unwrap()
    }

    /// Pitch +12 plays the sample at twice the speed: half as long; -12 twice as long.
    #[test]
    fn pitch_resamples_the_hit() {
        // one hit per bar: the kick's pattern edited down to step 1
        let mut c = PpCtl::default();
        c.steps[0][0] = 1;
        c.toggle_play(0.0);
        let n0 = sound_len(&c);
        c.pitch = 1.0;
        let up = sound_len(&c);
        c.pitch = 0.0;
        let down = sound_len(&c);
        assert!((up as f64 / n0 as f64 - 0.5).abs() < 0.02, "{n0} {up}");
        assert!((down as f64 / n0 as f64 - 2.0).abs() < 0.04, "{n0} {down}");
    }

    /// Decay shortens the tail: lower Decay, less sound after the hit.
    #[test]
    fn decay_shortens_the_tail() {
        let mut c = PpCtl::default();
        c.steps[0][0] = 1;
        c.toggle_play(0.0);
        let full = sound_len(&c);
        c.decay = 0.5;
        let half = sound_len(&c);
        c.decay = 0.0;
        let short = sound_len(&c);
        let n = load().samples[0].data.len();
        assert!(half < n * 27 / 100 && half < full, "{n} {full} {half}");
        assert!(short < n / 40, "{n} {short}");
        assert!(short > 100, "almost instant, not silent: {short}");
    }

    /// Ducking: right after a hit the gain for the deck falls by the volume, and it is back to 1
    /// within the release (200 ms at Decay 0, 500 ms at Decay 1).
    #[test]
    fn ducking_dips_after_each_hit_and_recovers_within_the_release() {
        for (decay, rel) in [(0.0f32, 0.2f32), (1.0, 0.5)] {
            let mut c = PpCtl { ducking: true, volume: 0.8, decay, ..Default::default() };
            c.steps[0][0] = 1;
            c.toggle_play(0.0);
            let (hits, _, gain) = run(&c, 44100, 0.0);
            let h = hits[0];
            assert!(gain[h] < 0.25, "{}", gain[h]);
            let r = (rel * SR) as usize;
            assert!(gain[h + r / 2] < 0.95 && gain[h + r / 2] > 0.3, "half way {}", gain[h + r / 2]);
            assert!((gain[h + r + 2] - 1.0).abs() < 1e-6, "after the release {}", gain[h + r + 2]);
        }
        // off: the deck passes untouched
        let mut c = PpCtl::default();
        c.toggle_play(0.0);
        let (_, _, gain) = run(&c, 22050, 0.0);
        assert!(gain.iter().all(|&g| g == 1.0));
    }

    /// A step clicked on stays with its sound and pattern while the Pattern knob goes back and
    /// forth; the settings line keeps it.
    #[test]
    fn step_edits_are_kept_per_sound_and_pattern() {
        let mut c = PpCtl::default();
        c.set_pattern_knob(3.0 / 7.0);
        assert_eq!(c.pattern, 3);
        let before = c.mask();
        c.toggle_step(1);
        assert_eq!(c.mask(), before ^ 2);
        assert!(c.customized());
        c.set_pattern_knob(1.0);
        assert_eq!(c.mask(), FACTORY[0][7]);
        c.set_pattern_knob(3.0 / 7.0);
        assert_eq!(c.mask(), before ^ 2);
        // another sound's pattern 3 is its own
        c.step_sample(1);
        assert_eq!(c.mask(), FACTORY[1][3]);
        c.step_sample(-1);
        c.step_sample(-1);
        assert_eq!(c.sample, 7);
        let mut c2 = c;
        c2.volume = 0.25;
        c2.ducking = true;
        c2.pitch = 0.75;
        c2.decay = 0.4;
        let back = PpCtl::load_value(&c2.save_value());
        assert_eq!(back, c2.snapshot());
        assert_eq!(back.steps[0][3], before ^ 2);
        // a broken line gives the defaults
        assert_eq!(PpCtl::load_value("garbage"), PpCtl::default());
    }

    /// The play marker follows the clock: step 1 on the start beat, a step per 16th.
    #[test]
    fn play_marker_follows_the_clock() {
        let mut c = PpCtl::default();
        assert_eq!(c.step_at(5.0), None);
        c.toggle_play(4.6);
        assert_eq!(c.step_at(4.9), None);
        assert_eq!(c.step_at(5.0), Some(0));
        assert_eq!(c.step_at(5.26), Some(1));
        assert_eq!(c.step_at(9.0), Some(0));
        c.toggle_play(9.0);
        assert!(!c.playing);
        assert_eq!(c.step_at(9.0), None);
    }

    // ---- the unit in the FX rack and the engine ----

    use crate::engine::Engine;
    use crate::fx::{FxMode, FxRack};

    /// A Pattern Player unit on decks A and B: the sample is added once (on A), the ducking dips
    /// both, and FX On plays no part.
    #[test]
    fn the_unit_plays_once_and_ducks_every_assigned_channel() {
        let mut r = FxRack::new(SR);
        r.set_mode(0, FxMode::PatternPlayer);
        let u = &mut r.units[0];
        assert!(!u.on);
        u.pp.ducking = true;
        u.pp.volume = 1.0;
        u.pp.steps[0][0] = 1;
        r.pp_play(0, 0.0);
        let u = &mut r.units[0];
        u.begin_block([true, true, false, false]);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for n in 0..(0.6 * SR) as usize {
            let c = clk(n, 120.0, 0.0);
            a.push(u.process(0, [0.0; 2], &c)[0]);
            b.push(u.process(1, [0.5; 2], &c)[0]);
        }
        assert_eq!(u.pp_hits(), 1);
        assert!(a.iter().any(|x| x.abs() > 0.1), "the kick on A");
        // B: only its own signal, lowered right after the hit and back after 500 ms (Decay 1)
        assert!(b[10] < 0.05, "{}", b[10]);
        assert!(b[(0.25 * SR) as usize] > 0.2 && b[(0.25 * SR) as usize] < 0.3);
        assert!((b[(0.55 * SR) as usize] - 0.5).abs() < 1e-6);
    }

    /// Through the engine (the clock free-running at 120 BPM, deck A loaded and paused): four
    /// kicks in two seconds; the health log has the switch and the play.
    #[test]
    fn the_engine_plays_the_pattern_on_the_effects_clock() {
        let _ = crate::health::take_events();
        let mut e = Engine::new(SR);
        e.decks[0].load(crate::rt::tests::clicks(10.0, 120.0), Some(0));
        e.decks[0].fx[0] = true;
        e.fx.set_mode(0, FxMode::PatternPlayer);
        let beat = e.fx_clock;
        e.fx.pp_play(0, beat);
        let mut buf = vec![0.0f32; 2 * 441];
        let mut peak = 0.0f32;
        for _ in 0..200 {
            e.render(&mut buf, 2);
            peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
        }
        assert_eq!(e.fx.units[0].pp_hits(), 4);
        assert!(peak > 0.05, "silent: {peak}");
        let ev = crate::health::take_events();
        assert!(ev.iter().any(|(k, d)| k == "fx_mode" && d == "FX unit 1 switched to Pattern Player"), "{ev:?}");
        assert!(ev.iter().any(|(k, d)| k == "pattern_player" && d.starts_with("FX unit 1: play")), "{ev:?}");
        // the unit taken off the deck: silence, nothing more played
        e.decks[0].fx[0] = false;
        for _ in 0..50 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.fx.units[0].pp_hits(), 4);
    }

    /// The X1's FX ON (and the generic FX controls) drive a Pattern Player unit: ON = Play / Stop,
    /// D/W = Volume, knobs = Pattern, Pitch, Decay, buttons = Ducking, Sample prev / next.
    #[test]
    fn generic_fx_controls_drive_a_pattern_player_unit() {
        use crate::x1::{Act, FxAct, FxParam, apply, fx_value};
        let mut e = Engine::new(SR);
        e.fx.set_mode(0, FxMode::PatternPlayer);
        e.fx_clock = 6.7;
        apply(&Act::Fx(FxAct::On { unit: 0 }), &mut e);
        let p = e.fx.units[0].pp;
        assert!(p.playing && !e.fx.units[0].on);
        assert_eq!(p.start, 7.0);
        apply(&Act::Fx(FxAct::Value { unit: 0, param: FxParam::DryWet, v: 0.3 }), &mut e);
        apply(&Act::Fx(FxAct::Value { unit: 0, param: FxParam::Knob(0), v: 1.0 }), &mut e);
        apply(&Act::Fx(FxAct::Value { unit: 0, param: FxParam::Knob(1), v: 0.25 }), &mut e);
        apply(&Act::Fx(FxAct::Button { unit: 0, slot: 0 }), &mut e);
        apply(&Act::Fx(FxAct::Button { unit: 0, slot: 2 }), &mut e);
        let p = e.fx.units[0].pp;
        assert_eq!((p.volume, p.pattern, p.pitch, p.ducking, p.sample), (0.3, 7, 0.25, true, 1));
        assert_eq!(fx_value(&e, 0, FxParam::Knob(0)), 1.0);
        apply(&Act::Fx(FxAct::On { unit: 0 }), &mut e);
        assert!(!e.fx.units[0].pp.playing);
        // unit 2 in Group mode is untouched by all this
        assert_eq!(e.fx.units[1].mode, FxMode::Group);
        apply(&Act::Fx(FxAct::On { unit: 1 }), &mut e);
        assert!(e.fx.units[1].on && !e.fx.units[1].pp.playing);
    }

    /// Settings: the mode, kit, sample, pattern, knobs, ducking, step edits and the snapshot come
    /// back; a file from before the Pattern Player loads as it always did.
    #[test]
    fn pattern_player_settings_round_trip_and_old_files_load() {
        let mut r = FxRack::new(SR);
        r.set_mode(1, FxMode::PatternPlayer);
        let p = &mut r.units[1].pp;
        p.sample = 5;
        p.set_pattern_knob(2.0 / 7.0);
        p.toggle_step(0);
        p.toggle_step(9);
        p.volume = 0.4;
        p.pitch = 0.9;
        p.decay = 0.3;
        p.ducking = true;
        r.save_snapshot(1);
        r.units[1].pp.volume = 0.6;
        r.pp_play(1, 2.2);
        let kv = r.save_kv();
        assert!(kv.iter().any(|(k, v)| k == "fx_unit2" && v.starts_with("I;P;")), "{kv:?}");
        let mut back = FxRack::new(SR);
        for (k, v) in &kv {
            assert!(back.load_kv(k, v), "{k}");
        }
        back.apply_loaded();
        assert_eq!(back.units[1].mode, FxMode::PatternPlayer);
        // Play / Stop is not kept: the unit comes back stopped
        assert_eq!(back.units[1].pp, PpCtl { playing: false, start: 0.0, ..r.units[1].pp });
        assert_eq!(back.units[1].pp.steps[5][2], FACTORY[5][2] ^ 0b10_0000_0001);
        assert_eq!(back.pp_snapshot.unwrap().volume, 0.4);
        // unit 1 (Group, never touched) writes no Pattern Player line
        assert!(!kv.iter().any(|(k, _)| k == "fx_pp1"));
        // the snapshot: Load Snapshot puts it back, and a unit switched to the Pattern Player gets it
        back.units[1].pp.volume = 0.9;
        assert!(back.load_snapshot(1));
        assert_eq!(back.units[1].pp.volume, 0.4);
        back.set_mode(0, FxMode::PatternPlayer);
        assert_eq!((back.units[0].pp.sample, back.units[0].pp.pattern, back.units[0].pp.ducking), (5, 2, true));
        // an old file: Single / Group lines only
        let mut old = FxRack::new(SR);
        for (k, v) in [("fx_units", "4"), ("fx_unit1", "P;S;13,19,1"), ("fx_unit2", "I;G;19,1,13"), ("fx_snap13", "0.1,0.2,0.3,100,0.5")] {
            assert!(old.load_kv(k, v));
        }
        old.apply_loaded();
        assert_eq!((old.units[0].mode, old.units[1].mode), (FxMode::Single, FxMode::Group));
        assert!(old.units.iter().all(|u| u.pp == PpCtl::default()));
        assert!(old.pp_snapshot.is_none());
    }
}
