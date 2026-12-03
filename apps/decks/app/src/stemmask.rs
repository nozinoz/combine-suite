//! HV-084 phase C: compact stems ("Keep stems compact", Preferences > Loading, off by default):
//! a song's stems kept as small masks instead of four audio files, and made again from the song
//! when it loads.
//!
//! For every transform frame (4096 points, hop 1024, at the song's rate) and each of 128 bands
//! (the lowest 32 bins one each, then wider and wider), the share of drums, bass and vocals in
//! the band's power, 8 bits each; "other" is the song less the three. Measured on the 50 MUSDB18
//! test clips (14 Nov 2026): about 17 KB per second of song, some 16 times smaller than the four
//! FLAC stems (an NI demo song of 137 s: 2.3 MB against 36.2 MB; a 6-minute song about 6 MB
//! against about 95 MB), for about 1.7 dB less separation (mean of the median SDRs 6.45 dB
//! against 8.15 dB for the full stems): a little more bleed between the stems.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

pub const NFFT: usize = 4096;
pub const HOP: usize = 1024;
const SINGLE: usize = 32;
const BANDS: usize = 128;
const MAGIC: &[u8; 8] = b"HVMASK01";

/// The bands' first bins, and the last band's end (NFFT / 2 + 1).
pub fn band_edges() -> Vec<usize> {
    let hi = NFFT / 2 + 1;
    let mut edges: Vec<usize> = (0..=SINGLE).collect();
    let rest = BANDS - SINGLE;
    for i in 1..=rest {
        let e = (SINGLE as f64 * (hi as f64 / SINGLE as f64).powf(i as f64 / rest as f64)).round() as usize;
        if e > *edges.last().unwrap_or(&0) {
            edges.push(e.min(hi));
        }
    }
    if *edges.last().unwrap_or(&0) != hi {
        edges.push(hi);
    }
    edges
}

fn hann() -> Vec<f32> {
    (0..NFFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / NFFT as f32).cos()).collect()
}

/// A song's masks: drums, bass and vocals, per frame and band.
#[derive(Clone, Debug, PartialEq)]
pub struct Masks {
    pub sr: u32,
    pub frames: usize,
    /// Transform frames: frame t is centred on song frame t * HOP.
    pub t: usize,
    pub edges: Vec<usize>,
    /// [3][t][bands], 0..255.
    pub m: Vec<u8>,
}

/// Frame t's spectrum of channel c (interleaved stereo `x` of `frames`), the window centred on
/// t * HOP, silence past the ends.
fn spectrum(x: &[f32], frames: usize, t: usize, c: usize, w: &[f32], fft: &dyn rustfft::Fft<f32>, buf: &mut [Complex<f32>]) {
    let start = (t * HOP) as isize - (NFFT / 2) as isize;
    for (j, z) in buf.iter_mut().enumerate() {
        let i = start + j as isize;
        let v = if i >= 0 && (i as usize) < frames { x[2 * i as usize + c] } else { 0.0 };
        *z = Complex::new(v * w[j], 0.0);
    }
    fft.process(buf);
}

impl Masks {
    fn bands(&self) -> usize {
        self.edges.len() - 1
    }

    /// The masks of finished stems (interleaved stereo at `sr`, drums, bass, other, vocals).
    pub fn make(stems: &[Vec<f32>; 4], sr: u32) -> Masks {
        let frames = stems[0].len() / 2;
        let t_count = frames / HOP + 1;
        let edges = band_edges();
        let nb = edges.len() - 1;
        let w = hann();
        let fft = FftPlanner::<f32>::new().plan_fft_forward(NFFT);
        let mut buf = vec![Complex::default(); NFFT];
        let mut m = vec![0u8; 3 * t_count * nb];
        let mut pow = [vec![0.0f32; NFFT / 2 + 1], vec![0.0f32; NFFT / 2 + 1], vec![0.0f32; NFFT / 2 + 1], vec![0.0f32; NFFT / 2 + 1]];
        for t in 0..t_count {
            for (k, s) in stems.iter().enumerate() {
                let mut mag = vec![0.0f32; NFFT / 2 + 1];
                for c in 0..2 {
                    spectrum(s, frames, t, c, &w, fft.as_ref(), &mut buf);
                    for (f, v) in mag.iter_mut().enumerate() {
                        *v += buf[f].norm();
                    }
                }
                // power shares (measured a little better than magnitude shares)
                for (p, v) in pow[k].iter_mut().zip(&mag) {
                    *p = v * v;
                }
            }
            for b in 0..nb {
                let band = edges[b]..edges[b + 1];
                let total: f32 = (0..4).map(|k| pow[k][band.clone()].iter().sum::<f32>()).sum();
                for (slot, k) in [0usize, 1, 3].into_iter().enumerate() {
                    let share = if total > 1e-20 { pow[k][band.clone()].iter().sum::<f32>() / total } else { 0.0 };
                    m[(slot * t_count + t) * nb + b] = (share.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
        Masks { sr, frames, t: t_count, edges, m }
    }

    /// Drums, bass and vocals (interleaved stereo) of song frames `a..b`, from the song itself.
    pub fn region(&self, song: &[f32], a: usize, b: usize) -> [Vec<f32>; 3] {
        let frames = song.len() / 2;
        let b = b.min(frames);
        if b <= a {
            return Default::default();
        }
        let nb = self.bands();
        let bins = NFFT / 2 + 1;
        // the frames whose windows touch a..b
        let t0 = (a + NFFT / 2).saturating_sub(NFFT) / HOP;
        let t1 = ((b + NFFT / 2) / HOP + 1).min(self.t.saturating_sub(1));
        let w = hann();
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(NFFT);
        let ifft = planner.plan_fft_inverse(NFFT);
        let mut buf = vec![Complex::default(); NFFT];
        let mut spec = vec![Complex::default(); bins];
        let n = b - a;
        let mut out: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0f32; 2 * n]);
        let mut norm = vec![0.0f32; n];
        // each band's centre, to draw the mask across the bins between them
        let centre: Vec<f32> = (0..nb).map(|k| (self.edges[k] + self.edges[k + 1] - 1) as f32 / 2.0).collect();
        let mut gain = vec![0.0f32; bins];
        for t in t0..=t1 {
            let start = (t * HOP) as isize - (NFFT / 2) as isize;
            for j in 0..NFFT {
                let i = start + j as isize - a as isize;
                if i >= 0 && (i as usize) < n {
                    norm[i as usize] += w[j] * w[j];
                }
            }
            for c in 0..2 {
                spectrum(song, frames, t, c, &w, fft.as_ref(), &mut buf);
                spec.copy_from_slice(&buf[..bins]);
                for (slot, o) in out.iter_mut().enumerate() {
                    let row = &self.m[(slot * self.t + t) * nb..(slot * self.t + t + 1) * nb];
                    let mut k = 0;
                    for (f, g) in gain.iter_mut().enumerate() {
                        let x = f as f32;
                        while k + 1 < nb && centre[k + 1] <= x {
                            k += 1;
                        }
                        let v0 = row[k] as f32 / 255.0;
                        *g = if k + 1 < nb && x > centre[k] {
                            let v1 = row[k + 1] as f32 / 255.0;
                            v0 + (v1 - v0) * (x - centre[k]) / (centre[k + 1] - centre[k])
                        } else {
                            v0
                        };
                    }
                    for f in 0..bins {
                        buf[f] = spec[f] * gain[f];
                    }
                    for f in 1..NFFT / 2 {
                        buf[NFFT - f] = buf[f].conj();
                    }
                    ifft.process(&mut buf);
                    for j in 0..NFFT {
                        let i = start + j as isize - a as isize;
                        if i >= 0 && (i as usize) < n {
                            o[2 * i as usize + c] += buf[j].re / NFFT as f32 * w[j];
                        }
                    }
                }
            }
        }
        for o in out.iter_mut() {
            for (i, v) in o.iter_mut().enumerate() {
                *v /= norm[i / 2].max(1e-9);
            }
        }
        out
    }

    /// All four stems, made from the song (an export, or a load that wants them whole).
    pub fn stems(&self, song: &[f32]) -> [Vec<f32>; 4] {
        let [d, b, v] = self.region(song, 0, song.len() / 2);
        let other: Vec<f32> = (0..song.len()).map(|i| song[i] - d[i] - b[i] - v[i]).collect();
        [d, b, other, v]
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + 2 * self.edges.len() + self.m.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.sr.to_le_bytes());
        out.extend_from_slice(&(self.frames as u64).to_le_bytes());
        out.extend_from_slice(&(self.t as u32).to_le_bytes());
        out.extend_from_slice(&(self.edges.len() as u32).to_le_bytes());
        for e in &self.edges {
            out.extend_from_slice(&(*e as u16).to_le_bytes());
        }
        out.extend_from_slice(&self.m);
        out
    }

    pub fn from_bytes(b: &[u8]) -> Result<Masks, String> {
        let bad = || "the compact stems file is damaged".to_string();
        if b.len() < 28 || &b[..8] != MAGIC {
            return Err(bad());
        }
        let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let sr = u32_at(8);
        let frames = u64::from_le_bytes(b[12..20].try_into().map_err(|_| bad())?) as usize;
        let t = u32_at(20) as usize;
        let ne = u32_at(24) as usize;
        let at = 28 + 2 * ne;
        if ne < 2 || b.len() < at {
            return Err(bad());
        }
        let edges: Vec<usize> = (0..ne).map(|i| u16::from_le_bytes([b[28 + 2 * i], b[29 + 2 * i]]) as usize).collect();
        let m = b[at..].to_vec();
        if m.len() != 3 * t * (ne - 1) || t != frames / HOP + 1 || edges.windows(2).any(|p| p[1] <= p[0]) || edges[ne - 1] != NFFT / 2 + 1 {
            return Err(bad());
        }
        Ok(Masks { sr, frames, t, edges, m })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize, sr: u32, f: f32, a: f32) -> Vec<f32> {
        (0..n).flat_map(|i| {
            let v = a * (std::f32::consts::TAU * f * i as f32 / sr as f32).sin();
            [v, 0.8 * v]
        }).collect()
    }

    fn err_db(want: &[f32], got: &[f32]) -> f64 {
        let e: f64 = want.iter().zip(got).map(|(a, b)| ((a - b) as f64).powi(2)).sum();
        let s: f64 = want.iter().map(|a| (*a as f64).powi(2)).sum();
        10.0 * (e / s.max(1e-20)).log10()
    }

    #[test]
    fn the_bands_start_fine_and_widen_and_end_at_the_top_bin() {
        let e = band_edges();
        assert_eq!(e.len(), BANDS + 1, "{} bands", e.len() - 1);
        assert_eq!(&e[..4], &[0, 1, 2, 3]);
        assert_eq!(*e.last().unwrap(), NFFT / 2 + 1);
        assert!(e.windows(2).all(|p| p[1] > p[0]));
    }

    #[test]
    fn stems_in_their_own_bands_come_back_from_the_song_and_are_small() {
        let sr = 48_000;
        let n = sr as usize * 6;
        // drums high, bass low, vocals in the middle, other a little higher
        let parts = [tone(n, sr, 6000.0, 0.2), tone(n, sr, 60.0, 0.3), tone(n, sr, 1500.0, 0.1), tone(n, sr, 500.0, 0.2)];
        let song: Vec<f32> = (0..2 * n).map(|i| parts.iter().map(|p| p[i]).sum()).collect();
        let m = Masks::make(&parts, sr);
        let back = Masks::from_bytes(&m.to_bytes()).unwrap();
        assert_eq!(back, m);
        // a stretch in the middle, as a load from the playhead makes it
        let (a, b) = (sr as usize * 2 + 77, sr as usize * 4);
        let r = back.region(&song, a, b);
        for (got, k) in r.iter().zip([0usize, 1, 3]) {
            let db = err_db(&parts[k][2 * a..2 * b], got);
            assert!(db < -20.0, "stem {k}: {db:.1} dB");
        }
        // the whole song: the same samples where the stretch was
        let whole = back.stems(&song);
        assert!(err_db(&whole[0][2 * a..2 * b], &r[0]) < -80.0);
        let sum_err = (0..2 * n).map(|i| (whole.iter().map(|s| s[i]).sum::<f32>() - song[i]).abs()).fold(0.0f32, f32::max);
        assert!(sum_err < 1e-5, "the four add up to the song: {sum_err}");
        // small: 6 s of song in far less than the 2 MB of FLAC four stems take
        assert!(m.to_bytes().len() < 6 * 20_000, "{} bytes", m.to_bytes().len());
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let m = Masks::make(&std::array::from_fn(|_| tone(10_000, 44_100, 440.0, 0.1)), 44_100);
        let mut b = m.to_bytes();
        assert!(Masks::from_bytes(&b[..b.len() - 1]).is_err());
        b[0] = b'X';
        assert!(Masks::from_bytes(&b).is_err());
    }
}
