//! The read-only timing run (V2-C5): identity for a sample of a music folder. Every file is
//! opened for reading only; each file's size and modified time are compared before and after.
//! Output goes only to the `out` folder given (never into the music folder).
//!
//! sample_run <music folder> <out folder> <max files>

use crate_identity::*;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn SetPriorityClass(h: isize, class: u32) -> i32;
}

fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            walk(&p, out);
        } else if Format::of(&p).is_some() {
            out.push(p);
        }
    }
}

fn stats(name: &str, mut v: Vec<f64>, unit: &str) -> String {
    if v.is_empty() {
        return format!("{name}: n=0");
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let p = |q: f64| v[((q * (n - 1) as f64).round() as usize).min(n - 1)];
    format!("{name}: n={n} min={:.3} mean={:.3} median={:.3} p99={:.3} max={:.3} {unit}", v[0], v.iter().sum::<f64>() / n as f64, p(0.5), p(0.99), v[n - 1])
}

fn main() {
    unsafe { SetPriorityClass(GetCurrentProcess(), 0x4000) };
    let a: Vec<String> = std::env::args().collect();
    let (root, out) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]));
    let max: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(300);
    assert!(!out.starts_with(&root), "the output must not go into the music folder");
    std::fs::create_dir_all(&out).unwrap();
    let mut all = Vec::new();
    walk(&root, &mut all);
    // the stat watcher over every file: one stat call each
    let t = Instant::now();
    let known: Vec<(PathBuf, u64, i128)> = all.iter().filter_map(|p| stat_key(p).ok().map(|(s, m)| (p.clone(), s, m))).collect();
    let first_stat = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let seen = watch::check(&known);
    let second_stat = t.elapsed().as_secs_f64() * 1e3;
    let unchanged = seen.iter().filter(|s| **s == watch::Seen::Unchanged).count();
    // the sample: an even stride through each format, at most `max` in all, in proportion
    let mut by: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for p in &all {
        by.entry(format!("{:?}", Format::of(p).unwrap())).or_default().push(p.clone());
    }
    let total = all.len().max(1);
    let mut sample = Vec::new();
    for v in by.values() {
        let want = ((v.len() * max) / total).max(v.len().min(5)).min(v.len());
        let step = v.len() as f64 / want as f64;
        for k in 0..want {
            sample.push(v[(k as f64 * step) as usize].clone());
        }
    }
    let mut csv = std::fs::File::create(out.join("sample.csv")).unwrap();
    writeln!(csv, "format,file_bytes,payload_bytes,ranges,mp3_class,lame_delay,lame_crc_ok,pcm_md5,quick_ms,hash_ms,hash_mb_s,quick_id,audio_hash,unchanged_after").unwrap();
    let (mut tq, mut th, mut tp) = (Vec::new(), Vec::new(), Vec::new());
    let mut per_fmt: BTreeMap<String, (usize, u64, u64, f64, usize)> = BTreeMap::new();
    let mut classes: BTreeMap<char, usize> = BTreeMap::new();
    let mut by_hash: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
    let mut by_quick: HashMap<[u8; 32], [u8; 32]> = HashMap::new();
    let mut quick_collisions = 0;
    let mut errors = Vec::new();
    let mut changed = 0;
    let mut md5s = 0;
    let all_t = Instant::now();
    let mut bytes_hashed = 0u64;
    for p in &sample {
        let before = stat_key(p).ok();
        let t0 = Instant::now();
        let pl = match payload(p) {
            Ok(x) => x,
            Err(e) => {
                errors.push(format!("{}: {e:?}", p.display()));
                continue;
            }
        };
        tp.push(t0.elapsed().as_secs_f64() * 1e3);
        let t1 = Instant::now();
        let q = quick_id(p, &pl).unwrap();
        let qms = t1.elapsed().as_secs_f64() * 1e3;
        let t2 = Instant::now();
        let h = audio_hash(p, &pl).unwrap();
        let hms = t2.elapsed().as_secs_f64() * 1e3;
        let after = stat_key(p).ok();
        let same = before.is_some() && before == after;
        if !same {
            changed += 1;
        }
        tq.push(qms);
        th.push(hms);
        bytes_hashed += pl.len();
        if let Some(prev) = by_quick.insert(q, h) {
            if prev != h {
                quick_collisions += 1;
            }
        }
        by_hash.entry(h).or_default().push(p.clone());
        let fs = before.map(|b| b.0).unwrap_or(0);
        let f = format!("{:?}", pl.format);
        let e = per_fmt.entry(f.clone()).or_default();
        e.0 += 1;
        e.1 += fs;
        e.2 += pl.len();
        e.3 += hms;
        if let Some(c) = pl.mp3_class {
            *classes.entry(c).or_default() += 1;
        }
        if pl.pcm_md5.is_some() {
            md5s += 1;
            e.4 += 1;
        }
        let mbs = pl.len() as f64 / 1e6 / (hms / 1e3).max(1e-9);
        writeln!(
            csv,
            "{f},{fs},{},{},{},{},{},{},{qms:.3},{hms:.3},{mbs:.1},{},{},{same}",
            pl.len(),
            pl.ranges.len(),
            pl.mp3_class.map(String::from).unwrap_or_default(),
            pl.lame.map(|l| l.delay.to_string()).unwrap_or_default(),
            pl.lame.map(|l| l.crc_ok.to_string()).unwrap_or_default(),
            pl.pcm_md5.is_some(),
            hex(&q),
            hex(&h)
        )
        .unwrap();
    }
    let wall = all_t.elapsed().as_secs_f64();
    let dups: Vec<_> = by_hash.values().filter(|v| v.len() > 1).collect();
    let mut s = String::new();
    s += &format!("music folder (read-only): {} audio files; sample {} ({})\n", all.len(), sample.len(), by.iter().map(|(k, v)| format!("{k} {}", v.len())).collect::<Vec<_>>().join(", "));
    s += &format!("stat watcher: first stat of all {} files {first_stat:.1} ms, the check again {second_stat:.1} ms ({:.1} us a file), {unchanged} unchanged\n", known.len(), second_stat * 1e3 / known.len().max(1) as f64);
    s += &format!("{}\n", stats("payload reader (header and tag walk)", tp, "ms"));
    s += &format!("{}\n", stats("quick_id (3 x 64 KiB)", tq, "ms"));
    s += &format!("{}\n", stats("audio_hash (whole payload)", th, "ms"));
    s += &format!("whole sample: {:.1} s, {:.0} MB hashed, {:.0} MB/s overall\n", wall, bytes_hashed as f64 / 1e6, bytes_hashed as f64 / 1e6 / wall.max(1e-9));
    for (k, (n, fb, pb, ms, md5)) in &per_fmt {
        s += &format!("  {k}: {n} files, payload {:.1} % of the file bytes, hash {:.0} MB/s{}\n", *pb as f64 / *fb.max(&1) as f64 * 100.0, *pb as f64 / 1e6 / (ms / 1e3).max(1e-9), if k == "Flac" { format!(", STREAMINFO MD5 set in {md5} of {n}") } else { String::new() });
    }
    s += &format!("MP3 classes: {classes:?}\n");
    s += &format!("files with the same audio_hash as another: {} groups ({} files)\n", dups.len(), dups.iter().map(|v| v.len()).sum::<usize>());
    s += &format!("quick_id equal but audio_hash different: {quick_collisions}\n");
    s += &format!("FLAC MD5 present: {md5s}\n");
    s += &format!("files whose size or modified time differed after reading: {changed} (must be 0)\n");
    s += &format!("unreadable: {}\n", errors.len());
    for e in &errors {
        s += &format!("  {e}\n");
    }
    print!("{s}");
    std::fs::write(out.join("summary.txt"), s).unwrap();
}
