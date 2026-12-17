//! Scale test of the match step on a GENERATED fixture (synthetic rows and staged tracks, no music).
//! Ignored in the normal run; start it explicitly:
//!   cargo test --release --test scale -- --ignored --nocapture
//! Budgets (proposal, Mini PC): the match step (library load + plan) for 100,000 staged tracks against
//! 105,000 library records under COMBINE_BUDGET_S seconds (default 5) and memory growth under
//! COMBINE_BUDGET_MB (default 300). The reader's own time and memory are reported separately.

use combine_adapters::matcher::{plan, FileState, LibView};
use combine_adapters::rekordbox_xml;
use rusqlite::params;
use std::path::PathBuf;
use std::time::Instant;

const N: usize = 100_000;

#[cfg(windows)]
fn mem_mb() -> (f64, f64) {
    #[repr(C)]
    struct Pmc {
        cb: u32,
        page_faults: u32,
        peak_ws: usize,
        ws: usize,
        a: usize,
        b: usize,
        c: usize,
        d: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(h: isize, p: *mut Pmc, cb: u32) -> i32;
    }
    unsafe {
        let mut m = std::mem::zeroed::<Pmc>();
        m.cb = std::mem::size_of::<Pmc>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) == 0 {
            return (0.0, 0.0);
        }
        (m.ws as f64 / 1048576.0, m.peak_ws as f64 / 1048576.0)
    }
}
#[cfg(not(windows))]
fn mem_mb() -> (f64, f64) {
    (0.0, 0.0)
}

fn env_f(k: &str, d: f64) -> f64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

fn pct(s: &str) -> String {
    s.replace(' ', "%20")
}

/// The library's file name for record i, and its folder.
fn name(i: usize) -> String {
    format!("Artist{} - Track {i}.mp3", i % 997)
}
fn folder(i: usize) -> String {
    format!("Genre{}", i % 50)
}
fn secs(i: usize) -> i64 {
    180 + (i % 200) as i64
}

#[test]
#[ignore = "100k track adapter diff/merge scale benchmark; run --ignored explicitly"]
fn match_100k_tracks_inside_the_budget() {
    let dir = std::env::temp_dir().join("combine-adapters-scale").join(format!("run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db: PathBuf = dir.join("crate.db");

    // ---- fixture 1: the library (105,000 records: 100,000 plus 5,000 same-name twins) ----
    let t0 = Instant::now();
    {
        let l = crate_schema::open(&db).unwrap();
        let c = l.conn;
        c.execute("INSERT INTO root(id, last_path, modified_at, rev) VALUES (1, 'D:\\Music', 0, 1)", []).unwrap();
        c.execute_batch("BEGIN").unwrap();
        {
            let mut rec = c
                .prepare("INSERT INTO record(uid, file_size, duration_frames, sample_rate, created_at, modified_at, rev) VALUES (?1, ?2, ?3, 44100, 0, 0, 1)")
                .unwrap();
            let mut path = c
                .prepare("INSERT INTO record_path(record, root, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, 1, ?2, lower(?2), 1, 0, 1)")
                .unwrap();
            let mut uid = 0u64;
            let mut add = |rel: String, size: i64, sec: i64| {
                uid += 1;
                let mut u = [0u8; 16];
                u[..8].copy_from_slice(&uid.to_le_bytes());
                rec.execute(params![&u[..], size, sec * 44100]).unwrap();
                let id = c.last_insert_rowid();
                path.execute(params![id, rel]).unwrap();
            };
            for i in 0..N {
                add(format!("{}\\{}", folder(i), name(i)), 5_000_000 + i as i64, secs(i));
                // group 18 (5%): a twin with the same file name and duration in another folder
                if i % 20 == 18 {
                    add(format!("Twins\\{}", name(i)), 5_000_000 + i as i64, secs(i));
                }
            }
        }
        c.execute_batch("COMMIT").unwrap();
    }
    let t_fix_lib = t0.elapsed().as_secs_f64();

    let (ws_base, peak_base) = mem_mb(); // before the XML text and the staged tracks exist
    // ---- fixture 2: the staged tracks as a realistic rekordbox XML (25 attributes each) ----
    let t0 = Instant::now();
    let mut xml = String::with_capacity(N * 700);
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DJ_PLAYLISTS Version=\"1.0.0\"><PRODUCT Name=\"rekordbox\" Version=\"7.2.20\" Company=\"X\"/>");
    xml.push_str(&format!("<COLLECTION Entries=\"{N}\">"));
    let (mut exp_path, mut exp_dur, mut exp_new, mut exp_amb) = (0usize, 0usize, 0usize, 0usize);
    for i in 0..N {
        let (loc_dir, loc_name, total) = match i % 20 {
            // 70%: the same path, half of them written in other case and with forward slashes
            0..=13 => {
                exp_path += 1;
                if i % 2 == 0 {
                    (format!("D:/Music/{}", folder(i)), name(i), secs(i))
                } else {
                    (format!("d:/MUSIC/{}", folder(i).to_uppercase()), name(i).to_uppercase(), secs(i))
                }
            }
            // 10%: moved to another folder, same name and duration (+1 s)
            14 | 15 => {
                exp_dur += 1;
                ("E:/Moved".to_string(), name(i), secs(i) + 1)
            }
            // 10%: not in the library
            16 | 17 => {
                exp_new += 1;
                ("E:/Fresh".to_string(), format!("Brand New {i}.mp3"), 200)
            }
            // 5%: moved, and two library records answer to the name: ambiguous
            18 => {
                exp_amb += 1;
                ("E:/Moved".to_string(), name(i), secs(i))
            }
            // 5%: same name but a very different duration: a new song
            _ => {
                exp_new += 1;
                ("E:/Moved".to_string(), name(i), secs(i) + 500)
            }
        };
        let loc = pct(&format!("file://localhost/{loc_dir}/{loc_name}"));
        xml.push_str(&format!(
            "<TRACK TrackID=\"{i}\" Name=\"Track {i}\" Artist=\"Artist{}\" Composer=\"\" Album=\"Album {}\" Grouping=\"\" Genre=\"House\" Kind=\"MP3 File\" Size=\"{}\" TotalTime=\"{total}\" DiscNumber=\"0\" TrackNumber=\"1\" Year=\"2020\" AverageBpm=\"124.00\" DateAdded=\"2026-11-08\" BitRate=\"320\" SampleRate=\"44100\" Comments=\"\" PlayCount=\"0\" Rating=\"0\" Location=\"{loc}\" Remixer=\"\" Tonality=\"8A\" Label=\"\" Mix=\"\"><TEMPO Inizio=\"0.025\" Bpm=\"124.00\" Metro=\"4/4\" Battito=\"1\"/><POSITION_MARK Name=\"\" Type=\"0\" Start=\"14.520\" Num=\"0\" Red=\"255\" Green=\"55\" Blue=\"111\"/></TRACK>",
            i % 997,
            i % 300,
            5_000_000 + i
        ));
    }
    xml.push_str("</COLLECTION></DJ_PLAYLISTS>");
    let xml_mb = xml.len() as f64 / 1048576.0;
    let t_fix_xml = t0.elapsed().as_secs_f64();

    // ---- the reader ----
    let (ws0, _) = mem_mb();
    let t0 = Instant::now();
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let t_parse = t0.elapsed().as_secs_f64();
    assert_eq!(col.tracks.len(), N);
    drop(xml);
    let (ws_parsed, peak_parsed) = mem_mb();

    // ---- the match step: library load + plan ----
    let t0 = Instant::now();
    let view = LibView::load(&db).unwrap();
    let t_load = t0.elapsed().as_secs_f64();
    let (ws_loaded, _) = mem_mb();
    let t1 = Instant::now();
    let p = plan(&col, &view);
    let t_plan = t1.elapsed().as_secs_f64();
    let (ws_planned, peak_end) = mem_mb();

    let c = &p.counts;
    eprintln!("fixture: library {t_fix_lib:.1}s, xml {t_fix_xml:.1}s ({xml_mb:.0} MB of XML)");
    eprintln!("reader: {t_parse:.2}s for {N} tracks; working set before {ws0:.0} MB -> after (xml freed) {ws_parsed:.0} MB, peak so far {peak_parsed:.0} MB");
    eprintln!("match step: library load {t_load:.2}s ({} records), plan {t_plan:.2}s; working set after load {ws_loaded:.0} MB, after plan {ws_planned:.0} MB; process peak {peak_end:.0} MB", view.records());
    eprintln!("{}", p.to_text());

    // counts first: a fast wrong answer is no answer
    assert_eq!(view.records(), N + N / 20);
    assert_eq!(c.total, N);
    assert_eq!(c.by_path, exp_path, "path matches");
    assert_eq!(c.by_name_duration, exp_dur, "name+duration matches");
    assert_eq!(c.new, exp_new, "new");
    assert_eq!(c.ambiguous, exp_amb, "ambiguous");
    assert_eq!(c.by_quick_id + c.by_audio_hash + c.by_name_size, 0);
    // every path-matched row never looked at the disk
    assert!(p.rows.iter().filter(|r| matches!(r.verdict, combine_adapters::matcher::Verdict::Matched { how: combine_adapters::matcher::How::Path, .. })).all(|r| r.file == FileState::NotChecked));

    // the budget
    // Slice 4 budgets (Strategy): parsing 100k adds at most 150 MB and takes at most 2 s; the match
    // step at most 5 s and 300 MB; the whole pipeline (reader + matcher) grows the process by at most
    // 300 MB. Growth is the working set against `ws_base` (taken before the XML text existed).
    let budget_s = env_f("COMBINE_BUDGET_S", 5.0);
    let budget_parse_s = env_f("COMBINE_BUDGET_PARSE_S", 2.0);
    let budget_parse_mb = env_f("COMBINE_BUDGET_PARSE_MB", 150.0);
    let budget_mb = env_f("COMBINE_BUDGET_MB", 300.0);
    let t_match = t_load + t_plan;
    let grew_match = (ws_planned - ws_parsed).max(0.0);
    let grew_parse = (ws_parsed - ws_base).max(0.0);
    let grew_all = (ws_planned - ws_base).max(0.0);
    eprintln!("before slice 4 (recorded): parse +387 MB, process peak 519 MB");
    eprintln!("now: parse {t_parse:.2}s +{grew_parse:.0} MB; match {t_match:.2}s +{grew_match:.0} MB; pipeline +{grew_all:.0} MB; process peak {peak_end:.0} MB (peak at start {peak_base:.0} MB)");
    assert!(t_parse < budget_parse_s, "parse took {t_parse:.2}s, budget {budget_parse_s}s");
    assert!(t_match < budget_s, "match step took {t_match:.2}s, budget {budget_s}s");
    if ws_planned > 0.0 {
        assert!(grew_parse < budget_parse_mb, "parse grew {grew_parse:.0} MB, budget {budget_parse_mb} MB");
        assert!(grew_match < budget_mb, "match step grew {grew_match:.0} MB, budget {budget_mb} MB");
        assert!(grew_all < budget_mb, "pipeline grew {grew_all:.0} MB, budget {budget_mb} MB");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What step (b) costs per file: real (small, generated) WAV files through quick_id. The library holds
/// the quick_id of each, the staged path is somewhere else, so every row goes down the file branch.
#[test]
#[ignore = "100k track adapter diff/merge scale benchmark; run --ignored explicitly"]
fn step_b_cost_per_existing_file() {
    use combine_adapters::matcher::{How, Verdict};
    use crate_identity as id;
    let dir = std::env::temp_dir().join("combine-adapters-scale").join(format!("stepb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    const F: usize = 500;
    let db = dir.join("crate.db");
    let l = crate_schema::open(&db).unwrap();
    let mut xml = String::from("<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7\"/><COLLECTION Entries=\"500\">");
    l.conn.execute("INSERT INTO root(id, last_path, modified_at, rev) VALUES (1, 'D:\\Gone', 0, 1)", []).unwrap();
    for i in 0..F {
        let f = dir.join(format!("w{i}.wav"));
        let n = 200_000usize;
        let mut b = Vec::with_capacity(n + 44);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + n) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&44100u32.to_le_bytes());
        b.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n as u32).to_le_bytes());
        let mut x = i as u32 + 7;
        for _ in 0..n {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            b.push((x >> 24) as u8);
        }
        std::fs::write(&f, &b).unwrap();
        let pl = id::payload(&f).unwrap();
        let q = id::quick_id(&f, &pl).unwrap();
        l.conn
            .execute("INSERT INTO record(uid, quick_id, created_at, modified_at, rev) VALUES (?1, ?2, 0, 0, 1)", params![&(i as u128).to_le_bytes()[..], &q[..]])
            .unwrap();
        let rid = l.conn.last_insert_rowid();
        l.conn
            .execute("INSERT INTO record_path(record, root, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, 1, ?2, lower(?2), 1, 0, 1)", params![rid, format!("old{i}.wav")])
            .unwrap();
        let loc = format!("file://localhost/{}", f.to_string_lossy().replace('\\', "/"));
        xml.push_str(&format!("<TRACK TrackID=\"{i}\" Location=\"{}\"/>", pct(&loc)));
    }
    xml.push_str("</COLLECTION></DJ_PLAYLISTS>");
    drop(l);
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let view = LibView::load(&db).unwrap();
    let t0 = Instant::now();
    let p = plan(&col, &view);
    let dt = t0.elapsed().as_secs_f64();
    eprintln!("step (b): {F} existing files, {dt:.3}s = {:.2} ms per file (warm file cache); 100,000 files would be about {:.0}s", dt * 1000.0 / F as f64, dt * 100_000.0 / F as f64);
    assert!(p.rows.iter().all(|r| matches!(r.verdict, Verdict::Matched { how: How::QuickId, .. })), "{}", p.to_text());
    let _ = std::fs::remove_dir_all(&dir);
}
