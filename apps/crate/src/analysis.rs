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

/// Chromagram from Goertzel filters on notes C2..B6 matched against the Krumhansl profiles (Harvesta's `detect_key`): 0-11 major C..B, 12-23 minor.
pub fn detect_key(data: &[f32], sr: u32) -> Option<u8> {
    let frames = data.len() / 2;
    const N: usize = 8192;
    if frames < N * 2 {
        return None;
    }
    let count = 60usize.min(frames / N);
    let stride = (frames - N) / count.max(1);
    let mut chroma = [0.0f64; 12];
    let notes: Vec<(usize, f32)> = (36..96).map(|m| (m % 12, 2.0 * (2.0 * std::f32::consts::PI * 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0) / sr as f32).cos())).collect();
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
    if chroma.iter().sum::<f64>() < 1e-9 {
        return None;
    }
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
                let (bpm, first_ms, key, gain_db, text) = match found {
                    Some((b, f, k, g, t)) => (Some(b), Some(f), k, g, t),
                    // unreadable: an empty overview marks it done so it is not tried at every start
                    None => (None, None, None, None, bars_text(&[0u8; BARS])),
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

/// (bpm, first_ms, key, gain_db, overview text) of one file; None when it cannot be decoded.
fn analyse_file(path: &Path) -> Option<(f64, f64, Option<u8>, Option<f64>, String)> {
    let d = combine_wave::decode_file(path, combine_wave::Timeline::Traktor).ok()?;
    let wave = combine_wave::overview(d.sr, &d.data);
    let (bpm, first_frames, key) = detect(&d.data, d.sr);
    let first_ms = first_frames * 1000.0 / d.sr.max(1) as f64;
    let gain_db = crate::audio_edit::loudness(&d.data, d.sr)
        .map(|l| ((-14.0 - l).clamp(-24.0, 24.0) * 10.0).round() / 10.0);
    Some((bpm, first_ms, key, gain_db, bars_text(&bars(&wave))))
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
}
