//! Clean-room reader for Serato's "Serato Markers2", "Serato Markers_" and "Serato BeatGrid" tags.
//!
//! SOURCES USED (and nothing else):
//!  1. The format facts in the task brief (GEOB descriptions, MP4 free-form atom names, base64 variants in
//!     Xiph comments, typed Markers2 entries, five-slot Markers_, BeatGrid = version, non-terminal markers,
//!     one terminal marker, footer byte).
//!  2. The fixture byte files under vendor-src/mixxx/src/test/serato/data/*/{beatgrid,markers2,markers_}/
//!     (data files only), inspected with xxd and a throw-away base64 dump script. No source code, tests or
//!     other files from vendor-src, and nothing from the Harvesta tree, were read.
//!  3. My own recollection of the publicly documented "serato-tags" notes (Holthuis): entry framing
//!     (name NUL, u32 big-endian length, payload), the 7-bit-packed 4-byte numbers of Markers_.
//!
//! What was SEEN in fixtures (layout checked byte by byte): the outer wrapping per container; Markers2 entry
//! framing, COLOR / BPMLOCK / CUE / LOOP payload layouts; Markers_ header (02 05, u32 count), 22-byte entries
//! (flag, 4 packed bytes, flag, 4 packed bytes, 6 unknown bytes, 4 packed colour bytes, type, locked) and the
//! 4 packed track-colour bytes after the entries; the Mp4 variant (19-byte entries, plain big-endian numbers,
//! 0xffffffff = unset, colour as plain RGB, track colour = 00 R G B); BeatGrid (01 00, u32 count, big-endian floats, footer).
//! INFERRED (not distinguishable from fixtures): meaning of the 4 `ff` bytes and the NUL bytes inside LOOP and
//! CUE payloads (ignored); the flag byte value 0x00 = "position set", 0x7f = "unset" in Markers_ (only those
//! two values occur); that the single dangling base64 character at the end of Serato's text is junk (it cannot
//! carry a whole byte, so it is dropped); that the BeatGrid count includes the terminal marker (it does in all
//! fixtures: count 1 = terminal only, count 8 = 7 + terminal); that the footer is one byte.
//!
//! Outer layouts (as seen):
//!  - Mp3: GEOB data. Markers2: `01 01` + base64 text (LF-wrapped, then NUL padding); Markers_/BeatGrid: raw.
//!  - Flac/Mp4: base64 text of `"application/octet-stream" NUL NUL "<Serato name>" NUL` + the GEOB-style data.
//!  - Ogg: Markers2 is the inner base64 text directly (no header, no `01 01`); a header form is also accepted.

use crate::types::*;

// ---------------------------------------------------------------- base64

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// Decode base64 text: whitespace ignored, decoding stops at `=` or NUL, padding optional, a single
/// dangling character (6 bits, no whole byte) is dropped. Any other byte is an error.
fn b64_decode(text: &[u8]) -> Res<Vec<u8>> {
    let mut vals = Vec::with_capacity(text.len());
    for &b in text {
        if b == b'=' || b == 0 {
            break;
        }
        if matches!(b, b'\n' | b'\r' | b' ' | b'\t') {
            continue;
        }
        match b64_val(b) {
            Some(v) => vals.push(v),
            None => return Err(format!("invalid base64 byte 0x{:02x}", b)),
        }
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for ch in vals.chunks(4) {
        match ch.len() {
            4 => {
                out.push(ch[0] << 2 | ch[1] >> 4);
                out.push(ch[1] << 4 | ch[2] >> 2);
                out.push(ch[2] << 6 | ch[3]);
            }
            3 => {
                out.push(ch[0] << 2 | ch[1] >> 4);
                out.push(ch[1] << 4 | ch[2] >> 2);
            }
            2 => out.push(ch[0] << 2 | ch[1] >> 4),
            _ => {} // dangling single character
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- outer layers

const MIME: &[u8] = b"application/";

/// If `d` starts with a MIME / filename / description header (three NUL-terminated strings), return the rest.
fn strip_header(d: &[u8]) -> Res<Option<&[u8]>> {
    if !d.starts_with(MIME) {
        return Ok(None);
    }
    let mut i = 0;
    for _ in 0..3 {
        match d[i..].iter().position(|&b| b == 0) {
            Some(p) => i += p + 1,
            None => return Err("truncated tag header".into()),
        }
    }
    Ok(Some(&d[i..]))
}

/// The tag bytes for Markers_ / BeatGrid, as a GEOB would hold them.
fn plain_payload(c: Container, data: &[u8]) -> Res<Vec<u8>> {
    if c == Container::Mp3 {
        return Ok(data.to_vec());
    }
    let dec = b64_decode(data)?;
    Ok(match strip_header(&dec)? {
        Some(rest) => rest.to_vec(),
        None => dec,
    })
}

/// Markers2: the decoded inner bytes, starting with the `01 01` version.
fn markers2_inner(c: Container, data: &[u8]) -> Res<Vec<u8>> {
    let geob: Vec<u8> = match c {
        Container::Mp3 => data.to_vec(),
        _ => {
            let dec = b64_decode(data)?;
            match strip_header(&dec)? {
                Some(rest) => rest.to_vec(),
                None if c == Container::Ogg => return check_inner(dec),
                None => dec,
            }
        }
    };
    if geob.len() < 2 || geob[0] != 1 || geob[1] != 1 {
        return Err("Markers2: missing 01 01 prefix".into());
    }
    check_inner(b64_decode(&geob[2..])?)
}

fn check_inner(inner: Vec<u8>) -> Res<Vec<u8>> {
    if inner.len() < 2 || inner[0] != 1 || inner[1] != 1 {
        return Err("Markers2: inner data lacks version 01 01".into());
    }
    Ok(inner)
}

// ---------------------------------------------------------------- Markers2

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn label_of(b: &[u8]) -> String {
    let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

pub fn parse_markers2(c: Container, data: &[u8]) -> Res<Markers2> {
    let inner = markers2_inner(c, data)?;
    let mut out = Markers2::default();
    let mut pos = 2;
    while pos < inner.len() {
        if inner[pos] == 0 {
            break; // terminator / padding
        }
        let nlen = inner[pos..]
            .iter()
            .position(|&b| b == 0)
            .ok_or("Markers2: unterminated entry name")?;
        let name = String::from_utf8_lossy(&inner[pos..pos + nlen]).into_owned();
        pos += nlen + 1;
        if pos + 4 > inner.len() {
            return Err(format!("Markers2: truncated length of {}", name));
        }
        let len = be32(&inner[pos..]) as usize;
        pos += 4;
        if len > inner.len() - pos {
            return Err(format!("Markers2: truncated payload of {}", name));
        }
        let p = &inner[pos..pos + len];
        pos += len;
        let short = || format!("Markers2: {} payload too short", name);
        match name.as_str() {
            "COLOR" => {
                if p.len() < 4 {
                    return Err(short());
                }
                if out.track_color.is_none() {
                    out.track_color = Some([p[1], p[2], p[3]]);
                }
            }
            "BPMLOCK" => {
                if p.is_empty() {
                    return Err(short());
                }
                out.bpm_lock = Some(p[0] != 0);
            }
            "CUE" => {
                if p.len() < 12 {
                    return Err(short());
                }
                out.cues.push(Cue {
                    index: p[1],
                    position_ms: be32(&p[2..]),
                    color: [p[7], p[8], p[9]],
                    label: label_of(&p[12..]),
                });
            }
            "LOOP" => {
                if p.len() < 20 {
                    return Err(short());
                }
                out.loops.push(Loop {
                    index: p[1],
                    start_ms: be32(&p[2..]),
                    end_ms: be32(&p[6..]),
                    color: [p[15], p[16], p[17]],
                    locked: p[19] != 0,
                    label: label_of(&p[20..]),
                });
            }
            _ => out.other.push(RawEntry { name, data: p.to_vec() }),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- Markers_

/// Four 7-bit groups (big end first) -> a 28-bit value.
fn unpack7(b: &[u8]) -> u32 {
    (b[0] as u32) << 21 | (b[1] as u32) << 14 | (b[2] as u32) << 7 | b[3] as u32
}

fn color_of(b: &[u8]) -> [u8; 3] {
    let v = unpack7(b);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

pub fn parse_markers(c: Container, data: &[u8]) -> Res<MarkersV1> {
    let d = plain_payload(c, data)?;
    if d.len() < 6 {
        return Err("Markers_: too short".into());
    }
    if d[0] != 2 || d[1] != 5 {
        return Err(format!("Markers_: unexpected version {:02x} {:02x}", d[0], d[1]));
    }
    let count = be32(&d[2..]) as usize;
    let need = |sz: usize| count.checked_mul(sz).and_then(|n| n.checked_add(6 + 4));
    let (packed, unpacked) = (need(22).ok_or("Markers_: absurd count")?, need(19).ok_or("Markers_: absurd count")?);
    // Two entry layouts were seen: 22-byte entries with 7-bit-packed numbers (Mp3) and 19-byte entries with
    // plain big-endian numbers (Mp4). Pick by exact size; otherwise by container.
    let is_packed = if d.len() == packed {
        true
    } else if d.len() == unpacked {
        false
    } else if c == Container::Mp4 {
        if d.len() >= unpacked { false } else if d.len() >= packed { true } else { return Err("Markers_: truncated".into()) }
    } else if d.len() >= packed {
        true
    } else if d.len() >= unpacked {
        false
    } else {
        return Err("Markers_: truncated".into());
    };
    let mut out = MarkersV1::default();
    if is_packed {
        for i in 0..count {
            let e = &d[6 + i * 22..6 + (i + 1) * 22];
            out.entries.push(MarkerV1 {
                kind: e[20],
                start_ms: if e[0] == 0 { Some(unpack7(&e[1..5])) } else { None },
                end_ms: if e[5] == 0 { Some(unpack7(&e[6..10])) } else { None },
                color: color_of(&e[16..20]),
                locked: e[21] != 0,
            });
        }
        out.track_color = Some(color_of(&d[6 + count * 22..]));
    } else {
        let opt = |b: &[u8]| if be32(b) == u32::MAX { None } else { Some(be32(b)) };
        for i in 0..count {
            let e = &d[6 + i * 19..6 + (i + 1) * 19];
            out.entries.push(MarkerV1 {
                kind: e[17],
                start_ms: opt(&e[0..4]),
                end_ms: opt(&e[4..8]),
                color: [e[14], e[15], e[16]],
                locked: e[18] != 0,
            });
        }
        let t = &d[6 + count * 19..];
        out.track_color = Some([t[1], t[2], t[3]]);
    }
    Ok(out)
}

// ---------------------------------------------------------------- BeatGrid

fn bef32(b: &[u8]) -> f32 {
    f32::from_bits(be32(b))
}

pub fn parse_beatgrid(c: Container, data: &[u8]) -> Res<BeatGrid> {
    let d = plain_payload(c, data)?;
    if d.len() < 6 {
        return Err("BeatGrid: too short".into());
    }
    if d[0] != 1 {
        return Err(format!("BeatGrid: unexpected version {:02x} {:02x}", d[0], d[1]));
    }
    let count = be32(&d[2..]) as usize;
    let mut pos = 6;
    let mut markers = Vec::new();
    if count > 0 {
        let need = (count - 1)
            .checked_mul(8)
            .and_then(|n| n.checked_add(6 + 8 + 1))
            .ok_or("BeatGrid: absurd count")?;
        if d.len() < need {
            return Err("BeatGrid: truncated".into());
        }
        for _ in 0..count - 1 {
            markers.push(GridMarker { position: bef32(&d[pos..]), beats_to_next: be32(&d[pos + 4..]), bpm: None });
            pos += 8;
        }
        markers.push(GridMarker { position: bef32(&d[pos..]), beats_to_next: 0, bpm: Some(bef32(&d[pos + 4..])) });
        pos += 8;
    } else if d.len() < 7 {
        return Err("BeatGrid: missing footer".into());
    }
    Ok(BeatGrid { markers, footer: d[pos] })
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ROOT: &str = "C:/Claude/ArtCraft/vendor-src/mixxx/src/test/serato/data";

    fn cont(n: &str) -> Container {
        match n {
            "mp3" => Container::Mp3,
            "flac" => Container::Flac,
            "mp4" => Container::Mp4,
            _ => Container::Ogg,
        }
    }

    fn each(tag: &str, mut f: impl FnMut(&str, Container, Vec<u8>)) -> usize {
        let mut n = 0;
        for cn in ["mp3", "flac", "mp4", "ogg"] {
            let dir = format!("{}/{}/{}", ROOT, cn, tag);
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let bytes = fs::read(e.path()).unwrap();
                f(&format!("{}/{}", dir, e.file_name().to_string_lossy()), cont(cn), bytes);
                n += 1;
            }
        }
        n
    }

    #[test]
    fn all_markers2() {
        let n = each("markers2", |name, c, b| {
            parse_markers2(c, &b).unwrap_or_else(|e| panic!("{}: {}", name, e));
        });
        assert!(n >= 20);
    }

    #[test]
    fn all_markers_v1() {
        let n = each("markers_", |name, c, b| {
            let m = parse_markers(c, &b).unwrap_or_else(|e| panic!("{}: {}", name, e));
            assert!(m.entries.len() >= 5, "{}", name);
        });
        assert!(n >= 10);
    }

    #[test]
    fn all_beatgrid() {
        let n = each("beatgrid", |name, c, b| {
            let g = parse_beatgrid(c, &b).unwrap_or_else(|e| panic!("{}: {}", name, e));
            assert!(!g.markers.is_empty(), "{}", name);
            assert!(g.markers.last().unwrap().bpm.is_some());
        });
        assert!(n >= 4);
    }

    #[test]
    fn known_values() {
        let b = fs::read(format!("{}/mp3/markers2/hotcues-with-names.octet-stream", ROOT)).unwrap();
        let m = parse_markers2(Container::Mp3, &b).unwrap();
        assert_eq!(m.cues[0].label, "Hello, World!");
        assert_eq!(m.cues[0].color, [0xcc, 0, 0]);
        assert_eq!(m.cues.len(), 3);
        assert_eq!(m.bpm_lock, Some(false));
        let b = fs::read(format!("{}/mp3/markers_/tracklist-color.octet-stream", ROOT)).unwrap();
        assert_eq!(parse_markers(Container::Mp3, &b).unwrap().track_color, Some([0x99, 0xff, 0x99]));
        let b = fs::read(format!("{}/mp3/beatgrid/analyzed.octet-stream", ROOT)).unwrap();
        let g = parse_beatgrid(Container::Mp3, &b).unwrap();
        assert_eq!(g.markers[0].bpm, Some(115.0));
        let b = fs::read(format!("{}/ogg/markers2/hotcues-and-loops.octet-stream", ROOT)).unwrap();
        let m = parse_markers2(Container::Ogg, &b).unwrap();
        assert_eq!(m.loops.len(), 3);
        assert!(m.loops[2].locked);
        assert_eq!(m.loops[0].start_ms, 0x22b57);
    }

    #[test]
    fn truncation_is_error() {
        let b = fs::read(format!("{}/mp3/beatgrid/manual-beatgrid-changing-tempo.octet-stream", ROOT)).unwrap();
        assert!(parse_beatgrid(Container::Mp3, &b[..b.len() - 3]).is_err());
    }
}
