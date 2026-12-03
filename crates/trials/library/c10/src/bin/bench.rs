//! V2-C10 harness: both candidates on every Mixxx fixture (agreement, per field), speed, and the one real file.
use serato_c10::types::*;
use serato_c10::{clean, extract, port};
use std::time::Instant;

const DATA: &str = r"C:\Claude\ArtCraft\vendor-src\mixxx\src\test\serato\data";

fn container(name: &str) -> Container {
    match name {
        "mp3" => Container::Mp3,
        "flac" => Container::Flac,
        "mp4" => Container::Mp4,
        _ => Container::Ogg,
    }
}

fn fields_m2(a: &Markers2, b: &Markers2) -> Vec<&'static str> {
    let mut d = Vec::new();
    if a.track_color != b.track_color { d.push("track_color"); }
    if a.bpm_lock != b.bpm_lock { d.push("bpm_lock"); }
    if a.cues != b.cues { d.push("cues"); }
    if a.loops != b.loops { d.push("loops"); }
    if a.other != b.other { d.push("other"); }
    d
}

fn main() {
    let mut rows = Vec::new();
    for c in ["mp3", "flac", "mp4", "ogg"] {
        for kind in ["markers2", "markers_", "beatgrid"] {
            let dir = format!(r"{DATA}\{c}\{kind}");
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            files.sort();
            for f in files {
                let data = std::fs::read(&f).unwrap();
                let name = format!("{c}/{kind}/{}", f.file_stem().unwrap().to_string_lossy());
                let cc = container(c);
                let verdict = match kind {
                    "markers2" => {
                        let (a, b) = (port::parse_markers2(cc, &data), clean::parse_markers2(cc, &data));
                        match (&a, &b) {
                            (Ok(x), Ok(y)) => { let d = fields_m2(x, y); if d.is_empty() { "same".to_string() } else { format!("DIFF in {}", d.join(",")) } }
                            (Ok(_), Err(e)) => format!("clean rejects: {e}"),
                            (Err(e), Ok(_)) => format!("port rejects: {e}"),
                            (Err(_), Err(_)) => "both reject".to_string(),
                        }
                    }
                    "markers_" => {
                        let (a, b) = (port::parse_markers(cc, &data), clean::parse_markers(cc, &data));
                        match (&a, &b) {
                            (Ok(x), Ok(y)) => if x == y { "same".to_string() } else { format!("DIFF: port {:?} vs clean {:?}", x.entries.len(), y.entries.len()) },
                            (Ok(_), Err(e)) => format!("clean rejects: {e}"),
                            (Err(e), Ok(_)) => format!("port rejects: {e}"),
                            (Err(_), Err(_)) => "both reject".to_string(),
                        }
                    }
                    _ => {
                        let (a, b) = (port::parse_beatgrid(cc, &data), clean::parse_beatgrid(cc, &data));
                        match (&a, &b) {
                            (Ok(x), Ok(y)) => if x == y { "same".to_string() } else { "DIFF".to_string() },
                            (Ok(_), Err(e)) => format!("clean rejects: {e}"),
                            (Err(e), Ok(_)) => format!("port rejects: {e}"),
                            (Err(_), Err(_)) => "both reject".to_string(),
                        }
                    }
                };
                // speed: 3000 parses each
                let n = 3000;
                let t = Instant::now();
                for _ in 0..n {
                    match kind { "markers2" => { let _ = std::hint::black_box(port::parse_markers2(cc, &data)); } "markers_" => { let _ = std::hint::black_box(port::parse_markers(cc, &data)); } _ => { let _ = std::hint::black_box(port::parse_beatgrid(cc, &data)); } }
                }
                let tp = t.elapsed().as_secs_f64() * 1e6 / n as f64;
                let t = Instant::now();
                for _ in 0..n {
                    match kind { "markers2" => { let _ = std::hint::black_box(clean::parse_markers2(cc, &data)); } "markers_" => { let _ = std::hint::black_box(clean::parse_markers(cc, &data)); } _ => { let _ = std::hint::black_box(clean::parse_beatgrid(cc, &data)); } }
                }
                let tc = t.elapsed().as_secs_f64() * 1e6 / n as f64;
                rows.push((name, verdict, tp, tc, data.len()));
            }
        }
    }
    let same = rows.iter().filter(|r| r.1 == "same").count();
    println!("{} fixtures: {} identical in both candidates", rows.len(), same);
    for (n, v, tp, tc, len) in &rows {
        println!("{n:60} {len:6} B  {v:40} port {tp:7.2} us  clean {tc:7.2} us");
    }
    let (sp, sc): (f64, f64) = rows.iter().fold((0.0, 0.0), |a, r| (a.0 + r.2, a.1 + r.3));
    println!("total per pass: port {sp:.1} us, clean {sc:.1} us");
    // the real file
    if let Some(p) = std::env::args().nth(1) {
        let file = std::fs::read(&p).unwrap();
        println!("\nreal file {p}: {} bytes (read only)", file.len());
        for (d, data) in extract::geobs(&file) {
            if !d.starts_with("Serato") {
                continue;
            }
            let mut line = format!("  {d}: {} bytes: ", data.len());
            match d.as_str() {
                "Serato Markers2" => {
                    let (a, b) = (port::parse_markers2(Container::Mp3, &data), clean::parse_markers2(Container::Mp3, &data));
                    line += &match (&a, &b) {
                        (Ok(x), Ok(y)) => format!("both parse; cues {} / {}, loops {} / {}, color {:?} / {:?}, bpm_lock {:?} / {:?}, other {} / {}; {}", x.cues.len(), y.cues.len(), x.loops.len(), y.loops.len(), x.track_color, y.track_color, x.bpm_lock, y.bpm_lock, x.other.len(), y.other.len(), if x == y { "identical" } else { "DIFFERENT" }),
                        _ => format!("port {:?}; clean {:?}", a.as_ref().map(|_| "ok"), b.as_ref().map(|_| "ok")),
                    };
                    if let Ok(x) = &a { for c in &x.cues { line += &format!("\n      cue {} at {} ms {:02x?} {:?}", c.index, c.position_ms, c.color, c.label); } for l in &x.loops { line += &format!("\n      loop {} {}-{} ms", l.index, l.start_ms, l.end_ms); } }
                }
                "Serato Markers_" => {
                    let (a, b) = (port::parse_markers(Container::Mp3, &data), clean::parse_markers(Container::Mp3, &data));
                    line += &match (&a, &b) { (Ok(x), Ok(y)) => format!("both parse; {} / {} entries; {}", x.entries.len(), y.entries.len(), if x == y { "identical" } else { "DIFFERENT" }), _ => format!("port {:?}; clean {:?}", a.as_ref().map(|_| "ok"), b.as_ref().map(|_| "ok")) };
                }
                "Serato BeatGrid" => {
                    let (a, b) = (port::parse_beatgrid(Container::Mp3, &data), clean::parse_beatgrid(Container::Mp3, &data));
                    line += &match (&a, &b) { (Ok(x), Ok(y)) => format!("both parse; {} / {} markers; {}", x.markers.len(), y.markers.len(), if x == y { "identical" } else { "DIFFERENT" }), _ => format!("port {:?}; clean {:?}", a.as_ref().map(|_| "ok"), b.as_ref().map(|_| "ok")) };
                    if let Ok(x) = &a { for m in &x.markers { line += &format!("\n      {:.4} s, beats {}, bpm {:?}", m.position, m.beats_to_next, m.bpm); } }
                }
                _ => {}
            }
            println!("{line}");
        }
    }
}
