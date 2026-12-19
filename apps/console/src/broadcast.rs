//! Non-RT Live Stream (`YouTube` / `Twitch` / `RTMP` / `RTMPS` / `SRT` via `ffmpeg` + raw TCP fallback),
//! OBS-free Live Video Frame Compositor (`RGBA`/`BGR24` -> `ffmpeg`), Dual-Disk Local Failover
//! VOD Backup (`vod_master_24bit.wav` + `chapters.txt` + `chapters.cue` + `vod_metadata.json`),
//! and OS-protected (`DPAPI` / `Windows Credential Manager`) stream key handling (Part 1 #8, Part 2 #9).

use crate::foh_io::{
    encode_f32_to_i24_le, finalize_wav_writer, open_wav_writer_24_channels, TapRing,
};
use crate::pipe_client::PipeClient;
use crate::secret_store::{
    delete_stream_key, load_stream_key, mask_stream_key, redact_secret_text, save_stream_key,
};
use crate::show_recorder::CueChapterIndex;
use crate::telemetry::TelemetrySnapshot;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEXT_PIPE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamPlatform {
    YouTube,
    Twitch,
    CustomRtmp,
    Rtmps,
    Srt,
    TcpRawOnly,
}

impl StreamPlatform {
    pub const ALL: &'static [Self] = &[
        Self::YouTube,
        Self::Twitch,
        Self::CustomRtmp,
        Self::Rtmps,
        Self::Srt,
        Self::TcpRawOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube Live",
            Self::Twitch => "Twitch",
            Self::CustomRtmp => "RTMP",
            Self::Rtmps => "RTMPS",
            Self::Srt => "SRT",
            Self::TcpRawOnly => "Raw TCP",
        }
    }

    pub fn default_ingest_url(self) -> &'static str {
        match self {
            Self::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Self::Twitch => "rtmp://live.twitch.tv/app",
            Self::CustomRtmp => "rtmp://127.0.0.1:1935/live",
            Self::Rtmps => "rtmps://a.rtmp.youtube.com/live2",
            Self::Srt => "srt://127.0.0.1:9000?mode=caller",
            Self::TcpRawOnly => "",
        }
    }

    pub fn ffmpeg_muxer(self) -> &'static str {
        match self {
            Self::Srt => "mpegts",
            _ => "flv",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VideoPixelFormat {
    #[default]
    Rgba,
    Bgr24,
}

impl VideoPixelFormat {
    pub const ALL: &'static [Self] = &[Self::Rgba, Self::Bgr24];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rgba => "RGBA",
            Self::Bgr24 => "BGR24",
        }
    }

    pub fn ffmpeg_pix_fmt(self) -> &'static str {
        match self {
            Self::Rgba => "rgba",
            Self::Bgr24 => "bgr24",
        }
    }

    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba => 4,
            Self::Bgr24 => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BroadcastVideoConfig {
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub pixel_format: VideoPixelFormat,
    pub video_bitrate_kbps: u32,
}

impl Default for BroadcastVideoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            width: 1280,
            height: 720,
            fps: 30,
            pixel_format: VideoPixelFormat::Rgba,
            video_bitrate_kbps: 4500,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BroadcastOverlayState {
    pub session_title: String,
    pub now_playing_deck: String,
    pub now_playing_artist: String,
    pub now_playing_title: String,
    pub now_playing_bpm: f32,
    pub now_playing_key: String,
    pub master_bpm: f32,
    pub timecode: String,
    /// Active stem pills in `[D][B][O][V]` order: `[Drums, Bass, Other, Vocals]`.
    pub active_stems: [bool; 4],
    pub meter_l: f32,
    pub meter_r: f32,
    pub lufs_integrated: f32,
    pub true_peak_dbtp: f32,
    pub spectrum_bands: [f32; 32],
    pub live_recording: bool,
}

impl Default for BroadcastOverlayState {
    fn default() -> Self {
        Self {
            session_title: "Combine Console Live Set".to_string(),
            now_playing_deck: "A".to_string(),
            now_playing_artist: String::new(),
            now_playing_title: "Standby - Waiting for Audio".to_string(),
            now_playing_bpm: 126.0,
            now_playing_key: String::new(),
            master_bpm: 126.0,
            timecode: "00:00:00:00".to_string(),
            active_stems: [false; 4],
            meter_l: 0.0,
            meter_r: 0.0,
            lufs_integrated: -14.0,
            true_peak_dbtp: -1.0,
            spectrum_bands: [0.08; 32],
            live_recording: false,
        }
    }
}

impl BroadcastOverlayState {
    /// Builds a live compositor overlay from a `TelemetrySnapshot` (`console-telemetry.json` or
    /// `PipeClient` named-pipe snapshot), pulling now-playing title/artist/BPM/key, active `[D][B][O][V]`
    /// stem states, and deck spectrum peaks.
    pub fn from_telemetry_snapshot(
        snap: &TelemetrySnapshot,
        session_title: &str,
        timecode: &str,
        rta_bands_db: Option<&[f32; 31]>,
        lufs_fallback: f32,
        true_peak_dbtp: f32,
        live_recording: bool,
    ) -> Self {
        let active_deck = snap.active_now_playing_deck();
        let (artist, title) = active_deck.map_or_else(
            || (String::new(), "Standby".to_string()),
            |d| {
                let (a, t) = d.parsed_artist_title();
                let clean_t = if t.is_empty() { "Standby".to_string() } else { t };
                (a, clean_t)
            },
        );
        let deck_id = active_deck.map_or_else(|| "A".to_string(), |d| d.id.clone());
        let deck_bpm = active_deck
            .map(|d| d.bpm)
            .filter(|&b| b > 0.0)
            .unwrap_or(snap.master_bpm);
        let deck_key = active_deck
            .map(|d| d.key_text.trim().to_string())
            .unwrap_or_default();

        let has_explicit_peaks = !snap.spectrum_peaks.is_empty()
            || snap
                .decks
                .iter()
                .any(|d| d.playing && !d.spectrum_peaks.is_empty());
        let mut spec = snap.composite_spectrum_peaks();
        if !has_explicit_peaks {
            if let Some(bands) = rta_bands_db {
                let rta_live = bands.iter().any(|&db| db > -58.0);
                if rta_live {
                    for (i, slot) in spec.iter_mut().enumerate() {
                        let db = bands[i.min(30)];
                        *slot = ((db + 72.0) / 72.0).clamp(0.03, 1.0);
                    }
                }
            }
        }

        Self {
            session_title: session_title.to_string(),
            now_playing_deck: deck_id,
            now_playing_artist: artist,
            now_playing_title: title,
            now_playing_bpm: deck_bpm,
            now_playing_key: deck_key,
            master_bpm: snap.master_bpm,
            timecode: timecode.to_string(),
            active_stems: snap.composite_stem_dbov(),
            meter_l: snap.master_level.clamp(0.0, 1.0),
            meter_r: (snap.master_level * 0.96).clamp(0.0, 1.0),
            lufs_integrated: snap.lufs.unwrap_or(lufs_fallback),
            true_peak_dbtp,
            spectrum_bands: spec,
            live_recording: live_recording || snap.recording,
        }
    }
}

/// Pure-Rust OBS-free software frame compositor rendering track info, spectrum bars,
/// active stem pills (`[D][B][O][V]`), and stereo L/R meters into raw `RGBA` or `BGR24` buffers.
pub struct BroadcastCompositor {
    width: u32,
    height: u32,
    pixel_format: VideoPixelFormat,
    frame_buf: Vec<u8>,
    overlay: BroadcastOverlayState,
}

impl BroadcastCompositor {
    pub fn new(width: u32, height: u32, pixel_format: VideoPixelFormat) -> Self {
        let w = width.clamp(320, 3840);
        let h = height.clamp(180, 2160);
        let bpp = pixel_format.bytes_per_pixel();
        Self {
            width: w,
            height: h,
            pixel_format,
            frame_buf: vec![0u8; (w as usize) * (h as usize) * bpp],
            overlay: BroadcastOverlayState::default(),
        }
    }

    #[allow(dead_code)]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[allow(dead_code)]
    pub fn height(&self) -> u32 {
        self.height
    }

    #[allow(dead_code)]
    pub fn pixel_format(&self) -> VideoPixelFormat {
        self.pixel_format
    }

    #[allow(dead_code)]
    pub fn overlay(&self) -> &BroadcastOverlayState {
        &self.overlay
    }

    /// Pulls live now-playing metadata, `[D][B][O][V]` stem states, and deck spectrum peaks from `snap`.
    pub fn sync_from_telemetry(
        &mut self,
        snap: &TelemetrySnapshot,
        session_title: Option<&str>,
        timecode: Option<&str>,
    ) {
        let sess = session_title.unwrap_or(&self.overlay.session_title);
        let tc = timecode.unwrap_or(&self.overlay.timecode);
        self.overlay = BroadcastOverlayState::from_telemetry_snapshot(
            snap,
            sess,
            tc,
            None,
            self.overlay.lufs_integrated,
            self.overlay.true_peak_dbtp,
            self.overlay.live_recording,
        );
    }

    /// Pulls the latest `TelemetrySnapshot` directly from `PipeClient` (`\\.\pipe\combine-engine`).
    #[allow(dead_code)]
    pub fn sync_from_pipe(
        &mut self,
        pipe: &PipeClient,
        session_title: Option<&str>,
        timecode: Option<&str>,
    ) -> bool {
        let Some(snap) = pipe.latest_snapshot() else {
            return false;
        };
        self.sync_from_telemetry(&snap, session_title, timecode);
        true
    }

    /// Renders the currently synced `overlay` into the compositor pixel buffer.
    #[allow(dead_code)]
    pub fn render_current(&mut self, frame_idx: u64) -> &[u8] {
        let overlay = self.overlay.clone();
        self.render_frame(&overlay, frame_idx)
    }

    /// Automatically pulls `snap` into the overlay and renders the frame buffer.
    #[allow(dead_code)]
    pub fn render_from_telemetry(&mut self, snap: &TelemetrySnapshot, frame_idx: u64) -> &[u8] {
        self.sync_from_telemetry(snap, None, None);
        self.render_current(frame_idx)
    }

    /// Pulls the latest snapshot from `pipe` (if available) and renders the frame buffer.
    #[allow(dead_code)]
    pub fn render_from_pipe(&mut self, pipe: &PipeClient, frame_idx: u64) -> &[u8] {
        let _ = self.sync_from_pipe(pipe, None, None);
        self.render_current(frame_idx)
    }

    #[inline]
    fn put_px(&mut self, x: i32, y: i32, rgb: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx_px = (y as usize) * (self.width as usize) + (x as usize);
        match self.pixel_format {
            VideoPixelFormat::Rgba => {
                let off = idx_px * 4;
                self.frame_buf[off] = rgb[0];
                self.frame_buf[off + 1] = rgb[1];
                self.frame_buf[off + 2] = rgb[2];
                self.frame_buf[off + 3] = 255;
            }
            VideoPixelFormat::Bgr24 => {
                let off = idx_px * 3;
                self.frame_buf[off] = rgb[2];
                self.frame_buf[off + 1] = rgb[1];
                self.frame_buf[off + 2] = rgb[0];
            }
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3]) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width as i32);
        let y1 = (y + h).min(self.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.put_px(px, py, rgb);
            }
        }
    }

    fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3]) {
        if w <= 1 || h <= 1 {
            return;
        }
        self.fill_rect(x, y, w, 1, rgb);
        self.fill_rect(x, y + h - 1, w, 1, rgb);
        self.fill_rect(x, y, 1, h, rgb);
        self.fill_rect(x + w - 1, y, 1, h, rgb);
    }

    fn draw_text(&mut self, x: i32, y: i32, scale: i32, text: &str, rgb: [u8; 3]) {
        let sc = scale.max(1);
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = bitmap_glyph_5x7(ch);
            for (row, &bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        self.fill_rect(
                            cursor_x + (col as i32) * sc,
                            y + (row as i32) * sc,
                            sc,
                            sc,
                            rgb,
                        );
                    }
                }
            }
            cursor_x += 6 * sc;
            if cursor_x >= self.width as i32 - 8 {
                break;
            }
        }
    }

    fn draw_pill(&mut self, x: i32, y: i32, w: i32, h: i32, fill: [u8; 3], border: [u8; 3], label: &str, ink: [u8; 3]) {
        self.fill_rect(x, y, w, h, fill);
        self.stroke_rect(x, y, w, h, border);
        let sc = ((h - 6) / 7).max(1);
        let ty = y + (h - 7 * sc) / 2;
        self.draw_text(x + 8, ty, sc, label, ink);
    }

    /// Renders a complete live broadcast frame and returns the raw `RGBA` or `BGR24` pixel slice.
    pub fn render_frame(&mut self, overlay: &BroadcastOverlayState, frame_idx: u64) -> &[u8] {
        self.overlay = overlay.clone();
        let w = self.width as i32;
        let h = self.height as i32;
        let bg = [0x0F, 0x10, 0x13];
        let panel = [0x15, 0x17, 0x1B];
        let panel_raise = [0x1E, 0x21, 0x27];
        let divider = [0x28, 0x2C, 0x34];
        let text_col = [0xE8, 0xE9, 0xEB];
        let muted = [0x8A, 0x8F, 0x98];
        let cyan = [0x38, 0xBD, 0xF8];
        let purple = [0x9B, 0x7B, 0xFF];
        let green = [0x5C, 0xC9, 0x8A];
        let amber = [0xE3, 0xC0, 0x6A];
        let red = [0xF2, 0x55, 0x50];

        // Clear backdrop.
        self.fill_rect(0, 0, w, h, bg);

        let pad = (w / 48).max(10);
        let hdr_h = (h / 9).max(48);
        let scale_lg = (h / 240).max(2);
        let scale_md = (h / 320).max(2);
        let scale_sm = (h / 450).max(1);

        // 1. Header bar: session title, LIVE badge, BPM & Timecode.
        self.fill_rect(pad, pad, w - pad * 2, hdr_h, panel);
        self.stroke_rect(pad, pad, w - pad * 2, hdr_h, divider);
        let live_pill_w = 72 * scale_sm;
        let live_fill = if overlay.live_recording || (frame_idx / 15).is_multiple_of(2) {
            [0x3A, 0x1E, 0x1C]
        } else {
            [0x28, 0x16, 0x16]
        };
        self.draw_pill(
            pad + 12,
            pad + (hdr_h - 26) / 2,
            live_pill_w,
            26,
            live_fill,
            red,
            "LIVE",
            red,
        );
        self.draw_text(
            pad + 24 + live_pill_w,
            pad + (hdr_h - 7 * scale_md) / 2,
            scale_md,
            &overlay.session_title,
            text_col,
        );
        let disp_bpm = if overlay.now_playing_bpm > 0.0 {
            overlay.now_playing_bpm
        } else {
            overlay.master_bpm
        };
        let key_part = if overlay.now_playing_key.trim().is_empty() {
            String::new()
        } else {
            format!("  KEY {}", overlay.now_playing_key.trim())
        };
        let meta_txt = format!("{disp_bpm:.1} BPM{key_part}  {}", overlay.timecode);
        let meta_x = (w - pad - (meta_txt.len() as i32) * 6 * scale_sm - 14).max(pad + 240);
        self.draw_text(meta_x, pad + (hdr_h - 7 * scale_sm) / 2, scale_sm, &meta_txt, cyan);

        // 2. Now-Playing Track card + Active Stem Pills.
        let np_y = pad * 2 + hdr_h;
        let np_h = (h / 4).max(88);
        let meter_col_w = (w / 6).max(96);
        let main_w = (w - pad * 3 - meter_col_w).max(200);
        self.fill_rect(pad, np_y, main_w, np_h, panel);
        self.stroke_rect(pad, np_y, main_w, np_h, divider);

        let header_line = if overlay.now_playing_key.trim().is_empty() {
            format!("NOW PLAYING  {disp_bpm:.1} BPM")
        } else {
            format!("NOW PLAYING  {disp_bpm:.1} BPM  KEY {}", overlay.now_playing_key.trim())
        };
        self.draw_text(pad + 14, np_y + 10, scale_sm, &header_line, muted);
        let track_disp = if overlay.now_playing_artist.trim().is_empty() {
            overlay.now_playing_title.clone()
        } else {
            format!(
                "{} - {}",
                overlay.now_playing_artist.trim(),
                overlay.now_playing_title
            )
        };
        let deck_line = format!("DECK {} - {}", overlay.now_playing_deck, track_disp);
        self.draw_text(pad + 14, np_y + 26, scale_lg, &deck_line, text_col);

        // Stem Pills in [D][B][O][V] order: DRUMS, BASS, OTHER, VOCALS
        let stem_labels = ["[D] DRUMS", "[B] BASS", "[O] OTHER", "[V] VOCALS"];
        let stem_cols = [cyan, green, amber, purple];
        let pill_y = np_y + np_h - 36;
        let pill_w = ((main_w - 28 - 30) / 4).max(60);
        for (i, &lbl) in stem_labels.iter().enumerate() {
            let active = overlay.active_stems[i];
            let px = pad + 14 + (i as i32) * (pill_w + 10);
            let col = stem_cols[i];
            let (fill, border, ink) = if active {
                ([col[0] / 4, col[1] / 4, col[2] / 4], col, col)
            } else {
                (panel_raise, divider, muted)
            };
            self.draw_pill(px, pill_y, pill_w, 24, fill, border, lbl, ink);
        }

        // 3. Spectrum Analyzer Bars.
        let spec_y = np_y + np_h + pad;
        let spec_h = (h - spec_y - pad).max(80);
        self.fill_rect(pad, spec_y, main_w, spec_h, panel);
        self.stroke_rect(pad, spec_y, main_w, spec_h, divider);
        self.draw_text(pad + 14, spec_y + 10, scale_sm, "SPECTRUM", muted);

        let bars = overlay.spectrum_bands.len() as i32;
        let inner_x = pad + 14;
        let inner_w = (main_w - 28).max(32);
        let inner_y = spec_y + 28;
        let inner_h = (spec_h - 40).max(20);
        let step_w = (inner_w / bars).max(4);
        let bar_w = (step_w - 3).max(2);
        for (i, &val) in overlay.spectrum_bands.iter().enumerate() {
            let norm = val.clamp(0.02, 1.0);
            let bh = ((norm * inner_h as f32).round() as i32).clamp(2, inner_h);
            let bx = inner_x + (i as i32) * step_w;
            let by = inner_y + inner_h - bh;
            let col = if norm > 0.82 {
                red
            } else if norm > 0.60 {
                amber
            } else {
                cyan
            };
            self.fill_rect(bx, inner_y, bar_w, inner_h, panel_raise);
            self.fill_rect(bx, by, bar_w, bh, col);
        }

        // 4. Console L/R Stereo Meters + LUFS / True Peak panel.
        let mx = pad * 2 + main_w;
        let my = np_y;
        let mh = (h - my - pad).max(160);
        self.fill_rect(mx, my, meter_col_w, mh, panel);
        self.stroke_rect(mx, my, meter_col_w, mh, divider);
        self.draw_text(mx + 12, my + 12, scale_sm, "CONSOLE L/R", muted);

        let bar_area_h = (mh - 92).max(60);
        let bar_area_y = my + 32;
        let ch_w = ((meter_col_w - 36) / 2).max(14);
        let levels = [("L", overlay.meter_l), ("R", overlay.meter_r)];
        let segs = 20i32;
        let seg_gap = 2;
        let seg_h = ((bar_area_h - seg_gap * (segs - 1)) / segs).max(2);
        for (ch_idx, &(ch_lbl, lvl)) in levels.iter().enumerate() {
            let cx = mx + 12 + (ch_idx as i32) * (ch_w + 12);
            let active_segs = (lvl.clamp(0.0, 1.0) * segs as f32).round() as i32;
            for s in 0..segs {
                let frac = (s + 1) as f32 / segs as f32;
                let scol = if frac > 0.85 {
                    red
                } else if frac > 0.65 {
                    amber
                } else {
                    green
                };
                let sy = bar_area_y + bar_area_h - (s + 1) * (seg_h + seg_gap);
                let fill = if s < active_segs { scol } else { panel_raise };
                self.fill_rect(cx, sy, ch_w, seg_h, fill);
            }
            self.draw_text(cx + ch_w / 3, bar_area_y + bar_area_h + 6, scale_sm, ch_lbl, text_col);
        }

        let lufs_y = my + mh - 42;
        self.draw_text(
            mx + 10,
            lufs_y,
            scale_sm,
            &format!("{:.1} LUFS", overlay.lufs_integrated),
            cyan,
        );
        self.draw_text(
            mx + 10,
            lufs_y + 16,
            scale_sm,
            &format!("{:.1} dBTP", overlay.true_peak_dbtp),
            amber,
        );

        &self.frame_buf
    }
}

/// Minimal 5x7 uppercase/ASCII bitmap glyphs for OBS-free broadcast frame rendering.
fn bitmap_glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x10, 0x1E, 0x01, 0x01, 0x1E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x04],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        ' ' => [0x00; 7],
        _ => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BroadcastConfig {
    pub platform: StreamPlatform,
    pub ingest_url: String,
    /// Never serialized in plaintext JSON (protected via Windows Credential Manager / DPAPI).
    #[serde(default, skip_serializing)]
    pub stream_key: String,
    pub stream_key_profile: String,
    pub stream_key_stored: bool,
    pub stream_key_dpapi_fallback: Option<String>,
    pub tcp_fallback_addr: Option<SocketAddr>,
    pub enable_ffmpeg: bool,
    pub ffmpeg_path: PathBuf,
    pub vod_dir: Option<PathBuf>,
    pub vod_backup_dir: Option<PathBuf>,
    pub session_title: String,
    pub sample_rate: u32,
    pub audio_bitrate_kbps: u32,
    pub video: BroadcastVideoConfig,
}

impl fmt::Debug for BroadcastConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BroadcastConfig")
            .field("platform", &self.platform)
            .field("ingest_url", &self.ingest_url)
            .field("stream_key", &mask_stream_key(&self.stream_key))
            .field("stream_key_profile", &self.stream_key_profile)
            .field("stream_key_stored", &self.stream_key_stored)
            .field(
                "stream_key_dpapi_fallback",
                &self.stream_key_dpapi_fallback.as_ref().map(|_| "***DPAPI***"),
            )
            .field("tcp_fallback_addr", &self.tcp_fallback_addr)
            .field("enable_ffmpeg", &self.enable_ffmpeg)
            .field("ffmpeg_path", &self.ffmpeg_path)
            .field("vod_dir", &self.vod_dir)
            .field("vod_backup_dir", &self.vod_backup_dir)
            .field("session_title", &self.session_title)
            .field("sample_rate", &self.sample_rate)
            .field("audio_bitrate_kbps", &self.audio_bitrate_kbps)
            .field("video", &self.video)
            .finish()
    }
}

impl Default for BroadcastConfig {
    fn default() -> Self {
        Self {
            platform: StreamPlatform::YouTube,
            ingest_url: StreamPlatform::YouTube.default_ingest_url().to_string(),
            stream_key: String::new(),
            stream_key_profile: "default".to_string(),
            stream_key_stored: false,
            stream_key_dpapi_fallback: None,
            tcp_fallback_addr: None,
            enable_ffmpeg: false,
            ffmpeg_path: PathBuf::from("ffmpeg"),
            vod_dir: Some(crate::foh_io::default_recordings_dir().join("vod-archives")),
            vod_backup_dir: None,
            session_title: "Combine Console Live Set".to_string(),
            sample_rate: 48_000,
            audio_bitrate_kbps: 256,
            video: BroadcastVideoConfig::default(),
        }
    }
}

pub fn default_broadcast_config_path() -> PathBuf {
    crate::telemetry::combine_data_dir().join("console-broadcast.json")
}

impl BroadcastConfig {
    pub fn full_target_url(&self) -> String {
        let base = self.ingest_url.trim().trim_end_matches('/');
        let key = self.stream_key.trim();
        if key.is_empty() || matches!(self.platform, StreamPlatform::Srt | StreamPlatform::TcpRawOnly) {
            base.to_string()
        } else {
            format!("{base}/{key}")
        }
    }

    pub fn redacted_target_url(&self) -> String {
        let base = self.ingest_url.trim().trim_end_matches('/');
        let key = self.stream_key.trim();
        if key.is_empty() || matches!(self.platform, StreamPlatform::Srt | StreamPlatform::TcpRawOnly) {
            base.to_string()
        } else {
            format!("{base}/***")
        }
    }

    pub fn masked_stream_key(&self) -> String {
        mask_stream_key(&self.stream_key)
    }

    pub fn redact_text(&self, text: &str) -> String {
        redact_secret_text(text, &self.stream_key)
    }

    /// Saves config to JSON without ever writing plaintext `stream_key` to disk.
    /// The secret is stored in Windows Credential Manager (primary) or DPAPI envelope.
    pub fn save_to_path(&mut self, path: &Path) -> Result<(), String> {
        let profile = if self.stream_key_profile.trim().is_empty() {
            "default".to_string()
        } else {
            self.stream_key_profile.trim().to_string()
        };
        self.stream_key_profile = profile.clone();
        let trimmed = self.stream_key.trim().to_string();
        if trimmed.is_empty() {
            delete_stream_key(&profile);
            self.stream_key_stored = false;
            self.stream_key_dpapi_fallback = None;
        } else {
            self.stream_key_dpapi_fallback = save_stream_key(&profile, &trimmed)?;
            self.stream_key_stored = true;
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Create broadcast config dir failed: {e}"))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialize broadcast config failed: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Write broadcast config failed: {e}"))?;
        Ok(())
    }

    /// Loads config from JSON, retrieving `stream_key` from WinCred/DPAPI and automatically
    /// migrating any legacy plaintext `"stream_key"` entry out of JSON.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Read broadcast config failed: {e}"))?;
        let mut cfg: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("Parse broadcast config failed: {e}"))?;
        let had_legacy_plaintext = !cfg.stream_key.trim().is_empty();
        if had_legacy_plaintext {
            // Migrate legacy plaintext key immediately into WinCred/DPAPI and scrub JSON on disk.
            cfg.save_to_path(path)?;
        } else if cfg.stream_key_stored || cfg.stream_key_dpapi_fallback.is_some() {
            if let Some(secret) = load_stream_key(
                &cfg.stream_key_profile,
                cfg.stream_key_dpapi_fallback.as_deref(),
            ) {
                cfg.stream_key = secret;
            }
        }
        Ok(cfg)
    }

    pub fn clear_protected_key(&mut self, path: Option<&Path>) -> Result<(), String> {
        delete_stream_key(&self.stream_key_profile);
        self.stream_key.clear();
        self.stream_key_stored = false;
        self.stream_key_dpapi_fallback = None;
        if let Some(p) = path {
            if p.is_file() {
                self.save_to_path(p)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BroadcastStatus {
    pub active: bool,
    pub streaming_ffmpeg: bool,
    pub streaming_tcp: bool,
    pub archiving_vod: bool,
    pub vod_failover_active: bool,
    pub ffmpeg_available: bool,
    pub compositor_active: bool,
    pub video_frames_rendered: u64,
    pub frames_processed: u64,
    pub bytes_streamed: u64,
    pub bytes_archived: u64,
    pub vod_backup_bytes_archived: u64,
    pub vod_wav_path: Option<PathBuf>,
    pub vod_backup_wav_path: Option<PathBuf>,
    pub chapters_path: Option<PathBuf>,
    pub cue_path: Option<PathBuf>,
    pub metadata_path: Option<PathBuf>,
    pub status_note: String,
    pub last_error: Option<String>,
    pub vod_backup_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VodMetadataSidecar {
    pub session_title: String,
    pub platform: String,
    pub target_redacted: String,
    pub created_epoch_secs: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub total_frames: u64,
    pub duration_secs: f64,
    pub wav_file: String,
    pub chapters_txt_file: String,
    #[serde(default)]
    pub cue_sheet_file: String,
    pub chapters: CueChapterIndex,
}

/// Checks whether an `ffmpeg` executable is callable without blocking UI.
pub fn probe_ffmpeg_available(ffmpeg_path: &std::path::Path) -> bool {
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.status().is_ok_and(|s| s.success())
}

/// Builds deterministic `ffmpeg` CLI arguments for audio-only or OBS-free AV compositor streaming.
pub fn build_ffmpeg_args(
    cfg: &BroadcastConfig,
    audio_pipe_path: Option<&str>,
) -> Result<Vec<String>, String> {
    if matches!(cfg.platform, StreamPlatform::TcpRawOnly) {
        return Err("Platform set to Raw TCP only".into());
    }
    let target = cfg.full_target_url();
    if target.is_empty() {
        return Err("Ingest URL is empty".into());
    }
    let sr_str = cfg.sample_rate.max(8_000).to_string();
    let abitrate_str = format!("{}k", cfg.audio_bitrate_kbps.clamp(64, 512));

    if !cfg.video.enabled {
        return Ok(vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-f".into(),
            "s24le".into(),
            "-ar".into(),
            sr_str,
            "-ac".into(),
            "2".into(),
            "-i".into(),
            "pipe:0".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            abitrate_str,
            "-f".into(),
            cfg.platform.ffmpeg_muxer().into(),
            target,
        ]);
    }

    let audio_in = audio_pipe_path.unwrap_or("pipe:3");
    let w = cfg.video.width.clamp(320, 3840);
    let h = cfg.video.height.clamp(180, 2160);
    let fps = cfg.video.fps.clamp(5, 60);
    let gop = (fps * 2).to_string();
    let vbitrate = format!("{}k", cfg.video.video_bitrate_kbps.clamp(500, 25_000));

    Ok(vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pixel_format".into(),
        cfg.video.pixel_format.ffmpeg_pix_fmt().into(),
        "-video_size".into(),
        format!("{w}x{h}"),
        "-framerate".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
        "-f".into(),
        "s24le".into(),
        "-ar".into(),
        sr_str,
        "-ac".into(),
        "2".into(),
        "-i".into(),
        audio_in.to_string(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-tune".into(),
        "zerolatency".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-b:v".into(),
        vbitrate,
        "-g".into(),
        gop,
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        abitrate_str,
        "-f".into(),
        cfg.platform.ffmpeg_muxer().into(),
        target,
    ])
}

#[cfg(windows)]
mod win_audio_pipe {
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;

    const PIPE_ACCESS_OUTBOUND: u32 = 0x0000_0002;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buf: u32,
            in_buf: u32,
            timeout: u32,
            sec_attrs: *mut c_void,
        ) -> *mut c_void;
        fn ConnectNamedPipe(pipe: *mut c_void, overlapped: *mut c_void) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }

    pub struct AudioPipeServer {
        raw_handle: *mut c_void,
    }

    impl AudioPipeServer {
        pub fn create(pipe_name: String) -> Result<Self, String> {
            let wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
            let handle = unsafe {
                CreateNamedPipeW(
                    wide.as_ptr(),
                    PIPE_ACCESS_OUTBOUND,
                    PIPE_TYPE_BYTE | PIPE_WAIT,
                    1,
                    65_536,
                    0,
                    1_000,
                    std::ptr::null_mut(),
                )
            };
            let invalid = -1isize as *mut c_void;
            if handle == invalid || handle.is_null() {
                return Err(format!(
                    "CreateNamedPipeW failed ({})",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(Self { raw_handle: handle })
        }

        pub fn wait_for_ffmpeg(self) -> Result<File, String> {
            let ok = unsafe { ConnectNamedPipe(self.raw_handle, std::ptr::null_mut()) };
            if ok == 0 {
                let err = std::io::Error::last_os_error();
                // ERROR_PIPE_CONNECTED (535) means ffmpeg connected before ConnectNamedPipe ran.
                if err.raw_os_error() != Some(535) {
                    unsafe {
                        CloseHandle(self.raw_handle);
                    }
                    return Err(format!("ConnectNamedPipe failed: {err}"));
                }
            }
            let file = unsafe { File::from_raw_handle(self.raw_handle) };
            Ok(file)
        }
    }
}

pub struct BroadcastWorker {
    pub config: BroadcastConfig,
    status: Arc<Mutex<BroadcastStatus>>,
    chapters_src: Arc<Mutex<CueChapterIndex>>,
    overlay_src: Arc<Mutex<BroadcastOverlayState>>,
    stop_flag: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
}

impl BroadcastWorker {
    pub fn new(chapters_src: Arc<Mutex<CueChapterIndex>>) -> Self {
        let def_path = default_broadcast_config_path();
        let cfg = if def_path.is_file() {
            BroadcastConfig::load_from_path(&def_path).unwrap_or_default()
        } else {
            BroadcastConfig::default()
        };
        let ffmpeg_ok = probe_ffmpeg_available(&cfg.ffmpeg_path);
        Self {
            config: cfg,
            status: Arc::new(Mutex::new(BroadcastStatus {
                ffmpeg_available: ffmpeg_ok,
                status_note: if ffmpeg_ok {
                    "Standby — ffmpeg ready".to_string()
                } else {
                    "Standby — ffmpeg not found (VOD + TCP fallback available)".to_string()
                },
                ..Default::default()
            })),
            chapters_src,
            overlay_src: Arc::new(Mutex::new(BroadcastOverlayState::default())),
            stop_flag: None,
            join: None,
        }
    }

    pub fn update_overlay(&self, overlay: BroadcastOverlayState) {
        if let Ok(mut g) = self.overlay_src.lock() {
            *g = overlay;
        }
    }

    /// Automatically pulls live now-playing title/artist/BPM/key, `[D][B][O][V]` stem states,
    /// and deck spectrum peaks from `TelemetrySnapshot` into the compositor overlay state.
    pub fn update_from_telemetry(
        &self,
        snap: &TelemetrySnapshot,
        timecode: &str,
        rta_bands_db: Option<&[f32; 31]>,
        lufs_fallback: f32,
        true_peak_dbtp: f32,
        live_recording: bool,
    ) {
        let overlay = BroadcastOverlayState::from_telemetry_snapshot(
            snap,
            &self.config.session_title,
            timecode,
            rta_bands_db,
            lufs_fallback,
            true_peak_dbtp,
            live_recording,
        );
        self.update_overlay(overlay);
    }

    /// Pulls the latest snapshot directly from `PipeClient` into the compositor overlay state.
    #[allow(dead_code)]
    pub fn update_from_pipe(&self, pipe: &PipeClient, timecode: &str) -> bool {
        let Some(snap) = pipe.latest_snapshot() else {
            return false;
        };
        self.update_from_telemetry(&snap, timecode, None, -14.0, -1.0, snap.recording);
        true
    }

    #[allow(dead_code)]
    pub fn refresh_ffmpeg_probe(&self) {
        let ok = probe_ffmpeg_available(&self.config.ffmpeg_path);
        if let Ok(mut g) = self.status.lock() {
            g.ffmpeg_available = ok;
        }
    }

    pub fn status(&self) -> BroadcastStatus {
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Exports current YouTube-ready chapters (`chapters.txt`, `chapters.cue`, `vod_metadata.json`).
    pub fn export_chapters_manifest(&self, out_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
        let chap = self.chapters_src.lock().map(|g| g.clone()).unwrap_or_default();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (chapters_txt_path, cue_path, metadata_path) =
            write_vod_sidecars(out_dir, &self.config, &chap, ts, 0)?;
        if let Ok(mut g) = self.status.lock() {
            g.chapters_path = Some(chapters_txt_path.clone());
            g.cue_path = Some(cue_path);
            g.metadata_path = Some(metadata_path.clone());
        }
        Ok((chapters_txt_path, metadata_path))
    }

    pub fn start(&mut self, mastered_ring: Arc<TapRing>) -> Result<(), String> {
        self.stop();

        let cfg = self.config.clone();
        if cfg.vod_dir.is_none()
            && cfg.vod_backup_dir.is_none()
            && cfg.tcp_fallback_addr.is_none()
            && !cfg.enable_ffmpeg
        {
            return Err("Enable VOD archive, backup VOD, TCP fallback, or ffmpeg stream target".into());
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let status = Arc::clone(&self.status);
        let chapters_src = Arc::clone(&self.chapters_src);
        let overlay_src = Arc::clone(&self.overlay_src);

        {
            let mut g = status.lock().unwrap();
            *g = BroadcastStatus {
                active: true,
                ffmpeg_available: g.ffmpeg_available,
                status_note: "Starting broadcast & dual-disk VOD offload…".to_string(),
                ..Default::default()
            };
        }

        let join = std::thread::Builder::new()
            .name("console-broadcast-vod".into())
            .spawn(move || {
                run_broadcast_worker(cfg, mastered_ring, chapters_src, overlay_src, stop_clone, status);
            })
            .map_err(|e| format!("Failed to spawn broadcast worker: {e}"))?;

        self.stop_flag = Some(stop);
        self.join = Some(join);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Ok(mut g) = self.status.lock() {
            g.active = false;
            g.streaming_ffmpeg = false;
            g.streaming_tcp = false;
            g.archiving_vod = false;
            g.compositor_active = false;
        }
    }
}

impl Drop for BroadcastWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn write_vod_sidecars(
    out_dir: &Path,
    cfg: &BroadcastConfig,
    chap: &CueChapterIndex,
    created_epoch_secs: u64,
    total_frames: u64,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed creating VOD manifest dir {}: {e}", out_dir.display()))?;
    let sr = cfg.sample_rate.max(8_000);
    let chapters_txt_path = out_dir.join("chapters.txt");
    let cue_path = out_dir.join("chapters.cue");
    let metadata_path = out_dir.join("vod_metadata.json");

    fs::write(&chapters_txt_path, chap.export_chapters_txt())
        .map_err(|e| format!("Failed writing {}: {e}", chapters_txt_path.display()))?;
    fs::write(&cue_path, chap.export_cue("vod_master_24bit.wav"))
        .map_err(|e| format!("Failed writing {}: {e}", cue_path.display()))?;

    let meta = VodMetadataSidecar {
        session_title: cfg.session_title.clone(),
        platform: cfg.platform.label().to_string(),
        target_redacted: cfg.redacted_target_url(),
        created_epoch_secs,
        sample_rate: sr,
        channels: 2,
        bits_per_sample: 24,
        total_frames,
        duration_secs: total_frames as f64 / sr as f64,
        wav_file: "vod_master_24bit.wav".to_string(),
        chapters_txt_file: "chapters.txt".to_string(),
        cue_sheet_file: "chapters.cue".to_string(),
        chapters: chap.clone(),
    };
    let json = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("Failed serializing VOD metadata: {e}"))?;
    fs::write(&metadata_path, json)
        .map_err(|e| format!("Failed writing {}: {e}", metadata_path.display()))?;
    Ok((chapters_txt_path, cue_path, metadata_path))
}

struct FfmpegStreamHandles {
    child: Child,
    stdin: ChildStdin,
    audio_pipe: Option<File>,
}

fn spawn_ffmpeg_stream(cfg: &BroadcastConfig) -> Result<FfmpegStreamHandles, String> {
    if !cfg.video.enabled {
        let args = build_ffmpeg_args(cfg, None)?;
        let mut cmd = Command::new(&cfg.ffmpeg_path);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            cfg.redact_text(&format!(
                "ffmpeg spawn failed ({}): {e}",
                cfg.ffmpeg_path.display()
            ))
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
        return Ok(FfmpegStreamHandles {
            child,
            stdin,
            audio_pipe: None,
        });
    }

    #[cfg(windows)]
    {
        let seq = NEXT_PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
        let pipe_name = format!(
            r"\\.\pipe\combine-console-bcast-pcm-{}-{}",
            std::process::id(),
            seq
        );
        let server = win_audio_pipe::AudioPipeServer::create(pipe_name.clone())?;
        let args = build_ffmpeg_args(cfg, Some(&pipe_name))?;
        let mut cmd = Command::new(&cfg.ffmpeg_path);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            cfg.redact_text(&format!(
                "ffmpeg AV spawn failed ({}): {e}",
                cfg.ffmpeg_path.display()
            ))
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "ffmpeg video stdin unavailable".to_string())?;
        let audio_pipe = server.wait_for_ffmpeg().map_err(|e| {
            let _ = child.kill();
            let _ = child.wait();
            e
        })?;
        Ok(FfmpegStreamHandles {
            child,
            stdin,
            audio_pipe: Some(audio_pipe),
        })
    }

    #[cfg(not(windows))]
    {
        Err("OBS-free AV dual-pipe ffmpeg requires Windows named pipes".into())
    }
}

fn run_broadcast_worker(
    cfg: BroadcastConfig,
    ring: Arc<TapRing>,
    chapters_src: Arc<Mutex<CueChapterIndex>>,
    overlay_src: Arc<Mutex<BroadcastOverlayState>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<BroadcastStatus>>,
) {
    let sr = cfg.sample_rate.max(8_000);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    // 1. Primary + Backup Failover VOD Archive writers.
    let session_dir = cfg
        .vod_dir
        .as_ref()
        .map(|base| base.join(format!("vod-{ts}")));
    let vod_wav_path = session_dir
        .as_ref()
        .map(|d| d.join("vod_master_24bit.wav"));
    let mut vod_writer: Option<BufWriter<File>> = match vod_wav_path.as_ref() {
        Some(p) => match open_wav_writer_24_channels(p, sr, 2) {
            Ok(w) => Some(w),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(cfg.redact_text(&e));
                }
                None
            }
        },
        None => None,
    };

    let backup_dir = cfg
        .vod_backup_dir
        .as_ref()
        .map(|base| base.join(format!("vod-{ts}")));
    let backup_wav_path = backup_dir
        .as_ref()
        .map(|d| d.join("vod_master_24bit.wav"));
    let mut backup_writer: Option<BufWriter<File>> = match backup_wav_path.as_ref() {
        Some(p) => match open_wav_writer_24_channels(p, sr, 2) {
            Ok(w) => Some(w),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.vod_backup_error = Some(cfg.redact_text(&e));
                }
                None
            }
        },
        None => None,
    };
    let initial_failover =
        cfg.vod_dir.is_some() && vod_writer.is_none() && backup_writer.is_some();

    // 2. Optional ffmpeg stream child (audio-only or OBS-free AV compositor).
    let ffmpeg_avail = probe_ffmpeg_available(&cfg.ffmpeg_path);
    let mut ffmpeg_proc: Option<FfmpegStreamHandles> = if cfg.enable_ffmpeg {
        match spawn_ffmpeg_stream(&cfg) {
            Ok(handles) => Some(handles),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(cfg.redact_text(&format!(
                        "ffmpeg offline/absent — fallback active: {e}"
                    )));
                }
                None
            }
        }
    } else {
        None
    };

    // 3. Optional raw TCP fallback sink.
    let mut tcp_sink = match cfg.tcp_fallback_addr {
        Some(addr) => match TcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
            Ok(s) => {
                let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
                Some(s)
            }
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(cfg.redact_text(&format!("TCP broadcast connect failed: {e}")));
                }
                None
            }
        },
        None => None,
    };

    let mut compositor = cfg
        .video
        .enabled
        .then(|| BroadcastCompositor::new(cfg.video.width, cfg.video.height, cfg.video.pixel_format));
    let frame_interval = Duration::from_secs_f64(1.0 / (cfg.video.fps.clamp(5, 60) as f64));
    let mut last_video_frame = Instant::now() - frame_interval;
    let mut video_frames_rendered: u64 = 0;

    {
        let mut g = status.lock().unwrap();
        g.ffmpeg_available = ffmpeg_avail;
        g.streaming_ffmpeg = ffmpeg_proc.is_some();
        g.streaming_tcp = tcp_sink.is_some();
        g.archiving_vod = vod_writer.is_some() || backup_writer.is_some();
        g.vod_failover_active = initial_failover;
        g.compositor_active = compositor.is_some() && ffmpeg_proc.is_some();
        g.vod_wav_path = vod_wav_path.clone();
        g.vod_backup_wav_path = backup_wav_path.clone();
        g.status_note = match (g.streaming_ffmpeg, g.streaming_tcp, g.archiving_vod) {
            (true, _, true) => format!("Streaming {} + archiving VOD", cfg.platform.label()),
            (true, _, false) => format!("Streaming {} live", cfg.platform.label()),
            (false, true, true) => "Raw TCP offload + archiving VOD".to_string(),
            (false, true, false) => "Raw TCP offload active".to_string(),
            (false, false, true) => {
                if initial_failover {
                    "VOD failover active on backup disk".to_string()
                } else {
                    "Archiving VOD locally (stream offline)".to_string()
                }
            }
            (false, false, false) => "Idle — no active sink".to_string(),
        };
    }

    let mut batch = Vec::with_capacity(2048);
    let mut pcm_bytes = Vec::with_capacity(2048 * 6);
    let mut total_frames: u64 = 0;
    let mut bytes_archived: u64 = 0;
    let mut backup_bytes_archived: u64 = 0;
    let mut bytes_streamed: u64 = 0;

    loop {
        // Tick OBS-free video frame compositor at configured FPS when AV ffmpeg is connected.
        if let (Some(comp), Some(handles)) = (compositor.as_mut(), ffmpeg_proc.as_mut()) {
            if handles.audio_pipe.is_some() && last_video_frame.elapsed() >= frame_interval {
                let overlay = overlay_src.lock().map(|g| g.clone()).unwrap_or_default();
                let raw_frame = comp.render_frame(&overlay, video_frames_rendered);
                if let Err(e) = handles.stdin.write_all(raw_frame) {
                    let _ = handles.child.kill();
                    let _ = handles.child.wait();
                    ffmpeg_proc = None;
                    if let Ok(mut g) = status.lock() {
                        g.streaming_ffmpeg = false;
                        g.compositor_active = false;
                        g.last_error = Some(cfg.redact_text(&format!("ffmpeg video pipe closed: {e}")));
                    }
                } else {
                    video_frames_rendered += 1;
                    last_video_frame = Instant::now();
                    if let Ok(mut g) = status.lock() {
                        g.video_frames_rendered = video_frames_rendered;
                    }
                }
            }
        }

        batch.clear();
        let popped = ring.pop_batch(&mut batch, 2048);
        if popped > 0 {
            pcm_bytes.clear();
            for &(l, r) in &batch {
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(l));
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(r));
            }
            total_frames += popped as u64;

            if let Some(ref mut w) = vod_writer {
                if let Err(e) = w.write_all(&pcm_bytes) {
                    vod_writer = None;
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(cfg.redact_text(&format!("Primary VOD write failed: {e}")));
                        if backup_writer.is_some() {
                            g.vod_failover_active = true;
                            g.status_note = "Primary VOD fault — failover active on backup disk".into();
                        } else {
                            g.archiving_vod = false;
                        }
                    }
                } else {
                    bytes_archived += pcm_bytes.len() as u64;
                }
            }

            if let Some(ref mut bw) = backup_writer {
                if let Err(e) = bw.write_all(&pcm_bytes) {
                    backup_writer = None;
                    if let Ok(mut g) = status.lock() {
                        g.vod_backup_error = Some(cfg.redact_text(&format!("Backup VOD write failed: {e}")));
                        g.archiving_vod = vod_writer.is_some();
                    }
                } else {
                    backup_bytes_archived += pcm_bytes.len() as u64;
                }
            }

            let mut streamed_this_batch = false;
            if let Some(ref mut handles) = ffmpeg_proc {
                let pcm_res = if let Some(ref mut ap) = handles.audio_pipe {
                    ap.write_all(&pcm_bytes)
                } else {
                    handles.stdin.write_all(&pcm_bytes)
                };
                if let Err(e) = pcm_res {
                    let _ = handles.child.kill();
                    let _ = handles.child.wait();
                    ffmpeg_proc = None;
                    if let Ok(mut g) = status.lock() {
                        g.streaming_ffmpeg = false;
                        g.compositor_active = false;
                        g.last_error = Some(cfg.redact_text(&format!("ffmpeg pipe closed: {e}")));
                    }
                } else {
                    streamed_this_batch = true;
                }
            }

            if let Some(ref mut sock) = tcp_sink {
                if let Err(e) = sock.write_all(&pcm_bytes) {
                    tcp_sink = None;
                    if let Ok(mut g) = status.lock() {
                        g.streaming_tcp = false;
                        g.last_error = Some(cfg.redact_text(&format!("TCP stream write failed: {e}")));
                    }
                } else {
                    streamed_this_batch = true;
                }
            }

            if streamed_this_batch {
                bytes_streamed += pcm_bytes.len() as u64;
            }

            if let Ok(mut g) = status.lock() {
                g.frames_processed = total_frames;
                g.bytes_archived = bytes_archived;
                g.vod_backup_bytes_archived = backup_bytes_archived;
                g.bytes_streamed = bytes_streamed;
                g.archiving_vod = vod_writer.is_some() || backup_writer.is_some();
            }
        } else {
            if stop.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(6));
        }
    }

    if let Some(mut handles) = ffmpeg_proc.take() {
        drop(handles.audio_pipe);
        drop(handles.stdin);
        let _ = handles.child.wait();
    }
    if let Some(mut sock) = tcp_sink.take() {
        let _ = sock.flush();
    }

    let chap_snapshot = chapters_src.lock().map(|g| g.clone()).unwrap_or_default();

    if let Some(w) = vod_writer.take() {
        if let Err(e) = finalize_wav_writer(w, bytes_archived) {
            if let Ok(mut g) = status.lock() {
                g.last_error = Some(cfg.redact_text(&e));
            }
        } else if let Some(ref dir) = session_dir {
            if let Ok((chap_p, cue_p, meta_p)) =
                write_vod_sidecars(dir, &cfg, &chap_snapshot, ts, total_frames)
            {
                if let Ok(mut g) = status.lock() {
                    g.chapters_path = Some(chap_p);
                    g.cue_path = Some(cue_p);
                    g.metadata_path = Some(meta_p);
                }
            }
        }
    }

    if let Some(bw) = backup_writer.take() {
        if let Err(e) = finalize_wav_writer(bw, backup_bytes_archived) {
            if let Ok(mut g) = status.lock() {
                g.vod_backup_error = Some(cfg.redact_text(&e));
            }
        } else if let Some(ref bdir) = backup_dir {
            if let Ok((chap_p, cue_p, meta_p)) =
                write_vod_sidecars(bdir, &cfg, &chap_snapshot, ts, total_frames)
            {
                if let Ok(mut g) = status.lock() {
                    if g.chapters_path.is_none() {
                        g.chapters_path = Some(chap_p);
                    }
                    if g.cue_path.is_none() {
                        g.cue_path = Some(cue_p);
                    }
                    if g.metadata_path.is_none() {
                        g.metadata_path = Some(meta_p);
                    }
                }
            }
        }
    }

    if let Ok(mut g) = status.lock() {
        g.active = false;
        g.streaming_ffmpeg = false;
        g.streaming_tcp = false;
        g.archiving_vod = false;
        g.compositor_active = false;
        g.status_note = if g.vod_failover_active {
            "Stopped — failover VOD backup & chapters saved".to_string()
        } else {
            "Stopped — VOD archive & chapters saved".to_string()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foh_io::read_wav_info;
    use std::io::Read;
    use std::net::TcpListener;

    #[test]
    fn vod_archive_exports_wav_chapters_json_and_streams_tcp_even_without_ffmpeg() {
        let dir = std::env::temp_dir().join(format!("console-broadcast-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let chapters = Arc::new(Mutex::new(CueChapterIndex::default()));
        {
            let mut c = chapters.lock().unwrap();
            c.add_deck_track("A", "Set Opener", 0.0);
            c.add_scene_recall(14, "Band Drop", 64.0);
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let rx_thread = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut total = 0usize;
            let mut buf = [0u8; 4096];
            while let Ok(n) = sock.read(&mut buf) {
                if n == 0 {
                    break;
                }
                total += n;
            }
            total
        });

        let ring = TapRing::new(8192);
        let mut worker = BroadcastWorker::new(Arc::clone(&chapters));
        worker.config.platform = StreamPlatform::YouTube;
        worker.config.stream_key = "secret-live-key-123".to_string();
        worker.config.enable_ffmpeg = true;
        worker.config.ffmpeg_path = dir.join("nonexistent-ffmpeg-binary");
        worker.config.tcp_fallback_addr = Some(addr);
        worker.config.vod_dir = Some(dir.join("vod"));
        worker.config.sample_rate = 48_000;

        assert!(worker.config.redacted_target_url().ends_with("/***"));
        worker.start(Arc::clone(&ring)).unwrap();

        for i in 0..960 {
            let s = (i as f32 * 0.03).sin() * 0.5;
            assert!(ring.push_frame(s, -s));
        }
        for _ in 0..80 {
            if worker.status().frames_processed >= 960 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.stop();

        let st = worker.status();
        assert_eq!(st.frames_processed, 960);
        assert_eq!(st.bytes_archived, 960 * 6);
        assert_eq!(st.bytes_streamed, 960 * 6);
        assert!(!st.ffmpeg_available);
        assert!(st.last_error.as_deref().unwrap_or("").contains("ffmpeg"));
        assert!(!st.last_error.as_deref().unwrap_or("").contains("secret-live-key-123"));

        let wav_p = st.vod_wav_path.unwrap();
        let chap_p = st.chapters_path.unwrap();
        let cue_p = st.cue_path.unwrap();
        let meta_p = st.metadata_path.unwrap();
        assert!(wav_p.is_file());
        assert!(chap_p.is_file());
        assert!(cue_p.is_file());
        assert!(meta_p.is_file());

        let info = read_wav_info(&wav_p).unwrap();
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.channels, 2);
        assert_eq!(info.bits_per_sample, 24);
        assert_eq!(info.data_bytes, 960 * 6);

        let chap_txt = fs::read_to_string(&chap_p).unwrap();
        assert!(chap_txt.contains("00:00:00 Deck A - Set Opener"));
        assert!(chap_txt.contains("00:01:04 dLive - Scene 014 - Band Drop"));

        let cue_txt = fs::read_to_string(&cue_p).unwrap();
        assert!(cue_txt.contains("FILE \"vod_master_24bit.wav\" WAVE"));

        let meta_json = fs::read_to_string(&meta_p).unwrap();
        let meta: VodMetadataSidecar = serde_json::from_str(&meta_json).unwrap();
        assert_eq!(meta.total_frames, 960);
        assert!(!meta.target_redacted.contains("secret-live-key-123"));

        let tcp_bytes = rx_thread.join().unwrap();
        assert_eq!(tcp_bytes, 960 * 6);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compositor_renders_rgba_and_bgr24_frames_and_builds_av_ffmpeg_args() {
        let overlay = BroadcastOverlayState {
            session_title: "Warehouse Live".to_string(),
            now_playing_deck: "B".to_string(),
            now_playing_artist: "Bicep".to_string(),
            now_playing_title: "Glue".to_string(),
            now_playing_bpm: 130.0,
            now_playing_key: "9A".to_string(),
            master_bpm: 130.0,
            timecode: "01:12:04:10".to_string(),
            active_stems: [true, true, false, true],
            meter_l: 0.78,
            meter_r: 0.72,
            lufs_integrated: -13.8,
            true_peak_dbtp: -0.9,
            spectrum_bands: [0.6; 32],
            live_recording: true,
        };

        let mut comp_rgba = BroadcastCompositor::new(640, 360, VideoPixelFormat::Rgba);
        let rgba = comp_rgba.render_frame(&overlay, 0);
        assert_eq!(rgba.len(), 640 * 360 * 4);
        // Verify alpha channel is 255 and non-uniform pixels rendered.
        assert_eq!(rgba[3], 255);
        assert!(rgba.chunks_exact(4).any(|px| px[0] > 0x40 || px[1] > 0x40 || px[2] > 0x40));

        let mut comp_bgr = BroadcastCompositor::new(640, 360, VideoPixelFormat::Bgr24);
        let bgr = comp_bgr.render_frame(&overlay, 1);
        assert_eq!(bgr.len(), 640 * 360 * 3);
        assert!(bgr.chunks_exact(3).any(|px| px[0] > 0x40 || px[1] > 0x40 || px[2] > 0x40));

        let mut cfg = BroadcastConfig::default();
        cfg.stream_key = "key-xyz".into();
        cfg.video.enabled = true;
        cfg.video.width = 1280;
        cfg.video.height = 720;
        cfg.video.fps = 30;
        cfg.video.pixel_format = VideoPixelFormat::Bgr24;
        let args = build_ffmpeg_args(&cfg, Some(r"\\.\pipe\test-pcm")).unwrap();
        assert!(args.windows(2).any(|w| w == ["-f", "rawvideo"]));
        assert!(args.windows(2).any(|w| w == ["-pixel_format", "bgr24"]));
        assert!(args.windows(2).any(|w| w == ["-video_size", "1280x720"]));
        assert!(args.windows(2).any(|w| w == ["-f", "s24le"]));
        assert!(args.windows(2).any(|w| w == ["-c:v", "libx264"]));
    }

    #[test]
    fn dual_disk_failover_vod_backup_survives_primary_failure_and_config_never_writes_plaintext_key() {
        let dir = std::env::temp_dir().join(format!("console-bcast-failover-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Point primary vod_dir to an existing *file* so create_dir_all fails deterministically!
        let blocked_primary = dir.join("blocked-primary-file");
        fs::write(&blocked_primary, b"not-a-directory").unwrap();
        let backup_dir = dir.join("backup-ssd");

        let cfg_path = dir.join("console-broadcast.json");
        let secret = "sk_live_never_plaintext_9988";

        let chapters = Arc::new(Mutex::new(CueChapterIndex::default()));
        chapters.lock().unwrap().add_deck_track("A", "Failover Track", 0.0);

        let mut worker = BroadcastWorker::new(Arc::clone(&chapters));
        worker.config.stream_key_profile = format!("test-bcast-{}", std::process::id());
        worker.config.stream_key = secret.to_string();
        worker.config.vod_dir = Some(blocked_primary);
        worker.config.vod_backup_dir = Some(backup_dir.clone());
        worker.config.save_to_path(&cfg_path).unwrap();

        // Verify JSON file on disk and Debug output do NOT contain plaintext stream key.
        let disk_json = fs::read_to_string(&cfg_path).unwrap();
        assert!(!disk_json.contains(secret), "Plaintext stream key leaked to JSON!");
        let dbg = format!("{:?}", worker.config);
        assert!(!dbg.contains(secret), "Plaintext stream key leaked to Debug!");

        let reloaded = BroadcastConfig::load_from_path(&cfg_path).unwrap();
        assert_eq!(reloaded.stream_key, secret);

        // Clean up credential before/after worker run.
        let ring = TapRing::new(4096);
        worker.start(Arc::clone(&ring)).unwrap();
        for i in 0..480 {
            let s = (i as f32 * 0.02).sin() * 0.4;
            assert!(ring.push_frame(s, s));
        }
        for _ in 0..60 {
            if worker.status().frames_processed >= 480 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.stop();

        let st = worker.status();
        assert!(st.vod_failover_active, "Expected failover active: {:?}", st);
        assert_eq!(st.vod_backup_bytes_archived, 480 * 6);
        assert!(st.vod_backup_wav_path.unwrap().is_file());
        assert!(st.chapters_path.unwrap().is_file());
        assert!(st.cue_path.unwrap().is_file());

        let mut clr = reloaded;
        clr.clear_protected_key(Some(&cfg_path)).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compositor_pulls_live_telemetry_and_pipe_snapshots_automatically() {
        let pipe = PipeClient::start(true);
        let pipe_line = r#"{
            "jsonrpc": "2.0",
            "method": "snapshot",
            "params": {
                "api_version": 1,
                "timestamp_ms": 1765000000100,
                "master_bpm": 128.0,
                "master_level": 0.84,
                "lufs": -11.2,
                "recording": true,
                "decks": [
                    {
                        "id": "A",
                        "title": "Silent Deck",
                        "playing": false,
                        "bpm": 120.0,
                        "level_peak": 0.0,
                        "fader": 0.0
                    },
                    {
                        "id": "B",
                        "deck_type": "Stems",
                        "artist": "Floating Points",
                        "title": "Vocoder (Club Mix)",
                        "key": "6A",
                        "playing": true,
                        "bpm": 128.5,
                        "level_peak": 0.82,
                        "fader": 0.95,
                        "stems_on": true,
                        "stems_dbov": [true, true, false, true],
                        "spectrum_peaks": [0.92, 0.74, 0.55, 0.31],
                        "route": "Main"
                    }
                ]
            }
        }"#;
        assert!(pipe.ingest_test_notification(pipe_line));

        let mut comp = BroadcastCompositor::new(640, 360, VideoPixelFormat::Rgba);
        assert!(comp.sync_from_pipe(&pipe, Some("Main Stage"), Some("00:15:30:12")));
        let ov = comp.overlay().clone();
        assert_eq!(ov.now_playing_deck, "B");
        assert_eq!(ov.now_playing_artist, "Floating Points");
        assert_eq!(ov.now_playing_title, "Vocoder (Club Mix)");
        assert!((ov.now_playing_bpm - 128.5).abs() < 1e-3);
        assert_eq!(ov.now_playing_key, "6A");
        assert_eq!(ov.active_stems, [true, true, false, true]); // [D][B][O][V]
        assert!(ov.spectrum_bands[0] > 0.7);
        assert!(ov.spectrum_bands[31] < ov.spectrum_bands[0]);
        assert!(ov.live_recording);

        let frame = comp.render_from_pipe(&pipe, 2);
        assert_eq!(frame.len(), 640 * 360 * 4);
        assert!(frame.chunks_exact(4).any(|px| px[0] > 0x40 || px[1] > 0x40 || px[2] > 0x40));
    }
}
