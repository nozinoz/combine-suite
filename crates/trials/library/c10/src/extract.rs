//! Pull Serato's GEOB payloads out of an MP3's ID3v2 tag, read only (the harness's own, not a candidate).
//! Handles ID3v2.3 and 2.4 frame headers; returns (description, data) for each GEOB frame.

fn syncsafe(b: &[u8]) -> usize {
    ((b[0] as usize & 0x7F) << 21) | ((b[1] as usize & 0x7F) << 14) | ((b[2] as usize & 0x7F) << 7) | (b[3] as usize & 0x7F)
}

/// Undo the unsynchronisation (00 inserted after FF) of a frame or tag body.
fn unsync(b: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        v.push(b[i]);
        if b[i] == 0xFF && i + 1 < b.len() && b[i + 1] == 0 {
            i += 1;
        }
        i += 1;
    }
    v
}

pub fn geobs(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if file.len() < 10 || &file[..3] != b"ID3" {
        return out;
    }
    let (ver, flags) = (file[3], file[5]);
    let size = syncsafe(&file[6..10]);
    let end = (10 + size).min(file.len());
    let mut body = file[10..end].to_vec();
    if flags & 0x80 != 0 {
        body = unsync(&body);
    }
    let mut i = 0;
    if flags & 0x40 != 0 && body.len() >= 4 {
        // an extended header
        let n = if ver == 4 { syncsafe(&body[..4]) } else { u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize + 4 };
        i = n.min(body.len());
    }
    while i + 10 <= body.len() {
        let id = &body[i..i + 4];
        if id[0] == 0 {
            break;
        }
        let fsize = if ver == 4 { syncsafe(&body[i + 4..i + 8]) } else { u32::from_be_bytes([body[i + 4], body[i + 5], body[i + 6], body[i + 7]]) as usize };
        let fflags = u16::from_be_bytes([body[i + 8], body[i + 9]]);
        let (s, e) = (i + 10, (i + 10 + fsize).min(body.len()));
        i = e;
        if id != b"GEOB" || s >= e {
            continue;
        }
        let mut f = body[s..e].to_vec();
        if ver == 4 && fflags & 0x0002 != 0 {
            f = unsync(&f);
        }
        // encoding byte, MIME (latin-1, 00), file name (encoded, terminated), description (encoded, terminated), data
        let enc = f[0];
        let mut p = 1;
        while p < f.len() && f[p] != 0 {
            p += 1;
        }
        p += 1;
        let wide = enc == 1 || enc == 2;
        let term = |f: &[u8], mut p: usize| -> usize {
            if wide {
                while p + 1 < f.len() && !(f[p] == 0 && f[p + 1] == 0) {
                    p += 2;
                }
                p + 2
            } else {
                while p < f.len() && f[p] != 0 {
                    p += 1;
                }
                p + 1
            }
        };
        let _name_end = term(&f, p);
        let desc_start = _name_end;
        let desc_end = term(&f, desc_start);
        if desc_end > f.len() {
            continue;
        }
        let dbytes = &f[desc_start..desc_end.saturating_sub(if wide { 2 } else { 1 })];
        let desc = if wide { String::from_utf16_lossy(&dbytes.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(dbytes).to_string() };
        out.push((desc, f[desc_end..].to_vec()));
    }
    out
}
