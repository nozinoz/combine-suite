//! Import from a Pioneer / rekordbox USB stick (IMP-028, 043, 071), read only. The stick's export is `PIONEER\rekordbox\export.pdb` (a DeviceSQL database of 4096-byte pages:
//! tracks, artists, albums, genres, keys, playlists) and, for each track, an analysis file `PIONEER\USBANLZ\...\ANLZxxxx.DAT` (beat grid and cue marks, big-endian tags).
//! Nothing here writes: the files are only read, and nothing is ever created in the PIONEER folder.
use crate::mixxx_import::{List, Mixxx};
use combine_library::api::{ImportCue, ImportGrid, ImportRecord};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const PAGE: usize = 4096;

fn u16le(d: &[u8], p: usize) -> usize {
    d.get(p..p + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn u32le(d: &[u8], p: usize) -> usize {
    d.get(p..p + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}
fn u16be(d: &[u8], p: usize) -> usize {
    d.get(p..p + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize)
}
fn u32be(d: &[u8], p: usize) -> usize {
    d.get(p..p + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Where the export lives for a picked folder (the stick's root, its PIONEER folder, or the `rekordbox` folder) or a picked `export.pdb`.
pub fn find_export(picked: &Path) -> Option<PathBuf> {
    if picked.is_file() {
        return Some(picked.to_path_buf());
    }
    [picked.join("PIONEER").join("rekordbox").join("export.pdb"), picked.join("rekordbox").join("export.pdb"), picked.join("export.pdb")].into_iter().find(|p| p.is_file())
}

/// The first plugged-in drive that holds a rekordbox export, found once in the background (a drive letter that is not there answers at once, a slow one must not hold the window).
pub fn stick() -> Option<PathBuf> {
    use std::sync::{Mutex, Once};
    static HIT: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            let hit = ('D'..='Z').map(|l| PathBuf::from(format!("{l}:\\"))).find(|d| d.join("PIONEER").join("rekordbox").join("export.pdb").is_file());
            if let Ok(mut g) = HIT.lock() {
                *g = Some(hit);
            }
        });
    });
    HIT.lock().ok().and_then(|g| g.clone()).flatten()
}

/// The stick's root for a found export (the folder that holds PIONEER), where the music is.
fn root_of(pdb: &Path) -> PathBuf {
    pdb.ancestors().find(|a| a.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("PIONEER"))).and_then(|a| a.parent()).map(Path::to_path_buf).unwrap_or_else(|| pdb.parent().map(Path::to_path_buf).unwrap_or_default())
}

/// A DeviceSQL string at `p`: a short ASCII string (flag bit 0 set, length in the flag byte), a long ASCII string (0x40), or a UTF-16 string (0x90).
fn dstring(d: &[u8], p: usize) -> String {
    let Some(&f) = d.get(p) else { return String::new() };
    if f & 1 == 1 {
        let n = (f >> 1) as usize;
        return d.get(p + 1..p + n).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    }
    let n = u16le(d, p + 1);
    match f {
        0x40 => d.get(p + 4..p + n).map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').to_string()).unwrap_or_default(),
        0x90 => d.get(p + 4..p + n).map(|b| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).trim_end_matches('\0').to_string()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The byte positions of every present row of a table, walking its pages from the first to the last.
fn table_rows(d: &[u8], kind: usize) -> Vec<usize> {
    let tables = u32le(d, 8);
    let mut out = Vec::new();
    for t in 0..tables.min(64) {
        let e = 0x1c + t * 16;
        if u32le(d, e) != kind {
            continue;
        }
        let (first, last) = (u32le(d, e + 8), u32le(d, e + 12));
        let mut page = first;
        for _ in 0..100_000 {
            let p = page * PAGE;
            if p + PAGE > d.len() {
                break;
            }
            // a data page: its flags byte has no 0x40 ("strange page") bit
            if d[p + 0x1b] & 0x40 == 0 && u32le(d, p + 8) == kind {
                let (small, large) = (d[p + 0x18] as usize, u16le(d, p + 0x22));
                let n = if large > small && large != 0x1fff { large } else { small };
                for i in 0..n {
                    let (g, j) = (i / 16, i % 16);
                    let gs = p + PAGE - (g + 1) * 36;
                    if gs < p || (u16le(d, gs + 32) >> j) & 1 == 0 {
                        continue;
                    }
                    out.push(p + 0x28 + u16le(d, gs + 2 * (15 - j)));
                }
            }
            if page == last {
                break;
            }
            page = u32le(d, p + 12);
        }
    }
    out
}

/// A name row of the artists (2) or albums (3) table: the name is `near` bytes into the row, or `far` when the row's subtype says so.
fn names(d: &[u8], kind: usize) -> HashMap<usize, String> {
    let mut m = HashMap::new();
    for r in table_rows(d, kind) {
        let sub = u16le(d, r);
        let (id, near_at, far_at, far_sub) = if kind == 2 { (u32le(d, r + 4), 9, 10, 0x64) } else { (u32le(d, r + 12), 21, 22, 0x84) };
        let ofs = if sub == far_sub { u16le(d, r + far_at) } else { *d.get(r + near_at).unwrap_or(&0) as usize };
        m.insert(id, dstring(d, r + ofs));
    }
    m
}

/// A table whose rows are an id and a name string (genres 1 at 4; keys 5 at 8).
fn id_names(d: &[u8], kind: usize, at: usize) -> HashMap<usize, String> {
    table_rows(d, kind).into_iter().map(|r| (u32le(d, r), dstring(d, r + at))).collect()
}

/// Read the stick's export; the analysis files beside it give each track's beat grid and cues.
pub fn read(picked: &Path) -> Result<Mixxx, String> {
    let pdb = find_export(picked).ok_or("no PIONEER\\rekordbox\\export.pdb was found there: pick the stick's drive, or its export.pdb")?;
    let d = std::fs::read(&pdb).map_err(|e| format!("the export could not be read: {e}"))?;
    let root = root_of(&pdb);
    let mut m = parse(&d, &root)?;
    for r in m.tracks.iter_mut() {
        let Some(a) = r.facts.iter().find(|(k, _)| k == "analyze_path").map(|(_, v)| v.clone()) else { continue };
        if let Ok(bytes) = std::fs::read(root.join(a.trim_start_matches(['/', '\\']).replace('/', "\\"))) {
            anlz(&bytes, r);
        }
    }
    Ok(m)
}

fn parse(d: &[u8], root: &Path) -> Result<Mixxx, String> {
    if d.len() < 0x1c || u32le(d, 4) != PAGE || u32le(d, 8) == 0 {
        return Err("this is not a rekordbox export (export.pdb)".into());
    }
    let (artists, albums) = (names(d, 2), names(d, 3));
    let (genres, keys) = (id_names(d, 1, 4), id_names(d, 5, 8));
    let mut m = Mixxx { label: "rekordbox USB".into(), ..Default::default() };
    let mut by_id: HashMap<usize, usize> = HashMap::new();
    for r in table_rows(d, 0) {
        let s = |i: usize| dstring(d, r + u16le(d, r + 94 + 2 * i));
        let id = u32le(d, r + 72);
        let file = s(20);
        let mut rec = ImportRecord { title: s(17), artist: artists.get(&u32le(d, r + 68)).cloned().unwrap_or_default(), album: albums.get(&u32le(d, r + 64)).cloned().unwrap_or_default(), genre: genres.get(&u32le(d, r + 60)).cloned().unwrap_or_default(), key: keys.get(&u32le(d, r + 32)).cloned().unwrap_or_default(), comment: s(16), ..Default::default() };
        rec.bpm = Some(u32le(d, r + 56) as f64 / 100.0).filter(|b| *b > 0.0);
        rec.length_s = Some(u16le(d, r + 84) as f64).filter(|s| *s > 0.0);
        rec.year = Some(u16le(d, r + 80) as i64).filter(|y| *y > 1900);
        rec.play_count = u16le(d, r + 78) as i64;
        rec.bitrate_kbps = Some(u32le(d, r + 48) as i64).filter(|b| *b > 0);
        rec.track_no = Some(u32le(d, r + 52) as i64).filter(|n| *n > 0);
        rec.rating = Some(*d.get(r + 89).unwrap_or(&0) as i64).filter(|x| (1..=5).contains(x));
        let added = s(10);
        rec.first_imported = (added.len() == 10).then(|| crate::mixxx_import::parse_ms(&format!("{added} 00:00:00"))).flatten();
        rec.original_path = file.clone();
        rec.path = root.join(file.trim_start_matches(['/', '\\']).replace('/', "\\")).to_string_lossy().into_owned();
        if rec.title.is_empty() {
            rec.title = Path::new(&rec.path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        rec.facts.push(("analyze_path".into(), s(14)));
        by_id.insert(id, m.tracks.len());
        m.tracks.push(rec);
    }
    // the playlist tree (7): folders are not lists of their own; the entries (8) give each list its songs in order
    let mut entries: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for r in table_rows(d, 8) {
        entries.entry(u32le(d, r + 8)).or_default().push((u32le(d, r), u32le(d, r + 4)));
    }
    let mut lists: Vec<(usize, usize, List)> = Vec::new();
    for r in table_rows(d, 7) {
        if u32le(d, r + 16) != 0 {
            continue;
        }
        let id = u32le(d, r + 12);
        let mut e = entries.remove(&id).unwrap_or_default();
        e.sort();
        let paths = e.iter().filter_map(|(_, t)| by_id.get(t)).map(|i| m.tracks[*i].path.clone()).collect();
        lists.push((u32le(d, r), u32le(d, r + 8), List { name: dstring(d, r + 20), paths }));
    }
    lists.sort_by_key(|(parent, order, _)| (*parent, *order));
    m.playlists = lists.into_iter().map(|(_, _, l)| l).collect();
    Ok(m)
}

/// An analysis file: PQTZ is the beat grid (entries of beat number, tempo x100, time in ms); PCOB holds the cue marks (PCPT entries: hot cue number, type, time, loop end).
pub(crate) fn anlz(d: &[u8], r: &mut ImportRecord) {
    if d.get(0..4) != Some(b"PMAI") {
        return;
    }
    let mut p = u32be(d, 4);
    while p + 12 <= d.len() {
        let (tag, hdr, len) = (&d[p..p + 4], u32be(d, p + 4), u32be(d, p + 8));
        if len < 12 || p + len > d.len() {
            break;
        }
        match tag {
            b"PQTZ" => {
                let n = u32be(d, p + 20);
                let e = |i: usize| (u16be(d, p + 24 + i * 8 + 2) as f64 / 100.0, u32be(d, p + 24 + i * 8 + 4) as f64);
                if n > 0 && p + 24 + n * 8 <= p + len {
                    let (bpm, t0) = e(0);
                    if bpm > 0.0 {
                        r.grid = Some(ImportGrid { kind: "constant".into(), bpm, offset_ms: t0, locked: false, anchors: Vec::new() });
                    }
                }
            }
            b"PCOB" => {
                let count = u16be(d, p + 18);
                let mut q = p + hdr;
                for _ in 0..count {
                    if q + 0x28 > p + len || &d[q..q + 4] != b"PCPT" {
                        break;
                    }
                    let (elen, hot, typ) = (u32be(d, q + 8), u32be(d, q + 12), d[q + 0x1c]);
                    let (time, end) = (u32be(d, q + 0x20) as f64, u32be(d, q + 0x24));
                    let slot = (1..=8).contains(&hot).then(|| hot as i64 - 1);
                    let is_loop = typ == 2 && end != 0xffff_ffff;
                    r.cues.push(ImportCue { kind: if is_loop { "loop" } else { "cue" }.into(), slot, name: String::new(), pos_ms: time, len_ms: is_loop.then(|| (end as f64 - time).max(0.0)) });
                    r.positions_unverified = true;
                    q += elen.max(0x28);
                }
            }
            _ => {}
        }
        p += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(d: &mut [u8], p: usize, v: usize) {
        d[p..p + 2].copy_from_slice(&(v as u16).to_le_bytes());
    }
    fn put32(d: &mut [u8], p: usize, v: usize) {
        d[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes());
    }
    fn short(s: &str) -> Vec<u8> {
        let mut v = vec![((s.len() + 1) << 1 | 1) as u8];
        v.extend(s.bytes());
        v
    }

    /// One data page of table `kind` (page number `n`) holding `rows` (each a byte vector), as a stick's export lays it out.
    fn page(kind: usize, n: usize, rows: &[Vec<u8>]) -> Vec<u8> {
        let mut p = vec![0u8; PAGE];
        put32(&mut p, 4, n);
        put32(&mut p, 8, kind);
        p[0x18] = rows.len() as u8;
        let mut at = 0;
        for (i, r) in rows.iter().enumerate() {
            p[0x28 + at..0x28 + at + r.len()].copy_from_slice(r);
            let gs = PAGE - (i / 16 + 1) * 36;
            put16(&mut p, gs + 2 * (15 - i % 16), at);
            let f = u16le(&p, gs + 32) | 1 << (i % 16);
            put16(&mut p, gs + 32, f);
            at += r.len();
        }
        p
    }

    fn name_row_artist(id: usize, name: &str) -> Vec<u8> {
        let mut r = vec![0u8; 10];
        put16(&mut r, 0, 0x60);
        put32(&mut r, 4, id);
        r[9] = 10;
        r.extend(short(name));
        r
    }

    fn track_row(id: usize, artist: usize, title: &str, file: &str, bpm: usize) -> Vec<u8> {
        let mut r = vec![0u8; 136];
        put16(&mut r, 0, 0x24);
        put32(&mut r, 56, bpm);
        put32(&mut r, 68, artist);
        put32(&mut r, 72, id);
        put16(&mut r, 84, 240);
        r[89] = 4;
        let mut heap = Vec::new();
        let mut set = |i: usize, s: &str, r: &mut Vec<u8>| {
            put16(r, 94 + 2 * i, 136 + heap.len());
            heap.extend(short(s));
        };
        set(17, title, &mut r);
        set(20, file, &mut r);
        r.extend(heap);
        r
    }

    fn playlist_row(parent: usize, id: usize, name: &str) -> Vec<u8> {
        let mut r = vec![0u8; 20];
        put32(&mut r, 0, parent);
        put32(&mut r, 12, id);
        r.extend(short(name));
        r
    }

    fn entry_row(idx: usize, track: usize, list: usize) -> Vec<u8> {
        let mut r = vec![0u8; 12];
        put32(&mut r, 0, idx);
        put32(&mut r, 4, track);
        put32(&mut r, 8, list);
        r
    }

    fn export() -> Vec<u8> {
        let pages = [(2usize, vec![name_row_artist(7, "Ann")]), (0, vec![track_row(1, 7, "Alpha", "/Contents/Ann/alpha.mp3", 12400), track_row(2, 7, "Beta", "/Contents/Ann/beta.mp3", 0)]), (7, vec![playlist_row(0, 5, "Warm-up")]), (8, vec![entry_row(2, 2, 5), entry_row(1, 1, 5)])];
        let mut d = vec![0u8; PAGE * (1 + pages.len())];
        put32(&mut d, 4, PAGE);
        put32(&mut d, 8, pages.len());
        for (i, (kind, rows)) in pages.iter().enumerate() {
            let e = 0x1c + i * 16;
            put32(&mut d, e, *kind);
            put32(&mut d, e + 8, i + 1);
            put32(&mut d, e + 12, i + 1);
            let pg = page(*kind, i + 1, rows);
            d[(i + 1) * PAGE..(i + 2) * PAGE].copy_from_slice(&pg);
        }
        d
    }

    #[test]
    fn tracks_artists_and_playlists_in_order_are_read_from_an_export() {
        let m = parse(&export(), Path::new("E:\\")).unwrap();
        assert_eq!(m.tracks.len(), 2);
        let a = &m.tracks[0];
        assert_eq!((a.title.as_str(), a.artist.as_str(), a.bpm, a.length_s, a.rating), ("Alpha", "Ann", Some(124.0), Some(240.0), Some(4)));
        assert_eq!(a.path, "E:\\Contents\\Ann\\alpha.mp3");
        assert!(m.tracks[1].bpm.is_none());
        assert_eq!(m.playlists.len(), 1);
        assert_eq!(m.playlists[0].name, "Warm-up");
        assert_eq!(m.playlists[0].paths, vec!["E:\\Contents\\Ann\\alpha.mp3".to_string(), "E:\\Contents\\Ann\\beta.mp3".to_string()]);
    }

    #[test]
    fn something_that_is_not_an_export_is_refused() {
        assert!(parse(&[0u8; 100], Path::new("E:\\")).is_err());
    }

    #[test]
    fn an_analysis_file_gives_the_grid_and_the_cues() {
        let be16 = |v: usize| (v as u16).to_be_bytes().to_vec();
        let be32 = |v: usize| (v as u32).to_be_bytes().to_vec();
        let mut f = b"PMAI".to_vec();
        f.extend(be32(28));
        f.extend(be32(0));
        f.extend(vec![0u8; 16]);
        // PQTZ: header 24, one beat (1, 124.00 bpm, 412 ms)
        let mut q = b"PQTZ".to_vec();
        q.extend(be32(24));
        q.extend(be32(24 + 8));
        q.extend(be32(0));
        q.extend(be32(0x80000));
        q.extend(be32(1));
        q.extend(be16(1));
        q.extend(be16(12400));
        q.extend(be32(412));
        f.extend(q);
        // PCOB: header 24, one PCPT (hot cue 1, a cue at 30500 ms)
        let mut c = b"PCPT".to_vec();
        c.extend(be32(0x1c));
        c.extend(be32(0x38));
        c.extend(be32(1));
        c.extend(be32(4));
        c.extend(be32(0x10000));
        c.extend(be16(0));
        c.extend(be16(0));
        c.push(1);
        c.push(0);
        c.extend(be16(1000));
        c.extend(be32(30500));
        c.extend(be32(0xffff_ffff));
        c.extend(vec![0u8; 0x38 - c.len()]);
        let mut o = b"PCOB".to_vec();
        o.extend(be32(24));
        o.extend(be32(24 + c.len()));
        o.extend(be32(1));
        o.extend(be16(0));
        o.extend(be16(1));
        o.extend(be32(0));
        o.extend(c);
        f.extend(o);
        let mut r = ImportRecord::default();
        anlz(&f, &mut r);
        let g = r.grid.unwrap();
        assert_eq!((g.bpm, g.offset_ms), (124.0, 412.0));
        assert_eq!(r.cues.len(), 1);
        assert_eq!((r.cues[0].kind.as_str(), r.cues[0].slot, r.cues[0].pos_ms), ("cue", Some(0), 30500.0));
    }
}
