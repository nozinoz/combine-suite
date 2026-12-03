//! V2-C10: malformed input. Every prefix of each small fixture, and every single-byte change at a spread of
//! positions: no panic allowed, and how often the two candidates disagree about accept or reject.
use serato_c10::types::*;
use serato_c10::{clean, port};
use std::panic::catch_unwind;

const DATA: &str = r"C:\Claude\ArtCraft\vendor-src\mixxx\src\test\serato\data";

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let (mut cases, mut panics_p, mut panics_c, mut dis, mut both_ok_diff) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut examples: Vec<String> = Vec::new();
    let mut by = [[0usize; 2]; 2]; // [truncated?][port accepts & clean rejects ? 0 : 1]
    let mut totals = [0usize; 2];
    for (cn, cc) in [("mp3", Container::Mp3), ("flac", Container::Flac), ("mp4", Container::Mp4), ("ogg", Container::Ogg)] {
        for kind in ["markers2", "markers_", "beatgrid"] {
            let Ok(rd) = std::fs::read_dir(format!(r"{DATA}\{cn}\{kind}")) else { continue };
            for e in rd.flatten() {
                let base = std::fs::read(e.path()).unwrap();
                if base.len() > 1000 {
                    continue;
                }
                let mut inputs: Vec<(bool, Vec<u8>)> = (0..base.len()).map(|n| (true, base[..n].to_vec())).collect();
                for i in 0..base.len() {
                    for x in [0x00u8, 0xFF, 0x41] {
                        let mut v = base.clone();
                        v[i] = x;
                        inputs.push((false, v));
                    }
                }
                for (trunc, v) in inputs {
                    cases += 1;
                    totals[trunc as usize] += 1;
                    let run = |which: u8| catch_unwind(|| match (kind, which) {
                        ("markers2", 0) => port::parse_markers2(cc, &v).is_ok(),
                        ("markers2", _) => clean::parse_markers2(cc, &v).is_ok(),
                        ("markers_", 0) => port::parse_markers(cc, &v).is_ok(),
                        ("markers_", _) => clean::parse_markers(cc, &v).is_ok(),
                        (_, 0) => port::parse_beatgrid(cc, &v).is_ok(),
                        _ => clean::parse_beatgrid(cc, &v).is_ok(),
                    });
                    let (a, b) = (run(0), run(1));
                    if a.is_err() { panics_p += 1; }
                    if b.is_err() { panics_c += 1; }
                    if let (Ok(x), Ok(y)) = (&a, &b) {
                        if x != y {
                            dis += 1;
                            by[trunc as usize][if *x { 0 } else { 1 }] += 1;
                            if examples.len() < 6 { examples.push(format!("{cn}/{kind}/{} len {}: port {} clean {}", e.path().file_stem().unwrap().to_string_lossy(), v.len(), if *x {"accepts"} else {"rejects"}, if *y {"accepts"} else {"rejects"})); }
                        }
                    }
                }
            }
        }
    }
    let _ = &mut both_ok_diff;
    println!("{cases} malformed inputs: panics port {panics_p}, clean {panics_c}; accept/reject disagreements {dis}");
    println!("truncated ({} inputs): port accepts and clean rejects {}, the reverse {}", totals[1], by[1][0], by[1][1]);
    println!("one byte changed ({} inputs): port accepts and clean rejects {}, the reverse {}", totals[0], by[0][0], by[0][1]);
    for x in examples { println!("  e.g. {x}"); }
}
