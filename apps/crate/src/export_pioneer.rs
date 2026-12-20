//! Pioneer / CDJ USB pack writer (`PIONEER/rekordbox/export.pdb`, `PIONEER/USBANLZ/`, `Contents/` audio copies, and companion `rekordbox.xml`).
//! Every file is created strictly inside the new export folder with `create_new(true)`. Original music files and live `PIONEER` sticks are never touched.
use crate::export_write::{new_file, safe, Plan, Track};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

const PAGE: usize = 4096;
const PAGE_HEADER: usize = 0x28;
const GROUP_FOOTER: usize = 36;
const MAX_ROW_BYTES: usize = PAGE - PAGE_HEADER - GROUP_FOOTER;

fn put16le(d: &mut [u8], p: usize, v: usize) {
    d[p..p + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn put32le(d: &mut [u8], p: usize, v: usize) {
    d[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

fn be16(v: usize) -> [u8; 2] {
    (v as u16).to_be_bytes()
}

fn be32(v: usize) -> [u8; 4] {
    (v as u32).to_be_bytes()
}

/// DeviceSQL string: short ASCII (`(len+1)<<1 | 1`) or UTF-16LE (`0x90`), bounded cleanly to `max_bytes`.
fn dstring_capped(s: &str, max_bytes: usize) -> Vec<u8> {
    if max_bytes == 0 {
        return vec![3];
    }
    if s.is_ascii() && s.len() <= 125 && 1 + s.len() <= max_bytes {
        let mut v = vec![(((s.len() + 1) << 1) | 1) as u8];
        v.extend_from_slice(s.as_bytes());
        return v;
    }
    let cap_units = max_bytes.min(0xFFFF).saturating_sub(4) / 2;
    let utf16: Vec<u8> = s.encode_utf16().take(cap_units).flat_map(|u| u.to_le_bytes()).collect();
    let total = 4 + utf16.len();
    let mut v = vec![0x90, (total & 0xFF) as u8, ((total >> 8) & 0xFF) as u8, 0];
    v.extend_from_slice(&utf16);
    v
}

fn dstring(s: &str) -> Vec<u8> {
    dstring_capped(s, MAX_ROW_BYTES)
}

/// Pack `rows` into one or more 4096-byte DeviceSQL data pages for table `kind`, starting at page index `start_page`.
fn build_table_pages(kind: usize, rows: &[Vec<u8>], start_page: usize) -> Vec<Vec<u8>> {
    if rows.is_empty() {
        let mut p = vec![0u8; PAGE];
        put32le(&mut p, 4, start_page);
        put32le(&mut p, 8, kind);
        put32le(&mut p, 12, start_page);
        return vec![p];
    }
    let mut pages: Vec<Vec<u8>> = Vec::new();
    let mut cur_rows: Vec<&[u8]> = Vec::new();
    let mut cur_heap = 0usize;

    let flush = |page_no: usize, next_no: usize, slice: &[&[u8]]| -> Vec<u8> {
        let mut p = vec![0u8; PAGE];
        put32le(&mut p, 4, page_no);
        put32le(&mut p, 8, kind);
        put32le(&mut p, 12, next_no);
        p[0x18] = slice.len().min(255) as u8;
        put16le(&mut p, 0x22, slice.len());
        let data_limit = PAGE.saturating_sub(((slice.len() + 15) / 16) * GROUP_FOOTER);
        let mut at = 0usize;
        for (i, r) in slice.iter().enumerate() {
            let copy_len = r.len().min(data_limit.saturating_sub(PAGE_HEADER + at));
            if copy_len > 0 {
                p[PAGE_HEADER + at..PAGE_HEADER + at + copy_len].copy_from_slice(&r[..copy_len]);
            }
            let gs = PAGE - (i / 16 + 1) * GROUP_FOOTER;
            put16le(&mut p, gs + 2 * (15 - i % 16), at);
            let flags = u16::from_le_bytes([p[gs + 32], p[gs + 33]]) | (1u16 << (i % 16));
            put16le(&mut p, gs + 32, flags as usize);
            at += copy_len;
        }
        p
    };

    for r in rows {
        let row_slice = &r[..r.len().min(MAX_ROW_BYTES)];
        let next_count = cur_rows.len() + 1;
        let groups = (next_count + 15) / 16;
        let need = PAGE_HEADER + cur_heap + row_slice.len() + groups * GROUP_FOOTER;
        if !cur_rows.is_empty() && (need > PAGE || cur_rows.len() >= 255) {
            let pno = start_page + pages.len();
            pages.push(flush(pno, pno + 1, &cur_rows));
            cur_rows.clear();
            cur_heap = 0;
        }
        cur_rows.push(row_slice);
        cur_heap += row_slice.len();
    }
    let pno = start_page + pages.len();
    pages.push(flush(pno, pno, &cur_rows));
    pages
}

fn genre_row(id: usize, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 4];
    put32le(&mut r, 0, id);
    r.extend_from_slice(&dstring_capped(name, MAX_ROW_BYTES - 4));
    r
}

fn artist_row(id: usize, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 10];
    put16le(&mut r, 0, 0x60);
    put32le(&mut r, 4, id);
    r[9] = 10;
    r.extend_from_slice(&dstring_capped(name, MAX_ROW_BYTES - 10));
    r
}

fn album_row(id: usize, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 22];
    put16le(&mut r, 0, 0x80);
    put32le(&mut r, 12, id);
    r[21] = 22;
    r.extend_from_slice(&dstring_capped(name, MAX_ROW_BYTES - 22));
    r
}

fn key_row(id: usize, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 8];
    put32le(&mut r, 0, id);
    r.extend_from_slice(&dstring_capped(name, MAX_ROW_BYTES - 8));
    r
}

#[allow(clippy::too_many_arguments)]
fn track_row(
    id: usize,
    artist_id: usize,
    album_id: usize,
    genre_id: usize,
    key_id: usize,
    t: &Track,
    anlz_path: &str,
    file_path: &str,
) -> Vec<u8> {
    let mut r = vec![0u8; 136];
    put16le(&mut r, 0, 0x24);
    put32le(&mut r, 32, key_id);
    put32le(&mut r, 48, 320);
    put32le(&mut r, 52, id);
    put32le(&mut r, 56, t.bpm.filter(|b| *b > 0.0).map_or(0, |b| (b * 100.0).round() as usize));
    put32le(&mut r, 60, genre_id);
    put32le(&mut r, 64, album_id);
    put32le(&mut r, 68, artist_id);
    put32le(&mut r, 72, id);
    put16le(&mut r, 84, t.secs.filter(|s| *s > 0.0).map_or(0, |s| s.round() as usize));
    r[89] = t.rating.filter(|x| (1..=5).contains(x)).unwrap_or(0) as u8;

    let mut heap = Vec::new();
    let empty = dstring("");
    let max_heap = MAX_ROW_BYTES.saturating_sub(136);
    let mut vals: [Option<&str>; 21] = [None; 21];
    vals[10] = Some("2026-12-04");
    vals[14] = Some(anlz_path);
    vals[16] = Some(t.comment.as_str());
    vals[17] = Some(t.title.as_str());
    vals[20] = Some(file_path);

    for (i, val) in vals.iter().enumerate() {
        put16le(&mut r, 94 + 2 * i, 136 + heap.len());
        let rem_empty = (vals.len() - i - 1) * empty.len();
        let avail = max_heap.saturating_sub(heap.len() + rem_empty);
        match val {
            Some(s) if !s.is_empty() && avail >= 4 => {
                // Keep room for later populated strings (title, file_path) so earlier long fields like comment never starve them.
                let later_populated = vals[i + 1..].iter().filter(|v| v.is_some_and(|x| !x.is_empty())).count();
                let reserve = later_populated * 512;
                let cap = avail.saturating_sub(reserve).max(avail.min(128));
                heap.extend_from_slice(&dstring_capped(s, cap.min(avail)));
            }
            _ => heap.extend_from_slice(&empty[..empty.len().min(max_heap.saturating_sub(heap.len()))]),
        }
    }
    r.extend_from_slice(&heap);
    r
}

fn playlist_row(parent: usize, order: usize, id: usize, is_folder: bool, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 20];
    put32le(&mut r, 0, parent);
    put32le(&mut r, 8, order);
    put32le(&mut r, 12, id);
    put32le(&mut r, 16, usize::from(is_folder));
    r.extend_from_slice(&dstring_capped(name, MAX_ROW_BYTES - 20));
    r
}

fn entry_row(idx: usize, track_id: usize, list_id: usize) -> Vec<u8> {
    let mut r = vec![0u8; 12];
    put32le(&mut r, 0, idx);
    put32le(&mut r, 4, track_id);
    put32le(&mut r, 8, list_id);
    r
}

/// Builds a `PMAI` analysis file (`ANLZxxxx.DAT`) with `PQTZ` beat grid and `PCOB` cue/loop entries matching `crate::rb_usb::anlz`.
pub fn build_anlz(t: &Track, include_cues: bool) -> Vec<u8> {
    let mut sections = Vec::new();
    let bpm = t.bpm.filter(|b| *b > 0.0).unwrap_or(0.0);
    let grid_ms = t
        .cues
        .iter()
        .find(|c| c.kind == 4)
        .map(|c| c.start_ms.max(0.0).round() as usize)
        .unwrap_or(0);
    if include_cues && bpm > 0.0 {
        let mut q = b"PQTZ".to_vec();
        q.extend_from_slice(&be32(24));
        q.extend_from_slice(&be32(24 + 8));
        q.extend_from_slice(&be32(0));
        q.extend_from_slice(&be32(0x80000));
        q.extend_from_slice(&be32(1));
        q.extend_from_slice(&be16(1));
        q.extend_from_slice(&be16((bpm * 100.0).round() as usize));
        q.extend_from_slice(&be32(grid_ms));
        sections.extend_from_slice(&q);
    }
    if include_cues {
        let mut pcpts = Vec::new();
        let mut count = 0usize;
        for c in &t.cues {
            if c.kind == 4 {
                continue;
            }
            let hot = if (0..=7).contains(&c.hotcue) { c.hotcue as usize + 1 } else { 0 };
            let is_loop = c.kind == 5;
            let typ = if is_loop { 2u8 } else { 1u8 };
            let start_ms = c.start_ms.max(0.0).round() as usize;
            let end_ms = if is_loop {
                (c.start_ms + c.len_ms).max(c.start_ms).round() as usize
            } else {
                0xffff_ffff
            };
            let mut p = b"PCPT".to_vec();
            p.extend_from_slice(&be32(0x1c));
            p.extend_from_slice(&be32(0x38));
            p.extend_from_slice(&be32(hot));
            p.extend_from_slice(&be32(4));
            p.extend_from_slice(&be32(0x10000));
            p.extend_from_slice(&be16(0));
            p.extend_from_slice(&be16(0));
            p.push(typ);
            p.push(0);
            p.extend_from_slice(&be16(1000));
            p.extend_from_slice(&be32(start_ms));
            p.extend_from_slice(&be32(end_ms));
            p.resize(0x38, 0);
            pcpts.extend_from_slice(&p);
            count += 1;
        }
        if count > 0 {
            let mut o = b"PCOB".to_vec();
            o.extend_from_slice(&be32(24));
            o.extend_from_slice(&be32(24 + pcpts.len()));
            o.extend_from_slice(&be32(1));
            o.extend_from_slice(&be16(0));
            o.extend_from_slice(&be16(count));
            o.extend_from_slice(&be32(0));
            o.extend_from_slice(&pcpts);
            sections.extend_from_slice(&o);
        }
    }
    let total = 28 + sections.len();
    let mut out = b"PMAI".to_vec();
    out.extend_from_slice(&be32(28));
    out.extend_from_slice(&be32(total));
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&sections);
    out
}

/// Writes a complete Pioneer/CDJ USB pack inside `root`:
/// - `PIONEER/rekordbox/export.pdb` (DeviceSQL binary database)
/// - `PIONEER/USBANLZ/P000/ANLZxxxx.DAT`
/// - `Contents/...` audio copies (when `plan.copy` is true)
/// - companion `rekordbox.xml` (when `!plan.rekordbox`)
pub fn write(plan: &Plan, root: &Path, rel: &HashMap<String, String>) -> Result<usize, String> {
    let mut files_written = 0usize;
    let pioneer_rb = root.join("PIONEER").join("rekordbox");
    let anlz_dir = root.join("PIONEER").join("USBANLZ").join("P000");
    std::fs::create_dir_all(&pioneer_rb).map_err(|e| format!("{} could not be made: {e}", pioneer_rb.display()))?;
    std::fs::create_dir_all(&anlz_dir).map_err(|e| format!("{} could not be made: {e}", anlz_dir.display()))?;

    let lists_iter = || plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter());
    let mut track_ids: HashMap<String, usize> = HashMap::new();
    let mut artist_ids: HashMap<String, usize> = HashMap::new();
    let mut album_ids: HashMap<String, usize> = HashMap::new();
    let mut genre_ids: HashMap<String, usize> = HashMap::new();
    let mut key_ids: HashMap<String, usize> = HashMap::new();

    let mut artist_rows = Vec::new();
    let mut album_rows = Vec::new();
    let mut genre_rows = Vec::new();
    let mut key_rows = Vec::new();
    let mut track_rows = Vec::new();
    let mut xml_file_of: HashMap<String, String> = HashMap::new();

    let intern = |map: &mut HashMap<String, usize>, rows: &mut Vec<Vec<u8>>, name: &str, mk: &dyn Fn(usize, &str) -> Vec<u8>| -> usize {
        if name.trim().is_empty() {
            return 0;
        }
        if let Some(&id) = map.get(name) {
            return id;
        }
        let id = map.len() + 1;
        map.insert(name.to_string(), id);
        rows.push(mk(id, name));
        id
    };

    let contents_dir = root.join("Contents");
    if plan.copy {
        std::fs::create_dir_all(&contents_dir).map_err(|e| format!("{} could not be made: {e}", contents_dir.display()))?;
    }

    for t in lists_iter().flat_map(|l| l.tracks.iter()) {
        if t.path.is_empty() || track_ids.contains_key(&t.path) {
            continue;
        }
        let tid = track_ids.len() + 1;
        track_ids.insert(t.path.clone(), tid);

        let aid = intern(&mut artist_ids, &mut artist_rows, &t.artist, &artist_row);
        let albid = intern(&mut album_ids, &mut album_rows, &t.album, &album_row);
        let gid = intern(&mut genre_ids, &mut genre_rows, &t.genre, &genre_row);
        let kid = intern(&mut key_ids, &mut key_rows, &t.key, &key_row);

        let anlz_name = format!("ANLZ{:04X}.DAT", tid);
        let anlz_rel = format!("/PIONEER/USBANLZ/P000/{anlz_name}");
        let anlz_bytes = build_anlz(t, plan.cues);
        let (mut af, _) = new_file(&anlz_dir, &format!("ANLZ{:04X}", tid), ".DAT")?;
        af.write_all(&anlz_bytes).map_err(|e| e.to_string())?;
        files_written += 1;

        let file_rel = if plan.copy {
            let src_copy = rel.get(&t.path).map(|r| root.join(r)).unwrap_or_else(|| Path::new(&t.path).to_path_buf());
            if src_copy.is_file() {
                let artist_dir_name = if t.artist.trim().is_empty() { "Unknown Artist".to_string() } else { safe(&t.artist) };
                let artist_dir = contents_dir.join(&artist_dir_name);
                std::fs::create_dir_all(&artist_dir).map_err(|e| e.to_string())?;
                let file_name = src_copy
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(safe)
                    .unwrap_or_else(|| format!("{tid:04}.wav"));
                let stem = Path::new(&file_name).file_stem().and_then(|s| s.to_str()).unwrap_or("track");
                let ext = Path::new(&file_name).extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
                let (mut cf, cp) = new_file(&artist_dir, stem, &ext)?;
                let mut reader = std::fs::File::open(&src_copy).map_err(|e| format!("{}: {e}", src_copy.display()))?;
                std::io::copy(&mut reader, &mut cf).map_err(|e| e.to_string())?;
                files_written += 1;
                let final_name = cp.file_name().and_then(|n| n.to_str()).unwrap_or(&file_name);
                xml_file_of.insert(t.path.clone(), cp.display().to_string());
                format!("/Contents/{artist_dir_name}/{final_name}")
            } else {
                t.path.replace('\\', "/")
            }
        } else {
            t.path.replace('\\', "/")
        };

        track_rows.push(track_row(tid, aid, albid, gid, kid, t, &anlz_rel, &file_rel));
    }

    let mut playlist_rows = Vec::new();
    let mut entry_rows = Vec::new();
    let mut next_pid = 1usize;
    let mut order_top = 1usize;

    for g in &plan.gigs {
        let folder_id = next_pid;
        next_pid += 1;
        playlist_rows.push(playlist_row(0, order_top, folder_id, true, &g.root));
        order_top += 1;
        for (idx, (num, l)) in g.lists.iter().enumerate() {
            let pid = next_pid;
            next_pid += 1;
            playlist_rows.push(playlist_row(folder_id, idx + 1, pid, false, &format!("{num:02} {}", l.name)));
            for (ti, t) in l.tracks.iter().enumerate() {
                if let Some(&tid) = track_ids.get(&t.path) {
                    entry_rows.push(entry_row(ti + 1, tid, pid));
                }
            }
        }
    }
    for l in &plan.playlists {
        let pid = next_pid;
        next_pid += 1;
        playlist_rows.push(playlist_row(0, order_top, pid, false, &l.name));
        order_top += 1;
        for (ti, t) in l.tracks.iter().enumerate() {
            if let Some(&tid) = track_ids.get(&t.path) {
                entry_rows.push(entry_row(ti + 1, tid, pid));
            }
        }
    }

    let tables_spec: [(usize, &[Vec<u8>]); 7] = [
        (0, &track_rows),
        (1, &genre_rows),
        (2, &artist_rows),
        (3, &album_rows),
        (5, &key_rows),
        (7, &playlist_rows),
        (8, &entry_rows),
    ];
    let mut next_page = 1usize;
    let mut dir_entries = Vec::new();
    let mut all_pages = Vec::new();
    for (kind, rows) in tables_spec {
        let first = next_page;
        let built = build_table_pages(kind, rows, first);
        let last = first + built.len() - 1;
        next_page = last + 1;
        dir_entries.push((kind, first, last));
        all_pages.extend(built);
    }

    let mut pdb = vec![0u8; PAGE * (1 + all_pages.len())];
    put32le(&mut pdb, 4, PAGE);
    put32le(&mut pdb, 8, dir_entries.len());
    for (i, (kind, first, last)) in dir_entries.iter().enumerate() {
        let e = 0x1c + i * 16;
        put32le(&mut pdb, e, *kind);
        put32le(&mut pdb, e + 8, *first);
        put32le(&mut pdb, e + 12, *last);
    }
    for (i, pg) in all_pages.iter().enumerate() {
        pdb[(i + 1) * PAGE..(i + 2) * PAGE].copy_from_slice(pg);
    }

    let (mut pf, _) = new_file(&pioneer_rb, "export", ".pdb")?;
    pf.write_all(&pdb).map_err(|e| format!("export.pdb could not be written: {e}"))?;
    files_written += 1;

    if !plan.rekordbox {
        let xml_text = crate::export_rekordbox::build(plan, &xml_file_of);
        let (mut xf, _) = new_file(root, "rekordbox", ".xml")?;
        xf.write_all(xml_text.as_bytes()).map_err(|e| format!("rekordbox.xml could not be written: {e}"))?;
        files_written += 1;
    }

    let _ = HashSet::<usize>::new();
    Ok(files_written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_nml::Cue;
    use crate::export_write::{GigOut, Plist};

    #[test]
    fn pioneer_pack_writes_valid_pdb_anlz_contents_and_reads_back_with_rb_usb() {
        let d = std::env::temp_dir().join(format!("crate-pioneer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (music, pack) = (d.join("music"), d.join("pack"));
        std::fs::create_dir_all(&music).unwrap();
        std::fs::create_dir_all(&pack).unwrap();
        let src_wav = music.join("a.wav");
        std::fs::write(&src_wav, b"RIFFdemo").unwrap();
        let copy_rel = "Music/0001 a.wav".to_string();
        std::fs::create_dir_all(pack.join("Music")).unwrap();
        std::fs::write(pack.join(&copy_rel), b"RIFFdemo").unwrap();

        let t = Track {
            title: "Night Runner".into(),
            artist: "DJ Alpha".into(),
            album: "Club EP".into(),
            genre: "House".into(),
            key: "8A".into(),
            bpm: Some(124.0),
            secs: Some(240.0),
            rating: Some(4),
            path: src_wav.display().to_string(),
            cues: vec![
                Cue { name: "AutoGrid".into(), kind: 4, start_ms: 400.0, len_ms: 0.0, hotcue: -1 },
                Cue { name: "Drop".into(), kind: 0, start_ms: 12000.0, len_ms: 0.0, hotcue: 0 },
                Cue { name: "Loop".into(), kind: 5, start_ms: 24000.0, len_ms: 4000.0, hotcue: 1 },
            ],
            ..Default::default()
        };
        let plan = Plan {
            gigs: vec![GigOut { root: "Club Night".into(), lists: vec![(1, Plist { name: "Peak".into(), times: String::new(), tracks: vec![t.clone()] })] }],
            playlists: vec![Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![t] }],
            copy: true,
            cues: true,
            pioneer: true,
            ..Default::default()
        };
        let mut rel = HashMap::new();
        rel.insert(src_wav.display().to_string(), copy_rel);

        let files = write(&plan, &pack, &rel).unwrap();
        assert!(files >= 4);
        assert!(pack.join("PIONEER").join("rekordbox").join("export.pdb").is_file());
        assert!(pack.join("PIONEER").join("USBANLZ").join("P000").join("ANLZ0001.DAT").is_file());
        assert!(pack.join("rekordbox.xml").is_file());
        assert!(pack.join("Contents").join("DJ Alpha").join("0001 a.wav").is_file());

        // Read back with Combine Crate's own Pioneer USB parser!
        let parsed = crate::rb_usb::read(&pack).unwrap();
        assert_eq!(parsed.tracks.len(), 1);
        let tr = &parsed.tracks[0];
        assert_eq!((tr.title.as_str(), tr.artist.as_str(), tr.bpm, tr.key.as_str()), ("Night Runner", "DJ Alpha", Some(124.0), "8A"));
        assert_eq!(tr.cues.len(), 2);
        assert_eq!(tr.grid.as_ref().map(|g| (g.bpm, g.offset_ms)), Some((124.0, 400.0)));
        assert_eq!(parsed.playlists.len(), 2);
        let pnames: Vec<&str> = parsed.playlists.iter().map(|p| p.name.as_str()).collect();
        assert!(pnames.contains(&"01 Peak"), "got playlists: {pnames:?}");
        assert!(pnames.contains(&"Warm-up"), "got playlists: {pnames:?}");

        // Never modifies source audio
        assert_eq!(std::fs::read(&src_wav).unwrap(), b"RIFFdemo");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn oversize_track_and_artist_fields_never_overflow_devicesql_page() {
        let huge = "X".repeat(6000);
        let t = Track {
            title: huge.clone(),
            artist: huge.clone(),
            album: huge.clone(),
            genre: huge.clone(),
            comment: huge.clone(),
            path: format!("C:/music/{huge}.wav"),
            ..Default::default()
        };
        let tr = track_row(1, 1, 1, 1, 1, &t, "/PIONEER/USBANLZ/P000/ANLZ0001.DAT", "/Contents/X/a.wav");
        assert!(tr.len() <= MAX_ROW_BYTES, "track row {} > {}", tr.len(), MAX_ROW_BYTES);
        let ar = artist_row(1, &huge);
        assert!(ar.len() <= MAX_ROW_BYTES);
        let pl = playlist_row(0, 1, 1, false, &huge);
        assert!(pl.len() <= MAX_ROW_BYTES);
        let pages = build_table_pages(0, &[tr], 1);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].len(), PAGE);
    }
}
