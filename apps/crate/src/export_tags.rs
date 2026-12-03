//! Q-39: the cue tag writer, COPIES ONLY. For the Serato export (with copying on) it puts the song's hot cues into the copied audio file as Serato's "Markers2" tag:
//! a GEOB frame "Serato Markers2" in an MP3's ID3v2 tag, the vorbis comment SERATO_MARKERS_V2 in a FLAC. Layout from the public Holzhaus/serato-tags notes (a payload of
//! `01 01` and the base64 text of `01 01`, entries, `00`; an entry is its null-terminated type, a big-endian u32 length and its data; a CUE entry holds the slot, the
//! position in ms, a colour and the name); Serato's own acceptance is unverified. Rules: only files inside the new export folder are opened for writing (anything
//! else is refused), the original files are never opened for writing, a copy that already carries Serato cue tags (Markers2 or the legacy Markers_) is left alone
//! because Serato prefers its own data, other file types are left without cues and counted, and nothing here deletes a file. The Traktor "TRAKTOR4" tag is NOT
//! written: its checksum is not known (a wrong byte makes Traktor ignore the whole tag).

use crate::export_nml::Cue;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::id3::v2::{BinaryFrame, Frame, FrameFlags, FrameId, GeneralEncapsulatedObject};
use lofty::TextEncoding;
use std::path::Path;

const MIME: &str = "application/octet-stream";
const GEOB_NAME: &str = "Serato Markers2";
const FLAC_KEY: &str = "SERATO_MARKERS_V2";
/// the tag is padded with null bytes up to this length
const MIN_LEN: usize = 470;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Written,
    /// the copy already has Serato cue tags, or the song has no hot cue to write
    Skipped,
    /// a file type this writer does not handle (only MP3 and FLAC)
    Unsupported,
}

fn entry(kind: &str, data: &[u8]) -> Vec<u8> {
    let mut v = kind.as_bytes().to_vec();
    v.push(0);
    v.extend((data.len() as u32).to_be_bytes());
    v.extend(data);
    v
}

/// The Markers2 payload for the hot cues of `cues` (slots 0 to 7), None when there is none to write.
pub fn payload(cues: &[Cue]) -> Option<Vec<u8>> {
    let mut hot: Vec<&Cue> = cues.iter().filter(|c| c.kind == 0 && (0..8).contains(&c.hotcue) && c.start_ms >= 0.0).collect();
    if hot.is_empty() {
        return None;
    }
    hot.sort_by_key(|c| c.hotcue);
    let mut inner = vec![1u8, 1];
    inner.extend(entry("BPMLOCK", &[0]));
    for c in hot {
        let mut d = vec![0u8, c.hotcue as u8];
        d.extend((c.start_ms.round() as u32).to_be_bytes());
        d.push(0);
        d.extend([0xCC, 0x00, 0x00]);
        d.extend([0, 0]);
        d.extend(c.name.as_bytes());
        d.push(0);
        inner.extend(entry("CUE", &d));
    }
    inner.push(0);
    let b64 = base64(&inner);
    // a line feed after every 72 characters of base64
    let text = b64.as_bytes().chunks(72).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("\n");
    let mut out = vec![1u8, 1];
    out.extend(text.as_bytes());
    while out.len() < MIN_LEN {
        out.push(0);
    }
    Some(out)
}

/// Standard base64 without padding.
fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..=ch.len() {
            o.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    o
}

/// The inverse of `payload`, for the tests: the hot cues (slot, ms, name) of a Markers2 payload.
#[cfg(test)]
pub fn decode(p: &[u8]) -> Vec<(u8, u32, String)> {
    assert_eq!(&p[0..2], [1, 1]);
    let text: Vec<u8> = p[2..].iter().copied().take_while(|b| *b != 0).filter(|b| *b != b'\n').collect();
    let val = |c: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c).unwrap() as u32;
    let mut raw = Vec::new();
    for ch in text.chunks(4) {
        let mut n = 0u32;
        for (i, c) in ch.iter().enumerate() {
            n |= val(*c) << (18 - 6 * i);
        }
        for i in 0..ch.len() - 1 {
            raw.push((n >> (16 - 8 * i)) as u8);
        }
    }
    assert_eq!(&raw[0..2], [1, 1]);
    let (mut i, mut out) = (2, Vec::new());
    while i < raw.len() && raw[i] != 0 {
        let end = raw[i..].iter().position(|b| *b == 0).unwrap() + i;
        let kind = String::from_utf8(raw[i..end].to_vec()).unwrap();
        let len = u32::from_be_bytes(raw[end + 1..end + 5].try_into().unwrap()) as usize;
        let d = &raw[end + 5..end + 5 + len];
        if kind == "CUE" {
            let name = String::from_utf8(d[12..d.len() - 1].to_vec()).unwrap();
            out.push((d[1], u32::from_be_bytes(d[2..6].try_into().unwrap()), name));
        }
        i = end + 5 + len;
    }
    out
}

fn unbase64(text: &str) -> Vec<u8> {
    let val = |c: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c);
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=' && *b != 0) {
        let Some(v) = val(c) else { break };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// The cues and loops of a Markers2 payload (`01 01`, the base64 text, nulls), as the song's own cue list: a CUE entry (slot, ms, name) and a LOOP entry (slot, start and end in ms, name).
/// Serato's own tag layout is from the public notes and unchecked against Serato itself, so the positions are imported as unverified.
pub fn read_payload(p: &[u8]) -> Vec<combine_library::api::ImportCue> {
    use combine_library::api::ImportCue;
    if p.len() < 2 || p[0..2] != [1, 1] {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&p[2..]).into_owned();
    let raw = unbase64(&text);
    if raw.len() < 2 || raw[0..2] != [1, 1] {
        return Vec::new();
    }
    let (mut i, mut out) = (2, Vec::new());
    while i < raw.len() && raw[i] != 0 {
        let Some(n) = raw[i..].iter().position(|b| *b == 0) else { break };
        let end = i + n;
        if end + 5 > raw.len() {
            break;
        }
        let kind = String::from_utf8_lossy(&raw[i..end]).into_owned();
        let len = u32::from_be_bytes([raw[end + 1], raw[end + 2], raw[end + 3], raw[end + 4]]) as usize;
        let Some(d) = raw.get(end + 5..end + 5 + len) else { break };
        let name = |from: usize| d.get(from..).map(|b| String::from_utf8_lossy(b.split(|x| *x == 0).next().unwrap_or(&[])).into_owned()).unwrap_or_default();
        let ms = |a: usize| u32::from_be_bytes([d[a], d[a + 1], d[a + 2], d[a + 3]]) as f64;
        if kind == "CUE" && d.len() >= 12 {
            out.push(ImportCue { kind: "cue".into(), slot: Some(d[1] as i64).filter(|s| *s < 8), name: name(12), pos_ms: ms(2), len_ms: None });
        } else if kind == "LOOP" && d.len() >= 10 {
            out.push(ImportCue { kind: "loop".into(), slot: Some(d[1] as i64).filter(|s| *s < 8), name: name(21), pos_ms: ms(2), len_ms: Some(ms(6) - ms(2)).filter(|l| *l > 0.0) });
        }
        i = end + 5 + len;
    }
    out
}

/// The Serato cue tags of an audio file (MP3: the GEOB frame "Serato Markers2"; FLAC: the comment SERATO_MARKERS_V2). Only reads the file; any other file or a file without the tag gives none.
pub fn read_markers(path: &Path) -> Vec<combine_library::api::ImportCue> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let opts = ParseOptions::new();
    let Ok(mut f) = std::fs::File::open(path) else { return Vec::new() };
    match ext.as_str() {
        "mp3" => match lofty::mpeg::MpegFile::read_from(&mut f, opts) {
            Ok(file) => file.id3v2().and_then(|t| geobs(t).into_iter().find(|g| g.descriptor.as_deref() == Some(GEOB_NAME)).map(|g| read_payload(&g.data))).unwrap_or_default(),
            Err(_) => Vec::new(),
        },
        "flac" => match lofty::flac::FlacFile::read_from(&mut f, opts) {
            Ok(file) => file
                .vorbis_comments()
                .and_then(|vc| vc.get(FLAC_KEY).map(|s| s.to_string()))
                .map(|text| {
                    // the field is mime, 0, 0, the tag name, 0, then the payload
                    let raw = unbase64(&text);
                    let name = [GEOB_NAME.as_bytes(), &[0]].concat();
                    raw.windows(name.len()).position(|w| w == name.as_slice()).map(|at| read_payload(&raw[at + name.len()..])).unwrap_or_default()
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The GEOB frames of a tag (lofty keeps them as binary frames).
fn geobs(tag: &lofty::id3::v2::Id3v2Tag) -> Vec<GeneralEncapsulatedObject<'static>> {
    tag.into_iter().filter_map(|f| match f {
        Frame::Binary(b) if b.id().as_str() == "GEOB" => GeneralEncapsulatedObject::parse(&b.as_bytes(), FrameFlags::default()).ok(),
        _ => None,
    }).collect()
}

/// Writes the hot cues of `cues` into the COPY at `copy` (which must lie inside `export_root`). The file's audio is not touched; only its tag is rewritten.
pub fn write_copy(copy: &Path, export_root: &Path, cues: &[Cue]) -> Result<Outcome, String> {
    let (c, r) = (copy.canonicalize().map_err(|e| e.to_string())?, export_root.canonicalize().map_err(|e| e.to_string())?);
    if !c.starts_with(&r) {
        return Err(format!("{} is not inside the export folder: the tag writer only edits copies", copy.display()));
    }
    let Some(data) = payload(cues) else { return Ok(Outcome::Skipped) };
    let ext = copy.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let opts = ParseOptions::new();
    match ext.as_str() {
        "mp3" => {
            let mut f = std::fs::File::open(copy).map_err(|e| e.to_string())?;
            let mut file = lofty::mpeg::MpegFile::read_from(&mut f, opts).map_err(|e| format!("{}: {e}", copy.display()))?;
            drop(f);
            let mut tag = file.id3v2_mut().map(std::mem::take).unwrap_or_default();
            if geobs(&tag).iter().any(|g| g.descriptor.as_deref().map_or(false, |d| d.starts_with("Serato Markers"))) {
                return Ok(Outcome::Skipped);
            }
            let g = GeneralEncapsulatedObject::new(TextEncoding::Latin1, Some(MIME.to_string()), Some(String::new()), Some(GEOB_NAME.to_string()), data);
            tag.insert(Frame::Binary(BinaryFrame::new(FrameId::Valid(std::borrow::Cow::Borrowed("GEOB")), g.as_bytes())));
            file.set_id3v2(tag);
            file.save_to_path(copy, WriteOptions::default()).map_err(|e| format!("{}: {e}", copy.display()))?;
            Ok(Outcome::Written)
        }
        "flac" => {
            let mut f = std::fs::File::open(copy).map_err(|e| e.to_string())?;
            let mut file = lofty::flac::FlacFile::read_from(&mut f, opts).map_err(|e| format!("{}: {e}", copy.display()))?;
            drop(f);
            let mut vc = file.vorbis_comments_mut().map(std::mem::take).unwrap_or_default();
            if vc.get(FLAC_KEY).is_some() || vc.get("SERATO_MARKERS").is_some() {
                return Ok(Outcome::Skipped);
            }
            let mut field = MIME.as_bytes().to_vec();
            field.push(0);
            field.push(0);
            field.extend(GEOB_NAME.as_bytes());
            field.push(0);
            field.extend(&data);
            let b64 = base64(&field);
            let text = b64.as_bytes().chunks(72).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("\n");
            vc.insert(FLAC_KEY.to_string(), text);
            file.set_vorbis_comments(vc);
            file.save_to_path(copy, WriteOptions::default()).map_err(|e| format!("{}: {e}", copy.display()))?;
            Ok(Outcome::Written)
        }
        _ => Ok(Outcome::Unsupported),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn cue(slot: i64, ms: f64, name: &str) -> Cue {
        Cue { name: name.into(), kind: 0, start_ms: ms, len_ms: 0.0, hotcue: slot }
    }

    #[test]
    fn the_payload_reads_back_and_is_padded() {
        let p = payload(&[cue(3, 61000.4, "Drop"), cue(0, 1500.0, ""), cue(-1, 9.0, "memory"), Cue { kind: 5, hotcue: 1, ..Default::default() }]).unwrap();
        assert!(p.len() >= MIN_LEN && p[0..2] == [1, 1]);
        assert_eq!(decode(&p), [(0, 1500, String::new()), (3, 61000, "Drop".to_string())]);
        assert_eq!(payload(&[cue(-1, 9.0, "m")]), None, "a memory cue alone has nothing to write");
        assert_eq!(base64(b"ab"), "YWI");
    }

    /// A real 0.3 s MP3 and FLAC made by ffmpeg without metadata (tests/fixtures), so the checks run on files lofty and a player really read.
    pub fn mp3_bytes() -> Vec<u8> {
        include_bytes!("../tests/fixtures/tiny.mp3").to_vec()
    }

    pub fn flac_bytes() -> Vec<u8> {
        include_bytes!("../tests/fixtures/tiny.flac").to_vec()
    }

    #[test]
    fn an_mp3_copy_gets_the_marker_tag_and_its_audio_stays_byte_for_byte() {
        let d = std::env::temp_dir().join(format!("crate-tags-mp3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (orig, f) = (mp3_bytes(), d.join("a.mp3"));
        std::fs::write(&f, &orig).unwrap();
        let cues = [cue(2, 1500.0, "Drop")];
        assert_eq!(write_copy(&f, &d, &cues).unwrap(), Outcome::Written);
        let now = std::fs::read(&f).unwrap();
        assert!(now.len() > orig.len() && now.ends_with(&orig), "the audio frames are unchanged, a tag was added in front");
        // read back: the GEOB frame holds the payload
        let mut fh = std::fs::File::open(&f).unwrap();
        let file = lofty::mpeg::MpegFile::read_from(&mut fh, ParseOptions::new()).unwrap();
        let got = geobs(file.id3v2().unwrap()).into_iter().find(|g| g.descriptor.as_deref() == Some(GEOB_NAME)).map(|g| g.data);
        assert_eq!(decode(&got.unwrap()), [(2, 1500, "Drop".to_string())]);
        // a copy that already has the tag is left alone
        let again = std::fs::read(&f).unwrap();
        assert_eq!(write_copy(&f, &d, &cues).unwrap(), Outcome::Skipped);
        assert_eq!(std::fs::read(&f).unwrap(), again);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_flac_copy_gets_the_vorbis_field_and_its_audio_stays_byte_for_byte() {
        let d = std::env::temp_dir().join(format!("crate-tags-flac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (orig, f) = (flac_bytes(), d.join("a.flac"));
        std::fs::write(&f, &orig).unwrap();
        assert_eq!(write_copy(&f, &d, &[cue(0, 40.0, "In")]).unwrap(), Outcome::Written);
        let now = std::fs::read(&f).unwrap();
        // the audio frames start at the first FLAC frame sync after the metadata (0xFFF8)
        let start = (42..orig.len() - 1).find(|i| orig[*i] == 0xFF && orig[*i + 1] & 0xFE == 0xF8).unwrap();
        assert!(now.ends_with(&orig[start..]), "the audio frames are unchanged (they start at {start})");
        let mut fh = std::fs::File::open(&f).unwrap();
        let file = lofty::flac::FlacFile::read_from(&mut fh, ParseOptions::new()).unwrap();
        assert!(file.vorbis_comments().unwrap().get(FLAC_KEY).is_some());
        assert_eq!(write_copy(&f, &d, &[cue(0, 40.0, "In")]).unwrap(), Outcome::Skipped);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_outside_the_export_folder_is_refused() {
        let d = std::env::temp_dir().join(format!("crate-tags-{}", std::process::id()));
        let (root, other) = (d.join("export"), d.join("original"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let f = other.join("a.mp3");
        std::fs::write(&f, b"not audio").unwrap();
        assert!(write_copy(&f, &root, &[cue(0, 1.0, "x")]).is_err());
        assert_eq!(std::fs::read(&f).unwrap(), b"not audio");
        // a copy of an unsupported type is left alone and counted
        let g = root.join("b.wav");
        std::fs::write(&g, b"riff").unwrap();
        assert_eq!(write_copy(&g, &root, &[cue(0, 1.0, "x")]).unwrap(), Outcome::Unsupported);
        assert_eq!(std::fs::read(&g).unwrap(), b"riff");
        let _ = std::fs::remove_dir_all(&d);
    }
}
