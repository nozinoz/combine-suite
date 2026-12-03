//! Read-only census of MP3 heads in a folder: class, encoder, MPEG version, and the offset each
//! profile gives. Opens each file for reading only, reads the head bytes, and checks the size
//! and modified time are unchanged after. Writes only the CSV named on the command line.
//!
//! class_scan <folder> <out.csv>

use crate_perfdata::cp1;
use crate_perfdata::profile::Profile;
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[2]);
    let profiles = Profile::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles")).unwrap();
    let mut rows = vec!["file,mpeg_frame,class,encoder,delay,padding,crc_ok,cp1_cut,traktor_offset,harvesta1_gapless_offset,symphonia_trusts".to_string()];
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp3"))).collect();
    files.sort();
    let mut changed = 0;
    for p in &files {
        let m0 = std::fs::metadata(p).unwrap();
        let (len0, t0) = (m0.len(), m0.modified().unwrap());
        let mut f = crate_identity::open_ro(p).unwrap();
        let mut h10 = [0u8; 10];
        f.read_exact(&mut h10).unwrap();
        let skip = cp1::id3v2_end(&h10) as u64;
        f.seek(SeekFrom::Start(skip)).unwrap();
        let mut b = vec![0u8; 8192];
        let n = f.read(&mut b).unwrap();
        b.truncate(n);
        drop(f);
        let m1 = std::fs::metadata(p).unwrap();
        if m1.len() != len0 || m1.modified().unwrap() != t0 {
            changed += 1;
        }
        let Some(h) = cp1::mp3_head(&b) else {
            rows.push(format!("{},,,,,,,,,,", p.file_name().unwrap().to_string_lossy()));
            *count.entry("no frame found".into()).or_default() += 1;
            continue;
        };
        let enc = h.encoder.map(|e| String::from_utf8_lossy(&e).replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "?")).unwrap_or_default();
        let (d, pd, ok) = h.lame.map_or((String::new(), String::new(), String::new()), |l| (l.delay.to_string(), l.padding.to_string(), l.crc_ok.to_string()));
        let key = format!("class {} | {} | {} | tag frame {} | cp1 cut {} | traktor +{}", h.class.unwrap_or('-'), if h.frame_len == 1152 { "MPEG 1" } else { "MPEG 2" }, if enc.is_empty() { "no LAME ext".to_string() } else { enc[..4.min(enc.len())].to_string() }, h.tag_frame, cp1::plain_to_cp1(&h), profiles["traktor-4"].offset(Some(&h)));
        *count.entry(key).or_default() += 1;
        rows.push(format!(
            "{},{},{},{},{d},{pd},{ok},{},{},{},{}",
            p.file_name().unwrap().to_string_lossy(),
            h.frame_len,
            h.class.unwrap_or('-'),
            enc,
            cp1::plain_to_cp1(&h),
            profiles["traktor-4"].offset(Some(&h)),
            profiles["harvesta1-gapless"].offset(Some(&h)),
            cp1::symphonia_trusts(&h)
        ));
    }
    std::fs::write(&out, rows.join("\n") + "\n").unwrap();
    println!("{} MP3s, {changed} changed (must be 0)", files.len());
    for (k, v) in count {
        println!("{v:4}  {k}");
    }
}
