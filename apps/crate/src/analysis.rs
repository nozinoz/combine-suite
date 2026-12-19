//! Background analysis: tempo, key and a waveform overview for every song the library holds no overview for. No DSP of its own: the envelope,
//! tempo search and key are Harvesta's (`track.rs` analyse_with / detect / detect_key, copied as they are; the fine grid is `autogrid.rs`, copied), the
//! overview is `combine_wave::overview`. One song at a time, on a low-priority thread, paused while Harvesta is live (the top-bar pill). Results go into
//! the library: `record.bpm` and `key_index` (and `key_text`) only where the song has none (an import's or a tag's value is never replaced), and an
//! `analysis` row per kind (tempo, key, waveform_overview: 90 bars 0-255 as comma text). Music files are only read.
use combine_library::{LibraryHandle, Progress, Role};
use rusqlite::{params, Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

const OH: usize = 512;
const AUTO_RANGE: (f64, f64) = (55.0, 240.0);
const AUTO_BASE: (f64, f64) = (85.0, 170.0);
const AUTO_CENTRE: f64 = 125.0;
const AUTO_WIDTH: f64 = 0.45;
pub const BARS: usize = 90;
pub const ALGORITHM: &str = "harvesta-analysis-1";

fn auto_weight(bpm: f64) -> f64 {
    let o = (bpm / AUTO_CENTRE).log2() / AUTO_WIDTH;
    (-0.5 * o * o).exp()
}

/// The onset envelope of Harvesta's `analyse_with` (hop 512 frames) on interleaved stereo `data`.
fn tempo_env(data: &[f32], sr: u32) -> Vec<f32> {
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * 200.0 / sr as f32).exp();
    let frames = data.len() / 2;
    let mut lp1 = 0.0f32;
    let mut env = Vec::with_capacity(frames / OH + 1);
    let mut acc = 0.0f32;
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1 += a_lo * (x - lp1);
        acc += lp1 * lp1 + 0.25 * x * x;
        if (i + 1) % OH == 0 {
            env.push(acc.sqrt());
            acc = 0.0;
        }
    }
    env
}

fn tempo_odf(env: &[f32]) -> Vec<f32> {
    let mut odf: Vec<f32> = vec![0.0; env.len()];
    for i in 1..env.len() {
        odf[i] = (env[i] - env[i - 1]).max(0.0);
    }
    let mean = odf.iter().sum::<f32>() / odf.len().max(1) as f32;
    for v in odf.iter_mut() {
        *v -= mean;
    }
    odf
}

/// Tempo (Harvesta's Automatic range), first beat (frames) and key of a song, as Harvesta's `detect` finds them.
pub fn detect(data: &[f32], sr: u32) -> (f64, f64, Option<u8>) {
    let env = tempo_env(data, sr);
    let odf = tempo_odf(&env);
    let fps = sr as f64 / OH as f64;
    let ac = |lag: f64| -> f64 {
        let l0 = lag.floor() as usize;
        let fr = (lag - l0 as f64) as f32;
        if l0 + 1 >= odf.len() {
            return 0.0;
        }
        let mut s = 0.0f64;
        for i in 0..odf.len() - l0 - 1 {
            let b = odf[i + l0] * (1.0 - fr) + odf[i + l0 + 1] * fr;
            s += (odf[i] * b) as f64;
        }
        s
    };
    let comb = |b: f64| {
        let lag = 60.0 * fps / b;
        ac(lag) + ac(lag * 2.0) + ac(lag * 4.0) + ac(lag * 8.0) + ac(lag * 16.0)
    };
    let (mut best_bpm, mut best) = (120.0, f64::MIN);
    let mut bpm = AUTO_BASE.0;
    while bpm <= AUTO_BASE.1 {
        let s = comb(bpm);
        if s > best {
            best = s;
            best_bpm = bpm;
        }
        bpm += 0.05;
    }
    let base = best_bpm;
    let mut pick = (base, f64::MIN);
    for m in [0.5, 1.0, 2.0] {
        let c = base * m;
        if c < AUTO_RANGE.0 || c > AUTO_RANGE.1 {
            continue;
        }
        let (mut b, mut top, mut at) = (c * 0.99, f64::MIN, c);
        while b <= c * 1.01 {
            let v = comb(b);
            if v > top {
                top = v;
                at = b;
            }
            b += 0.05;
        }
        let w = top.max(0.0) * auto_weight(at);
        if w > pick.1 {
            pick = (at, w);
        }
    }
    let (bpm, first) = crate::autogrid::fit_grid(&crate::autogrid::onset_function(data, sr), sr, pick.0);
    (bpm, first, detect_key(data, sr))
}

/// Chromagram from Goertzel filters on notes C2..B6 (`[f64; 12]`, normalized to unit L1 sum).
pub fn chromagram(data: &[f32], sr: u32) -> Option<[f64; 12]> {
    let frames = data.len() / 2;
    const N: usize = 8192;
    if frames < N * 2 || sr == 0 {
        return None;
    }
    let count = 60usize.min(frames / N);
    let stride = (frames - N) / count.max(1);
    let mut chroma = [0.0f64; 12];
    let notes: Vec<(usize, f32)> = (36..96)
        .map(|m| {
            (
                m % 12,
                2.0 * (2.0 * std::f32::consts::PI * 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0) / sr as f32).cos(),
            )
        })
        .collect();
    let mut buf = vec![0.0f32; N];
    for k in 0..count {
        let start = k * stride;
        for i in 0..N {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos();
            buf[i] = 0.5 * (data[(start + i) * 2] + data[(start + i) * 2 + 1]) * w;
        }
        let mut frame = [0.0f64; 12];
        for &(pc, coef) in &notes {
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for &x in &buf {
                let s0 = x + coef * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let p = (s1 * s1 + s2 * s2 - coef * s1 * s2).max(0.0) as f64;
            frame[pc] += p.sqrt();
        }
        let tot: f64 = frame.iter().sum();
        if tot > 1e-9 {
            for c in 0..12 {
                chroma[c] += frame[c] / tot;
            }
        }
    }
    let sum = chroma.iter().sum::<f64>();
    if sum < 1e-9 {
        return None;
    }
    for c in &mut chroma {
        *c /= sum;
    }
    Some(chroma)
}

/// Normalized 4-band spectral energy profile `[sub <150Hz, low-mid 150..450Hz, vocal-mid 450..3500Hz, air >3500Hz]`
/// using cascaded 2nd-order (12 dB/oct) crossovers.
pub fn band_energies(data: &[f32], sr: u32) -> [f32; 4] {
    let frames = data.len() / 2;
    if frames == 0 || sr == 0 {
        return [0.0; 4];
    }
    let sr_f = sr as f32;
    let alpha = |fc: f32| 1.0 - (-2.0 * std::f32::consts::PI * fc.min(sr_f * 0.45) / sr_f).exp();
    let (a1, a2, a3) = (alpha(150.0), alpha(450.0), alpha(3500.0));
    let (mut lp1a, mut lp1b) = (0.0f32, 0.0f32);
    let (mut lp2a, mut lp2b) = (0.0f32, 0.0f32);
    let (mut lp3a, mut lp3b) = (0.0f32, 0.0f32);
    let mut sq = [0.0f64; 4];
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1a += a1 * (x - lp1a);
        lp1b += a1 * (lp1a - lp1b);
        lp2a += a2 * (x - lp2a);
        lp2b += a2 * (lp2a - lp2b);
        lp3a += a3 * (x - lp3a);
        lp3b += a3 * (lp3a - lp3b);
        let sub = lp1b;
        let low_mid = lp2b - lp1b;
        let vocal_mid = lp3b - lp2b;
        let air = x - lp3b;
        sq[0] += (sub * sub) as f64;
        sq[1] += (low_mid * low_mid) as f64;
        sq[2] += (vocal_mid * vocal_mid) as f64;
        sq[3] += (air * air) as f64;
    }
    let rms = sq.map(|s| (s / frames as f64).sqrt() as f32);
    let tot = rms.iter().sum::<f32>();
    if tot <= 1e-7 {
        return [0.0; 4];
    }
    rms.map(|v| v / tot)
}

/// Evaluates cross-stem harmonic consonance and semitone-clash dissonance `(consonance 0..1, clash 0..1)`
/// after shifting `chroma_a` by `shift_semitones` relative to `chroma_b`.
pub fn harmonic_clash(chroma_a: &[f64; 12], chroma_b: &[f64; 12], shift_semitones: i32) -> (f64, f64) {
    let shift = shift_semitones.rem_euclid(12) as usize;
    let mut rot_a = [0.0f64; 12];
    let mut sharp_b = [0.0f64; 12];
    for i in 0..12 {
        // 4th-power weighting suppresses Goertzel window sidelobe leakage at low bass frequencies.
        let va = chroma_a[i] * chroma_a[i];
        let vb = chroma_b[i] * chroma_b[i];
        rot_a[(i + shift) % 12] = va * va;
        sharp_b[i] = vb * vb;
    }
    let norm_a = rot_a.iter().map(|v| v * v).sum::<f64>().sqrt();
    let norm_b = sharp_b.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norm_a <= 1e-12 || norm_b <= 1e-12 {
        return (0.5, 0.0);
    }
    let dot: f64 = rot_a.iter().zip(sharp_b.iter()).map(|(a, b)| a * b).sum();
    let consonance = (dot / (norm_a * norm_b)).clamp(0.0, 1.0);

    let sum_a: f64 = rot_a.iter().sum::<f64>().max(1e-12);
    let sum_b: f64 = sharp_b.iter().sum::<f64>().max(1e-12);
    let mut raw_clash = 0.0f64;
    for i in 0..12 {
        let pa = rot_a[i] / sum_a;
        let semi_neighbors = (sharp_b[(i + 1) % 12] + sharp_b[(i + 11) % 12]) / sum_b;
        let tritone = sharp_b[(i + 6) % 12] / sum_b;
        raw_clash += pa * (semi_neighbors * 1.15 + tritone * 0.45);
    }
    let clash = ((raw_clash - 0.04) / 0.45 * (1.0 - 0.45 * consonance)).clamp(0.0, 1.0);
    (consonance, clash)
}

/// Chromagram from Goertzel filters on notes C2..B6 matched against the Krumhansl profiles (Harvesta's `detect_key`): 0-11 major C..B, 12-23 minor.
pub fn detect_key(data: &[f32], sr: u32) -> Option<u8> {
    let chroma = chromagram(data, sr)?;
    const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |prof: &[f64; 12], root: usize| -> f64 {
        let mx = chroma.iter().sum::<f64>() / 12.0;
        let my = prof.iter().sum::<f64>() / 12.0;
        let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let x = chroma[(i + root) % 12] - mx;
            let y = prof[i] - my;
            sxy += x * y;
            sxx += x * x;
            syy += y * y;
        }
        sxy / (sxx * syy).sqrt().max(1e-12)
    };
    let mut best = (f64::MIN, 0u8);
    for root in 0..12 {
        let a = corr(&MAJOR, root);
        if a > best.0 {
            best = (a, root as u8);
        }
        let b = corr(&MINOR, root);
        if b > best.0 {
            best = (b, 12 + root as u8);
        }
    }
    Some(best.1)
}

/// The key as Camelot text ("8A" = A minor, "8B" = C major), the form the library's key column reads.
pub fn camelot(k: u8) -> &'static str {
    const T: [&str; 24] = [
        "8B", "3B", "10B", "5B", "12B", "7B", "2B", "9B", "4B", "11B", "6B", "1B", "5A", "12A", "7A", "2A", "9A", "4A", "11A", "6A", "1A", "8A", "3A", "10A",
    ];
    T[(k as usize).min(23)]
}

/// The overview folded to `BARS` bars (0-255): the loudest sample of each stretch, scaled to the loudest stretch.
pub fn bars(wave: &[[f32; 6]]) -> Vec<u8> {
    if wave.is_empty() {
        return vec![0; BARS];
    }
    let per = wave.len() as f64 / BARS as f64;
    let raw: Vec<f32> = (0..BARS)
        .map(|b| {
            let (a, z) = ((b as f64 * per) as usize, (((b + 1) as f64 * per) as usize).max((b as f64 * per) as usize + 1).min(wave.len()));
            wave[a.min(wave.len() - 1)..z.max(a.min(wave.len() - 1) + 1).min(wave.len())].iter().map(|w| w[5]).fold(0.0f32, f32::max)
        })
        .collect();
    let top = raw.iter().cloned().fold(0.0f32, f32::max).max(1e-9);
    raw.iter().map(|v| (v / top * 255.0).round() as u8).collect()
}

pub fn bars_text(b: &[u8]) -> String {
    b.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
}

pub fn parse_bars(s: &str) -> Vec<u8> {
    s.split(',').filter_map(|v| v.trim().parse().ok()).collect()
}

// ---- Automated Phrase Structure Detection (Intro, Build, Drop, Breakdown, Outro) ------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhraseKind {
    Intro,
    Build,
    Drop,
    Breakdown,
    Outro,
}

impl PhraseKind {
    pub const fn label(self) -> &'static str {
        match self {
            PhraseKind::Intro => "Intro",
            PhraseKind::Build => "Build",
            PhraseKind::Drop => "Drop",
            PhraseKind::Breakdown => "Breakdown",
            PhraseKind::Outro => "Outro",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            PhraseKind::Intro => "IN",
            PhraseKind::Build => "BLD",
            PhraseKind::Drop => "DRP",
            PhraseKind::Breakdown => "BRK",
            PhraseKind::Outro => "OUT",
        }
    }

    /// Cue flag colour (`0xRRGGBB`) aligned with Crate phrase colours.
    pub const fn cue_colour(self) -> i64 {
        match self {
            PhraseKind::Intro => 0x4E7AA8,
            PhraseKind::Build => 0xC98D3A,
            PhraseKind::Drop => 0xD95656,
            PhraseKind::Breakdown => 0x8867C4,
            PhraseKind::Outro => 0x5B6270,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "intro" => Some(PhraseKind::Intro),
            "build" => Some(PhraseKind::Build),
            "drop" => Some(PhraseKind::Drop),
            "breakdown" => Some(PhraseKind::Breakdown),
            "outro" => Some(PhraseKind::Outro),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhraseMarker {
    pub kind: PhraseKind,
    pub start_ms: f64,
    pub end_ms: f64,
    pub confidence: f32,
}

#[derive(Clone, Copy)]
struct ContourBin {
    rms: f32,
    low: f32,
    mid_hi: f32,
}

fn snap_phrase_boundary(ms: f64, bpm: Option<f64>, first_ms: Option<f64>, secs_ms: f64) -> f64 {
    let clamped = ms.clamp(0.0, secs_ms);
    let Some(b) = bpm.filter(|v| *v >= 40.0 && *v <= 240.0) else {
        return clamped;
    };
    let beat_ms = 60_000.0 / b;
    let phrase_ms = beat_ms * 16.0; // 4-bar phrase boundary
    let anchor = first_ms.unwrap_or(0.0).clamp(0.0, secs_ms * 0.25);
    let steps = ((clamped - anchor) / phrase_ms).round();
    (anchor + steps * phrase_ms).clamp(0.0, secs_ms)
}

fn detect_phrase_contour(
    bins: &[ContourBin],
    secs_ms: f64,
    bpm: Option<f64>,
    first_ms: Option<f64>,
) -> Vec<PhraseMarker> {
    if secs_ms <= 2000.0 || bins.len() < 8 {
        return Vec::new();
    }
    let n = bins.len();
    let idx_to_ms = |idx: usize| (idx as f64 / n as f64) * secs_ms;

    // Smooth energy & bass curves with a 3-bin window
    let smooth = |extract: fn(&ContourBin) -> f32| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let a = i.saturating_sub(1);
                let b = (i + 2).min(n);
                let s: f32 = bins[a..b].iter().map(extract).sum();
                s / (b - a) as f32
            })
            .collect()
    };
    let rms = smooth(|b| b.rms);
    let low = smooth(|b| b.low);
    let mid_hi = smooth(|b| b.mid_hi);

    let peak_rms = rms.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    let peak_low = low.iter().cloned().fold(0.0f32, f32::max).max(1e-6);

    // 1) Drop: strongest sustained energy + bass surge transition in 20%..68% of the track
    let drop_lo = ((n as f64 * 0.20) as usize).max(2);
    let drop_hi = ((n as f64 * 0.68) as usize).clamp(drop_lo + 1, n - 2);
    let mut best_drop_idx = drop_lo;
    let mut best_drop_score = f32::MIN;
    let win = (n / 18).clamp(2, 6);
    for i in drop_lo..drop_hi {
        let pre_a = i.saturating_sub(win);
        let post_b = (i + win).min(n);
        let pre_rms = rms[pre_a..i].iter().sum::<f32>() / (i - pre_a).max(1) as f32;
        let post_rms = rms[i..post_b].iter().sum::<f32>() / (post_b - i).max(1) as f32;
        let pre_low = low[pre_a..i].iter().sum::<f32>() / (i - pre_a).max(1) as f32;
        let post_low = low[i..post_b].iter().sum::<f32>() / (post_b - i).max(1) as f32;
        let surge = (post_rms - pre_rms) / peak_rms + 1.25 * (post_low - pre_low) / peak_low + 0.5 * (post_rms / peak_rms);
        if surge > best_drop_score {
            best_drop_score = surge;
            best_drop_idx = i;
        }
    }

    // 2) Build: rising mid/high + energy slope right before Drop
    let build_lo = ((n as f64 * 0.12) as usize).min(best_drop_idx.saturating_sub(2));
    let mut build_idx = best_drop_idx.saturating_sub((n / 10).max(2)).max(build_lo);
    let mut best_rise = f32::MIN;
    for i in build_lo..best_drop_idx.saturating_sub(1).max(build_lo + 1) {
        let slope = (rms[best_drop_idx - 1] - rms[i]) / peak_rms
            + 0.4 * (mid_hi[best_drop_idx - 1] - mid_hi[i]) / peak_rms;
        if slope > best_rise {
            best_rise = slope;
            build_idx = i;
        }
    }

    // 3) Intro ends where energy/bass rises past 45% of peak (clamped before Build)
    let intro_hi = build_idx.max(2);
    let intro_idx = (1..intro_hi)
        .find(|&i| rms[i] >= peak_rms * 0.45 || low[i] >= peak_low * 0.42)
        .unwrap_or_else(|| (n as f64 * 0.12) as usize)
        .min(intro_hi.saturating_sub(1).max(1));

    // 4) Breakdown: lowest sustained low-band / total energy dip after Drop up to 80%
    let brk_lo = (best_drop_idx + win).min(n - 3);
    let brk_hi = ((n as f64 * 0.80) as usize).clamp(brk_lo + 1, n - 2);
    let mut brk_idx = brk_lo;
    let mut min_score = f32::MAX;
    for i in brk_lo..brk_hi {
        let end = (i + win).min(n);
        let avg_e = rms[i..end].iter().sum::<f32>() / (end - i).max(1) as f32 / peak_rms;
        let avg_l = low[i..end].iter().sum::<f32>() / (end - i).max(1) as f32 / peak_low;
        let score = 0.45 * avg_e + 0.55 * avg_l;
        if score < min_score {
            min_score = score;
            brk_idx = i;
        }
    }

    // 5) Outro: trailing decay starting between Breakdown+window and 92%
    let outro_lo = (brk_idx + win).min(n - 2);
    let outro_hi = ((n as f64 * 0.92) as usize).clamp(outro_lo + 1, n - 1);
    let outro_idx = (outro_lo..outro_hi)
        .rev()
        .find(|&i| rms[i] >= peak_rms * 0.45)
        .map(|i| (i + 1).min(outro_hi))
        .unwrap_or_else(|| ((n as f64 * 0.84) as usize).clamp(outro_lo, outro_hi));

    let min_gap = (secs_ms * 0.04).clamp(1500.0, 8000.0);
    let cut_build = snap_phrase_boundary(idx_to_ms(build_idx), bpm, first_ms, secs_ms)
        .max(snap_phrase_boundary(idx_to_ms(intro_idx), bpm, first_ms, secs_ms) + min_gap);
    let cut_intro = snap_phrase_boundary(idx_to_ms(intro_idx), bpm, first_ms, secs_ms)
        .clamp(min_gap, (cut_build - min_gap).max(min_gap));
    let cut_drop = snap_phrase_boundary(idx_to_ms(best_drop_idx), bpm, first_ms, secs_ms)
        .max(cut_build + min_gap)
        .min(secs_ms - min_gap * 2.5);
    let cut_brk = snap_phrase_boundary(idx_to_ms(brk_idx), bpm, first_ms, secs_ms)
        .max(cut_drop + min_gap)
        .min(secs_ms - min_gap * 1.5);
    let cut_outro = snap_phrase_boundary(idx_to_ms(outro_idx), bpm, first_ms, secs_ms)
        .clamp(cut_brk + min_gap, (secs_ms - min_gap * 0.5).max(cut_brk + min_gap));

    let contrast = ((best_drop_score - min_score).clamp(0.15, 1.5) / 1.5) as f32;
    let raw = [
        (PhraseKind::Intro, 0.0, cut_intro),
        (PhraseKind::Build, cut_intro, cut_build.max(cut_intro)),
        (PhraseKind::Drop, cut_drop.min(cut_brk), cut_brk),
        (PhraseKind::Breakdown, cut_brk, cut_outro),
        (PhraseKind::Outro, cut_outro, secs_ms),
    ];
    // Ensure Build ends right where Drop starts so sections stay contiguous
    let mut out = Vec::with_capacity(5);
    let mut prev_end = 0.0;
    for (idx, (kind, s0, e0)) in raw.into_iter().enumerate() {
        let start = if idx == 0 { 0.0 } else { prev_end };
        let end = match kind {
            PhraseKind::Build => cut_drop.clamp(start + 500.0, secs_ms),
            PhraseKind::Outro => secs_ms,
            _ => e0.clamp(start, secs_ms),
        };
        let _ = s0;
        if end > start + 500.0 {
            out.push(PhraseMarker {
                kind,
                start_ms: (start * 10.0).round() / 10.0,
                end_ms: (end * 10.0).round() / 10.0,
                confidence: (0.45 + 0.5 * contrast).clamp(0.0, 0.99),
            });
            prev_end = end;
        }
    }
    out
}

/// Detects `Intro`, `Build`, `Drop`, `Breakdown`, `Outro` phrase markers from 6-band overview data (`combine_wave::overview`).
pub fn detect_phrases(
    wave: &[[f32; 6]],
    secs_ms: f64,
    bpm: Option<f64>,
    first_ms: Option<f64>,
) -> Vec<PhraseMarker> {
    if wave.is_empty() || secs_ms <= 2000.0 {
        return Vec::new();
    }
    let target = 90usize.min(wave.len());
    let mut bins = Vec::with_capacity(target);
    for b in 0..target {
        let a = b * wave.len() / target;
        let z = ((b + 1) * wave.len() / target).max(a + 1).min(wave.len());
        let len = (z - a) as f32;
        let (mut rms, mut low, mut mid_hi) = (0.0f32, 0.0f32, 0.0f32);
        for c in &wave[a..z] {
            low += c[0].abs();
            mid_hi += c[1].abs() + c[2].abs();
            rms += c[5].abs().max(c[0].abs() + c[1].abs() + c[2].abs());
        }
        bins.push(ContourBin {
            rms: rms / len,
            low: low / len,
            mid_hi: mid_hi / len,
        });
    }
    detect_phrase_contour(&bins, secs_ms, bpm, first_ms)
}

/// Detects phrase markers from the 90 stored overview loudness bars (`0..=255`).
pub fn detect_phrases_from_bars(
    bars: &[u8],
    secs_ms: f64,
    bpm: Option<f64>,
    first_ms: Option<f64>,
) -> Vec<PhraseMarker> {
    if bars.is_empty() || secs_ms <= 2000.0 {
        return Vec::new();
    }
    let bins: Vec<ContourBin> = bars
        .iter()
        .map(|&v| {
            let e = v as f32 / 255.0;
            ContourBin {
                rms: e,
                low: e,
                mid_hi: e * 0.7,
            }
        })
        .collect();
    detect_phrase_contour(&bins, secs_ms, bpm, first_ms)
}

pub fn format_phrases(phrases: &[PhraseMarker]) -> String {
    phrases
        .iter()
        .map(|p| format!("{}@{:.0}-{:.0}:{:.2}", p.kind.label(), p.start_ms, p.end_ms, p.confidence))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn parse_phrases(s: &str) -> Vec<PhraseMarker> {
    s.split(';')
        .filter_map(|item| {
            let (kind_s, rest) = item.trim().split_once('@')?;
            let kind = PhraseKind::parse(kind_s)?;
            let (span_s, conf_s) = rest.split_once(':').unwrap_or((rest, "0.75"));
            let (a_s, b_s) = span_s.split_once('-')?;
            let start_ms: f64 = a_s.trim().parse().ok()?;
            let end_ms: f64 = b_s.trim().parse().ok()?;
            let confidence: f32 = conf_s.trim().parse().unwrap_or(0.75);
            if end_ms > start_ms {
                Some(PhraseMarker { kind, start_ms, end_ms, confidence })
            } else {
                None
            }
        })
        .collect()
}

/// Stored phrase markers for a track from the `analysis` table (empty when none).
pub fn phrases_of(db: &Path, uid: [u8; 16]) -> Vec<PhraseMarker> {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Vec::new() };
    let _ = c.busy_timeout(Duration::ZERO);
    c.query_row(
        "SELECT a.result FROM analysis a JOIN record r ON r.id = a.record WHERE r.uid = ?1 AND a.kind = 'phrases'",
        [uid.to_vec()],
        |r| r.get::<_, Option<String>>(0),
    )
    .ok()
    .flatten()
    .map(|s| parse_phrases(&s))
    .unwrap_or_default()
}

/// Writes automated phrase memory cues (`Intro`, `Build`, `Drop`, `Breakdown`, `Outro`) into `cue`
/// without touching any existing user or imported cues. Returns the number of cues written.
pub fn write_phrase_cues_tx(
    tx: &rusqlite::Transaction<'_>,
    rec_id: i64,
    phrases: &[PhraseMarker],
    sr: u32,
    rev: i64,
    now_ms: i64,
) -> usize {
    if phrases.is_empty() || sr == 0 {
        return 0;
    }
    let user_cues: i64 = tx
        .query_row(
            "SELECT count(*) FROM cue WHERE record = ?1 AND (created_by IS NULL OR created_by != 'auto-phrase')",
            [rec_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if user_cues > 0 {
        return 0;
    }
    let _ = tx.execute("DELETE FROM cue WHERE record = ?1 AND created_by = 'auto-phrase'", [rec_id]);
    let mut written = 0usize;
    for (idx, p) in phrases.iter().enumerate() {
        let pos_frames = (p.start_ms * sr as f64 / 1000.0).round() as i64;
        let mut uid = [0u8; 16];
        uid[0..8].copy_from_slice(&(rec_id as u64).to_le_bytes());
        uid[8..12].copy_from_slice(&(idx as u32).to_le_bytes());
        uid[12..16].copy_from_slice(b"PHRS");
        let extra = format!("{{\"pos_ms\":{:.1},\"phrase\":true}}", p.start_ms);
        if tx
            .execute(
                "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, name, colour_rgb, created_by, pending, extra, modified_at, rev) \
                 VALUES (?1, ?2, 'cue', 'memory', NULL, ?3, NULL, ?4, ?5, 'auto-phrase', 0, ?6, ?7, ?8)",
                params![&uid[..], rec_id, pos_frames, p.kind.label(), p.kind.cue_colour(), extra, now_ms, rev],
            )
            .is_ok()
        {
            written += 1;
        }
    }
    written
}

/// Songs with a file and no overview yet: (record id, uid, full path).
fn pending(db: &Path) -> Vec<(i64, [u8; 16], PathBuf)> {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Vec::new() };
    let _ = c.busy_timeout(Duration::from_millis(200));
    let sql = "SELECT r.id, r.uid, o.last_path, p.rel_path FROM record r JOIN record_path p ON p.record = r.id AND p.is_primary = 1 AND p.status = 'ok' LEFT JOIN root o ON o.id = p.root \
               WHERE r.shelf = 'tracks' AND r.state = 'ok' AND NOT EXISTS (SELECT 1 FROM analysis a WHERE a.record = r.id AND a.kind = 'waveform_overview') ORDER BY r.id";
    let Ok(mut st) = c.prepare(sql) else { return Vec::new() };
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?)));
    let Ok(rows) = rows else { return Vec::new() };
    rows.flatten()
        .filter_map(|(id, uid, root, rel)| {
            let uid: [u8; 16] = uid.try_into().ok()?;
            let p = match root.filter(|r| !r.is_empty()) {
                Some(r) => Path::new(&r).join(&rel),
                None => PathBuf::from(&rel),
            };
            Some((id, uid, p))
        })
        .collect()
}

/// The stored overview bars of one song (empty when none).
pub fn overview_of(db: &Path, uid: [u8; 16]) -> Vec<u8> {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Vec::new() };
    let _ = c.busy_timeout(Duration::ZERO);
    c.query_row("SELECT a.result FROM analysis a JOIN record r ON r.id = a.record WHERE r.uid = ?1 AND a.kind = 'waveform_overview'", [uid.to_vec()], |r| r.get::<_, Option<String>>(0))
        .ok()
        .flatten()
        .map(|s| parse_bars(&s))
        .unwrap_or_default()
}

#[derive(Default)]
pub struct Progress2 {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

/// The running job: dropping it stops it.
pub struct Job {
    pub paused: Arc<AtomicBool>,
    pub progress: Arc<Progress2>,
    stop: Arc<AtomicBool>,
}

impl Job {
    pub fn start(db: PathBuf, handle: LibraryHandle) -> Job {
        let (paused, stop, progress) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(Progress2::default()));
        let (p2, s2, g2) = (paused.clone(), stop.clone(), progress.clone());
        std::thread::spawn(move || {
            let todo = pending(&db);
            g2.total.store(todo.len(), Relaxed);
            for (id, _uid, path) in todo {
                while p2.load(Relaxed) && !s2.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                }
                if s2.load(Relaxed) {
                    return;
                }
                let found = analyse_file(&path);
                let (bpm, first_ms, key, gain_db, text, phrases, sr) = match found {
                    Some((b, f, k, g, t, ph, sr)) => (Some(b), Some(f), k, g, t, ph, sr),
                    // unreadable: an empty overview marks it done so it is not tried at every start
                    None => (None, None, None, None, bars_text(&[0u8; BARS]), Vec::new(), 44_100),
                };
                let (mut text, mut left) = (Some(text), true);
                let _ = handle.run_write(Role::Background, move |b| {
                    if !left {
                        return Ok(Progress::Done);
                    }
                    left = false;
                    let rev = b.next_rev()?;
                    let tx = b.tx();
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
                    let ktext = key.map(camelot);
                    let _ = tx.execute(
                        "UPDATE record SET bpm = COALESCE(bpm, ?2), key_index = COALESCE(key_index, ?3), key_text = CASE WHEN key_text IS NULL OR key_text = '' THEN ?4 ELSE key_text END, gain_db = COALESCE(gain_db, ?5), analyzed = 1, rev = ?6 WHERE id = ?1",
                        params![id, bpm, key.map(|k| k as i64), ktext, gain_db, rev],
                    );
                    if let (Some(b), Some(f)) = (bpm, first_ms) {
                        let _ = tx.execute(
                            "INSERT INTO grid (record, kind, bpm, first_ms, pending, locked, rev) SELECT ?1, 'constant', ?2, ?3, 0, 0, ?4 WHERE NOT EXISTS (SELECT 1 FROM grid WHERE record = ?1)",
                            params![id, b, f, rev],
                        );
                    }
                    let put = |kind: &str, result: Option<String>| {
                        let _ = tx.execute(
                            "INSERT OR REPLACE INTO analysis(record, kind, algorithm, source, result, edited, locked, made_at, rev) VALUES (?1, ?2, ?3, 'computed', ?4, 0, 0, ?5, ?6)",
                            params![id, kind, ALGORITHM, result, now, rev],
                        );
                    };
                    if let Some(b) = bpm {
                        put("tempo", Some(format!("{b:.3}")));
                    }
                    if let Some(k) = ktext {
                        put("key", Some(k.to_string()));
                    }
                    if let Some(g) = gain_db {
                        put("loudness", Some(format!("{g:+.1}")));
                    }
                    if !phrases.is_empty() {
                        put("phrases", Some(format_phrases(&phrases)));
                        write_phrase_cues_tx(tx, id, &phrases, sr, rev, now);
                    }
                    put("waveform_overview", text.take());
                    Ok(Progress::Done)
                });
                g2.done.fetch_add(1, Relaxed);
            }
        });
        Job { paused, progress, stop }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// `(bpm, first_ms, key, gain_db, overview text, phrase markers, sample_rate)` of one file; None when it cannot be decoded.
fn analyse_file(path: &Path) -> Option<(f64, f64, Option<u8>, Option<f64>, String, Vec<PhraseMarker>, u32)> {
    let d = combine_wave::decode_file(path, combine_wave::Timeline::Traktor).ok()?;
    let wave = combine_wave::overview(d.sr, &d.data);
    let (bpm, first_frames, key) = detect(&d.data, d.sr);
    let first_ms = first_frames * 1000.0 / d.sr.max(1) as f64;
    let secs_ms = (d.data.len() / 2) as f64 * 1000.0 / d.sr.max(1) as f64;
    let phrases = detect_phrases(&wave, secs_ms, Some(bpm), Some(first_ms));
    let gain_db = crate::audio_edit::loudness(&d.data, d.sr)
        .map(|l| ((-14.0 - l).clamp(-24.0, 24.0) * 10.0).round() / 10.0);
    Some((bpm, first_ms, key, gain_db, bars_text(&bars(&wave)), phrases, d.sr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camelot_has_the_two_known_keys_right() {
        assert_eq!(camelot(21), "8A"); // A minor
        assert_eq!(camelot(0), "8B"); // C major
    }

    #[test]
    fn bars_are_ninety_scaled_to_the_loudest_and_round_trip_as_text() {
        let wave: Vec<[f32; 6]> = (0..1000).map(|i| [0.0, 0.0, 0.0, 0.0, 0.0, if i == 500 { 0.8 } else { 0.2 }]).collect();
        let b = bars(&wave);
        assert_eq!(b.len(), BARS);
        assert_eq!(b.iter().max(), Some(&255));
        assert_eq!(parse_bars(&bars_text(&b)), b);
        assert_eq!(bars(&[]).len(), BARS);
    }

    #[test]
    fn a_click_track_at_120_is_found_at_120() {
        let sr = 44100u32;
        let mut d = vec![0.0f32; sr as usize * 2 * 20];
        let beat = (sr as f64 * 0.5) as usize;
        let mut i = 0;
        while i + 400 < d.len() / 2 {
            for k in 0..400 {
                let v = (1.0 - k as f32 / 400.0) * (k as f32 * 0.1).sin();
                d[(i + k) * 2] = v;
                d[(i + k) * 2 + 1] = v;
            }
            i += beat;
        }
        let (bpm, _, _) = detect(&d, sr);
        assert!((bpm - 120.0).abs() < 0.5, "{bpm}");
    }

    #[test]
    fn detect_phrases_identifies_all_five_markers_and_writes_auto_cues_without_overwriting_user_cues() {
        // Synthetic 4-minute 6-band overview: quiet intro -> rising build -> heavy drop -> dip breakdown -> outro
        let mut wave = Vec::with_capacity(90);
        for i in 0..90 {
            let (lo, mid, hi, rms) = match i {
                0..=11 => (0.12, 0.14, 0.10, 0.16),   // Intro
                12..=23 => (0.22, 0.48, 0.42, 0.45),  // Build
                24..=47 => (0.92, 0.68, 0.55, 0.88),  // Drop
                48..=72 => (0.15, 0.36, 0.25, 0.26),  // Breakdown
                _ => (0.14, 0.16, 0.12, 0.18),        // Outro
            };
            wave.push([lo, mid, hi, rms, -rms, rms]);
        }
        let markers = detect_phrases(&wave, 240_000.0, Some(124.0), Some(0.0));
        let kinds: Vec<PhraseKind> = markers.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            vec![
                PhraseKind::Intro,
                PhraseKind::Build,
                PhraseKind::Drop,
                PhraseKind::Breakdown,
                PhraseKind::Outro
            ]
        );
        assert!(markers.windows(2).all(|w| (w[0].end_ms - w[1].start_ms).abs() < 0.5));
        assert_eq!(parse_phrases(&format_phrases(&markers)).len(), 5);

        let dir = std::env::temp_dir().join(format!("crate-phrases-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let p_auto = dir.join("auto.wav").display().to_string();
        let p_user = dir.join("user.wav").display().to_string();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![
                    combine_library::api::ImportRecord { title: "Auto".into(), path: p_auto.clone(), ..Default::default() },
                    combine_library::api::ImportRecord {
                        title: "User".into(),
                        path: p_user.clone(),
                        cues: vec![combine_library::api::ImportCue { kind: "cue".into(), slot: Some(0), name: "KeepMe".into(), pos_ms: 1000.0, len_ms: None }],
                        ..Default::default()
                    },
                ],
            )
            .unwrap();
        let uid_auto = lib.handle.find_by_path(&p_auto).unwrap().unwrap();
        let uid_user = lib.handle.find_by_path(&p_user).unwrap().unwrap();
        let m_clone = markers.clone();
        lib.handle
            .run_write(Role::Background, move |b| {
                let rev = b.next_rev()?;
                let tx = b.tx();
                let id_a: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&uid_auto[..]], |r| r.get(0)).unwrap();
                let id_u: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&uid_user[..]], |r| r.get(0)).unwrap();
                assert_eq!(write_phrase_cues_tx(tx, id_a, &m_clone, 44_100, rev, 1000), 5);
                assert_eq!(write_phrase_cues_tx(tx, id_u, &m_clone, 44_100, rev, 1000), 0);
                let enc = format_phrases(&m_clone);
                tx.execute(
                    "INSERT OR REPLACE INTO analysis(record, kind, algorithm, source, result, edited, locked, made_at, rev) VALUES (?1, 'phrases', ?2, 'computed', ?3, 0, 0, 1000, ?4)",
                    params![id_a, ALGORITHM, enc, rev],
                ).unwrap();
                Ok(Progress::Done)
            })
            .unwrap();
        let db = dir.join(crate::library::DB_NAME);
        assert_eq!(phrases_of(&db, uid_auto).len(), 5);
        let auto_cues = crate::cue_edit::read(&db, uid_auto, 44_100);
        assert_eq!(auto_cues.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Intro", "Build", "Drop", "Breakdown", "Outro"]);
        let user_cues = crate::cue_edit::read(&db, uid_user, 44_100);
        assert_eq!(user_cues.len(), 1);
        assert_eq!(user_cues[0].name, "KeepMe");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chromagram_and_band_energies_distinguish_bass_from_vocal_bands_and_semitone_clash() {
        let sr = 44_100u32;
        let frames = sr as usize * 2;
        let tone = |freq: f32| -> Vec<f32> {
            (0..frames)
                .flat_map(|i| {
                    let s = (2.0 * std::f32::consts::PI * freq * i as f32 / sr as f32).sin() * 0.5;
                    [s, s]
                })
                .collect()
        };
        let bass_a2 = tone(110.0); // A2
        let vocal_a4 = tone(440.0); // A4 (same pitch class)
        let vocal_bb4 = tone(466.16); // Bb4 (1 semitone clash!)
        let hi_air = tone(6000.0);

        let b_bass = band_energies(&bass_a2, sr);
        let b_air = band_energies(&hi_air, sr);
        assert!(b_bass[0] + b_bass[1] > 0.7, "110 Hz should dominate sub/low-mid: {b_bass:?}");
        assert!(b_air[3] > 0.65 && b_air[3] > b_air[2], "6 kHz should dominate air band: {b_air:?}");

        let c_bass = chromagram(&bass_a2, sr).unwrap();
        let c_v_match = chromagram(&vocal_a4, sr).unwrap();
        let c_v_clash = chromagram(&vocal_bb4, sr).unwrap();
        let (cons_ok, clash_ok) = harmonic_clash(&c_v_match, &c_bass, 0);
        let (cons_bad, clash_bad) = harmonic_clash(&c_v_clash, &c_bass, 0);
        assert!(cons_ok > 0.7 && clash_ok < 0.25, "consonant A4/A2: cons={cons_ok} clash={clash_ok}");
        assert!(cons_bad < 0.2 && clash_bad > 0.5, "semitone Bb4/A2 clash: cons={cons_bad} clash={clash_bad}");
        // Pitch-shifting Bb4 down 1 semitone resolves the clash!
        let (cons_fixed, clash_fixed) = harmonic_clash(&c_v_clash, &c_bass, -1);
        assert!(cons_fixed > 0.7 && clash_fixed < 0.25, "shifted -1 st: cons={cons_fixed} clash={clash_fixed}");
    }
}
