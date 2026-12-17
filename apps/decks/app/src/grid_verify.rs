//! Measurements of the beat grid and Beat Sync on real audio (`reference/parity/grid-sync-verify.md`).
//!
//! The real files are not in the repository. Every test that needs them is `#[ignore]` and reads the
//! folder from the environment, so a plain `cargo test` never touches them:
//!
//! ```text
//! HARVESTA_AUDIO=C:\Users\nosta\HarvestaTestAudio   (manifest.tsv + the audio files)
//! HARVESTA_OUT=<folder for the CSV files>            (default: <audio>\out)
//! cargo test --release grid_verify -- --ignored --nocapture --test-threads=1
//! ```
//!
//! The helpers below (the onset detector and the grid-against-onsets estimator) are also used by the
//! regression tests that run on synthetic signals.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------- onset detector

/// Mono mix of interleaved stereo.
pub fn mono(data: &[f32]) -> Vec<f32> {
    data.chunks_exact(2).map(|f| 0.5 * (f[0] + f[1])).collect()
}

/// RBJ low-pass biquad, Q = 1/sqrt(2), run in place over `x` (f64).
fn biquad_lp(x: &mut [f64], fc: f64, sr: f64) {
    let w = 2.0 * std::f64::consts::PI * fc / sr;
    let (s, c) = (w.sin(), w.cos());
    let alpha = s / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0);
    let (a1, a2) = (-2.0 * c / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in x.iter_mut() {
        let y = b0 * *v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = *v;
        y2 = y1;
        y1 = y;
        *v = y;
    }
}

/// Kick onset strength per sample: the rise of the low-band (below `fc` Hz, 4th order) amplitude
/// envelope over 2 ms, centred on the sample. Its peaks mark the steepest part of each kick's attack.
pub fn onset_slope(mono: &[f32], sr: u32, fc: f64) -> Vec<f32> {
    let srf = sr as f64;
    let mut y: Vec<f64> = mono.iter().map(|&v| v as f64).collect();
    biquad_lp(&mut y, fc, srf);
    biquad_lp(&mut y, fc, srf);
    let n = y.len();
    let mut p = vec![0.0f64; n + 1];
    for i in 0..n {
        p[i + 1] = p[i] + y[i] * y[i];
    }
    let h = ((0.001 * srf).round() as usize).max(1);
    let env = |c: isize| -> f64 {
        let a = (c - h as isize).clamp(0, n as isize) as usize;
        let b = (c + h as isize).clamp(0, n as isize) as usize;
        if b <= a { 0.0 } else { ((p[b] - p[a]) / (b - a) as f64).max(0.0).sqrt() }
    };
    (0..n as isize).map(|i| (env(i + h as isize) - env(i - h as isize)).max(0.0) as f32).collect()
}

/// Where the grid lines sit against the onsets of the audio.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stat {
    /// Beats that carried a clear onset and agreed with the rest.
    pub n: usize,
    /// Median of (onset time - grid line), ms. Positive: the kicks come after the grid.
    pub median_ms: f64,
    /// Standard deviation of those offsets, ms.
    pub spread_ms: f64,
    /// Share of the used beats within 5 ms of the median.
    pub hit5: f64,
    /// Drift of the offset over the track, ms per minute (a tempo that is slightly off).
    pub drift_ms_min: f64,
    /// Offset extrapolated to the start of the track, ms.
    pub start_ms: f64,
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// Offsets of the kicks from a grid `g0 + k * 60 / bpm` (seconds) over the whole `slope` (from
/// `onset_slope`). Needs at least 16 usable beats.
pub fn grid_vs_onsets(slope: &[f32], sr: f64, g0: f64, bpm: f64) -> Option<Stat> {
    let p = 60.0 / bpm;
    let win = (0.2 * p).min(0.08) * sr;
    let secs = slope.len() as f64 / sr;
    let mut t = g0.rem_euclid(p);
    let mut obs: Vec<(f64, f64, f64)> = Vec::new(); // (grid time, offset ms, strength)
    while t < secs {
        let c = t * sr;
        let (lo, hi) = ((c - win).round() as isize, (c + win).round() as isize);
        if lo >= 1 && (hi as usize) < slope.len() - 1 {
            let (mut bi, mut bv) = (lo as usize, -1.0f32);
            for i in lo as usize..=hi as usize {
                if slope[i] > bv {
                    bv = slope[i];
                    bi = i;
                }
            }
            // parabolic peak position
            let (a, b, d) = (slope[bi - 1] as f64, slope[bi] as f64, slope[bi + 1] as f64);
            let den = a - 2.0 * b + d;
            let frac = if den.abs() > 1e-20 { (0.5 * (a - d) / den).clamp(-0.5, 0.5) } else { 0.0 };
            obs.push((t, ((bi as f64 + frac) / sr - t) * 1000.0, bv as f64));
        }
        t += p;
    }
    if obs.len() < 16 {
        return None;
    }
    let mut st: Vec<f64> = obs.iter().map(|o| o.2).collect();
    st.sort_by(|a, b| a.total_cmp(b));
    let thr = 0.4 * st[(st.len() as f64 * 0.9) as usize];
    let used: Vec<&(f64, f64, f64)> = obs.iter().filter(|o| o.2 >= thr).collect();
    if used.len() < 16 {
        return None;
    }
    let mut center = median(&mut used.iter().map(|o| o.1).collect::<Vec<_>>());
    let mut inl: Vec<&(f64, f64, f64)> = used.clone();
    for _ in 0..3 {
        inl = used.iter().copied().filter(|o| (o.1 - center).abs() < 10.0).collect();
        if inl.len() < 8 {
            return None;
        }
        center = median(&mut inl.iter().map(|o| o.1).collect::<Vec<_>>());
    }
    let n = inl.len() as f64;
    let mean = inl.iter().map(|o| o.1).sum::<f64>() / n;
    let var = inl.iter().map(|o| (o.1 - mean).powi(2)).sum::<f64>() / n;
    let hit5 = inl.iter().filter(|o| (o.1 - center).abs() <= 5.0).count() as f64 / n;
    // least squares line offset = a + b * minutes
    let tm = inl.iter().map(|o| o.0 / 60.0).sum::<f64>() / n;
    let sxx = inl.iter().map(|o| (o.0 / 60.0 - tm).powi(2)).sum::<f64>();
    let sxy = inl.iter().map(|o| (o.0 / 60.0 - tm) * (o.1 - mean)).sum::<f64>();
    let b = if sxx > 1e-9 { sxy / sxx } else { 0.0 };
    Some(Stat { n: inl.len(), median_ms: center, spread_ms: var.sqrt(), hit5, drift_ms_min: b, start_ms: mean - b * tm })
}

// ---------------------------------------------------------------- the audio folder

pub struct Item {
    pub idx: usize,
    pub file: String,
    pub format: String,
    pub bpm: f64,
    pub grid_ms: f64,
    pub orig: String,
}

pub fn audio_dir() -> Option<PathBuf> {
    std::env::var_os("HARVESTA_AUDIO").map(PathBuf::from).filter(|p| p.join("manifest.tsv").exists())
}

pub fn out_dir() -> PathBuf {
    let d = std::env::var_os("HARVESTA_OUT").map(PathBuf::from).unwrap_or_else(|| audio_dir().unwrap_or_default().join("out"));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// manifest.tsv: idx, file, format, Traktor BPM, Traktor grid marker (ms), original path.
pub fn manifest(dir: &Path) -> Vec<Item> {
    let text = std::fs::read_to_string(dir.join("manifest.tsv")).expect("manifest.tsv");
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 6 || !dir.join(f[1]).exists() {
                return None;
            }
            Some(Item { idx: f[0].parse().ok()?, file: f[1].into(), format: f[2].into(), bpm: f[3].parse().ok()?, grid_ms: f[4].parse().ok()?, orig: f[5].into() })
        })
        .collect()
}

/// Run `job` for every item on all cores; results come back in item order.
pub fn parallel<T: Send>(items: &[Item], threads: usize, job: impl Fn(&Item) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<(usize, T)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= items.len() {
                        break;
                    }
                    let r = job(&items[i]);
                    out.lock().unwrap().push((i, r));
                }
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

fn fmt(s: &Option<Stat>) -> String {
    match s {
        Some(s) => format!("{},{:.3},{:.3},{:.3},{:.3},{:.3}", s.n, s.median_ms, s.spread_ms, s.hit5, s.drift_ms_min, s.start_ms),
        None => ",,,,,".into(),
    }
}

/// Print the broadband peak and the low-band (< 150 Hz) level of a stretch of one track as two rows of
/// characters, one per 4 ms, with the grid lines marked: HARVESTA_IDX, HARVESTA_FROM (ms), HARVESTA_LEN (ms).
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR"]
fn inspect_track() {
    let Some(dir) = audio_dir() else { return };
    let idx: usize = std::env::var("HARVESTA_IDX").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let from: f64 = std::env::var("HARVESTA_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let len: f64 = std::env::var("HARVESTA_LEN").ok().and_then(|v| v.parse().ok()).unwrap_or(600.0);
    let items = manifest(&dir);
    let it = items.iter().find(|i| i.idx == idx).expect("idx");
    let d = crate::track::decode_file(&dir.join(&it.file), crate::track::Timeline::Traktor).unwrap();
    let sr = d.sr as f64;
    let tr = crate::track::analyse(String::new(), String::new(), d.sr, d.data);
    let (g_t, bpm_t) = (it.grid_ms, it.bpm);
    let (g_h, bpm_h) = (tr.auto_grid / sr * 1000.0, tr.auto_bpm);
    eprintln!("{} T: g {:.2} ms bpm {:.4}   H: g {:.2} ms bpm {:.4}   delay {:?}", it.file, g_t, bpm_t, g_h, bpm_h, d.delay);
    let m = mono(&tr.data);
    let mut lo: Vec<f64> = m.iter().map(|&v| v as f64).collect();
    biquad_lp(&mut lo, 150.0, sr);
    biquad_lp(&mut lo, 150.0, sr);
    let cell = (0.004 * sr) as usize;
    let n = (len / 4.0) as usize;
    let c0 = (from / 1000.0 * sr) as usize;
    let (mut bb, mut lw) = (String::new(), String::new());
    let (mut tl, mut hl) = (String::new(), String::new());
    let (pt, ph) = (60000.0 / bpm_t, 60000.0 / bpm_h);
    for i in 0..n {
        let a = c0 + i * cell;
        let ms0 = a as f64 / sr * 1000.0;
        let ms1 = ms0 + 4.0;
        let pk = m[a..a + cell].iter().fold(0.0f32, |x, v| x.max(v.abs()));
        let lv = lo[a..a + cell].iter().fold(0.0f64, |x, v| x.max(v.abs()));
        let ch = |v: f64| match (v * 100.0) as u32 { 0 => '.', 1..=2 => ':', 3..=9 => 'o', 10..=29 => 'O', _ => '#' };
        bb.push(ch(pk as f64));
        lw.push(ch(lv));
        // does a grid line fall in this cell?
        let hit = |g: f64, p: f64| { let k = ((ms0 - g) / p).ceil(); g + k * p < ms1 };
        tl.push(if hit(g_t, pt) { 'T' } else { ' ' });
        hl.push(if hit(g_h, ph) { 'H' } else { ' ' });
    }
    eprintln!("from {from} ms, 4 ms per character");
    eprintln!("bb  {bb}");
    eprintln!("lo  {lw}");
    eprintln!("T   {tl}");
    eprintln!("H   {hl}");
}

/// Print the first 150 ms of a file (peak per millisecond) from the gapless and the raw decode.
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR"]
fn inspect_start() {
    let Some(dir) = audio_dir() else { return };
    let items = manifest(&dir);
    let ids: Vec<usize> = std::env::var("HARVESTA_IDX").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    for it in items.iter().filter(|i| ids.contains(&i.idx)) {
        let g = crate::track::decode_file(&dir.join(&it.file), crate::track::Timeline::Gapless).unwrap();
        let r = crate::track::decode_file(&dir.join(&it.file), crate::track::Timeline::Raw).unwrap();
        eprintln!("idx {} {} marker {:.1} ms; frames gapless {} raw {} (diff {})", it.idx, it.file, it.grid_ms, g.data.len() / 2, r.data.len() / 2, r.data.len() as i64 / 2 - g.data.len() as i64 / 2);
        for (name, d) in [("gapless", &g), ("raw    ", &r)] {
            let sr = d.sr as usize;
            let mut s = String::new();
            for ms in 0..120usize {
                let a = ms * sr / 1000;
                let b = (ms + 1) * sr / 1000;
                let pk = d.data[a * 2..b * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                s.push(match (pk * 100.0) as u32 { 0 => '.', 1..=2 => ':', 3..=9 => 'o', 10..=29 => 'O', _ => '#' });
            }
            eprintln!("{name} 0..120 ms: {s}");
        }
    }
}

/// First loud sound of a decode (ms): the first sample whose 0.5 ms peak passes 25 % of the loudest
/// peak in the first two seconds.
pub fn first_sound_ms(data: &[f32], sr: u32) -> f64 {
    let hop = (sr as usize / 2000).max(1);
    let n = (2 * sr as usize).min(data.len() / 2);
    let pk = |a: usize| data[a * 2..((a + hop).min(n)) * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let max = (0..n).step_by(hop).map(pk).fold(0.0f32, f32::max);
    let first = (0..n).step_by(hop).find(|&a| pk(a) >= 0.25 * max).unwrap_or(0);
    // refine to the sample inside that cell
    let lim = 0.25 * max;
    let s = (first..(first + hop).min(n)).find(|&i| data[i * 2].abs().max(data[i * 2 + 1].abs()) >= lim).unwrap_or(first);
    s as f64 * 1000.0 / sr as f64
}

/// First sound of every file, in the gapless and the raw decode, next to Traktor's first marker.
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR"]
fn measure_starts() {
    let Some(dir) = audio_dir() else { return };
    let items = manifest(&dir);
    let rows = parallel(&items, 12, |it| {
        let p = dir.join(&it.file);
        let g = crate::track::decode_file(&p, crate::track::Timeline::Gapless).unwrap();
        let r = crate::track::decode_file(&p, crate::track::Timeline::Raw).unwrap();
        let t = crate::track::decode_file(&p, crate::track::Timeline::Traktor).unwrap();
        format!(
            "{},{},{},{:.3},{:.3},{:.3},{:.3},{}",
            it.idx, it.format, g.delay.map(|d| d.to_string()).unwrap_or_default(), it.grid_ms, first_sound_ms(&g.data, g.sr), first_sound_ms(&r.data, r.sr), first_sound_ms(&t.data, t.sr), g.sr
        )
    });
    let tag = std::env::var("HARVESTA_TAG").unwrap_or_default();
    let p = out_dir().join(format!("starts{tag}.csv"));
    std::fs::write(&p, format!("idx,format,delay,marker_ms,first_gapless_ms,first_raw_ms,first_traktor_ms,sr\n{}\n", rows.join("\n"))).unwrap();
}

/// Analysis of one decode: Harvesta's autogrid, and both grids against the audio.
struct GridRow {
    bpm_h: f64,
    g_h_ms: f64,
    d_first: f64,
    d_mid: f64,
    s_t: Option<Stat>,
    s_h: Option<Stat>,
}

fn grid_row(it: &Item, d: crate::track::Decoded) -> GridRow {
    let sr = d.sr;
    let frames = d.data.len() / 2;
    let tr = crate::track::analyse(String::new(), String::new(), sr, d.data);
    let (bpm_h, g_h) = (tr.auto_bpm, tr.auto_grid / sr as f64);
    let (bpm_t, g_t) = (it.bpm, it.grid_ms / 1000.0);
    // phase difference at the first beat, with Traktor's beat length, and at mid-track
    let wrap = |x: f64, p: f64| (x + p / 2.0).rem_euclid(p) - p / 2.0;
    let pt = 60.0 / bpm_t;
    let d_first = wrap(g_h - g_t, pt) * 1000.0;
    let mid = 0.5 * frames as f64 / sr as f64;
    let ph = |g: f64, b: f64| ((mid - g) * b / 60.0).rem_euclid(1.0);
    let d_mid = wrap((ph(g_h, bpm_h) - ph(g_t, bpm_t)) * pt, pt) * 1000.0;
    let sl = onset_slope(&mono(&tr.data), sr, 120.0);
    GridRow { bpm_h, g_h_ms: g_h * 1000.0, d_first, d_mid, s_t: grid_vs_onsets(&sl, sr as f64, g_t, bpm_t), s_h: grid_vs_onsets(&sl, sr as f64, g_h, bpm_h) }
}

fn grid_cols(r: &GridRow) -> String {
    format!("{:.3},{:.3},{:.3},{:.3},{},{}", r.bpm_h, r.g_h_ms, r.d_first, r.d_mid, fmt(&r.s_t), fmt(&r.s_h))
}

fn grid_header(p: &str) -> String {
    let st = |g: &str| ["n", "med", "sd", "hit5", "drift", "start"].iter().map(|c| format!("{p}{g}_{c}")).collect::<Vec<_>>().join(",");
    format!("{p}bpm_h,{p}g_h_ms,{p}d_first,{p}d_mid,{},{}", st("T"), st("H"))
}

/// Measurements 1 and 2: Harvesta's autogrid against Traktor's, and both against the audio, once
/// with the gapless decode the app used before (G) and once with the Traktor timeline (T).
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR"]
fn measure_grids() {
    use crate::track::Timeline;
    let Some(dir) = audio_dir() else { eprintln!("HARVESTA_AUDIO not set"); return };
    let items = manifest(&dir);
    eprintln!("{} files", items.len());
    let t0 = std::time::Instant::now();
    let rows = parallel(&items, 12, |it| {
        let path = dir.join(&it.file);
        let g = match crate::track::decode_file(&path, Timeline::Gapless) {
            Ok(d) => d,
            Err(e) => return format!("{},{},ERR {e}", it.idx, it.file),
        };
        let t = crate::track::decode_file(&path, Timeline::Traktor).unwrap();
        let (sr, delay, padding, lead) = (g.sr, g.delay.map(|d| d.to_string()).unwrap_or_default(), g.padding.map(|d| d.to_string()).unwrap_or_default(), t.lead);
        let secs = g.data.len() as f64 / 2.0 / sr as f64;
        let (rg, rt) = (grid_row(it, g), grid_row(it, t));
        format!("{},{},{},{},{},{},{},{:.1},{:.3},{:.3},{},{}", it.idx, it.file, it.format, sr, delay, padding, lead, secs, it.bpm, it.grid_ms, grid_cols(&rg), grid_cols(&rt))
    });
    let hdr = format!("idx,file,format,sr,delay,padding,lead,secs,bpm_t,g_t_ms,{},{}", grid_header("G_"), grid_header("T_"));
    let tag = std::env::var("HARVESTA_TAG").unwrap_or_default();
    let p = out_dir().join(format!("grids{tag}.csv"));
    std::fs::write(&p, format!("{hdr}\n{}\n", rows.join("\n"))).unwrap();
    eprintln!("wrote {} in {:?}", p.display(), t0.elapsed());
}

/// rc.40 Automatic BPM range: every track's tempo comb over 50-250 BPM (0.05 steps), as its
/// local maxima (the 16 highest, "bpm:score"), with Traktor's tempo (the user's Traktor 3.11.1
/// analysed with BPM Range Automatic, Browser.BPMRange.Mode 9). Read-only on the audio copy.
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR"]
fn dump_tempo_peaks() {
    use crate::track::Timeline;
    let Some(dir) = audio_dir() else { eprintln!("HARVESTA_AUDIO not set"); return };
    let items = manifest(&dir);
    let t0 = std::time::Instant::now();
    let rows = parallel(&items, 12, |it| {
        let path = dir.join(&it.file);
        let g = match crate::track::decode_file(&path, Timeline::Gapless) {
            Ok(d) => d,
            Err(e) => return format!("{},{},ERR {e}", it.idx, it.bpm),
        };
        let env = crate::track::tempo_env(&g.data, g.sr);
        let odf = crate::track::tempo_odf(&env);
        let fps = g.sr as f64 / 512.0;
        let n = ((250.0 - 50.0) / 0.05) as usize + 1;
        let sc: Vec<f64> = (0..n).map(|i| crate::track::comb_score(&odf, fps, 50.0 + i as f64 * 0.05)).collect();
        let mut peaks: Vec<(f64, f64)> = (1..n - 1).filter(|&i| sc[i] >= sc[i - 1] && sc[i] > sc[i + 1]).map(|i| (50.0 + i as f64 * 0.05, sc[i])).collect();
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        peaks.truncate(16);
        let p: Vec<String> = peaks.iter().map(|(b, s)| format!("{b:.2}:{s:.6e}")).collect();
        format!("{},{},{}", it.idx, it.bpm, p.join(" "))
    });
    let p = out_dir().join("tempo_peaks.csv");
    std::fs::write(&p, format!("idx,bpm_t,peaks\n{}\n", rows.join("\n"))).unwrap();
    eprintln!("wrote {} in {:?}", p.display(), t0.elapsed());
}

/// rc.40: the full analysis with BPM Range Standard 85-170 and with Automatic, per track, against
/// Traktor's tempo (the user's Traktor 3.11.1, Automatic). Read-only on the audio copy; writes
/// bpm_automatic.csv and prints the agreement (same tempo within 2 %, and within 0.02 BPM).
#[test]
#[ignore = "env: requires HARVESTA_AUDIO_DIR + Traktor NML"]
fn automatic_against_traktor() {
    automatic_against_traktor_run();
}

/// HV-183: the same check, run only when HARVESTA_HV183_COLLECTION is set (the build wrapper can't pass
/// `--ignored`); HARVESTA_AUDIO names the audio copy as above.
#[test]
fn hv183_automatic_against_traktor() {
    if std::env::var_os("HARVESTA_HV183_COLLECTION").is_some() {
        automatic_against_traktor_run();
    }
}

fn automatic_against_traktor_run() {
    use crate::track::Timeline;
    let Some(dir) = audio_dir() else { eprintln!("HARVESTA_AUDIO not set"); return };
    let items = manifest(&dir);
    let rows = parallel(&items, 12, |it| {
        let path = dir.join(&it.file);
        let Ok(d) = crate::track::decode_file(&path, Timeline::Traktor) else { return (it.idx, it.bpm, 0.0, 0.0) };
        let s = crate::track::with_bpm_range(Some((85.0, 170.0)), || crate::track::analyse(String::new(), String::new(), d.sr, d.data.clone()).bpm);
        let a = crate::track::with_automatic(|| crate::track::analyse(String::new(), String::new(), d.sr, d.data).bpm);
        (it.idx, it.bpm, s, a)
    });
    let near = |h: f64, t: f64| (h / t - 1.0).abs() < 0.02;
    let exact = |h: f64, t: f64| (h - t).abs() < 0.02;
    let n = rows.len();
    let (s2, a2) = (rows.iter().filter(|r| near(r.2, r.1)).count(), rows.iter().filter(|r| near(r.3, r.1)).count());
    let (s0, a0) = (rows.iter().filter(|r| exact(r.2, r.1)).count(), rows.iter().filter(|r| exact(r.3, r.1)).count());
    let changed: Vec<String> = rows.iter().filter(|r| (r.2 - r.3).abs() > 0.01).map(|r| format!("{}: Traktor {:.2}, Standard {:.2}, Automatic {:.2}", r.0, r.1, r.2, r.3)).collect();
    let off: Vec<String> = rows.iter().filter(|r| !near(r.3, r.1)).map(|r| format!("{}: Traktor {:.2}, Automatic {:.2}", r.0, r.1, r.3)).collect();
    let csv: Vec<String> = rows.iter().map(|r| format!("{},{:.3},{:.3},{:.3}", r.0, r.1, r.2, r.3)).collect();
    std::fs::write(out_dir().join("bpm_automatic.csv"), format!("idx,traktor,standard,automatic\n{}\n", csv.join("\n"))).unwrap();
    eprintln!("{n} tracks: same tempo as Traktor (2 %): Standard {s2}, Automatic {a2}; within 0.02 BPM: Standard {s0}, Automatic {a0}");
    eprintln!("Automatic differs from Standard on {}: {changed:?}", changed.len());
    eprintln!("Automatic not at Traktor's tempo: {off:?}");
}

/// rc.43: the decoded mix of a file (as a Track Deck plays it, no gain) per second: RMS and peak in
/// dBFS over the first HARVESTA_SECS seconds (default 25). For comparing a loopback recording of
/// another player with the file itself. Read only.
#[test]
#[ignore = "env: requires HARVESTA_FILE"]
fn file_level_per_second() {
    let Some(f) = std::env::var_os("HARVESTA_FILE") else { return };
    let secs: usize = std::env::var("HARVESTA_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(25);
    let d = crate::track::decode_file(std::path::Path::new(&f), crate::track::Timeline::Gapless).unwrap();
    let sr = d.sr as usize;
    let db = |x: f64| 20.0 * x.max(1e-9).log10();
    // HARVESTA_STEP_MS (default 1000): the window length
    let step: usize = std::env::var("HARVESTA_STEP_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
    let n = secs * 1000 / step;
    for s in 0..n {
        let (a0, a1) = (s * step * sr / 1000, (s + 1) * step * sr / 1000);
        let seg = &d.data[(a0 * 2).min(d.data.len())..(a1 * 2).min(d.data.len())];
        if seg.is_empty() {
            break;
        }
        let ms = seg.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / seg.len() as f64;
        let pk = seg.iter().fold(0.0f32, |m, x| m.max(x.abs())) as f64;
        eprintln!("LV {s} {:.2} {:.2}", db(ms.sqrt()), db(pk));
    }
}
