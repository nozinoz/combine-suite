//! Test builds only: what a track load costs, stage by stage. LOADCOST_FILE=<song>
#![cfg(test)]

#[test]
#[ignore = "env: requires LOADCOST_FILE"]
fn load_cost() {
    let f = std::env::var("LOADCOST_FILE").expect("LOADCOST_FILE");
    let p = std::path::Path::new(&f);
    let t0 = std::time::Instant::now();
    let d = crate::track::decode_file(p, crate::track::Timeline::Traktor).unwrap();
    println!("decode {:?}  ({} frames)", t0.elapsed(), d.data.len() / 2);
    // a fresh analysis, then the same with its result stored (what a load with a saved analysis does)
    let t1 = std::time::Instant::now();
    let t = crate::track::analyse("T".into(), String::new(), d.sr, d.data.clone());
    println!("full analysis (waveform + tempo + key) {:?}", t1.elapsed());
    let known = crate::track::Detected { bpm: t.auto_bpm, grid_offset: t.auto_grid, key: t.key };
    let t2 = std::time::Instant::now();
    let _ = crate::track::analyse_with("T".into(), String::new(), d.sr, d.data.clone(), Some(known));
    println!("analyse_with a stored result (the load path) {:?}", t2.elapsed());
    let t3 = std::time::Instant::now();
    let _ = crate::track::detect_key(&d.data, d.sr);
    println!("key detection alone {:?}", t3.elapsed());

    // the real load path: a first load (analyses and saves), then a second one with the stored analysis
    let dir = std::env::temp_dir().join(format!("harvesta-loadcost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for k in 1..=3 {
        let (_, took) = crate::track::load_file_in(&dir, p, "T".into(), String::new()).unwrap();
        println!("load {k}: decode {:?}, analysis {:?}, reused {}", took.decode, took.analysis, took.reused);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
