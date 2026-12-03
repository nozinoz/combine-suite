//! V2-C5 / Crate T4: track identity (crate-record.md section 2).
//!
//! - **Payload readers** per format: the byte range of the audio itself, without tags, so a tag
//!   edit never changes the identity (2.2): MP3 frames between ID3v2 and ID3v1/APE; FLAC frames
//!   after the metadata blocks (with STREAMINFO's MD5 of the decoded audio as `pcm_md5`); WAV's
//!   `data` chunk; AIFF's `SSND` sound data; M4A's `mdat` box(es).
//! - **Level 0, stat key:** size and modified time in nanoseconds.
//! - **Level 1, `quick_id`:** BLAKE3 over the payload size plus three 64 KiB samples (start,
//!   middle, end of the payload); about 192 KB read per file.
//! - **Level 2, `audio_hash`:** BLAKE3 over the whole payload, read in 1 MiB pieces.
//! - **MP3 class** (3.3): a = no Xing/Info frame; b = Info with a valid LAME tag (its CRC-16
//!   checks); c = Info without one, a Lavc/Lavf tag, or a bad CRC.
//! - **Background hasher** (`hasher`): level 2 for a list of files at background priority, with
//!   progress, a stop flag and a journal so a later run continues where it stopped.
//! - **Stat watcher** (`watch`): the start-up check, one stat call per known path: unchanged,
//!   changed, or missing.
//!
//! Every file is opened for reading only.

pub mod hasher;
pub mod watch;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Flac,
    Wav,
    Aiff,
    M4a,
}

impl Format {
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_string_lossy().to_ascii_lowercase().as_str() {
            "mp3" => Some(Format::Mp3),
            "flac" => Some(Format::Flac),
            "wav" | "wave" => Some(Format::Wav),
            "aif" | "aiff" | "aifc" => Some(Format::Aiff),
            "m4a" | "mp4" | "aac" | "alac" => Some(Format::M4a),
            _ => None,
        }
    }
}

/// The audio payload: one or more byte ranges (M4A can have several `mdat` boxes), in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    pub format: Format,
    pub ranges: Vec<(u64, u64)>,
    /// FLAC's STREAMINFO MD5 of the decoded audio (all zero means "not set" and is not kept).
    pub pcm_md5: Option<[u8; 16]>,
    pub mp3_class: Option<char>,
    pub lame: Option<Lame>,
}

impl Payload {
    pub fn len(&self) -> u64 {
        self.ranges.iter().map(|(a, b)| b - a).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lame {
    pub delay: u16,
    pub padding: u16,
    pub crc_ok: bool,
    pub lavc: bool,
}

#[derive(Debug)]
pub enum IdError {
    Io(String),
    Unknown,
    Bad(String),
}

impl From<std::io::Error> for IdError {
    fn from(e: std::io::Error) -> Self {
        IdError::Io(e.to_string())
    }
}

type R<T> = Result<T, IdError>;

/// Opened for reading only.
pub fn open_ro(path: &Path) -> R<File> {
    Ok(std::fs::OpenOptions::new().read(true).open(path)?)
}

fn read_at(f: &mut File, at: u64, buf: &mut [u8]) -> R<usize> {
    f.seek(SeekFrom::Start(at))?;
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..])?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

// ---- payload readers ----------------------------------------------------------------------

pub fn payload(path: &Path) -> R<Payload> {
    let fmt = Format::of(path).ok_or(IdError::Unknown)?;
    let mut f = open_ro(path)?;
    let size = f.metadata()?.len();
    match fmt {
        Format::Mp3 => mp3_payload(&mut f, size),
        Format::Flac => flac_payload(&mut f, size),
        Format::Wav => wav_payload(&mut f, size),
        Format::Aiff => aiff_payload(&mut f, size),
        Format::M4a => m4a_payload(&mut f, size),
    }
}

fn id3v2_end(f: &mut File, size: u64) -> R<u64> {
    // a file may carry more than one ID3v2 tag in a row
    let mut at = 0u64;
    loop {
        let mut h = [0u8; 10];
        if read_at(f, at, &mut h)? < 10 || &h[0..3] != b"ID3" {
            return Ok(at);
        }
        let sz = ((h[6] as u64 & 0x7f) << 21) | ((h[7] as u64 & 0x7f) << 14) | ((h[8] as u64 & 0x7f) << 7) | (h[9] as u64 & 0x7f);
        at += 10 + sz + if h[5] & 0x10 != 0 { 10 } else { 0 };
        if at >= size {
            return Ok(size);
        }
    }
}

/// Where the audio ends: before an ID3v1 tag ("TAG", 128 bytes), an APEv2 tag (footer
/// "APETAGEX") and a Lyrics3v2 block, in any order at the end.
fn mp3_tail(f: &mut File, start: u64, size: u64) -> R<u64> {
    let mut end = size;
    for _ in 0..4 {
        let before = end;
        if end >= start + 128 {
            let mut t = [0u8; 3];
            read_at(f, end - 128, &mut t)?;
            if &t == b"TAG" {
                end -= 128;
            }
        }
        if end >= start + 32 {
            let mut a = [0u8; 32];
            read_at(f, end - 32, &mut a)?;
            if &a[0..8] == b"APETAGEX" {
                let tag_size = u32::from_le_bytes([a[12], a[13], a[14], a[15]]) as u64;
                let flags = u32::from_le_bytes([a[20], a[21], a[22], a[23]]);
                let header = if flags & 0x8000_0000 != 0 { 32 } else { 0 };
                end = end.saturating_sub(tag_size + header).max(start);
            }
        }
        if end >= start + 15 {
            let mut l = [0u8; 15];
            read_at(f, end - 15, &mut l)?;
            if &l[6..15] == b"LYRICS200" {
                let n: u64 = std::str::from_utf8(&l[0..6]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
                end = end.saturating_sub(n + 15).max(start);
            }
        }
        if end == before {
            break;
        }
    }
    Ok(end)
}

fn mp3_payload(f: &mut File, size: u64) -> R<Payload> {
    let start = id3v2_end(f, size)?;
    let end = mp3_tail(f, start, size)?;
    let mut head = vec![0u8; 64 * 1024];
    let n = read_at(f, start, &mut head)?;
    head.truncate(n);
    let (class, lame) = mp3_class(&head);
    Ok(Payload { format: Format::Mp3, ranges: vec![(start, end.max(start))], pcm_md5: None, mp3_class: class, lame })
}

/// CRC-16 as the LAME tag uses it (reflected 0xA001, start 0).
pub fn crc16_lame(d: &[u8]) -> u16 {
    let mut c: u16 = 0;
    for &b in d {
        c ^= b as u16;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
    }
    c
}

/// The class of an MP3 from the start of its payload.
pub fn mp3_class(b: &[u8]) -> (Option<char>, Option<Lame>) {
    let mut i = 0usize;
    while i + 4 < b.len() && !(b[i] == 0xff && b[i + 1] & 0xe0 == 0xe0 && (b[i + 1] >> 1) & 3 != 0 && (b[i + 2] >> 4) != 0xf && (b[i + 2] >> 2) & 3 != 3) {
        i += 1;
    }
    if i + 4 >= b.len() {
        return (None, None);
    }
    let ver = (b[i + 1] >> 3) & 3;
    let mono = (b[i + 3] >> 6) == 3;
    let side = match (ver == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let x = i + 4 + side;
    if x + 8 > b.len() || !(&b[x..x + 4] == b"Info" || &b[x..x + 4] == b"Xing") {
        return (Some('a'), None);
    }
    let flags = u32::from_be_bytes([b[x + 4], b[x + 5], b[x + 6], b[x + 7]]);
    let mut l = x + 8;
    for (bit, len) in [(1u32, 4usize), (2, 4), (4, 100), (8, 4)] {
        if flags & bit != 0 {
            l += len;
        }
    }
    if l + 36 > b.len() {
        return (Some('c'), None);
    }
    let enc = &b[l..l + 4];
    let is_lame = enc == b"LAME" || enc == b"L3.9" || enc == b"Lavc" || enc == b"Lavf";
    if !is_lame {
        return (Some('c'), None);
    }
    let lavc = enc == b"Lavc" || enc == b"Lavf";
    let d = &b[l + 21..l + 24];
    let delay = ((d[0] as u16) << 4) | ((d[1] as u16) >> 4);
    let padding = (((d[1] & 0x0f) as u16) << 8) | d[2] as u16;
    // the tag CRC covers the frame from its first byte up to the CRC field (190 bytes only for
    // MPEG 1 stereo with every Xing field; less for MPEG 2 or mono), as symphonia checks it (C7)
    let crc_ok = l + 36 <= b.len() && crc16_lame(&b[i..l + 34]) == u16::from_be_bytes([b[l + 34], b[l + 35]]);
    let lame = Lame { delay, padding, crc_ok, lavc };
    (Some(if crc_ok && !lavc { 'b' } else { 'c' }), Some(lame))
}

fn flac_payload(f: &mut File, size: u64) -> R<Payload> {
    // an ID3v2 tag in front of a FLAC is not allowed but seen in the wild
    let start = id3v2_end(f, size)?;
    let mut m = [0u8; 4];
    read_at(f, start, &mut m)?;
    if &m != b"fLaC" {
        return Err(IdError::Bad("no fLaC marker".into()));
    }
    let mut at = start + 4;
    let mut md5 = None;
    loop {
        let mut h = [0u8; 4];
        if read_at(f, at, &mut h)? < 4 {
            return Err(IdError::Bad("metadata runs past the end".into()));
        }
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7f;
        let len = ((h[1] as u64) << 16) | ((h[2] as u64) << 8) | h[3] as u64;
        if kind == 0 && len >= 34 {
            let mut si = [0u8; 34];
            read_at(f, at + 4, &mut si)?;
            let mut d = [0u8; 16];
            d.copy_from_slice(&si[18..34]);
            if d != [0u8; 16] {
                md5 = Some(d);
            }
        }
        at += 4 + len;
        if last || at >= size {
            break;
        }
    }
    let end = mp3_tail(f, at, size)?; // an ID3v1 at the end, also seen in the wild
    Ok(Payload { format: Format::Flac, ranges: vec![(at.min(size), end.max(at.min(size)))], pcm_md5: md5, mp3_class: None, lame: None })
}

fn wav_payload(f: &mut File, size: u64) -> R<Payload> {
    let mut h = [0u8; 12];
    read_at(f, 0, &mut h)?;
    if !(&h[0..4] == b"RIFF" || &h[0..4] == b"RF64") || &h[8..12] != b"WAVE" {
        return Err(IdError::Bad("not a RIFF WAVE file".into()));
    }
    let rf64 = &h[0..4] == b"RF64";
    let mut ds64_data: Option<u64> = None;
    let mut at = 12u64;
    while at + 8 <= size {
        let mut c = [0u8; 8];
        read_at(f, at, &mut c)?;
        let mut len = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as u64;
        if &c[0..4] == b"ds64" && rf64 {
            let mut d = [0u8; 16];
            read_at(f, at + 8, &mut d)?;
            ds64_data = Some(u64::from_le_bytes(d[8..16].try_into().unwrap()));
        }
        if &c[0..4] == b"data" {
            if len == 0xffff_ffff {
                len = ds64_data.unwrap_or(size - at - 8);
            }
            let s = at + 8;
            return Ok(Payload { format: Format::Wav, ranges: vec![(s, (s + len).min(size))], pcm_md5: None, mp3_class: None, lame: None });
        }
        at += 8 + len + (len & 1);
    }
    Err(IdError::Bad("no data chunk".into()))
}

fn aiff_payload(f: &mut File, size: u64) -> R<Payload> {
    let mut h = [0u8; 12];
    read_at(f, 0, &mut h)?;
    if &h[0..4] != b"FORM" || !(&h[8..12] == b"AIFF" || &h[8..12] == b"AIFC") {
        return Err(IdError::Bad("not an AIFF file".into()));
    }
    let mut at = 12u64;
    while at + 8 <= size {
        let mut c = [0u8; 16];
        read_at(f, at, &mut c)?;
        let len = u32::from_be_bytes([c[4], c[5], c[6], c[7]]) as u64;
        if &c[0..4] == b"SSND" {
            // the chunk starts with offset and block size; the samples begin after `offset` more
            let offset = u32::from_be_bytes([c[8], c[9], c[10], c[11]]) as u64;
            let s = at + 16 + offset;
            let e = (at + 8 + len).min(size);
            return Ok(Payload { format: Format::Aiff, ranges: vec![(s.min(e), e)], pcm_md5: None, mp3_class: None, lame: None });
        }
        at += 8 + len + (len & 1);
    }
    Err(IdError::Bad("no SSND chunk".into()))
}

fn m4a_payload(f: &mut File, size: u64) -> R<Payload> {
    let mut ranges = Vec::new();
    let mut at = 0u64;
    while at + 8 <= size {
        let mut b = [0u8; 16];
        let n = read_at(f, at, &mut b)?;
        let mut len = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
        let mut head = 8u64;
        if len == 1 && n >= 16 {
            len = u64::from_be_bytes(b[8..16].try_into().unwrap());
            head = 16;
        } else if len == 0 {
            len = size - at;
        }
        if len < head {
            return Err(IdError::Bad(format!("a box of size {len} at {at}")));
        }
        if &b[4..8] == b"mdat" {
            ranges.push((at + head, (at + len).min(size)));
        }
        at += len;
    }
    if ranges.is_empty() {
        return Err(IdError::Bad("no mdat box".into()));
    }
    Ok(Payload { format: Format::M4a, ranges, pcm_md5: None, mp3_class: None, lame: None })
}

// ---- the hashes ---------------------------------------------------------------------------

/// Level 0: size and modified time (ns since 1970).
pub fn stat_key(path: &Path) -> R<(u64, i128)> {
    let m = std::fs::metadata(path)?;
    let t = m.modified()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as i128).unwrap_or(0);
    Ok((m.len(), t))
}

pub const SAMPLE: u64 = 64 * 1024;

/// Read `len` payload bytes starting `off` bytes into the payload (across its ranges).
fn read_payload(f: &mut File, p: &Payload, mut off: u64, len: u64, out: &mut Vec<u8>) -> R<()> {
    let mut left = len;
    for &(a, b) in &p.ranges {
        let n = b - a;
        if off >= n {
            off -= n;
            continue;
        }
        let take = (n - off).min(left);
        let s = out.len();
        out.resize(s + take as usize, 0);
        let got = read_at(f, a + off, &mut out[s..])?;
        out.truncate(s + got);
        left -= take;
        off = 0;
        if left == 0 {
            break;
        }
    }
    Ok(())
}

/// Level 1: BLAKE3 of the payload size and three 64 KiB samples (the whole payload when it is
/// shorter than the three samples).
pub fn quick_id(path: &Path, p: &Payload) -> R<[u8; 32]> {
    let mut f = open_ro(path)?;
    let n = p.len();
    let mut h = blake3::Hasher::new();
    h.update(&n.to_le_bytes());
    let mut buf = Vec::with_capacity(3 * SAMPLE as usize);
    if n <= 3 * SAMPLE {
        read_payload(&mut f, p, 0, n, &mut buf)?;
    } else {
        for at in [0, n / 2 - SAMPLE / 2, n - SAMPLE] {
            read_payload(&mut f, p, at, SAMPLE, &mut buf)?;
        }
    }
    h.update(&buf);
    Ok(*h.finalize().as_bytes())
}

/// Level 2: BLAKE3 over the whole payload.
pub fn audio_hash(path: &Path, p: &Payload) -> R<[u8; 32]> {
    audio_hash_stop(path, p, &|| false).map(|o| o.expect("not stopped"))
}

/// Level 2, with a stop check between pieces (None if stopped).
pub fn audio_hash_stop(path: &Path, p: &Payload, stop: &dyn Fn() -> bool) -> R<Option<[u8; 32]>> {
    let mut f = open_ro(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    for &(a, b) in &p.ranges {
        let mut at = a;
        while at < b {
            if stop() {
                return Ok(None);
            }
            let want = ((b - at) as usize).min(buf.len());
            let got = read_at(&mut f, at, &mut buf[..want])?;
            if got == 0 {
                break;
            }
            h.update(&buf[..got]);
            at += got as u64;
        }
    }
    Ok(Some(*h.finalize().as_bytes()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests;
