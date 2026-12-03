//! rc.40: Native Instruments' Stems files (`name.stem.mp4`), read only.
//!
//! A Stems file is an MP4 (ISO base media file) with five AAC audio tracks: the first is the
//! stereo master mix (what any player plays, and what a Track Deck plays here), the next four the
//! four stems. Their names and colours are in a `stem` box under `moov/udta`, as JSON:
//! `{"stems":[{"name":"Drums","color":"#FD4A4A"},..], "mastering_dsp":{..}}` (NI's open
//! specification). The stems are taken in the file's order with the file's names and colours;
//! a file without them gets DRUMS / BASS / OTHER / VOCALS and the stem colours of stems made here.
//!
//! The song loads as any other (track.rs decodes the first audio track); loaded as stem, its four
//! stems are decoded here, off the user interface's thread, and go onto the deck as its stems
//! (app.rs `start_stem_load`), with no separation. rc.40: the JSON's `mastering_dsp` (a
//! compressor and a limiter) is read too, and the Stem Deck puts the stems' sum through it
//! (stemdeck.rs `StemMaster`), as the file's master mix was made. Nothing is ever written to the
//! file or next to it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use eframe::egui::Color32;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::TrackType;

use crate::stemdeck::{CompParams, LimParams, MasterParams, StemLabel, Stems, default_labels};
use crate::track::Track;

/// The most a stem may differ in length from the master mix and still be padded or cut to it
/// (AAC tracks may end on different packets: 1024 frames each). More is another edit: refused.
pub const MAX_LENGTH_DIFF_S: f64 = 0.1;

/// The biggest `moov` box read (a 10-minute Stems file's is about 1 MB: its sample tables).
const MAX_MOOV: u64 = 64 << 20;

// ---------------------------------------------------------------- boxes

/// The boxes in `buf` one after another: (type, contents). A box whose size runs past the end is
/// cut to it; a size of 0 runs to the end (the last box).
pub fn boxes(buf: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let b = buf.get(at..)?;
        if b.len() < 8 {
            return None;
        }
        let size32 = u32::from_be_bytes(b[0..4].try_into().ok()?) as u64;
        let kind: [u8; 4] = b[4..8].try_into().ok()?;
        let (head, size) = match size32 {
            0 => (8u64, b.len() as u64),
            1 => (16, u64::from_be_bytes(b.get(8..16)?.try_into().ok()?)),
            n => (8, n),
        };
        if size < head {
            return None;
        }
        let end = size.min(b.len() as u64) as usize;
        at += end;
        Some((kind, b.get(head as usize..end)?))
    })
}

/// The contents of the box at `path` (each a child of the one before) in `buf`.
pub fn child<'a>(buf: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    let (first, rest) = path.split_first()?;
    let (_, inner) = boxes(buf).find(|(k, _)| k == *first)?;
    if rest.is_empty() { Some(inner) } else { child(inner, rest) }
}

/// The `moov` box's contents, read from the file without reading the rest (the audio): the
/// top-level boxes are walked by their sizes.
pub fn read_moov(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let mut at = 0u64;
    while at + 8 <= len {
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).map_err(|e| e.to_string())?;
        let size32 = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let (head, size) = match size32 {
            0 => (8, len - at),
            1 => {
                f.read_exact(&mut h[8..16]).map_err(|e| e.to_string())?;
                (16, u64::from_be_bytes(h[8..16].try_into().unwrap()))
            }
            n => (8, n),
        };
        if size < head {
            return Err("damaged file (a box of no size)".into());
        }
        if &h[4..8] == b"moov" {
            let n = (size - head).min(len - at - head);
            if n > MAX_MOOV {
                return Err("the file's moov box is too big".into());
            }
            let mut buf = vec![0u8; n as usize];
            f.read_exact(&mut buf).map_err(|e| e.to_string())?;
            return Ok(buf);
        }
        at += size;
    }
    Err("no moov box (not an MP4 file?)".into())
}

/// The JSON in a `moov` box's `udta/stem` box.
pub fn stem_json(moov: &[u8]) -> Option<String> {
    let b = child(moov, &[b"udta", b"stem"])?;
    // the JSON itself; anything before its first brace (a full box's version and flags) is not
    let start = b.iter().position(|&c| c == b'{')?;
    let end = b.iter().rposition(|&c| c == b'}')?;
    (end > start).then(|| String::from_utf8_lossy(&b[start..=end]).into_owned())
}

// ---------------------------------------------------------------- the metadata

/// The four stems' names and colours from the file's JSON: None for a stem the file does not
/// name or colour (or for all of them, when the JSON cannot be read).
pub fn parse_labels(json: &str) -> [(Option<String>, Option<Color32>); 4] {
    let mut out: [(Option<String>, Option<Color32>); 4] = Default::default();
    let Some(J::Obj(top)) = Parser { s: json.as_bytes(), at: 0 }.value() else { return out };
    let Some((_, J::Arr(stems))) = top.iter().find(|(k, _)| k == "stems") else { return out };
    for (k, st) in stems.iter().take(4).enumerate() {
        let J::Obj(f) = st else { continue };
        let get = |key: &str| f.iter().find(|(k, _)| k == key).and_then(|(_, v)| if let J::Str(s) = v { Some(s.clone()) } else { None });
        out[k].0 = get("name").map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        out[k].1 = get("color").and_then(|c| hex_color(&c));
    }
    out
}

/// "#RRGGBB" (or "#RRGGBBAA", the alpha left out).
pub fn hex_color(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if !(h.len() == 6 || h.len() == 8) || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(Color32::from_rgb(b(0)?, b(2)?, b(4)?))
}

/// The labels to show: the file's, each falling back to the stems-made-here default.
pub fn labels(parsed: &[(Option<String>, Option<Color32>); 4]) -> [StemLabel; 4] {
    let mut d = default_labels();
    for (k, (n, c)) in parsed.iter().enumerate() {
        if let Some(n) = n {
            d[k].name = n.clone();
        }
        if let Some(c) = c {
            d[k].color = *c;
        }
    }
    d
}

/// rc.40: the file's mastering (`mastering_dsp`: compressor and limiter), each value the file
/// leaves out taken from `CompParams` / `LimParams::default()`. None when the JSON has no
/// `mastering_dsp` (the stems' sum then plays as it is).
pub fn parse_mastering(json: &str) -> Option<MasterParams> {
    let Some(J::Obj(top)) = Parser { s: json.as_bytes(), at: 0 }.value() else { return None };
    let (_, J::Obj(dsp)) = top.iter().find(|(k, _)| k == "mastering_dsp")? else { return None };
    let section = |name: &str| -> Option<&Vec<(String, J)>> {
        dsp.iter().find(|(k, _)| k == name).and_then(|(_, v)| if let J::Obj(o) = v { Some(o) } else { None })
    };
    let num = |o: Option<&Vec<(String, J)>>, key: &str, d: f32| -> f32 {
        o.and_then(|o| o.iter().find(|(k, _)| k == key)).and_then(|(_, v)| if let J::Num(n) = v { Some(*n as f32) } else { None }).filter(|v| v.is_finite()).unwrap_or(d)
    };
    let on = |o: Option<&Vec<(String, J)>>, d: bool| -> bool {
        o.and_then(|o| o.iter().find(|(k, _)| k == "enabled")).and_then(|(_, v)| if let J::Bool(b) = v { Some(*b) } else { None }).unwrap_or(d)
    };
    let (c, l) = (section("compressor"), section("limiter"));
    let (dc, dl) = (CompParams::default(), LimParams::default());
    Some(MasterParams {
        comp: CompParams {
            enabled: on(c, dc.enabled),
            ratio: num(c, "ratio", dc.ratio).max(1.0),
            threshold_db: num(c, "threshold", dc.threshold_db),
            attack_s: num(c, "attack", dc.attack_s).max(0.0),
            release_s: num(c, "release", dc.release_s).max(0.0),
            input_gain_db: num(c, "input_gain", dc.input_gain_db),
            output_gain_db: num(c, "output_gain", dc.output_gain_db),
            hp_cutoff_hz: num(c, "hp_cutoff", dc.hp_cutoff_hz).max(1.0),
            dry_wet: (num(c, "dry_wet", dc.dry_wet * 100.0) / 100.0).clamp(0.0, 1.0),
        },
        lim: LimParams {
            enabled: on(l, dl.enabled),
            threshold_db: num(l, "threshold", dl.threshold_db),
            ceiling_db: num(l, "ceiling", dl.ceiling_db).min(0.0),
            release_s: num(l, "release", dl.release_s).max(0.0),
        },
    })
}

/// "compressor 3:1 at -7.7 dB, ... limiter -7.2 dB to -0.35 dB" for the health log.
pub fn describe_mastering(m: &Option<MasterParams>) -> String {
    let Some(m) = m else { return "the file has no mastering".into() };
    let c = &m.comp;
    let comp = if c.enabled {
        format!("compressor {:.1}:1 at {:.1} dB (attack {:.0} ms, release {:.0} ms, in {:+.1} dB, out {:+.1} dB, side chain above {:.0} Hz, {:.0} % wet)", c.ratio, c.threshold_db, c.attack_s * 1e3, c.release_s * 1e3, c.input_gain_db, c.output_gain_db, c.hp_cutoff_hz, c.dry_wet * 100.0)
    } else {
        "compressor off".into()
    };
    let l = &m.lim;
    let lim = if l.enabled { format!("limiter {:.1} dB to a {:.2} dB ceiling (release {:.1} ms)", l.threshold_db, l.ceiling_db, l.release_s * 1e3) } else { "limiter off".into() };
    format!("the file's mastering is applied: {comp}, {lim}")
}

/// The file's stem labels (defaults where it says nothing).
#[cfg(test)]
pub fn read_labels(path: &Path) -> [StemLabel; 4] {
    let parsed = read_moov(path).ok().and_then(|m| stem_json(&m)).map(|j| parse_labels(&j)).unwrap_or_default();
    labels(&parsed)
}

/// A small JSON reader (objects, arrays, strings, numbers, true / false / null): enough for the
/// stem box, with no crate for it.
#[derive(Debug, PartialEq)]
enum J {
    Obj(Vec<(String, J)>),
    Arr(Vec<J>),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.s.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn value(&mut self) -> Option<J> {
        self.ws();
        match *self.s.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut v = Vec::new();
                if self.eat(b'}') {
                    return Some(J::Obj(v));
                }
                loop {
                    self.ws();
                    let J::Str(k) = self.string()? else { return None };
                    if !self.eat(b':') {
                        return None;
                    }
                    v.push((k, self.value()?));
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b'}').then_some(J::Obj(v));
                }
            }
            b'[' => {
                self.at += 1;
                let mut v = Vec::new();
                if self.eat(b']') {
                    return Some(J::Arr(v));
                }
                loop {
                    v.push(self.value()?);
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b']').then_some(J::Arr(v));
                }
            }
            b'"' => self.string(),
            b't' => self.word("true", J::Bool(true)),
            b'f' => self.word("false", J::Bool(false)),
            b'n' => self.word("null", J::Null),
            _ => {
                let start = self.at;
                while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.at += 1;
                }
                std::str::from_utf8(&self.s[start..self.at]).ok()?.parse().ok().map(J::Num)
            }
        }
    }
    fn word(&mut self, w: &str, v: J) -> Option<J> {
        if self.s[self.at..].starts_with(w.as_bytes()) {
            self.at += w.len();
            Some(v)
        } else {
            None
        }
    }
    fn string(&mut self) -> Option<J> {
        if self.s.get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.s.get(self.at)?;
            self.at += 1;
            match c {
                b'"' => return Some(J::Str(String::from_utf8_lossy(&out).into_owned())),
                b'\\' => {
                    let e = *self.s.get(self.at)?;
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' | b'f' => {}
                        b'u' => {
                            let hex = std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
                            self.at += 4;
                            let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?).unwrap_or('?');
                            out.extend_from_slice(ch.to_string().as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
    }
}

// ---------------------------------------------------------------- the audio

/// Which tracks are which: the master mix is the first audio track, the stems the next four
/// (by the order of the file's tracks). None when there are fewer than five.
pub fn pick_tracks(audio_ids: &[u32]) -> Option<(u32, [u32; 4])> {
    if audio_ids.len() < 5 {
        return None;
    }
    Some((audio_ids[0], [audio_ids[1], audio_ids[2], audio_ids[3], audio_ids[4]]))
}

/// The four stems decoded (interleaved stereo each) with their rates, and the master's track id
/// (the one track.rs decodes as the song: checked to be the first).
pub fn decode_stems(path: &Path) -> Result<([(u32, Vec<f32>); 4], u32), String> {
    let mut format = crate::track::open(path)?;
    let audio: Vec<u32> = format.tracks().iter().filter(|t| t.codec_params.as_ref().is_some_and(|c| c.audio().is_some())).map(|t| t.id).collect();
    let (master, ids) = pick_tracks(&audio).ok_or_else(|| format!("not a Stems file: {} audio track(s), a Stems file has 5", audio.len()))?;
    if format.default_track(TrackType::Audio).map(|t| t.id) != Some(master) {
        return Err("the file's first audio track is not the one played as the song".into());
    }
    let mut decs = Vec::with_capacity(4);
    let mut out: [(u32, Vec<f32>); 4] = Default::default();
    for (k, id) in ids.iter().enumerate() {
        let t = format.tracks().iter().find(|t| t.id == *id).ok_or("a stem track went missing")?;
        let params = t.codec_params.as_ref().and_then(|c| c.audio()).ok_or("a stem track has no audio")?.clone();
        out[k].0 = params.sample_rate.unwrap_or(44100);
        let room = t.num_frames.unwrap_or(0).min(out[k].0 as u64 * 3 * 3600) as usize;
        out[k].1.reserve(room * 2 + 8192);
        // gapless, as track.rs decodes the master (`Timeline::Traktor` is gapless for AAC)
        decs.push(symphonia::default::get_codecs().make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true)).map_err(|e| e.to_string())?);
    }
    let mut tmp: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) | Err(_) => break,
        };
        let Some(k) = ids.iter().position(|&id| id == packet.track_id) else { continue };
        match decs[k].decode(&packet) {
            Ok(buf) => {
                let ch = buf.spec().channels().count().max(1);
                out[k].0 = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    out[k].1.push(f[0]);
                    out[k].1.push(if ch > 1 { f[1] } else { f[0] });
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if out.iter().any(|(_, d)| d.is_empty()) {
        return Err("a stem decoded to nothing".into());
    }
    Ok((out, master))
}

/// A stem made to fit the song: resampled (linearly) to the song's rate if it has another, then
/// padded with silence or cut to the song's frames. Refused when it is longer or shorter by more
/// than `MAX_LENGTH_DIFF_S`.
pub fn fit(sr: u32, x: Vec<f32>, song_sr: u32, frames: usize) -> Result<Vec<f32>, String> {
    let mut x = if sr == song_sr || sr == 0 {
        x
    } else {
        let n_in = x.len() / 2;
        let n_out = (n_in as f64 * song_sr as f64 / sr as f64).round() as usize;
        let step = sr as f64 / song_sr as f64;
        let mut y = Vec::with_capacity(n_out * 2);
        for i in 0..n_out {
            let p = i as f64 * step;
            let (a, t) = (p.floor() as usize, (p - p.floor()) as f32);
            for c in 0..2 {
                let s0 = x.get(2 * a + c).copied().unwrap_or(0.0);
                let s1 = x.get(2 * (a + 1) + c).copied().unwrap_or(s0);
                y.push(s0 + (s1 - s0) * t);
            }
        }
        y
    };
    let have = x.len() / 2;
    let diff = have.abs_diff(frames) as f64 / song_sr.max(1) as f64;
    if diff > MAX_LENGTH_DIFF_S {
        return Err(format!("a stem is {have} frames long and the mix {frames}: not the same edit"));
    }
    x.resize(frames * 2, 0.0);
    Ok(x)
}

/// What `load` found, for the health log.
pub struct Loaded {
    pub stems: Stems,
    pub labels: [StemLabel; 4],
    /// The stems' rates and lengths as decoded, before they were fitted to the song.
    pub decoded: [(u32, usize); 4],
    /// rc.40: the file's mastering, which the stems' sum goes through on the Stem Deck.
    pub mastering: Option<MasterParams>,
}

/// The song's four stems from its Stems file, fitted to the song as decoded (`song`, the master
/// mix) and checked to line up with it (stemdeck.rs `aligned`), with the file's mastering. Off
/// the user interface's thread.
pub fn load(path: &Path, song: &Track) -> Result<Loaded, String> {
    let json = read_moov(path).ok().and_then(|m| stem_json(&m));
    let labels = labels(&json.as_deref().map(parse_labels).unwrap_or_default());
    let mastering = json.as_deref().and_then(parse_mastering);
    let (parts, _) = decode_stems(path)?;
    let decoded = std::array::from_fn(|k| (parts[k].0, parts[k].1.len() / 2));
    let mut data: [Vec<f32>; 4] = Default::default();
    for (k, (sr, x)) in parts.into_iter().enumerate() {
        data[k] = fit(sr, x, song.sr, song.frames)?;
    }
    crate::stemdeck::aligned(&song.data, song.sr, &data)?;
    Ok(Loaded { stems: crate::stemdeck::stems_mastered(song, data, &labels, mastering), labels, decoded, mastering })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box: size, type, contents.
    fn bx(kind: &[u8; 4], inner: &[u8]) -> Vec<u8> {
        let mut v = ((inner.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(inner);
        v
    }

    const JSON: &str = r##"{"mastering_dsp":{"compressor":{"enabled":true,"ratio":3.0}},"version":1,"stems":[{"color":"#FD4A4A","name":"Drums"},{"color":"#FFA56D","name":"Bass"},{"color":"#00E8E8","name":"Synth \u0026 Keys"},{"color":"#A16BFF","name":"Vox"}]}"##;

    #[test]
    fn the_box_walker_finds_the_stem_json_under_moov_udta() {
        // moov holds an mvhd, a trak and a udta with a meta box and the stem box
        let moov_inner = [bx(b"mvhd", &[0u8; 100]), bx(b"trak", &bx(b"tkhd", &[1u8; 84])), bx(b"udta", &[bx(b"meta", &[0u8; 12]), bx(b"stem", JSON.as_bytes())].concat())].concat();
        let file = [bx(b"ftyp", b"M4A mp42isom"), bx(b"mdat", &[7u8; 5000]), bx(b"moov", &moov_inner)].concat();
        let moov = child(&file, &[b"moov"]).unwrap();
        assert_eq!(moov, &moov_inner[..]);
        assert_eq!(stem_json(moov).as_deref(), Some(JSON));
        // read from a file: only the moov comes back (written to the temp folder, never the music)
        let p = std::env::temp_dir().join(format!("hv-nistem-{}.stem.mp4", std::process::id()));
        std::fs::write(&p, &file).unwrap();
        let read = read_moov(&p);
        let labels = read_labels(&p);
        let _ = std::fs::remove_file(&p);
        assert_eq!(read.unwrap(), moov_inner);
        assert_eq!(labels[2].name, "Synth & Keys");
        // a 64-bit box size (size 1) and a last box of size 0 (to the end)
        let mut big = 1u32.to_be_bytes().to_vec();
        big.extend_from_slice(b"free");
        big.extend_from_slice(&(16u64 + 4).to_be_bytes());
        big.extend_from_slice(&[0u8; 4]);
        let mut last = 0u32.to_be_bytes().to_vec();
        last.extend_from_slice(b"moov");
        last.extend_from_slice(&bx(b"udta", &bx(b"stem", b"{}")));
        let kinds: Vec<[u8; 4]> = boxes(&[big, last].concat()).map(|(k, _)| k).collect();
        assert_eq!(kinds, vec![*b"free", *b"moov"]);
        // no udta, or a damaged box: nothing, and no panic
        assert_eq!(stem_json(&bx(b"mvhd", &[0; 10])), None);
        assert_eq!(boxes(&[0, 0, 0, 3, b'a', b'b', b'c', b'd']).count(), 0);
        assert_eq!(boxes(&[0, 0, 0xff, 0xff, b'a', b'b', b'c', b'd', 1, 2]).count(), 1, "cut to the end");
    }

    #[test]
    fn stem_names_and_colours_come_from_the_file_and_fall_back_per_stem() {
        let p = parse_labels(JSON);
        assert_eq!(p[0], (Some("Drums".into()), Some(Color32::from_rgb(0xFD, 0x4A, 0x4A))));
        assert_eq!(p[3].0.as_deref(), Some("Vox"));
        let l = labels(&p);
        assert_eq!((l[1].name.as_str(), l[1].color), ("Bass", Color32::from_rgb(0xFF, 0xA5, 0x6D)));
        // a stem without a name, a colour that is not one, a missing fourth stem
        let part = parse_labels(r##"{"stems":[{"color":"#112233"},{"name":"  ","color":"red"},{"name":"Keys","color":"#AABBCCDD"}]}"##);
        let l = labels(&part);
        let d = default_labels();
        assert_eq!((l[0].name.as_str(), l[0].color), ("DRUMS", Color32::from_rgb(0x11, 0x22, 0x33)));
        assert_eq!(l[1], d[1], "a blank name and a word for a colour: the defaults");
        assert_eq!((l[2].name.as_str(), l[2].color), ("Keys", Color32::from_rgb(0xAA, 0xBB, 0xCC)));
        assert_eq!(l[3], d[3]);
        // no metadata at all, or JSON that is not
        assert_eq!(labels(&parse_labels("")), d);
        assert_eq!(labels(&parse_labels("{\"stems\": [ {\"name\": ")), d);
        assert_eq!(labels(&parse_labels("[1,2]")), d);
        assert_eq!(d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["DRUMS", "BASS", "OTHER", "VOCALS"]);
        assert_eq!(d[0].color, crate::stemdeck::STEM_COLORS[0]);
    }

    #[test]
    fn the_master_is_the_first_audio_track_and_the_stems_the_next_four() {
        assert_eq!(pick_tracks(&[1, 2, 3, 4, 5]), Some((1, [2, 3, 4, 5])));
        // ids as the reader numbers them, in the file's order (not sorted)
        assert_eq!(pick_tracks(&[7, 3, 9, 1, 4, 11]), Some((7, [3, 9, 1, 4])));
        assert_eq!(pick_tracks(&[1, 2, 3, 4]), None, "an ordinary MP4 or a damaged Stems file");
        assert_eq!(pick_tracks(&[]), None);
    }

    #[test]
    fn the_file_s_mastering_is_read_with_defaults_for_what_it_leaves_out() {
        // rc.40: AA_ArtificialIntelligence's values, as its stem box has them
        let aa = r#"{"mastering_dsp": {"compressor": {"ratio": 3, "output_gain": -2.140000104904175, "enabled": true, "threshold": -7.6953125, "attack": 0.003000000026077032, "input_gain": 2.180000066757202, "release": 0.300000011920929, "hp_cutoff": 175, "dry_wet": 100}, "limiter": {"release": 0.001000000047497451, "threshold": -7.2216796875, "ceiling": -0.3499999940395355, "enabled": true}}, "version": 1, "stems": []}"#;
        let m = parse_mastering(aa).unwrap();
        let c = m.comp;
        assert!(c.enabled && c.ratio == 3.0 && (c.threshold_db + 7.6953125).abs() < 1e-6);
        assert!((c.attack_s - 0.003).abs() < 1e-7 && (c.release_s - 0.3).abs() < 1e-7);
        assert!((c.input_gain_db - 2.18).abs() < 1e-5 && (c.output_gain_db + 2.14).abs() < 1e-5);
        assert_eq!((c.hp_cutoff_hz, c.dry_wet), (175.0, 1.0));
        assert!(m.lim.enabled && (m.lim.threshold_db + 7.2216797).abs() < 1e-5 && (m.lim.ceiling_db + 0.35).abs() < 1e-6 && (m.lim.release_s - 0.001).abs() < 1e-7);
        assert!(describe_mastering(&Some(m)).contains("compressor 3.0:1 at -7.7 dB"));
        // values left out: the defaults; a limiter section missing: off
        let part = parse_mastering(r#"{"mastering_dsp": {"compressor": {"enabled": true, "ratio": 4, "dry_wet": 50}}}"#).unwrap();
        let d = CompParams::default();
        assert_eq!(part.comp, CompParams { enabled: true, ratio: 4.0, dry_wet: 0.5, ..d });
        assert_eq!(part.lim, LimParams::default());
        assert!(!LimParams::default().enabled && !d.enabled);
        // values that cannot be one are kept in range
        let odd = parse_mastering(r#"{"mastering_dsp": {"compressor": {"ratio": 0.2, "dry_wet": 250, "threshold": "x"}, "limiter": {"enabled": true, "ceiling": 3}}}"#).unwrap();
        assert_eq!((odd.comp.ratio, odd.comp.dry_wet, odd.comp.threshold_db), (1.0, 1.0, d.threshold_db));
        assert_eq!(odd.lim.ceiling_db, 0.0, "never above full scale");
        // no mastering_dsp, or no JSON: none (the stems play as they are)
        assert_eq!(parse_mastering(r#"{"stems": []}"#), None);
        assert_eq!(parse_mastering("{"), None);
        assert_eq!(describe_mastering(&None), "the file has no mastering");
    }

    #[test]
    fn stems_are_fitted_to_the_mix_or_refused() {
        let x: Vec<f32> = (0..2000).map(|i| i as f32).collect(); // 1000 frames
        let pad = fit(44100, x.clone(), 44100, 1024).unwrap();
        assert_eq!(pad.len(), 2048);
        assert_eq!((pad[1999], pad[2000], pad[2047]), (1999.0, 0.0, 0.0));
        assert_eq!(fit(44100, x.clone(), 44100, 990).unwrap().len(), 1980);
        // 48 kHz to 44.1 kHz: resampled to the song's length
        let one_s: Vec<f32> = vec![0.25; 2 * 48000];
        let r = fit(48000, one_s, 44100, 44100).unwrap();
        assert_eq!(r.len(), 2 * 44100);
        assert!(r[..2 * 44000].iter().all(|v| (*v - 0.25).abs() < 1e-6));
        // a second too long: another edit
        let e = fit(44100, vec![0.0; 2 * 2 * 44100], 44100, 44100).unwrap_err();
        assert!(e.contains("not the same edit"), "{e}");
    }

    /// The real NI sample files, when they are on this computer (C:\HvCapture\stems-samples, read
    /// only): the five tracks decode at one rate and length, the names and colours are read, and
    /// the stems add up to the mix (their correlation is printed).
    #[test]
    fn a_real_stems_file_loads_its_mix_and_four_stems() {
        let dir = Path::new(r"C:\HvCapture\stems-samples");
        let file = dir.join("AA_ArtificialIntelligence.stem.mp4");
        if !file.exists() {
            eprintln!("no NI sample files here: skipped");
            return;
        }
        let fmt = crate::track::open(&file).unwrap();
        let audio: Vec<u32> = fmt.tracks().iter().filter(|t| t.codec_params.as_ref().is_some_and(|c| c.audio().is_some())).map(|t| t.id).collect();
        drop(fmt);
        eprintln!("{}: {} audio tracks {:?}", file.display(), audio.len(), audio);
        assert_eq!(audio.len(), 5);
        let json = read_moov(&file).ok().and_then(|m| stem_json(&m));
        eprintln!("stem box: {}", json.as_deref().unwrap_or("(none)"));
        let labels = read_labels(&file);
        for l in &labels {
            eprintln!("  stem {:?} colour #{:02X}{:02X}{:02X}", l.name, l.color.r(), l.color.g(), l.color.b());
        }
        assert!(json.is_some(), "NI's files carry the stem box");
        let d = crate::track::decode_file(&file, crate::track::Timeline::Traktor).unwrap();
        let frames = d.data.len() / 2;
        let (parts, master) = decode_stems(&file).unwrap();
        eprintln!("master: track {master}, {} Hz, {frames} frames", d.sr);
        for (k, (sr, x)) in parts.iter().enumerate() {
            eprintln!("  stem {} ({}): {sr} Hz, {} frames ({:+} against the mix)", k + 1, labels[k].name, x.len() / 2, x.len() as i64 / 2 - frames as i64);
            assert_eq!(*sr, d.sr);
            assert!(((x.len() / 2) as f64 - frames as f64).abs() / d.sr as f64 <= MAX_LENGTH_DIFF_S);
        }
        // the stems' sum against the mix
        let n = frames.min(parts.iter().map(|p| p.1.len() / 2).min().unwrap());
        let (mut sxy, mut sxx, mut syy) = (0f64, 0f64, 0f64);
        for i in 0..n {
            for c in 0..2 {
                let x = d.data[2 * i + c] as f64;
                let y: f64 = parts.iter().map(|p| p.1[2 * i + c] as f64).sum();
                sxy += x * y;
                sxx += x * x;
                syy += y * y;
            }
        }
        let corr = sxy / (sxx * syy).sqrt();
        eprintln!("stems' sum against the mix: correlation {corr:.4}, level {:.2} dB", 10.0 * (syy / sxx).log10());
        assert!(corr > 0.8, "the stems add up to the mix: {corr}");
        // and through the app's own load: fitted, lined up, labelled
        let t = crate::track::analyse("t".into(), String::new(), d.sr, d.data);
        let l = load(&file, &t).unwrap();
        assert!(l.stems.iter().all(|s| s.sr == t.sr && s.frames == t.frames));
        assert_eq!(l.stems[0].name, labels[0].name);
        assert_eq!(l.labels, labels);
    }

    /// The stems' sum against the master track, without and with the file's mastering: (RMS
    /// level difference in dB, correlation) each. None when the file is not here.
    #[allow(clippy::type_complexity)]
    fn mastering_against_the_mix(file: &Path) -> Option<((f64, f64), (f64, f64), (f64, f64), Option<MasterParams>)> {
        if !file.exists() {
            return None;
        }
        let d = crate::track::decode_file(file, crate::track::Timeline::Traktor).unwrap();
        let frames = d.data.len() / 2;
        let m = read_moov(file).ok().and_then(|m| stem_json(&m)).and_then(|j| parse_mastering(&j));
        let (parts, _) = decode_stems(file).unwrap();
        let parts: Vec<Vec<f32>> = parts.into_iter().map(|(sr, x)| fit(sr, x, d.sr, frames).unwrap()).collect();
        let stats = |y: &dyn Fn(usize) -> f64| {
            let (mut sxy, mut sxx, mut syy) = (0f64, 0f64, 0f64);
            for i in 0..2 * frames {
                let (x, y) = (d.data[i] as f64, y(i));
                sxy += x * y;
                sxx += x * x;
                syy += y * y;
            }
            (10.0 * (syy / sxx).log10(), sxy / (sxx * syy).sqrt())
        };
        let sum: Vec<f32> = (0..2 * frames).map(|i| parts.iter().map(|p| p[i]).sum()).collect();
        let before = stats(&|i| sum[i] as f64);
        let through = |p: Option<MasterParams>| {
            let mut master = p.map(|p| crate::stemdeck::StemMaster::new(p, d.sr as f32));
            let mut out = vec![0f32; 2 * frames];
            for i in 0..frames {
                let x = [sum[2 * i], sum[2 * i + 1]];
                let g = master.as_mut().map_or(1.0, |m| m.gain(x));
                out[2 * i] = x[0] * g;
                out[2 * i + 1] = x[1] * g;
            }
            let peak = out.iter().fold(0f32, |a, v| a.max(v.abs()));
            if let Some(p) = p.filter(|p| p.lim.enabled) {
                assert!(peak <= 10f32.powf(p.lim.ceiling_db / 20.0) + 1e-6, "{}: the ceiling holds ({peak})", file.display());
            }
            stats(&|i| out[i] as f64)
        };
        let after = through(m);
        // what the file's fixed gains give with the compressor reducing nothing (ratio 1): the
        // most its parameters can raise the level
        let gains_only = through(m.map(|mut p| {
            p.comp.ratio = 1.0;
            p
        }));
        Some((before, after, gains_only, m))
    }

    /// rc.40: the Stem Deck's sum through the file's mastering comes close to the file's master
    /// track (NI sample files, when they are on this computer; read only).
    #[test]
    fn a_stems_file_s_mastering_brings_the_stems_to_the_master_s_level() {
        let dir = Path::new(r"C:\HvCapture\stems-samples");
        let files = ["AA_ArtificialIntelligence.stem.mp4", "CH_Talisman.stem.mp4", "MH_TheClouds.stem.mp4", "TP_Yezz.stem.mp4"];
        let mut aa = None;
        for f in files {
            let Some((b, a, g, m)) = mastering_against_the_mix(&dir.join(f)) else {
                eprintln!("{f}: not here, skipped");
                continue;
            };
            eprintln!("{f}: without mastering {:+.2} dB, correlation {:.4}; with it {:+.2} dB, correlation {:.4}; its gains alone (no compression) {:+.2} dB", b.0, b.1, a.0, a.1, g.0);
            eprintln!("  {}", describe_mastering(&m));
            // the mastering brings every file nearer its master, in level and in likeness
            assert!(a.0.abs() < b.0.abs() - 3.0 && a.1 > b.1, "{f}: {b:?} -> {a:?}");
            if f.starts_with("AA_") {
                aa = Some(a);
            }
        }
        // The 1 dB target is not reached with the parameters as the file writes them (rc.40
        // report): AA's stems end 1.8 dB under its master, and its fixed gains alone, with no
        // compression at all, leave it 1.6 dB under. What is missing is not in the file (an
        // automatic make-up gain, or another reading of the limiter's threshold, would be a
        // guess); asserted here is where it stands, so a change shows.
        if let Some(a) = aa {
            assert!(a.0.abs() < 2.5, "AA_ArtificialIntelligence near its master: {:+.2} dB", a.0);
            assert!(a.1 > 0.99, "and alike: {}", a.1);
        }
    }
}
