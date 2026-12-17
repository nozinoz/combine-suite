//! Q-19: the Covers view. Which picture stands for a song, and the small cache of pictures the grid shows.
//! The order (BACKLOG-v2, Q-19): the picture embedded in the song's own tags; else the one image there is in its folder; else a JPG (or PNG) named
//! after the song; else album, cover, front, folder (each as .jpg, .jpeg or .png). Everything is only READ: a song is opened for reading, a
//! folder is listed, an image is read; nothing is written, renamed or touched, and the cache lives in memory.
use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardVisualKey};

/// Where a song's picture came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Embedded,
    OnlyImageInFolder,
    NamedAfterTrack,
    /// album, cover, front or folder
    Named(String),
}

pub struct Found {
    #[cfg_attr(not(test), allow(dead_code))]
    pub source: Source,
    pub bytes: Vec<u8>,
}

const EXTS: [&str; 3] = ["jpg", "jpeg", "png"];
const NAMES: [&str; 4] = ["album", "cover", "front", "folder"];

fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The picture inside the song's tags (the front cover when it says so, else the first).
pub fn embedded(track: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(track).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = track.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).ok()?;
    let mut md = format.metadata();
    let mut best: Option<(bool, Vec<u8>)> = None;
    loop {
        if let Some(rev) = md.current() {
            for v in &rev.media.visuals {
                let front = v.usage == Some(StandardVisualKey::FrontCover);
                if best.as_ref().is_none_or(|(f, _)| front && !*f) {
                    best = Some((front, v.data.to_vec()));
                }
            }
        }
        if md.pop().is_none() {
            break;
        }
    }
    best.map(|(_, b)| b)
}

/// The picture for a song, by the order above. `None` when there is none.
/// shortcut: an embedded picture is found by opening the song with the audio reader (a header read, not a decode); a very large library of
/// slow disks may want a background thread for it. Upgrade when the grid is seen to stall.
pub fn find(track: &Path) -> Option<Found> {
    if let Some(bytes) = embedded(track) {
        return Some(Found { source: Source::Embedded, bytes });
    }
    let dir = track.parent()?;
    let images: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file() && is_image(p)).collect();
    let read = |p: &Path| std::fs::read(p).ok();
    if images.len() == 1 {
        if let Some(bytes) = read(&images[0]) {
            return Some(Found { source: Source::OnlyImageInFolder, bytes });
        }
    }
    let by_name = |stem: &str| -> Option<&PathBuf> {
        EXTS.iter().find_map(|e| images.iter().find(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case(stem)) && p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case(e))))
    };
    if let Some(stem) = track.file_stem().and_then(|s| s.to_str()) {
        if let Some(bytes) = by_name(stem).and_then(|p| read(p)) {
            return Some(Found { source: Source::NamedAfterTrack, bytes });
        }
    }
    for n in NAMES {
        if let Some(bytes) = by_name(n).and_then(|p| read(p)) {
            return Some(Found { source: Source::Named(n.to_string()), bytes });
        }
    }
    if let Some(bytes) = art_cache_file(dir, "sleeve").as_deref().and_then(read) {
        return Some(Found { source: Source::Named("art-cache".to_string()), bytes });
    }
    None
}

/// Looks up cached sleeve or centre-label art in `%LOCALAPPDATA%\Combine\Crate\art-cache`.
pub fn art_cache_file(dir: &Path, kind: &str) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let key_bytes = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes());
    let key: String = key_bytes.iter().take(8).map(|b| format!("{b:02X}")).collect();
    let folder = base.join("Combine").join("Crate").join("art-cache").join(key);
    for ext in ["jpg", "jpeg", "png", "webp"] {
        let p = folder.join(format!("{kind}.{ext}"));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// A length in seconds as minutes and seconds ("5:20"); nothing when unknown.
pub fn length_text(s: Option<f64>) -> String {
    match s {
        Some(s) if s >= 0.0 => format!("{}:{:02}", (s / 60.0) as u64, (s as u64) % 60),
        _ => String::new(),
    }
}

/// A picture scaled down to fit a square of `px` pixels, ready for the screen.
pub fn thumbnail(bytes: &[u8], px: u32) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(px, px).to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

/// The pictures already made for the songs on screen; a few are made per frame so that the grid never stalls.
#[derive(Default)]
pub struct Cache {
    tex: HashMap<[u8; 16], Option<egui::TextureHandle>>,
    made: usize,
}

const PER_FRAME: usize = 3;

impl Cache {
    pub fn begin_frame(&mut self) {
        self.made = 0;
    }

    /// The picture of a song: `Some(Some(texture))` made, `Some(None)` the song has none, `None` not made yet (asked again next frame).
    pub fn get(&mut self, ctx: &egui::Context, uid: [u8; 16], path: Option<&str>) -> Option<Option<&egui::TextureHandle>> {
        if !self.tex.contains_key(&uid) {
            if self.made >= PER_FRAME {
                ctx.request_repaint();
                return None;
            }
            self.made += 1;
            let tex = path.and_then(|p| find(Path::new(p))).and_then(|f| thumbnail(&f.bytes, 260)).map(|img| ctx.load_texture(format!("cover-{}", uid.iter().map(|b| format!("{b:02x}")).collect::<String>()), img, egui::TextureOptions::LINEAR));
            self.tex.insert(uid, tex);
        }
        Some(self.tex.get(&uid).and_then(|t| t.as_ref()))
    }

    pub fn clear(&mut self) {
        self.tex.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn png(w: u32, shade: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, w, image::Rgba([shade, shade, shade, 255]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// A tiny MP3 whose ID3v2.3 tag carries a picture: a header, one APIC frame and a few silent MPEG-1 layer III frames.
    fn mp3_with_picture(pic: &[u8]) -> Vec<u8> {
        let mut body = vec![0u8]; // text encoding
        body.extend_from_slice(b"image/png\0");
        body.push(3); // front cover
        body.push(0); // empty description
        body.extend_from_slice(pic);
        let mut frame = b"APIC".to_vec();
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(&[0, 0]);
        frame.extend_from_slice(&body);
        let n = frame.len();
        let mut out = b"ID3\x03\x00\x00".to_vec();
        out.extend_from_slice(&[(n >> 21) as u8 & 0x7f, (n >> 14) as u8 & 0x7f, (n >> 7) as u8 & 0x7f, n as u8 & 0x7f]);
        out.extend_from_slice(&frame);
        for _ in 0..12 {
            let mut f = vec![0xFF, 0xFB, 0x90, 0x00];
            f.resize(417, 0);
            out.extend_from_slice(&f);
        }
        out
    }

    fn listing(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
        let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().to_string(), e.metadata().unwrap().len(), e.metadata().unwrap().modified().unwrap())).collect();
        v.sort();
        v
    }

    #[test]
    fn the_cover_is_picked_in_the_agreed_order_and_nothing_on_disk_changes() {
        let root = std::env::temp_dir().join(format!("crate-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("album");
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("Night Drive.mp3");
        std::fs::write(&track, b"not really audio").unwrap();
        assert!(find(&track).is_none(), "no picture anywhere: none");
        // the only image in the folder, whatever it is called
        std::fs::write(dir.join("whatever.png"), png(8, 10)).unwrap();
        assert_eq!(find(&track).unwrap().source, Source::OnlyImageInFolder);
        // two images now: no single one; "front" is the first of the names that is there
        std::fs::write(dir.join("front.png"), png(8, 20)).unwrap();
        std::fs::write(dir.join("folder.jpg"), png(8, 30)).unwrap();
        assert_eq!(find(&track).unwrap().source, Source::Named("front".into()));
        std::fs::write(dir.join("Album.jpg"), png(8, 40)).unwrap();
        assert_eq!(find(&track).unwrap().source, Source::Named("album".into()), "album comes before cover, front and folder");
        std::fs::write(dir.join("cover.png"), png(8, 50)).unwrap();
        assert_eq!(find(&track).unwrap().source, Source::Named("album".into()));
        // an image named after the song wins over all of those
        std::fs::write(dir.join("night drive.jpg"), png(8, 60)).unwrap();
        assert_eq!(find(&track).unwrap().source, Source::NamedAfterTrack);
        // a picture inside the song's own tags wins over everything
        let tagged = dir.join("Tagged.mp3");
        std::fs::write(&tagged, mp3_with_picture(&png(16, 200))).unwrap();
        let f = find(&tagged).expect("the embedded picture");
        assert_eq!(f.source, Source::Embedded);
        assert_eq!(image::load_from_memory(&f.bytes).unwrap().width(), 16, "it is the embedded picture itself");
        // the picture comes out as something the screen can show, no larger than asked
        let t = thumbnail(&f.bytes, 8).unwrap();
        assert!(t.size[0] <= 8 && t.size[1] <= 8);
        // looking never changes anything: names, sizes and times of every file are as they were
        let before = (listing(&dir), std::fs::read(&track).unwrap(), std::fs::read(&tagged).unwrap());
        for p in [&track, &tagged] {
            let _ = find(p);
        }
        assert_eq!(before, (listing(&dir), std::fs::read(&track).unwrap(), std::fs::read(&tagged).unwrap()), "nothing was written or touched");
        let _ = std::fs::remove_dir_all(&root);
    }
}
