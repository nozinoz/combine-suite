use super::*;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("crate-identity-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s as u8
        })
        .collect()
}

// ---- synthetic files ----------------------------------------------------------------------

fn id3v2(body_len: usize) -> Vec<u8> {
    let n = body_len as u32;
    let mut v = b"ID3\x03\x00\x00".to_vec();
    v.extend([(n >> 21 & 0x7f) as u8, (n >> 14 & 0x7f) as u8, (n >> 7 & 0x7f) as u8, (n & 0x7f) as u8]);
    v.extend(noise(body_len, n as u64 + 5));
    v
}
fn id3v1(title: &str) -> Vec<u8> {
    let mut v = b"TAG".to_vec();
    let mut t = title.as_bytes().to_vec();
    t.resize(125, 0);
    v.extend(t);
    v
}
fn ape(items: usize) -> Vec<u8> {
    let body = noise(items * 20, 77);
    let mut v = body.clone();
    v.extend(b"APETAGEX");
    v.extend(2000u32.to_le_bytes());
    v.extend(((body.len() + 32) as u32).to_le_bytes());
    v.extend((items as u32).to_le_bytes());
    v.extend(0u32.to_le_bytes()); // no header
    v.extend([0u8; 8]);
    v
}

const FRAME: usize = 417; // MPEG-1 layer III, 128 kb/s, 44.1 kHz, no padding

/// An Info frame with a LAME tag (CRC right or wrong, or a Lavc tag), or a plain frame.
fn info_frame(kind: &str) -> Vec<u8> {
    let mut f = vec![0u8; FRAME];
    f[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x64]);
    if kind == "plain" {
        return f;
    }
    f[36..40].copy_from_slice(b"Info");
    f[40..44].copy_from_slice(&0x0fu32.to_be_bytes());
    let l = 156;
    f[l..l + 9].copy_from_slice(if kind == "lavc" { b"Lavc58.91" } else { b"LAME3.100" });
    // delay 576, padding 1234
    let (d, p) = (576u16, 1234u16);
    f[l + 21] = (d >> 4) as u8;
    f[l + 22] = ((d & 0xf) << 4) as u8 | (p >> 8) as u8;
    f[l + 23] = p as u8;
    let crc = crc16_lame(&f[..190]);
    let crc = if kind == "badcrc" { crc ^ 0x5555 } else { crc };
    f[190..192].copy_from_slice(&crc.to_be_bytes());
    f
}

fn mp3(audio_seed: u64, frames: usize, tags: (usize, Option<&str>, usize), info: &str) -> (Vec<u8>, Vec<u8>) {
    let mut audio = info_frame(info);
    for k in 0..frames {
        let mut fr = vec![0xff, 0xfb, 0x90, 0x64];
        fr.extend(noise(FRAME - 4, audio_seed * 1000 + k as u64));
        audio.extend(fr);
    }
    let mut file = Vec::new();
    if tags.0 > 0 {
        file.extend(id3v2(tags.0));
    }
    file.extend(&audio);
    if tags.2 > 0 {
        file.extend(ape(tags.2));
    }
    if let Some(t) = tags.1 {
        file.extend(id3v1(t));
    }
    (file, audio)
}

fn flac(audio: &[u8], comment_len: usize, md5: [u8; 16]) -> Vec<u8> {
    let mut v = b"fLaC".to_vec();
    v.extend([0x00, 0, 0, 34]);
    let mut si = vec![0u8; 34];
    si[18..34].copy_from_slice(&md5);
    v.extend(si);
    let n = comment_len as u32;
    v.extend([0x84, (n >> 16) as u8, (n >> 8) as u8, n as u8]); // last block, VORBIS_COMMENT
    v.extend(noise(comment_len, 3));
    v.extend(audio);
    v
}

fn riff_chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((body.len() as u32).to_le_bytes());
    v.extend(body);
    if body.len() % 2 == 1 {
        v.push(0);
    }
    v
}
fn wav(audio: &[u8], list_before: usize, list_after: usize) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    body.extend(riff_chunk(b"fmt ", &[1, 0, 2, 0, 0x44, 0xac, 0, 0, 0x10, 0xb1, 2, 0, 4, 0, 16, 0]));
    if list_before > 0 {
        body.extend(riff_chunk(b"LIST", &noise(list_before, 9)));
    }
    body.extend(riff_chunk(b"data", audio));
    if list_after > 0 {
        body.extend(riff_chunk(b"LIST", &noise(list_after, 11)));
    }
    let mut v = b"RIFF".to_vec();
    v.extend((body.len() as u32).to_le_bytes());
    v.extend(body);
    v
}

fn aiff_chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    if body.len() % 2 == 1 {
        v.push(0);
    }
    v
}
fn aiff(audio: &[u8], name: &str) -> Vec<u8> {
    let mut body = b"AIFF".to_vec();
    body.extend(aiff_chunk(b"COMM", &[0, 2, 0, 0, 0, 100, 0, 16, 0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]));
    if !name.is_empty() {
        body.extend(aiff_chunk(b"NAME", name.as_bytes()));
    }
    let mut ss = vec![0u8; 8]; // offset 0, block size 0
    ss.extend(audio);
    body.extend(aiff_chunk(b"SSND", &ss));
    let mut v = b"FORM".to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    v
}

fn mp4_box(kind: &[u8; 4], body: &[u8], large: bool) -> Vec<u8> {
    let mut v = Vec::new();
    if large {
        v.extend(1u32.to_be_bytes());
        v.extend(kind);
        v.extend(((body.len() + 16) as u64).to_be_bytes());
    } else {
        v.extend(((body.len() + 8) as u32).to_be_bytes());
        v.extend(kind);
    }
    v.extend(body);
    v
}
fn m4a(chunks: &[&[u8]], udta: usize, large: bool) -> Vec<u8> {
    let mut v = mp4_box(b"ftyp", b"M4A \0\0\0\0M4A mp42isom", false);
    let moov = mp4_box(b"udta", &noise(udta, 21), false);
    v.extend(mp4_box(b"moov", &moov, false));
    for c in chunks {
        v.extend(mp4_box(b"mdat", c, large));
    }
    v
}

fn ids(p: &Path) -> ([u8; 32], [u8; 32], Payload) {
    let pl = payload(p).unwrap();
    (quick_id(p, &pl).unwrap(), audio_hash(p, &pl).unwrap(), pl)
}

// ---- tests --------------------------------------------------------------------------------

#[test]
fn blake3_is_the_reference_one() {
    assert_eq!(hex(blake3::hash(b"").as_bytes()), "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262");
}

#[test]
fn mp3_tag_edits_keep_the_identity_and_an_audio_change_does_not() {
    let d = dir("mp3");
    let (a, audio) = mp3(1, 900, (0, None, 0), "lame");
    let (b, _) = mp3(1, 900, (4000, Some("Title"), 0), "lame");
    let (c, _) = mp3(1, 900, (50_000, Some("Another title"), 3), "lame");
    let mut e = a.clone();
    e[FRAME * 450 + 100] ^= 1; // one audio byte, in the middle
    for (n, f) in [("a", &a), ("b", &b), ("c", &c), ("e", &e)] {
        std::fs::write(d.join(format!("{n}.mp3")), f).unwrap();
    }
    let (qa, ha, pa) = ids(&d.join("a.mp3"));
    let (qb, hb, pb) = ids(&d.join("b.mp3"));
    let (qc, hc, _) = ids(&d.join("c.mp3"));
    let (qe, he, _) = ids(&d.join("e.mp3"));
    assert_eq!(pa.len(), audio.len() as u64);
    assert_eq!(pb.len(), audio.len() as u64, "ID3v2 and ID3v1 are outside the payload");
    assert_eq!((qa, ha), (qb, hb));
    assert_eq!((qa, ha), (qc, hc), "a bigger ID3v2, ID3v1 and APEv2 too");
    assert_ne!(ha, he, "one audio byte changes the audio hash");
    assert_ne!(qa, qe, "the middle sample sees it too");
    assert_eq!(*blake3::hash(&audio).as_bytes(), ha, "the payload is exactly the audio frames");
}

#[test]
fn quick_id_is_a_candidate_not_proof() {
    let d = dir("quick");
    let (a, _) = mp3(2, 2000, (0, None, 0), "plain");
    let mut b = a.clone();
    b[FRAME * 500 + 50] ^= 1; // a quarter of the way in: outside the three samples
    std::fs::write(d.join("a.mp3"), &a).unwrap();
    std::fs::write(d.join("b.mp3"), &b).unwrap();
    let (qa, ha, _) = ids(&d.join("a.mp3"));
    let (qb, hb, _) = ids(&d.join("b.mp3"));
    assert_eq!(qa, qb, "level 1 cannot see a change between its samples");
    assert_ne!(ha, hb, "level 2 does: the proof");
}

#[test]
fn mp3_classes() {
    let d = dir("class");
    for (info, want, crc) in [("lame", 'b', true), ("badcrc", 'c', false), ("lavc", 'c', true), ("plain", 'a', false)] {
        let (f, _) = mp3(3, 20, (1000, None, 0), info);
        let p = d.join(format!("{info}.mp3"));
        std::fs::write(&p, f).unwrap();
        let pl = payload(&p).unwrap();
        assert_eq!(pl.mp3_class, Some(want), "{info}");
        if info != "plain" {
            let l = pl.lame.unwrap();
            assert_eq!((l.delay, l.padding, l.crc_ok, l.lavc), (576, 1234, crc, info == "lavc"), "{info}");
        }
    }
}

#[test]
fn flac_metadata_edits_keep_the_identity_and_its_md5_is_read() {
    let d = dir("flac");
    let audio = noise(500_000, 4);
    let md5 = [7u8; 16];
    std::fs::write(d.join("a.flac"), flac(&audio, 100, md5)).unwrap();
    std::fs::write(d.join("b.flac"), flac(&audio, 30_000, md5)).unwrap();
    let mut with_v1 = flac(&audio, 100, md5);
    with_v1.extend(id3v1("x"));
    std::fs::write(d.join("c.flac"), with_v1).unwrap();
    std::fs::write(d.join("z.flac"), flac(&audio, 100, [0; 16])).unwrap();
    let (qa, ha, pa) = ids(&d.join("a.flac"));
    let (qb, hb, _) = ids(&d.join("b.flac"));
    let (qc, hc, _) = ids(&d.join("c.flac"));
    assert_eq!((qa, ha), (qb, hb));
    assert_eq!((qa, ha), (qc, hc));
    assert_eq!(pa.pcm_md5, Some(md5));
    assert_eq!(payload(&d.join("z.flac")).unwrap().pcm_md5, None, "an unset MD5 is not kept");
}

#[test]
fn wav_and_aiff_keep_the_identity_across_info_chunks() {
    let d = dir("wav");
    let audio = noise(300_001, 5); // odd: the chunk is padded
    std::fs::write(d.join("a.wav"), wav(&audio, 0, 0)).unwrap();
    std::fs::write(d.join("b.wav"), wav(&audio, 2000, 777)).unwrap();
    let (qa, ha, pa) = ids(&d.join("a.wav"));
    let (qb, hb, _) = ids(&d.join("b.wav"));
    assert_eq!((qa, ha), (qb, hb));
    assert_eq!(pa.len(), audio.len() as u64);
    std::fs::write(d.join("a.aiff"), aiff(&audio, "")).unwrap();
    std::fs::write(d.join("b.aiff"), aiff(&audio, "A longer name")).unwrap();
    let (qa2, ha2, pa2) = ids(&d.join("a.aiff"));
    let (qb2, hb2, _) = ids(&d.join("b.aiff"));
    assert_eq!((qa2, ha2), (qb2, hb2));
    assert_eq!(pa2.len(), audio.len() as u64);
    assert_eq!(ha, ha2, "the same sample bytes: the same audio hash in WAV and AIFF");
}

#[test]
fn m4a_keeps_the_identity_across_metadata_and_handles_large_and_several_mdat() {
    let d = dir("m4a");
    let (x, y) = (noise(200_000, 6), noise(150_000, 7));
    std::fs::write(d.join("a.m4a"), m4a(&[&x], 100, false)).unwrap();
    std::fs::write(d.join("b.m4a"), m4a(&[&x], 40_000, true)).unwrap();
    std::fs::write(d.join("c.m4a"), m4a(&[&x, &y], 100, false)).unwrap();
    let (qa, ha, _) = ids(&d.join("a.m4a"));
    let (qb, hb, _) = ids(&d.join("b.m4a"));
    let (_, hc, pc) = ids(&d.join("c.m4a"));
    assert_eq!((qa, ha), (qb, hb), "bigger udta and a 64-bit mdat size");
    assert_eq!(pc.ranges.len(), 2);
    let mut both = x.clone();
    both.extend(&y);
    assert_eq!(hc, *blake3::hash(&both).as_bytes(), "several mdat boxes are hashed in order");
}

#[test]
fn the_background_hasher_continues_where_it_stopped() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    let d = dir("hasher");
    let files: Vec<PathBuf> = (0..6)
        .map(|i| {
            let p = d.join(format!("s{i}.wav"));
            std::fs::write(&p, wav(&noise(200_000 + i, i as u64), 0, 0)).unwrap();
            p
        })
        .collect();
    let mut list = files.clone();
    list.push(d.join("not-there.wav"));
    list.push(d.join("readme.txt"));
    std::fs::write(d.join("readme.txt"), "x").unwrap();
    let j = d.join("journal.tsv");
    // a first run stopped after three files
    let stop = Arc::new(AtomicBool::new(false));
    let prog = Arc::new(hasher::Progress::default());
    let (did, _) = hasher::run(&files[..3], &j, stop.clone(), prog.clone());
    assert_eq!(did.len(), 3);
    // a line cut short by a crash is ignored
    std::fs::OpenOptions::new().append(true).open(&j).unwrap().write_all(b"abc\t12").unwrap();
    let (did, bad) = hasher::run(&list, &j, stop.clone(), prog.clone());
    assert_eq!(did.iter().map(|x| x.path.clone()).collect::<Vec<_>>(), files[3..].to_vec(), "only the rest");
    assert_eq!(bad.len(), 2, "missing and not audio: {bad:?}");
    assert_eq!(prog.files_done.load(std::sync::atomic::Ordering::Relaxed), 6);
    // nothing left to do; a changed file is hashed again
    assert!(hasher::run(&files, &j, stop.clone(), prog.clone()).0.is_empty());
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&files[1], wav(&noise(200_001, 99), 0, 0)).unwrap();
    let (did, _) = hasher::run(&files, &j, stop.clone(), prog.clone());
    assert_eq!(did.len(), 1);
    assert_eq!(did[0].path, files[1]);
    // a stop flag set before the run: nothing is done
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    std::fs::write(&files[2], wav(&noise(5, 1), 0, 0)).unwrap();
    assert!(hasher::run(&files, &j, stop, prog).0.is_empty());
}

use std::io::Write as _;

#[test]
fn the_stat_watcher_sees_unchanged_changed_and_missing() {
    let d = dir("watch");
    let (a, b, c) = (d.join("a.wav"), d.join("b.wav"), d.join("c.wav"));
    for p in [&a, &b, &c] {
        std::fs::write(p, wav(&noise(1000, 1), 0, 0)).unwrap();
    }
    let known: Vec<(PathBuf, u64, i128)> = [&a, &b, &c].iter().map(|p| {
        let (s, t) = stat_key(p).unwrap();
        ((*p).clone(), s, t)
    }).collect();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&b, wav(&noise(1001, 2), 0, 0)).unwrap();
    std::fs::remove_file(&c).unwrap();
    let v = watch::check(&known);
    assert_eq!(v[0], watch::Seen::Unchanged);
    assert!(matches!(v[1], watch::Seen::Changed { .. }));
    assert_eq!(v[2], watch::Seen::Missing);
}

#[test]
fn files_that_are_not_what_they_say_are_refused() {
    let d = dir("bad");
    std::fs::write(d.join("x.flac"), b"not flac at all").unwrap();
    std::fs::write(d.join("x.wav"), b"RIFF\x04\x00\x00\x00WAVE").unwrap();
    std::fs::write(d.join("x.m4a"), [0u8, 0, 0, 4, b'b', b'a', b'd', b'!']).unwrap();
    for f in ["x.flac", "x.wav", "x.m4a"] {
        assert!(matches!(payload(&d.join(f)), Err(IdError::Bad(_))), "{f}");
    }
    assert!(matches!(payload(&d.join("x.txt")), Err(IdError::Unknown)));
}
