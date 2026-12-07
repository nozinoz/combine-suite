//! The pre-listen bar and the play action behind the table's row buttons. Nothing here opens a sound device until the user presses a play
//! button: the output (the default one for now; the Preferences picker comes later) is opened on that first press only. While the gig lock is
//! on the buttons do nothing and the bar says so (user rule 27 Nov: pre-listen is off while Harvesta plays a gig).
use crate::prelisten::{first_load, Decoded, Player};
use crate::theme;
use combine_library::LibraryHandle;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

type Loaded = Result<(Decoded, usize), String>;

/// The volume pre-listen starts at: 0.8 of full scale, or the value of CRATE_PRELISTEN_VOLUME (0 to 1; anything else is ignored) for a run that
/// must start quiet (the first-tone test uses 0.1). Read once when the bar is made.
pub fn start_volume(var: Option<&str>) -> f32 {
    var.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0)).unwrap_or(0.8)
}

#[derive(Default)]
pub struct Pre {
    player: Option<Player>,
    loading: Option<Receiver<Loaded>>,
    pub title: String,
    /// the song that was last sent to play (the table shows its stop mark while it plays)
    pub uid: Option<[u8; 16]>,
    pub error: Option<String>,
    volume: f32,
    /// the output chosen in Preferences (None: the system default)
    pub device: Option<String>,
    /// set from the library's performance flag every frame
    pub gig_lock: Arc<AtomicBool>,
    pending_seek: Option<f64>,
}

impl Pre {
    pub fn new() -> Self {
        Pre { volume: start_volume(std::env::var("CRATE_PRELISTEN_VOLUME").ok().as_deref()), ..Default::default() }
    }

    /// A play button was pressed: decode the song on a thread (read-only), tell the library its real sample rate, then play it.
    pub fn play(&mut self, h: &LibraryHandle, uid: [u8; 16], path: String, title: String) {
        self.error = None;
        if self.gig_lock.load(Relaxed) {
            self.error = Some("Pre-listen is off while a gig is on.".into());
            return;
        }
        if path.is_empty() {
            self.error = Some("This song has no file to play.".into());
            return;
        }
        if let Some(p) = &self.player {
            p.pause();
        }
        self.title = title;
        self.uid = Some(uid);
        self.pending_seek = None;
        let (tx, rx) = channel();
        let (h, lock) = (h.clone(), self.gig_lock.clone());
        std::thread::spawn(move || {
            let _ = tx.send(first_load(&h, uid, &PathBuf::from(path), &lock));
        });
        self.loading = Some(rx);
    }

    /// Play a song that is already in memory (the Editor's edited audio, or a preview of an effect): no file is read.
    pub fn play_decoded(&mut self, uid: [u8; 16], title: String, song: Decoded) {
        self.error = None;
        if let Some(p) = &self.player {
            p.pause();
        }
        self.title = title;
        self.uid = Some(uid);
        self.pending_seek = None;
        let (tx, rx) = channel();
        let _ = tx.send(Ok((song, 0)));
        self.loading = Some(rx);
    }

    /// Whether this song is the one loading or playing now.
    /// Preferences: the output (None: default) and the volume (0..1); a playing song keeps its old output until the next play
    pub fn configure(&mut self, device: Option<String>, volume: f32) {
        if device != self.device {
            self.device = device;
            self.player = None;
        }
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(p) = &self.player {
            p.set_volume(self.volume);
        }
    }

    pub fn is_on(&self, uid: &[u8; 16]) -> bool {
        self.uid.as_ref() == Some(uid) && (self.loading.is_some() || self.player.as_ref().is_some_and(|p| p.is_playing()))
    }

    /// The Editor's transport: where the loaded song is (seconds) and whether it plays; seek, play and pause on the loaded song.
    pub fn position(&self) -> Option<f64> {
        self.player.as_ref().map(|p| p.position_seconds())
    }
    pub fn length(&self) -> Option<f64> {
        self.player.as_ref().map(|p| p.length_seconds()).filter(|l| *l > 0.0)
    }
    pub fn playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.is_playing())
    }
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }
    pub fn seek(&self, s: f64) {
        if let Some(p) = &self.player {
            p.seek_seconds(s.max(0.0));
        }
    }
    /// Seek once an in-flight async decode completes (or immediately if loaded).
    pub fn seek_or_queue(&mut self, s: f64) {
        if self.loading.is_some() {
            self.pending_seek = Some(s.max(0.0));
        } else {
            self.seek(s);
        }
    }
    /// The metronome click of the Editor: on or off, and the grid it follows (None: no click).
    pub fn set_click(&self, on: bool, grid: Option<(f64, f64)>) {
        if let Some(p) = &self.player {
            p.set_click(on, grid);
        }
    }
    pub fn set_loop(&self, loop_in_ms: Option<f64>, loop_out_ms: Option<f64>) {
        if let Some(p) = &self.player {
            p.set_loop(loop_in_ms, loop_out_ms);
        }
    }
    pub fn set_reverse(&self, rev: bool) {
        if let Some(p) = &self.player {
            p.set_reverse(rev);
        }
    }
    pub fn set_device(&mut self, device: Option<String>) {
        let vol = self.volume;
        self.configure(device, vol);
    }
    pub fn resume(&self) {
        if let Some(p) = &self.player {
            p.play();
        }
    }

    /// Stop the pre-listen (pause; the song stays loaded).
    pub fn stop(&mut self) {
        self.loading = None;
        if let Some(p) = &self.player {
            p.pause();
        }
    }

    /// Poll the decode; when it is done open the output (first time only) and start.
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.loading else { return };
        match rx.try_recv() {
            Ok(Ok((song, _converted))) => {
                self.loading = None;
                if self.player.is_none() {
                    match Player::start(self.device.as_deref()) {
                        Ok(p) => {
                            p.set_volume(self.volume);
                            self.player = Some(p);
                        }
                        Err(e) => {
                            self.error = Some(format!("No sound output: {e}"));
                            return;
                        }
                    }
                }
                if let Some(p) = &self.player {
                    p.load(song);
                    if let Some(s) = self.pending_seek.take() {
                        p.seek_seconds(s);
                    }
                    p.play();
                }
            }
            Ok(Err(e)) => {
                self.loading = None;
                self.error = Some(e);
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(16)),
            Err(TryRecvError::Disconnected) => {
                self.loading = None;
                self.error = Some("The song could not be loaded.".into());
            }
        }
    }

    /// The bar above the status line. Always shown (a panel with nothing to show is empty, never hidden).
    pub fn bar(&mut self, ui: &mut egui::Ui) {
        self.poll(ui.ctx());
        let locked = self.gig_lock.load(Relaxed);
        if locked {
            if let Some(p) = &self.player {
                p.pause();
            }
        }
        // idle: one line, flush right, naming the real output ("Pre-listen · nothing playing · <output>")
        if !locked && self.loading.is_none() && self.error.is_none() && (self.player.is_none() || self.title.is_empty()) {
            // test render (CRATE_SHOT_FIXTURE): the boards' output name, not this machine's (GET-006)
            let fixture_dev = std::env::var_os("CRATE_SHOT_FIXTURE").is_some().then(|| "Headphones (cue)".to_string());
            let dev = self.device.clone().or(fixture_dev).unwrap_or_else(|| {
                let id = egui::Id::new("default-output-name");
                let cached: Option<(std::time::Instant, String)> = ui.ctx().data(|d| d.get_temp(id));
                match cached {
                    Some((at, n)) if at.elapsed() < std::time::Duration::from_secs(60) => n,
                    _ => {
                        let n = crate::prelisten::default_device().unwrap_or_else(|| "no output found".to_string());
                        ui.ctx().data_mut(|d| d.insert_temp(id, (std::time::Instant::now(), n.clone())));
                        n
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(format!("nothing playing \u{00B7} {dev}")).size(11.0).color(theme::GREY));
            });
            return;
        }
        ui.horizontal_centered(|ui| {
            if locked {
                ui.label(RichText::new("Off while Harvesta plays a gig").color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)).size(12.0));
                return;
            }
            if self.loading.is_some() {
                ui.label(RichText::new(format!("Loading {}…", self.title)).size(12.0));
                return;
            }
            match &self.player {
                Some(p) if !self.title.is_empty() => {
                    let playing = p.is_playing();
                    if play_pause_icon_btn(ui, playing) {
                        if playing {
                            p.pause();
                        } else {
                            p.play();
                        }
                    }
                    // Fixed 32-char name field (~210 px); scrolls after a moment when wider.
                    let name_w = 210.0;
                    let (name_rect, name_resp) = ui.allocate_exact_size(egui::vec2(name_w, 22.0), egui::Sense::hover());
                    let font = egui::FontId::proportional(12.0);
                    let galley = ui.painter().layout_no_wrap(self.title.clone(), font, theme::TEXT);
                    let overflow = (galley.size().x - name_rect.width()).max(0.0);
                    let offset = if overflow > 1.0 {
                        let id = egui::Id::new("prelisten-marquee");
                        let now = std::time::Instant::now();
                        let started = ui.ctx().data_mut(|d| {
                            let prev = d.get_temp::<(String, std::time::Instant)>(id);
                            match prev {
                                Some((t, ts)) if t == self.title => ts,
                                _ => {
                                    d.insert_temp(id, (self.title.clone(), now));
                                    now
                                }
                            }
                        });
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                        marquee_offset(now.duration_since(started).as_secs_f32(), overflow)
                    } else {
                        0.0
                    };
                    let clipped = ui.painter().with_clip_rect(name_rect);
                    clipped.galley(
                        egui::pos2(name_rect.left() - offset, name_rect.center().y - galley.size().y / 2.0),
                        galley,
                        theme::TEXT,
                    );
                    if overflow > 1.0 {
                        name_resp.on_hover_text(&self.title);
                    }

                    let mut pos = p.position_seconds() as f32;
                    let len = p.length_seconds().max(1.0) as f32;
                    // Static 8-character time field (~56 px) so sliders stay aligned.
                    let (time_rect, _) = ui.allocate_exact_size(egui::vec2(56.0, 22.0), egui::Sense::hover());
                    ui.painter().text(
                        egui::pos2(time_rect.right(), time_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        format!("{}:{:02}", pos as u32 / 60, pos as u32 % 60),
                        egui::FontId::monospace(11.0),
                        theme::GREY,
                    );
                    if ui.add(egui::Slider::new(&mut pos, 0.0..=len).show_value(false)).changed() {
                        p.seek_seconds(pos as f64);
                    }
                    let mut v = self.volume;
                    ui.label(RichText::new("Volume").size(11.0).color(theme::GREY));
                    if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                        self.volume = v;
                        p.set_volume(v);
                    }
                    if playing {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
                _ => {
                    ui.label(RichText::new("nothing playing \u{00B7} Headphones (cue)").size(12.0).color(theme::GREY));
                }
            }
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).size(12.0).color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
            }
        });
    }
}

fn play_pause_icon_btn(ui: &mut egui::Ui, playing: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 22.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    p.rect_filled(
        rect,
        5.0,
        if hovered { theme::LINE } else { theme::BOARD_RAISE },
    );
    p.rect_stroke(
        rect,
        5.0,
        egui::Stroke::new(1.0, if hovered { theme::LINE2 } else { theme::BOARD_LINE }),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let fg = theme::TEXT;
    if playing {
        p.rect_filled(egui::Rect::from_center_size(c + egui::vec2(-2.5, 0.0), egui::vec2(2.6, 10.0)), 0.5, fg);
        p.rect_filled(egui::Rect::from_center_size(c + egui::vec2(2.5, 0.0), egui::vec2(2.6, 10.0)), 0.5, fg);
    } else {
        p.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-3.5, -5.0),
                c + egui::vec2(-3.5, 5.0),
                c + egui::vec2(4.5, 0.0),
            ],
            fg,
            egui::Stroke::NONE,
        ));
    }
    resp.on_hover_text(if playing { "Pause" } else { "Play" }).clicked()
}

fn marquee_offset(elapsed_s: f32, overflow: f32) -> f32 {
    if overflow <= 0.0 {
        return 0.0;
    }
    const PAUSE_S: f32 = 1.5;
    const SPEED_PX_S: f32 = 32.0;
    let scroll_s = overflow / SPEED_PX_S;
    let cycle = PAUSE_S + scroll_s + PAUSE_S;
    let t = elapsed_s.max(0.0) % cycle;
    if t < PAUSE_S {
        0.0
    } else if t < PAUSE_S + scroll_s {
        (t - PAUSE_S) * SPEED_PX_S
    } else {
        overflow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_volume_is_0_8_unless_the_environment_says_otherwise_and_stays_between_0_and_1() {
        assert_eq!(start_volume(None), 0.8);
        assert_eq!(start_volume(Some("0.1")), 0.1);
        assert_eq!(start_volume(Some(" 0.25 ")), 0.25);
        assert_eq!(start_volume(Some("7")), 1.0, "pulled in");
        assert_eq!(start_volume(Some("-3")), 0.0);
        assert_eq!(start_volume(Some("loud")), 0.8, "not a number: the default");
        assert_eq!(start_volume(Some("NaN")), 0.8);
        assert_eq!(Pre::new().volume, start_volume(std::env::var("CRATE_PRELISTEN_VOLUME").ok().as_deref()));
    }

    #[test]
    fn marquee_holds_then_scrolls_and_pauses_at_end() {
        assert_eq!(marquee_offset(0.0, 64.0), 0.0);
        assert_eq!(marquee_offset(1.0, 64.0), 0.0);
        assert!((marquee_offset(2.5, 64.0) - 32.0).abs() < 0.01);
        assert_eq!(marquee_offset(4.0, 64.0), 64.0);
    }
}
