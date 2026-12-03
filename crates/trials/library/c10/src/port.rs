//! A Rust port of Mixxx's Serato tag readers (parsing only).
//!
//! Derived from Mixxx (GPL-2.0-or-later, Mixxx contributors), files read:
//!   src/track/serato/markers.cpp / markers.h      (Serato Markers_)
//!   src/track/serato/markers2.cpp / markers2.h    (Serato Markers2)
//!   src/track/serato/beatgrid.cpp / beatgrid.h    (Serato BeatGrid)
//!   src/track/serato/tags.cpp / tags.h            (which entry supplies track colour / BPM lock)
//!   src/track/taglib/trackmetadata_id3v2.cpp, _mp4.cpp, _xiph.cpp (how each container delivers the bytes)
//!   src/test/seratomarkers2test.cpp, seratomarkerstest.cpp, seratobeatgridtest.cpp
//!
//! Mixxx's strictness is kept: where Mixxx's parse returns false this returns Err.
//! Notes on faithfully copied quirks:
//!  * Mixxx compares the Markers_ "unknown" 6 bytes with strncmp, which stops at the first NUL of both
//!    strings, so only byte 0 (== 0x00) is really checked; the same is done here.
//!  * Markers2: the first COLOR / first BPMLOCK entry wins (SeratoMarkers2::getTrackColor / isBpmLocked).
//!  * Unfilled fields: all target fields are filled except `MarkerV1.end_ms` for MP4 non-loop entries and
//!    `start_ms`/`end_ms` for unset ID3 slots (None, as Mixxx's hasStart/EndPosition()).
//!  * Deviation: a Markers2 entry whose 4-byte size field is cut short is an Err here (Mixxx would hand
//!    qFromBigEndian a short buffer: undefined).
//!  * Mixxx parses no Markers_ for FLAC/Ogg and no BeatGrid for Ogg: Err("unsupported").

use crate::types::*;

// ---------------------------------------------------------------- helpers

/// Qt's lenient QByteArray::fromBase64: characters outside the alphabet (newlines, '=') are skipped,
/// a trailing incomplete byte is dropped.
fn from_base64(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &c in text {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// The prefix constants are `sizeof` of a char array: they include the terminating NUL.
fn b64_prefix(name: &str) -> Vec<u8> {
    let mut v = b"application/octet-stream\0\0".to_vec();
    v.extend_from_slice(name.as_bytes());
    v.push(0);
    v
}

fn be16(d: &[u8]) -> u16 {
    u16::from_be_bytes([d[0], d[1]])
}
fn be32(d: &[u8]) -> u32 {
    u32::from_be_bytes([d[0], d[1], d[2], d[3]])
}

/// QDataStream-like cursor; every read fails when the data is short.
struct Cur<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> Cur<'a> {
    fn new(d: &'a [u8]) -> Self {
        Cur { d, p: 0 }
    }
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.d.len() - self.p < n {
            return Err("stream read past end".into());
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Res<u16> {
        Ok(be16(self.take(2)?))
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(be32(self.take(4)?))
    }
    fn f32(&mut self) -> Res<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn at_end(&self) -> bool {
        self.p == self.d.len()
    }
}

/// A NUL-terminated UTF-8 string that must end the data exactly.
fn final_cstring(d: &[u8]) -> Res<String> {
    match d.iter().position(|&b| b == 0) {
        None => Err("missing null terminator".into()),
        Some(i) if i + 1 != d.len() => Err("unexpected trailing data".into()),
        Some(i) => Ok(String::from_utf8_lossy(&d[..i]).into_owned()),
    }
}

// ---------------------------------------------------------------- Markers2

fn parse_cue_entry(d: &[u8]) -> Res<Cue> {
    if d.len() < 13 {
        return Err("CUE entry shorter than 13".into());
    }
    if d[0] != 0 || d[6] != 0 || d[10] != 0 || d[11] != 0 {
        return Err("CUE entry: unexpected non-zero unknown field".into());
    }
    Ok(Cue {
        index: d[1],
        position_ms: be32(&d[2..6]),
        color: [d[7], d[8], d[9]],
        label: final_cstring(&d[12..])?,
    })
}

fn parse_loop_entry(d: &[u8]) -> Res<Loop> {
    if d.len() < 21 {
        return Err("LOOP entry shorter than 21".into());
    }
    if d[0] != 0 {
        return Err("LOOP entry: byte 0 != 0".into());
    }
    if be32(&d[10..14]) != 0xFFFF_FFFF {
        return Err("LOOP entry: bad magic at offset 10".into());
    }
    if d[14] != 0 {
        return Err("LOOP entry: bad magic at offset 14".into());
    }
    if d[18] != 0 {
        return Err("LOOP entry: byte 18 != 0".into());
    }
    Ok(Loop {
        index: d[1],
        start_ms: be32(&d[2..6]),
        end_ms: be32(&d[6..10]),
        color: [d[15], d[16], d[17]],
        locked: d[19] != 0,
        label: final_cstring(&d[20..])?,
    })
}

/// SeratoMarkers2::parseCommon: `outer` is base64 text whose decoding starts with 01 01.
fn markers2_common(outer: &[u8]) -> Res<Markers2> {
    let data = from_base64(outer);
    if !data.starts_with(&[1, 1]) {
        return Err("unknown inner Serato Markers2 tag version".into());
    }
    let mut m = Markers2::default();
    let (mut got_color, mut got_lock) = (false, false);
    let mut offset = 2usize;
    loop {
        // data.indexOf('\0', offset)
        let end = match data.get(offset..).and_then(|s| s.iter().position(|&b| b == 0)) {
            Some(i) => offset + i,
            None => break,
        };
        let name_bytes = &data[offset..end];
        offset = end + 1;
        if name_bytes.is_empty() {
            if offset != data.len() {
                return Err("Markers2: trailing content".into());
            }
            break;
        }
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        if data.len() < offset + 4 {
            return Err("Markers2: truncated entry size".into());
        }
        let size = be32(&data[offset..offset + 4]) as usize;
        offset += 4;
        let lo = offset.min(data.len());
        let hi = offset.saturating_add(size).min(data.len());
        let ed = &data[lo..hi];
        offset = offset.saturating_add(size);
        match name.as_str() {
            "BPMLOCK" => {
                if ed.len() != 1 {
                    return Err("BPMLOCK length != 1".into());
                }
                if !got_lock {
                    m.bpm_lock = Some(ed[0] != 0);
                    got_lock = true;
                }
            }
            "COLOR" => {
                if ed.len() != 4 || ed[0] != 0 {
                    return Err("COLOR entry invalid".into());
                }
                if !got_color {
                    m.track_color = Some([ed[1], ed[2], ed[3]]);
                    got_color = true;
                }
            }
            "CUE" => m.cues.push(parse_cue_entry(ed)?),
            "LOOP" => m.loops.push(parse_loop_entry(ed)?),
            _ => m.other.push(RawEntry { name, data: ed.to_vec() }),
        }
    }
    Ok(m)
}

fn markers2_id3(outer: &[u8]) -> Res<Markers2> {
    if !outer.starts_with(&[1, 1]) {
        return Err("unknown outer Serato Markers2 tag version".into());
    }
    markers2_common(&outer[2..])
}

fn markers2_base64(text: &[u8]) -> Res<Markers2> {
    let dec = from_base64(text);
    let prefix = b64_prefix("Serato Markers2");
    if !dec.starts_with(&prefix) {
        return Err("Markers2: unexpected base64 prefix".into());
    }
    markers2_id3(&dec[prefix.len()..])
}

pub fn parse_markers2(c: Container, data: &[u8]) -> Res<Markers2> {
    match c {
        Container::Mp3 => markers2_id3(data),
        Container::Mp4 => markers2_base64(data),
        Container::Flac => {
            if data.is_empty() {
                Err("empty".into())
            } else {
                markers2_base64(data)
            }
        }
        Container::Ogg => markers2_common(data),
    }
}

// ---------------------------------------------------------------- Markers_

const NUM_CUES: usize = 5;
const NUM_ENTRIES: usize = 14;
const NO_POS: u32 = 0x7F7F_7F7F;

fn serato32_to_u24(w: u8, x: u8, y: u8, z: u8) -> u32 {
    let c = (z & 0x7F) | ((y & 0x01) << 7);
    let b = ((y & 0x7F) >> 1) | ((x & 0x03) << 6);
    let a = ((x & 0x7F) >> 2) | ((w & 0x07) << 5);
    ((a as u32) << 16) | ((b as u32) << 8) | c as u32
}
fn s32(d: &[u8]) -> u32 {
    serato32_to_u24(d[0], d[1], d[2], d[3])
}
fn rgb24(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Slot rule shared by both containers (typeId(): 0 and 1 count as Cue, 3 as Loop, anything else fails).
fn check_slot(i: usize, kind: u8) -> Res<()> {
    let is_cue = kind == 0 || kind == 1;
    let is_loop = kind == 3;
    if i < NUM_CUES && !is_cue {
        return Err("Markers_: expected cue entry".into());
    }
    if i >= NUM_CUES && !is_loop {
        return Err("Markers_: expected loop entry".into());
    }
    Ok(())
}

fn marker_entry_id3(d: &[u8]) -> Res<MarkerV1> {
    if d.len() != 22 {
        return Err("Markers_ entry length != 22".into());
    }
    let (kind, locked) = (d[20], d[21] != 0);
    if locked && kind != 3 {
        return Err("Markers_: locked non-loop".into());
    }
    let pos = |status: u8, raw: &[u8]| -> Res<Option<u32>> {
        if status != 0x7F {
            Ok(Some(s32(raw)))
        } else if be32(raw) != NO_POS {
            Err("Markers_: unset position without 7F7F7F7F".into())
        } else {
            Ok(None)
        }
    };
    let start_ms = pos(d[0], &d[1..5])?;
    let end_ms = pos(d[5], &d[6..10])?;
    // strncmp quirk: only byte 0 is compared (see header).
    if d[10] != 0x00 {
        return Err("Markers_: unexpected value at offset 10".into());
    }
    Ok(MarkerV1 { kind, start_ms, end_ms, color: rgb24(s32(&d[16..20])), locked })
}

fn marker_entry_mp4(d: &[u8]) -> Res<MarkerV1> {
    if d.len() != 19 {
        return Err("Markers_ (MP4) entry length != 19".into());
    }
    let (kind, locked) = (d[17], d[18] != 0);
    if locked && kind != 3 {
        return Err("Markers_: locked non-loop".into());
    }
    if d[8] != 0x00 {
        return Err("Markers_ (MP4): unexpected value at offset 8".into());
    }
    Ok(MarkerV1 {
        kind,
        start_ms: Some(be32(&d[0..4])),
        end_ms: if kind == 3 { Some(be32(&d[4..8])) } else { None },
        color: [d[14], d[15], d[16]],
        locked,
    })
}

fn markers_id3(data: &[u8]) -> Res<MarkersV1> {
    let mut cur = Cur::new(data);
    if cur.u16()? != 0x0205 {
        return Err("unknown Serato Markers_ tag version".into());
    }
    if cur.u32()? as usize != NUM_ENTRIES {
        return Err("Markers_: expected 14 entries".into());
    }
    let mut out = MarkersV1::default();
    for i in 0..NUM_ENTRIES {
        let e = marker_entry_id3(cur.take(22)?)?;
        check_slot(i, e.kind)?;
        out.entries.push(e);
    }
    out.track_color = Some(rgb24(s32(cur.take(4)?)));
    if !cur.at_end() {
        return Err("Markers_: unexpected trailing data".into());
    }
    Ok(out)
}

fn markers_mp4(text: &[u8]) -> Res<MarkersV1> {
    let dec = from_base64(text);
    let prefix = b64_prefix("Serato Markers_");
    if !dec.starts_with(&prefix) {
        return Err("Markers_: unexpected base64 prefix".into());
    }
    let mut cur = Cur::new(&dec[prefix.len()..]);
    if cur.u16()? != 0x0205 {
        return Err("unknown Serato Markers_ tag version".into());
    }
    if cur.u32()? as usize != NUM_ENTRIES {
        return Err("Markers_ (MP4): expected 14 entries".into());
    }
    let mut out = MarkersV1::default();
    for i in 0..NUM_ENTRIES {
        let e = marker_entry_mp4(cur.take(19)?)?;
        check_slot(i, e.kind)?;
        out.entries.push(e);
    }
    let field1 = cur.u8()?;
    let rgb = cur.take(3)?;
    out.track_color = Some([rgb[0], rgb[1], rgb[2]]);
    if field1 != 0 {
        return Err("Markers_ (MP4): unexpected value before track color".into());
    }
    if !cur.at_end() {
        return Err("Markers_: unexpected trailing data".into());
    }
    Ok(out)
}

pub fn parse_markers(c: Container, data: &[u8]) -> Res<MarkersV1> {
    match c {
        Container::Mp3 => markers_id3(data),
        Container::Mp4 => markers_mp4(data),
        _ => Err("Mixxx does not parse Markers_ for this container (unsupported)".into()),
    }
}

// ---------------------------------------------------------------- BeatGrid

fn beatgrid_id3(data: &[u8]) -> Res<BeatGrid> {
    let mut cur = Cur::new(data);
    if cur.u16()? != 0x0100 {
        return Err("unknown Serato BeatGrid tag version".into());
    }
    let n = cur.u32()?;
    if n == 0 {
        return Err("BeatGrid: expected at least one marker".into());
    }
    let mut out = BeatGrid::default();
    let mut prev: f64 = -1.0;
    for _ in 0..n - 1 {
        let mut m = Cur::new(cur.take(8)?);
        let pos = m.f32()?;
        let beats = m.u32()?;
        if pos < 0.0 {
            return Err("BeatGrid: negative position".into());
        }
        if beats == 0 {
            return Err("BeatGrid: beatsTillNextMarker must be > 0".into());
        }
        if (pos as f64) <= prev {
            return Err("BeatGrid: positions must increase".into());
        }
        prev = pos as f64;
        out.markers.push(GridMarker { position: pos, beats_to_next: beats, bpm: None });
    }
    let mut m = Cur::new(cur.take(8)?);
    let pos = m.f32()?;
    let bpm = m.f32()?;
    if pos < 0.0 {
        return Err("BeatGrid: negative terminal position".into());
    }
    if bpm < 0.0 || bpm <= 0.0 {
        return Err("BeatGrid: terminal BPM must be > 0".into());
    }
    if (pos as f64) <= prev {
        return Err("BeatGrid: terminal position must increase".into());
    }
    out.markers.push(GridMarker { position: pos, beats_to_next: 0, bpm: Some(bpm) });
    out.footer = cur.u8()?;
    if !cur.at_end() {
        return Err("BeatGrid: unexpected trailing data".into());
    }
    Ok(out)
}

fn beatgrid_base64(text: &[u8]) -> Res<BeatGrid> {
    if text.is_empty() {
        // Mixxx logs a warning and returns true (an empty grid).
        return Ok(BeatGrid::default());
    }
    // The last character is kept apart (setExtraBase64Byte); the rest is decoded.
    let dec = from_base64(&text[..text.len() - 1]);
    let prefix = b64_prefix("Serato BeatGrid");
    if !dec.starts_with(&prefix) {
        return Err("BeatGrid: unexpected base64 prefix".into());
    }
    beatgrid_id3(&dec[prefix.len()..])
}

pub fn parse_beatgrid(c: Container, data: &[u8]) -> Res<BeatGrid> {
    match c {
        Container::Mp3 => beatgrid_id3(data),
        Container::Mp4 | Container::Flac => beatgrid_base64(data),
        Container::Ogg => Err("Mixxx does not parse BeatGrid for Ogg (unsupported)".into()),
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "C:/Claude/ArtCraft/vendor-src/mixxx/src/test/serato/data";

    fn fixtures(dir: &str, kind: &str) -> Vec<(String, Vec<u8>)> {
        let p = format!("{}/{}/{}", ROOT, dir, kind);
        let mut v: Vec<_> = std::fs::read_dir(&p)
            .unwrap_or_else(|e| panic!("{}: {}", p, e))
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().map_or(false, |x| x == "octet-stream"))
            .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()))
            .collect();
        v.sort();
        assert!(!v.is_empty(), "no fixtures in {}", p);
        v
    }

    #[test]
    fn markers2_all_fixtures_parse() {
        for (dir, c) in [("mp3", Container::Mp3), ("flac", Container::Flac), ("mp4", Container::Mp4), ("ogg", Container::Ogg)] {
            for (name, d) in fixtures(dir, "markers2") {
                parse_markers2(c, &d).unwrap_or_else(|e| panic!("{}/{}: {}", dir, name, e));
            }
        }
    }

    #[test]
    fn markers_all_fixtures_parse() {
        for (dir, c) in [("mp3", Container::Mp3), ("mp4", Container::Mp4)] {
            for (name, d) in fixtures(dir, "markers_") {
                let m = parse_markers(c, &d).unwrap_or_else(|e| panic!("{}/{}: {}", dir, name, e));
                assert_eq!(m.entries.len(), 14);
            }
        }
    }

    #[test]
    fn beatgrid_all_fixtures_parse() {
        for (dir, c) in [("mp3", Container::Mp3), ("flac", Container::Flac), ("mp4", Container::Mp4)] {
            for (name, d) in fixtures(dir, "beatgrid") {
                let g = parse_beatgrid(c, &d).unwrap_or_else(|e| panic!("{}/{}: {}", dir, name, e));
                assert!(g.markers.last().unwrap().bpm.is_some());
            }
        }
    }

    // Mixxx tests: SeratoMarkers2Test.ParseCueEntry / ParseLoopEntry.
    #[test]
    fn markers2_entry_values_from_mixxx_tests() {
        let c = parse_cue_entry(b"\x00\x01\x00\x00\x10\x00\x00\xcc\x00\x00\x00\x00Test\x00").unwrap();
        assert_eq!((c.index, c.position_ms, c.color, c.label.as_str()), (1, 4096, [0xcc, 0, 0], "Test"));
        let c = parse_cue_entry(b"\x00\x03\x02\x03\x04\x05\x00\x06\x07\x08\x00\x00Hello World\x00").unwrap();
        assert_eq!((c.index, c.position_ms, c.color), (3, 33752069, [6, 7, 8]));
        let c = parse_cue_entry(
            b"\x00\x02\x00\x00\x00\xff\x00\x00\xcc\x00\x00\x00\xc3\xa4\xc3\xbc\xc3\xb6\xc3\x9f\xc3\xa9\xc3\xa8!\x00",
        )
        .unwrap();
        assert_eq!(c.label, "äüößéè!");
        let l = parse_loop_entry(b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\xff\xff\xff\xff\x00\x27\xaa\xe1\x00\x01Test\x00").unwrap();
        assert_eq!((l.index, l.start_ms, l.end_ms, l.locked, l.label.as_str()), (1, 33752069, 101124105, true, "Test"));
        assert_eq!(l.color, [0x27, 0xaa, 0xe1]);
        // invalid cases from the same tests
        assert!(parse_cue_entry(b"\x01\x04\x00\x00\x10\x00\x00\xcc\x00\x00\x00\x00Test\x00").is_err());
        assert!(parse_cue_entry(b"\x00\x08\x00\x00\x10\x00\x00\xcc\x00\x00\x00\x00Test").is_err());
        assert!(parse_loop_entry(b"\x00\x04\x00\x00\x00\x00\x00\x00\x00\x00\x0f\xff\xff\xff\x00\x27\xaa\xe1\x00\x00\x00").is_err());
    }

    // Mixxx tests: SeratoMarkers2Test.ParseEmptyDataMP3 / MP4 (parse returns false).
    #[test]
    fn markers2_empty_is_rejected() {
        assert!(parse_markers2(Container::Mp3, b"").is_err());
        assert!(parse_markers2(Container::Mp4, b"").is_err());
        assert!(parse_markers2(Container::Flac, b"").is_err());
    }

    #[test]
    fn markers2_fixture_values() {
        let d = std::fs::read(format!("{}/mp3/markers2/bpmlock-enabled.octet-stream", ROOT)).unwrap();
        assert_eq!(parse_markers2(Container::Mp3, &d).unwrap().bpm_lock, Some(true));
        let d = std::fs::read(format!("{}/flac/markers2/track-color-993333.octet-stream", ROOT)).unwrap();
        assert_eq!(parse_markers2(Container::Flac, &d).unwrap().track_color, Some([0xff, 0x99, 0x99])); // stored colour; Mixxx displays it as 993333 via toDisplayedColor
        let d = std::fs::read(format!("{}/mp3/markers2/flips.octet-stream", ROOT)).unwrap();
        assert!(parse_markers2(Container::Mp3, &d).unwrap().other.iter().any(|e| e.name == "FLIP"));
    }

    // Mixxx test: SeratoMarkersTest.ParseEntry (ID3 entries).
    #[test]
    fn markers_entry_values_from_mixxx_tests() {
        let e = marker_entry_id3(b"\x00\x00\x0d\x2a\x58\x7f\x7f\x7f\x7f\x7f\x00\x7f\x7f\x7f\x7f\x7f\x06\x32\x10\x00\x01\x00").unwrap();
        assert_eq!((e.start_ms, e.end_ms, e.color, e.kind, e.locked), (Some(218456), None, [0xcc, 0x88, 0x00], 1, false));
        let e = marker_entry_id3(b"\x00\x00\x03\x54\x64\x7f\x7f\x7f\x7f\x7f\x00\x7f\x7f\x7f\x7f\x7f\x00\x00\x01\x4c\x01\x00").unwrap();
        assert_eq!((e.start_ms, e.color), (Some(60004), [0, 0, 0xcc]));
        let e = marker_entry_id3(b"\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x00\x7f\x7f\x7f\x7f\x7f\x00\x00\x00\x00\x03\x00").unwrap();
        assert_eq!((e.start_ms, e.end_ms, e.kind), (None, None, 3));
        // 21 bytes: invalid
        assert!(marker_entry_id3(b"\x00\x00\x00\x00\x00\x7f\x7f\x7f\x7f\x7f\x00\x7f\x7f\x7f\x7f\x7f\x06\x30\x00\x00\x01").is_err());
    }

    // Mixxx tests: SeratoMarkersTest.ParseEmptyDataMP3 / MP4.
    #[test]
    fn markers_empty_is_rejected() {
        assert!(parse_markers(Container::Mp3, b"").is_err());
        assert!(parse_markers(Container::Mp4, b"").is_err());
        assert!(parse_markers(Container::Flac, b"x").is_err());
    }

    // beatgrid.cpp rules (seratobeatgridtest.cpp only round-trips the fixtures and checks empty input).
    #[test]
    fn beatgrid_rules() {
        assert!(parse_beatgrid(Container::Mp3, b"").is_err());
        assert_eq!(parse_beatgrid(Container::Mp4, b"").unwrap(), BeatGrid::default());
        assert_eq!(parse_beatgrid(Container::Flac, b"").unwrap(), BeatGrid::default());
        assert!(parse_beatgrid(Container::Ogg, b"abc").is_err());
        // A one-marker grid: terminal at 0.5 s, 120 BPM, footer 0.
        let mut d = vec![1, 0, 0, 0, 0, 1];
        d.extend_from_slice(&0.5f32.to_be_bytes());
        d.extend_from_slice(&120f32.to_be_bytes());
        d.push(0);
        let g = parse_beatgrid(Container::Mp3, &d).unwrap();
        assert_eq!(g.markers, vec![GridMarker { position: 0.5, beats_to_next: 0, bpm: Some(120.0) }]);
        // BPM 0 and trailing data are rejected.
        let mut z = d.clone();
        z[10..14].copy_from_slice(&0f32.to_be_bytes());
        assert!(parse_beatgrid(Container::Mp3, &z).is_err());
        d.push(0);
        assert!(parse_beatgrid(Container::Mp3, &d).is_err());
    }

    #[test]
    fn beatgrid_fixture_values() {
        let d = std::fs::read(format!("{}/mp3/beatgrid/analyzed.octet-stream", ROOT)).unwrap();
        let g = parse_beatgrid(Container::Mp3, &d).unwrap();
        assert!(g.markers.last().unwrap().bpm.unwrap() > 0.0);
        assert!(g.markers.windows(2).all(|w| w[0].position < w[1].position));
        let d = std::fs::read(format!("{}/mp3/beatgrid/manual-beatgrid-changing-tempo.octet-stream", ROOT)).unwrap();
        let g = parse_beatgrid(Container::Mp3, &d).unwrap();
        assert!(g.markers.len() >= 2 && g.markers[0].beats_to_next > 0);
    }
}
