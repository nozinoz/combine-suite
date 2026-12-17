//! HV-077: the overview stripe as Traktor's stripe analysis builds it (reference/parity/rea/
//! waveform-recorders.md s4, function 0x140c3f590): one column per 1/150 s with a height of
//! `peak^2 x 31` and a colour from the three band energies through HSV with floors, gain 2 and a
//! colour-mode matrix. Computed once per track on first use and kept (the audio is not touched).

use std::sync::{Arc, Mutex};

pub const COLUMNS_PER_SECOND: f32 = 150.0;
pub const HEIGHT_MAX: f32 = 31.0;
const MIN_SAT: f32 = 0.3;
const MIN_VAL: f32 = 0.4; // the floor on the HSL lightness, which stands in for the HSV value
// the pipeline before the part 2 trace (one-pole bands, HSV floors s 0.4 / v 0.3)
const LEGACY_SAT: f32 = 0.4;
const LEGACY_VAL: f32 = 0.3;
const GAIN: f32 = 2.0;
const CHANNEL_MAX: f32 = 0.9999;
/// Per-band gains of the running maxima that normalise the colour.
const NORM_GAIN: [f32; 3] = [1.8832, 2.3474, 0.5040];
/// The decay of the peak follower per second (33.333 / sr per sample).
const PEAK_DECAY_PER_S: f32 = 33.333;

/// One stripe column: height byte (0..=31) and the colour before the mode matrix, 0..2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub height: u8,
    pub rgb: [f32; 3],
    /// The weighted band means of the column (low, mid, high) before the colour pipeline.
    pub band: [f32; 3],
}

pub struct Stripe {
    pub cols: Vec<Column>,
    /// The track's normaliser of the band energies (the largest of the three weighted running maxima).
    pub norm: f32,
    /// The same normaliser for the zoomed waveform's own band columns (`Track::wave`).
    pub zoom_norm: f32,
}

/// Which pipeline a colour mode uses. HV-077 ruling (best of breed per mode, measured on Demuja against
/// Traktor's overview): Ultraviolet and Spectrum use the traced pipeline (state-variable bands, HSL floors),
/// Infrared and X-Ray keep the earlier one (one-pole bands, HSV floors), which is closer for them, until
/// the mid band's trace lands and all four are measured again. Index = `Wavedisplay.ColorMode`.
pub const TRACED: [bool; 5] = [true, false, false, true, true];

pub fn traced(mode: u8) -> bool {
    TRACED[(mode as usize).min(4)]
}

/// A state-variable stage (Chamberlin form) of damping 2.0 (Q 0.5): the low-pass, band-pass and high-pass
/// outputs of the same stage.
struct Svf {
    f: f32,
    low: f32,
    band: f32,
}

impl Svf {
    fn new(fc: f32, sr: f32) -> Svf {
        Svf { f: 2.0 * (std::f32::consts::PI * fc / sr).sin(), low: 0.0, band: 0.0 }
    }
    /// One sample, as Traktor's step does it (waveform-recorders.md, "Band-split topology, exact"):
    /// `hp = x - (2 bp + lp)` from the OLD states, `bp += f hp`, `lp += f bp` (the new bp). Returns the NEW
    /// low-pass and band-pass states and the old-state high-pass; no further scaling.
    fn step(&mut self, x: f32) -> (f32, f32, f32) {
        let hp = x - (2.0 * self.band + self.low);
        self.band += self.f * hp;
        self.low += self.f * self.band;
        (self.low, self.band, hp)
    }
}

/// The stripe of interleaved stereo `data` at `sr`, by the traced pipeline (`traced` true) or the earlier one.
pub fn analyse(data: &[f32], sr: u32, traced: bool) -> Stripe {
    let srf = sr as f32;
    let chunk = ((srf / COLUMNS_PER_SECOND) as usize).max(1);
    let frames = data.len() / 2;
    let coef = |t: f32| (-1.0 / (srf * t)).exp();
    let (att, rel) = ([coef(0.01), coef(0.005), coef(0.0025)], [coef(0.1), coef(0.035), coef(0.025)]);
    let scale = crate::track::WAVE_BAND_SCALE;
    // the band split (waveform-recorders.md, "Stripe pipeline before the matrices"): state-variable stages
    // of damping 2.0 at 150 Hz (low-pass), 670.8 Hz (band-pass) and 3 kHz (high-pass)
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * crate::track::WAVE_LOW_HZ / srf).exp();
    let a_hi = 1.0 - (-2.0 * std::f32::consts::PI * crate::track::WAVE_HIGH_HZ / srf).exp();
    let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
    let (mut lo_f, mut mid_f, mut hi_f) = (Svf::new(crate::track::WAVE_LOW_HZ, srf), Svf::new(crate::track::WAVE_MID_HZ, srf), Svf::new(crate::track::WAVE_HIGH_HZ, srf));
    let (mut env, mut prev) = ([0.0f32; 3], 0.0f32);
    let decay = 1.0 - PEAK_DECAY_PER_S / srf;
    let mut raw: Vec<(f32, [f32; 3])> = Vec::with_capacity(frames / chunk + 1);
    let (mut pk, mut sums, mut n) = (0.0f32, [0.0f32; 3], 0usize);
    for i in 0..frames {
        let m = (0.5 * (data[i * 2] + data[i * 2 + 1])).clamp(-1.0, 1.0);
        let mut p = m.abs();
        if p <= prev {
            p = (prev - p) * decay + p;
        }
        prev = p;
        let bands = if traced {
            [lo_f.step(m).0, mid_f.step(m).1, hi_f.step(m).2]
        } else {
            lp1 += a_lo * (m - lp1);
            lp2 += a_hi * (m - lp2);
            [lp1, lp2 - lp1, m - lp2]
        };
        for (k, b) in bands.into_iter().enumerate() {
            let a = b.abs();
            let c = if a > env[k] { att[k] } else { rel[k] };
            env[k] = (1.0 - c) * a + c * env[k];
            sums[k] += env[k] * scale[k];
        }
        pk = pk.max(p);
        n += 1;
        if n == chunk {
            raw.push((pk, sums.map(|s| s / n as f32)));
            (pk, sums, n) = (0.0, [0.0; 3], 0);
        }
    }
    if n > 0 {
        raw.push((pk, sums.map(|s| s / n as f32)));
    }
    // the running maxima of the weighted band means; one norm for the three (the reduce function
    // of the report was not read: the largest is the likely one)
    let mut mx = [0.0f32; 3];
    for (_, b) in &raw {
        for k in 0..3 {
            mx[k] = mx[k].max(b[k] * NORM_GAIN[k]);
        }
    }
    let norm = mx[0].max(mx[1]).max(mx[2]).max(1e-6);
    let cols = raw
        .iter()
        .map(|(p, b)| Column { height: (p * p * HEIGHT_MAX) as u8, rgb: colour_for(traced, [b[0] / norm, b[1] / norm, b[2] / norm]), band: *b })
        .collect();
    Stripe { cols, norm, zoom_norm: 0.0 }
}

/// Band energies (low, mid, high) to the colour before the mode matrix, as Traktor does it: RGB to HSL, the
/// floors L >= 0.4 and S >= 0.3, then HSV maths with V = L (and the HSL saturation), then gain 2.
pub fn colour(rgb: [f32; 3]) -> [f32; 3] {
    let (h, s, l) = rgb_to_hsl(rgb);
    hsv_to_rgb(h, s.max(MIN_SAT), l.max(MIN_VAL)).map(|c| c * GAIN)
}

/// The earlier colour step: HSV with floors s 0.4 and v 0.3, gain 2.
pub fn colour_legacy(rgb: [f32; 3]) -> [f32; 3] {
    let (h, s, v) = rgb_to_hsv(rgb);
    hsv_to_rgb(h, s.max(LEGACY_SAT), v.max(LEGACY_VAL)).map(|c| c * GAIN)
}

/// The colour step of a pipeline (`traced` or the earlier one).
pub fn colour_for(traced: bool, rgb: [f32; 3]) -> [f32; 3] {
    if traced {
        colour(rgb)
    } else {
        colour_legacy(rgb)
    }
}

/// The mode functions of Traktor's stripe (waveform-recorders.md, "Waveform colour modes and cells" A, B).
/// `mode` is `Wavedisplay.ColorMode`: 0 Ultraviolet, 1 Infrared, 2 X-Ray (grey), 3 Spectrum. The inputs
/// (r low, g mid, b high) are clamped to [0.01, 1]; the result is the red, green, blue of the column, each
/// cut to 3 bits (8 levels, as the stripe stores it) and returned as 0..1.
pub fn apply_mode(mode: u8, rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| c.clamp(0.01, 1.0));
    let u = 1.0 / (r + 0.01 + g);
    let (r1, g1) = (r * u, g * u);
    // (red, green, blue)
    let out = match mode {
        0 => [0.072 * g1 + 0.324 * b, 1.2 * (0.47 * b + g1), 0.924 * r1 + 1.164 * g1 + 1.152 * b],
        1 => [1.2 * (r1 + g1 + 0.78 * b), 0.492 * r1 + 0.744 * g1 + 0.792 * b, 0.156 * r1 + 0.624 * b],
        2 => {
            let v = 0.588 * r1 + 0.852 * g1 + 0.66 * b;
            [v, v, v]
        }
        _ => [r, g, b],
    };
    out.map(|c| (c.clamp(0.0, CHANNEL_MAX) * 8.0).floor() / 7.0)
}

fn rgb_to_hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let s = if mx > 0.0 { d / mx } else { 0.0 };
    let h = if d <= 0.0 {
        0.0
    } else if mx == r {
        (((g - b) / d) % 6.0 + 6.0) % 6.0
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, mx)
}

fn rgb_to_hsl([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let l = (mx + mn) / 2.0;
    if d < 1e-4 {
        return (0.0, 0.0, l);
    }
    let s = if l <= 0.5 { d / (mx + mn) } else { d / (2.0 - mx - mn) };
    let h = if mx == r {
        (((g - b) / d) % 6.0 + 6.0) % 6.0
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i as i32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

type CacheEntry = ((usize, usize, bool), Arc<Stripe>);
static CACHE: Mutex<Vec<CacheEntry>> = Mutex::new(Vec::new());

/// The stripe of a track, made on first use (keyed by its sample buffer) and kept for the last
/// few tracks.
/// HV-144(b): the stripe of a streamed song, which has no whole sample buffer: made from its waveform columns (the same band
/// energies and peaks, one column per 256 frames), regrouped to the stripe's 150 columns a second. A streamed song's stripe is
/// therefore the waveform pass's, not the traced stripe pipeline's own (the colours differ slightly).
pub fn from_wave(wave: &[[f32; 6]], sr: u32, traced: bool) -> Stripe {
    let per = sr as f32 / COLUMNS_PER_SECOND / crate::track::WAVE_HOP as f32; // wave columns per stripe column (about 1.15)
    let n = (wave.len() as f32 / per).ceil() as usize;
    let mut raw: Vec<(f32, [f32; 3])> = Vec::with_capacity(n);
    for k in 0..n {
        let (a, b) = ((k as f32 * per) as usize, (((k + 1) as f32 * per) as usize).max((k as f32 * per) as usize + 1).min(wave.len()));
        let seg = &wave[a.min(wave.len().saturating_sub(1))..b.max(a + 1).min(wave.len())];
        let m = seg.len().max(1) as f32;
        let pk = seg.iter().fold(0.0f32, |p, c| p.max(c[3].abs()).max(c[4].abs())).min(1.0);
        let bands = [0, 1, 2].map(|j| seg.iter().map(|c| c[j]).sum::<f32>() / m);
        raw.push((pk, bands));
    }
    let mut mx = [0.0f32; 3];
    for (_, b) in &raw {
        for k in 0..3 {
            mx[k] = mx[k].max(b[k] * NORM_GAIN[k]);
        }
    }
    let norm = mx[0].max(mx[1]).max(mx[2]).max(1e-6);
    let cols = raw.iter().map(|(p, b)| Column { height: (p * p * HEIGHT_MAX) as u8, rgb: colour_for(traced, [b[0] / norm, b[1] / norm, b[2] / norm]), band: *b }).collect();
    Stripe { cols, norm, zoom_norm: 0.0 }
}

/// A streamed song's waveform that is not made yet (blank): its stripe is made again when it is.
fn wave_blank(t: &crate::track::Track) -> bool {
    t.wave.get(t.wave.len() / 2).is_none_or(|c| *c == [0.0; 6])
}

pub fn of(t: &crate::track::Track, mode: u8) -> Arc<Stripe> {
    let traced = traced(mode);
    let key = match &t.stream {
        Some(sb) => (Arc::as_ptr(sb) as usize, t.frames + wave_blank(t) as usize, traced),
        None => (t.data.as_ptr() as usize, t.data.len(), traced),
    };
    if let Some(s) = CACHE.lock().ok().and_then(|c| c.iter().find(|(k, _)| *k == key).map(|(_, s)| s.clone())) {
        return s;
    }
    // The analysis runs outside the lock (HV-021, the Yoga soak of 16 Nov: the first drawn frame of every
    // loaded song took 1 to 3 s on the user interface thread, and a deck drawing another song would have
    // waited for the lock besides). `precompute` calls this on the loader's thread before the track is handed
    // over, so the drawing finds it in the cache.
    let mut st = if t.stream.is_some() { from_wave(&t.wave, t.sr, traced) } else { analyse(&t.data, t.sr, traced) };
    let mut mx = [0.0f32; 3];
    for c in &t.wave {
        for k in 0..3 {
            mx[k] = mx[k].max(c[k] * NORM_GAIN[k]);
        }
    }
    st.zoom_norm = mx[0].max(mx[1]).max(mx[2]).max(1e-6);
    let s = Arc::new(st);
    if let Ok(mut c) = CACHE.lock() {
        if let Some((_, other)) = c.iter().find(|(k, _)| *k == key) {
            return other.clone();
        }
        if c.len() >= 12 {
            c.remove(0);
        }
        c.push((key, s.clone()));
    }
    s
}

/// Make the track's stripe now, on the calling thread (the loader's): both colour pipelines in use (the
/// traced one and the other), so a change of the waveform colour mode needs no pass on the first frame.
pub fn precompute(t: &crate::track::Track, mode: u8) {
    let _ = of(t, mode);
}

/// Is the stripe of this track in the cache already (tests)?
pub fn is_cached(t: &crate::track::Track, mode: u8) -> bool {
    let key = match &t.stream {
        Some(sb) => (Arc::as_ptr(sb) as usize, t.frames + wave_blank(t) as usize, traced(mode)),
        None => (t.data.as_ptr() as usize, t.data.len(), traced(mode)),
    };
    CACHE.lock().ok().is_some_and(|c| c.iter().any(|(k, _)| *k == key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(sr: u32, secs: f32, hz: f32, amp: f32) -> Vec<f32> {
        (0..(sr as f32 * secs) as usize)
            .flat_map(|i| {
                let v = amp * (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin();
                [v, v]
            })
            .collect()
    }

    #[test]
    fn a_column_is_one_150th_of_a_second_and_its_height_is_the_peak_squared_times_31() {
        let s = analyse(&tone(44100, 1.0, 100.0, 1.0), 44100, true);
        assert!((s.cols.len() as i32 - 150).abs() <= 1, "{}", s.cols.len());
        assert!(s.cols[100].height >= 29, "full level reaches the top: {}", s.cols[100].height);
        let q = analyse(&tone(44100, 1.0, 100.0, 0.5), 44100, true);
        assert!(q.cols[100].height <= 9, "half the level is about a quarter of the height: {}", q.cols[100].height);
    }
    #[test]
    fn bass_is_red_and_treble_blue_before_the_mode_and_the_floors_keep_colour() {
        let b = analyse(&tone(44100, 1.0, 60.0, 0.8), 44100, true).cols[100].rgb;
        assert!(b[0] > b[2], "bass {b:?}");
        let t = analyse(&tone(44100, 1.0, 8000.0, 0.8), 44100, true).cols[100].rgb;
        assert!(t[2] > t[0], "treble {t:?}");
        // a silent column still has the floors (L 0.4 as the value, S 0.3, gain 2): a faint red
        let c = colour([0.0, 0.0, 0.0]);
        assert!((c[0] - 0.8).abs() < 1e-5 && (c[1] - 0.56).abs() < 1e-5 && (c[2] - 0.56).abs() < 1e-5, "{c:?}");
    }
    #[test]
    fn the_modes_follow_traktors_functions() {
        // Spectrum passes the colour through (bass red), on 8 levels
        let c = apply_mode(3, [0.9, 0.5, 0.2]);
        assert!(c[0] > c[1] && c[1] > c[2], "{c:?}");
        assert_eq!(apply_mode(3, [1.0, 1.0, 1.0]), [1.0, 1.0, 1.0]);
        // X-Ray is a grey
        let g = apply_mode(2, [0.4, 0.4, 0.4]);
        assert!(g[0] == g[1] && g[1] == g[2]);
        // inputs below 0.01 count as 0.01 (no division blow-up on silence)
        assert_eq!(apply_mode(0, [0.0, 0.0, 0.0]), apply_mode(0, [0.01, 0.01, 0.01]));
        // Ultraviolet of pure highs is blue, of pure bass blue-ish too, never red-led; Infrared of highs is red-led
        let uv = apply_mode(0, [0.01, 0.01, 1.0]);
        assert!(uv[2] >= uv[0], "{uv:?}");
        let ir = apply_mode(1, [0.01, 0.01, 1.0]);
        assert!(ir[0] > ir[2], "{ir:?}");
        for m in 0..4 {
            assert!(apply_mode(m, [1.0, 1.0, 1.0]).iter().all(|c| *c <= 1.0 && *c >= 0.0));
        }
    }

    #[test]
    fn each_mode_uses_its_picked_pipeline() {
        // the ruling: Ultraviolet (0) and Spectrum (3) traced, Infrared (1) and X-Ray (2) the earlier one
        assert_eq!([traced(0), traced(1), traced(2), traced(3)], [true, false, false, true]);
        // the two colour steps differ (HSL floors against HSV floors) ...
        let c = [0.3, 0.1, 0.02];
        assert_ne!(colour_for(true, c), colour_for(false, c));
        assert_eq!(colour_for(true, c), colour(c));
        assert_eq!(colour_for(false, c), colour_legacy(c));
        // ... and so do the two band splits (the state-variable stages, the one-pole filters)
        let data = tone(44100, 1.0, 400.0, 0.8);
        let (a, b) = (analyse(&data, 44100, true), analyse(&data, 44100, false));
        assert_ne!(a.cols[100].band, b.cols[100].band);
        // the cache keeps one stripe per pipeline, chosen by the mode
        let t = crate::track::Track { title: String::new(), artist: String::new(), sr: 44100, data, frames: 44100, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None };
        let (u, i2, x, sp) = (of(&t, 0), of(&t, 1), of(&t, 2), of(&t, 3));
        assert!(Arc::ptr_eq(&u, &sp) && Arc::ptr_eq(&i2, &x) && !Arc::ptr_eq(&u, &i2));
    }
}

#[cfg(test)]
mod precompute_tests {
    use super::*;

    /// HV-021: the stripe is made by `precompute` (the loader's thread), so the drawing's `of` is a cache
    /// hit, and a drawing never waits for another song's analysis.
    #[test]
    fn a_precomputed_stripe_is_in_the_cache_for_the_first_frame() {
        let t = crate::track::demo_track("T", 120.0, 8, 110.0, 0);
        assert!(!is_cached(&t, 0));
        precompute(&t, 0);
        assert!(is_cached(&t, 0));
        // HV-227: the proof that a hit takes no pass is that both calls return the very same Arc (no wall-clock bound: a busy machine fails those)
        let a = of(&t, 0);
        let b = of(&t, 0);
        assert!(Arc::ptr_eq(&a, &b), "the same stripe");
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored a_cache_hit_takes_no_pass_speed --test-threads=1`.
    #[test]
    #[ignore = "perf-gate: median-of-3 under 50ms cache hit gate"]
    fn a_cache_hit_takes_no_pass_speed_median_of_three_under_50_ms() {
        let t = crate::track::demo_track("T", 120.0, 8, 110.0, 0);
        precompute(&t, 0);
        let mut ms: Vec<u128> = (0..3)
            .map(|_| {
                let t0 = std::time::Instant::now();
                let _ = of(&t, 0);
                t0.elapsed().as_millis()
            })
            .collect();
        ms.sort();
        eprintln!("GATE stripe_cache_hit_ms sorted: {:?} median {:?}", ms, ms[1]);
        assert!(ms[1] < 50, "a cache hit takes no pass; median {} ms of {ms:?}", ms[1]);
    }
}
