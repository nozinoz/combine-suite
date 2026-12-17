//! HV-059 fitting harness (test-only): renders Harvesta's effects offline with the same input and
//! settings as a Traktor capture and compares them with it: level per window, third-octave band
//! response, decay time and the D/W law. Nothing here runs in the app.
//!
//! Capture folder (set `HV_FXFIT_DIR`; see reference/fx-measure/FITTING.md):
//! - `input.wav`: the test signal that was played (any rate; resampled to the capture's rate).
//! - `manifest.csv`, header line required, columns:
//!   `file,effect,k1,k2,k3,dw,b1,b2,b3,bpm,offset_s,beat0`
//!   (`effect` = the FxKind name in lower case, e.g. `reverbt3`, `tapedelay`; knobs and D/W 0..1;
//!   buttons 0/1; `offset_s` = seconds to drop from the start of the capture so that its sample 0
//!   is the input's sample 0; `beat0` = the clock beat at input sample 0, for LFO phase).
//!   A row with effect `dry` is the same input captured with the unit off: the reference for every
//!   level and band (without one, `input.wav` is the reference).
//! - `windows.txt` (optional): lines `name start_s end_s` for noise, burst, tone, sweep.
//!   Defaults are the 8 Nov test file: noise 4-8, burst 8.0-8.25, tone 12-20, sweep 20-28.
//!
//! Run: `cargo test --release fxfit_report -- --ignored --nocapture` with `HV_FXFIT_DIR` set.
//! Optional: `HV_FXFIT_OUT=report.csv`, `HV_FXFIT_BANDS=1` (per-band lines),
//! `HV_FXFIT_SCAN=1` (search the LFO beat offset per pass for modulated effects).

use std::collections::HashMap;
use std::path::Path;

use rustfft::{FftPlanner, num_complex::Complex};

use crate::fx::{Clock, FxKind, FxProc, Params, ALL_FX};

// ---- WAV ----------------------------------------------------------------------------------------

/// Stereo samples and the rate of a WAV (PCM 16/24/32 or float32; mono is duplicated).
pub struct Wav {
    pub sr: u32,
    pub ch: Vec<[f32; 2]>,
}

pub fn read_wav(path: &Path) -> Result<Wav, String> {
    let d = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err(format!("{}: not a WAV", path.display()));
    }
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let n = u32::from_le_bytes(d[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &d[i + 8..(i + 8 + n).min(d.len())];
        if id == b"fmt " {
            fmt = Some(body);
        } else if id == b"data" {
            data = Some(body);
        }
        i += 8 + n + (n & 1);
    }
    let (f, data) = (fmt.ok_or("no fmt chunk")?, data.ok_or("no data chunk")?);
    let tag = u16::from_le_bytes([f[0], f[1]]);
    let nch = u16::from_le_bytes([f[2], f[3]]) as usize;
    let sr = u32::from_le_bytes(f[4..8].try_into().unwrap());
    let bits = u16::from_le_bytes([f[14], f[15]]) as usize;
    let tag = if tag == 0xFFFE && f.len() >= 26 { u16::from_le_bytes([f[24], f[25]]) } else { tag };
    let bytes = bits / 8;
    let frame = bytes * nch;
    let mut ch = Vec::with_capacity(data.len() / frame.max(1));
    for fr in data.chunks_exact(frame) {
        let s = |c: usize| -> f32 {
            let b = &fr[c * bytes..(c + 1) * bytes];
            match (tag, bits) {
                (1, 16) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
                (1, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8388608.0,
                (1, 32) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2147483648.0,
                (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                _ => 0.0,
            }
        };
        let l = s(0);
        ch.push([l, if nch > 1 { s(1) } else { l }]);
    }
    if !matches!((tag, bits), (1, 16) | (1, 24) | (1, 32) | (3, 32)) {
        return Err(format!("{}: unsupported WAV format {tag}/{bits}", path.display()));
    }
    Ok(Wav { sr, ch })
}

fn resample(x: &[[f32; 2]], from: u32, to: u32) -> Vec<[f32; 2]> {
    if from == to {
        return x.to_vec();
    }
    let n = (x.len() as f64 * to as f64 / from as f64) as usize;
    (0..n)
        .map(|i| {
            let p = i as f64 * from as f64 / to as f64;
            let (a, f) = (p as usize, (p - p.floor()) as f32);
            let b = (a + 1).min(x.len() - 1);
            [x[a][0] + (x[b][0] - x[a][0]) * f, x[a][1] + (x[b][1] - x[a][1]) * f]
        })
        .collect()
}

// ---- manifest -----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Pass {
    pub file: String,
    pub effect: String,
    pub k: [f32; 3],
    pub dw: f32,
    pub b: [bool; 3],
    pub bpm: f64,
    pub offset_s: f32,
    pub beat0: f64,
}

pub fn kind_by_name(name: &str) -> Option<FxKind> {
    let n = name.to_lowercase().replace([' ', '_', '-'], "");
    ALL_FX.iter().copied().find(|k| format!("{k:?}").to_lowercase() == n)
}

pub fn parse_manifest(text: &str) -> Result<Vec<Pass>, String> {
    let mut out = Vec::new();
    for (ln, line) in text.lines().enumerate().skip(1) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let c: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if c.len() < 6 {
            return Err(format!("manifest line {}: need file,effect,k1,k2,k3,dw,...", ln + 1));
        }
        let f = |i: usize, d: f64| -> f64 { c.get(i).and_then(|s| s.parse().ok()).unwrap_or(d) };
        out.push(Pass {
            file: c[0].into(),
            effect: c[1].to_lowercase(),
            k: [f(2, 0.0) as f32, f(3, 0.0) as f32, f(4, 0.0) as f32],
            dw: f(5, 1.0) as f32,
            b: [f(6, 0.0) > 0.5, f(7, 0.0) > 0.5, f(8, 0.0) > 0.5],
            bpm: f(9, 125.0),
            offset_s: f(10, 0.0) as f32,
            beat0: f(11, 0.0),
        });
    }
    Ok(out)
}

// ---- rendering ----------------------------------------------------------------------------------

/// Render `x` through one effect (Single mode, `start()` at sample 0) and return (L+R)/2, the way
/// the Traktor captures were measured.
pub fn render(kind: FxKind, p: &Pass, x: &[[f32; 2]], sr: u32, beat0: f64) -> Vec<f32> {
    let mut fx = FxProc::new(kind, sr as f32);
    if std::env::var("HV_FXFIT_NEW").is_ok() {
        fx.set_meta(true);
    }
    fx.start();
    let par = Params { k: p.k, b: p.b, dw: p.dw };
    let step = p.bpm / 60.0 / sr as f64;
    x.iter()
        .enumerate()
        .map(|(n, s)| {
            let c = Clock { bpm: p.bpm, beat: beat0 + n as f64 * step, sr: sr as f32 };
            let o = fx.tick(*s, &par, &c);
            0.5 * (o[0] + o[1])
        })
        .collect()
}

// ---- analysis -----------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Windows {
    pub noise: (f32, f32),
    pub burst: (f32, f32),
    pub tone: (f32, f32),
    pub sweep: (f32, f32),
}
impl Default for Windows {
    fn default() -> Self {
        Windows { noise: (4.0, 8.0), burst: (8.0, 8.25), tone: (12.0, 20.0), sweep: (20.0, 28.0) }
    }
}

fn seg(x: &[f32], sr: u32, w: (f32, f32)) -> &[f32] {
    let a = ((w.0 * sr as f32) as usize).min(x.len());
    let b = ((w.1 * sr as f32) as usize).min(x.len());
    &x[a..b.max(a)]
}

pub fn rms_db(x: &[f32]) -> f32 {
    if x.is_empty() {
        return -120.0;
    }
    let e: f64 = x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64;
    (10.0 * e.max(1e-12).log10()) as f32
}

/// Third-octave band centres, 31.5 Hz .. 16 kHz.
pub fn band_centres() -> Vec<f32> {
    (-15..=13).map(|n| 1000.0 * 2f32.powf(n as f32 / 3.0)).collect()
}

/// Welch power per third-octave band (dB).
pub fn bands_db(x: &[f32], sr: u32) -> Vec<f32> {
    bands_db_w(x, sr, &band_centres(), 1.0 / 6.0)
}

/// Octave band centres of the 8 Nov captures: 31.5 Hz .. 16 kHz (`resp_noise` in the JSON files).
pub fn octave_centres() -> Vec<f32> {
    (0..10).map(|m| 31.5 * 2f32.powi(m)).collect()
}

/// Welch power per band of half-width `hw` octaves around each centre (dB).
pub fn bands_db_w(x: &[f32], sr: u32, centres: &[f32], hw: f32) -> Vec<f32> {
    const N: usize = 8192;
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).collect();
    let mut psd = vec![0f64; N / 2];
    let mut cnt = 0;
    let mut i = 0;
    while i + N <= x.len() {
        let mut b: Vec<Complex<f32>> = (0..N).map(|j| Complex::new(x[i + j] * win[j], 0.0)).collect();
        fft.process(&mut b);
        for (k, p) in psd.iter_mut().enumerate() {
            *p += b[k].norm_sqr() as f64;
        }
        cnt += 1;
        i += N / 2;
    }
    let hz = sr as f32 / N as f32;
    centres
        .iter()
        .map(|fc| {
            let (lo, hi) = (fc / 2f32.powf(hw), fc * 2f32.powf(hw));
            let s: f64 = psd
                .iter()
                .enumerate()
                .filter(|(k, _)| {
                    let f = *k as f32 * hz;
                    f >= lo && f < hi
                })
                .map(|(_, p)| *p)
                .sum();
            (10.0 * (s / cnt.max(1) as f64).max(1e-30).log10()) as f32
        })
        .collect()
}

/// Decay time to -60 dB from a Schroeder fit between -5 and -25 dB, after the burst's end.
/// None when the tail is too short or too weak to fit.
pub fn rt60(x: &[f32], sr: u32, burst_end: f32, until: f32) -> Option<f32> {
    let t = seg(x, sr, (burst_end, until));
    if t.len() < sr as usize / 4 {
        return None;
    }
    let mut e: Vec<f64> = t.iter().map(|v| (*v as f64).powi(2)).collect();
    for i in (0..e.len() - 1).rev() {
        e[i] += e[i + 1];
    }
    let e0 = e[0].max(1e-30);
    let curve: Vec<f64> = e.iter().map(|v| 10.0 * (v / e0).max(1e-30).log10()).collect();
    let (i5, i25) = (curve.iter().position(|v| *v <= -5.0)?, curve.iter().position(|v| *v <= -25.0)?);
    if i25 <= i5 + 10 {
        return None;
    }
    let n = (i25 - i5) as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for i in i5..i25 {
        let (xx, yy) = (i as f64 / sr as f64, curve[i]);
        sx += xx;
        sy += yy;
        sxx += xx * xx;
        sxy += xx * yy;
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    (slope < -0.5).then(|| (-60.0 / slope) as f32)
}

/// What is compared for one pass.
#[derive(Clone, Debug)]
pub struct Metrics {
    pub noise_db: f32,
    pub tone_db: f32,
    pub burst_db: f32,
    /// Band response (output / reference) in dB, third octaves, noise window.
    pub resp: Vec<f32>,
    /// Same on the sweep window (time-averaged, so only its broad shape means anything).
    pub sweep: Vec<f32>,
    pub rt60: Option<f32>,
}

pub fn measure(out: &[f32], reference: &[f32], sr: u32, w: &Windows) -> Metrics {
    let diff = |a: Vec<f32>, b: Vec<f32>| a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<f32>>();
    let lv = |win: (f32, f32)| rms_db(seg(out, sr, win)) - rms_db(seg(reference, sr, win));
    Metrics {
        noise_db: lv(w.noise),
        tone_db: lv(w.tone),
        burst_db: lv(w.burst),
        resp: diff(bands_db(seg(out, sr, w.noise), sr), bands_db(seg(reference, sr, w.noise), sr)),
        sweep: diff(bands_db(seg(out, sr, w.sweep), sr), bands_db(seg(reference, sr, w.sweep), sr)),
        rt60: rt60(out, sr, w.burst.1, w.tone.0 - 0.1),
    }
}

/// RMS of the difference between two band responses over bands where the reference is audible
/// (both above -60 dB re the dry: below that it is measurement floor).
pub fn rms_diff(a: &[f32], b: &[f32]) -> f32 {
    let v: Vec<f32> = a.iter().zip(b).filter(|(x, y)| **x > -60.0 || **y > -60.0).map(|(x, y)| (x - y).powi(2)).collect();
    if v.is_empty() { 0.0 } else { (v.iter().sum::<f32>() / v.len() as f32).sqrt() }
}

/// The comparison of one pass (Traktor capture vs Harvesta render).
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub band_rms: f32,
    pub worst_band: (f32, f32),
    pub sweep_rms: f32,
    pub noise_d: f32,
    pub tone_d: f32,
    pub burst_d: f32,
    pub rt60: (Option<f32>, Option<f32>),
    pub beat0: f64,
}

impl Row {
    pub fn ok(&self) -> bool {
        self.band_rms <= 1.0 && self.noise_d.abs() <= 1.0 && self.tone_d.abs() <= 1.0
    }
}

pub fn compare(label: &str, t: &Metrics, h: &Metrics, beat0: f64) -> Row {
    let c = band_centres();
    let worst = t.resp.iter().zip(&h.resp).enumerate().map(|(i, (a, b))| (c[i], b - a)).max_by(|x, y| x.1.abs().total_cmp(&y.1.abs())).unwrap_or((0.0, 0.0));
    Row {
        label: label.into(),
        band_rms: rms_diff(&t.resp, &h.resp),
        worst_band: worst,
        sweep_rms: rms_diff(&t.sweep, &h.sweep),
        noise_d: h.noise_db - t.noise_db,
        tone_d: h.tone_db - t.tone_db,
        burst_d: h.burst_db - t.burst_db,
        rt60: (t.rt60, h.rt60),
        beat0,
    }
}

fn is_modulated(k: FxKind) -> bool {
    use FxKind::*;
    matches!(k, Flanger | FlangerPulse | FlangerFlux | FilterLfo | FilterPulse | Filter92Lfo | Filter92Pulse | Phaser | PhaserPulse | PhaserFlux | Gater | AutoBouncer)
}

fn windows_from(dir: &Path) -> Windows {
    let mut w = Windows::default();
    if let Ok(t) = std::fs::read_to_string(dir.join("windows.txt")) {
        for l in t.lines() {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() == 3 {
                if let (Ok(a), Ok(b)) = (p[1].parse::<f32>(), p[2].parse::<f32>()) {
                    match p[0] {
                        "noise" => w.noise = (a, b),
                        "burst" => w.burst = (a, b),
                        "tone" => w.tone = (a, b),
                        "sweep" => w.sweep = (a, b),
                        _ => {}
                    }
                }
            }
        }
    }
    w
}

/// Compare every pass of a capture folder with Harvesta's render. `scan`: search the LFO beat
/// offset (0..4 beats) per modulated pass, as the captures do not control the LFO phase.
pub fn run_folder(dir: &Path, scan: bool, bands: bool) -> Result<Vec<Row>, String> {
    let man = parse_manifest(&std::fs::read_to_string(dir.join("manifest.csv")).map_err(|e| format!("manifest.csv: {e}"))?)?;
    let input = read_wav(&dir.join("input.wav"))?;
    let w = windows_from(dir);
    let mut cache: HashMap<String, (Vec<f32>, u32)> = HashMap::new();
    let mut load = |file: &str, off: f32| -> Result<(Vec<f32>, u32), String> {
        let key = format!("{file}@{off}");
        if let Some(v) = cache.get(&key) {
            return Ok(v.clone());
        }
        let wv = read_wav(&dir.join(file))?;
        let skip = (off * wv.sr as f32) as usize;
        let m: Vec<f32> = wv.ch.iter().skip(skip).map(|s| 0.5 * (s[0] + s[1])).collect();
        cache.insert(key, (m.clone(), wv.sr));
        Ok((m, wv.sr))
    };
    let dry_pass = man.iter().find(|p| p.effect == "dry");
    let mut rows = Vec::new();
    for p in man.iter().filter(|p| p.effect != "dry") {
        let Some(kind) = kind_by_name(&p.effect) else {
            eprintln!("skip {}: unknown effect '{}'", p.file, p.effect);
            continue;
        };
        let (cap, sr) = load(&p.file, p.offset_s)?;
        let x = resample(&input.ch, input.sr, sr);
        let reference: Vec<f32> = match dry_pass {
            Some(d) => load(&d.file, d.offset_s)?.0,
            None => x.iter().map(|s| 0.5 * (s[0] + s[1])).collect(),
        };
        let tm = measure(&cap, &reference, sr, &w);
        let x_ref: Vec<f32> = x.iter().map(|s| 0.5 * (s[0] + s[1])).collect();
        let try_beat = |b0: f64| -> (Metrics, Row) {
            let h = measure(&render(kind, p, &x, sr, b0), &x_ref, sr, &w);
            let r = compare("", &tm, &h, b0);
            (h, r)
        };
        let mut best = try_beat(p.beat0);
        if scan && is_modulated(kind) {
            for i in 1..16 {
                let cand = try_beat(p.beat0 + i as f64 * 0.25);
                if cand.1.band_rms < best.1.band_rms {
                    best = cand;
                }
            }
        }
        let mut row = best.1;
        row.label = format!("{} k={:.2}/{:.2}/{:.2} dw={:.2}", p.effect, p.k[0], p.k[1], p.k[2], p.dw);
        if bands {
            let c = band_centres();
            for (i, fc) in c.iter().enumerate() {
                println!("  {:>6.0} Hz  traktor {:>6.1}  harvesta {:>6.1}  d {:>+5.1}", fc, tm.resp[i], best.0.resp[i], best.0.resp[i] - tm.resp[i]);
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

pub fn format_rows(rows: &[Row]) -> String {
    let mut s = String::from("pass,band_rms_db,worst_hz,worst_db,sweep_rms_db,noise_d_db,tone_d_db,burst_d_db,rt60_traktor_s,rt60_harvesta_s,beat0,ok\n");
    for r in rows {
        let f = |v: Option<f32>| v.map(|x| format!("{x:.2}")).unwrap_or_default();
        s += &format!(
            "{},{:.2},{:.0},{:+.2},{:.2},{:+.2},{:+.2},{:+.2},{},{},{:.2},{}\n",
            r.label, r.band_rms, r.worst_band.0, r.worst_band.1, r.sweep_rms, r.noise_d, r.tone_d, r.burst_d, f(r.rt60.0), f(r.rt60.1), r.beat0, r.ok()
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, sr: u32, x: &[f32]) {
        let mut d = Vec::new();
        let n = (x.len() * 2 * 2) as u32;
        d.extend(b"RIFF");
        d.extend((36 + n).to_le_bytes());
        d.extend(b"WAVEfmt ");
        d.extend(16u32.to_le_bytes());
        d.extend([1, 0, 2, 0]);
        d.extend(sr.to_le_bytes());
        d.extend((sr * 4).to_le_bytes());
        d.extend([4, 0, 16, 0]);
        d.extend(b"data");
        d.extend(n.to_le_bytes());
        for v in x {
            let s = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
            d.extend(s.to_le_bytes());
            d.extend(s.to_le_bytes());
        }
        std::fs::write(path, d).unwrap();
    }

    /// Run the harness on a capture folder (`HV_FXFIT_DIR`) and print the table.
    #[test]
    #[ignore = "env: requires HV_FXFIT_DIR audio fixtures"]
    fn fxfit_report() {
        let Ok(dir) = std::env::var("HV_FXFIT_DIR") else {
            println!("set HV_FXFIT_DIR to a capture folder (see reference/fx-measure/FITTING.md)");
            return;
        };
        let rows = run_folder(Path::new(&dir), std::env::var("HV_FXFIT_SCAN").is_ok(), std::env::var("HV_FXFIT_BANDS").is_ok()).unwrap();
        let csv = format_rows(&rows);
        println!("{csv}");
        if let Ok(o) = std::env::var("HV_FXFIT_OUT") {
            std::fs::write(o, csv).unwrap();
        }
    }


    /// Reverb / Reverb T3 against the 8 Nov octave-band targets (reference/fx-measure/targets_8nov.csv),
    /// old comb tank vs the FDN. Needs the 8 Nov test file (HV_FXFIT_SIG, default the mini PC copy).
    #[test]
    #[ignore = "env: requires HV_FXFIT_SIG WAV fixture"]
    fn fdn_fit_report() {
        let sig = std::env::var("HV_FXFIT_SIG").unwrap_or("C:/HvCapture/cap1114/sig/fxtest120.wav".into());
        let Ok(w) = read_wav(Path::new(&sig)) else { println!("no test file {sig}"); return };
        let sr = 44100;
        let x = resample(&w.ch, w.sr, sr);
        let xm: Vec<f32> = x.iter().map(|s| 0.5 * (s[0] + s[1])).collect();
        let win = Windows::default();
        let cen = octave_centres();
        let oct = |y: &[f32]| -> Vec<f32> {
            let a = bands_db_w(seg(y, sr, win.noise), sr, &cen, 0.5);
            let b = bands_db_w(seg(&xm, sr, win.noise), sr, &cen, 0.5);
            a.iter().zip(b).map(|(p, q)| p - q).collect()
        };
        let csv = include_str!("../../reference/fx-measure/targets_8nov.csv");
        for eff in ["reverb", "reverbt3", "iceverb", "tapedelay", "rampdelay"] {
            for (setting, kv, dw) in [("min", 0.0f32, 1.0f32), ("mid", 0.5, 1.0), ("max", 1.0, 1.0), ("dw50", 0.5, 0.5)] {
                let line = csv.lines().find(|l| l.starts_with(&format!("{eff},{setting},"))).unwrap();
                let v: Vec<f32> = line.split(',').skip(2).map(|s| s.parse().unwrap_or(f32::NAN)).collect();
                let target = &v[3..13];
                let p = Pass { file: String::new(), effect: eff.into(), k: [kv; 3], dw, b: [false; 3], bpm: 125.0, offset_s: 0.0, beat0: 0.0 };
                let kind = kind_by_name(eff).unwrap();
                for mode in 0..3 {
                    
                    let fdn = mode == 1;
                    let mut fx = FxProc::new(kind, sr as f32);
                    fx.set_fdn(fdn);
                    fx.set_meta(mode == 2);
                    fx.start();
                    let par = Params { k: p.k, b: p.b, dw: p.dw };
                    let o: Vec<f32> = x.iter().enumerate().map(|(n, s)| {
                        let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / sr as f64, sr: sr as f32 };
                        let r = fx.tick(*s, &par, &c);
                        0.5 * (r[0] + r[1])
                    }).collect();
                    let r = oct(&o);
                    let lv = rms_db(seg(&o, sr, win.noise)) - rms_db(seg(&xm, sr, win.noise));
                    let rt = rt60(&o, sr, win.burst.1, win.tone.0 - 0.1);
                    println!("{eff:9} {setting:5} {} rms {:4.1} dB  noise {:+5.1} (traktor {:+5.1})  rt60 {:?} (traktor {:.1})", ["old", "fdn", "meta"][mode],
                        rms_diff(&r, target), lv, v[1], rt.map(|t| (t * 10.0).round() / 10.0), v[2]);
                    if mode > 0 {
                        println!("   traktor {:?}", target.iter().map(|t| t.round() as i32).collect::<Vec<_>>());
                        println!("   fdn     {:?}", r.iter().map(|t| t.round() as i32).collect::<Vec<_>>());
                    }
                }
            }
        }
    }

    /// Coordinate-descent fit of the FDN's shaping to the 8 Nov targets (HV_FDN_KIND=reverb|reverbt3).
    #[test]
    #[ignore = "env: requires HV_FXFIT_SIG WAV fixture"]
    fn fdn_fit_run() {
        use crate::fx::{FdnTune, FDN_OVERRIDE};
        let sig = std::env::var("HV_FXFIT_SIG").unwrap_or("C:/HvCapture/cap1114/sig/fxtest120.wav".into());
        let Ok(w) = read_wav(Path::new(&sig)) else { println!("no test file {sig}"); return };
        let sr = 44100;
        let mut x = resample(&w.ch, w.sr, sr);
        x.truncate(12 * sr as usize);
        let xm: Vec<f32> = x.iter().map(|s| 0.5 * (s[0] + s[1])).collect();
        let win = Windows::default();
        let cen = octave_centres();
        let dry = bands_db_w(seg(&xm, sr, win.noise), sr, &cen, 0.5);
        let eff = std::env::var("HV_FDN_KIND").unwrap_or("reverb".into());
        let kind = kind_by_name(&eff).unwrap();
        let csv = include_str!("../../reference/fx-measure/targets_8nov.csv");
        let targets: Vec<(f32, Vec<f32>, f32, f32)> = ["min", "mid", "max"]
            .iter()
            .zip([0.0f32, 0.5, 1.0])
            .map(|(st, kv)| {
                let l = csv.lines().find(|l| l.starts_with(&format!("{eff},{st},"))).unwrap();
                let v: Vec<f32> = l.split(',').skip(2).map(|q| q.parse().unwrap_or(f32::NAN)).collect();
                // Traktor's RT60 fit is invalid (0.05 s or 1000+ s) for some passes: take the D/W 50 row's
                let mut rt = v[2];
                if !(0.2..15.0).contains(&rt) {
                    let l2 = csv.lines().find(|l| l.starts_with(&format!("{eff},dw50,"))).unwrap();
                    rt = l2.split(',').nth(4).and_then(|q| q.parse().ok()).unwrap_or(rt);
                }
                (kv, v[3..13].to_vec(), v[1], rt)
            })
            .collect();
        let cost = |t: &FdnTune, report: bool| -> f32 {
            FDN_OVERRIDE.with(|c| c.set(Some(*t)));
            let mut j = 0.0;
            for (kv, target, nlv, rt_t) in &targets {
                let mut fx = FxProc::new(kind, sr as f32);
                fx.set_fdn(true);
                fx.start();
                let par = Params { k: [*kv; 3], b: [false; 3], dw: 1.0 };
                let o: Vec<f32> = x.iter().enumerate().map(|(n, s)| {
                    let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / sr as f64, sr: sr as f32 };
                    let r = fx.tick(*s, &par, &c);
                    0.5 * (r[0] + r[1])
                }).collect();
                let b = bands_db_w(seg(&o, sr, win.noise), sr, &cen, 0.5);
                let resp: Vec<f32> = b.iter().zip(&dry).map(|(p, q)| p - q).collect();
                let rms = rms_diff(&resp, target);
                let lv = rms_db(seg(&o, sr, win.noise)) - rms_db(seg(&xm, sr, win.noise));
                let rt = rt60(&o, sr, win.burst.1, win.tone.0 - 0.1);
                let mut jr = 0.0;
                if let Some(r) = rt {
                    if *rt_t > 0.2 && *rt_t < 15.0 {
                        jr = (8.0 * (r / rt_t).ln()).powi(2);
                    }
                }
                if report {
                    println!("  k={kv}: band rms {rms:.2} dB, level {:+.2} (want {nlv:+.2}), rt60 {:?} (want {rt_t:.2})", lv, rt);
                }
                j += rms * rms + 2.0 * (lv - nlv).powi(2) + jr;
            }
            FDN_OVERRIDE.with(|c| c.set(None));
            j
        };
        let to_v = |t: &FdnTune| -> Vec<f32> {
            let mut v = t.rt.to_vec();
            v.extend([t.damp0, t.damp1]);
            v.extend(t.wet_db);
            v.extend(t.shelf_db);
            v.extend(t.lp_hz);
            v
        };
        let from_v = |v: &[f32]| FdnTune {
            rt: [v[0], v[1], v[2]],
            damp0: v[3],
            damp1: v[4],
            wet_db: [v[5], v[6], v[7]],
            shelf_db: [v[8], v[9], v[10]],
            lp_hz: [v[11], v[12]],
        };
        let mut v = if kind == FxKind::ReverbT3 { to_v(&crate::fx::fdn_tune_default(kind)) } else { to_v(&crate::fx::fdn_tune_default(kind)) };
        // wet starts at 0 dB; the first sweeps find the level
        let mut best = cost(&from_v(&v), false);
        println!("start cost {best:.1}");
        for sweep in 1..5 {
            let scale = 0.5f32.powf(sweep as f32 / 2.0);
            for i in 2..v.len() {
                for dir in [1.0f32, -1.0] {
                    loop {
                        let mut c = v.clone();
                        c[i] = match i {
                            0..=2 => c[i] * (1.0 + 0.15 * scale * dir),
                            3 | 4 => (c[i] + 0.06 * scale * dir).clamp(0.0, 0.95),
                            5..=10 => c[i] + 3.0 * scale * dir,
                            _ => c[i] * (1.0 + 0.3 * scale * dir),
                        };
                        let j = cost(&from_v(&c), false);
                        if j < best - 1e-3 {
                            best = j;
                            v = c;
                        } else {
                            break;
                        }
                    }
                }
            }
            println!("sweep {sweep}: cost {best:.2}");
        }
        println!("{:?}", from_v(&v));
        cost(&from_v(&v), true);
    }

    /// Phaser: old 6-pole vs the Traktor-style one, best LFO phase per pass (the captures did not
    /// control it), against the 8 Nov octave bands.
    #[test]
    #[ignore = "env: requires HV_FXFIT_SIG WAV fixture"]
    fn phaser_fit_report() {
        let sig = std::env::var("HV_FXFIT_SIG").unwrap_or("C:/HvCapture/cap1114/sig/fxtest120.wav".into());
        let Ok(w) = read_wav(Path::new(&sig)) else { println!("no test file {sig}"); return };
        let sr = 44100;
        let mut x = resample(&w.ch, w.sr, sr);
        x.truncate(12 * sr as usize);
        let xm: Vec<f32> = x.iter().map(|s| 0.5 * (s[0] + s[1])).collect();
        let win = Windows::default();
        let cen = octave_centres();
        let dry = bands_db_w(seg(&xm, sr, win.noise), sr, &cen, 0.5);
        let csv = include_str!("../../reference/fx-measure/targets_8nov.csv");
        for (st, kv, per) in [("min", 0.0f32, 64.0f64), ("mid", 0.5, 2.0), ("max", 1.0, 0.25)] {
            let l = csv.lines().find(|l| l.starts_with(&format!("phaser,{st},"))).unwrap();
            let v: Vec<f32> = l.split(',').skip(2).map(|q| q.parse().unwrap_or(f32::NAN)).collect();
            let target = &v[3..13];
            for new in [false, true] {
                let mut best = (f32::MAX, 0.0f32, 0.0f64);
                for i in 0..24 {
                    let b0 = per * i as f64 / 24.0;
                    let mut fx = FxProc::new(FxKind::Phaser, sr as f32);
                    fx.set_meta(new);
                    fx.start();
                    let par = Params { k: [kv; 3], b: [false; 3], dw: 1.0 };
                    let o: Vec<f32> = x.iter().enumerate().map(|(n, s)| {
                        let c = Clock { bpm: 125.0, beat: b0 + n as f64 * 125.0 / 60.0 / sr as f64, sr: sr as f32 };
                        let r = fx.tick(*s, &par, &c);
                        0.5 * (r[0] + r[1])
                    }).collect();
                    let b = bands_db_w(seg(&o, sr, win.noise), sr, &cen, 0.5);
                    let resp: Vec<f32> = b.iter().zip(&dry).map(|(p, q)| p - q).collect();
                    let r = rms_diff(&resp, target);
                    let lv = rms_db(seg(&o, sr, win.noise)) - rms_db(seg(&xm, sr, win.noise));
                    if r < best.0 { best = (r, lv, b0); }
                }
                println!("phaser {st:4} {} best band rms {:.1} dB at beat0 {:.2}, level {:+.1} (traktor {:+.1})", if new { "tr " } else { "old" }, best.0, best.2, best.1, v[1]);
            }
        }
    }

    /// Bouncer on the 1 kHz tone (switched on at 12.5 s): tone level 14-20 s against the 8 Nov
    /// values, old vs Traktor-style filter and TRANS law.
    #[test]
    #[ignore = "env: requires HV_FXFIT_SIG WAV fixture"]
    fn bouncer_fit_report() {
        let sig = std::env::var("HV_FXFIT_SIG").unwrap_or("C:/HvCapture/cap1114/sig/fxtest120.wav".into());
        let Ok(w) = read_wav(Path::new(&sig)) else { println!("no test file {sig}"); return };
        let sr = 44100;
        let mut x = resample(&w.ch, w.sr, sr);
        x.truncate(21 * sr as usize);
        let xm: Vec<f32> = x.iter().map(|s| 0.5 * (s[0] + s[1])).collect();
        let csv = include_str!("../../reference/fx-measure/targets_8nov.csv");
        for (st, kv) in [("min", 0.0f32), ("mid", 0.5), ("max", 1.0)] {
            let l = csv.lines().find(|l| l.starts_with(&format!("bouncer,{st},"))).unwrap();
            let v: Vec<f32> = l.split(',').skip(2).map(|q| q.parse().unwrap_or(f32::NAN)).collect();
            for new in [false, true] {
                let mut fx = FxProc::new(FxKind::Bouncer, sr as f32);
                fx.set_meta(new);
                let par = Params { k: [kv; 3], b: [false; 3], dw: 1.0 };
                let mut started = false;
                let o: Vec<f32> = x.iter().enumerate().map(|(n, s)| {
                    if !started && n >= (12.5 * sr as f32) as usize { fx.start(); started = true; }
                    let c = Clock { bpm: 125.0, beat: n as f64 * 125.0 / 60.0 / sr as f64, sr: sr as f32 };
                    let r = if started { fx.tick(*s, &par, &c) } else { *s };
                    0.5 * (r[0] + r[1])
                }).collect();
                let lv = rms_db(seg(&o, sr, (14.0, 20.0))) - rms_db(seg(&xm, sr, (14.0, 20.0)));
                println!("bouncer {st:4} {} tone level {:+.2} dB (traktor {:+.2})", if new { "tr " } else { "old" }, lv, v[0]);
            }
        }
    }

    /// Self-test: a "capture" made by Harvesta itself must compare as identical, through the WAV
    /// reader, the manifest, the resampler-free path and every metric.
    #[test]
    fn fxfit_harness_reads_a_folder_and_matches_itself() {
        let sr = 44100u32;
        let dir = std::env::temp_dir().join(format!("hv_fxfit_selftest_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 14 s: noise 4-8 s, burst 8-8.25 s, tone 12-14 s
        let mut seed = 5u32;
        let mut r = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let x: Vec<f32> = (0..14 * sr as usize)
            .map(|n| {
                let t = n as f32 / sr as f32;
                if (4.0..8.0).contains(&t) {
                    0.2 * r()
                } else if (8.0..8.25).contains(&t) {
                    0.3 * r()
                } else if t >= 12.0 {
                    0.3 * (2.0 * std::f32::consts::PI * 1000.0 * t).sin()
                } else {
                    0.0
                }
            })
            .collect();
        write_wav(&dir.join("input.wav"), sr, &x);
        let stereo: Vec<[f32; 2]> = x.iter().map(|v| [*v, *v]).collect();
        let mut man = String::from("file,effect,k1,k2,k3,dw,b1,b2,b3,bpm,offset_s,beat0\n");
        for (i, (eff, dw)) in [("reverb", 1.0f32), ("delay", 0.5)].iter().enumerate() {
            let p = Pass { file: format!("p{i}.wav"), effect: (*eff).into(), k: [0.5; 3], dw: *dw, b: [false; 3], bpm: 125.0, offset_s: 0.0, beat0: 0.0 };
            let o = render(kind_by_name(eff).unwrap(), &p, &stereo, sr, 0.0);
            write_wav(&dir.join(&p.file), sr, &o);
            man += &format!("{},{eff},0.5,0.5,0.5,{dw},0,0,0,125,0,0\n", p.file);
        }
        std::fs::write(dir.join("manifest.csv"), man).unwrap();
        std::fs::write(dir.join("windows.txt"), "noise 4 8\nburst 8 8.25\ntone 12 14\nsweep 0 1\n").unwrap();
        let rows = run_folder(&dir, false, false).unwrap();
        assert_eq!(rows.len(), 2);
        for r in &rows {
            // 16-bit quantisation only
            assert!(r.band_rms < 0.3 && r.noise_d.abs() < 0.1 && r.tone_d.abs() < 0.1, "{r:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fxfit_rt60_of_a_known_decay() {
        let sr = 44100u32;
        // amplitude 10^(-3 t): 60 dB per second, after a burst ending at 1 s
        let x: Vec<f32> = (0..4 * sr as usize)
            .map(|n| {
                let t = n as f32 / sr as f32;
                if t < 1.0 { 0.0 } else { 10f32.powf(-3.0 * (t - 1.0)) * (n as f32 * 0.37).sin() }
            })
            .collect();
        let t = rt60(&x, sr, 1.0, 3.9).unwrap();
        assert!((t - 1.0).abs() < 0.1, "rt60 {t}");
    }
}
