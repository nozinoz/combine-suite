//! Reading tags and cover artwork from music files (symphonia). Harvesta never writes into a
//! music file (HV-050): tags, covers and ratings live only in the collection.
//!

use std::fs::File;
use std::path::Path;

use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTag};

#[derive(Clone, Debug, Default)]
pub struct TagData {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub label: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub remixer: Option<String>,
    pub producer: Option<String>,
    pub mix: Option<String>,
    pub catalog_no: Option<String>,
    pub release_date: Option<String>,
    pub lyrics: Option<String>,
    pub key_text: Option<String>,
    pub track_no: Option<u32>,
    pub bpm: Option<f64>,
    pub seconds: Option<f64>,
    pub bitrate: Option<u32>,
    pub rating: Option<u8>,
    pub has_cover: bool,
    /// Our own "HARVESTA" tag (bpm, key, colour, rating, lock, comment 2).
    pub custom: Option<String>,
}

fn open(path: &Path) -> Option<Box<dyn symphonia::core::formats::FormatReader>> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).ok()
}

fn take(rev: &MetadataRevision, t: &mut TagData) {
    for tag in &rev.media.tags {
        let s = |v: &std::sync::Arc<String>| Some(v.to_string());
        match &tag.std {
            Some(StandardTag::TrackTitle(v)) => t.title = s(v),
            Some(StandardTag::Artist(v)) => t.artist = s(v),
            Some(StandardTag::Album(v)) => t.album = s(v),
            Some(StandardTag::Label(v)) => t.label = s(v),
            Some(StandardTag::Genre(v)) => t.genre = s(v),
            Some(StandardTag::Comment(v)) if t.comment.is_none() => t.comment = s(v),
            Some(StandardTag::Remixer(v)) => t.remixer = s(v),
            Some(StandardTag::Producer(v)) => t.producer = s(v),
            Some(StandardTag::TrackSubtitle(v)) | Some(StandardTag::Version(v)) => t.mix = s(v),
            Some(StandardTag::IdentCatalogNumber(v)) => t.catalog_no = s(v),
            Some(StandardTag::ReleaseDate(v)) | Some(StandardTag::RecordingDate(v)) => t.release_date = s(v),
            Some(StandardTag::ReleaseYear(y)) | Some(StandardTag::RecordingYear(y)) if t.release_date.is_none() => {
                t.release_date = Some(y.to_string())
            }
            Some(StandardTag::Lyrics(v)) => t.lyrics = s(v),
            Some(StandardTag::InitialKey(v)) => t.key_text = s(v),
            Some(StandardTag::TrackNumber(n)) => t.track_no = Some(*n as u32),
            Some(StandardTag::Bpm(b)) if *b > 0 => t.bpm = Some(*b as f64),
            Some(StandardTag::Rating(ppm)) => t.rating = Some(((*ppm as f64) * 5.0 / 1_000_000.0).round().clamp(0.0, 5.0) as u8),
            _ => {
                let k = tag.raw.key.to_uppercase();
                if k.contains("HARVESTA") {
                    t.custom = Some(tag.raw.value.to_string());
                } else if t.catalog_no.is_none() && k.contains("CATALOG") {
                    t.catalog_no = Some(tag.raw.value.to_string());
                } else if t.producer.is_none() && k.contains("PRODUCER") {
                    t.producer = Some(tag.raw.value.to_string());
                }
            }
        }
    }
    if !rev.media.visuals.is_empty() {
        t.has_cover = true;
    }
}

/// Read every tag the browser uses, without decoding the audio.
pub fn read(path: &Path) -> TagData {
    let mut t = TagData::default();
    let Some(mut format) = open(path) else { return t };
    if let Some(tr) = format.default_track(TrackType::Audio) {
        let sr = tr.codec_params.as_ref().and_then(|c| c.audio()).and_then(|a| a.sample_rate);
        if let (Some(n), Some(sr)) = (tr.num_frames, sr) {
            t.seconds = Some(n as f64 / sr as f64);
        }
    }
    let mut meta = format.metadata();
    // all revisions (ID3v2 and ID3v1, or container tags): later ones win
    while let Some(rev) = meta.current() {
        take(rev, &mut t);
        if meta.is_latest() {
            break;
        }
        meta.pop();
    }
    if let Some(s) = t.seconds {
        t.bitrate = crate::library::estimate_bitrate(path, s);
    }
    t
}

/// The embedded front cover (image file bytes), if any.
pub fn read_cover(path: &Path) -> Option<Vec<u8>> {
    let mut format = open(path)?;
    let mut meta = format.metadata();
    let mut best: Option<Vec<u8>> = None;
    loop {
        if let Some(rev) = meta.current() {
            if let Some(v) = rev
                .media
                .visuals
                .iter()
                .find(|v| matches!(v.usage, Some(symphonia::core::meta::StandardVisualKey::FrontCover)))
                .or_else(|| rev.media.visuals.first())
            {
                best = Some(v.data.to_vec());
            }
        }
        if meta.is_latest() || meta.current().is_none() {
            break;
        }
        meta.pop();
    }
    if best.is_none() {
        if let Some(dir) = path.parent() {
            best = art_cache_bytes(dir, "label").or_else(|| art_cache_bytes(dir, "sleeve"));
        }
    }
    best
}

fn art_cache_bytes(dir: &Path, kind: &str) -> Option<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)?;
    let key_bytes = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes());
    let key: String = key_bytes.iter().take(8).map(|b| format!("{b:02X}")).collect();
    let folder = base.join("Combine").join("Crate").join("art-cache").join(key);
    for ext in ["jpg", "jpeg", "png", "webp"] {
        let p = folder.join(format!("{kind}.{ext}"));
        if let Ok(bytes) = std::fs::read(&p) {
            return Some(bytes);
        }
    }
    None
}

/// Decode an image and shrink it to at most `max` pixels across.
pub fn decode_image(bytes: &[u8], max: u32) -> Option<eframe::egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.thumbnail(max, max).to_rgba8();
    let (w, h) = img.dimensions();
    Some(eframe::egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()))
}

pub fn image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else { "image/jpeg" }
}
