//! What the Editor keeps in the library besides cues and the grid itself (EDT-OP-012, 009, 026, 027): the grid lock (`grid.locked`), the downbeat (an
//! `analysis` row 'downbeat': the beat of the grid that is beat 1 of a bar, 0..3), the trim (an `analysis` row 'trim': "start_ms,end_ms") and the gain
//! (`record.gain_trim_db`). All in the library; the music file is never cut or changed.
use combine_library::{LibraryHandle, Progress, Role};
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;

/// The grid markers of a song (EDT-OP-010): up to 8 (beat position in ms, tempo from there), kept sorted. A grid with markers has a different tempo after each one.
pub const MAX_MARKERS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Markers {
    pub n: usize,
    pub m: [(f64, f64); MAX_MARKERS],
}

impl Markers {
    pub fn list(&self) -> &[(f64, f64)] {
        &self.m[..self.n]
    }
    pub fn from_vec(mut v: Vec<(f64, f64)>) -> Markers {
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        v.truncate(MAX_MARKERS);
        let mut m = [(0.0, 0.0); MAX_MARKERS];
        for (i, x) in v.iter().enumerate() {
            m[i] = *x;
        }
        Markers { n: v.len(), m }
    }
    fn to_text(&self) -> Option<String> {
        if self.n == 0 {
            None
        } else {
            Some(self.list().iter().map(|(ms, b)| format!("{ms}:{b}")).collect::<Vec<_>>().join(";"))
        }
    }
    fn from_text(s: &str) -> Markers {
        Markers::from_vec(s.split(';').filter_map(|p| p.split_once(':')).filter_map(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok().filter(|v| *v > 0.0)?))).collect())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extras {
    pub markers: Markers,
    pub downbeat: i64,
    pub trim: (Option<f64>, Option<f64>),
    pub gain_db: Option<f64>,
    pub eq_bands: [f32; 10],
    pub locked: bool,
}

fn eq_to_text(eq: &[f32; 10]) -> Option<String> {
    if eq.iter().all(|v| v.abs() < 1e-4) {
        None
    } else {
        Some(eq.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(","))
    }
}

fn eq_from_text(s: &str) -> [f32; 10] {
    let mut out = [0.0f32; 10];
    for (i, part) in s.split(',').take(10).enumerate() {
        if let Ok(v) = part.trim().parse::<f32>() {
            out[i] = v.clamp(-12.0, 12.0);
        }
    }
    out
}

pub fn read(db: &Path, uid: [u8; 16]) -> Extras {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Extras::default() };
    let _ = c.busy_timeout(std::time::Duration::from_millis(200));
    let an = |kind: &str| -> Option<String> { c.query_row("SELECT a.result FROM analysis a JOIN record r ON r.id = a.record WHERE r.uid = ?1 AND a.kind = ?2", params![uid.to_vec(), kind], |r| r.get(0)).ok().flatten() };
    let downbeat = an("downbeat").and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let trim = an("trim")
        .map(|s| {
            let mut p = s.split(',').map(|v| v.trim().parse::<f64>().ok());
            (p.next().flatten(), p.next().flatten())
        })
        .unwrap_or((None, None));
    let eq_bands = an("eq").map(|s| eq_from_text(&s)).unwrap_or([0.0; 10]);
    let gain_db = c.query_row("SELECT gain_trim_db FROM record WHERE uid = ?1", [uid.to_vec()], |r| r.get::<_, Option<f64>>(0)).ok().flatten();
    let locked = c.query_row("SELECT g.locked FROM grid g JOIN record r ON r.id = g.record WHERE r.uid = ?1", [uid.to_vec()], |r| r.get::<_, i64>(0)).map(|v| v != 0).unwrap_or(false);
    let markers = an("markers").map(|s| Markers::from_text(&s)).unwrap_or_default();
    Extras { markers, downbeat, trim, gain_db, eq_bands, locked }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub enum Set {
    Downbeat(i64),
    Trim(Option<f64>, Option<f64>),
    Gain(Option<f64>),
    GainEq(Option<f64>, [f32; 10]),
    Locked(bool),
    Markers(Markers),
}

pub fn write(h: &LibraryHandle, uid: [u8; 16], s: Set) -> Result<(), String> {
    let mut s = Some(s);
    h.run_write(Role::Prep, move |b| {
        let Some(s) = s.take() else { return Ok(Progress::Done) };
        let rev = b.next_rev()?;
        let tx = b.tx();
        let t = now_ms();
        let Some(rec): Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [uid.to_vec()], |r| r.get(0)).ok() else { return Ok(Progress::Done) };
        let put = |kind: &str, result: Option<String>| {
            let _ = match result {
                Some(r) => tx.execute(
                    "INSERT OR REPLACE INTO analysis(record, kind, algorithm, source, result, edited, locked, made_at, rev) VALUES (?1, ?2, 'crate-editor', 'user', ?3, 1, 0, ?4, ?5)",
                    params![rec, kind, r, t, rev],
                ),
                None => tx.execute("DELETE FROM analysis WHERE record = ?1 AND kind = ?2", params![rec, kind]),
            };
        };
        match s {
            Set::Downbeat(n) => put("downbeat", Some(n.rem_euclid(4).to_string())),
            Set::Trim(a, z) => put("trim", if a.is_none() && z.is_none() { None } else { Some(format!("{},{}", a.map(|v| v.to_string()).unwrap_or_default(), z.map(|v| v.to_string()).unwrap_or_default())) }),
            Set::Markers(m) => put("markers", m.to_text()),
            Set::Gain(g) => {
                let _ = tx.execute("UPDATE record SET gain_trim_db = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1", params![rec, g, t, rev]);
            }
            Set::GainEq(g, eq) => {
                let _ = tx.execute("UPDATE record SET gain_trim_db = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1", params![rec, g, t, rev]);
                put("eq", eq_to_text(&eq));
            }
            Set::Locked(l) => {
                let _ = tx.execute("UPDATE grid SET locked = ?2, modified_at = ?3, rev = ?4 WHERE record = ?1", params![rec, l as i64, t, rev]);
            }
        }
        Ok(Progress::Done)
    })
    .map(|_| ())
    .map_err(|e| e.plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downbeat_trim_gain_and_lock_are_kept_and_read_back() {
        use combine_library::api::{ImportGrid, ImportRecord};
        let dir = std::env::temp_dir().join(format!("crate-ed-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let rec = ImportRecord { title: "A".into(), artist: "B".into(), path: dir.join("a.wav").display().to_string(), grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 500.0, locked: false, anchors: vec![] }), ..Default::default() };
        lib.handle.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = lib.handle.find_by_path(&dir.join("a.wav").display().to_string()).unwrap().expect("in");
        let db = dir.join(crate::library::DB_NAME);
        assert_eq!(read(&db, uid), Extras::default());
        write(&lib.handle, uid, Set::Downbeat(6)).unwrap();
        write(&lib.handle, uid, Set::Trim(Some(2000.0), None)).unwrap();
        write(&lib.handle, uid, Set::Gain(Some(1.5))).unwrap();
        write(&lib.handle, uid, Set::Locked(true)).unwrap();
        let e = read(&db, uid);
        assert_eq!((e.downbeat, e.trim, e.gain_db, e.locked), (2, (Some(2000.0), None), Some(1.5), true));
        write(&lib.handle, uid, Set::Trim(None, None)).unwrap();
        assert_eq!(read(&db, uid).trim, (None, None));
        write(&lib.handle, uid, Set::Markers(Markers::from_vec(vec![(60000.0, 126.5), (30000.0, 124.0)]))).unwrap();
        assert_eq!(read(&db, uid).markers.list(), &[(30000.0, 124.0), (60000.0, 126.5)]);
        write(&lib.handle, uid, Set::Markers(Markers::default())).unwrap();
        assert_eq!(read(&db, uid).markers.n, 0);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
