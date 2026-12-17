//! HV-012 grid check (test builds only): for named files, Harvesta's own analysis against Traktor's grid
//! from a collection.nml, the drift per quarter of the track, and the x1.003 / fold arithmetic.
//! GRIDPROBE_FILES=<a.mp3>;<b.mp3> GRIDPROBE_NML=<collection.nml>
//! cargo test --release gridprobe::probe -- --ignored --nocapture
#![cfg(test)]

use std::path::Path;

fn attr(s: &str, tag: &str, name: &str) -> Option<String> {
    let i = s.find(&format!("<{tag} "))?;
    let rest = &s[i..s[i..].find('>').map_or(s.len(), |e| i + e)];
    let k = rest.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(rest[k..k + rest[k..].find('"')?].to_string())
}

/// Traktor's tempo and first grid marker (seconds) for a file name.
fn traktor(nml: &str, file: &str) -> Option<(f64, f64)> {
    for e in nml.split("<ENTRY ").skip(1) {
        let e = e.split("</ENTRY>").next().unwrap_or(e);
        if attr(e, "LOCATION", "FILE").as_deref() == Some(file) {
            let bpm = attr(e, "TEMPO", "BPM")?.parse().ok()?;
            let g = e.split("<CUE_V2 ").skip(1).find(|c| c.contains("TYPE=\"4\"")).and_then(|c| attr(&format!("<X {c}"), "X", "START"))?.parse::<f64>().ok()? / 1000.0;
            return Some((bpm, g));
        }
    }
    None
}

/// `x` wrapped into (-p/2, p/2].
fn wrap(x: f64, p: f64) -> f64 {
    let r = x.rem_euclid(p);
    if r > p / 2.0 { r - p } else { r }
}

#[test]
#[ignore = "env: requires GRIDPROBE_FILES"]
fn probe() {
    let files = std::env::var("GRIDPROBE_FILES").expect("GRIDPROBE_FILES");
    let nml = String::from_utf8_lossy(&std::fs::read(std::env::var("GRIDPROBE_NML").expect("GRIDPROBE_NML")).unwrap()).to_string();
    for f in files.split(';') {
        let path = Path::new(f);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let d = crate::track::decode_file(path, crate::track::Timeline::Traktor).expect("decode");
        let sr = d.sr as f64;
        let secs = (d.data.len() / 2) as f64 / sr;
        let on = crate::autogrid::onset_function(&d.data, d.sr);
        let t = crate::track::analyse(name.clone(), String::new(), d.sr, d.data.clone());
        let (bo, go) = (t.bpm, t.grid_offset / sr);
        println!("\n== {name}\n   {secs:.1} s, {} Hz", d.sr);
        let Some((bt, gt)) = traktor(&nml, &name) else {
            println!("   not in Traktor's collection: Harvesta's own analysis is all there is: {bo:.4} BPM, first beat {:.1} ms", go * 1000.0);
            let beat = 60.0 / bo;
            let frames = d.data.len() / 2;
            print!("   quarters (segment BPM, phase against the whole-track line in ms):");
            for q in 0..4 {
                let (a, b) = (q * frames / 4, (q + 1) * frames / 4);
                let on_s = crate::autogrid::onset_function(&d.data[a * 2..b * 2], d.sr);
                let (bs, off) = crate::autogrid::fit_grid(&on_s, d.sr, bo);
                print!("  [{bs:.3} BPM, {:+.1} ms]", wrap(a as f64 / sr + off / sr - go, beat) * 1000.0);
            }
            println!();
            continue;
        };
        let (beat_t, beat_o) = (60.0 / bt, 60.0 / bo);
        println!("   Traktor : {bt:.4} BPM, first marker {:.1} ms", gt * 1000.0);
        println!("   Harvesta: {bo:.4} BPM, first beat {:.1} ms (own analysis; Traktor's grid would be used when the entry is imported)", go * 1000.0);
        println!("   tempo ratio ours/Traktor {:.5}; /1.003 {:.5}; octave-folded into 110-220: ours {:.3} Traktor {:.3}", bo / bt, bo / bt / 1.003, fold(bo), fold(bt));
        let n_end = secs / beat_t;
        let start_ms = wrap(go - gt, beat_t) * 1000.0;
        let end_ms = wrap((go + n_end * beat_o) - (gt + n_end * beat_t), beat_t) * 1000.0;
                println!("   own grid vs Traktor's: {start_ms:+.1} ms at the start, {end_ms:+.1} ms at the end (beat {:.0} ms)", beat_t * 1000.0);
        // constant regions: the grid fitted to each quarter, its phase against Traktor's single line
        let frames = d.data.len() / 2;
        print!("   quarters (segment BPM, phase against Traktor's line in ms):");
        for q in 0..4 {
            let (a, b) = (q * frames / 4, (q + 1) * frames / 4);
            let seg = &d.data[a * 2..b * 2];
            let on_s = crate::autogrid::onset_function(seg, d.sr);
            let (bs, off) = crate::autogrid::fit_grid(&on_s, d.sr, bt);
            let first = a as f64 / sr + off / sr;
            print!("  [{bs:.3} BPM, {:+.1} ms]", wrap(first - gt, beat_t) * 1000.0);
        }
        println!();
        let _ = on;
    }
}

fn fold(mut b: f64) -> f64 {
    while b > 200.0 {
        b /= 2.0;
    }
    while b < 110.0 {
        b *= 2.0;
    }
    b
}

/// For every stage file that has a Traktor entry: our tempo against Traktor's (the ratio class) and the strength of
/// the alternatives 3/4 and 2/3 of ours, per beat. GRIDPROBE_DIR (recursive), GRIDPROBE_NML.
#[test]
#[ignore = "env: requires GRIDPROBE_NML"]
fn tempo_sweep() {
    let nml = String::from_utf8_lossy(&std::fs::read(std::env::var("GRIDPROBE_NML").expect("GRIDPROBE_NML")).unwrap()).to_string();
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(std::env::var("GRIDPROBE_DIR").expect("GRIDPROBE_DIR"))];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(), Some("mp3" | "flac")) {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut seen = std::collections::HashSet::new();
    for p in files {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some((bt, _)) = traktor(&nml, &name) else { continue };
        let Ok(d) = crate::track::decode_file(&p, crate::track::Timeline::Traktor) else { continue };
        let on = crate::autogrid::onset_function(&d.data, d.sr);
        let t = crate::track::analyse(name.clone(), String::new(), d.sr, d.data);
        let bo = t.bpm;
        let sc = crate::autogrid::beat_strengths(&on, d.sr, &[bo, bo * 0.75, bo * 2.0 / 3.0, bo * 0.5]);
        let r = bo / bt;
        let class = if (r - 1.0).abs() < 0.01 { "same" } else if (r - 4.0 / 3.0).abs() < 0.01 { "four_thirds" } else if (r - 2.0).abs() < 0.01 { "double" } else if (r - 0.5).abs() < 0.01 { "half" } else if (r - 1.5).abs() < 0.01 { "three_halves" } else { "other" };
        println!("{class}	{bo:.3}	{bt:.3}	{:.2}	{:.2}	{:.2}	{:.2}	{:.2}	{:.2}	{:.2}	{:.2}	{name}", sc[0].0, sc[0].1, sc[1].0, sc[1].1, sc[2].0, sc[2].1, sc[3].0, sc[3].1);
    }
}

/// Phase against Traktor's line for every stage file Traktor has, with the flux fold at ours and half a beat on.
#[test]
#[ignore = "env: requires GRIDPROBE_NML"]
fn phase_sweep() {
    let nml = String::from_utf8_lossy(&std::fs::read(std::env::var("GRIDPROBE_NML").expect("GRIDPROBE_NML")).unwrap()).to_string();
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(std::env::var("GRIDPROBE_DIR").expect("GRIDPROBE_DIR"))];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(), Some("mp3" | "flac")) {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut seen = std::collections::HashSet::new();
    for p in files {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some((bt, gt)) = traktor(&nml, &name) else { continue };
        let Ok(d) = crate::track::decode_file(&p, crate::track::Timeline::Traktor) else { continue };
        let sr = d.sr as f64;
        let tr = crate::autogrid::tk_transients(&d.data, d.sr);
        let t = crate::track::analyse(name.clone(), String::new(), d.sr, d.data);
        let beat = 60.0 / bt;
        let err = wrap(t.grid_offset / sr - gt, beat);
        let frac = err / beat;
        let class = if (bt - t.bpm).abs() > 0.5 { "tempo" } else if frac.abs() < 0.03 { "ok" } else if frac.abs() > 0.35 { "half" } else { "other" };
        let mine = t.grid_offset / sr;
        let moved = crate::autogrid::tk_side(&tr, t.bpm, mine);
        let err2 = wrap(moved - gt, beat);
        let frac2 = err2 / beat;
        let class2 = if (bt - t.bpm).abs() > 0.5 { "tempo" } else if frac2.abs() < 0.03 { "ok" } else if frac2.abs() > 0.35 { "half" } else { "other" };
        let (ha, hb, hp) = crate::autogrid::tk_ratio(&tr, t.bpm, mine);
        println!("{class}	{class2}	{:+.1}	{:.2}	{:.2}	{:.2}	{}", err * 1000.0, ha / hp, hb / hp, hb / ha.max(1e-9), name);
    }
}
