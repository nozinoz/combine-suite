//! "Correct MP3 cue times" (IMP-041): Traktor's timeline for a tagged MP3 has about 51 ms of silence in front of the music (the Xing / Info
//! frame plus the codec delay), which Crate's gapless decode does not. A cue or grid that Traktor wrote at `t` sits at `t - lead` in Crate.
//! The lead is the one Harvesta measured against Traktor (1105 + 1152 samples on a tagged MP3, 0.3 ms median residual over 198 tracks).
//! Read-only: only the first 256 KB of the file is read.
use combine_library::api::ImportRecord;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(true);

/// The import option: correct MP3 cue and grid times (on by default).
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// (samples of silence in Traktor's timeline, sample rate) of a tagged MP3 file; None when the file has no tag frame or is not an MP3.
pub fn traktor_lead(path: &Path) -> Option<(usize, u32)> {
    if !path.extension().map_or(false, |e| e.eq_ignore_ascii_case("mp3")) {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let mut offset = 0u64;
    // Skip any leading ID3v2 tags (including >256 KB embedded cover-art headers) via syncsafe size.
    for _ in 0..8 {
        f.seek(SeekFrom::Start(offset)).ok()?;
        let mut hdr = [0u8; 10];
        if f.read_exact(&mut hdr).is_err() || &hdr[..3] != b"ID3" {
            break;
        }
        let sz = ((hdr[6] as u64 & 0x7f) << 21)
            | ((hdr[7] as u64 & 0x7f) << 14)
            | ((hdr[8] as u64 & 0x7f) << 7)
            | (hdr[9] as u64 & 0x7f);
        let footer = if hdr[5] & 0x10 != 0 { 10 } else { 0 };
        offset = offset.checked_add(10 + sz + footer)?;
    }
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut b = Vec::new();
    f.take(1 << 18).read_to_end(&mut b).ok()?;
    lead_in(&b)
}

/// `traktor_lead` on the first bytes of a file.
pub fn lead_in(b: &[u8]) -> Option<(usize, u32)> {
    let mut p = 0usize;
    if b.len() > 10 && &b[..3] == b"ID3" {
        let sz = ((b[6] as usize & 0x7f) << 21) | ((b[7] as usize & 0x7f) << 14) | ((b[8] as usize & 0x7f) << 7) | (b[9] as usize & 0x7f);
        p = 10 + sz + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    while p + 4 < b.len() && !(b[p] == 0xFF && (b[p + 1] & 0xE0) == 0xE0) {
        p += 1;
    }
    if p + 200 > b.len() {
        return None;
    }
    let ver = (b[p + 1] >> 3) & 3;
    let mpeg1 = ver == 3;
    let mono = (b[p + 3] >> 6) == 3;
    let side = if mpeg1 { if mono { 17 } else { 32 } } else if mono { 9 } else { 17 };
    let tag = &b[p + 4 + side..p + 8 + side] == b"Xing" || &b[p + 4 + side..p + 8 + side] == b"Info" || &b[p + 36..p + 40] == b"VBRI";
    if !tag {
        return None;
    }
    let rate_idx = ((b[p + 2] >> 2) & 3) as usize;
    let base = [44100u32, 48000, 32000, 0][rate_idx];
    let rate = match ver {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    };
    if rate == 0 {
        return None;
    }
    let frame = &b[p..(p + 2048).min(b.len())];
    let mut delay = 0usize;
    for enc in [&b"LAME"[..], b"Lavc", b"Lavf"] {
        if let Some(q) = frame.windows(4).position(|w| w == enc) {
            if q + 22 < frame.len() {
                delay = (((frame[q + 21] as usize) << 4) | ((frame[q + 22] as usize) >> 4)) + 529;
            }
            break;
        }
    }
    Some((delay + if mpeg1 { 1152 } else { 576 }, rate))
}

/// Move every cue and the grid of `r` earlier by the lead of its file (when the option is on and the file is a tagged MP3 that is there).
/// Returns true when positions were moved.
pub fn correct(r: &mut ImportRecord) -> bool {
    if !is_on() || r.unverified {
        return false;
    }
    let Some((samples, rate)) = traktor_lead(Path::new(&r.path)) else { return false };
    let ms = samples as f64 * 1000.0 / rate as f64;
    for c in &mut r.cues {
        c.pos_ms = (c.pos_ms - ms).max(0.0);
    }
    if let Some(g) = &mut r.grid {
        g.offset_ms -= ms;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(tag: &[u8; 4], lame: bool, delay: u16) -> Vec<u8> {
        // MPEG-1 Layer III, 44.1 kHz, stereo: header FF FB 90 00, tag after 4 + 32 bytes
        let mut f = vec![0u8; 4096];
        f[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        f[36..40].copy_from_slice(tag);
        if lame {
            let q = 100;
            f[q..q + 4].copy_from_slice(b"LAME");
            f[q + 21] = (delay >> 4) as u8;
            f[q + 22] = ((delay & 0xF) << 4) as u8;
        }
        f
    }

    #[test]
    fn a_lame_tagged_mp3_leads_by_the_delay_plus_529_plus_a_frame() {
        assert_eq!(lead_in(&tagged(b"Info", true, 576)), Some((576 + 529 + 1152, 44100)));
    }

    #[test]
    fn a_tag_without_lame_leads_by_the_frame_only() {
        assert_eq!(lead_in(&tagged(b"Xing", false, 0)), Some((1152, 44100)));
    }

    #[test]
    fn a_file_with_no_tag_frame_is_not_moved() {
        assert_eq!(lead_in(&tagged(b"abcd", false, 0)), None);
    }

    #[test]
    fn traktor_lead_skips_large_id3v2_cover_art_past_256_kb() {
        let dir = std::env::temp_dir().join(format!("crate-mp3-lead-id3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("big_cover.mp3");
        // 512 KB ID3v2 payload (syncsafe 0x00, 0x20, 0x00, 0x00 = 524,288 bytes)
        let id3_payload_len = 524_288usize;
        let mut raw = Vec::with_capacity(10 + id3_payload_len + 4096);
        raw.extend_from_slice(b"ID3");
        raw.extend_from_slice(&[3, 0, 0]);
        raw.push(((id3_payload_len >> 21) & 0x7f) as u8);
        raw.push(((id3_payload_len >> 14) & 0x7f) as u8);
        raw.push(((id3_payload_len >> 7) & 0x7f) as u8);
        raw.push((id3_payload_len & 0x7f) as u8);
        raw.resize(10 + id3_payload_len, 0x55);
        raw.extend_from_slice(&tagged(b"Info", true, 576));
        std::fs::write(&p, &raw).unwrap();
        assert_eq!(traktor_lead(&p), Some((576 + 529 + 1152, 44100)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
