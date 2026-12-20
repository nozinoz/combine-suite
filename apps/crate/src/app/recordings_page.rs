//! Q-54: the Recordings tab of the Library (Recordings board, canvas v51).
//! Scans `<library>\Recordings` and DECKS `Recordings/`, parses companion `.m3u`/`.txt` tracklists,
//! computes real overview waveform peaks on a background thread, and wires all 4 header actions:
//! `Open in editor`, `Save .cue sheet`, `Export` (MP3 320 kbps or 16-bit WAV), and `Make playlist`.
use super::{CrateApp, Page};
use crate::recordings::{self, Rec, TracklistEntry};
use crate::theme;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ImportRecord, ListQuery, PlaylistKind, SortKey, Uid};
use combine_library::{LibraryHandle, Role};
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The catalogue shown (scanned when the page is first drawn and again when refreshed) and the row picked.
static CAT: Mutex<Option<(Vec<Rec>, Option<usize>)>> = Mutex::new(None);

enum PeakState {
    Loading,
    Ready(Vec<f32>),
    Failed,
}

static PEAKS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<PeakState>>>>> = Mutex::new(None);
static TRACKLISTS: Mutex<Option<HashMap<PathBuf, Vec<TracklistEntry>>>> = Mutex::new(None);

/// Clears cached recordings list, tracklists, and waveform peaks so newly arrived
/// DECKS recordings and `.cue` sheets appear automatically without manual reload.
pub(super) fn invalidate_cache() {
    if let Ok(mut g) = CAT.lock() {
        *g = None;
    }
    if let Ok(mut g) = TRACKLISTS.lock() {
        *g = None;
    }
    if let Ok(mut g) = PEAKS.lock() {
        *g = None;
    }
}

struct ExportJob {
    format: &'static str,
    dest: PathBuf,
    progress: Arc<AtomicU64>,
    result: Arc<Mutex<Option<Result<(), String>>>>,
}

static EXPORT_JOB: Mutex<Option<ExportJob>> = Mutex::new(None);

fn export_wav(src: &Path, dest: &Path, progress: &AtomicU64) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SymError;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    if src
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        std::fs::copy(src, dest).map_err(|e| format!("Could not write {}: {e}", dest.display()))?;
        progress.store(100, Ordering::Relaxed);
        return Ok(());
    }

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

    let mut out = std::fs::File::create(dest).map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
    // 44-byte canonical PCM RIFF header placeholder (2 ch, 16-bit LE)
    let block_align: u16 = 4;
    let byte_rate: u32 = sr * block_align as u32;
    let mut hdr = [0u8; 44];
    hdr[0..4].copy_from_slice(b"RIFF");
    hdr[8..16].copy_from_slice(b"WAVEfmt ");
    hdr[16..20].copy_from_slice(&16u32.to_le_bytes());
    hdr[20..22].copy_from_slice(&1u16.to_le_bytes());
    hdr[22..24].copy_from_slice(&2u16.to_le_bytes());
    hdr[24..28].copy_from_slice(&sr.to_le_bytes());
    hdr[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    hdr[32..34].copy_from_slice(&block_align.to_le_bytes());
    hdr[34..36].copy_from_slice(&16u16.to_le_bytes());
    hdr[36..40].copy_from_slice(b"data");
    out.write_all(&hdr).map_err(|e| e.to_string())?;

    let mut tmp: Vec<f32> = Vec::new();
    let mut pcm: Vec<u8> = Vec::new();
    let mut data_bytes: u64 = 0;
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
            pcm.clear();
            pcm.reserve(n * 4);
            for f in tmp.chunks_exact(ch) {
                let l = (f[0].clamp(-1.0, 1.0) * 32767.0).round() as i16;
                let r = (if ch > 1 { f[1] } else { f[0] }.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                pcm.extend_from_slice(&l.to_le_bytes());
                pcm.extend_from_slice(&r.to_le_bytes());
            }
            if !pcm.is_empty() {
                out.write_all(&pcm).map_err(|e| e.to_string())?;
                data_bytes += pcm.len() as u64;
            }
            frames_done += n as u64;
            if total_frames > 0 {
                progress.store(((frames_done * 99) / total_frames).min(99), Ordering::Relaxed);
            }
        }
    }

    let data_u32 = data_bytes.min(u32::MAX as u64 - 36) as u32;
    let riff_u32 = data_u32.saturating_add(36);
    out.seek(SeekFrom::Start(4)).map_err(|e| e.to_string())?;
    out.write_all(&riff_u32.to_le_bytes()).map_err(|e| e.to_string())?;
    out.seek(SeekFrom::Start(40)).map_err(|e| e.to_string())?;
    out.write_all(&data_u32.to_le_bytes()).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    progress.store(100, Ordering::Relaxed);
    Ok(())
}

fn unique_dest(dir: &Path, filename: &Path) -> PathBuf {
    let stem = filename.file_stem().and_then(|s| s.to_str()).unwrap_or("recording");
    let ext = filename.extension().and_then(|s| s.to_str());
    let first = match ext {
        Some(e) => dir.join(format!("{stem}.{e}")),
        None => dir.join(stem),
    };
    if !first.exists() {
        return first;
    }
    for n in 2..=999 {
        let cand = match ext {
            Some(e) => dir.join(format!("{stem} ({n}).{e}")),
            None => dir.join(format!("{stem} ({n})")),
        };
        if !cand.exists() {
            return cand;
        }
    }
    first
}

fn with_cat<R>(dir: &Path, f: impl FnOnce(&mut Vec<Rec>, &mut Option<usize>) -> R) -> R {
    let mut g = CAT.lock().unwrap();
    let c = g.get_or_insert_with(|| {
        if fixture() {
            (sample(), Some(0))
        } else {
            let list = recordings::scan_with_decks(dir);
            let sel = if list.is_empty() { None } else { Some(0) };
            (list, sel)
        }
    });
    f(&mut c.0, &mut c.1)
}

/// CRATE_SHOT_RECORDINGS=1 (test renders only): the board's three recordings, the first one picked, with its five sample tracks.
fn fixture() -> bool {
    (std::env::var_os("CRATE_SHOT_RECORDINGS").is_some() || std::env::var_os("CRATE_SHOT_RECORDINGS_SAMPLE").is_some()) && std::env::var_os("CRATE_SHOT_PAGE_RECORDINGS").is_some()
}

fn sample() -> Vec<Rec> {
    [
        ("Sample venue", 1_795_305_600u64, 3 * 3600 + 12 * 60 + 40),
        ("Sample club", 1_794_700_800, 2 * 3600 + 5 * 60 + 10),
        ("rehearsal", 1_794_096_000, 48 * 60 + 22),
    ]
    .into_iter()
    .map(|(n, when, seconds)| Rec {
        path: PathBuf::from(format!("{n}.wav")),
        when,
        seconds,
        format: "WAV 24-bit".into(),
    })
    .collect()
}

fn picked(dir: &Path) -> Option<Rec> {
    with_cat(dir, |l, s| s.and_then(|i| l.get(i).cloned()))
}

fn peaks_for(path: &Path, ctx: &egui::Context) -> Option<Vec<f32>> {
    let mut g = PEAKS.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    let slot = map
        .entry(path.to_path_buf())
        .or_insert_with(|| {
            let slot = Arc::new(Mutex::new(PeakState::Loading));
            let s2 = slot.clone();
            let p = path.to_path_buf();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let res = recordings::compute_peaks(&p, 190);
                if let Ok(mut guard) = s2.lock() {
                    *guard = match res {
                        Ok(v) => PeakState::Ready(v),
                        Err(_) => PeakState::Failed,
                    };
                }
                c.request_repaint();
            });
            slot
        })
        .clone();
    let guard = slot.lock().ok()?;
    match &*guard {
        PeakState::Ready(v) => Some(v.clone()),
        PeakState::Loading => {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            None
        }
        PeakState::Failed => Some(Vec::new()),
    }
}

fn tracklist_for(path: &Path) -> Vec<TracklistEntry> {
    let mut g = TRACKLISTS.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    map.entry(path.to_path_buf())
        .or_insert_with(|| recordings::read_tracklist(path))
        .clone()
}

fn match_uids_for_entries(h: &LibraryHandle, entries: &[TracklistEntry], rec_path: &Path) -> Vec<Uid> {
    let mut uids = Vec::new();
    for e in entries {
        if let Some(p) = &e.path {
            if let Ok(Some(u)) = h.find_by_path(p) {
                if !uids.contains(&u) {
                    uids.push(u);
                }
                continue;
            }
        }
        if !e.title.is_empty() {
            let q = ListQuery {
                sort: SortKey::Title,
                dir: Dir::Asc,
                after: None,
                limit: Some(25),
                filter: Filter {
                    text: Some(e.title.clone()),
                    ..Default::default()
                },
                columns: ColumnSet(vec![Column::Title, Column::Artist]),
            };
            if let Ok(pg) = h.list_page(q) {
                if let Some(hit) = pg.rows.iter().find(|r| {
                    let rt = r.title.as_deref().unwrap_or("");
                    let ra = r.artist.as_deref().unwrap_or("");
                    rt.eq_ignore_ascii_case(&e.title)
                        && (e.artist.is_empty() || ra.eq_ignore_ascii_case(&e.artist))
                }) {
                    if !uids.contains(&hit.uid) {
                        uids.push(hit.uid);
                    }
                }
            }
        }
    }
    if uids.is_empty() {
        if let Ok(Some(u)) = h.find_by_path(&rec_path.display().to_string()) {
            uids.push(u);
        }
    }
    uids
}

fn ensure_recording_in_library(h: &LibraryHandle, rec: &Rec) -> Result<Uid, String> {
    let path_str = rec.path.display().to_string();
    if let Ok(Some(u)) = h.find_by_path(&path_str) {
        return Ok(u);
    }
    let stem = rec
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Recording")
        .to_string();
    let run = h
        .begin_import(Role::Prep, "recording", "Recordings tab")
        .map_err(|e| format!("{e:?}"))?;
    let ir = ImportRecord {
        title: stem,
        artist: "Mix Recording".to_string(),
        length_s: (rec.seconds > 0).then_some(rec.seconds as f64),
        path: path_str.clone(),
        ..Default::default()
    };
    h.import_records(Role::Prep, run, vec![ir])
        .map_err(|e| format!("{e:?}"))?;
    let _ = h.finish_import(Role::Prep, run, "{}");
    h.find_by_path(&path_str)
        .map_err(|e| format!("{e:?}"))?
        .ok_or_else(|| "Recording could not be indexed in library".to_string())
}

impl CrateApp {
    /// The 64 px header bar of the main area with the title and 4 recording actions.
    pub(super) fn recordings_ui(&mut self, ui: &mut egui::Ui) {
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title_g = ui.painter().layout_no_wrap("Recordings".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.top() + 12.0), title_g, theme::TEXT);
        // REC-011: the sub line sits directly beneath the title on narrower main areas so it never collides with buttons
        let pick = picked(&self.dir);
        let sub = pick.as_ref().map(|r| format!("Tracklist \u{00B7} {}", recordings::label(r))).unwrap_or_else(|| "Tracklist".to_string());
        let sub_max_w = (head.width() - 480.0).max(160.0);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
                egui::pos2(head.left() + 24.0, head.top() + 38.0),
                egui::pos2(head.left() + 24.0 + sub_max_w, head.bottom() - 4.0),
            )),
            |ui| {
                ui.add(egui::Label::new(RichText::new(&sub).size(12.0).color(theme::GREY)).truncate());
            },
        );

        let entries = match (&pick, fixture()) {
            (Some(r), false) => tracklist_for(&r.path),
            _ => Vec::new(),
        };
        let has_pick = pick.is_some();
        let file_ready = fixture() || pick.as_ref().is_some_and(|r| r.path.is_file());
        let export_busy = EXPORT_JOB.lock().unwrap().as_ref().is_some_and(|j| j.result.lock().unwrap().is_none());
        let status_key = egui::Id::unique("recordings-status");
        let export_menu_id = egui::Id::unique("recordings-export-menu-open");

        let mut clicked_btn: Option<usize> = None;
        let mut export_btn_rect: Option<egui::Rect> = None;
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(head.left() + 24.0, head.top() + 16.0),
                    egui::pos2(head.right() - 24.0, head.bottom() - 16.0),
                ))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                // EMP-019: in a narrow window the buttons that do not fit beside the title are left out (rightmost kept), never drawn over it
                let room = head.width() - 48.0 - 240.0;
                let mut used = 0.0;
                for (i, t) in [
                    "Open in editor",
                    "Save .cue",
                    if export_busy { "Exporting\u{2026}" } else { "Export \u{25BE}" },
                    "Make playlist",
                ]
                .into_iter()
                .enumerate()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                {
                    used += t.chars().count() as f32 * 7.0 + 34.0;
                    if used > room {
                        continue;
                    }
                    let enabled = match i {
                        0 => file_ready,
                        1 => has_pick,
                        2 => file_ready && !export_busy,
                        3 => has_pick && self.library.is_ok(),
                        _ => false,
                    };
                    let mut b = egui::Button::new(RichText::new(t).size(13.0).color(if !enabled {
                        theme::GREY
                    } else if i == 3 {
                        theme::ACCENT_TEXT
                    } else {
                        theme::TEXT
                    }))
                    .corner_radius(8.0)
                    .min_size(egui::vec2(0.0, 32.0));
                    if i == 3 && enabled {
                        b = b.fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE));
                    } else if enabled {
                        b = b.fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2));
                    }
                    let tip = match i {
                        0 => "Open this recording in Crate's Track Editor",
                        1 => "Save a companion .cue tracklist sheet next to your recording",
                        2 => "Export a 320 kbps MP3 for sharing or a 16-bit WAV lossless copy",
                        _ => "Create a Crate playlist from matched tracklist entries",
                    };
                    let resp = ui.add_enabled(enabled, b).on_hover_text(tip);
                    if i == 2 {
                        export_btn_rect = Some(resp.rect);
                    }
                    if resp.clicked() {
                        clicked_btn = Some(i);
                    }
                }
            },
        );

        let mut export_choice: Option<&'static str> = None;
        if clicked_btn == Some(2) {
            ui.ctx().data_mut(|d| {
                let open = d.get_temp::<bool>(export_menu_id).unwrap_or(false);
                d.insert_temp(export_menu_id, !open);
            });
        }
        let menu_open = ui.ctx().data(|d| d.get_temp::<bool>(export_menu_id).unwrap_or(false));
        if menu_open && file_ready && !export_busy {
            if let Some(btn_r) = export_btn_rect {
                let area = egui::Area::new(egui::Id::unique("recordings-export-menu"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui::pos2((btn_r.right() - 236.0).max(8.0), btn_r.bottom() + 6.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme::BOARD_PANEL)
                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(220.0);
                                ui.label(RichText::new("EXPORT RECORDING").size(10.0).color(theme::GREY));
                                ui.add_space(4.0);
                                let mp3_btn = egui::Button::new(
                                    RichText::new("Export MP3 (320 kbps)\u{2026}")
                                        .size(12.5)
                                        .color(theme::TEXT),
                                )
                                .fill(theme::BOARD_RAISE)
                                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                .corner_radius(6.0)
                                .min_size(egui::vec2(220.0, 28.0));
                                if ui
                                    .add(mp3_btn)
                                    .on_hover_text("Compressed 320 kbps LAME MP3 copy for sharing")
                                    .clicked()
                                {
                                    export_choice = Some("MP3");
                                }
                                ui.add_space(4.0);
                                let wav_btn = egui::Button::new(
                                    RichText::new("Save WAV copy (16-bit PCM)\u{2026}")
                                        .size(12.5)
                                        .color(theme::TEXT),
                                )
                                .fill(theme::BOARD_RAISE)
                                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                .corner_radius(6.0)
                                .min_size(egui::vec2(220.0, 28.0));
                                if ui
                                    .add(wav_btn)
                                    .on_hover_text("Lossless 16-bit stereo WAV copy for archiving or editing")
                                    .clicked()
                                {
                                    export_choice = Some("WAV");
                                }
                            });
                    });
                let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
                let outside = ui.ctx().input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !btn_r.contains(p))
                });
                if export_choice.is_some() || esc || outside {
                    ui.ctx().data_mut(|d| d.insert_temp(export_menu_id, false));
                }
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(export_menu_id, false));
            }
        }

        if let Some(fmt) = export_choice {
            if let Some(rec) = &pick {
                let stem = rec
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("recording")
                    .to_string();
                let (title, default_name) = if fmt == "WAV" {
                    ("Save recording as 16-bit WAV", format!("{stem}.wav"))
                } else {
                    ("Export recording as MP3 (320 kbps)", format!("{stem}.mp3"))
                };
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title(title)
                    .set_file_name(&default_name)
                    .save_file()
                {
                    let progress = Arc::new(AtomicU64::new(0));
                    let result = Arc::new(Mutex::new(None));
                    let p2 = progress.clone();
                    let r2 = result.clone();
                    let src = rec.path.clone();
                    let d2 = dest.clone();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let out = if fmt == "WAV" {
                            export_wav(&src, &d2, &p2)
                        } else {
                            recordings::export_mp3(&src, &d2, &p2)
                        };
                        if let Ok(mut g) = r2.lock() {
                            *g = Some(out);
                        }
                        ctx.request_repaint();
                    });
                    *EXPORT_JOB.lock().unwrap() = Some(ExportJob {
                        format: fmt,
                        dest,
                        progress,
                        result,
                    });
                }
            }
        }

        if let (Some(btn_idx), Some(rec)) = (clicked_btn, &pick) {
            let stem = rec
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("recording")
                .to_string();
            match btn_idx {
                0 => {
                    // Open in editor: ensure library record exists, select editor UID, and notify app.rs via crate_open_recording
                    if let Ok(lib) = &self.library {
                        match ensure_recording_in_library(&lib.handle, rec) {
                            Ok(uid) => {
                                self.table.reload_keep(&crate::table::LibrarySource(lib.handle.clone()));
                                self.editor = Some(uid);
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(egui::Id::unique("crate_open_recording"), Some(rec.path.clone()));
                                });
                            }
                            Err(e) => {
                                ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Could not open in editor: {e}"))));
                            }
                        }
                    }
                }
                1 => {
                    // Save .cue sheet
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_title("Save .cue sheet")
                        .set_file_name(format!("{stem}.cue"))
                        .save_file()
                    {
                        let audio_name = rec
                            .path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("recording.wav");
                        let body = recordings::format_cue_sheet(&stem, audio_name, &entries);
                        match std::fs::write(&dest, body) {
                            Ok(()) => {
                                ui.ctx().data_mut(|d| d.insert_temp(status_key, (false, format!("Saved .cue sheet to {}", dest.display()))));
                            }
                            Err(e) => {
                                ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Could not save .cue: {e}"))));
                            }
                        }
                    }
                }
                3 => {
                    // Make a playlist from it
                    if let Ok(lib) = &self.library {
                        let pl_name = format!("Recording \u{00B7} {}", recordings::label(rec));
                        let uids = match_uids_for_entries(&lib.handle, &entries, &rec.path);
                        match lib.handle.create_playlist(Role::Prep, None, &pl_name, PlaylistKind::List, None) {
                            Ok(pid) => {
                                let added = if uids.is_empty() {
                                    0
                                } else {
                                    lib.handle.add_playlist_items(Role::Prep, pid, uids).unwrap_or(0)
                                };
                                self.load_tree();
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(status_key, (false, format!("Created playlist \"{pl_name}\" ({added} matched tracks)")));
                                });
                            }
                            Err(e) => {
                                ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Could not create playlist: {e:?}"))));
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 24.0);
                // Show active export progress or completion status
                let mut clear_job = false;
                if let Some(job) = EXPORT_JOB.lock().unwrap().as_ref() {
                    let res = job.result.lock().unwrap().clone();
                    match res {
                        None => {
                            let pct = job.progress.load(Ordering::Relaxed);
                            ui.label(RichText::new(format!("Exporting {} to {} ({pct}%)\u{2026}", job.format, job.dest.display())).size(12.0).color(theme::TEXT_2));
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                            ui.add_space(6.0);
                        }
                        Some(Ok(())) => {
                            let desc = if job.format == "WAV" { "16-bit WAV" } else { "320 kbps MP3" };
                            ui.ctx().data_mut(|d| d.insert_temp(status_key, (false, format!("Exported {desc} to {}", job.dest.display()))));
                            clear_job = true;
                        }
                        Some(Err(e)) => {
                            let fmt = job.format;
                            ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("{fmt} export failed: {e}"))));
                            clear_job = true;
                        }
                    }
                }
                if clear_job {
                    *EXPORT_JOB.lock().unwrap() = None;
                }
                if let Some((is_err, msg)) = ui.ctx().data(|d| d.get_temp::<(bool, String)>(status_key)) {
                    let col = if is_err { egui::Color32::from_rgb(0xF2, 0x8B, 0x82) } else { theme::OK_TEXT };
                    ui.label(RichText::new(msg).size(12.0).color(col));
                    ui.add_space(6.0);
                }

                let recordings_empty = !fixture() && with_cat(&self.dir, |l, _| l.is_empty());
                if recordings_empty {
                    ui.add_space(48.0);
                    let card_w = ui.available_width().min(480.0);
                    let side_pad = ((ui.available_width() - card_w) / 2.0).max(0.0);
                    ui.horizontal(|ui| {
                        ui.add_space(side_pad);
                        egui::Frame::new()
                            .fill(theme::BOARD_PANEL)
                            .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::same(24))
                            .show(ui, |ui| {
                                ui.set_width((card_w - 48.0).max(200.0));
                                ui.vertical_centered(|ui| {
                                    egui::Frame::new()
                                        .fill(theme::BOARD_RAISE)
                                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                        .corner_radius(12.0)
                                        .inner_margin(egui::Margin::symmetric(10, 3))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("\u{25CF} RECORDINGS").size(10.5).color(theme::GREY));
                                        });
                                    ui.add_space(10.0);
                                    ui.label(RichText::new("No recordings yet").font(theme::semibold(17.0)).color(theme::TEXT));
                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("Record a set in DECKS, import an audio file, or open your Recordings folder.")
                                                .size(12.5)
                                                .color(theme::GREY),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(16.0);
                                    ui.horizontal(|ui| {
                                        let row1_w = 166.0 + 10.0 + 122.0;
                                        ui.add_space(((ui.available_width() - row1_w) / 2.0).max(0.0));
                                        let open_dir = egui::Button::new(RichText::new("Open Recordings Folder").size(12.5).color(theme::TEXT))
                                            .fill(theme::BOARD_RAISE)
                                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(166.0, 30.0));
                                        if ui.add(open_dir).on_hover_text("Open your library's Recordings folder in Explorer").clicked() {
                                            let folder = recordings::folder(&self.dir);
                                            let _ = std::fs::create_dir_all(&folder);
                                            if let Err(e) = std::process::Command::new("explorer").arg(&folder).spawn() {
                                                ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Could not open folder: {e}"))));
                                            }
                                        }
                                        ui.add_space(10.0);
                                        let import_btn = egui::Button::new(RichText::new("Import Audio\u{2026}").size(12.5).color(theme::TEXT))
                                            .fill(theme::BOARD_RAISE)
                                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(122.0, 30.0));
                                        if ui.add(import_btn).on_hover_text("Copy audio files into your library's Recordings folder").clicked() {
                                            if let Some(files) = rfd::FileDialog::new()
                                                .set_title("Import audio into Recordings")
                                                .add_filter("Audio files", &["wav", "flac", "mp3", "aiff", "aif", "ogg", "m4a"])
                                                .pick_files()
                                            {
                                                let folder = recordings::folder(&self.dir);
                                                if let Err(e) = std::fs::create_dir_all(&folder) {
                                                    ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Could not prepare Recordings folder: {e}"))));
                                                } else {
                                                    let mut copied = 0usize;
                                                    let mut last_err: Option<String> = None;
                                                    for src in files {
                                                        if let Some(name) = src.file_name() {
                                                            let dest = unique_dest(&folder, Path::new(name));
                                                            match std::fs::copy(&src, &dest) {
                                                                Ok(_) => copied += 1,
                                                                Err(e) => last_err = Some(e.to_string()),
                                                            }
                                                        }
                                                    }
                                                    invalidate_cache();
                                                    if copied > 0 {
                                                        ui.ctx().data_mut(|d| d.insert_temp(status_key, (false, format!("Imported {copied} recording(s) into {}", folder.display()))));
                                                    } else if let Some(e) = last_err {
                                                        ui.ctx().data_mut(|d| d.insert_temp(status_key, (true, format!("Import failed: {e}"))));
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let total_bw = 82.0 + 10.0 + 110.0;
                                        ui.add_space(((ui.available_width() - total_bw) / 2.0).max(0.0));
                                        let rescan = egui::Button::new(RichText::new("Rescan").size(12.5).color(theme::TEXT))
                                            .fill(theme::BOARD_RAISE)
                                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(82.0, 30.0));
                                        if ui.add(rescan).on_hover_text("Rescan Recordings folders").clicked() {
                                            *CAT.lock().unwrap() = None;
                                        }
                                        ui.add_space(10.0);
                                        let decks = egui::Button::new(RichText::new("Open DECKS").font(theme::semibold(12.5)).color(egui::Color32::from_rgb(0x12, 0x12, 0x14)))
                                            .fill(theme::ACCENT)
                                            .corner_radius(6.0)
                                            .min_size(egui::vec2(110.0, 30.0));
                                        if ui.add(decks).on_hover_text("Launch DECKS to record a mix").clicked() {
                                            super::launch_decks();
                                        }
                                    });
                                });
                            });
                    });
                    return;
                }

                ui.add_space(12.0);
                // REC-013: the waveform panel, 90 px high; real peaks computed on a background thread
                let (wave, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
                ui.painter().rect_filled(wave, 6.0, theme::BOARD_BAR);
                ui.painter().rect_stroke(wave, 6.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                if let Some(rec) = &pick {
                    if fixture() {
                        let n = 190;
                        let bw = (wave.width() - 24.0) / n as f32;
                        for i in 0..n {
                            let h = 10.0 + 60.0 * (((i * 37 % 29) as f32) / 29.0) * (0.4 + 0.6 * ((i as f32 / 13.0).sin().abs()));
                            let x = wave.left() + 12.0 + i as f32 * bw;
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(egui::pos2(x + bw / 2.0, wave.center().y), egui::vec2((bw - 1.0).max(1.0), h)),
                                0.0,
                                egui::Color32::from_rgb(0x4C, 0x9A, 0xFF),
                            );
                        }
                    } else if rec.path.is_file() {
                        match peaks_for(&rec.path, ui.ctx()) {
                            Some(peaks) if !peaks.is_empty() => {
                                let n = peaks.len();
                                let bw = (wave.width() - 24.0) / n as f32;
                                for (i, pk) in peaks.iter().enumerate() {
                                    let h = (6.0 + 70.0 * pk).min(76.0);
                                    let x = wave.left() + 12.0 + i as f32 * bw;
                                    ui.painter().rect_filled(
                                        egui::Rect::from_center_size(egui::pos2(x + bw / 2.0, wave.center().y), egui::vec2((bw - 1.0).max(1.0), h)),
                                        0.0,
                                        egui::Color32::from_rgb(0x4C, 0x9A, 0xFF),
                                    );
                                }
                            }
                            Some(_) => {
                                ui.painter().text(wave.center(), egui::Align2::CENTER_CENTER, "Waveform unavailable", egui::FontId::proportional(12.0), theme::GREY);
                            }
                            None => {
                                ui.painter().text(wave.center(), egui::Align2::CENTER_CENTER, "Analysing waveform\u{2026}", egui::FontId::proportional(12.0), theme::GREY);
                            }
                        }
                    } else {
                        ui.painter().text(wave.center(), egui::Align2::CENTER_CENTER, "Audio file not found on disk for this recording", egui::FontId::proportional(12.0), theme::GREY);
                    }
                } else {
                    ui.painter().text(wave.center(), egui::Align2::CENTER_CENTER, "Select a recording to preview its waveform", egui::FontId::proportional(12.0), theme::GREY);
                }
                ui.add_space(20.0);
                // REC-014: the tracklist's columns (Time 100 px, Title, Artist, Key 80 px)
                let row = |ui: &mut egui::Ui, h: f32, cells: [(String, f32, egui::Color32); 4]| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
                    let w = r.width() - 2.0;
                    let mut x = r.left() + 1.0 + 8.0;
                    for (i, (txt, size, col)) in cells.into_iter().enumerate() {
                        let cw = match i {
                            0 => 100.0,
                            2 => 404.0,
                            3 => 80.0,
                            _ => (w - 584.0).max(100.0),
                        };
                        ui.painter()
                            .with_clip_rect(egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2((cw - 8.0).max(10.0), h)))
                            .text(egui::pos2(x, r.center().y), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(size), col);
                        x += cw;
                    }
                };
                let card_bg = ui.painter().add(egui::Shape::Noop);
                let card_top = ui.cursor().top();
                ui.spacing_mut().item_spacing.y = 0.0;
                let head_h = 33.0;
                row(
                    ui,
                    head_h,
                    [
                        ("Time".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)),
                        ("Title".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)),
                        ("Artist".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)),
                        ("Key".into(), 12.0, egui::Color32::from_rgb(0xA4, 0xA8, 0xB0)),
                    ],
                );
                let show_card = (fixture() && pick.is_some()) || !entries.is_empty();
                if fixture() && pick.is_some() {
                    // the board's five tracks (sample data of the test render only)
                    for (time, n, key) in [("00:00", 1, "8A"), ("06:41", 2, "9A"), ("13:50", 3, "8A"), ("19:55", 7, "7A"), ("26:40", 10, "9B")] {
                        row(
                            ui,
                            33.0,
                            [
                                (time.to_string(), 13.0, theme::TEXT),
                                (format!("Sample track {n:02}"), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)),
                                (format!("Artist {n:02}"), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)),
                                (key.to_string(), 13.0, theme::GREY),
                            ],
                        );
                    }
                } else if !entries.is_empty() {
                    for e in &entries {
                        row(
                            ui,
                            33.0,
                            [
                                (e.time_text.clone(), 13.0, theme::TEXT),
                                (e.title.clone(), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)),
                                (e.artist.clone(), 13.0, egui::Color32::from_rgb(0xB9, 0xBD, 0xC4)),
                                (e.key.clone(), 13.0, theme::GREY),
                            ],
                        );
                    }
                } else if pick.is_some() {
                    super::empty_state::empty_box(ui, "No companion tracklist (.m3u / .txt) found beside this recording");
                } else {
                    super::empty_state::empty_box(ui, "Select a recording to see its tracks");
                }
                if show_card {
                    let card = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), card_top), egui::pos2(ui.max_rect().right(), ui.cursor().top()));
                    let band = egui::Rect::from_min_size(card.min, egui::vec2(card.width(), head_h));
                    ui.painter().set(
                        card_bg,
                        egui::Shape::Vec(vec![
                            egui::Shape::rect_filled(card, 8.0, theme::BOARD_PANEL),
                            egui::Shape::rect_filled(band, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, theme::BOARD_RAISE),
                            egui::Shape::rect_stroke(card, 8.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside),
                        ]),
                    );
                }
            });
        });
    }

    /// The left column of the Recordings tab: the tabs (Tracks goes back to the track list) and the "Recordings" list heading.
    pub(super) fn recordings_list_ui(&mut self, ui: &mut egui::Ui) {
        self.library_tabs_ui(ui, true);
        ui.add_space(8.0);
        // REC-008..010: one row per recording in <library>\Recordings and DECKS Recordings, newest first
        let rows: Vec<(String, String, bool)> = with_cat(&self.dir, |l, s| l.iter().enumerate().map(|(i, r)| (recordings::label(r), recordings::length_text(r.seconds), *s == Some(i))).collect());
        ui.horizontal(|ui| {
            ui.label(RichText::new("RECORDINGS").size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !fixture() && !rows.is_empty() && ui.small_button("Rescan").on_hover_text("Rescan Recordings folders").clicked() {
                    *CAT.lock().unwrap() = None;
                }
            });
        });
        ui.add_space(6.0);
        if rows.is_empty() {
            ui.label(RichText::new("No recordings found").size(12.0).color(theme::GREY));
        }
        let mut click = None;
        for (i, (name, len, on)) in rows.iter().enumerate() {
            let (rr, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 27.0), egui::Sense::click());
            ui.add_space(1.0);
            if *on {
                ui.painter().rect_filled(rr, 6.0, egui::Color32::from_rgb(0x1D, 0x2A, 0x3D));
            } else if resp.hovered() {
                ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
            }
            let ink = if *on { egui::Color32::WHITE } else { egui::Color32::from_rgb(0xD6, 0xD8, 0xDC) };
            ui.painter().text(egui::pos2(rr.left() + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, "\u{25CF}", egui::FontId::proportional(13.0), ink);
            let ng = ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(13.0), ink);
            let nw = ng.size().x;
            ui.painter().galley(egui::pos2(rr.left() + 30.0, rr.center().y - ng.size().y / 2.0), ng, ink);
            ui.painter().text(egui::pos2(rr.left() + 30.0 + nw + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, len, egui::FontId::proportional(12.0), theme::GREY);
            if resp.clicked() {
                click = Some(i);
            }
        }
        if let Some(i) = click {
            with_cat(&self.dir, |_, s| *s = Some(i));
        }
    }

    /// The Tracks | Recordings | Sounds tabs; `recordings` says which one is on. Sounds has no board: dimmed, no action.
    pub(super) fn library_tabs_ui(&mut self, ui: &mut egui::Ui, recordings: bool) {
        let on = |t: &str| egui::Button::new(RichText::new(t).size(12.0).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(6.0);
        // LIB-007: the board draws the two unselected buttons with no fill ("background:none"), not dimmed
        let off = |t: &str| egui::Button::new(RichText::new(t).size(12.0)).fill(egui::Color32::TRANSPARENT).corner_radius(6.0);
        // on the Recordings tab the three buttons are equal and fill the column
        let w = (ui.available_width() - 12.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let size = egui::vec2(w, 0.0);
            if ui.add(if recordings { off("Tracks").min_size(size) } else { on("Tracks").min_size(size) }).clicked() {
                self.page = Page::Library;
            }
            if ui.add(if recordings { on("Recordings").min_size(size) } else { off("Recordings").min_size(size) }).clicked() {
                self.page = Page::Recordings;
            }
            // the Sounds shelf has no page of its own yet: the button is drawn as the board has it and stays on the current tab
            let _ = ui.add(off("Sounds").min_size(size));
        });
    }

    /// The right panel: "Recording" with its collapse button and metadata.
    pub(super) fn recording_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("RECORDING").size(10.5).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("\u{203A}").on_hover_text("Collapse panel (Ctrl+B)").clicked() {
                    self.toggle_panel();
                }
            });
        });
        ui.add_space(8.0);
        if let Some(r) = picked(&self.dir) {
            let entries = if fixture() { Vec::new() } else { tracklist_for(&r.path) };
            let tracks_found = if fixture() {
                "41 of 44".to_string()
            } else if !entries.is_empty() {
                format!("{} tracks", entries.len())
            } else {
                "\u{2013}".to_string()
            };
            egui::Grid::new("rec_facts").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                for (k, v) in [
                    ("Date", recordings::date_text(r.when)),
                    ("Place", if fixture() { "Sample venue".to_string() } else { "\u{2013}".to_string() }),
                    ("Length", recordings::length_text(r.seconds)),
                    ("Tracks found", tracks_found),
                    ("Format", r.format.clone()),
                ] {
                    ui.label(RichText::new(k).size(11.5).color(theme::GREY));
                    ui.label(RichText::new(v).size(12.0));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        }
        ui.add(
            egui::Label::new(
                RichText::new("Drag a recording onto a Remix Deck in DECKS, or open it in Crate's Track Editor. Export creates a 320 kbps MP3 for sharing or a 16-bit WAV copy.")
                    .size(12.0)
                    .color(theme::GREY),
            )
            .wrap(),
        );
    }
}
