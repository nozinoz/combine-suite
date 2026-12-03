// c11 bench: rekordcrate 0.3.0 as a dumper (Debug text per row; the python side normalises) and a timer.
use binrw::BinRead;
use rekordcrate::anlz::ANLZ;
use rekordcrate::pdb::{Header, PageType};
use std::time::Instant;

fn dump_pdb(path: &str) -> Result<(), String> {
    let mut r = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    let h = Header::read(&mut r).map_err(|e| format!("header: {e}"))?;
    for t in h.tables.iter() {
        let pages = h.read_pages(&mut r, binrw::Endian::NATIVE, (&t.first_page, &t.last_page)).map_err(|e| format!("pages: {e}"))?;
        for p in pages {
            for g in p.row_groups.iter() {
                for row in g.present_rows() {
                    println!("ROW {:?} {:?}", t.page_type, row);
                }
            }
        }
    }
    Ok(())
}
fn dump_anlz(path: &str) -> Result<(), String> {
    let mut r = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    let a = ANLZ::read(&mut r).map_err(|e| format!("anlz: {e}"))?;
    for s in a.sections.iter() {
        println!("SEC {:?}", s.content);
    }
    Ok(())
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    // rc_bench pdb|anlz FILE [repeat N: only time, no output]
    let kind = a[1].as_str();
    let n: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    if n > 0 {
        let t = Instant::now();
        let mut ok = 0;
        for _ in 0..n {
            let r = if kind == "pdb" { parse_only_pdb(&a[2]) } else { parse_only_anlz(&a[2]) };
            if r.is_ok() { ok += 1; }
        }
        println!("TIME {} runs {} ok {:.6} s per run", n, ok, t.elapsed().as_secs_f64() / n as f64);
        return;
    }
    let r = if kind == "pdb" { dump_pdb(&a[2]) } else { dump_anlz(&a[2]) };
    if let Err(e) = r {
        println!("ERROR {e}");
        std::process::exit(2);
    }
}
fn parse_only_pdb(path: &str) -> Result<(), String> {
    let mut r = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    let h = Header::read(&mut r).map_err(|e| e.to_string())?;
    let mut n = 0usize;
    for t in h.tables.iter() {
        let pages = h.read_pages(&mut r, binrw::Endian::NATIVE, (&t.first_page, &t.last_page)).map_err(|e| e.to_string())?;
        for p in pages {
            for g in p.row_groups.iter() {
                n += g.present_rows().count();
            }
        }
    }
    let _ = (n, PageType::Tracks);
    Ok(())
}
fn parse_only_anlz(path: &str) -> Result<(), String> {
    let mut r = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    ANLZ::read(&mut r).map(|_| ()).map_err(|e| e.to_string())
}
