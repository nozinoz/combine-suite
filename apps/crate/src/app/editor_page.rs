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
            w.push([kick, 0.3, hat, top, -top, 0.0]);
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

fn clock_ms(ms: f64) -> String {
    let t = (ms / 100.0).round() as u64; // tenths of a second
    format!("{}:{:02}.{}", t / 600, (t / 10) % 60, t % 10)
}

/// The File column's facts for a song: format, sample rate, bit depth, bitrate, channels, length, size, location, played. Read once per song from the
/// file's own properties (read-only) and kept for the session; what cannot be read is left out.
fn file_facts(ctx: &egui::Context, r: &combine_library::api::Row, db: Option<&std::path::Path>) -> Vec<(&'static str, String)> {
    let id = egui::Id::new(("ed-file-facts", r.uid));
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
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new("crate_editor_floating_open"))).unwrap_or(false)
}

fn set_editor_floating(ctx: &egui::Context, v: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("crate_editor_floating_open"), v));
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
            egui::Area::new(egui::Id::new("editor-dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
                ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(140));
                ui.allocate_rect(screen, egui::Sense::click_and_drag());
            });
            // EDF-005: the caption chip above the window
            egui::Area::new(egui::Id::new("editor-chip")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.left() + 240.0, screen.top() + 112.0)).show(ctx, |ui| {
                egui::Frame::new().fill(theme::BOARD_BAR.gamma_multiply(0.92)).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(14.0).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                    ui.label(RichText::new("Opened from Edit grid and cues \u{00B7} floats over the library \u{00B7} Esc or Done closes it").size(12.0).color(theme::TEXT_2));
                });
            });
            let lower_max_h = (screen.height() - 150.0 - 44.0 - 28.0 - 265.0).max(160.0);
            egui::Area::new(egui::Id::new("editor-window")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.left() + 240.0, screen.top() + 150.0)).show(ctx, |ui| {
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
            let resp = ui.interact(rect, ui.id().with(text), egui::Sense::click());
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
        let pop_resp = ui.interact(pop_rect, ui.id().with("pop-out-btn"), egui::Sense::click());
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
        ui.interact(brect, ui.id().with("audacity-tip"), egui::Sense::hover()).on_hover_text(tip);
        if std::env::var_os("CRATE_SHOT_EDITOR_TIP").is_some() {
            let g = ui.painter().layout_no_wrap(tip.to_string(), egui::FontId::proportional(12.0), theme::TEXT);
            let tw = g.size().x + 16.0;
            let th = g.size().y + 10.0;
            let x = brect.left().min(ui.ctx().content_rect().right() - tw - 8.0);
            let tr = egui::Rect::from_min_size(egui::pos2(x, brect.bottom() + 6.0), egui::vec2(tw, th));
            let tp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.id().with("audacity-tip-layer")));
            tp.rect(tr, 4.0, theme::BOARD_RAISE, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
            tp.galley(tr.min + egui::vec2(8.0, 5.0), g, theme::TEXT);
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
            ui.allocate_ui(egui::vec2(max_w, 0.0), |ui| {
                ui.set_max_width(max_w);
                egui::ScrollArea::vertical()
                    .id_salt("editor-lower-scroll")
                    .max_width((max_w - 18.0).max(200.0))
                    .max_height(max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        self.editor_lower_ui(ui, uid, r, aud_act, aud_start);
                    });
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
    fn revert_all_edits(&mut self, uid: combine_library::api::Uid) {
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

        // 4. Reset editor extras (downbeat, trim, gain, markers, lock)
        for s in [
            crate::ed_store::Set::Downbeat(0),
            crate::ed_store::Set::Trim(None, None),
            crate::ed_store::Set::Gain(None),
            crate::ed_store::Set::Markers(crate::ed_store::Markers::default()),
            crate::ed_store::Set::Locked(false),
        ] {
            let _ = crate::ed_store::write(&h, uid, s);
        }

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
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width((total - 262.0).max(300.0));
                ui.horizontal(|ui| {
                    // EDT-047: the song image Crate keeps for this song (copied into the library folder; the music file is not touched)
                    let xdir = self.library.as_ref().ok().map(|l| l.dir.clone());
                    let ext = xdir.as_ref().map(|d| crate::extras::get(d, &r.uid)).unwrap_or_default();
                    let img = ext.get("image").cloned().filter(|p| std::path::Path::new(p).is_file());
                    let tex = img.as_ref().and_then(|p| {
                        let id = egui::Id::new(("song-image", p.clone()));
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
                    let mb_id = egui::Id::new(("ed-mb-lookup", r.uid));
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
                            let (retry, acc_empty, acc_art, _act) = mb_lookup_row(ui, &mb_arc);
                            if retry {
                                start_lookup = true;
                            }
                            accept_all_empty = acc_empty;
                            if acc_art {
                                if let Some(d) = xdir.as_ref() {
                                    let art_bytes = {
                                        let g = mb_arc.lock().unwrap_or_else(|e| e.into_inner());
                                        g.candidates.get(g.selected).and_then(|c| c.cover_bytes.clone())
                                    };
                                    if let Some(bytes) = art_bytes {
                                        let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
                                        match crate::extras::keep_image_bytes(d, &r.uid, ext, &bytes) {
                                            Ok(dest) => {
                                                let p = dest.to_string_lossy().to_string();
                                                if let Err(e) = crate::extras::set(d, &r.uid, "image", &p) {
                                                    self.table.error = Some(e);
                                                } else {
                                                    ui.ctx().data_mut(|data| data.remove::<Option<egui::TextureHandle>>(egui::Id::new(("song-image", p))));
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
                        spawn_musicbrainz_lookup(ui.ctx(), &mb_arc, r);
                    }
                    if accept_all_empty {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("ed-mb-accept-empty", r.uid)), true));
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
                    let id = egui::Id::new(("ed-extra", r.uid, r.rev));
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
                    let mb_id = egui::Id::new(("ed-mb-lookup", r.uid));
                    let mb_arc: std::sync::Arc<std::sync::Mutex<MbLookupState>> = ui.ctx().data_mut(|d| {
                        d.get_temp_mut_or_insert_with(mb_id, || std::sync::Arc::new(std::sync::Mutex::new(MbLookupState::default()))).clone()
                    });
                    let live_sugg: std::collections::BTreeMap<String, String> = if !shot_lookup {
                        let g = mb_arc.lock().unwrap_or_else(|e| e.into_inner());
                        if g.active {
                            g.candidates.get(g.selected).map(|c| c.fields.clone()).unwrap_or_default()
                        } else {
                            Default::default()
                        }
                    } else {
                        Default::default()
                    };
                    let has_live_sugg = !live_sugg.is_empty();
                    let mb_accept_empty = ui.data(|d| d.get_temp::<bool>(egui::Id::new(("ed-mb-accept-empty", r.uid))).unwrap_or(false));
                    if mb_accept_empty {
                        ui.data_mut(|d| d.remove::<bool>(egui::Id::new(("ed-mb-accept-empty", r.uid))));
                    }
                    let mut apply_sugg: Vec<(&'static str, String)> = Vec::new();
                    let col_w = ((total - 262.0).max(300.0) - 12.0) / 4.0;
                    let slot_w = if has_live_sugg { 86.0 } else { 0.0 };
                    let in_w = (col_w - 66.0 - 22.0 - slot_w).max(90.0);
                    egui::Grid::new("ed-fields").num_columns(8).spacing([8.0, 6.0]).min_col_width(0.0).show(ui, |ui| {
                        for (i, (name, col, xf, value)) in fields.iter().enumerate() {
                            ui.allocate_ui_with_layout(egui::vec2(66.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new(*name).size(11.5).color(theme::GREY));
                            });
                            let id = egui::Id::new(("ed-field", r.uid, *name));
                            let live_val = live_sugg.get(*name).filter(|s| !s.is_empty() && s.as_str() != value.as_str()).cloned();
                            if mb_accept_empty && value.trim().is_empty() {
                                if let Some(ref sv) = live_val {
                                    apply_sugg.push((*name, sv.clone()));
                                }
                            }
                            match col {
                                Some(c) => {
                                    let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.clone());
                                    let is_edited = edited.contains(c) || (crate::board_sample::on() && *name == "Genre" && !value.is_empty());
                                    let mut te = egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(12.0)).desired_width(in_w);
                                    if is_edited {
                                        te = te.text_color(theme::WARN_TEXT);
                                    }
                                    let resp = ui.add_sized([in_w, 24.0], te);
                                    if is_edited {
                                        ui.painter().rect_stroke(resp.rect, 4.0, egui::Stroke::new(1.0, theme::WARN_TEXT), egui::StrokeKind::Outside);
                                        // the amber dot: this field was changed in Crate and not written to the file
                                        let (dr, dresp) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 3.0, theme::WARN_TEXT);
                                        dresp.on_hover_text("edited in Crate only");
                                    } else if shot_lookup {
                                        sugg_slot(ui, name, value, slot_w);
                                    } else if let Some(clicked_val) = live_sugg_slot(ui, (*name, live_val.as_deref()), slot_w) {
                                        apply_sugg.push((*name, clicked_val));
                                    }
                                    if resp.lost_focus() && buf != *value {
                                        commit = Some((*c, buf.clone()));
                                    }
                                    ui.data_mut(|d| d.insert_temp(id, (value.clone(), buf)));
                                }
                                None if xf.is_some() => {
                                    let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.clone());
                                    let resp = ui.add_sized([in_w, 24.0], egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(12.0)).desired_width(in_w));
                                    if shot_lookup {
                                        sugg_slot(ui, name, value, slot_w);
                                    } else if let Some(clicked_val) = live_sugg_slot(ui, (*name, live_val.as_deref()), slot_w) {
                                        apply_sugg.push((*name, clicked_val));
                                    }
                                    if resp.lost_focus() && buf != *value {
                                        commit_extra = xf.map(|f| (f, buf.clone()));
                                    }
                                    ui.data_mut(|d| d.insert_temp(id, (value.clone(), buf)));
                                }
                                None if matches!(*name, "Composer" | "Colour" | "Grouping" | "Tags") => {
                                    // kept by Crate itself (extras.rs); a value here is "edited in Crate only" until it can be written to the file
                                    let mut buf: String = ui.data_mut(|d| d.get_temp::<(String, String)>(id)).filter(|(base, _)| base == value).map(|(_, b)| b).unwrap_or_else(|| value.clone());
                                    let kept = !value.is_empty() && !(crate::board_sample::on() && matches!(*name, "Colour" | "Grouping"));
                                    let mut te = egui::TextEdit::singleline(&mut buf).font(egui::FontId::proportional(12.0)).desired_width(in_w);
                                    if kept {
                                        te = te.text_color(theme::WARN_TEXT);
                                    }
                                    let resp = ui.add_sized([in_w, 24.0], te);
                                    if kept {
                                        ui.painter().rect_stroke(resp.rect, 4.0, egui::Stroke::new(1.0, theme::WARN_TEXT), egui::StrokeKind::Outside);
                                        let (dr, dresp) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 3.0, theme::WARN_TEXT);
                                        dresp.on_hover_text("edited in Crate only");
                                    } else if shot_lookup {
                                        sugg_slot(ui, name, value, slot_w);
                                    } else if let Some(clicked_val) = live_sugg_slot(ui, (*name, live_val.as_deref()), slot_w) {
                                        apply_sugg.push((*name, clicked_val));
                                    }
                                    if resp.lost_focus() && buf != *value {
                                        commit_local = Some((match *name { "Composer" => "composer", "Colour" => "colour", "Grouping" => "grouping", _ => "tags" }, buf.clone()));
                                    }
                                    ui.data_mut(|d| d.insert_temp(id, (value.clone(), buf)));
                                }
                                None => {
                                    let (rr, _) = ui.allocate_exact_size(egui::vec2(in_w, 24.0), egui::Sense::hover());
                                    ui.painter().rect_filled(rr, 4.0, theme::BOARD_RAISE.gamma_multiply(0.5));
                                    if *name == "Rating" && !value.is_empty() {
                                        // EDT-053: filled stars amber, the rest grey (the outline glyph draws filled in this font)
                                        let n = value.chars().filter(|c| *c == '\u{2605}').count();
                                        for k in 0..5 {
                                            ui.painter().text(egui::pos2(rr.left() + 6.0 + k as f32 * 14.0, rr.center().y), egui::Align2::LEFT_CENTER, "\u{2605}", egui::FontId::proportional(12.0), if k < n { theme::WARN_TEXT } else { theme::GREY.gamma_multiply(0.6) });
                                        }
                                    } else {
                                        ui.painter().text(egui::pos2(rr.left() + 6.0, rr.center().y), egui::Align2::LEFT_CENTER, value, egui::FontId::proportional(12.0), theme::TEXT_2);
                                    }
                                    if shot_lookup {
                                        sugg_slot(ui, name, value, slot_w);
                                    } else {
                                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                    }
                                }
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
                    if !apply_sugg.is_empty() {
                        let mut any_saved = false;
                        if let Ok(l) = &self.library {
                            let h = l.handle.clone();
                            let mut cur_rev = r.rev;
                            let mut reloaded = false;
                            for (fname, fval) in apply_sugg {
                                match fname {
                                    "Title" => if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Title, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Artist" => if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Artist, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Album" => if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Album, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Genre" => if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Genre, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Comment" => if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Comment, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Release" => {
                                        let y = fval.chars().take(4).collect::<String>();
                                        if y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) {
                                            if let Ok(nr) = crate::edits::set(&h, r.uid, cur_rev, C::Year, &y) { cur_rev = nr; reloaded = true; any_saved = true; }
                                        }
                                    }
                                    "Remixer" => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::Remixer, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Mix" => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::Mix, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Label" => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::Label, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Catalog no." => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::CatalogNo, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Producer" => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::Producer, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Track no." => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::TrackNo, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Comment 2" => if let Ok(nr) = crate::edits::set_extra(&h, r.uid, cur_rev, F::Comment2, &fval) { cur_rev = nr; reloaded = true; any_saved = true; },
                                    "Composer" => { if crate::extras::set(&l.dir, &r.uid, "composer", &fval).is_ok() { any_saved = true; } }
                                    "Colour" => { if crate::extras::set(&l.dir, &r.uid, "colour", &fval).is_ok() { any_saved = true; } }
                                    "Grouping" => { if crate::extras::set(&l.dir, &r.uid, "grouping", &fval).is_ok() { any_saved = true; } }
                                    "Tags" => { if crate::extras::set(&l.dir, &r.uid, "tags", &fval).is_ok() { any_saved = true; } }
                                    _ => {}
                                }
                            }
                            if reloaded {
                                self.table.reload_keep(&crate::table::LibrarySource(h));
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
                ui.set_width(250.0);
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
        egui::Area::new(egui::Id::new("tag-dim")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(5, 6, 8, 158));
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
        });
        let (line, row_line, fill, line2) = (theme::BOARD_LINE, theme::BOARD_ROW_LINE, egui::Color32::from_rgb(0x1A, 0x1D, 0x22), egui::Color32::from_rgb(0x3A, 0x3F, 0x48));
        let w = 720.0;
        egui::Area::new(egui::Id::new("tag-dialog")).order(egui::Order::Tooltip).fixed_pos(egui::pos2(screen.center().x - w / 2.0, screen.top() + 340.0f32.min(screen.height() * 0.3))).show(ctx, |ui| {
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
                    let resp = ui.interact(rect, ui.id().with(text), egui::Sense::click());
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
    use super::{clock_ms, earliest_grid_before, parse_musicbrainz_response};
    use crate::app::CrateApp;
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
fn earliest_grid_before(db: &std::path::Path, uid: combine_library::api::Uid) -> Option<(f64, f64, bool)> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let json_str: String = c
        .query_row(
            "SELECT o.source_value FROM origin o JOIN record r ON r.id = o.record WHERE r.uid = ?1 AND o.target = 'grid:before' ORDER BY o.id ASC LIMIT 1",
            [&uid[..]],
            |r| r.get(0),
        )
        .ok()?;
    let val = MbJson::parse(&json_str).ok()?;
    let obj = val.as_obj()?;
    let bpm = obj.get("bpm")?.as_f64()?;
    let first_ms = obj.get("first_ms").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let locked = obj.get("locked").and_then(|v| v.as_f64()).map(|n| n != 0.0).unwrap_or(false);
    Some((bpm, first_ms, locked))
}

#[derive(Clone, Default)]
struct MbCandidate {
    score: u32,
    fields: std::collections::BTreeMap<String, String>,
    cover_url: Option<String>,
    cover_bytes: Option<Vec<u8>>,
}

#[derive(Default)]
struct MbLookupState {
    active: bool,
    loading: bool,
    candidates: Vec<MbCandidate>,
    selected: usize,
    error: Option<String>,
}

fn mb_url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn build_mb_query(r: &combine_library::api::Row) -> Option<String> {
    let clean = |s: &str| s.replace('"', " ").trim().to_string();
    let title = r.title.as_deref().map(clean).unwrap_or_default();
    let artist = r.artist.as_deref().map(clean).unwrap_or_default();
    if !title.is_empty() && !artist.is_empty() {
        Some(format!("recording:\"{title}\" AND artist:\"{artist}\""))
    } else if !title.is_empty() {
        Some(format!("recording:\"{title}\""))
    } else if let Some(stem) = r.path.as_deref().and_then(|p| std::path::Path::new(p).file_stem()).and_then(|s| s.to_str()) {
        let s = clean(stem);
        (!s.is_empty()).then_some(s)
    } else {
        None
    }
}

fn spawn_musicbrainz_lookup(
    ctx: &egui::Context,
    state: &std::sync::Arc<std::sync::Mutex<MbLookupState>>,
    r: &combine_library::api::Row,
) {
    let Some(query) = build_mb_query(r) else {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        g.loading = false;
        g.error = Some("Add a title, artist, or file name before looking up online.".into());
        return;
    };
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
        let url = format!("https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=5", mb_url_encode(&query));
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(6))
            .timeout(std::time::Duration::from_secs(10))
            .build();
        let res = match agent
            .get(&url)
            .set("User-Agent", "CombineCrate/0.2.0 (https://combine.audio)")
            .set("Accept", "application/json")
            .call()
        {
            Ok(resp) => match resp.into_string() {
                Ok(body) => parse_musicbrainz_response(&body),
                Err(e) => Err(format!("Could not read MusicBrainz response: {e}")),
            },
            Err(ureq::Error::Status(code, _)) => {
                // Fallback to iTunes Search API when MusicBrainz rate-limits (503)
                let itunes_url = format!(
                    "https://itunes.apple.com/search?term={}&entity=song&limit=5",
                    mb_url_encode(&query)
                );
                match agent.get(&itunes_url).call() {
                    Ok(resp) => match resp.into_string() {
                        Ok(body) => parse_itunes_response(&body),
                        Err(_) => Err(format!("MusicBrainz returned HTTP {code}")),
                    },
                    Err(_) => Err(format!("MusicBrainz returned HTTP {code}")),
                }
            }
            Err(e) => Err(format!("Online lookup failed: {e}")),
        };
        let res = res.map(|mut cands| {
            // Fetch album art for the top candidate(s) in the same lookup pass
            for c in cands.iter_mut().take(2) {
                if let Some(ref curl) = c.cover_url {
                    if let Ok(resp) = agent.get(curl).set("User-Agent", "CombineCrate/0.2.0 (https://combine.audio)").call() {
                        let mut buf = Vec::new();
                        if std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).is_ok() && !buf.is_empty() && buf.len() <= 8 * 1024 * 1024 {
                            c.cover_bytes = Some(buf);
                        }
                    }
                }
            }
            cands
        });
        let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
        g.loading = false;
        match res {
            Ok(cands) if cands.is_empty() => {
                g.error = Some("No matching recordings found on MusicBrainz.".into());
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

fn parse_itunes_response(body: &str) -> Result<Vec<MbCandidate>, String> {
    let root = MbJson::parse(body).map_err(|e| format!("Invalid JSON from iTunes: {e}"))?;
    let recs = root
        .as_obj()
        .and_then(|o| o.get("results"))
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Unexpected iTunes response format.".to_string())?;
    let mut out = Vec::new();
    for rec in recs.iter().take(3) {
        let Some(obj) = rec.as_obj() else { continue };
        let mut fields = std::collections::BTreeMap::new();
        if let Some(t) = obj.get("trackName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Title".to_string(), t.to_string());
        }
        if let Some(a) = obj.get("artistName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Artist".to_string(), a.to_string());
        }
        if let Some(al) = obj.get("collectionName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Album".to_string(), al.to_string());
        }
        let cover_url = obj
            .get("artworkUrl100")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|u| u.replace("100x100bb", "600x600bb"));
        if !fields.is_empty() {
            out.push(MbCandidate { score: 85, fields, cover_url, cover_bytes: None });
        }
    }
    Ok(out)
}

fn parse_musicbrainz_response(body: &str) -> Result<Vec<MbCandidate>, String> {
    let root = MbJson::parse(body).map_err(|e| format!("Invalid JSON from MusicBrainz: {e}"))?;
    let recs = root
        .as_obj()
        .and_then(|o| o.get("recordings"))
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Unexpected MusicBrainz response format.".to_string())?;
    let mut out = Vec::new();
    for rec in recs.iter().take(3) {
        let Some(obj) = rec.as_obj() else { continue };
        let score = obj.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0).round().clamp(0.0, 100.0) as u32;
        let mut fields = std::collections::BTreeMap::new();
        if let Some(title) = obj.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Title".to_string(), title.to_string());
            if let Some(i) = title.rfind('(') {
                if let Some(j) = title[i..].find(')') {
                    let inner = title[i + 1..i + j].trim();
                    if inner.to_lowercase().contains("mix") || inner.to_lowercase().contains("remix") || inner.to_lowercase().contains("edit") {
                        fields.insert("Mix".to_string(), inner.to_string());
                    }
                }
            }
        }
        if let Some(credits) = obj.get("artist-credit").and_then(|v| v.as_arr()) {
            let mut artist = String::new();
            for cr in credits {
                if let Some(co) = cr.as_obj() {
                    let name = co
                        .get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| co.get("artist").and_then(|a| a.as_obj()).and_then(|ao| ao.get("name")).and_then(|v| v.as_str()));
                    if let Some(n) = name {
                        artist.push_str(n);
                        if let Some(jp) = co.get("joinphrase").and_then(|v| v.as_str()) {
                            artist.push_str(jp);
                        }
                    }
                }
            }
            if !artist.trim().is_empty() {
                fields.insert("Artist".to_string(), artist.trim().to_string());
            }
        }
        let mut cover_url = None;
        if let Some(rels) = obj.get("releases").and_then(|v| v.as_arr()) {
            if let Some(rel) = rels.first().and_then(|r| r.as_obj()) {
                if let Some(rid) = rel.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    cover_url = Some(format!("https://coverartarchive.org/release/{rid}/front-500"));
                }
                if let Some(alb) = rel.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    fields.insert("Album".to_string(), alb.to_string());
                }
                if let Some(date) = rel.get("date").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    fields.insert("Release".to_string(), date.to_string());
                }
                if let Some(li) = rel.get("label-info").and_then(|v| v.as_arr()).and_then(|a| a.first()).and_then(|v| v.as_obj()) {
                    if let Some(lbl) = li.get("label").and_then(|v| v.as_obj()).and_then(|lo| lo.get("name")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                        fields.insert("Label".to_string(), lbl.to_string());
                    }
                    if let Some(cat) = li.get("catalog-number").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                        fields.insert("Catalog no.".to_string(), cat.to_string());
                    }
                }
                if let Some(med) = rel.get("media").and_then(|v| v.as_arr()).and_then(|a| a.first()).and_then(|v| v.as_obj()) {
                    let count = med.get("track-count").and_then(|v| v.as_f64()).map(|n| n as u64);
                    if let Some(num) = med
                        .get("track")
                        .and_then(|v| v.as_arr())
                        .and_then(|a| a.first())
                        .and_then(|v| v.as_obj())
                        .and_then(|to| to.get("number"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        let trk = match count {
                            Some(n) if n > 0 => format!("{num} / {n}"),
                            _ => num.to_string(),
                        };
                        fields.insert("Track no.".to_string(), trk);
                    }
                }
            }
        }
        if let Some(tags) = obj.get("tags").and_then(|v| v.as_arr()) {
            if let Some(tag_name) = tags.first().and_then(|t| t.as_obj()).and_then(|to| to.get("name")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                fields.insert("Genre".to_string(), tag_name.to_string());
            }
        }
        if !fields.is_empty() {
            out.push(MbCandidate { score, fields, cover_url, cover_bytes: None });
        }
    }
    Ok(out)
}

/// Live MusicBrainz + Cover Art lookup bar under "Look up online". Returns `(retry, accept_empty, accept_art, active)`.
fn mb_lookup_row(ui: &mut egui::Ui, state: &std::sync::Arc<std::sync::Mutex<MbLookupState>>) -> (bool, bool, bool, bool) {
    let mut retry = false;
    let mut accept_empty = false;
    let mut accept_art = false;
    let (active, loading, candidates, selected, error) = {
        let g = state.lock().unwrap_or_else(|e| e.into_inner());
        (g.active, g.loading, g.candidates.clone(), g.selected, g.error.clone())
    };
    if !active {
        return (false, false, false, false);
    }
    if loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Looking up tags & album art\u{2026}").size(11.5).color(theme::TEXT_2));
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
        });
        return (retry, false, false, true);
    }
    if !candidates.is_empty() {
        let mut next_sel = selected;
        let has_art = candidates.get(selected).is_some_and(|c| c.cover_bytes.is_some());
        ui.horizontal_wrapped(|ui| {
            for (i, c) in candidates.iter().enumerate() {
                let col = if c.score >= 80 { theme::OK_TEXT } else { theme::WARN_TEXT };
                let label = if i == 0 {
                    format!("Match {}%", c.score)
                } else {
                    format!("Match #{} {}%", i + 1, c.score)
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
        });
        if next_sel != selected {
            state.lock().unwrap_or_else(|e| e.into_inner()).selected = next_sel;
        }
        let hint = if has_art {
            "Tags + album art ready; click Accept tags & art or individual \u{2713} fields"
        } else {
            "Suggestions show beside each field; click \u{2713} to apply one"
        };
        ui.label(RichText::new(hint).size(10.5).color(theme::GREY));
    }
    (retry, accept_empty, accept_art, true)
}

/// Live clickable suggestion button beside a field in Track info.
fn live_sugg_slot(ui: &mut egui::Ui, item: (&str, Option<&str>), slot_w: f32) -> Option<String> {
    if let (name, Some(v)) = item {
        let mut clicked = None;
        ui.allocate_ui_with_layout(egui::vec2(slot_w.max(10.0), 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let btn = egui::Button::new(RichText::new(format!("\u{2713} {v}")).size(11.0).color(theme::OK_TEXT))
                .stroke(egui::Stroke::new(1.0, theme::OK_LINE))
                .corner_radius(6.0)
                .truncate();
            if ui.add(btn).on_hover_text(format!("Apply {name} from MusicBrainz: {v}")).clicked() {
                clicked = Some(v.to_string());
            }
        });
        clicked
    } else {
        ui.allocate_exact_size(egui::vec2(slot_w.max(10.0), 10.0), egui::Sense::hover());
        None
    }
}

/// Minimal recursive-descent JSON value for parsing MusicBrainz and `grid:before` JSON without external crates.
enum MbJson {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<MbJson>),
    Obj(std::collections::HashMap<String, MbJson>),
}

impl MbJson {
    fn parse(s: &str) -> Result<MbJson, String> {
        let mut p = MbJsonParser { b: s.as_bytes(), i: 0 };
        p.val()
    }
    fn as_str(&self) -> Option<&str> {
        match self { MbJson::Str(s) => Some(s), _ => None }
    }
    fn as_f64(&self) -> Option<f64> {
        match self { MbJson::Num(n) => Some(*n), _ => None }
    }
    fn as_arr(&self) -> Option<&[MbJson]> {
        match self { MbJson::Arr(a) => Some(a), _ => None }
    }
    fn as_obj(&self) -> Option<&std::collections::HashMap<String, MbJson>> {
        match self { MbJson::Obj(o) => Some(o), _ => None }
    }
}

struct MbJsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> MbJsonParser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }
    fn val(&mut self) -> Result<MbJson, String> {
        match self.peek() {
            Some(b'n') => { self.lit(b"null")?; Ok(MbJson::Null) }
            Some(b't') => { self.lit(b"true")?; Ok(MbJson::Bool(true)) }
            Some(b'f') => { self.lit(b"false")?; Ok(MbJson::Bool(false)) }
            Some(b'"') => self.str().map(MbJson::Str),
            Some(b'[') => self.arr(),
            Some(b'{') => self.obj(),
            Some(b'-' | b'0'..=b'9') => self.num(),
            _ => Err("unexpected token".into()),
        }
    }
    fn lit(&mut self, l: &[u8]) -> Result<(), String> {
        if self.b.get(self.i..self.i + l.len()) == Some(l) {
            self.i += l.len();
            Ok(())
        } else {
            Err("invalid literal".into())
        }
    }
    fn str(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut s = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Ok(s);
            }
            if c == b'\\' {
                let esc = *self.b.get(self.i).ok_or("eof in escape")?;
                self.i += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'b' => s.push('\x08'),
                    b'f' => s.push('\x0c'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4).ok_or("eof in u")?).map_err(|_| "bad utf8")?;
                        let code = u16::from_str_radix(hex, 16).map_err(|_| "bad hex")?;
                        self.i += 4;
                        if let Some(ch) = char::from_u32(code as u32) {
                            s.push(ch);
                        }
                    }
                    _ => return Err("unknown escape".into()),
                }
            } else {
                let start = self.i - 1;
                while self.i < self.b.len() && self.b[self.i] >= 0x80 {
                    self.i += 1;
                }
                let chunk = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad utf8")?;
                s.push_str(chunk);
            }
        }
        Err("unterminated string".into())
    }
    fn num(&mut self) -> Result<MbJson, String> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad num")?;
        s.parse::<f64>().map(MbJson::Num).map_err(|_| "bad num".into())
    }
    fn arr(&mut self) -> Result<MbJson, String> {
        self.i += 1;
        let mut out = Vec::new();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(MbJson::Arr(out));
        }
        loop {
            out.push(self.val()?);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => { self.i += 1; return Ok(MbJson::Arr(out)); }
                _ => return Err("expected , or ]".into()),
            }
        }
    }
    fn obj(&mut self) -> Result<MbJson, String> {
        self.i += 1;
        let mut map = std::collections::HashMap::new();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(MbJson::Obj(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err("expected string key".into());
            }
            let k = self.str()?;
            if self.peek() != Some(b':') {
                return Err("expected :".into());
            }
            self.i += 1;
            let v = self.val()?;
            map.insert(k, v);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => { self.i += 1; return Ok(MbJson::Obj(map)); }
                _ => return Err("expected , or }".into()),
            }
        }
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
                ui.add_enabled(false, egui::Button::new(RichText::new(format!("\u{2713} {v}")).size(11.0).color(theme::OK_TEXT)).corner_radius(6.0).truncate()).on_disabled_hover_text(format!("Suggested from {src}: {v}"));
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
