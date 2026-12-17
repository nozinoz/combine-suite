//! Audio edit (Q-55e): the engine behind the Editor's audio mode. A song is decoded to interleaved stereo; every edit is a splice (frames replaced by other frames),
//! kept in a history so any step can be undone, redone or jumped to. Nothing here touches a music file: the result is written as a new WAV file in the Crate
//! library (see `wav_bytes`), and the cues and grid of the song can follow the edits (`map_ms`).
use crate::mashup::retime;

/// Frames of `old` at `at` are replaced by `new` (both interleaved stereo, in samples).
#[derive(Clone, Debug)]
pub struct Splice {
    pub at: usize,
    pub old: Vec<f32>,
    pub new: Vec<f32>,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Low => "low",
            Level::Medium => "medium",
            Level::High => "high",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    FadeIn { secs: f32, smooth: bool },
    FadeOut { secs: f32, smooth: bool },
    Normalise { peak_db: f32, lufs: f32 },
    Gain { db: f32 },
    Tempo { pct: f32 },
    Pitch { semis: i32 },
    Reverse,
    NoiseReduce { db: f32, sens: Level },
    DeClick { strength: Level },
    SpectralRepair { db: f32 },
}

impl Effect {
    pub fn name(&self) -> &'static str {
        match self {
            Effect::FadeIn { .. } => "Fade in",
            Effect::FadeOut { .. } => "Fade out",
            Effect::Normalise { .. } => "Normalise",
            Effect::Gain { .. } => "Gain",
            Effect::Tempo { .. } => "Tempo",
            Effect::Pitch { .. } => "Pitch",
            Effect::Reverse => "Reverse",
            Effect::NoiseReduce { .. } => "Noise reduction",
            Effect::DeClick { .. } => "De-click",
            Effect::SpectralRepair { .. } => "Spectral repair",
        }
    }
}

pub struct Session {
    pub sr: u32,
    pub data: Vec<f32>,
    pub steps: Vec<Splice>,
    /// steps[..cursor] are applied
    pub cursor: usize,
    /// the step count when the file was last saved as a new file
    pub saved: usize,
    pub clip: Option<Vec<f32>>,
}

impl Session {
    pub fn new(sr: u32, data: Vec<f32>) -> Session {
        Session { sr, data, steps: Vec::new(), cursor: 0, saved: 0, clip: None }
    }

    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.sr as f64
    }

    /// The edits made and not saved as a new file.
    pub fn unsaved(&self) -> usize {
        if self.cursor == self.saved {
            0
        } else {
            self.cursor.max(1)
        }
    }

    fn put(&mut self, at: usize, old_frames: usize, new: Vec<f32>, label: String) {
        let old: Vec<f32> = self.data[at * 2..(at + old_frames) * 2].to_vec();
        self.data.splice(at * 2..(at + old_frames) * 2, new.iter().copied());
        self.steps.truncate(self.cursor);
        if self.saved > self.cursor {
            self.saved = usize::MAX;
        }
        self.steps.push(Splice { at, old, new, label });
        self.cursor = self.steps.len();
    }

    fn clamp(&self, a: usize, b: usize) -> (usize, usize) {
        let n = self.frames();
        let (a, b) = (a.min(n), b.min(n));
        (a.min(b), b)
    }

    pub fn undo(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        let s = &self.steps[self.cursor];
        let (at, n_new) = (s.at, s.new.len());
        let old = s.old.clone();
        self.data.splice(at * 2..at * 2 + n_new, old);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.cursor >= self.steps.len() {
            return false;
        }
        let s = &self.steps[self.cursor];
        let (at, n_old) = (s.at, s.old.len());
        let new = s.new.clone();
        self.data.splice(at * 2..at * 2 + n_old, new);
        self.cursor += 1;
        true
    }

    /// Go back (or forward) to the state after `n` steps.
    pub fn goto(&mut self, n: usize) {
        while self.cursor > n && self.undo() {}
        while self.cursor < n && self.redo() {}
    }

    pub fn copy(&mut self, a: usize, b: usize) {
        let (a, b) = self.clamp(a, b);
        if b > a {
            self.clip = Some(self.data[a * 2..b * 2].to_vec());
        }
    }

    pub fn delete(&mut self, a: usize, b: usize, label: &str) -> bool {
        let (a, b) = self.clamp(a, b);
        if b <= a {
            return false;
        }
        self.put(a, b - a, Vec::new(), label.to_string());
        true
    }

    pub fn cut(&mut self, a: usize, b: usize) -> bool {
        self.copy(a, b);
        self.delete(a, b, &format!("Cut {}-{}", clock(a, self.sr), clock(b, self.sr)))
    }

    /// The clipboard goes in at `at` (before the frame there).
    pub fn paste(&mut self, at: usize) -> bool {
        let Some(c) = self.clip.clone() else { return false };
        let at = at.min(self.frames());
        let label = format!("Paste at {}", clock(at, self.sr));
        self.put(at, 0, c, label);
        true
    }

    /// Keep only the frames from `a` to `b`.
    pub fn trim(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = self.clamp(a, b);
        if b <= a || (a == 0 && b == self.frames()) {
            return false;
        }
        let keep = self.data[a * 2..b * 2].to_vec();
        let n = self.frames();
        let label = format!("Trim to {}-{}", clock(a, self.sr), clock(b, self.sr));
        self.put(0, n, keep, label);
        true
    }

    pub fn silence(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = self.clamp(a, b);
        if b <= a {
            return false;
        }
        let label = format!("Silence {}-{}", clock(a, self.sr), clock(b, self.sr));
        self.put(a, b - a, vec![0.0; (b - a) * 2], label);
        true
    }

    /// The effect on the frames from `a` to `b` (the whole song when `sel` is None), not applied.
    pub fn preview(&self, e: &Effect, sel: Option<(usize, usize)>) -> (usize, usize, Vec<f32>) {
        let (a, b) = sel.map(|(a, b)| self.clamp(a, b)).filter(|(a, b)| b > a).unwrap_or((0, self.frames()));
        (a, b, render(e, &self.data[a * 2..b * 2], self.sr))
    }

    pub fn apply(&mut self, e: &Effect, sel: Option<(usize, usize)>) -> bool {
        let (a, b, new) = self.preview(e, sel);
        if b <= a {
            return false;
        }
        let label = match e {
            Effect::Normalise { peak_db, .. } => format!("Normalise to {peak_db:.1} dB"),
            Effect::Gain { db } => format!("Gain {db:+.1} dB"),
            Effect::Tempo { pct } => format!("Tempo {pct:+.1} %"),
            Effect::Pitch { semis } => format!("Pitch {semis:+} semitones"),
            _ => format!("{} {}-{}", e.name(), clock(a, self.sr), clock(b, self.sr)),
        };
        self.put(a, b - a, new, label);
        true
    }

    /// Where a position in the original (ms) is in the edited song, through the applied steps; a position inside a removed part goes to where it was removed.
    pub fn map_ms(&self, ms: f64) -> f64 {
        let mut f = ms / 1000.0 * self.sr as f64;
        for s in &self.steps[..self.cursor] {
            let (at, o, n) = (s.at as f64, (s.old.len() / 2) as f64, (s.new.len() / 2) as f64);
            if o == n && s.label.starts_with("Silence") {
                continue;
            }
            if f >= at + o {
                f += n - o;
            } else if f > at {
                // inside the part that was replaced: it keeps its place in a part that grew or shrank in proportion, else goes to the cut
                f = if n > 0.0 && o > 0.0 { at + (f - at) * n / o } else { at };
            }
        }
        f / self.sr as f64 * 1000.0
    }
}

/// "1:30" (minutes and seconds) of a frame.
pub fn clock(frame: usize, sr: u32) -> String {
    let s = (frame as f64 / sr as f64).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn smooth(t: f32, smooth_curve: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if smooth_curve {
        t * t * (3.0 - 2.0 * t)
    } else {
        t
    }
}

fn gain_all(d: &[f32], g: f32) -> Vec<f32> {
    d.iter().map(|v| v * g).collect()
}

/// The effect on `d` (interleaved stereo at `sr`).
pub fn render(e: &Effect, d: &[f32], sr: u32) -> Vec<f32> {
    match *e {
        Effect::FadeIn { secs, smooth: sm } => {
            let n = ((secs * sr as f32) as usize).max(1);
            let mut o = d.to_vec();
            for i in 0..(o.len() / 2).min(n) {
                let g = smooth(i as f32 / n as f32, sm);
                o[i * 2] *= g;
                o[i * 2 + 1] *= g;
            }
            o
        }
        Effect::FadeOut { secs, smooth: sm } => {
            let n = ((secs * sr as f32) as usize).max(1);
            let mut o = d.to_vec();
            let f = o.len() / 2;
            for i in 0..f.min(n) {
                let g = smooth(i as f32 / n as f32, sm);
                let at = f - 1 - i;
                o[at * 2] *= g;
                o[at * 2 + 1] *= g;
            }
            o
        }
        Effect::Gain { db } => gain_all(d, 10f32.powf(db / 20.0)),
        Effect::Normalise { peak_db, lufs } => {
            let pk = crate::mashup::peak(d);
            if pk <= 1e-6 {
                return d.to_vec();
            }
            let mut g = 10f32.powf(peak_db / 20.0) / pk;
            // a loudness target (the song brought to it, never past the peak target)
            if let Some(l) = loudness(d, sr) {
                g = g.min(10f32.powf((lufs as f64 - l) as f32 / 20.0));
            }
            gain_all(d, g)
        }
        Effect::Reverse => {
            let mut o = Vec::with_capacity(d.len());
            for i in (0..d.len() / 2).rev() {
                o.push(d[i * 2]);
                o.push(d[i * 2 + 1]);
            }
            o
        }
        Effect::Tempo { pct } => retime(d, 1.0 + pct as f64 / 100.0, 0),
        Effect::Pitch { semis } => retime(d, 1.0, semis),
        Effect::NoiseReduce { db, sens } => per_channel(d, |c| noise_reduce(c, db, sens)),
        Effect::DeClick { strength } => per_channel(d, |c| de_click(c, strength)),
        Effect::SpectralRepair { db } => per_channel(d, |c| spectral_repair(c, db)),
    }
}

fn per_channel(d: &[f32], f: impl Fn(&[f32]) -> Vec<f32>) -> Vec<f32> {
    let n = d.len() / 2;
    let l: Vec<f32> = (0..n).map(|i| d[i * 2]).collect();
    let r: Vec<f32> = (0..n).map(|i| d[i * 2 + 1]).collect();
    let (l, r) = (f(&l), f(&r));
    let m = l.len().min(r.len());
    let mut o = Vec::with_capacity(m * 2);
    for i in 0..m {
        o.push(l[i]);
        o.push(r[i]);
    }
    o
}

// ---- loudness (ITU-R BS.1770: K-weighting, 400 ms blocks, absolute gate -70 LUFS and relative gate -10 LU) ---------------------------------------------------------

struct Bq {
    b: [f64; 3],
    a: [f64; 3],
    z: [f64; 2],
}

impl Bq {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[1] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[2] * y;
        y
    }
}

fn k_filters(sr: f64) -> [Bq; 2] {
    use std::f64::consts::PI;
    // stage 1: the high shelf (+4 dB at 1.68 kHz)
    let (db, f0, q) = (3.999_843_853_973_347, 1_681.974_450_955_533, 0.707_175_236_955_419_6);
    let k = (PI * f0 / sr).tan();
    let vh = 10f64.powf(db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let s1 = Bq { b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], a: [1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] };
    // stage 2: the high pass (38 Hz)
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (PI * f0 / sr).tan();
    let a0 = 1.0 + k / q + k * k;
    let s2 = Bq { b: [1.0, -2.0, 1.0], a: [1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] };
    [s1, s2]
}

/// The integrated loudness of a stereo song in LUFS, None when it is silent.
pub fn loudness(d: &[f32], sr: u32) -> Option<f64> {
    let n = d.len() / 2;
    let block = (sr as f64 * 0.4) as usize;
    if n < block {
        return None;
    }
    let mut chans = [k_filters(sr as f64), k_filters(sr as f64)];
    let mut sq: Vec<[f64; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let mut p = [0.0; 2];
        for c in 0..2 {
            let mut x = d[i * 2 + c] as f64;
            for f in chans[c].iter_mut() {
                x = f.run(x);
            }
            p[c] = x * x;
        }
        sq.push(p);
    }
    // blocks of 400 ms every 100 ms, from running sums
    let hop = (sr as f64 * 0.1) as usize;
    let mut pre = vec![[0.0f64; 2]; n + 1];
    for i in 0..n {
        pre[i + 1] = [pre[i][0] + sq[i][0], pre[i][1] + sq[i][1]];
    }
    let mut blocks: Vec<f64> = Vec::new();
    let mut s = 0;
    while s + block <= n {
        let m = (pre[s + block][0] - pre[s][0] + pre[s + block][1] - pre[s][1]) / block as f64;
        blocks.push(m);
        s += hop;
    }
    let lk = |m: f64| -0.691 + 10.0 * m.max(1e-12).log10();
    let abs: Vec<f64> = blocks.iter().copied().filter(|m| lk(*m) > -70.0).collect();
    if abs.is_empty() {
        return None;
    }
    let mean = abs.iter().sum::<f64>() / abs.len() as f64;
    let rel = lk(mean) - 10.0;
    let kept: Vec<f64> = abs.into_iter().filter(|m| lk(*m) > rel).collect();
    if kept.is_empty() {
        return None;
    }
    Some(lk(kept.iter().sum::<f64>() / kept.len() as f64))
}

// ---- spectral work (a short-time Fourier transform, 2048 frame Hann windows at a quarter hop) -----------------------------------------------------------------------

const N: usize = 2048;
const HOP: usize = N / 4;

pub(crate) fn fft(re: &mut [f32], im: &mut [f32], inverse: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * std::f32::consts::PI / len as f32 * if inverse { 1.0 } else { -1.0 };
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut i = 0;
        while i < n {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (ur, ui) = (re[i + k], im[i + k]);
                let (vr, vi) = (re[i + k + len / 2] * cr - im[i + k + len / 2] * ci, re[i + k + len / 2] * ci + im[i + k + len / 2] * cr);
                re[i + k] = ur + vr;
                im[i + k] = ui + vi;
                re[i + k + len / 2] = ur - vr;
                im[i + k + len / 2] = ui - vi;
                let t = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = t;
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        for v in re.iter_mut().chain(im.iter_mut()) {
            *v /= n as f32;
        }
    }
}

/// `f` gets each frame's spectrum (magnitude and phase as re/im, N/2+1 bins used) and changes it; the result is overlap-added.
pub(crate) fn stft(x: &[f32], mut f: impl FnMut(&mut [f32], &mut [f32], usize)) -> Vec<f32> {
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).collect();
    let mut out = vec![0.0f32; x.len() + N];
    let mut norm = vec![0.0f32; x.len() + N];
    let (mut re, mut im) = (vec![0.0f32; N], vec![0.0f32; N]);
    let mut s = 0;
    let mut idx = 0;
    while s < x.len() {
        for i in 0..N {
            re[i] = x.get(s + i).copied().unwrap_or(0.0) * win[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im, false);
        f(&mut re, &mut im, idx);
        // keep the spectrum real-signal symmetric
        for k in 1..N / 2 {
            re[N - k] = re[k];
            im[N - k] = -im[k];
        }
        fft(&mut re, &mut im, true);
        for i in 0..N {
            out[s + i] += re[i] * win[i];
            norm[s + i] += win[i] * win[i];
        }
        s += HOP;
        idx += 1;
    }
    out.truncate(x.len());
    for (o, n) in out.iter_mut().zip(norm.iter()) {
        if *n > 1e-6 {
            *o /= n;
        }
    }
    out
}

fn mag(re: f32, im: f32) -> f32 {
    (re * re + im * im).sqrt()
}

/// Learn the noise from the quietest tenth of the frames, then lower every bin that is not clearly above it (down to `db`, a negative number).
fn noise_reduce(x: &[f32], db: f32, sens: Level) -> Vec<f32> {
    let floor = 10f32.powf(-db.abs() / 20.0);
    let alpha = match sens {
        Level::Low => 1.0,
        Level::Medium => 1.6,
        Level::High => 2.4,
    };
    // pass 1: frame energies and the profile
    let mut energies: Vec<(f32, usize)> = Vec::new();
    let mut spectra: Vec<Vec<f32>> = Vec::new();
    stft(x, |re, im, i| {
        let m: Vec<f32> = (0..=N / 2).map(|k| mag(re[k], im[k])).collect();
        energies.push((m.iter().map(|v| v * v).sum::<f32>(), i));
        spectra.push(m);
    });
    if spectra.is_empty() {
        return x.to_vec();
    }
    energies.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let q = (energies.len() / 10).max(1);
    let mut noise = vec![0.0f32; N / 2 + 1];
    for (_, i) in energies.iter().take(q) {
        for (k, n) in noise.iter_mut().enumerate() {
            *n += spectra[*i][k] / q as f32;
        }
    }
    drop(spectra);
    stft(x, |re, im, _| {
        for k in 0..=N / 2 {
            let m = mag(re[k], im[k]);
            let g = if m > 1e-9 { (1.0 - alpha * noise[k] / m).max(floor) } else { floor };
            re[k] *= g;
            im[k] *= g;
        }
    })
}

/// Lower, by `db`, every bin that stands far above its neighbours in a frame (a whistle, a beep, a ring).
fn spectral_repair(x: &[f32], db: f32) -> Vec<f32> {
    let g = 10f32.powf(-db.abs() / 20.0);
    stft(x, |re, im, _| {
        let m: Vec<f32> = (0..=N / 2).map(|k| mag(re[k], im[k])).collect();
        for k in 0..=N / 2 {
            let (a, b) = (k.saturating_sub(10), (k + 10).min(N / 2));
            let mut near: Vec<f32> = m[a..=b].to_vec();
            near.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            let med = near[near.len() / 2];
            if m[k] > 5.0 * med.max(1e-6) && m[k] > 1e-3 {
                re[k] *= g;
                im[k] *= g;
            }
        }
    })
}

/// Clicks are single samples (or a few) that jump away from their neighbours far more than the music around them does; they are replaced by a straight line.
fn de_click(x: &[f32], strength: Level) -> Vec<f32> {
    let k = match strength {
        Level::Low => 14.0,
        Level::Medium => 9.0,
        Level::High => 6.0,
    };
    let mut o = x.to_vec();
    let n = x.len();
    if n < 8 {
        return o;
    }
    let d: Vec<f32> = (1..n - 1).map(|i| (x[i] - 0.5 * (x[i - 1] + x[i + 1])).abs()).collect();
    // the music's own roughness: the mean of the second difference around each place
    let win = 512usize;
    let mut i = 1;
    while i < n - 1 {
        let (a, b) = (i.saturating_sub(win), (i + win).min(n - 1));
        let mean = d[a.max(1) - 1..b.min(n - 1) - 1].iter().sum::<f32>() / (b - a).max(1) as f32;
        if d[i - 1] > (k * mean).max(0.03) {
            // the click: this sample and the ones after it that are still off
            let mut j = i;
            while j < n - 2 && j < i + 4 && d[j - 1] > (k * mean * 0.5).max(0.02) {
                j += 1;
            }
            let (l, r) = (i - 1, (j + 1).min(n - 1));
            for p in i..=j.min(n - 2) {
                let t = (p - l) as f32 / (r - l) as f32;
                o[p] = x[l] * (1.0 - t) + x[r] * t;
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    o
}

/// Center frequencies (Hz) for Crate's 10-band Gain & EQ peaking filter bank.
pub const EQ_BAND_FREQS: [f64; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

/// Snap a timestamp `ms` to the nearest zero-crossing frame within `±window_ms` in interleaved stereo `pcm`.
pub fn find_nearest_zc(pcm: &[f32], sr: u32, ms: f64, window_ms: f64) -> f64 {
    let frames = pcm.len() / 2;
    if frames < 2 || sr == 0 || !ms.is_finite() {
        return ms.max(0.0);
    }
    let sr_f = sr as f64;
    let target = ((ms.max(0.0) * sr_f / 1000.0).round() as usize).min(frames - 1);
    let win = ((window_ms.max(0.0) * sr_f / 1000.0).ceil() as usize).max(1);
    let lo = target.saturating_sub(win);
    let hi = (target + win).min(frames - 1);
    let mono = |f: usize| 0.5 * (pcm[f * 2] + pcm[f * 2 + 1]);

    let mut best_zc: Option<(usize, usize)> = None;
    for f in lo..hi {
        let a = mono(f);
        let b = mono(f + 1);
        if a == 0.0 || (a < 0.0 && b >= 0.0) || (a > 0.0 && b <= 0.0) {
            let pick = if a.abs() <= b.abs() { f } else { f + 1 };
            let dist = pick.abs_diff(target);
            if best_zc.is_none_or(|(bd, _)| dist < bd) {
                best_zc = Some((dist, pick));
            }
        }
    }
    let chosen = if let Some((_, f)) = best_zc {
        f
    } else {
        let mut min_abs = f32::MAX;
        let mut min_f = target;
        for f in lo..=hi {
            let v = mono(f).abs();
            if v < min_abs || ((v - min_abs).abs() < 1e-6 && f.abs_diff(target) < min_f.abs_diff(target)) {
                min_abs = v;
                min_f = f;
            }
        }
        min_f
    };
    chosen as f64 * 1000.0 / sr_f
}

/// Apply Gain (dB) + 10-band peaking EQ (`EQ_BAND_FREQS`) to interleaved stereo `data` at `sr`.
pub fn apply_gain_eq_pcm(data: &[f32], sr: u32, gain_db: f32, eq_bands: &[f32; 10]) -> Vec<f32> {
    use combine_engine::clean_dsp::Biquad;
    let sr_f = sr.max(8_000) as f64;
    let gain_lin = if gain_db.abs() > 1e-4 { 10f32.powf(gain_db / 20.0) } else { 1.0 };
    let active: Vec<usize> = (0..10)
        .filter(|&b| eq_bands[b].abs() > 0.05 && EQ_BAND_FREQS[b] < sr_f * 0.49)
        .collect();
    if active.is_empty() && (gain_lin - 1.0).abs() < 1e-5 {
        return data.to_vec();
    }
    let mut fl: Vec<Biquad> = active
        .iter()
        .map(|&b| Biquad::peaking(sr_f, EQ_BAND_FREQS[b], 1.414, eq_bands[b] as f64))
        .collect();
    let mut fr = fl.clone();
    let mut out = Vec::with_capacity(data.len());
    for frame in data.chunks_exact(2) {
        let mut l = (frame[0] * gain_lin) as f64;
        let mut r = (frame[1] * gain_lin) as f64;
        for (idx, bq) in fl.iter_mut().enumerate() {
            l = bq.process(l);
            r = fr[idx].process(r);
        }
        out.push((l as f32).clamp(-1.0, 1.0));
        out.push((r as f32).clamp(-1.0, 1.0));
    }
    out
}

/// Decode `src` read-only, apply Gain + 10-band EQ, and write a new 16-bit WAV copy inside `dest_dir` atomically.
pub fn render_gain_eq_to_copy(
    src: &std::path::Path,
    dest_dir: &std::path::Path,
    gain_db: f32,
    eq_bands: &[f32; 10],
) -> Result<(std::path::PathBuf, f64), String> {
    let dec = combine_wave::decode_file(src, combine_wave::Timeline::Traktor)?;
    let processed = apply_gain_eq_pcm(&dec.data, dec.sr, gain_db, eq_bands);
    let secs = (processed.len() / 2) as f64 / dec.sr.max(1) as f64;
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let mut out_path = dest_dir.join(format!("{stem} (gain-eq).wav"));
    let mut n = 2usize;
    while out_path.exists() {
        out_path = dest_dir.join(format!("{stem} (gain-eq {n}).wav"));
        n += 1;
    }
    if out_path == src {
        return Err("Refused: cannot overwrite source audio file.".into());
    }
    let tmp_path = out_path.with_extension("wav.tmp");
    let bytes = wav_bytes(&processed, dec.sr, 16);
    std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
    if std::fs::metadata(&tmp_path).map_err(|e| e.to_string())?.len() != bytes.len() as u64 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Gain & EQ copy verification failed".into());
    }
    std::fs::rename(&tmp_path, &out_path).map_err(|e| e.to_string())?;
    Ok((out_path, secs))
}

/// One tempo segment used to conform a drifting or variable-grid track onto a steady BPM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyBeatSegment {
    pub start_frame: usize,
    pub end_frame: usize,
    pub source_bpm: f64,
}

/// Builds contiguous frame segments covering `0..total_frames` from a base BPM and optional
/// variable grid markers `(pos_ms, bpm)`.
pub fn steady_beat_segments(
    base_bpm: f64,
    markers: &[(f64, f64)],
    total_frames: usize,
    sr: u32,
) -> Vec<SteadyBeatSegment> {
    if total_frames == 0 {
        return Vec::new();
    }
    let safe_base = base_bpm.clamp(20.0, 400.0);
    let sr_f = sr.max(1) as f64;
    let mut cleaned: Vec<(usize, f64)> = markers
        .iter()
        .filter(|(ms, bpm)| ms.is_finite() && *bpm >= 20.0 && *bpm <= 400.0)
        .map(|(ms, bpm)| {
            let f = ((ms.max(0.0) / 1000.0) * sr_f).round() as usize;
            (f.min(total_frames), *bpm)
        })
        .collect();
    cleaned.sort_by_key(|x| x.0);

    let mut segs = Vec::new();
    let mut cur_start = 0usize;
    let mut cur_bpm = safe_base;
    for (pos, bpm) in cleaned {
        if pos > cur_start {
            segs.push(SteadyBeatSegment {
                start_frame: cur_start,
                end_frame: pos,
                source_bpm: cur_bpm,
            });
            cur_start = pos;
        }
        cur_bpm = bpm;
    }
    if cur_start < total_frames {
        segs.push(SteadyBeatSegment {
            start_frame: cur_start,
            end_frame: total_frames,
            source_bpm: cur_bpm,
        });
    }
    segs
}

/// Pure lossless DSP render that conforms each tempo segment in `data` (interleaved stereo at `sr`)
/// onto a steady `target_bpm` using pitch-preserving WSOLA time-stretching and click-free crossfades.
pub fn render_steady_beat_pcm(
    data: &[f32],
    sr: u32,
    segments: &[SteadyBeatSegment],
    target_bpm: f64,
) -> Vec<f32> {
    let total_frames = data.len() / 2;
    if total_frames == 0 {
        return Vec::new();
    }
    let target = target_bpm.clamp(20.0, 400.0);
    if segments.is_empty() {
        return data.to_vec();
    }
    let xfade_max = ((sr as usize) / 100).clamp(16, 256);
    let mut out: Vec<f32> = Vec::with_capacity(data.len());
    for seg in segments {
        let a = seg.start_frame.min(total_frames);
        let b = seg.end_frame.min(total_frames);
        if b <= a {
            continue;
        }
        let slice = &data[a * 2..b * 2];
        let speed = (target / seg.source_bpm.clamp(20.0, 400.0)).clamp(0.5, 2.0);
        let rendered = if (speed - 1.0).abs() < 1e-4 {
            slice.to_vec()
        } else {
            retime(slice, speed, 0)
        };
        let r_frames = rendered.len() / 2;
        if out.is_empty() {
            out.extend_from_slice(&rendered);
        } else {
            let out_frames = out.len() / 2;
            let xf = xfade_max.min(out_frames).min(r_frames);
            if xf > 0 {
                let tail_start = out_frames - xf;
                for i in 0..xf {
                    let t = (i + 1) as f32 / (xf + 1) as f32;
                    let oi = (tail_start + i) * 2;
                    let ri = i * 2;
                    out[oi] = out[oi] * (1.0 - t) + rendered[ri] * t;
                    out[oi + 1] = out[oi + 1] * (1.0 - t) + rendered[ri + 1] * t;
                }
                out.extend_from_slice(&rendered[xf * 2..]);
            } else {
                out.extend_from_slice(&rendered);
            }
        }
    }
    out
}

/// Decodes `src` read-only, renders a steady-BPM lossless 24-bit WAV copy into `dest_dir` atomically,
/// and returns `(out_path, duration_secs, segment_count)`. Never mutates `src`.
pub fn render_steady_beat_copy(
    src: &std::path::Path,
    dest_dir: &std::path::Path,
    target_bpm: f64,
    base_bpm: f64,
    markers: &[(f64, f64)],
) -> Result<(std::path::PathBuf, f64, usize), String> {
    let dec = combine_wave::decode_file(src, combine_wave::Timeline::Traktor)?;
    let segs = steady_beat_segments(base_bpm, markers, dec.data.len() / 2, dec.sr);
    let seg_count = segs.len();
    let processed = render_steady_beat_pcm(&dec.data, dec.sr, &segs, target_bpm);
    let secs = (processed.len() / 2) as f64 / dec.sr.max(1) as f64;
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let mut out_path = dest_dir.join(format!("{stem} (steady-beat).wav"));
    let mut n = 2usize;
    while out_path.exists() {
        out_path = dest_dir.join(format!("{stem} (steady-beat {n}).wav"));
        n += 1;
    }
    if out_path == src {
        return Err("Refused: cannot overwrite source audio file.".into());
    }
    let tmp_path = out_path.with_extension("wav.tmp");
    let bytes = wav_bytes(&processed, dec.sr, 24);
    std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
    if std::fs::metadata(&tmp_path).map_err(|e| e.to_string())?.len() != bytes.len() as u64 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Steady-Beat copy verification failed".into());
    }
    std::fs::rename(&tmp_path, &out_path).map_err(|e| e.to_string())?;
    Ok((out_path, secs, seg_count))
}

/// 16- or 24-bit stereo WAV bytes at `sr`, with TPDF dither at 16 bit; a song above full scale is turned down to 0.98 first.
pub fn wav_bytes(m: &[f32], sr: u32, bits: u16) -> Vec<u8> {
    let pk = crate::mashup::peak(m);
    let g = if pk > 0.98 { 0.98 / pk } else { 1.0 };
    let bytes = (bits / 8) as usize;
    let frames = m.len() / 2;
    let data_len = (frames * 2 * bytes) as u32;
    let mut o = Vec::with_capacity(44 + data_len as usize);
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + data_len).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&sr.to_le_bytes());
    o.extend_from_slice(&(sr * 2 * bytes as u32).to_le_bytes());
    o.extend_from_slice(&(2 * bytes as u16).to_le_bytes());
    o.extend_from_slice(&bits.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&data_len.to_le_bytes());
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 40) as f32 / (1u64 << 24) as f32
    };
    for v in m {
        if bits == 24 {
            let q = (v * g * 8_388_607.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
            o.extend_from_slice(&q.to_le_bytes()[..3]);
        } else {
            let q = (v * g * 32767.0 + (rnd() - rnd())).round().clamp(-32768.0, 32767.0) as i16;
            o.extend_from_slice(&q.to_le_bytes());
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(sr: u32, secs: f32, hz: f32, amp: f32) -> Vec<f32> {
        (0..(sr as f32 * secs) as usize).flat_map(|i| {
            let v = (i as f32 / sr as f32 * hz * 2.0 * std::f32::consts::PI).sin() * amp;
            [v, v]
        }).collect()
    }

    #[test]
    fn cut_paste_trim_and_silence_edit_and_every_step_undoes_and_redoes() {
        let mut s = Session::new(1000, (0..20).flat_map(|i| [i as f32, i as f32]).collect());
        assert!(s.cut(2, 5));
        assert_eq!(s.frames(), 17);
        assert!(s.paste(10));
        assert_eq!(s.frames(), 20);
        assert_eq!(s.data[10 * 2], 2.0);
        assert!(s.silence(0, 2));
        assert_eq!(s.data[0], 0.0);
        let after = s.data.clone();
        assert!(s.trim(4, 8));
        assert_eq!(s.frames(), 4);
        s.goto(0);
        assert_eq!(s.frames(), 20);
        assert_eq!(s.data[2 * 2], 2.0, "back at the start");
        s.goto(3);
        assert_eq!(s.data, after);
        assert_eq!(s.steps.len(), 4);
        // a new edit after going back drops the steps that were undone
        assert!(s.undo());
        assert!(s.delete(0, 1, "Delete"));
        assert_eq!(s.steps.len(), 3);
        assert_eq!(s.unsaved(), 3);
    }

    #[test]
    fn a_position_follows_the_cuts_and_pastes_before_it() {
        let mut s = Session::new(1000, vec![0.5; 2000]);
        s.cut(100, 200);
        assert!((s.map_ms(500.0) - 400.0).abs() < 1e-6);
        assert!((s.map_ms(150.0) - 100.0).abs() < 1e-6, "inside the cut goes to the cut");
        assert!((s.map_ms(50.0) - 50.0).abs() < 1e-6);
        s.paste(0);
        assert!((s.map_ms(500.0) - 500.0).abs() < 1e-6);
    }

    #[test]
    fn fades_gain_normalise_and_reverse_do_what_they_say() {
        let sr = 1000;
        let d = vec![0.5f32; 2000];
        let fi = render(&Effect::FadeIn { secs: 0.5, smooth: false }, &d, sr);
        assert_eq!(fi[0], 0.0);
        assert!((fi[500 * 2] - 0.5).abs() < 1e-6 && fi.len() == d.len());
        let fo = render(&Effect::FadeOut { secs: 0.5, smooth: true }, &d, sr);
        assert_eq!(fo[fo.len() - 1], 0.0);
        let g = render(&Effect::Gain { db: 6.0 }, &d, sr);
        assert!((g[0] - 0.5 * 1.995_262).abs() < 1e-4);
        let t = tone(8000, 1.0, 440.0, 0.25);
        let n = render(&Effect::Normalise { peak_db: -1.0, lufs: 0.0 }, &t, 8000);
        assert!((crate::mashup::peak(&n) - 10f32.powf(-1.0 / 20.0)).abs() < 1e-3);
        let r = render(&Effect::Reverse, &[1.0, 1.0, 2.0, 2.0, 3.0, 3.0], sr);
        assert_eq!(r, vec![3.0, 3.0, 2.0, 2.0, 1.0, 1.0]);
    }

    #[test]
    fn tempo_changes_the_length_and_pitch_does_not() {
        let t = tone(44100, 2.0, 220.0, 0.3);
        let faster = render(&Effect::Tempo { pct: 10.0 }, &t, 44100);
        assert!((faster.len() as f64 / t.len() as f64 - 1.0 / 1.1).abs() < 0.02, "{}", faster.len() as f64 / t.len() as f64);
        let up = render(&Effect::Pitch { semis: 2 }, &t, 44100);
        assert!((up.len() as f64 / t.len() as f64 - 1.0).abs() < 0.02);
    }

    #[test]
    fn a_louder_song_measures_louder_in_lufs() {
        let a = loudness(&tone(48000, 2.0, 1000.0, 0.1), 48000).unwrap();
        let b = loudness(&tone(48000, 2.0, 1000.0, 0.2), 48000).unwrap();
        assert!((b - a - 6.02).abs() < 0.2, "{a} {b}");
        assert!(loudness(&vec![0.0; 200_000], 48000).is_none());
    }

    #[test]
    fn noise_reduction_lowers_a_steady_hiss_and_declick_removes_a_spike() {
        let sr = 22050;
        let mut s = 12345u32;
        let mut rnd = || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        // a quiet hiss, then a tone on top of it
        let mut x: Vec<f32> = (0..sr as usize * 2).map(|_| rnd() * 0.05).collect();
        for (i, v) in x.iter_mut().enumerate().skip(sr as usize) {
            *v += (i as f32 / sr as f32 * 1000.0 * 2.0 * std::f32::consts::PI).sin() * 0.4;
        }
        let rms = |v: &[f32]| (v.iter().map(|a| a * a).sum::<f32>() / v.len() as f32).sqrt();
        let y = noise_reduce(&x, -18.0, Level::Medium);
        assert!(rms(&y[2000..sr as usize - 2000]) < rms(&x[2000..sr as usize - 2000]) * 0.7, "the hiss is lower");
        assert!(rms(&y[sr as usize + 2000..2 * sr as usize - 2000]) > 0.2, "the tone is kept");
        let mut c: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        c[2000] = 0.95;
        let fixed = de_click(&c, Level::Medium);
        assert!((fixed[2000] - (i2(&c, 1999) + i2(&c, 2001)) / 2.0).abs() < 0.05, "{}", fixed[2000]);
    }

    fn i2(c: &[f32], i: usize) -> f32 {
        c[i]
    }

    #[test]
    fn a_wav_has_the_right_header_and_size() {
        let w = wav_bytes(&[0.0, 0.5, -0.5, 0.25], 44100, 16);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(w.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes([w[24], w[25], w[26], w[27]]), 44100);
        let w24 = wav_bytes(&[0.0, 0.5], 48000, 24);
        assert_eq!(w24.len(), 44 + 6);
    }
}

/// EDT-088: the song's spectrum in 44 bars from 0 Hz to half the sample rate (the Format tab's "Before and after"). `d` is interleaved stereo; the bars are 0..1
/// (the level of each band in dB, 80 dB below the loudest band at 0). About 150 windows spread over the whole song are averaged.
pub fn spectrum44(d: &[f32]) -> Vec<f32> {
    const W: usize = 2048;
    let frames = d.len() / 2;
    if frames < W {
        return vec![0.0; 44];
    }
    let win: Vec<f32> = (0..W).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / W as f32).cos()).collect();
    let n_win = 150usize.min(frames / W).max(1);
    let mut acc = vec![0f64; W / 2];
    for k in 0..n_win {
        let start = if n_win == 1 { 0 } else { k * (frames - W) / (n_win - 1) };
        let mut re: Vec<f32> = (0..W).map(|i| 0.5 * (d[(start + i) * 2] + d[(start + i) * 2 + 1]) * win[i]).collect();
        let mut im = vec![0f32; W];
        fft(&mut re, &mut im, false);
        for b in 0..W / 2 {
            acc[b] += (re[b] * re[b] + im[b] * im[b]) as f64;
        }
    }
    let per = (W / 2) / 44;
    let bands: Vec<f64> = (0..44).map(|i| acc[i * per..(i + 1) * per].iter().sum::<f64>() / (per * n_win) as f64).collect();
    let top = bands.iter().cloned().fold(1e-20f64, f64::max);
    bands.iter().map(|p| ((10.0 * (p.max(1e-20) / top).log10() + 80.0) / 80.0).clamp(0.0, 1.0) as f32).collect()
}

/// EDT-028: the song's frequency over time for the Editor's Spectral view. One column every `SPEC_HOP` frames, 16 bands from 100 Hz (index 0) to 20 kHz
/// (index 15), spaced by octaves, each 0..255 (level in dB, 70 dB range below a full-scale tone). `d` is interleaved stereo at `sr`.
pub const SPEC_HOP: usize = 1024;
pub fn spectrogram16(sr: u32, d: &[f32]) -> Vec<[u8; 16]> {
    const W: usize = 2048;
    let frames = d.len() / 2;
    if frames < W {
        return Vec::new();
    }
    let win: Vec<f32> = (0..W).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / W as f32).cos()).collect();
    let nyq = (sr as f32 / 2.0).min(20_000.0);
    // band edges in bins, log spaced from 100 Hz to the top
    let bin_hz = sr as f32 / W as f32;
    let edge = |i: usize| -> f32 { 100.0 * (nyq / 100.0).powf(i as f32 / 16.0) / bin_hz };
    let mut out = Vec::with_capacity(frames / SPEC_HOP);
    let (mut re, mut im) = (vec![0f32; W], vec![0f32; W]);
    let mut s = 0;
    while s + W <= frames {
        for i in 0..W {
            re[i] = 0.5 * (d[(s + i) * 2] + d[(s + i) * 2 + 1]) * win[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im, false);
        let mut col = [0u8; 16];
        for (b, c) in col.iter_mut().enumerate() {
            let (a, z) = (edge(b), edge(b + 1));
            let (lo, hi) = (a.floor() as usize, (z.ceil() as usize).min(W / 2 - 1));
            let hi = hi.max(lo + 1).min(W / 2 - 1);
            let mut acc = 0f32;
            for k in lo..=hi {
                acc = acc.max((re[k] * re[k] + im[k] * im[k]).sqrt());
            }
            // a full-scale sine gives a peak near W/4 with this window
            let db = 20.0 * (acc / (W as f32 / 4.0)).max(1e-9).log10();
            *c = (((db + 70.0) / 70.0).clamp(0.0, 1.0) * 255.0) as u8;
        }
        out.push(col);
        s += SPEC_HOP;
    }
    out
}

#[cfg(test)]
mod spectrogram_tests {
    use super::*;

    #[test]
    fn edt_028_a_tone_lights_its_own_band_in_every_column() {
        let sr = 44_100u32;
        let d: Vec<f32> = (0..sr as usize * 2).flat_map(|i| { let v = 0.5 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / sr as f32).sin(); [v, v] }).collect();
        let g = spectrogram16(sr, &d);
        assert!(g.len() > 50);
        // 1 kHz is one decade above 100 Hz: band 16 * ln(10) / ln(200) = about 6.9, so band 6
        let c = g[10];
        let top = (0..16).max_by_key(|&b| c[b]).unwrap();
        assert!(top == 6 || top == 7, "the loudest band was {top}");
        assert!(c[top] > c[0] + 80 && c[top] > c[15] + 80);
    }
}

#[cfg(test)]
mod spectrum_tests {
    use super::*;

    #[test]
    fn edt_088_a_tone_makes_its_own_bar_the_tallest() {
        // 5 kHz at 44.1 kHz: band width is 22050 / 44 = 501 Hz, so bar 9
        let d: Vec<f32> = (0..44100).flat_map(|i| { let v = (2.0 * std::f32::consts::PI * 5000.0 * i as f32 / 44100.0).sin() * 0.5; [v, v] }).collect();
        let s = spectrum44(&d);
        assert_eq!(s.len(), 44);
        let tallest = s.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap().0;
        assert!((tallest as i32 - 9).abs() <= 1, "bar {tallest}");
        assert!(s[30] < 0.5);
    }

    #[test]
    fn find_nearest_zc_snaps_to_closest_zero_crossing() {
        let sr = 1000u32;
        // Signal crosses zero from negative to positive between frame 10 (-0.5) and 11 (+0.5)
        let mut pcm = vec![0.5f32; 40];
        for f in 5..=10 {
            pcm[f * 2] = -0.5;
            pcm[f * 2 + 1] = -0.5;
        }
        let snapped_ms = find_nearest_zc(&pcm, sr, 9.0, 5.0);
        // Crossing is between frame 10 and 11 (10 or 11 ms) vs crossing at frame 4->5 (4/5 ms)
        assert!((snapped_ms - 10.0).abs() <= 1.1, "expected snap near 10..11 ms, got {snapped_ms}");
    }

    #[test]
    fn apply_gain_eq_and_copy_renderer_keep_source_untouched() {
        let sr = 44100u32;
        let frames = 4410usize;
        let pcm: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.2 * (std::f32::consts::TAU * 1000.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        let rms = |v: &[f32]| (v.iter().skip(frames).map(|x| x * x).sum::<f32>() / (v.len() - frames) as f32).sqrt();

        let mut boost_eq = [0.0f32; 10];
        boost_eq[5] = 6.0; // 1 kHz peaking band +6 dB
        let boosted = apply_gain_eq_pcm(&pcm, sr, 0.0, &boost_eq);
        let mut cut_eq = [0.0f32; 10];
        cut_eq[5] = -12.0; // 1 kHz peaking band -12 dB
        let cut = apply_gain_eq_pcm(&pcm, sr, 0.0, &cut_eq);
        assert!(rms(&boosted) > rms(&pcm) * 1.5, "1 kHz boost should raise RMS");
        assert!(rms(&cut) < rms(&pcm) * 0.4, "1 kHz cut should lower RMS");

        let root = std::env::temp_dir().join(format!("crate-gain-eq-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("src_track.wav");
        let edited = root.join("Edited");
        let src_bytes = wav_bytes(&pcm, sr, 16);
        std::fs::write(&src, &src_bytes).unwrap();

        let (out_path, secs) = render_gain_eq_to_copy(&src, &edited, 3.0, &boost_eq).unwrap();
        assert!(out_path.is_file());
        assert!(out_path.file_name().unwrap().to_str().unwrap().contains("(gain-eq)"));
        assert!((secs - 0.1).abs() < 0.01);
        assert_eq!(std::fs::read(&src).unwrap(), src_bytes, "source WAV must remain untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn steady_beat_segments_and_copy_render_conform_tempo_without_mutating_source() {
        let sr = 44100u32;
        let frames = sr as usize * 2; // 2 seconds total
        let pcm: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.25 * (std::f32::consts::TAU * 220.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();

        // First half at 100 BPM, second half drifted to 150 BPM -> target 125 BPM
        let segs = steady_beat_segments(100.0, &[(1000.0, 150.0)], frames, sr);
        assert_eq!(segs.len(), 2);
        assert_eq!((segs[0].start_frame, segs[0].end_frame), (0, 44100));
        assert_eq!((segs[1].start_frame, segs[1].end_frame), (44100, 88200));

        // 1s @ 100 BPM -> 125 BPM is 0.80s; 1s @ 150 BPM -> 125 BPM is 1.20s => ~2.00s total
        let conformed = render_steady_beat_pcm(&pcm, sr, &segs, 125.0);
        let out_secs = (conformed.len() / 2) as f64 / sr as f64;
        assert!((out_secs - 2.0).abs() < 0.08, "expected ~2.0s conformed audio, got {out_secs}");

        // Non-destructive file render writes lossless 24-bit WAV copy into dest_dir and leaves src untouched
        let root = std::env::temp_dir().join(format!("crate-steady-beat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("live_drummer.wav");
        let edits_dir = root.join("Edits");
        let src_bytes = wav_bytes(&pcm, sr, 16);
        std::fs::write(&src, &src_bytes).unwrap();

        let (out_path, secs, seg_count) =
            render_steady_beat_copy(&src, &edits_dir, 125.0, 100.0, &[(1000.0, 150.0)]).unwrap();
        assert_eq!(seg_count, 2);
        assert!(out_path.is_file());
        assert!(out_path.starts_with(&edits_dir));
        assert!(out_path.file_name().unwrap().to_str().unwrap().contains("(steady-beat)"));
        assert!((secs - 2.0).abs() < 0.08);
        assert_eq!(std::fs::read(&src).unwrap(), src_bytes, "source WAV must never be mutated");
        let _ = std::fs::remove_dir_all(&root);
    }
}
