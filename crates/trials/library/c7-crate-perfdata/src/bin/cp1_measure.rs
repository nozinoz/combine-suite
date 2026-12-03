//! The measurement that fixes cp1 (crate-record.md 3.5, task T7).
//!
//! A synthetic signal with noise bursts at known frames is encoded by ffmpeg's libmp3lame into
//! each MP3 class (and patched copies of the LAME tag), then decoded by symphonia 0.6.1 (gapless
//! and plain) and by ffmpeg's own decoder. For each decode: where the burst lands against where
//! it was, and how many frames longer or shorter the decode is. Everything is synthetic.
//!
//! cargo run --release --bin cp1_measure -- <out folder>

use crate_perfdata::cp1::{self, Mp3Head};
use std::path::{Path, PathBuf};
use std::process::Command;

const SECS: f64 = 4.0;

fn signal(sr: u32) -> (Vec<f32>, Vec<usize>) {
    let n = (sr as f64 * SECS) as usize;
    let mut x = vec![0f32; n];
    let mut s: u32 = 0x1234_5678;
    let blen = (sr as f64 * 0.02) as usize;
    let at = vec![300usize, (sr as f64 * 1.5) as usize, (sr as f64 * 3.2) as usize];
    for &a in &at {
        for k in 0..blen {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let r = (s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / blen as f32).cos();
            x[a + k] = 0.6 * r * w;
        }
    }
    // as the 16-bit WAV will hold it
    for v in x.iter_mut() {
        *v = (*v * 32767.0).round() / 32767.0;
    }
    (x, at)
}

fn write_wav(p: &Path, sr: u32, x: &[f32]) {
    let mut b = Vec::with_capacity(44 + x.len() * 4);
    let data = (x.len() * 4) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for v in x {
        let s = (v * 32767.0).round() as i16;
        b.extend_from_slice(&s.to_le_bytes());
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(p, b).unwrap();
}

fn ffmpeg(args: &[&str]) {
    let st = Command::new("ffmpeg").args(["-hide_banner", "-v", "error", "-y"]).args(args).status().expect("ffmpeg");
    assert!(st.success(), "ffmpeg {args:?}");
}

fn ffmpeg_decode(p: &Path) -> Vec<f32> {
    let o = Command::new("ffmpeg").args(["-hide_banner", "-v", "error", "-i"]).arg(p).args(["-f", "f32le", "-ac", "2", "-"]).output().expect("ffmpeg");
    o.stdout.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn id3_end(b: &[u8]) -> usize {
    if b.len() >= 10 && &b[0..3] == b"ID3" {
        let sz = ((b[6] as usize) << 21) | ((b[7] as usize) << 14) | ((b[8] as usize) << 7) | b[9] as usize;
        10 + sz + if b[5] & 0x10 != 0 { 10 } else { 0 }
    } else {
        0
    }
}

/// Offsets of the first frame and of the LAME extension (its encoder string) in `b`.
fn lame_at(b: &[u8]) -> Option<(usize, usize)> {
    let mut i = id3_end(b);
    while i + 4 < b.len() && !(b[i] == 0xff && b[i + 1] & 0xe0 == 0xe0) {
        i += 1;
    }
    let ver = (b[i + 1] >> 3) & 3;
    let mono = (b[i + 3] >> 6) == 3;
    let side = match (ver == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let x = i + 4 + side;
    if !(&b[x..x + 4] == b"Info" || &b[x..x + 4] == b"Xing") {
        return None;
    }
    let flags = u32::from_be_bytes([b[x + 4], b[x + 5], b[x + 6], b[x + 7]]);
    let mut l = x + 8;
    for (bit, len) in [(1u32, 4usize), (2, 4), (4, 100), (8, 4)] {
        if flags & bit != 0 {
            l += len;
        }
    }
    Some((i, l))
}

/// The LAME tag CRC: the frame from its first byte up to the CRC field, stored at `l + 34`.
fn fix_crc(b: &mut [u8], i: usize, l: usize) {
    let c = crate_identity::crc16_lame(&b[i..l + 34]);
    b[l + 34..l + 36].copy_from_slice(&c.to_be_bytes());
}

/// Patched copies of an ffmpeg-made MP3 with a LAME extension.
fn patch(src: &Path, dir: &Path, stem: &str) -> Vec<(String, PathBuf)> {
    let orig = std::fs::read(src).unwrap();
    let (i, l) = lame_at(&orig).expect("ffmpeg wrote no Info frame");
    let mut out = Vec::new();
    let mut put = |name: &str, b: Vec<u8>| {
        let p = dir.join(format!("{stem}-{name}.mp3"));
        std::fs::write(&p, b).unwrap();
        out.push((name.to_string(), p));
    };
    // a LAME 3.100 encoder string with a correct tag CRC: class b
    let mut b = orig.clone();
    b[l..l + 9].copy_from_slice(b"LAME3.100");
    fix_crc(&mut b, i, l);
    put("lame", b.clone());
    // the same with a wrong CRC: class c
    let mut c = b.clone();
    c[l + 34] ^= 0x5a;
    put("lame-badcrc", c);
    // a CRC of 0 (by custom "do not check")
    let mut z = b.clone();
    z[l + 34] = 0;
    z[l + 35] = 0;
    put("lame-crc0", z);
    // ffmpeg's own Lavc tag with a wrong CRC
    let mut v = orig.clone();
    v[l + 34] ^= 0x5a;
    put("lavc-badcrc", v);
    // the delay field 100 frames larger, CRC correct: does the decoder read the field?
    let mut d = b.clone();
    let delay = (((d[l + 21] as u16) << 4) | ((d[l + 22] as u16) >> 4)) + 100;
    d[l + 21] = (delay >> 4) as u8;
    d[l + 22] = ((delay as u8 & 0x0f) << 4) | (d[l + 22] & 0x0f);
    fix_crc(&mut d, i, l);
    put("lame-delay+100", d);
    // an Info frame with no LAME extension: class c
    let mut e = orig.clone();
    for v in e[l..l + 36].iter_mut() {
        *v = 0;
    }
    put("info-nolame", e);
    out
}

fn head(p: &Path) -> Mp3Head {
    let b = std::fs::read(p).unwrap();
    cp1::mp3_head(&b[id3_end(&b)..]).unwrap()
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results/cp1-fixtures".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut rows = vec!["sr,file,class,tag_frame,lame_delay,lame_padding,crc_ok,decoder,lag_start,lag_mid,lag_end,corr_mid,len_minus_orig,plain_to_cp1,all_frames_to_cp1".to_string()];
    println!("| sr | file | class | tag frame | LAME delay | decoder | lag (start, mid, end) | length - original | plain_to_cp1 |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for (sr, rate) in [(44100u32, "192k"), (48000, "192k"), (22050, "64k")] {
        let (x, at) = signal(sr);
        let wav = out.join(format!("src-{sr}.wav"));
        write_wav(&wav, sr, &x);
        let w = wav.to_str().unwrap();
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let cbr = out.join(format!("{sr}-cbr.mp3"));
        ffmpeg(&["-i", w, "-c:a", "libmp3lame", "-b:a", rate, cbr.to_str().unwrap()]);
        files.push(("cbr".into(), cbr.clone()));
        let vbr = out.join(format!("{sr}-vbr.mp3"));
        ffmpeg(&["-i", w, "-c:a", "libmp3lame", "-q:a", "2", vbr.to_str().unwrap()]);
        files.push(("vbr".into(), vbr));
        let notag = out.join(format!("{sr}-notag.mp3"));
        ffmpeg(&["-i", w, "-c:a", "libmp3lame", "-b:a", rate, "-write_xing", "0", notag.to_str().unwrap()]);
        files.push(("notag".into(), notag));
        files.extend(patch(&cbr, &out, &format!("{sr}-cbr")));
        let blen = (sr as f64 * 0.02) as usize;
        for (name, p) in &files {
            let h = head(p);
            let decs: Vec<(&str, Vec<f32>)> = vec![
                ("symphonia gapless", cp1::decode(p, true).unwrap().left()),
                ("symphonia plain", cp1::decode(p, false).unwrap().left()),
                ("ffmpeg", ffmpeg_decode(p).chunks_exact(2).map(|f| f[0]).collect()),
                ("cp1 (ours)", cp1::decode_cp1(p).unwrap().left()),
            ];
            for (dn, got) in decs {
                let l: Vec<(i64, f64)> = at.iter().map(|&a| cp1::lag(&x, &got, a, blen, 6000)).collect();
                let len = got.len() as i64 - x.len() as i64;
                let (ld, lp, ok) = h.lame.map_or(("-".to_string(), "-".to_string(), "-".to_string()), |m| (m.delay.to_string(), m.padding.to_string(), m.crc_ok.to_string()));
                rows.push(format!(
                    "{sr},{name},{},{},{ld},{lp},{ok},{dn},{},{},{},{:.3},{len},{},{}",
                    h.class.unwrap_or('-'),
                    h.tag_frame,
                    l[0].0,
                    l[1].0,
                    l[2].0,
                    l[1].1,
                    cp1::plain_to_cp1(&h),
                    cp1::all_frames_to_cp1(&h)
                ));
                println!(
                    "| {sr} | {name} | {} | {} | {ld} | {dn} | {}, {}, {} (corr {:.2}) | {len} | {} |",
                    h.class.unwrap_or('-'),
                    if h.tag_frame { "yes" } else { "no" },
                    l[0].0,
                    l[1].0,
                    l[2].0,
                    l[1].1,
                    cp1::plain_to_cp1(&h)
                );
            }
        }
    }
    std::fs::write(out.join("cp1.csv"), rows.join("\n") + "\n").unwrap();
}
