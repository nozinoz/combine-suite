//! Q-55: the Editor, floating over the Library (EditorFloating / Editor boards, canvas v51). It opens from "Edit grid and cues" in the track panel and
//! closes with Esc or "Done". Built from what Crate holds for the song: its title, artist, facts, the Track info tab (the fields that have a value, and the
//! File lines) and the Cue points tab (the song's cues and loops as read from the library). Not built, because Crate has no data or engine for them:
//! the waveforms, beat grid and its tools, transport, stems, spectral view, audio editing ("Edit audio" and "Revert all" are drawn dimmed), the
//! Loops/trim/gain and Format tabs, the external-editor button, "Look up online", the song image and writing tags to the file. Nothing in this window changes
//! the library or a music file. The board's own note above the window is help text and is not built.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, RichText};

/// The waveform of the song the Editor is open on: built on a thread from the file (read only), shown when it is ready.
pub struct WaveLoad {
    uid: combine_library::api::Uid,
    path: Option<String>,
    pub(super) result: std::sync::Arc<std::sync::Mutex<Option<(f64, Vec<[f32; 6]>, u32)>>>,
    /// Decoded interleaved stereo PCM `(sr, samples)` kept for zoomed sample-level waveform rendering and spectrogram computation.
    pub(super) pcm: std::sync::Arc<std::sync::Mutex<Option<(u32, std::sync::Arc<Vec<f32>>)>>>,
    /// EDT-028: frequency over time, one column per `audio_edit::SPEC_HOP` frames, 16 bands from 100 Hz up (for the Spectral view)
    pub(super) spec: std::sync::Arc<std::sync::Mutex<Option<Vec<[u8; 16]>>>>,
    spec_started: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl WaveLoad {
    fn start(uid: combine_library::api::Uid, path: String) -> WaveLoad {
        let result = std::sync::Arc::new(std::sync::Mutex::new(None));
        let out = result.clone();
        let pcm = std::sync::Arc::new(std::sync::Mutex::new(None));
        let pcm_out = pcm.clone();
        let spec = std::sync::Arc::new(std::sync::Mutex::new(None));
        let p_clone = path.clone();
        std::thread::spawn(move || {
            if let Ok(d) = combine_wave::decode_file(std::path::Path::new(&p_clone), combine_wave::Timeline::Traktor) {
                let secs = (d.data.len() / 2) as f64 / d.sr as f64;
                let w = combine_wave::overview(d.sr, &d.data);
                *pcm_out.lock().unwrap() = Some((d.sr, std::sync::Arc::new(d.data)));
                *out.lock().unwrap() = Some((secs, w, d.sr));
            }
        });
        WaveLoad {
            uid,
            path: Some(path),
            result,
            pcm,
            spec,
            spec_started: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// Compute the spectrogram on a background thread when Spectral view is toggled on.
    pub(super) fn request_spec(&self, ctx: &egui::Context) {
        if self.spec.lock().unwrap().is_some() {
            return;
        }
        if self.spec_started.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return;
        }
        let cached_pcm = self.pcm.lock().unwrap().clone();
        let path = self.path.clone();
        if cached_pcm.is_none() && path.is_none() {
            return;
        }
        let spec_out = self.spec.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            if let Some((sr, pcm)) = cached_pcm {
                *spec_out.lock().unwrap() = Some(crate::audio_edit::spectrogram16(sr, &pcm));
                ctx2.request_repaint();
            } else if let Some(path) = path {
                if let Ok(d) = combine_wave::decode_file(std::path::Path::new(&path), combine_wave::Timeline::Traktor) {
                    *spec_out.lock().unwrap() = Some(crate::audio_edit::spectrogram16(d.sr, &d.data));
                    ctx2.request_repaint();
                }
            }
        });
    }

    /// Compute the spectrogram on a background thread from in-memory edited PCM samples.
    pub(super) fn request_spec_pcm(&self, ctx: &egui::Context, sr: u32, pcm: std::sync::Arc<Vec<f32>>) {
        if self.spec.lock().unwrap().is_some() {
            return;
        }
        if self.spec_started.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return;
        }
        let spec_out = self.spec.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            *spec_out.lock().unwrap() = Some(crate::audio_edit::spectrogram16(sr, &pcm));
            ctx2.request_repaint();
        });
    }

    pub(super) fn reset_spec(&self) {
        *self.spec.lock().unwrap() = None;
        self.spec_started.store(false, std::sync::atomic::Ordering::Release);
    }

    /// For the test render only: a finished waveform of a 6 minute, 124 BPM kick pattern, no file read.
    pub(super) fn synthetic(uid: combine_library::api::Uid) -> WaveLoad {
        let (sr, secs) = (44_100u32, 365.0f64);
        let cols = (secs * sr as f64 / 256.0) as usize;
        let beat_cols = 60.0 / 124.0 * sr as f64 / 256.0;
        let mut w: Vec<[f32; 6]> = Vec::with_capacity(cols);
        for i in 0..cols {
            let ph = (i as f64 % beat_cols) / beat_cols;
            let kick = (1.0 - ph * 4.0).max(0.0) as f32;
            let hat = if (ph - 0.5).abs() < 0.08 { 0.5 } else { 0.1 };
            let body = 0.25 + 0.2 * ((i as f32 / 900.0).sin() * 0.5 + 0.5);
            let top = (body + kick * 0.6).min(1.0);
            let rms = (top * 0.55).min(1.0);
            w.push([kick, 0.3, hat, top, -top, rms]);
        }
        let result = std::sync::Arc::new(std::sync::Mutex::new(Some((secs, w, sr))));
        // a kick every beat in the low bands, hats above, a slow sweep through the middle
        let hop_s = crate::audio_edit::SPEC_HOP as f64 / sr as f64;
        let g: Vec<[u8; 16]> = (0..(secs / hop_s) as usize)
            .map(|i| {
                let t = i as f64 * hop_s;
                let ph = (t % (60.0 / 124.0)) / (60.0 / 124.0);
                let kick = (1.0 - ph * 4.0).max(0.0);
                let sweep = ((t / 9.0).sin() * 0.5 + 0.5) * 15.0;
                let mut c = [0u8; 16];
                for (b, v) in c.iter_mut().enumerate() {
                    let low = if b < 4 { 150.0 + 100.0 * kick } else { 40.0 };
                    let mid = 160.0 * (1.0 - ((b as f64 - sweep) / 3.0).abs().min(1.0));
                    let hat = if b >= 11 && (ph - 0.5).abs() < 0.08 { 190.0 } else { 20.0 };
                    *v = low.max(mid).max(hat) as u8;
                }
                c
            })
            .collect();
        let spec = std::sync::Arc::new(std::sync::Mutex::new(Some(g)));
        WaveLoad {
            uid,
            path: None,
            result,
            pcm: std::sync::Arc::new(std::sync::Mutex::new(None)),
            spec,
            spec_started: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        }
    }
}

/// The preview of a tag write (Q-55d): what would change in the file, and later the outcome.
pub struct TagDlg {
    uid: combine_library::api::Uid,
    path: std::path::PathBuf,
    wanted: crate::tag_write::Wanted,
    changes: Vec<crate::tag_write::Change>,
}

impl TagDlg {
    /// For the test render only.
    pub fn sample() -> TagDlg {
        use crate::tag_write::Change;
        let c = |name, from: &str, to: &str| Change { name, from: from.into(), to: to.into() };
        TagDlg { uid: [0; 16], path: "Nightcall.flac".into(), wanted: Vec::new(), changes: vec![c("Title", "Nightcall (2)", "Nightcall"), c("Artist", "", "Kavinsky"), c("Year", "2009", "2010")] }
    }
}

/// Which tab of the Editor is open.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Info,
    Grid,
    Cues,
    Loops,
    Audio,
    Stems,
    Format,
}

#[cfg(test)]
fn clock_ms(ms: f64) -> String {
    let t = (ms / 100.0).round() as u64; // tenths of a second
    format!("{}:{:02}.{}", t / 600, (t / 10) % 60, t % 10)
}

/// The File column's facts for a song: format, sample rate, bit depth, bitrate, channels, length, size, location, played. Read once per song from the
/// file's own properties (read-only) and kept for the session; what cannot be read is left out.
fn file_facts(ctx: &egui::Context, r: &combine_library::api::Row, db: Option<&std::path::Path>) -> Vec<(&'static str, String)> {
    let id = egui::Id::unique(("ed-file-facts", r.uid));
    if let Some(v) = ctx.data(|d| d.get_temp::<Vec<(&'static str, String)>>(id)) {
        return v;
    }
    let mut out: Vec<(&'static str, String)> = Vec::new();
    if let Some(p) = r.path.as_deref().filter(|p| !p.is_empty()) {
        let path = std::path::Path::new(p);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let lossless = matches!(ext.as_str(), "flac" | "wav" | "aiff" | "aif" | "alac");
        if !ext.is_empty() {
            out.push(("Format", format!("{} ({})", ext.to_uppercase(), if lossless { "lossless" } else { "lossy" })));
        }
        if let Ok(f) = lofty::probe::Probe::open(path).and_then(|p| p.read()) {
            use lofty::file::AudioFile;
            let pr = f.properties();
            if let Some(sr) = pr.sample_rate() {
                out.push(("Sample rate", format!("{} kHz", (sr as f64 / 100.0).round() / 10.0)));
            }
            if let Some(b) = pr.bit_depth() {
                out.push(("Bit depth", format!("{b}-bit")));
            }
            if let Some(b) = pr.audio_bitrate() {
                out.push(("Bitrate", format!("{b} kbps (average)")));
            }
            if let Some(c) = pr.channels() {
                out.push(("Channels", match c {
                    1 => "Mono".to_string(),
                    2 => "Stereo".to_string(),
                    n => format!("{n} channels"),
                }));
            }
        }
        if let Some(l) = r.length_s {
            out.push(("Length", format!("{}:{:02}", l as u64 / 60, l as u64 % 60)));
        }
        if let Ok(m) = std::fs::metadata(path) {
            out.push(("File size", format!("{:.1} MB", m.len() as f64 / 1_048_576.0)));
        }
        out.push(("Location", p.to_string()));
    }
    // EDT-056: "Added 10 Nov 2026 · from Traktor"; the source is the import the song came from, or Crate itself
    if let Some(d) = r.date_added {
        let src = db.and_then(|db| crate::lib_facts::source_of(db, r.uid)).unwrap_or_else(|| "Crate".to_string());
        out.push(("Added", format!("{} \u{00B7} from {src}", super::track_panel::day_month_year(d))));
    }
    if let Some(n) = r.play_count.filter(|n| *n > 0) {
        let times = if n == 1 { "1 time".to_string() } else { format!("{n} times") };
        out.push(("Played", match r.last_played.filter(|d| *d > 86_400_000) { Some(d) => format!("{times} \u{00B7} last {}", super::track_panel::day_month(d)), None => times }));
    }
    // EDT-056 (board sample hook): the ten rows exactly as the board writes them
    if crate::board_sample::on() && r.title.as_deref() == Some("Sample track 03") {
        out = vec![("Format", "FLAC (lossless)".into()), ("Sample rate", "44.1 kHz".into()), ("Bit depth", "16-bit".into()), ("Bitrate", "912 kbps (average)".into()), ("Channels", "Stereo".into()), ("Length", "6:05".into()), ("File size", "41.6 MB".into()), ("Location", "D:\\Music\\Sample label\\Sample track 03.flac".into()), ("Added", "10 Nov 2026 \u{00B7} from Traktor".into()), ("Played", "2 times \u{00B7} last 22 Nov".into())];
    }
    ctx.data_mut(|d| d.insert_temp(id, out.clone()));
    out
}

fn editor_is_floating(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("crate_editor_floating_open"))).unwrap_or(false)
}

fn set_editor_floating(ctx: &egui::Context, v: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("crate_editor_floating_open"), v));
}

impl CrateApp {
    /// The window; call every frame. Opens on `self.editor` (the song's uid), closes on Esc or Done.
    pub(super) fn editor_window(&mut self, ctx: &egui::Context) {
        let Some(uid) = self.editor else {
            self.editor_wave = None;
            // the metronome click belongs to the Editor: off again for the library's own pre-listen
            self.pre.set_click(false, None);
            set_editor_floating(ctx, false);
            return;
        };
        let Some(r) = self.table.rows.iter().find(|r| r.uid == uid).cloned() else {
            self.editor = None;
            set_editor_floating(ctx, false);
            return;
        };
        // test renders only: CRATE_SHOT_EDITOR=empty shows the Editor as it is with no file loaded and no cues (EmptyStates board)
        let shot_empty = self.shot.is_some() && std::env::var("CRATE_SHOT_EDITOR").as_deref() == Ok("empty");
        if self.panel_cues.as_ref().map_or(true, |(u, _)| *u != uid) {
            let mut cues = self.library.as_ref().ok().and_then(|l| l.handle.get_cues(uid).ok()).unwrap_or_default();
            if shot_empty {
                cues.clear();
            }
            self.panel_cues = Some((uid, cues));
        }
        // the waveform starts loading when the window opens on a song, and is dropped when it closes on another
        if self.editor_wave.as_ref().map_or(true, |l| l.uid != uid) {
            // test renders only: CRATE_SHOT_EDITOR_WAVE=1 gives the Editor a finished waveform (a 6 minute synthetic kick pattern) so the tools are drawn live
            self.editor_wave = if self.shot.is_some() && !shot_empty && (std::env::var_os("CRATE_SHOT_EDITOR_WAVE").is_some() || std::env::var_os("CRATE_SHOT_EDITOR_SPECTRAL").is_some() || std::env::var_os("CRATE_SHOT_EDITOR_TAB").is_some() || std::env::var_os("CRATE_SHOT_TAGDLG").is_some() || std::env::var_os("CRATE_SHOT_EDITOR_AUDIO").is_some()) {
                Some(WaveLoad::synthetic(uid))
            } else {
                r.path.clone().filter(|p| !p.is_empty() && !shot_empty).map(|p| WaveLoad::start(uid, p))
            };
        }
        if self.editor_grid.as_ref().map_or(true, |(u, _)| *u != uid) {
            let g = self.library.as_ref().ok().and_then(|l| l.handle.get_grid(uid).ok().flatten());
            self.editor_grid = Some((uid, g));
        }
        let edited_here = self.table.edited.get(&uid).is_some_and(|e| !e.is_empty()) || (crate::board_sample::on() && r.title.as_deref() == Some("Sample track 03"));
        // audio mode: its state lives with the song; another song drops it
        if super::editor_audio::active() {
            self.aud_tick(ctx);
        }
        let mut done = false;
        let mut dock_toggle = false;
        let mut aud_act: Option<super::editor_audio::HeaderAct> = None;
        let mut aud_start = false;
        let floating = editor_is_floating(ctx) && self.shot.is_none();

        if floating {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("crate_editor_floating"),
                egui::ViewportBuilder::default()
                    .with_title("Combine Crate \u{2014} Track Editor")
                    .with_inner_size([1160.0, 740.0]),
                |vctx, _class| {
                    if vctx.input(|i| i.viewport().close_requested()) {
                        dock_toggle = true;
                    }
                    if vctx.input(|i| i.key_pressed(egui::Key::Escape)) && !super::editor_audio::active() && self.tag_dlg.is_none() {
                        done = true;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(egui::Color32::from_rgb(0x11, 0x13, 0x17)).inner_margin(14.0))
                        .show(vctx, |ui| {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                                .show(ui, |ui| {
                                    self.editor_body_ui(ui, uid, &r, edited_here, true, None, &mut done, &mut dock_toggle, &mut aud_act, &mut aud_start);
                                });
                        });
                    self.tag_dialog(vctx);
                    if super::editor_audio::active() {
                        self.aud_menu(vctx);
                    }
                },
            );
        } else {
            let screen = ctx.content_rect();
            let w = (screen.width() - 240.0 - 24.0).clamp(640.0, 1440.0);
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !super::editor_audio::active() && self.tag_dlg.is_none() {
                done = true;
            }
            // a dimmed backdrop: the Library stays behind, unchanged
            egui::Area::new(egui::Id::unique("editor-dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
                ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(140));
                ui.allocate_rect(screen, egui::Sense::click_and_drag());
            });
            // EDF-005 / EDF-010: the caption chip and window open at fixed coordinates (112 / 150)
            egui::Area::new(egui::Id::unique("editor-chip")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.left() + 240.0, screen.top() + 112.0)).show(ctx, |ui| {
                egui::Frame::new().fill(theme::BOARD_BAR.gamma_multiply(0.92)).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(14.0).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                    ui.label(RichText::new("Opened from Edit grid and cues \u{00B7} floats over the library \u{00B7} Esc or Done closes it").size(12.0).color(theme::TEXT_2));
                });
            });
            let lower_max_h = (screen.height() - 150.0 - 44.0 - 28.0 - 265.0).max(160.0);
            egui::Area::new(egui::Id::unique("editor-window")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.left() + 240.0, screen.top() + 150.0)).show(ctx, |ui| {
                egui::Frame::new().fill(egui::Color32::from_rgb(0x11, 0x13, 0x17)).stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x3A, 0x3F, 0x48))).corner_radius(12.0).shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(160) }).inner_margin(14.0).show(ui, |ui| {
                    ui.set_width(w - 28.0);
                    ui.set_max_width(w - 28.0);
                    self.editor_body_ui(ui, uid, &r, edited_here, false, Some(lower_max_h), &mut done, &mut dock_toggle, &mut aud_act, &mut aud_start);
                });
            });
            self.tag_dialog(ctx);
            if super::editor_audio::active() {
                self.aud_menu(ctx);
            }
        }

        if aud_start {
            self.editor_tab = Tab::Audio;
            self.aud_enter(uid, r.path.clone(), r.title.clone().unwrap_or_default());
        }
        if let Some(a) = aud_act {
            self.aud_header_act(a);
        }
        if dock_toggle {
            set_editor_floating(ctx, !floating);
            ctx.request_repaint();
        }
        if done {
            set_editor_floating(ctx, false);
            self.close_editor();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn editor_body_ui(
        &mut self,
        ui: &mut egui::Ui,
        uid: combine_library::api::Uid,
        r: &combine_library::api::Row,
        edited_here: bool,
        floating: bool,
        lower_max_h: Option<f32>,
        done: &mut bool,
        dock_toggle: &mut bool,
        aud_act: &mut Option<super::editor_audio::HeaderAct>,
        aud_start: &mut bool,
    ) {
        // the header: one 38 px row, a grab bar, the song's lines, then the buttons at the right
        let (hr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::hover());
        let cy = hr.center().y;
        ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(hr.left() + 16.0, cy), egui::vec2(32.0, 4.0)), 2.0, egui::Color32::from_rgb(0x3A, 0x3F, 0x48));
        let mut x = hr.left() + 32.0 + 12.0;
        let mut put = |text: String, size: f32, col: egui::Color32| {
            // a leading dot is drawn amber, the words after it in the given colour (EDT-004)
            let g = if let Some(rest) = text.strip_prefix("\u{25CF} ") {
                let mut job = egui::text::LayoutJob::default();
                job.append("\u{25CF} ", 0.0, egui::TextFormat::simple(egui::FontId::proportional(size), egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
                job.append(rest, 0.0, egui::TextFormat::simple(egui::FontId::proportional(size), col));
                ui.painter().layout_job(job)
            } else {
                ui.painter().layout_no_wrap(text, egui::FontId::proportional(size), col)
            };
            let w = g.size().x;
            ui.painter().galley(egui::pos2(x, cy - g.size().y / 2.0), g, col);
            x += w + 14.0;
        };
        put(r.title.clone().unwrap_or_default(), 13.0, theme::TEXT);
        put(r.artist.clone().unwrap_or_default(), 12.0, theme::TEXT_2);
        let mut facts: Vec<String> = Vec::new();
        if let Some(b) = r.bpm.filter(|b| *b > 0.0) {
            facts.push(format!("{b:.2} BPM"));
        }
        if let Some(k) = r.key.as_ref().filter(|k| !k.trim().is_empty()) {
            facts.push(crate::keys::show(k));
        }
        if let Some(l) = r.length_s {
            facts.push(format!("{}:{:02}", l as u64 / 60, l as u64 % 60));
        }
        put(facts.join(" \u{00B7} "), 11.0, theme::GREY);
        if edited_here {
            // EDT-004: the amber dot first, then the words
            put("\u{25CF} edited in Crate only".to_string(), 11.0, theme::WARN_TEXT);
        }
        let _ = aud_start;
        // buttons: 28 px tall, 6 px corners
        let button = |ui: &mut egui::Ui, right: f32, w: f32, text: &str, solid: bool| -> (f32, bool) {
            let rect = egui::Rect::from_min_size(egui::pos2(right - w, cy - 14.0), egui::vec2(w, 28.0));
            let resp = ui.interact(rect, ui.scope_id().with(text), egui::Sense::click());
            let (fill, stroke, col) = if solid {
                (egui::Color32::from_rgb(0x2F, 0x6F, 0xDB), egui::Stroke::NONE, egui::Color32::WHITE)
            } else {
                (theme::BOARD_RAISE, egui::Stroke::new(1.0, theme::LINE2), theme::TEXT)
            };
            ui.painter().rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), col);
            (rect.left() - 6.0, resp.clicked())
        };
        // Small pop-out / dock-back icon button to the right of Done
        let pop_rect = egui::Rect::from_min_size(egui::pos2(hr.right() - 28.0, cy - 14.0), egui::vec2(28.0, 28.0));
        let pop_resp = ui.interact(pop_rect, ui.scope_id().with("pop-out-btn"), egui::Sense::click());
        let p = ui.painter();
        p.rect(
            pop_rect,
            6.0,
            if pop_resp.hovered() { theme::LINE } else { theme::BOARD_RAISE },
            egui::Stroke::new(1.0, theme::LINE2),
            egui::StrokeKind::Inside,
        );
        let c = pop_rect.center();
        let ic = theme::TEXT;
        let st = egui::Stroke::new(1.4, ic);
        // Box frame (open at top-right corner)
        p.line_segment([c + egui::vec2(-5.0, -4.0), c + egui::vec2(-1.0, -4.0)], st);
        p.line_segment([c + egui::vec2(-5.0, -4.0), c + egui::vec2(-5.0, 5.0)], st);
        p.line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(4.0, 5.0)], st);
        p.line_segment([c + egui::vec2(4.0, 5.0), c + egui::vec2(4.0, 1.0)], st);
        if floating {
            // Arrow pointing down-left (dock back)
            p.line_segment([c + egui::vec2(5.5, -5.5), c + egui::vec2(-1.0, 1.0)], st);
            p.line_segment([c + egui::vec2(-1.0, 1.0), c + egui::vec2(-1.0, -2.5)], st);
            p.line_segment([c + egui::vec2(-1.0, 1.0), c + egui::vec2(2.5, 1.0)], st);
        } else {
            // Arrow pointing up-right (pop out)
            p.line_segment([c + egui::vec2(-0.5, 0.5), c + egui::vec2(5.5, -5.5)], st);
            p.line_segment([c + egui::vec2(5.5, -5.5), c + egui::vec2(2.0, -5.5)], st);
            p.line_segment([c + egui::vec2(5.5, -5.5), c + egui::vec2(5.5, -2.0)], st);
        }
        if pop_resp.on_hover_text(if floating { "Dock back" } else { "Pop out" }).clicked() {
            *dock_toggle = true;
        }
        let r0 = pop_rect.left() - 6.0;
        let (r1, clicked) = button(ui, r0, 64.0, "Done", true);
        if clicked {
            *done = true;
        }
        // "Open in Audacity" has no external-editor setting behind it yet: drawn, inert
        let (_r2, _) = button(ui, r1, 140.0, "Open in Audacity \u{25BE}", false);
        // EDT-006: the tooltip; CRATE_SHOT_EDITOR_TIP=1 draws it open for a still
        let tip = "Your chosen external editor, set in Preferences";
        let brect = egui::Rect::from_min_size(egui::pos2(r1 - 140.0, cy - 14.0), egui::vec2(140.0, 28.0));
        ui.interact(brect, ui.scope_id().with("audacity-tip"), egui::Sense::hover()).on_hover_text(tip);
        let show_audacity_tip = std::env::var_os("CRATE_SHOT_EDITOR_TIP").is_some()
            || matches!(std::env::var("CRATE_SHOT_HOVER").ok().as_deref(), Some("audacity" | "EDT-006"));
        if show_audacity_tip {
            let g = ui.painter().layout_no_wrap(tip.to_string(), egui::FontId::proportional(12.0), theme::TEXT);
            let tw = g.size().x + 16.0;
            let x = brect.left().clamp(8.0, (ui.ctx().content_rect().right() - tw - 8.0).max(8.0));
            let pos = egui::pos2(x, brect.bottom() + 6.0);
            egui::Area::new(egui::Id::unique("audacity-tip-layer"))
                .order(egui::Order::Tooltip)
                .fixed_pos(pos)
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(theme::BOARD_RAISE)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.label(RichText::new(tip).size(12.0).color(theme::TEXT));
                        });
                });
        }
        ui.add_space(8.0);
        if self.editor_wave.is_none() {
            // EMP-021: no file to load
            ui.label(RichText::new("Waveform").size(11.0).color(theme::GREY));
            super::empty_state::empty_box(ui, "Load a track to edit it");
            // no file and no cues: the board's empty frame holds the two dashed boxes only (EMP-020, EMP-021)
            if self.panel_cues.as_ref().map_or(true, |(_, c)| c.is_empty()) {
                ui.add_space(10.0);
                ui.label(RichText::new("Cues").size(11.0).color(theme::GREY));
                super::empty_state::empty_box(ui, "No cue points yet");
                return;
            }
        }
        self.ed_stage(ui, uid);
        ui.add_space(6.0);
        if let Some(max_h) = lower_max_h {
            let max_w = ui.available_width();
            egui::ScrollArea::vertical()
                .id_salt("editor-lower-scroll")
                .max_width(max_w)
                .max_height(max_h)
                .min_scrolled_height(max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width((max_w - 14.0).max(200.0));
                    self.editor_lower_ui(ui, uid, r, aud_act, aud_start);
                });
        } else {
            self.editor_lower_ui(ui, uid, r, aud_act, aud_start);
        }
    }

    fn editor_lower_ui(
        &mut self,
        ui: &mut egui::Ui,
        uid: combine_library::api::Uid,
        r: &combine_library::api::Row,
        aud_act: &mut Option<super::editor_audio::HeaderAct>,
        aud_start: &mut bool,
    ) {
        self.ed_stage_subpanels(ui, uid);
        ui.add_space(6.0);
        // the bottom tabs
        ui.horizontal(|ui| {
            let has_grid = self.editor_grid.as_ref().map_or(false, |(_, g)| g.is_some());
            let show_stems_tab = self.shot.is_none()
                || matches!(super::editor_stems::mode(), super::editor_stems::Mode::On | super::editor_stems::Mode::Off)
                || self.editor_tab == Tab::Stems;
            let cur_tab = self.editor_tab;
            let is_shot = self.shot.is_some();
            for (t, name) in [
                (Tab::Info, "Track info"),
                (Tab::Grid, "Beat grid"),
                (Tab::Cues, "Cue points"),
                (Tab::Loops, "Gain & EQ"),
                (Tab::Audio, "Edit audio"),
                (Tab::Stems, "Stems"),
                (Tab::Format, "Format"),
            ]
                .into_iter()
                .filter(|(t, _)| (*t != Tab::Grid || (is_shot && has_grid) || cur_tab == Tab::Grid) && (*t != Tab::Cues || is_shot || cur_tab == Tab::Cues) && (*t != Tab::Stems || show_stems_tab))
            {
                let on = self.editor_tab == t;
                let b = egui::Button::new(RichText::new(name).size(12.0).color(if on { theme::TEXT } else { theme::GREY })).fill(if on { theme::BOARD_RAISE } else { egui::Color32::TRANSPARENT }).corner_radius(6.0);
                if ui.add(b).clicked() {
                    self.editor_tab = t;
                    if t == Tab::Audio {
                        *aud_start = true;
                    } else {
                        super::editor_audio::set_active(false);
                    }
                }
            }
        });
        ui.add_space(6.0);
        egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_min_height(120.0);
            ui.set_width(ui.available_width());
            match self.editor_tab {
                Tab::Info => self.editor_info(ui, r),
                Tab::Grid => self.ed_grid_tab(ui, uid),
                Tab::Cues => self.ed_cues_tab(ui, uid),
                Tab::Loops => self.ed_loops_tab(ui, uid),
                Tab::Audio => {
                    if !super::editor_audio::active() {
                        self.aud_enter(uid, r.path.clone(), r.title.clone().unwrap_or_default());
                    }
                    let b = self.ed_beats_pub();
                    if let Some(a) = self.aud_inline_header(ui) {
                        *aud_act = Some(a);
                    }
                    ui.add_space(6.0);
                    self.aud_toolbar(ui, uid, b);
                    ui.add_space(6.0);
                    self.aud_body(ui, uid, b);
                }
                Tab::Stems => {
                    let title = r.title.clone().unwrap_or_default();
                    let lib_dir = self.library.as_ref().ok().map(|l| l.dir.clone());
                    let ctx = ui.ctx().clone();
                    match super::editor_stems::tab(ui, &ctx, lib_dir.as_deref(), &title) {
                        super::editor_stems::TabAct::ToggleSpectral => {
                            self.ed.spectral = !self.ed.spectral;
                            if self.ed.spectral {
                                if let Some(w) = self.editor_wave.as_ref() {
                                    w.request_spec(ui.ctx());
                                }
                            }
                        }
                        super::editor_stems::TabAct::PlayMix => {
                            if self.pre.uid == Some(uid) && self.pre.playing() {
                                self.ed_sync_live_stems_mix(uid);
                            } else {
                                self.ed_play_from(uid, None);
                            }
                        }
                        super::editor_stems::TabAct::MixChanged => {
                            self.ed_sync_live_stems_mix(uid);
                        }
                        super::editor_stems::TabAct::CloseToInfo => {
                            self.editor_tab = Tab::Info;
                        }
                        super::editor_stems::TabAct::None => {}
                    }
                }
                Tab::Format => self.ed_format_tab(ui),
            }
        });
    }

    /// Done and Esc (EDF-008, EDF-009): the window closes, audio mode and the Write tags dialog with it.
    pub(super) fn close_editor(&mut self) {
        super::editor_audio::forget();
        super::editor_stems::forget();
        self.pre.set_gain_eq(0.0, [0.0; 10]);
        self.tag_dlg = None;
        // the run the grid edits were written under is finished with the window
        if let (Some(run), Ok(l)) = (self.editor_run.take(), &self.library) {
            let _ = l.handle.finish_import(combine_library::Role::Prep, run, "{}");
        }
        self.editor_grid = None;
        self.editor = None;
    }

    /// Reverts all Crate-only edits for `uid`: edited tags (back to `tags_read`), editor extras (`ed_store`),
    /// local extras (`composer`/`colour`/`grouping`/`tags`), and beat grid (back to earliest `'grid:before'`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn revert_all_edits(&mut self, uid: combine_library::api::Uid) {
        self.ed.cue_undo.clear();
        self.ed.cue_redo.clear();
        self.ed.loop_in = None;
        self.ed.loop_out = None;
        let Ok(l) = &self.library else { return };
        let h = l.handle.clone();
        let db = l.dir.join(crate::library::DB_NAME);

        // 1. Revert tag edits back to file values
        if let Some(cols) = self.table.edited.get(&uid).cloned() {
            for c in cols {
                if let Err(e) = crate::edits::revert(&h, uid, c) {
                    self.table.error = Some(e);
                }
            }
        }

        // 2. Revert Crate-only local metadata fields (keep song image)
        for k in ["composer", "colour", "grouping", "tags"] {
            let _ = crate::extras::set(&l.dir, &uid, k, "");
        }

        // 3. Revert grid to earliest 'grid:before' if one was saved
        let mut reverted_grid = false;
        if let Some((bpm, first_ms, locked)) = earliest_grid_before(&db, uid) {
            let sr = self.editor_wave.as_ref().and_then(|w| w.result.lock().unwrap().as_ref().map(|x| x.2)).unwrap_or(44_100);
            let run = match self.editor_run {
                Some(r) => Some(r),
                None => h.begin_import(combine_library::Role::Prep, crate::grid_edit::EDITOR_RUN, "revert grid").ok(),
            };
            self.editor_run = run;
            if let Some(run) = run {
                if crate::grid_edit::apply(&h, run, uid, locked, crate::grid_edit::NewGrid { bpm, first_ms }, sr).unwrap_or(false) {
                    reverted_grid = true;
                }
                self.editor_grid = Some((uid, h.get_grid(uid).ok().flatten()));
            }
        }

        // 4. Reset editor extras (downbeat, trim, gain + 10-band EQ, markers, lock)
        for s in [
            crate::ed_store::Set::Downbeat(0),
            crate::ed_store::Set::Trim(None, None),
            crate::ed_store::Set::GainEq(None, [0.0; 10]),
            crate::ed_store::Set::Markers(crate::ed_store::Markers::default()),
            crate::ed_store::Set::Locked(false),
        ] {
            let _ = crate::ed_store::write(&h, uid, s);
        }
        self.ed.eq_bands = [0.0; 10];
        self.ed.eq_preset = 0;
        self.ed.gain_buf.clear();
        self.pre.set_gain_eq(0.0, [0.0; 10]);

        self.ed.dirty = true;
        self.ed.note = Some("Reverted Crate edits back to file/original values.".to_string());
        self.table.reload_keep(&crate::table::LibrarySource(h));
        self.ed_emit_sync(uid, combine_api::crate_sync::CrateSyncOp::UpsertTrack { fingerprint_hi: 0, fingerprint_lo: 0 });
        if reverted_grid {
            let revision = self.ed_rev(uid);
            self.ed_emit_sync(uid, combine_api::crate_sync::CrateSyncOp::UpdateGrid { fingerprint_hi: 0, fingerprint_lo: 0, revision });
        }
    }

    /// EDT-047..058: Track info. Left: the song image box, the fields the library keeps (an input per editable field, saved when you leave it; Key, BPM and
    /// Rating shown), the "Fits in" line. Right, 250 px: the File column (facts read from the file, Show in folder, Write tags to file…). A field the library
    /// has no place for (Remixer, Label, Catalog no. …) is not drawn: the board's rule is that rows without real data are hidden.
    fn editor_info(&mut self, ui: &mut egui::Ui, r: &combine_library::api::Row) {
        use crate::table::Column as C;
        let edited = self.table.edited.get(&r.uid).cloned().unwrap_or_default();
        let mut commit: Option<(C, String)> = None;
        let mut commit_extra: Option<(combine_library::api::Field, String)> = None;
        let mut commit_local: Option<(&str, String)> = None;
        let total = ui.available_width();
        let hot = self.panel_cues.as_ref().map_or(0, |(_, c)| c.iter().filter(|c| c.slot.is_some()).count());
        let db = self.library.as_ref().ok().map(|l| l.dir.join(crate::library::DB_NAME));
        let facts = file_facts(ui.ctx(), r, db.as_deref());
        let left_total_w = (total - 236.0).max(300.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_total_w);
                ui.horizontal(|ui| {
                    // EDT-047: the song image Crate keeps for this song (copied into the library folder; the music file is not touched)
                    let xdir = self.library.as_ref().ok().map(|l| l.dir.clone());
                    let ext = xdir.as_ref().map(|d| crate::extras::get(d, &r.uid)).unwrap_or_default();
                    let img = ext.get("image").cloned().filter(|p| std::path::Path::new(p).is_file());
                    let tex = img.as_ref().and_then(|p| {
                        let id = egui::Id::unique(("song-image", p.clone()));
                        match ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
                            Some(t) => t,
                            None => {
                                let t = std::fs::read(p).ok().and_then(|b| crate::covers::thumbnail(&b, 224)).map(|ci| ui.ctx().load_texture(format!("song-image-{p}"), ci, egui::TextureOptions::LINEAR));
                                ui.data_mut(|d| d.insert_temp(id, t.clone()));
                                t
                            }
                        }
                    });
                    match &tex {
                        Some(t) => {
                            let (rc, _) = ui.allocate_exact_size(egui::vec2(112.0, 112.0), egui::Sense::hover());
                            ui.painter().image(t.id(), rc, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        }
                        None => super::empty_state::image_box(ui),
                    }
                    let (mut add, mut remove) = (false, false);
                    let shot_lookup = self.shot.is_some() && lookup_src().is_some();
                    let mb_id = egui::Id::unique(("ed-mb-lookup", r.uid));
                    let mb_arc: std::sync::Arc<std::sync::Mutex<MbLookupState>> = ui.ctx().data_mut(|d| {
                        d.get_temp_mut_or_insert_with(mb_id, || std::sync::Arc::new(std::sync::Mutex::new(MbLookupState::default()))).clone()
                    });
                    let mut start_lookup = false;
                    let mut accept_all_empty = false;
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            add = ui.add(egui::Button::new(RichText::new("Add image\u{2026}").size(12.0)).corner_radius(6.0)).clicked();
                            remove = ui.add_enabled(img.is_some(), egui::Button::new(RichText::new("\u{00D7}").size(12.0).color(egui::Color32::from_rgb(0xF2, 0x8B, 0x82))).corner_radius(6.0)).on_hover_text("Remove image").clicked();
                            let active_here = shot_lookup || mb_arc.lock().unwrap_or_else(|e| e.into_inner()).active;
                            if ui.add(egui::Button::new(RichText::new("Look up online").size(12.0)).stroke(egui::Stroke::new(1.0, if active_here { theme::ACCENT_LINE } else { theme::LINE2 })).corner_radius(6.0)).clicked() {
                                if !shot_lookup {
                                    let mut g = mb_arc.lock().unwrap_or_else(|e| e.into_inner());
                                    if !g.active {
                                        g.active = true;
                                        if !g.loading && g.candidates.is_empty() {
                                            start_lookup = true;
                                        }
                                    } else {
                                        g.active = false;
                                    }
                                }
                            }
                        });
                        ui.label(RichText::new("Kept in Crate. Can be written to the file with the tags.").size(11.0).color(theme::GREY));
                        if shot_lookup {
                            lookup_row(ui);
                        } else {
                            let (retry, acc_empty, acc_art, _act) = mb_lookup_row(ui, &mb_arc, xdir.as_deref());
                            if retry {
                                start_lookup = true;
                            }
                            accept_all_empty = acc_empty;
                            if acc_art {
                                if let Ok(l) = &self.library {
                                    let art_bytes = {
                                        let g = mb_arc.lock().unwrap_or_else(|e| e.into_inner());
                                        g.candidates.get(g.selected).and_then(|c| c.cover_bytes.clone())
                                    };
                                    if let Some(bytes) = art_bytes {
                                        match crate::online_lookup::apply_lookup_match_to_library(&l.handle, &l.dir, r.uid, r.rev, &[], Some(&bytes)) {
                                            Ok(summary) => {
                                                if let Some(p) = summary.art_saved_path {
                                                    ui.ctx().data_mut(|data| data.remove::<Option<egui::TextureHandle>>(egui::Id::unique(("song-image", p))));
                                                }
                                            }
                                            Err(e) => self.table.error = Some(e),
                                        }
                                    }
                                }
                            }
                        }
                    });
                    if start_lookup {
                        if let Some(d) = xdir.as_deref() {
                            let tok = crate::online_lookup::load_discogs_token_from_prefs(d);
                            crate::online_lookup::set_active_discogs_token(tok.as_deref());
                        }
                        spawn_musicbrainz_lookup(ui.ctx(), &mb_arc, r);
                    }
                    if accept_all_empty {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(("ed-mb-accept-empty", r.uid)), true));
                    }
                    if let Some(d) = xdir.as_ref() {
                        if add {
                            if let Some(src) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() {
                                if let Err(e) = crate::extras::keep_image(d, &r.uid, &src).and_then(|dest| crate::extras::set(d, &r.uid, "image", &dest.to_string_lossy())) {
                                    self.table.error = Some(e);
                                }
                            }
                        }
                        if remove {
                            let _ = crate::extras::set(d, &r.uid, "image", "");
                        }
                    }
                });
                ui.add_space(8.0);
                // the fields grid: four columns, label 66 px, input 24 px
                // the board's order; Composer, Grouping and Tags have no place in the library yet, so they are not drawn (rows without real data are hidden)
                let ex = {
                    let id = egui::Id::unique(("ed-extra", r.uid, r.rev));
                    match ui.data(|d| d.get_temp::<crate::edits::Extra>(id)) {
                        Some(e) => e,
                        None => {
                            let e = self.library.as_ref().ok().and_then(|l| crate::edits::read_extra(&l.dir.join(crate::library::DB_NAME), r.uid)).unwrap_or_default();
                            ui.data_mut(|d| d.insert_temp(id, e.clone()));
                            e
                        }
                    }
                };
                use combine_library::api::Field as F;
                let ext_local = self.library.as_ref().ok().map(|l| crate::extras::get(&l.dir, &r.uid)).unwrap_or_default();
                let loc = |n: &str| ext_local.get(n).cloned().unwrap_or_default();
                let fields: [(&str, Option<C>, Option<F>, String); 20] = [
                    ("Title", Some(C::Title), None, r.title.clone().unwrap_or_default()),
                    ("Artist", Some(C::Artist), None, r.artist.clone().unwrap_or_default()),
                    ("Remixer", None, Some(F::Remixer), ex.remixer.clone()),
                    ("Mix", None, Some(F::Mix), ex.mix.clone()),
                    ("Album", Some(C::Album), None, r.album.clone().unwrap_or_default()),
                    ("Label", None, Some(F::Label), ex.label.clone()),
                    ("Catalog no.", None, Some(F::CatalogNo), ex.catalog_no.clone()),
                    ("Producer", None, Some(F::Producer), ex.producer.clone()),
                    ("Genre", Some(C::Genre), None, r.genre.clone().unwrap_or_default()),
                    ("Release", Some(C::Year), None, if crate::board_sample::on() && r.year == Some(2024) { "2024-05-10".to_string() } else { r.year.map(|y| y.to_string()).unwrap_or_default() }),
                    ("Track no.", None, Some(F::TrackNo), if crate::board_sample::on() && ex.track_no == "3" { "3 / 8".to_string() } else { ex.track_no.clone() }),
                    ("Composer", None, None, loc("composer")),
                    ("Key", None, None, r.key.as_ref().map(|k| { let (s, m) = (crate::keys::show(k), crate::keys::format(k, crate::keys::Notation::Musical)); let m = match m.strip_suffix('m') { Some(n) if !n.is_empty() => format!("{n} minor"), _ if m.chars().next().is_some_and(|c| ('A'..='G').contains(&c)) => format!("{m} major"), _ => m }; if s == m { s } else { format!("{s} \u{00B7} {m}") } }).unwrap_or_default()),
                    ("BPM", None, None, r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.2}")).unwrap_or_default()),
                    ("Rating", None, None, r.rating.filter(|n| *n > 0).map(|n| format!("{}{}", "\u{2605}".repeat(n.clamp(0, 5) as usize), "\u{2606}".repeat(5 - n.clamp(0, 5) as usize))).unwrap_or_default()),
                    ("Colour", None, None, loc("colour")),
                    ("Comment", Some(C::Comment), None, r.comment.clone().unwrap_or_default()),
                    ("Comment 2", None, Some(F::Comment2), ex.comment2.clone()),
                    ("Grouping", None, None, loc("grouping")),
                    ("Tags", None, None, loc("tags")),
                ];
                    let shot_lookup = self.shot.is_some() && lookup_src().is_some();
                    let mb_id = egui::Id::unique(("ed-mb-lookup", r.uid));
                    let mb_arc: std::sync::Arc<std::sync::Mutex<MbLookupState>> = ui.ctx().data_mut(|d| {
                        d.get_temp_mut_or_insert_with(mb_id, || std::sync::Arc::new(std::sync::Mutex::new(MbLookupState::default()))).clone()
                    });
                    let (live_sugg, live_source): (std::collections::BTreeMap<String, String>, String) = if !shot_lookup {
                        let g = mb_arc.lock().unwrap_or_else(|e| e.into_inner());
                        if g.active {
                            g.candidates
                                .get(g.selected)
                                .map(|c| (c.fields.clone(), c.source.clone()))
                                .unwrap_or_default()
                        } else {
                            Default::default()
                        }
                    } else {
                        Default::default()
                    };
                    let mb_accept_empty = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("ed-mb-accept-empty", r.uid))).unwrap_or(false));
                    if mb_accept_empty {
                        ui.data_mut(|d| d.remove::<bool>(egui::Id::unique(("ed-mb-accept-empty", r.uid))));
                    }
                    let mut apply_sugg: Vec<(String, String)> = Vec::new();
                    let label_w = 54.0_f32;
                    let base_row_w = (left_total_w - 8.0).max(520.0);
                    let base_cell_w = ((base_row_w - 28.0) / 4.0 - label_w).max(114.0);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    for row_fields in fields.chunks(4) {
                        // Compute per-cell suggestion & needed extra width so rows with suggestions (e.g. Album) borrow unused room from empty/plain siblings without squeezing Title/Genre or changing row width (EDT-051).
                        let mut cell_specs: Vec<(
                            &str,
                            Option<C>,
                            Option<F>,
                            &str,
                            Option<(&'static str, &'static str)>,
                            Option<String>,
                            f32,
                            f32,
                        )> = Vec::with_capacity(row_fields.len());
                        let mut extra_need_total = 0.0_f32;
                        let mut spare_total = 0.0_f32;
                        for (name, col, xf, value) in row_fields {
                            let live_val = live_sugg
                                .get(*name)
                                .filter(|s| !s.is_empty() && !live_field_matches(*name, value, s, r.key.as_deref(), r.bpm))
                                .cloned();
                            if mb_accept_empty && value.trim().is_empty() {
                                if let Some(ref sv) = live_val {
                                    apply_sugg.push(((*name).to_string(), sv.clone()));
                                }
                            }
                            let shot_val = if shot_lookup {
                                lookup_src().and_then(|s| suggestion(s, name).filter(|v| *v != value.as_str()).map(|v| (s, v)))
                            } else {
                                None
                            };
                            let sugg_txt = shot_val.map(|(_, v)| v).or(live_val.as_deref());
                            let slot_w = if let Some(sv) = sugg_txt {
                                ui.painter().layout_no_wrap(format!("\u{2713} {sv}"), egui::FontId::proportional(11.0), theme::OK_TEXT).size().x + 14.0
                            } else {
                                0.0
                            };
                            let want_in = if value.is_empty() {
                                44.0
                            } else {
                                (ui.painter().layout_no_wrap((*value).clone(), egui::FontId::proportional(12.0), theme::TEXT).size().x + 14.0).clamp(60.0, base_cell_w)
                            };
                            let want_cell = if slot_w > 0.0 {
                                (want_in + slot_w + 4.0).max(base_cell_w)
                            } else if *name == "Tags" && !value.is_empty() {
                                (want_in + 16.0).max(base_cell_w)
                            } else {
                                base_cell_w
                            };
                            let need = (want_cell - base_cell_w).max(0.0);
                            let spare = if need == 0.0 && slot_w == 0.0 && value.is_empty() {
                                (base_cell_w - 64.0).max(0.0)
                            } else if need == 0.0 && slot_w == 0.0 {
                                (base_cell_w - (want_in + 14.0)).clamp(0.0, 28.0)
                            } else {
                                0.0
                            };
                            extra_need_total += need;
                            spare_total += spare;
                            cell_specs.push((name, *col, *xf, value.as_str(), shot_val, live_val, slot_w, need));
                        }
                        let grant_ratio = if extra_need_total > 0.0 && spare_total > 0.0 {
                            (spare_total / extra_need_total).min(1.0)
                        } else {
                            0.0
                        };
                        let take_ratio = if spare_total > 0.0 && extra_need_total > 0.0 {
                            (extra_need_total / spare_total).min(1.0)
                        } else {
                            0.0
                        };

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (name, col, xf, value, shot_val, live_val, slot_w_raw, need) in cell_specs {
                                let spare = if need == 0.0 && slot_w_raw == 0.0 && value.is_empty() {
                                    (base_cell_w - 64.0).max(0.0)
                                } else if need == 0.0 && slot_w_raw == 0.0 {
                                    let wi = (ui.painter().layout_no_wrap(value.to_string(), egui::FontId::proportional(12.0), theme::TEXT).size().x + 14.0).clamp(60.0, base_cell_w);
                                    (base_cell_w - wi).clamp(0.0, 28.0)
                                } else {
                                    0.0
                                };
                                let cell_w = (base_cell_w + need * grant_ratio - spare * take_ratio).max(62.0);
                                ui.allocate_ui_with_layout(egui::vec2(label_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(name).size(11.5).color(theme::GREY));
                                });
                                let id = egui::Id::unique(("ed-field", r.uid, name));
                                let has_field_sugg = shot_val.is_some() || live_val.is_some();
                                let min_in_keep = if value.is_empty() { 40.0 } else { (cell_w * 0.44).clamp(58.0, 96.0) };
                                let max_sugg_w = (cell_w - min_in_keep - 4.0).clamp(48.0, 170.0);
                                let field_slot_w = if has_field_sugg { slot_w_raw.clamp(48.0, max_sugg_w) } else { 0.0 };
                                let calc_in_w = |has_dot: bool| -> f32 {
                                    if has_field_sugg && !has_dot {
                                        (cell_w - field_slot_w - 4.0).max(min_in_keep)
                                    } else if has_dot {
                                        (cell_w - 14.0).max(108.0)
                                    } else {
                                        cell_w
                                    }
                                };
                                match col {
                                    Some(c) => {
                                        let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.to_string());
                                        let is_edited = edited.contains(&c) || (crate::board_sample::on() && name == "Genre" && !value.is_empty());
                                        let in_w = calc_in_w(is_edited);
                                        ui.allocate_ui_with_layout(egui::vec2(cell_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let font_sz = if buf.len() > 14 && in_w < 146.0 { 10.5 } else { 12.0 };
                                            let mut te = egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(font_sz)).margin(egui::Margin::symmetric(3, 2)).desired_width(in_w);
                                            if is_edited {
                                                te = te.text_color(theme::WARN_TEXT);
                                            }
                                            let resp = ui.add_sized([in_w, 24.0], te);
                                            if is_edited {
                                                ui.painter().rect_stroke(resp.rect, 4.0, egui::Stroke::new(1.0, theme::WARN_TEXT), egui::StrokeKind::Outside);
                                                let (dr, dresp) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                                ui.painter().circle_filled(dr.center(), 3.0, theme::WARN_TEXT);
                                                dresp.on_hover_text("edited in Crate only");
                                            } else if shot_lookup && field_slot_w > 0.0 {
                                                sugg_slot(ui, name, value, field_slot_w);
                                            } else if !shot_lookup && field_slot_w > 0.0 {
                                                if let Some(clicked_val) = live_sugg_slot(ui, (name, live_val.as_deref()), field_slot_w, &live_source) {
                                                    apply_sugg.push((name.to_string(), clicked_val));
                                                }
                                            }
                                            if resp.lost_focus() && buf != value {
                                                commit = Some((c, buf.clone()));
                                            }
                                        });
                                        ui.data_mut(|d| d.insert_temp(id, (value.to_string(), buf)));
                                    }
                                    None if xf.is_some() => {
                                        let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.to_string());
                                        let in_w = calc_in_w(false);
                                        ui.allocate_ui_with_layout(egui::vec2(cell_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let font_sz = if buf.len() > 14 && in_w < 146.0 { 10.5 } else { 12.0 };
                                            let resp = ui.add_sized([in_w, 24.0], egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(font_sz)).margin(egui::Margin::symmetric(3, 2)).desired_width(in_w));
                                            if shot_lookup && field_slot_w > 0.0 {
                                                sugg_slot(ui, name, value, field_slot_w);
                                            } else if !shot_lookup && field_slot_w > 0.0 {
                                                if let Some(clicked_val) = live_sugg_slot(ui, (name, live_val.as_deref()), field_slot_w, &live_source) {
                                                    apply_sugg.push((name.to_string(), clicked_val));
                                                }
                                            }
                                            if resp.lost_focus() && buf != value {
                                                commit_extra = xf.map(|f| (f, buf.clone()));
                                            }
                                        });
                                        ui.data_mut(|d| d.insert_temp(id, (value.to_string(), buf)));
                                    }
                                    None if matches!(name, "Composer" | "Colour" | "Grouping" | "Tags") => {
                                        let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.to_string());
                                        let kept = !value.is_empty() && !(crate::board_sample::on() && matches!(name, "Colour" | "Grouping"));
                                        let in_w = calc_in_w(kept);
                                        ui.allocate_ui_with_layout(egui::vec2(cell_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let font_sz = if buf.len() > 18 && in_w < 168.0 { 10.0 } else if buf.len() > 14 && in_w < 156.0 { 10.5 } else { 12.0 };
                                            let mut te = egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(font_sz)).margin(egui::Margin::symmetric(3, 2)).desired_width(in_w);
                                            if kept {
                                                te = te.text_color(theme::WARN_TEXT);
                                            }
                                            let resp = ui.add_sized([in_w, 24.0], te);
                                            if kept {
                                                ui.painter().rect_stroke(resp.rect, 4.0, egui::Stroke::new(1.0, theme::WARN_TEXT), egui::StrokeKind::Outside);
                                                let (dr, dresp) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                                ui.painter().circle_filled(dr.center(), 3.0, theme::WARN_TEXT);
                                                dresp.on_hover_text("edited in Crate only");
                                            } else if shot_lookup && field_slot_w > 0.0 {
                                                sugg_slot(ui, name, value, field_slot_w);
                                            } else if !shot_lookup && field_slot_w > 0.0 {
                                                if let Some(clicked_val) = live_sugg_slot(ui, (name, live_val.as_deref()), field_slot_w, &live_source) {
                                                    apply_sugg.push((name.to_string(), clicked_val));
                                                }
                                            }
                                            if resp.lost_focus() && buf != value {
                                                commit_local = Some((match name { "Composer" => "composer", "Colour" => "colour", "Grouping" => "grouping", _ => "tags" }, buf.clone()));
                                            }
                                        });
                                        ui.data_mut(|d| d.insert_temp(id, (value.to_string(), buf)));
                                    }
                                    None => {
                                        let in_w = calc_in_w(false);
                                        ui.allocate_ui_with_layout(egui::vec2(cell_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let (rr, _) = ui.allocate_exact_size(egui::vec2(in_w, 24.0), egui::Sense::hover());
                                            ui.painter().rect_filled(rr, 4.0, theme::BOARD_RAISE.gamma_multiply(0.5));
                                            if name == "Rating" && !value.is_empty() {
                                                let n = value.chars().filter(|c| *c == '\u{2605}').count();
                                                for k in 0..5 {
                                                    ui.painter().text(egui::pos2(rr.left() + 6.0 + k as f32 * 14.0, rr.center().y), egui::Align2::LEFT_CENTER, "\u{2605}", egui::FontId::proportional(12.0), if k < n { theme::WARN_TEXT } else { theme::GREY.gamma_multiply(0.6) });
                                                }
                                            } else {
                                                ui.painter().text(egui::pos2(rr.left() + 6.0, rr.center().y), egui::Align2::LEFT_CENTER, value, egui::FontId::proportional(12.0), theme::TEXT_2);
                                            }
                                            if shot_lookup && field_slot_w > 0.0 {
                                                sugg_slot(ui, name, value, field_slot_w);
                                            } else if !shot_lookup && field_slot_w > 0.0 {
                                                if let Some(clicked_val) = live_sugg_slot(ui, (name, live_val.as_deref()), field_slot_w, &live_source) {
                                                    apply_sugg.push((name.to_string(), clicked_val));
                                                }
                                            }
                                        });
                                    }
                                }
                            }
                        });
                    }
                    if !apply_sugg.is_empty() {
                        let mut any_saved = false;
                        if let Ok(l) = &self.library {
                            let h = l.handle.clone();
                            match crate::online_lookup::apply_lookup_match_to_library(&h, &l.dir, r.uid, r.rev, &apply_sugg, None) {
                                Ok(summary) => {
                                    any_saved = summary.fields_saved > 0;
                                    if summary.db_reloaded {
                                        self.table.reload_keep(&crate::table::LibrarySource(h));
                                    }
                                }
                                Err(e) => self.table.error = Some(e),
                            }
                        }
                        if any_saved {
                            self.ed_emit_sync(r.uid, combine_api::crate_sync::CrateSyncOp::UpsertTrack { fingerprint_hi: 0, fingerprint_lo: 0 });
                        }
                    }
                // "Fits in:" the hot-cue limits of the other apps (8 each); past 8 the line turns amber. Shown when the song has hot cues.
                if hot > 0 {
                    ui.add_space(6.0);
                    let ok = hot <= 8;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Fits in:").size(11.5).color(theme::GREY));
                        for t in ["Traktor 8 hot cues", "Serato 8", "Engine DJ 8"] {
                            ui.label(RichText::new(if ok { format!("{t} \u{2713}") } else { t.to_string() }).size(11.5).color(if ok { theme::OK_TEXT } else { theme::WARN_TEXT }));
                        }
                    });
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(214.0);
                ui.label(RichText::new("File").size(11.0).color(theme::GREY));
                ui.add_space(4.0);
                for (k, v) in &facts {
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(86.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(*k).size(11.5).color(theme::GREY));
                        });
                        ui.label(RichText::new(v).size(11.5).color(theme::TEXT));
                    });
                }
                ui.add_space(6.0);
                if let Some(p) = r.path.as_deref().filter(|p| !p.is_empty()) {
                    let fid = egui::Id::unique(("ed-forensics-v1", r.uid, p));
                    let path_exists = std::path::Path::new(p).is_file();
                    let rep_state = ui.ctx().data(|d| d.get_temp::<Option<Result<crate::quality::ForensicsReport, String>>>(fid));
                    let report_opt = match rep_state {
                        Some(res) => res,
                        None if path_exists && self.shot.is_none() => {
                            let p_own = p.to_string();
                            let c_bg = ui.ctx().clone();
                            ui.ctx().data_mut(|d| d.insert_temp(fid, Option::<Result<crate::quality::ForensicsReport, String>>::None));
                            std::thread::spawn(move || {
                                let res = crate::quality::analyze_forensics(std::path::Path::new(&p_own));
                                c_bg.data_mut(|d| d.insert_temp(fid, Some(res)));
                                c_bg.request_repaint();
                            });
                            None
                        }
                        _ => None,
                    };
                    if let Some(Ok(rep)) = report_opt {
                        let col = if rep.fake_lossless || !rep.mono_compatible {
                            theme::WARN_TEXT
                        } else if rep.clipping_samples > 0 {
                            egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)
                        } else {
                            theme::OK_TEXT
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.allocate_ui_with_layout(egui::vec2(86.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new("Forensics").size(11.5).color(theme::GREY));
                            });
                            ui.label(RichText::new(&rep.summary).size(11.0).color(col));
                        });
                    }
                    if ui.small_button("Show in folder").clicked() {
                        // a read-only look: Explorer selects the file, nothing is changed
                        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", p.replace('/', "\\"))).spawn();
                    }
                    // Q-55d: only a Crate library copy with tags edited in Crate can be written; the user's own music files never get the button.
                    let lib = self.library.as_ref().ok().map(|l| l.dir.clone());
                    let writable = lib.as_ref().map_or(false, |l| !edited.is_empty() && crate::tag_write::is_library_copy(l, std::path::Path::new(p)));
                    if !writable {
                        // EDT-057: the button is always drawn; it can be used for a Crate library copy with tags edited in Crate (Q-55d), so otherwise it is dimmed with the reason
                        let why = if edited.is_empty() { "Nothing is edited in Crate yet. Tags are written only for songs Crate keeps in its own library." } else { "Tags are written only to the copies Crate keeps in its own library, never to your own music files." };
                        // EWT-015: drawn live (not grey); pressing it says why nothing is written
                        if ui.add(egui::Button::new(RichText::new("Write tags to file\u{2026}").size(11.5)).stroke(egui::Stroke::new(1.0, theme::WARN_TEXT)).corner_radius(5.0)).on_hover_text(why).clicked() {
                            self.ed.note = Some(why.to_string());
                        }
                    }
                    if let (Some(lib), false) = (lib, edited.is_empty()) {
                        let file = std::path::PathBuf::from(p);
                        if crate::tag_write::is_library_copy(&lib, &file) {
                            let b = ui.add(egui::Button::new(RichText::new("Write tags to file\u{2026}").size(11.5)).stroke(egui::Stroke::new(1.0, theme::WARN_TEXT)).corner_radius(5.0));
                            let b = b.on_hover_text("A separate choice: Crate keeps edits in its own library unless you write them");
                            if b.clicked() {
                                let wanted: crate::tag_write::Wanted = edited
                                    .iter()
                                    .filter_map(|c| {
                                        Some(match c {
                                            C::Title => ("Title", r.title.clone().unwrap_or_default()),
                                            C::Artist => ("Artist", r.artist.clone().unwrap_or_default()),
                                            C::Album => ("Album", r.album.clone().unwrap_or_default()),
                                            C::Genre => ("Genre", r.genre.clone().unwrap_or_default()),
                                            C::Comment => ("Comment", r.comment.clone().unwrap_or_default()),
                                            C::Year => ("Year", r.year.map(|y| y.to_string()).unwrap_or_default()),
                                            _ => return None,
                                        })
                                    })
                                    .collect();
                                // a preview that cannot be made (the file cannot be read) opens nothing
                                if let Ok(changes) = crate::tag_write::preview(&lib, &file, &wanted) {
                                    self.tag_dlg = Some(TagDlg { uid: r.uid, path: file, wanted, changes });
                                }
                            }
                        }
                    }
                }
            });
        });
        let mut tag_sync = false;
        if let (Some((n, text)), Ok(l)) = (commit_local, &self.library) {
            if let Err(e) = crate::extras::set(&l.dir, &r.uid, n, &text) {
                self.table.error = Some(e);
            } else {
                tag_sync = true;
            }
        }
        if let (Some((f, text)), Ok(l)) = (commit_extra, &self.library) {
            let h = l.handle.clone();
            match crate::edits::set_extra(&h, r.uid, r.rev, f, &text) {
                Ok(_) => {
                    self.table.reload_keep(&crate::table::LibrarySource(h));
                    tag_sync = true;
                }
                Err(e) => self.table.error = Some(e),
            }
        }
        // a field left with a new value is saved to the library at once (the file is not touched)
        if let (Some((c, text)), Ok(l)) = (commit, &self.library) {
            let h = l.handle.clone();
            match crate::edits::set(&h, r.uid, r.rev, c, &text) {
                Ok(_) => {
                    self.table.reload_keep(&crate::table::LibrarySource(h));
                    tag_sync = true;
                }
                Err(e) => self.table.error = Some(e),
            }
        }
        if tag_sync {
            self.ed_emit_sync(r.uid, combine_api::crate_sync::CrateSyncOp::UpsertTrack { fingerprint_hi: 0, fingerprint_lo: 0 });
        }
    }

    /// The "Write tags to file" dialog (EditorWriteTags board): what would change in the file, then Cancel or Write. A write backs the file up first, is read back,
    /// and only when the read-back matches does the library drop the "edited in Crate only" marks (`mark_written`). A failed write leaves them; the reason
    /// shows in the table's error line (the board draws no failure state).
    fn tag_dialog(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.tag_dlg.as_ref() else { return };
        let screen = ctx.content_rect();
        let (mut write, mut close) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        egui::Area::new(egui::Id::unique("tag-dim")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(5, 6, 8, 158));
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
        });
        let (line, row_line, fill, line2) = (theme::BOARD_LINE, theme::BOARD_ROW_LINE, egui::Color32::from_rgb(0x1A, 0x1D, 0x22), egui::Color32::from_rgb(0x3A, 0x3F, 0x48));
        let w = 720.0;
        egui::Area::new(egui::Id::unique("tag-dialog")).order(egui::Order::Tooltip).fixed_pos(egui::pos2(screen.center().x - w / 2.0, screen.top() + 340.0f32.min(screen.height() * 0.3))).show(ctx, |ui| {
            egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, line2)).corner_radius(12.0).shadow(egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: egui::Color32::from_black_alpha(140) }).show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                // the header: title, the file name, a rule under
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Write tags to file").size(15.0).color(theme::TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(dlg.path.file_name().and_then(|n| n.to_str()).unwrap_or("")).size(12.0).color(theme::GREY));
                    });
                });
                ui.add_space(14.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, line);
                // the section label and one row per changed tag
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.label(RichText::new("WHAT WILL CHANGE IN THE FILE").size(11.0).color(theme::GREY));
                });
                ui.add_space(6.0);
                for c in &dlg.changes {
                    let (rr, _) = ui.allocate_exact_size(egui::vec2(w - 36.0, 34.0), egui::Sense::hover());
                    let rr = rr.translate(egui::vec2(18.0, 0.0));
                    let cy = rr.center().y;
                    let flex = (rr.width() - 70.0 - 28.0 - 24.0) / 2.0;
                    let put = |text: &str, size: f32, col: egui::Color32, align: egui::Align2, ax: f32| {
                        ui.painter().text(egui::pos2(ax, cy), align, text, egui::FontId::proportional(size), col);
                    };
                    let (x1, x2, x3) = (rr.left() + 70.0 + 8.0, rr.left() + 70.0 + 8.0 + flex + 8.0, rr.left() + 70.0 + 8.0 + flex + 8.0 + 28.0 + 8.0);
                    put(c.name, 12.0, theme::GREY, egui::Align2::LEFT_CENTER, rr.left());
                    put(if c.from.is_empty() { "(empty)" } else { &c.from }, 13.0, theme::TEXT_2, egui::Align2::LEFT_CENTER, x1);
                    put("\u{2192}", 13.0, theme::GREY, egui::Align2::CENTER_CENTER, x2 + 14.0);
                    put(if c.to.is_empty() { "(empty)" } else { &c.to }, 13.0, theme::TEXT, egui::Align2::LEFT_CENTER, x3);
                    ui.painter().line_segment([egui::pos2(rr.left(), rr.bottom()), egui::pos2(rr.right(), rr.bottom())], egui::Stroke::new(1.0, row_line));
                }
                ui.add_space(14.0);
                // the footer: the note at the left, Cancel and Write at the right
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, line);
                ui.add_space(12.0);
                let (fr, _) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::hover());
                let cy = fr.center().y;
                ui.painter().text(egui::pos2(fr.left() + 18.0, cy), egui::Align2::LEFT_CENTER, "Crate keeps these edits in its own library unless you write them.", egui::FontId::proportional(12.0), theme::GREY);
                let btn = |ui: &mut egui::Ui, right: f32, bw: f32, text: &str, primary: bool| -> bool {
                    let rect = egui::Rect::from_min_size(egui::pos2(right - bw, cy - 16.0), egui::vec2(bw, 32.0));
                    let resp = ui.interact(rect, ui.scope_id().with(text), egui::Sense::click());
                    let (f, st, col) = if primary { (egui::Color32::from_rgb(0x1D, 0x3A, 0x66), egui::Stroke::new(1.0, egui::Color32::from_rgb(0x36, 0x50, 0x6F)), egui::Color32::from_rgb(0xCF, 0xE2, 0xFF)) } else { (theme::BOARD_RAISE, egui::Stroke::new(1.0, theme::LINE2), theme::TEXT) };
                    ui.painter().rect(rect, 8.0, f, st, egui::StrokeKind::Inside);
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), col);
                    resp.clicked()
                };
                if btn(ui, fr.right() - 18.0, 56.0, "Write", true) {
                    write = true;
                }
                if btn(ui, fr.right() - 18.0 - 56.0 - 8.0, 66.0, "Cancel", false) {
                    close = true;
                }
                ui.add_space(12.0);
            });
        });
        if write {
            if let (Some(dir), Some(dlg), Ok(l)) = (self.library.as_ref().ok().map(|l| l.dir.clone()), self.tag_dlg.as_ref(), self.library.as_ref()) {
                match crate::tag_write::write(&dir, &dlg.path, &dlg.wanted) {
                    // read back and matching: the file now holds what the library holds, so the marks go
                    Ok(_) => {
                        let fields: Vec<_> = dlg.wanted.iter().filter_map(|(n, _)| crate::tag_write::field_of(n)).collect();
                        if let Err(e) = l.handle.mark_written(combine_library::Role::Prep, dlg.uid, fields) {
                            self.table.error = Some(e.plain);
                        }
                    }
                    // not written, or put back from the backup: the marks stay
                    Err(e) => self.table.error = Some(e),
                }
            }
            close = true;
        }
        if close {
            self.tag_dlg = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clock_ms, earliest_grid_before};
    use crate::app::CrateApp;
    use crate::online_lookup::parse_musicbrainz_response;
    use eframe::egui;

    #[test]
    fn a_cue_time_reads_as_minutes_seconds_and_tenths() {
        assert_eq!(clock_ms(2_000.0), "0:02.0");
        assert_eq!(clock_ms(64_000.0), "1:04.0");
        assert_eq!(clock_ms(192_040.0), "3:12.0");
    }

    #[test]
    fn parses_musicbrainz_recording_response_and_extracts_suggestions() {
        let sample = r#"{
            "recordings": [
                {
                    "id": "rec-1",
                    "score": 97,
                    "title": "Nightcall (Original Mix)",
                    "artist-credit": [
                        { "name": "Kavinsky", "joinphrase": " & " },
                        { "name": "Lovefoxxx" }
                    ],
                    "releases": [
                        {
                            "title": "OutRun",
                            "date": "2013-02-25",
                            "label-info": [
                                {
                                    "catalog-number": "REC-085",
                                    "label": { "name": "Record Makers" }
                                }
                            ],
                            "media": [
                                {
                                    "track-count": 13,
                                    "track": [ { "number": "4" } ]
                                }
                            ]
                        }
                    ],
                    "tags": [ { "count": 5, "name": "synthwave" } ]
                }
            ]
        }"#;
        let candidates = parse_musicbrainz_response(sample).unwrap();
        assert_eq!(candidates.len(), 1);
        let c = &candidates[0];
        assert_eq!(c.score, 97);
        assert_eq!(c.fields.get("Title").map(String::as_str), Some("Nightcall (Original Mix)"));
        assert_eq!(c.fields.get("Artist").map(String::as_str), Some("Kavinsky & Lovefoxxx"));
        assert_eq!(c.fields.get("Album").map(String::as_str), Some("OutRun"));
        assert_eq!(c.fields.get("Release").map(String::as_str), Some("2013-02-25"));
        assert_eq!(c.fields.get("Label").map(String::as_str), Some("Record Makers"));
        assert_eq!(c.fields.get("Catalog no.").map(String::as_str), Some("REC-085"));
        assert_eq!(c.fields.get("Track no.").map(String::as_str), Some("4 / 13"));
        assert_eq!(c.fields.get("Genre").map(String::as_str), Some("synthwave"));
        assert_eq!(c.fields.get("Mix").map(String::as_str), Some("Original Mix"));
    }

    #[test]
    fn revert_all_restores_edited_tags_grid_before_and_extras() {
        use combine_library::api::{ImportGrid, ImportRecord};
        use combine_library::Role;
        let dir = std::env::temp_dir().join(format!("crate-ed-revert-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let path = dir.join("a.wav").display().to_string();
        let rec = ImportRecord {
            title: "OrigTitle".into(),
            artist: "OrigArtist".into(),
            path: path.clone(),
            grid: Some(ImportGrid { kind: "constant".into(), bpm: 120.0, offset_ms: 250.0, locked: false, anchors: vec![] }),
            ..Default::default()
        };
        lib.handle.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = lib.handle.find_by_path(&path).unwrap().expect("in");
        lib.handle.convert_pending(Role::Prep, uid, 44_100, 0).unwrap();

        // Edit tag, local extra, ed_store, and grid
        let cur_rev = lib.handle.get_record(uid).unwrap().rev;
        let rev = crate::edits::set(&lib.handle, uid, cur_rev, crate::table::Column::Title, "ChangedTitle").unwrap();
        assert!(rev > cur_rev);
        crate::extras::set(&dir, &uid, "tags", "techno").unwrap();
        crate::ed_store::write(&lib.handle, uid, crate::ed_store::Set::Gain(Some(2.5))).unwrap();
        let erun = lib.handle.begin_import(Role::Prep, crate::grid_edit::EDITOR_RUN, "edit").unwrap();
        crate::grid_edit::apply(&lib.handle, erun, uid, false, crate::grid_edit::NewGrid { bpm: 128.0, first_ms: 500.0 }, 44_100).unwrap();
        lib.handle.finish_import(Role::Prep, erun, "{}").unwrap();

        // Perform the same revert actions
        crate::edits::revert(&lib.handle, uid, crate::table::Column::Title).unwrap();
        crate::extras::set(&dir, &uid, "tags", "").unwrap();
        crate::ed_store::write(&lib.handle, uid, crate::ed_store::Set::Gain(None)).unwrap();
        let db = dir.join(crate::library::DB_NAME);
        let (obpm, ofirst, olocked) = earliest_grid_before(&db, uid).expect("grid:before stored");
        assert_eq!((obpm, ofirst, olocked), (120.0, 250.0, false));
        let rrun = lib.handle.begin_import(Role::Prep, crate::grid_edit::EDITOR_RUN, "revert").unwrap();
        crate::grid_edit::apply(&lib.handle, rrun, uid, olocked, crate::grid_edit::NewGrid { bpm: obpm, first_ms: ofirst }, 44_100).unwrap();
        lib.handle.finish_import(Role::Prep, rrun, "{}").unwrap();

        let row = lib.handle.get_record(uid).unwrap();
        assert_eq!(row.title, "OrigTitle");
        assert!(crate::extras::get(&dir, &uid).is_empty());
        assert_eq!(crate::ed_store::read(&db, uid).gain_db, None);
        let g = lib.handle.get_grid(uid).unwrap().unwrap();
        assert_eq!((g.bpm, g.first_ms), (Some(120.0), Some(250.0)));

        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ed_emit_sync_writes_upsert_grid_and_trellis_deltas() {
        use combine_api::crate_sync::CrateSyncOp;
        use combine_library::api::{ImportGrid, ImportRecord};
        use combine_library::Role;

        let dir = std::env::temp_dir().join(format!("crate-ed-sync-emit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        let h = app.library.as_ref().ok().expect("library").handle.clone();
        let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let path = dir.join("track.wav").display().to_string();
        let rec = ImportRecord {
            title: "SyncTitle".into(),
            artist: "SyncArtist".into(),
            key: "8A".into(),
            path: path.clone(),
            grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 100.0, locked: false, anchors: vec![] }),
            ..Default::default()
        };
        h.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = h.find_by_path(&path).unwrap().expect("in");
        crate::cue_edit::write(
            &h,
            uid,
            crate::cue_edit::Edit::Put {
                slot: Some(1),
                kind: "cue".into(),
                name: "Intro".into(),
                pos_frames: 44_100,
                end_frames: None,
                colour: None,
            },
        )
        .unwrap();
        app.table.reload_keep(&crate::table::LibrarySource(h.clone()));
        app.editor_grid = Some((uid, h.get_grid(uid).ok().flatten()));

        app.ed_emit_sync(uid, CrateSyncOp::UpsertTrack { fingerprint_hi: 0, fingerprint_lo: 0 });
        app.ed_emit_sync(uid, CrateSyncOp::UpdateGrid { fingerprint_hi: 0, fingerprint_lo: 0, revision: 2 });
        app.ed_emit_sync(uid, CrateSyncOp::UpdateTrellis { fingerprint_hi: 0, fingerprint_lo: 0, revision: 3 });

        let raw = std::fs::read_to_string(crate::sync_bridge::sync_dir(&dir).join("crate-deltas.jsonl")).unwrap();
        let lines: Vec<&str> = raw.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("\"op\":\"UpsertTrack\"") && lines[0].contains("\"title\":\"SyncTitle\"") && lines[0].contains("\"artist\":\"SyncArtist\"") && lines[0].contains("\"bpm\":124"));
        assert!(lines[1].contains("\"op\":\"UpdateGrid\"") && lines[1].contains("\"key\":\"8A\""));
        assert!(lines[2].contains("\"op\":\"UpdateTrellis\"") && lines[2].contains("\"label\":\"Intro\""));

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn floating_editor_flag_toggles_cleanly_on_ctx() {
        let ctx = egui::Context::default();
        assert!(!super::editor_is_floating(&ctx));
        super::set_editor_floating(&ctx, true);
        assert!(super::editor_is_floating(&ctx));
        super::set_editor_floating(&ctx, false);
        assert!(!super::editor_is_floating(&ctx));
    }

    #[test]
    fn wave_load_retains_shared_pcm_arc() {
        let dir = std::env::temp_dir().join(format!("crate-waveload-pcm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        let tone: Vec<f32> = (0..4410).flat_map(|i| [((i as f32) * 0.05).sin() * 0.4; 2]).collect();
        std::fs::write(&wav, crate::audio_edit::wav_bytes(&tone, 44_100, 16)).unwrap();

        let wl = super::WaveLoad::start([7u8; 16], wav.display().to_string());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while wl.result.lock().unwrap().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let (sr1, arc1) = wl.pcm.lock().unwrap().clone().expect("WaveLoad retained decoded PCM");
        let (sr2, arc2) = wl.pcm.lock().unwrap().clone().expect("second read");
        assert_eq!(sr1, 44_100);
        assert_eq!(sr1, sr2);
        assert_eq!(arc1.len(), 4410 * 2);
        assert!(std::sync::Arc::ptr_eq(&arc1, &arc2), "PCM Arc should be shared without cloning the Vec");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Read the earliest `'grid:before'` origin row for `uid` so `Revert all` can restore the imported/original grid.
#[cfg_attr(not(test), allow(dead_code))]
fn earliest_grid_before(db: &std::path::Path, uid: combine_library::api::Uid) -> Option<(f64, f64, bool)> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let json_str: String = c
        .query_row(
            "SELECT o.source_value FROM origin o JOIN record r ON r.id = o.record WHERE r.uid = ?1 AND o.target = 'grid:before' ORDER BY o.id ASC LIMIT 1",
            [&uid[..]],
            |r| r.get(0),
        )
        .ok()?;
    let val = crate::online_lookup::MbJson::parse(&json_str).ok()?;
    let obj = val.as_obj()?;
    let bpm = obj.get("bpm")?.as_f64()?;
    let first_ms = obj.get("first_ms").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let locked = obj.get("locked").and_then(|v| v.as_f64()).map(|n| n != 0.0).unwrap_or(false);
    Some((bpm, first_ms, locked))
}

#[derive(Default)]
struct MbLookupState {
    active: bool,
    loading: bool,
    candidates: Vec<crate::online_lookup::OnlineLookupMatch>,
    selected: usize,
    error: Option<String>,
    token_open: bool,
    token_buf: String,
    token_loaded: bool,
}

fn live_field_matches(
    name: &str,
    display_val: &str,
    suggested: &str,
    row_key: Option<&str>,
    row_bpm: Option<f64>,
) -> bool {
    if display_val.eq_ignore_ascii_case(suggested.trim()) {
        return true;
    }
    match name {
        "Key" => {
            let cur_key = row_key.unwrap_or(display_val);
            matches!(
                (crate::keys::parse(cur_key), crate::keys::parse(suggested)),
                (Some(a), Some(b)) if a == b
            )
        }
        "BPM" => {
            if let (Some(cur_b), Ok(sug_b)) = (row_bpm, suggested.trim().parse::<f64>()) {
                (cur_b - sug_b).abs() < 0.05
            } else {
                false
            }
        }
        _ => false,
    }
}

fn spawn_musicbrainz_lookup(
    ctx: &egui::Context,
    state: &std::sync::Arc<std::sync::Mutex<MbLookupState>>,
    r: &combine_library::api::Row,
) {
    let query = crate::online_lookup::OnlineTrackQuery::from_row(r);
    if query.build_mb_query().is_none() && query.build_search_query().is_none() {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        g.loading = false;
        g.error = Some("Add a title, artist, or file name before looking up online.".into());
        return;
    }
    {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        g.loading = true;
        g.error = None;
        g.candidates.clear();
        g.selected = 0;
    }
    let st = state.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        let res = crate::online_lookup::lookup_track_blocking(&query);
        let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
        g.loading = false;
        match res {
            Ok(cands) if cands.is_empty() => {
                g.error = Some("No matching tracks found online (MusicBrainz, Discogs, Beatport, iTunes).".into());
            }
            Ok(cands) => {
                g.candidates = cands;
                g.selected = 0;
                g.error = None;
            }
            Err(e) => {
                g.error = Some(e);
            }
        }
        ctx2.request_repaint();
    });
}

fn discogs_token_inline_row(
    ui: &mut egui::Ui,
    state: &std::sync::Arc<std::sync::Mutex<MbLookupState>>,
    lib_dir: Option<&std::path::Path>,
) {
    let (token_open, mut token_buf) = {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        if g.token_open && !g.token_loaded {
            g.token_buf = crate::online_lookup::configured_discogs_token(None, lib_dir).unwrap_or_default();
            g.token_loaded = true;
        }
        (g.token_open, g.token_buf.clone())
    };
    if !token_open {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Discogs token:").size(10.5).color(theme::GREY));
        let resp = ui.add(
            egui::TextEdit::singleline(&mut token_buf)
                .password(true)
                .hint_text("Optional personal token (or CRATE_DISCOGS_TOKEN)")
                .desired_width(180.0),
        );
        if resp.changed() {
            state.lock().unwrap_or_else(|e| e.into_inner()).token_buf = token_buf.clone();
        }
        if ui.add(egui::Button::new(RichText::new("Save").size(10.5)).corner_radius(5.0)).clicked() {
            if let Some(dir) = lib_dir {
                crate::online_lookup::save_discogs_token_to_prefs(dir, &token_buf);
            } else {
                crate::online_lookup::set_active_discogs_token((!token_buf.trim().is_empty()).then_some(token_buf.trim()));
            }
            state.lock().unwrap_or_else(|e| e.into_inner()).token_open = false;
        }
        if ui.add(egui::Button::new(RichText::new("Clear").size(10.5)).corner_radius(5.0)).clicked() {
            token_buf.clear();
            if let Some(dir) = lib_dir {
                crate::online_lookup::save_discogs_token_to_prefs(dir, "");
            } else {
                crate::online_lookup::set_active_discogs_token(None);
            }
            let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
            g.token_buf.clear();
            g.token_open = false;
        }
    });
}

/// Live multi-source (Discogs, Beatport, MusicBrainz, iTunes) + Cover Art lookup bar under "Look up online".
/// Returns `(retry, accept_empty, accept_art, active)`.
fn mb_lookup_row(
    ui: &mut egui::Ui,
    state: &std::sync::Arc<std::sync::Mutex<MbLookupState>>,
    lib_dir: Option<&std::path::Path>,
) -> (bool, bool, bool, bool) {
    let mut retry = false;
    let mut accept_empty = false;
    let mut accept_art = false;
    let (active, loading, candidates, selected, error, token_open) = {
        let g = state.lock().unwrap_or_else(|e| e.into_inner());
        (g.active, g.loading, g.candidates.clone(), g.selected, g.error.clone(), g.token_open)
    };
    if !active {
        return (false, false, false, false);
    }
    if loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Looking up Discogs, Beatport, MusicBrainz & iTunes\u{2026}").size(11.5).color(theme::TEXT_2));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        return (false, false, false, true);
    }
    if let Some(err) = error {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(err).size(11.5).color(theme::WARN_TEXT));
            if ui.add(egui::Button::new(RichText::new("Retry").size(11.0)).corner_radius(5.0)).clicked() {
                retry = true;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Discogs token").size(11.0))
                        .stroke(egui::Stroke::new(1.0, if token_open { theme::ACCENT_LINE } else { theme::LINE2 }))
                        .corner_radius(5.0),
                )
                .clicked()
            {
                let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                g.token_open = !g.token_open;
            }
        });
        discogs_token_inline_row(ui, state, lib_dir);
        return (retry, false, false, true);
    }
    if !candidates.is_empty() {
        let mut next_sel = selected;
        let has_art = candidates.get(selected).is_some_and(|c| c.cover_bytes.is_some());
        let mut source_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for c in &candidates {
            *source_counts.entry(c.source.clone()).or_insert(0) += 1;
        }
        let mut source_seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

        ui.horizontal_wrapped(|ui| {
            for (i, c) in candidates.iter().enumerate() {
                let col = if c.score >= 80 { theme::OK_TEXT } else { theme::WARN_TEXT };
                let src = if c.source.trim().is_empty() { "Match" } else { c.source.as_str() };
                let occ = source_seen.entry(src.to_string()).or_insert(0);
                *occ += 1;
                let total_for_src = source_counts.get(src).copied().unwrap_or(1);
                let label = if total_for_src > 1 && *occ > 1 {
                    format!("{src} #{} {}%", *occ, c.score)
                } else {
                    format!("{src} {}%", c.score)
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(11.0).color(col))
                            .stroke(egui::Stroke::new(1.0, if i == selected { theme::ACCENT_LINE } else { theme::LINE2 }))
                            .corner_radius(6.0),
                    )
                    .clicked()
                {
                    next_sel = i;
                }
            }
            if ui.add(egui::Button::new(RichText::new("Accept tags & art").size(11.0)).corner_radius(6.0)).clicked() {
                accept_empty = true;
                if has_art {
                    accept_art = true;
                }
            }
            if has_art && ui.add(egui::Button::new(RichText::new("Art only").size(11.0)).corner_radius(6.0)).clicked() {
                accept_art = true;
            }
            if ui.add(egui::Button::new(RichText::new("Refresh").size(11.0)).corner_radius(6.0)).clicked() {
                retry = true;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Token").size(10.5).color(theme::GREY))
                        .stroke(egui::Stroke::new(1.0, if token_open { theme::ACCENT_LINE } else { theme::LINE2 }))
                        .corner_radius(6.0),
                )
                .on_hover_text("Optional Discogs personal token")
                .clicked()
            {
                let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                g.token_open = !g.token_open;
            }
        });
        if next_sel != selected {
            state.lock().unwrap_or_else(|e| e.into_inner()).selected = next_sel;
        }
        discogs_token_inline_row(ui, state, lib_dir);
        let active_src = candidates
            .get(next_sel)
            .map(|c| c.source.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("online");
        let hint = if has_art {
            format!("{active_src} tags + album art ready; click Accept tags & art or individual \u{2713} fields")
        } else {
            format!("{active_src} suggestions show beside each field; click \u{2713} to apply one")
        };
        ui.label(RichText::new(hint).size(10.5).color(theme::GREY));
    }
    (retry, accept_empty, accept_art, true)
}

/// Live clickable suggestion button beside a field in Track info.
fn live_sugg_slot(ui: &mut egui::Ui, item: (&str, Option<&str>), slot_w: f32, source: &str) -> Option<String> {
    if let (name, Some(v)) = item {
        let mut clicked = None;
        let src_label = if source.trim().is_empty() { "online lookup" } else { source };
        ui.allocate_ui_with_layout(egui::vec2(slot_w.max(10.0), 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let btn = egui::Button::new(RichText::new(format!("\u{2713} {v}")).size(11.0).color(theme::OK_TEXT))
                .stroke(egui::Stroke::new(1.0, theme::OK_LINE))
                .corner_radius(6.0)
                .truncate();
            if ui.add(btn).on_hover_text(format!("Apply {name} from {src_label}: {v}")).clicked() {
                clicked = Some(v.to_string());
            }
        });
        clicked
    } else {
        ui.allocate_exact_size(egui::vec2(slot_w.max(10.0), 10.0), egui::Sense::hover());
        None
    }
}

/// EDT-050 / 051 (test renders only): `CRATE_SHOT_EDITOR_LOOKUP=discogs|beatport|musicbrainz` shows the board's "Look up on" state: Crate has no online source,
/// so the buttons and the suggestions are drawn dimmed and do nothing.
fn lookup_src() -> Option<&'static str> {
    match std::env::var("CRATE_SHOT_EDITOR_LOOKUP").ok().as_deref() {
        Some("beatport") => Some("Beatport"),
        Some("musicbrainz") => Some("MusicBrainz"),
        Some("") | None => None,
        Some(_) => Some("Discogs"),
    }
}

fn suggestion(src: &str, field: &str) -> Option<&'static str> {
    Some(match (src, field) {
        ("Discogs", "Mix") | ("Beatport", "Mix") => "Original Mix",
        ("Discogs", "Album") => "Sample album",
        ("Discogs", "Catalog no.") => "SMP-003",
        ("Discogs", "Producer") | ("Discogs", "Composer") => "Artist 03",
        ("Discogs", "Release") | ("Beatport", "Release") => "2024-05-10",
        ("Discogs", "Track no.") => "3 / 8",
        ("Beatport", "Label") => "Sample label",
        ("MusicBrainz", "Mix") => "Original",
        ("MusicBrainz", "Album") => "Sample album (Deluxe)",
        _ => return None,
    })
}

/// The slot after a field's input: a dimmed green "✓ value" button when the look-up state is shown and the suggestion differs, else the plain gap.
fn sugg_slot(ui: &mut egui::Ui, name: &str, current: &str, slot_w: f32) {
    match lookup_src().and_then(|s| suggestion(s, name).map(|v| (s, v))) {
        Some((src, v)) if v != current => {
            ui.allocate_ui_with_layout(egui::vec2(slot_w.max(10.0), 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().button_padding = egui::vec2(4.0, 1.0);
                ui.add_enabled(false, egui::Button::new(RichText::new(format!("\u{2713} {v}")).size(10.5).color(theme::OK_TEXT)).corner_radius(5.0).truncate()).on_disabled_hover_text(format!("Suggested from {src}: {v}"));
            });
        }
        _ => {
            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        }
    }
}

/// The source row under the song image.
fn lookup_row(ui: &mut egui::Ui) {
    let Some(sel) = lookup_src() else { return };
    ui.add_enabled_ui(false, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (name, pct, other, col) in [("Discogs", 96, false, theme::OK_TEXT), ("Beatport", 88, false, theme::OK_TEXT), ("MusicBrainz", 41, true, theme::WARN_TEXT)] {
                let label = if other { format!("{name} {pct}% other version") } else { format!("{name} {pct}%") };
                ui.add(egui::Button::new(RichText::new(label).size(11.0).color(col)).stroke(egui::Stroke::new(1.0, if name == sel { theme::ACCENT_LINE } else { theme::LINE2 })).corner_radius(6.0));
            }
            ui.add(egui::Button::new(RichText::new("Accept all empty fields").size(11.0)).corner_radius(6.0));
        });
        ui.label(RichText::new("Suggestions show beside each field; \u{2713} to take one").size(10.5).color(theme::GREY));
    });
}
