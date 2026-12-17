//! The Recordings catalogue (REC-008..011, REC-021/022): WAV/audio recordings in `<library>\Recordings` and DECKS `Recordings/`,
//! companion `.m3u`/`.txt` tracklists, streaming read-only overview waveform peaks, `.cue` sheet formatting, and 320 kbps MP3 export.
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub path: PathBuf,
    /// seconds since 1970 (the file's last write)
    pub when: u64,
    pub seconds: u64,
    /// "WAV 24-bit"
    pub format: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracklistEntry {
    pub time_secs: u64,
    pub time_text: String,
    pub title: String,
    pub artist: String,
    pub key: String,
    pub path: Option<String>,
}

/// The folder the recordings live in.
pub fn folder(library: &Path) -> PathBuf {
    library.join("Recordings")
}

/// Candidate recording folders: `<library>/Recordings`, plus `DECKS_RECORDINGS_DIR` (if set) or `%LOCALAPPDATA%\Combine\DECKS\Recordings` and `%LOCALAPPDATA%\Harvesta\Recordings`.
pub fn scan_folders(library: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![folder(library)];
    if let Some(p) = std::env::var_os("DECKS_RECORDINGS_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(p));
    } else if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let lp = PathBuf::from(local);
        dirs.push(lp.join("Combine").join("DECKS").join("Recordings"));
        dirs.push(lp.join("Harvesta").join("Recordings"));
    }
    dirs
}

/// All WAV files in `<library>\Recordings`, newest first. A missing folder is an empty list.
#[cfg_attr(not(test), allow(dead_code))]
pub fn scan(library: &Path) -> Vec<Rec> {
    scan_dir(&folder(library), false)
}

/// All recordings in `<library>\Recordings` and DECKS `Recordings/`, newest first, deduplicated by path.
pub fn scan_with_decks(library: &Path) -> Vec<Rec> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for dir in scan_folders(library) {
        for rec in scan_dir(&dir, true) {
            let key = rec.path.canonicalize().unwrap_or_else(|_| rec.path.clone()).to_string_lossy().to_lowercase();
            if seen.insert(key) {
                out.push(rec);
            }
        }
    }
    out.sort_by(|a, b| b.when.cmp(&a.when).then(a.path.cmp(&b.path)));
    out
}

fn scan_dir(dir: &Path, multi_ext: bool) -> Vec<Rec> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        let ok_ext = if multi_ext { matches!(ext.as_str(), "wav" | "flac" | "mp3" | "aiff" | "aif") } else { ext == "wav" };
        if !ok_ext {
            continue;
        }
        let when = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let (seconds, format) = if ext == "wav" {
            header(&p).unwrap_or((0, "WAV".into()))
        } else {
            probe_duration_format(&p, &ext)
        };
        out.push(Rec { path: p, when, seconds, format });
    }
    out.sort_by(|a, b| b.when.cmp(&a.when).then(a.path.cmp(&b.path)));
    out
}

fn probe_duration_format(p: &Path, ext: &str) -> (u64, String) {
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    let label = ext.to_uppercase();
    let Ok(f) = std::fs::File::open(p) else { return (0, label) };
    let mss = MediaSourceStream::new(Box::new(f), Default::default());
    let mut hint = symphonia::core::formats::probe::Hint::new();
    hint.with_extension(ext);
    let Ok(fmt) = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()) else {
        return (0, label);
    };
    let secs = fmt
        .default_track(TrackType::Audio)
        .and_then(|t| {
            let frames = t.num_frames?;
            let sr = t.codec_params.as_ref()?.audio()?.sample_rate? as u64;
            (sr > 0).then(|| frames / sr)
        })
        .unwrap_or(0);
    (secs, label)
}

/// Length in seconds and "WAV 24-bit" from the RIFF header. The chunks are walked with seeks, so a long `LIST`/`bext`/`cue ` chunk before the audio (a
/// writer that keeps a track list or a picture there) does not hide the format. A recording still being written has a zero data size: its length comes
/// from the file size.
fn header(p: &Path) -> Option<(u64, String)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p).ok()?;
    let size = f.metadata().ok()?.len();
    let mut riff = [0u8; 12];
    f.read_exact(&mut riff).ok()?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return None;
    }
    let mut fmt: Option<[u8; 16]> = None;
    let mut pos = 12u64;
    while pos + 8 <= size {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut ch = [0u8; 8];
        f.read_exact(&mut ch).ok()?;
        let len = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
        if &ch[0..4] == b"fmt " && len >= 16 {
            let mut b = [0u8; 16];
            f.read_exact(&mut b).ok()?;
            fmt = Some(b);
        } else if &ch[0..4] == b"data" {
            // the same reading as `parse_header`, on a header rebuilt from what was found
            let b = fmt?;
            let mut h = Vec::with_capacity(44);
            h.extend_from_slice(b"RIFF    WAVEfmt ");
            h.extend_from_slice(&16u32.to_le_bytes());
            h.extend_from_slice(&b);
            h.extend_from_slice(b"data");
            h.extend_from_slice(&(len as u32).to_le_bytes());
            // `parse_header` takes the data chunk at byte 36 of such a header, so the file length is shifted by where the data really starts
            return parse_header(&h, size - pos + 36);
        }
        pos += 8 + len + (len & 1);
    }
    None
}

pub fn parse_header(b: &[u8], file_len: u64) -> Option<(u64, String)> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let u16at = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u64);
    let u32at = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64);
    let (mut ch, mut rate, mut bits) = (0, 0, 0);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32at(i + 4)?;
        if id == b"fmt " {
            ch = u16at(i + 10)?;
            rate = u32at(i + 12)?;
            bits = u16at(i + 22)?;
        } else if id == b"data" {
            if ch == 0 || rate == 0 || bits == 0 {
                return None;
            }
            let bytes_per_s = rate * ch * (bits / 8).max(1);
            let data = if len == 0 || len == 0xFFFF_FFFF || i as u64 + 8 + len > file_len { file_len.saturating_sub(i as u64 + 8) } else { len };
            return Some((data / bytes_per_s, format!("WAV {bits}-bit")));
        }
        i += 8 + len as usize + (len as usize & 1);
    }
    None
}

/// 3:12:40, or 48:22 under an hour.
pub fn length_text(s: u64) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "22 Nov" (UTC day, as the file's time is kept).
pub fn date_text(unix: u64) -> String {
    let z = (unix / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let _y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = era;
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {}", M[(month - 1) as usize])
}

/// The list line: "22 Nov, <file name>".
pub fn label(r: &Rec) -> String {
    let name = r.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{}, {}", date_text(r.when), name)
}

/// Parse a timestamp like "MM:SS" or "H:MM:SS" into seconds.
fn parse_clock_secs(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    match parts.as_slice() {
        [m, sec] => Some(m.parse::<u64>().ok()? * 60 + sec.parse::<u64>().ok()?),
        [h, m, sec] => Some(h.parse::<u64>().ok()? * 3600 + m.parse::<u64>().ok()? * 60 + sec.parse::<u64>().ok()?),
        _ => None,
    }
}

/// Format seconds as "MM:SS" or "H:MM:SS".
pub fn time_code(s: u64) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Parse a companion `.m3u`/`.m3u8`, `.txt`, or `.cue` tracklist beside `rec_path`.
pub fn read_tracklist(rec_path: &Path) -> Vec<TracklistEntry> {
    for ext in ["m3u8", "m3u", "txt", "cue"] {
        let cand = rec_path.with_extension(ext);
        if let Ok(text) = std::fs::read_to_string(&cand) {
            let entries = match ext {
                "txt" => parse_txt_tracklist(&text),
                "cue" => parse_cue_tracklist(&text),
                _ => parse_m3u_tracklist(&text),
            };
            if !entries.is_empty() {
                return entries;
            }
        }
    }
    Vec::new()
}

/// Parse a `.cue` sheet into `TracklistEntry` rows.
pub fn parse_cue_tracklist(text: &str) -> Vec<TracklistEntry> {
    let mut out = Vec::new();
    let mut in_track = false;
    let mut title = String::new();
    let mut artist = String::new();
    let mut time_secs: Option<u64> = None;

    let flush = |out: &mut Vec<TracklistEntry>, in_track: bool, title: &mut String, artist: &mut String, time_secs: &mut Option<u64>| {
        if in_track && (!title.is_empty() || !artist.is_empty() || time_secs.is_some()) {
            let secs = time_secs.unwrap_or(0);
            out.push(TracklistEntry {
                time_secs: secs,
                time_text: time_code(secs),
                title: std::mem::take(title),
                artist: std::mem::take(artist),
                key: String::new(),
                path: None,
            });
        } else {
            title.clear();
            artist.clear();
        }
        *time_secs = None;
    };

    let unquote = |s: &str| -> String {
        let s = s.trim();
        if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
            s[1..s.len() - 1].to_string()
        } else {
            s.to_string()
        }
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("TRACK ") {
            flush(&mut out, in_track, &mut title, &mut artist, &mut time_secs);
            in_track = true;
            continue;
        }
        if !in_track {
            continue;
        }
        if let Some(rest) = line.strip_prefix("TITLE ") {
            title = unquote(rest);
        } else if let Some(rest) = line.strip_prefix("PERFORMER ") {
            artist = unquote(rest);
        } else if let Some(rest) = line.strip_prefix("INDEX 01 ") {
            let parts: Vec<&str> = rest.trim().split(':').collect();
            if parts.len() >= 2 {
                if let (Ok(m), Ok(s)) = (parts[0].parse::<u64>(), parts[1].parse::<u64>()) {
                    time_secs = Some(m * 60 + s);
                }
            }
        }
    }
    flush(&mut out, in_track, &mut title, &mut artist, &mut time_secs);
    out
}

pub fn parse_m3u_tracklist(text: &str) -> Vec<TracklistEntry> {
    let mut out = Vec::new();
    let mut elapsed: u64 = 0;
    let mut pending: Option<(u64, String, String)> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line == "#EXTM3U" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let (dur_s, who) = rest.split_once(',').unwrap_or(("0", rest));
            let dur = dur_s.trim().parse::<f64>().ok().filter(|d| *d > 0.0).map(|d| d.round() as u64).unwrap_or(0);
            let (artist, title) = split_artist_title(who.trim());
            pending = Some((dur, artist, title));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let (dur, artist, title) = pending.take().unwrap_or_else(|| {
            let stem = Path::new(line).file_stem().and_then(|s| s.to_str()).unwrap_or(line);
            let (a, t) = split_artist_title(stem);
            (0, a, t)
        });
        out.push(TracklistEntry {
            time_secs: elapsed,
            time_text: time_code(elapsed),
            title,
            artist,
            key: String::new(),
            path: Some(line.to_string()),
        });
        elapsed = elapsed.saturating_add(dur);
    }
    if let Some((_dur, artist, title)) = pending {
        out.push(TracklistEntry {
            time_secs: elapsed,
            time_text: time_code(elapsed),
            title,
            artist,
            key: String::new(),
            path: None,
        });
    }
    out
}

pub fn parse_txt_tracklist(text: &str) -> Vec<TracklistEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Formats: "00:00  Title - Artist  8A" or "00:00  Artist - Title" or "Artist - Title"
        let mut tokens = line.splitn(2, |c: char| c.is_whitespace());
        let first = tokens.next().unwrap_or("");
        let (time_secs, rest) = match parse_clock_secs(first) {
            Some(s) => (s, tokens.next().unwrap_or("").trim()),
            None => (0, line),
        };
        if rest.is_empty() {
            continue;
        }
        let mut key = String::new();
        let body = if let Some((left, maybe_key)) = rest.rsplit_once("  ") {
            let mk = maybe_key.trim();
            if crate::keys::parse(mk).is_some() {
                key = crate::keys::show(mk);
                left.trim()
            } else {
                rest
            }
        } else {
            rest
        };
        let (artist, title) = split_artist_title(body);
        out.push(TracklistEntry {
            time_secs,
            time_text: time_code(time_secs),
            title,
            artist,
            key,
            path: None,
        });
    }
    out
}

fn split_artist_title(s: &str) -> (String, String) {
    if let Some((a, b)) = s.split_once(" - ") {
        (a.trim().to_string(), b.trim().to_string())
    } else if let Some((a, b)) = s.split_once(" \u{00B7} ") {
        (b.trim().to_string(), a.trim().to_string())
    } else {
        (String::new(), s.trim().to_string())
    }
}

/// Formats a standard `.cue` sheet for a recording and its tracklist entries.
pub fn format_cue_sheet(rec_title: &str, audio_file: &str, entries: &[TracklistEntry]) -> String {
    let clean = |s: &str| s.replace('"', "'");
    let mut out = format!("PERFORMER \"Combine Crate\"\r\nTITLE \"{}\"\r\nFILE \"{}\" WAVE\r\n", clean(rec_title), clean(audio_file));
    if entries.is_empty() {
        out.push_str(&format!("  TRACK 01 AUDIO\r\n    TITLE \"{}\"\r\n    INDEX 01 00:00:00\r\n", clean(rec_title)));
        return out;
    }
    for (i, e) in entries.iter().enumerate() {
        let mins = e.time_secs / 60;
        let secs = e.time_secs % 60;
        out.push_str(&format!("  TRACK {:02} AUDIO\r\n", i + 1));
        out.push_str(&format!("    TITLE \"{}\"\r\n", clean(if e.title.is_empty() { "Untitled" } else { &e.title })));
        if !e.artist.is_empty() {
            out.push_str(&format!("    PERFORMER \"{}\"\r\n", clean(&e.artist)));
        }
        out.push_str(&format!("    INDEX 01 {:02}:{:02}:00\r\n", mins, secs));
    }
    out
}

/// Computes `bars` normalized peak values (0.0..=1.0) by streaming `path` read-only via `symphonia` in O(1) memory.
pub fn compute_peaks(path: &Path, bars: usize) -> Result<Vec<f32>, String> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    if bars == 0 {
        return Ok(Vec::new());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio in recording")?;
    let track_id = track.id;
    let total_frames = track.num_frames.unwrap_or(0);
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
    let sr = params.sample_rate.unwrap_or(44100).max(1);
    let mut dec = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())?;

    let mut tmp: Vec<f32> = Vec::new();
    // If total_frames is known, map directly into `bars` buckets; otherwise bucket per 0.5 s and resample at end.
    if total_frames > 0 {
        let mut peaks = vec![0.0f32; bars];
        let mut frame_idx: u64 = 0;
        loop {
            let pkt = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(SymError::ResetRequired) => break,
                Err(_) => break,
            };
            if pkt.track_id != track_id {
                continue;
            }
            if let Ok(buf) = dec.decode(&pkt) {
                let ch = buf.spec().channels().count().max(1);
                let n = buf.frames();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in 0..n {
                    let b = (((frame_idx + f as u64) * bars as u64) / total_frames).min((bars - 1) as u64) as usize;
                    let mut m = 0.0f32;
                    for c in 0..ch {
                        m = m.max(tmp[f * ch + c].abs());
                    }
                    if m > peaks[b] {
                        peaks[b] = m;
                    }
                }
                frame_idx += n as u64;
            }
        }
        let max_p = peaks.iter().copied().fold(0.0f32, f32::max);
        if max_p > 0.0 {
            for p in &mut peaks {
                *p = (*p / max_p).clamp(0.0, 1.0);
            }
        }
        Ok(peaks)
    } else {
        let step = (sr as usize / 2).max(1);
        let mut raw: Vec<f32> = Vec::new();
        let mut cur_max = 0.0f32;
        let mut count = 0usize;
        loop {
            let pkt = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(SymError::ResetRequired) => break,
                Err(_) => break,
            };
            if pkt.track_id != track_id {
                continue;
            }
            if let Ok(buf) = dec.decode(&pkt) {
                let ch = buf.spec().channels().count().max(1);
                let n = buf.frames();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in 0..n {
                    for c in 0..ch {
                        cur_max = cur_max.max(tmp[f * ch + c].abs());
                    }
                    count += 1;
                    if count >= step {
                        raw.push(cur_max);
                        cur_max = 0.0;
                        count = 0;
                    }
                }
            }
        }
        if count > 0 {
            raw.push(cur_max);
        }
        if raw.is_empty() {
            return Err("could not decode any audio".into());
        }
        let mut peaks = vec![0.0f32; bars];
        for (i, v) in raw.iter().enumerate() {
            let b = (i * bars) / raw.len();
            if *v > peaks[b] {
                peaks[b] = *v;
            }
        }
        let max_p = peaks.iter().copied().fold(0.0f32, f32::max);
        if max_p > 0.0 {
            for p in &mut peaks {
                *p = (*p / max_p).clamp(0.0, 1.0);
            }
        }
        Ok(peaks)
    }
}

/// Streams `src` (strictly read-only) and encodes a 320 kbps MP3 to `dest`, updating `progress` (0..=100).
pub fn export_mp3(src: &Path, dest: &Path, progress: &AtomicU64) -> Result<(), String> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let file = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = src.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio in recording")?;
    let track_id = track.id;
    let total_frames = track.num_frames.unwrap_or(0);
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
    let sr = params.sample_rate.unwrap_or(44100);
    let mut dec = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())?;

    let mut b = Builder::new().ok_or("MP3 encoder could not start")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(sr).map_err(|e| format!("{e:?}"))?;
    b.set_brate(Bitrate::Kbps320).map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;

    let mut out_file = std::fs::File::create(dest).map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
    let mut tmp: Vec<f32> = Vec::new();
    let mut left: Vec<i16> = Vec::new();
    let mut right: Vec<i16> = Vec::new();
    let mut encoded: Vec<u8> = Vec::new();
    let mut frames_done: u64 = 0;

    loop {
        let pkt = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(_) => break,
        };
        if pkt.track_id != track_id {
            continue;
        }
        if let Ok(buf) = dec.decode(&pkt) {
            let ch = buf.spec().channels().count().max(1);
            let n = buf.frames();
            tmp.resize(buf.samples_interleaved(), 0.0);
            buf.copy_to_slice_interleaved(&mut tmp);
            left.clear();
            right.clear();
            for f in tmp.chunks_exact(ch) {
                let l = (f[0].clamp(-1.0, 1.0) * 32767.0).round() as i16;
                let r = (if ch > 1 { f[1] } else { f[0] }.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                left.push(l);
                right.push(r);
            }
            if !left.is_empty() {
                encoded.clear();
                encoded.reserve(mp3lame_encoder::max_required_buffer_size(left.len()));
                enc.encode_to_vec(DualPcm { left: &left, right: &right }, &mut encoded).map_err(|e| format!("{e:?}"))?;
                out_file.write_all(&encoded).map_err(|e| e.to_string())?;
            }
            frames_done += n as u64;
            if total_frames > 0 {
                progress.store(((frames_done * 99) / total_frames).min(99), Ordering::Relaxed);
            }
        }
    }
    encoded.clear();
    encoded.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut encoded).map_err(|e| format!("{e:?}"))?;
    out_file.write_all(&encoded).map_err(|e| e.to_string())?;
    out_file.flush().map_err(|e| e.to_string())?;
    progress.store(100, Ordering::Relaxed);
    Ok(())
}

/// Snapshot of `(path, len, mtime_nanos)` for audio recordings and companion `.cue`/`.m3u`/`.txt` files
/// across `scan_folders(library)`, sorted deterministically for diffing.
pub fn snapshot_folder_state(library: &Path) -> Vec<(PathBuf, u64, u128)> {
    let mut entries = Vec::new();
    for dir in scan_folders(library) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(
                ext.as_str(),
                "wav" | "flac" | "mp3" | "aiff" | "aif" | "cue" | "m3u" | "m3u8" | "txt"
            ) {
                continue;
            }
            if let Ok(meta) = e.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                entries.push((p, meta.len(), mtime));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

/// Auto-ingest any newly finished recordings in `<library>/Recordings` or DECKS `Recordings/` into `library.db`
/// on `Role::Background` so recordings appear in the library without manual import. Idempotent by path.
pub fn ingest_new_recordings(library: &Path, handle: &combine_library::LibraryHandle) -> usize {
    use combine_library::{api::ImportRecord, Role};
    let recs = scan_with_decks(library);
    let mut pending = Vec::new();
    for rec in recs {
        let Ok(meta) = std::fs::metadata(&rec.path) else {
            continue;
        };
        if meta.len() < 128 {
            continue;
        }
        // Skip files still actively held exclusive by DECKS while writing.
        if std::fs::File::open(&rec.path).is_err() {
            continue;
        }
        let path_str = rec.path.display().to_string();
        if matches!(handle.find_by_path(&path_str), Ok(Some(_))) {
            continue;
        }
        let stem = rec
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Recording")
            .to_string();
        pending.push(ImportRecord {
            title: stem,
            artist: "Mix Recording".to_string(),
            length_s: (rec.seconds > 0).then_some(rec.seconds as f64),
            path: path_str,
            ..Default::default()
        });
    }
    if pending.is_empty() {
        return 0;
    }
    let Ok(run) = handle.begin_import(Role::Background, "recording", "DECKS recordings auto-ingest") else {
        return 0;
    };
    let saved = match handle.import_records(Role::Background, run, pending) {
        Ok(s) => s.created,
        Err(_) => 0,
    };
    let _ = handle.finish_import(Role::Background, run, "{}");
    saved
}

/// Compares the current recordings folder state against `last` and returns `true` when new recordings or `.cue` sheets arrive/change.
pub fn poll_snapshot_changed(library: &Path, last: &mut Vec<(PathBuf, u64, u128)>) -> bool {
    let now = snapshot_folder_state(library);
    if now != *last {
        *last = now;
        true
    } else {
        false
    }
}

/// NB-008: Background watcher for `<library>/Recordings` and DECKS `Recordings/` so new recordings and `.cue` sheets
/// appear automatically without manual reload.
pub struct RecordingsWatcher {
    stop: Option<std::sync::mpsc::Sender<()>>,
    count: std::sync::Arc<AtomicU64>,
    seen: u64,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl RecordingsWatcher {
    pub fn start(library: &Path, wake: impl Fn() + Send + 'static) -> Self {
        let lib = library.to_path_buf();
        let mut last = snapshot_folder_state(&lib);
        let count = std::sync::Arc::new(AtomicU64::new(0));
        let c2 = count.clone();
        let (stop, rx) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::spawn(move || loop {
            if !matches!(
                rx.recv_timeout(std::time::Duration::from_millis(750)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
            if poll_snapshot_changed(&lib, &mut last) {
                c2.fetch_add(1, Ordering::SeqCst);
                wake();
            }
        });
        Self {
            stop: Some(stop),
            count,
            seen: 0,
            handle: Some(handle),
        }
    }

    /// True once per detected recording or `.cue` sheet change in the watched folders.
    pub fn changed(&mut self) -> bool {
        let n = self.count.load(Ordering::SeqCst);
        let was = self.seen != n;
        self.seen = n;
        was
    }
}

impl Drop for RecordingsWatcher {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(ch: u16, rate: u32, bits: u16, data_len: u32, pad: usize) -> Vec<u8> {
        let mut v = b"RIFF".to_vec();
        v.extend((36 + data_len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(ch.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * ch as u32 * bits as u32 / 8).to_le_bytes());
        v.extend((ch * bits / 8).to_le_bytes());
        v.extend(bits.to_le_bytes());
        v.extend(b"data");
        v.extend(data_len.to_le_bytes());
        v.extend(vec![0u8; pad]);
        v
    }

    #[test]
    fn length_and_format_come_from_the_header() {
        let b = wav(2, 44100, 24, 44100 * 2 * 3 * 192, 0);
        assert_eq!(parse_header(&b, 44 + 44100 * 2 * 3 * 192), Some((192, "WAV 24-bit".into())));
    }

    #[test]
    fn a_recording_still_being_written_uses_the_file_size() {
        let b = wav(2, 48000, 16, 0, 0);
        assert_eq!(parse_header(&b, 44 + 48000 * 2 * 2 * 10), Some((10, "WAV 16-bit".into())));
    }

    #[test]
    fn not_a_wav_has_no_header() {
        assert_eq!(parse_header(b"ID3\x04 not a wav at all", 20), None);
    }

    #[test]
    fn lengths_and_dates_read_like_the_board() {
        assert_eq!(length_text(3 * 3600 + 12 * 60 + 40), "3:12:40");
        assert_eq!(length_text(48 * 60 + 22), "48:22");
        // 22 Nov 2026 00:00 UTC
        assert_eq!(date_text(1_795_305_600), "22 Nov");
        assert_eq!(date_text(0), "1 Jan");
    }

    #[test]
    fn the_scan_lists_wavs_newest_first_and_ignores_the_rest() {
        let d = std::env::temp_dir().join(format!("crate-rec-{}", std::process::id()));
        let r = folder(&d);
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(r.join("a.wav"), wav(2, 44100, 16, 0, 0)).unwrap();
        std::fs::write(r.join("notes.txt"), "x").unwrap();
        let got = scan(&d);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].format, "WAV 16-bit");
        assert!(scan(&d.join("none")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_long_metadata_chunk_before_the_audio_does_not_hide_the_format_or_the_length() {
        let d = std::env::temp_dir().join(format!("crate-rec-long-{}", std::process::id()));
        let r = folder(&d);
        std::fs::create_dir_all(&r).unwrap();
        // 16-bit stereo 44.1 kHz, 10 s of audio, with a 20 KB LIST chunk (more than the first 4 KB) between the format and the data
        let data_len = 44100u32 * 2 * 2 * 10;
        let mut v = Vec::new();
        v.extend(b"RIFF");
        v.extend((4 + 24 + 8 + 20_000 + 8 + data_len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(2u16.to_le_bytes());
        v.extend(44100u32.to_le_bytes());
        v.extend((44100u32 * 4).to_le_bytes());
        v.extend(4u16.to_le_bytes());
        v.extend(16u16.to_le_bytes());
        v.extend(b"LIST");
        v.extend(20_000u32.to_le_bytes());
        v.extend(vec![b'x'; 20_000]);
        v.extend(b"data");
        v.extend(data_len.to_le_bytes());
        v.extend(vec![0u8; data_len as usize]);
        std::fs::write(r.join("long.wav"), &v).unwrap();
        // a file cut short in the header, and an empty one: listed with no length, never a panic
        std::fs::write(r.join("cut.wav"), &v[..20]).unwrap();
        std::fs::write(r.join("empty.wav"), b"").unwrap();
        let got = scan(&d);
        let by = |n: &str| got.iter().find(|x| x.path.file_name().unwrap().to_string_lossy() == n).unwrap();
        assert_eq!((by("long.wav").seconds, by("long.wav").format.as_str()), (10, "WAV 16-bit"));
        assert_eq!((by("cut.wav").seconds, by("cut.wav").format.as_str()), (0, "WAV"));
        assert_eq!((by("empty.wav").seconds, by("empty.wav").format.as_str()), (0, "WAV"));
        // a recording still being written (data size 0) after a long chunk uses the file size
        let mut live = v[..v.len() - data_len as usize].to_vec();
        let at = live.len() - 4;
        live[at..].copy_from_slice(&0u32.to_le_bytes());
        live.extend(vec![0u8; 44100 * 4 * 3]);
        std::fs::write(r.join("live.wav"), &live).unwrap();
        assert_eq!(scan(&d).iter().find(|x| x.path.ends_with("live.wav")).unwrap().seconds, 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tracklists_and_cue_sheet_format_cleanly() {
        let m3u = "#EXTM3U\n#EXTINF:240,Artist One - Track A\nC:\\Music\\a.mp3\n#EXTINF:185,Artist Two - Track B\nC:\\Music\\b.mp3\n";
        let entries = parse_m3u_tracklist(m3u);
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].time_text.as_str(), entries[0].title.as_str(), entries[0].artist.as_str()), ("00:00", "Track A", "Artist One"));
        assert_eq!((entries[1].time_text.as_str(), entries[1].title.as_str(), entries[1].artist.as_str()), ("04:00", "Track B", "Artist Two"));
        let cue = format_cue_sheet("Friday Mix", "friday.wav", &entries);
        assert!(cue.contains("FILE \"friday.wav\" WAVE"));
        assert!(cue.contains("TRACK 01 AUDIO") && cue.contains("INDEX 01 00:00:00"));
        assert!(cue.contains("TRACK 02 AUDIO") && cue.contains("INDEX 01 04:00:00"));
    }

    #[test]
    fn peaks_and_mp3_export_read_wav_without_modifying_source() {
        let d = std::env::temp_dir().join(format!("crate-rec-peaks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("mix.wav");
        // 1 second of 44.1 kHz stereo sine wave
        let frames = 44100u32;
        let data_len = frames * 4;
        let mut v = wav(2, 44100, 16, data_len, 0);
        for i in 0..frames {
            let s = ((i as f32 * 0.05).sin() * 16000.0) as i16;
            v.extend_from_slice(&s.to_le_bytes());
            v.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&src, &v).unwrap();
        let peaks = compute_peaks(&src, 64).unwrap();
        assert_eq!(peaks.len(), 64);
        assert!(peaks.iter().any(|p| *p > 0.5));
        let mp3_out = d.join("mix.mp3");
        let prog = AtomicU64::new(0);
        export_mp3(&src, &mp3_out, &prog).unwrap();
        assert_eq!(prog.load(Ordering::Relaxed), 100);
        assert!(std::fs::metadata(&mp3_out).unwrap().len() > 10_000);
        assert_eq!(std::fs::read(&src).unwrap(), v);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nb_008_recordings_watcher_and_cue_parser_detect_new_files_automatically() {
        let d = std::env::temp_dir().join(format!("crate-rec-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let rec_dir = folder(&d);
        std::fs::create_dir_all(&rec_dir).unwrap();

        let woke = std::sync::Arc::new(AtomicU64::new(0));
        let w2 = woke.clone();
        let mut watcher = RecordingsWatcher::start(&d, move || {
            w2.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!watcher.changed());

        let wav_path = rec_dir.join("decks_set_01.wav");
        std::fs::write(&wav_path, wav(2, 44100, 16, 44100 * 4 * 2, 0)).unwrap();
        let cue_path = rec_dir.join("decks_set_01.cue");
        let cue_body = concat!(
            "PERFORMER \"DECKS\"\r\n",
            "TITLE \"Live Set 01\"\r\n",
            "FILE \"decks_set_01.wav\" WAVE\r\n",
            "  TRACK 01 AUDIO\r\n",
            "    TITLE \"Opening Groove\"\r\n",
            "    PERFORMER \"Artist One\"\r\n",
            "    INDEX 01 00:00:00\r\n",
            "  TRACK 02 AUDIO\r\n",
            "    TITLE \"Peak Cut\"\r\n",
            "    PERFORMER \"Artist Two\"\r\n",
            "    INDEX 01 03:45:00\r\n",
        );
        std::fs::write(&cue_path, cue_body).unwrap();

        let parsed = read_tracklist(&wav_path);
        assert_eq!(parsed.len(), 2);
        assert_eq!((parsed[0].time_secs, parsed[0].title.as_str()), (0, "Opening Groove"));
        assert_eq!((parsed[1].time_secs, parsed[1].title.as_str(), parsed[1].artist.as_str()), (225, "Peak Cut", "Artist Two"));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !watcher.changed() {
            assert!(std::time::Instant::now() < deadline, "RecordingsWatcher did not detect new recording + .cue");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(woke.load(Ordering::SeqCst) >= 1);
        assert!(!watcher.changed());

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ingest_new_recordings_indexes_decks_recordings_idempotently() {
        let d = std::env::temp_dir().join(format!("crate-rec-ingest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let rec_dir = folder(&d);
        std::fs::create_dir_all(&rec_dir).unwrap();
        let lib = crate::library::Library::open(&d).unwrap();

        let frames = 44100u32;
        let data_len = frames * 4;
        std::fs::write(rec_dir.join("auto_mix_01.wav"), wav(2, 44100, 16, data_len, data_len as usize)).unwrap();

        let first = ingest_new_recordings(&d, &lib.handle);
        assert_eq!(first, 1);
        assert_eq!(ingest_new_recordings(&d, &lib.handle), 0, "second ingest is idempotent");
        let rec_uid = lib.handle.find_by_path(&rec_dir.join("auto_mix_01.wav").display().to_string()).unwrap();
        assert!(rec_uid.is_some());

        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }
}
