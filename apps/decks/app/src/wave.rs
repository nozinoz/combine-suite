//! Waveform drawing: the scrolling deck waveform and the whole-track overview stripe,
//! coloured like the original's "Spectrum" colour mode, with the beatgrid, cue points, loops,
//! the Flux playhead and the Track End Warning (manual 2442-2487, 6918-6970).

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::engine::Deck;
use crate::grid::CueType;
use crate::track::WAVE_HOP;
use crate::widgets::*;

pub fn fmt_time(s: f64) -> String {
    let s = s.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let sec = (s - m as f64 * 60.0).floor() as u64;
    format!("{m:02}:{sec:02}")
}
/// Cue Point Position display: minutes : seconds : milliseconds (manual 1375-1376).
pub fn fmt_msms(s: f64) -> String {
    let s = s.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let sec = (s - m as f64 * 60.0).floor() as u64;
    let ms = ((s - s.floor()) * 1000.0).floor() as u64;
    format!("{m:02}:{sec:02}:{ms:03}")
}

/// Pixels per second of the scrolling waveform for a zoom value -1..+1. Traktor's zoom is in
/// pixels, not a share of the width: at the default -0.75 (Deck.Default.Zoom) its waveforms
/// show a beat every 23.4 px at 135 BPM in every capture (reference/visual/traktor-4.4.1/
/// 05-layouts/essential.png, 02-main-4decks-loaded.png, reference/picture-28.jpg), 52.7 px/s.
/// Each step of 1/3 doubles it (the range -1..+1 spans 64x, ends **estimated**).
pub fn zoom_px_per_sec(zoom: f32) -> f64 {
    52.7 * 2f64.powf(3.0 * (zoom.clamp(-1.0, 1.0) as f64 + 0.75))
}

/// Seconds shown across a waveform `width` pixels wide at a zoom value.
pub fn zoom_span_secs(zoom: f32, width: f32) -> f64 {
    width.max(1.0) as f64 / zoom_px_per_sec(zoom)
}

/// The drawn play position of one waveform between frames (HV-019).
#[derive(Clone, Copy, Default)]
struct Glide {
    /// position drawn last frame (track frames)
    shown: f64,
    /// `ui` time of that frame (s)
    time: f64,
    /// the latest status position and when it last changed
    raw: f64,
    raw_time: f64,
    valid: bool,
}

/// Correction toward the status position per frame: small, so the audio callback's steps
/// (~10.7 ms) against the 16.7 ms frames average out, large enough to follow tempo changes.
const GLIDE_GAIN: f64 = 0.12;
/// A status this far (s of play) from the glide is a jump (seek, loop, beat jump): draw it at once.
const GLIDE_SNAP: f64 = 0.08;
/// A position that has not moved for this long while the deck plays has stopped (track end).
const GLIDE_STALL: f64 = 0.1;

/// The position to draw: the status position (`raw`, which steps with the audio callback while
/// the frames come at another rate) carried forward between updates at `rate` frames per second
/// and pulled gently toward each new status. `rate` 0 (stopped, held, scratched) draws `raw` as
/// it is. An active loop `(in, out)` wraps the glide as the audio thread does.
fn glide(g: &mut Glide, raw: f64, rate: f64, now: f64, lp: Option<(f64, f64)>) -> f64 {
    if !g.valid || raw != g.raw {
        g.raw_time = now;
    }
    let dt = now - g.time;
    let still = raw == g.raw && now - g.raw_time > GLIDE_STALL;
    g.raw = raw;
    g.time = now;
    let snap = GLIDE_SNAP * rate.abs();
    if !g.valid || rate == 0.0 || still || !(dt > 0.0) || dt > 0.25 {
        g.valid = true;
        g.shown = raw;
        return raw;
    }
    let mut pred = g.shown + rate * dt;
    if let Some((a, b)) = lp {
        if b > a && raw < b && pred >= b {
            pred -= b - a;
        }
    }
    let err = raw - pred;
    g.shown = if err.abs() > snap { raw } else { pred + err * GLIDE_GAIN };
    g.shown
}

/// The drawn position of `deck` for the waveform with state `id`.
fn shown_pos(ui: &Ui, id: egui::Id, deck: &Deck, sr: u32, frames: usize) -> f64 {
    let free = deck.playing && deck.scratch.is_none() && deck.hold.is_none() && !deck.jump_hold;
    let rate = if free { deck.speed() * sr as f64 * if deck.reverse { -1.0 } else { 1.0 } } else { 0.0 };
    let now = ui.input(|i| i.time);
    let mut g = ui.data(|d| d.get_temp::<Glide>(id)).unwrap_or_default();
    let lp = (deck.loop_on && deck.loop_out > deck.loop_in).then_some((deck.loop_in, deck.loop_out));
    let p = glide(&mut g, deck.pos, rate, now, lp).clamp(0.0, (frames as f64 - 1.0).max(0.0));
    ui.data_mut(|d| d.insert_temp(id, g));
    p
}

/// How the waveform and stripe are drawn (Preferences > Decks Layout / Track Decks, the open
/// Advanced Panel page).
#[derive(Clone, Copy)]
pub struct WaveOpts {
    pub zoom: f32,
    /// PlayMarker Position 0..1 (Wavedisplay.PlayMarkerPos = 50).
    pub playmarker: f32,
    /// 0 Full, 1 Dim, 2 Ticks, 3 Invisible (WaveDisplay.GridMode = 1).
    pub grid_mode: u8,
    pub bar_markers: bool,
    pub minute_markers: bool,
    pub grid_reset_downbeat: bool,
    /// GRID page open: contrast between the zone being edited and the rest (percent).
    pub grid_edit: Option<u32>,
    /// Stripe: how the cue flags and the grid markers show, 0 in full, 1 minimized, 2 hidden.
    /// The deck sets them from the Overview Stripe preferences while the GRID page (cues) or the
    /// CUE or MOVE page (grid markers) is open, else 0 (manual 3540-3542; rc.33 HV-077).
    pub stripe_cues: u8,
    pub stripe_grid: u8,
    /// Mouse Control Snap (else Vinyl).
    pub mouse_snap: bool,
    /// HV-294: the master deck's grid beat for a touch jump (None: nearest phrase start) and the fallback step in beats.
    pub master_beat: Option<f64>,
    pub jump_step: f64,
    /// Phrase length in beats of a touch jump (16 or 32).
    pub phrase_beats: f64,
    /// Track End Warning flash is lit now.
    pub warn: bool,
}
impl Default for WaveOpts {
    fn default() -> Self {
        WaveOpts {
            zoom: -0.75,
            playmarker: 0.5,
            grid_mode: 1,
            bar_markers: true,
            minute_markers: true,
            grid_reset_downbeat: true,
            grid_edit: None,
            stripe_cues: 0,
            stripe_grid: 0,
            mouse_snap: false,
            master_beat: None,
            jump_step: 4.0,
            phrase_beats: 32.0,
            warn: false,
        }
    }
}

/// Playhead: 1 px #e3423f (reference/visual review 1.V6).
const PLAYHEAD: Color32 = Color32::from_rgb(0xe3, 0x42, 0x3f);
/// Overview stripe background (#212121).
const STRIPE_BG: Color32 = Color32::from_rgb(0x21, 0x21, 0x21);
/// Dark text on the flags.
const FLAG_TEXT: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);

/// Colour of a stored cue: set cues #448bf6 and loops lime as in Traktor, the other types keep
/// their marker colours.
fn cue_color(t: CueType) -> Color32 {
    match t {
        CueType::Cue => DECK_BLUE,
        CueType::Loop => DECK_LIME,
        _ => {
            let [r, g, b] = t.rgb();
            Color32::from_rgb(r, g, b)
        }
    }
}

/// A numbered pentagon flag hanging from (x, top), pointing right: Traktor's hotcue marker on the
/// waveform and the stripe. `label` is the hotcue number (empty for a cue without one).
fn flag(p: &egui::Painter, x: f32, top: f32, w: f32, h: f32, col: Color32, label: &str, fs: f32) {
    let tip = (h * 0.4).min(w * 0.4);
    let pts = vec![pos2(x, top), pos2(x + w - tip, top), pos2(x + w, top + h * 0.5), pos2(x + w - tip, top + h), pos2(x, top + h)];
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
    if !label.is_empty() {
        p.text(pos2(x + (w - tip) * 0.5 + 0.5, top + h * 0.5 + 0.5), Align2::CENTER_CENTER, label, font(fs), FLAG_TEXT);
    }
}

/// A small filled triangle: `up` points up with its base at `y`, else down with its base at `y`.
fn tri(p: &egui::Painter, x: f32, y: f32, w: f32, h: f32, up: bool, col: Color32) {
    let pts = if up {
        vec![pos2(x - w * 0.5, y), pos2(x + w * 0.5, y), pos2(x, y - h)]
    } else {
        vec![pos2(x - w * 0.5, y), pos2(x + w * 0.5, y), pos2(x, y + h)]
    };
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// Scrolling waveform around the playhead. `zoom` changes with the + / - / = buttons shown
/// while the mouse is over it.
pub fn draw_waveform(ui: &mut Ui, r: Rect, d: usize, deck: &mut Deck, o: &WaveOpts, zoom: &mut f32, default_zoom: f32) {
    draw_waveform_with(ui, r, d, deck, o, zoom, default_zoom, None);
}

/// HV-081: a stem deck's Multi-Track Waveform (Traktor 4): the four stems in four rows, each in
/// its colour, dimmed by its level (0 muted .. 1 full).
pub struct StemRows<'a> {
    pub stems: &'a crate::stemdeck::Stems,
    pub level: [f32; 4],
}

/// The stripe's brightness against the colours the pipeline gives (HV-077: Traktor's overview shows them at
/// about 0.7 of their level in all four modes; fitted on Demuja at 163.756 s, where 0.7 takes the errors
/// of the four modes from 49-86 to 40-47 of 255, against 0.92 before).
const STRIPE_BRIGHTNESS: f32 = 0.7;

thread_local! {
    /// The track's band normaliser while its waveform is drawn: with it the columns are coloured by the
    /// stripe's pipeline (`zoom_colour`); 0 = none (the fixed band mapping).
    static NORM: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// A waveform column's colour from its three band levels. HV-077: Traktor's zoomed colour step was not
/// found in the trace, whose safe model is the stripe pipeline (band / track norm, HSV floors, gain 2,
/// the Color Mode's function); with no track norm the fixed band mapping of `wave_color`.
fn zoom_colour(lo: f32, mid: f32, hi: f32) -> Color32 {
    let n = NORM.with(|c| c.get());
    if n > 0.0 {
        let [r, g, b] = crate::stripe::apply_mode(wave_mode().index(), crate::stripe::colour_for(crate::stripe::traced(wave_mode().index()), [lo / n, mid / n, hi / n]));
        return Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
    }
    wave_color(lo, mid, hi)
}

/// Columns per cached chunk of the scrolling waveform.
const CHUNK: i64 = 256;

/// What the look of a cached waveform depends on; any change drops the cache (HV-214 step 2).
#[derive(Clone, PartialEq, Debug)]
pub struct WaveKey {
    track: usize,
    wave_len: usize,
    scale: u64,
    ppp: u32,
    cy: u32,
    hh: u32,
    step: i64,
    look: u8,
    mode: u8,
    norm: u32,
    light: bool,
}

impl WaveKey {
    fn new(t: &std::sync::Arc<crate::track::Track>, scale: f64, ppp: f32, cy: f32, hh: f32, step: i64) -> WaveKey {
        WaveKey {
            track: std::sync::Arc::as_ptr(t) as usize,
            wave_len: t.wave.len(),
            scale: scale.to_bits(),
            ppp: ppp.to_bits(),
            cy: cy.to_bits(),
            hh: hh.to_bits(),
            step,
            look: (wave_look() == WaveLook::Fitted) as u8,
            mode: wave_mode().index(),
            norm: NORM.with(|c| c.get()).to_bits(),
            light: crate::frameprof::detail_light(),
        }
    }
}

#[derive(Default)]
struct WaveCacheEntry {
    key: Option<WaveKey>,
    chunks: std::collections::HashMap<i64, egui::Mesh>,
}

impl WaveCacheEntry {
    fn use_key(&mut self, k: WaveKey) {
        if self.key.as_ref() != Some(&k) {
            self.chunks.clear();
            self.key = Some(k);
        }
    }
    fn keep(&mut self, lo: i64, hi: i64) {
        self.chunks.retain(|c, _| *c >= lo && *c <= hi);
    }
}

thread_local! {
    static WAVE_CACHE: std::cell::RefCell<std::collections::HashMap<usize, WaveCacheEntry>> = std::cell::RefCell::new(Default::default());
    static OV_CACHE: std::cell::RefCell<std::collections::HashMap<usize, ((WaveKey, u32), egui::Mesh)>> = std::cell::RefCell::new(Default::default());
}

/// One chunk of CHUNK columns starting at column `first`, x measured from the chunk's first column.
#[allow(clippy::too_many_arguments)]
fn build_chunk(first: i64, fpp_px: f64, frames: usize, wave: &[[f32; 6]], pcm: Option<&[f32]>, cy: f32, hh: f32, ppp: f32, step: i64) -> egui::Mesh {
    let mut m = egui::Mesh::default();
    let use_pcm = fpp_px < WAVE_HOP as f64 && pcm.is_some_and(|d| d.len() >= frames * 2);
    for k in (first..first + CHUNK).step_by(step as usize) {
        let Some((b0, b1)) = column_bins(k, fpp_px, frames, wave.len()) else { continue };
        let mut s = column(wave, b0, b1);
        if use_pcm {
            if let Some(data) = pcm {
                let f0 = ((k as f64 * fpp_px).floor().max(0.0) as usize).min(frames.saturating_sub(1));
                let f1 = (((k as f64 + step as f64) * fpp_px).ceil().max(0.0) as usize).min(frames).max(f0 + 1);
                let (mut mx, mut mn) = (f32::MIN, f32::MAX);
                for &sample in &data[f0 * 2..f1 * 2] {
                    mx = mx.max(sample);
                    mn = mn.min(sample);
                }
                s.max = mx;
                s.min = mn;
            }
        }
        draw_column(&mut m, (k - first) as f32 / ppp, cy, hh, &s, ppp);
    }
    m
}

/// The scrolling waveform; with `stems` the song's waveform gives way to the stems' rows (grid,
/// loop, cues and playhead stay as on a track deck).
#[allow(clippy::too_many_arguments)]
pub fn draw_waveform_with(ui: &mut Ui, r: Rect, d: usize, deck: &mut Deck, o: &WaveOpts, zoom: &mut f32, default_zoom: f32, stems: Option<&StemRows>) {
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, CornerRadius::ZERO, WAVE_BG);
    // the zoom column at the right edge is the zoom buttons' alone: the waveform's mouse area
    // stops short of it, so a click on a zoom button never stops, cues or scratches the deck
    // (rc.39 review: "when i click on them the audio stops playing")
    let col = zoom_column(r);
    let wr = Rect::from_min_max(r.min, pos2(col.left(), r.bottom()));
    let resp = ui.interact(wr, ui.scope_id().with(("wave", d)), Sense::click_and_drag());
    let px = (r.left() + r.width() * o.playmarker.clamp(0.0, 1.0)).round() + 0.5;
    let Some(t) = deck.track.clone() else {
        // an empty deck keeps the playhead and the lime start marker (Traktor draws no text)
        p.line_segment([pos2(px, r.top()), pos2(px, r.bottom())], Stroke::new(1.0, PLAYHEAD));
        p.add(egui::Shape::convex_polygon(
            vec![pos2(px - 4.0, r.top()), pos2(px + 4.0, r.top()), pos2(px + 4.0, r.top() + 3.0), pos2(px, r.top() + 7.0), pos2(px - 4.0, r.top() + 3.0)],
            PLAYHEAD,
            Stroke::NONE,
        ));
        tri(&p, px, r.bottom(), 9.0, 9.0, true, LOOP_GREEN);
        return;
    };
    NORM.with(|c| c.set(crate::stripe::of(&t, wave_mode().index()).zoom_norm));
    let total = zoom_span_secs(o.zoom, r.width()) * t.sr as f64; // frames across the view
    let fpp = total / r.width().max(1.0) as f64; // frames per pixel
    // the drawn position glides between the audio thread's status updates (HV-019)
    let shown = shown_pos(ui, ui.scope_id().with(("wave_pos", d)), deck, t.sr, t.frames);
    let start = shown - (px - r.left()) as f64 * fpp;
    let end_f = start + total;
    let fx = |f: f64| r.left() + ((f - start) / fpp) as f32;
    // ---- mouse (Preferences > Transport > Mouse Control, manual 6864-6877)
    let (pressed, released) = press_edges(ui, &resp);
    let frame_at = |x: f32| start + (x - r.left()) as f64 * fpp;
    if o.mouse_snap {
        if pressed {
            if let Some(pp) = resp.interact_pointer_pos() {
                let target = deck.grid.nearest_beat(frame_at(pp.x)).clamp(0.0, t.frames as f64 - 1.0);
                if deck.playing && deck.hold.is_none() {
                    // HV-294: a touch on a playing deck jumps and never stops it
                    deck.touch_jump(frame_at(pp.x), o.master_beat, o.jump_step, o.phrase_beats);
                } else {
                    // held on a paused deck it works like the CUE button
                    deck.pos = target;
                    deck.cue_down();
                }
            }
        }
        if released {
            deck.cue_up();
        }
        if resp.secondary_clicked() {
            crate::playdiag::from("a click on the screen", || deck.toggle_play());
        }
    } else {
        // Vinyl: a hand on the record stops it, dragging scratches, letting go plays on
        if pressed {
            deck.scratch_begin();
        }
        if resp.dragged() {
            deck.pos = (deck.pos - resp.drag_delta().x as f64 * fpp).clamp(0.0, t.frames as f64 - 1.0);
        }
        if released {
            deck.scratch_end();
        }
    }
    let cy = r.center().y;
    let hh = r.height() * 0.5 - 2.0;
    // ---- loop: lime while active; the markers stay after it is switched off (manual 2722)
    if deck.loop_out > deck.loop_in {
        let (x0, x1) = (fx(deck.loop_in), fx(deck.loop_out));
        if deck.loop_on {
            p.rect_filled(Rect::from_min_max(pos2(x0, r.top()), pos2(x1, r.bottom())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0xbd, 0xf1, 0x64, 36));
        }
        let lc = if deck.loop_on { LOOP_GREEN } else { LOOP_GREEN.gamma_multiply(0.6) };
        for x in [x0, x1] {
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, lc));
            tri(&p, x, r.bottom(), 11.0, 10.0, true, lc);
        }
    }
    // HV-144(b): a streamed song whose analysis has not landed: the header shows no BPM, the waveform says why it is empty
    if deck.analysing {
        p.text(pos2(r.left() + 8.0, r.top() + 6.0), Align2::LEFT_TOP, "Analysing...", egui::FontId::proportional(11.0), DECK_TEXT);
    }
    // HV-185: SYNC was armed while the song was analysing and the deck is now ramping onto the master's tempo and beat
    if deck.landing {
        p.text(pos2(r.left() + 8.0, r.top() + 6.0), Align2::LEFT_TOP, "SYNC gliding", egui::FontId::proportional(11.0), DECK_TEXT);
    }
    // HV-144(b): the landed auto gain waits for the song's next load (Traktor): a click on the note applies it now (it glides, no jump)
    if let Some(g) = deck.gain_ready {
        let nr = Rect::from_min_size(pos2(r.right() - 130.0, r.top() + 4.0), vec2(126.0, 14.0));
        let resp = ui.interact(nr, ui.scope_id().with(("agready", d)), Sense::click());
        p.rect_filled(nr, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
        p.text(nr.center(), Align2::CENTER_CENTER, "Auto gain ready", egui::FontId::proportional(10.0), DECK_FOCUS);
        if resp.clicked() {
            deck.gain_target = Some(crate::mixer::gain_knob_for_db(g));
            deck.gain_ready = None;
        }
    }
    // ---- beat grid (Grid Mode Full / Dim / Ticks / Invisible) and bar markers
    let g = &deck.grid;
    let b0 = g.beats(start.max(0.0)).ceil() as i64;
    let b1 = g.beats(end_f).floor() as i64;
    if b1 - b0 < 4000 && !deck.analysing {
        for k in b0.max(0)..=b1 {
            let f = g.pos_of_beat(k as f64);
            if f < 0.0 {
                continue;
            }
            let x = fx(f);
            // Grid Markers reset Downbeat: bars count from each marker (Wavedisplay.GridResetDownbeat = 1)
            let rel = if o.grid_reset_downbeat { k - g.zone_beats(g.zone(f + 1.0)).round() as i64 } else { k };
            let bar = rel.rem_euclid(4) == 0;
            match o.grid_mode {
                0 => {
                    p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, if bar && o.bar_markers { grey(170) } else { grey(110) }));
                }
                1 => {
                    let bar = bar && o.bar_markers;
                    p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, if bar { grey(110) } else { grey(50) }));
                    if bar {
                        // downbeats end in small serifs, like Traktor's
                        for y in [r.top() + 0.5, r.bottom() - 0.5] {
                            p.line_segment([pos2(x - 2.0, y), pos2(x + 3.0, y)], Stroke::new(1.0, grey(110)));
                        }
                    }
                }
                2 => {
                    let l = if bar && o.bar_markers { 8.0 } else { 4.0 };
                    p.line_segment([pos2(x, r.top()), pos2(x, r.top() + l)], Stroke::new(1.0, grey(130)));
                    p.line_segment([pos2(x, r.bottom() - l), pos2(x, r.bottom())], Stroke::new(1.0, grey(130)));
                }
                _ => {}
            }
            if bar && o.bar_markers && o.grid_mode == 3 {
                p.line_segment([pos2(x, r.top()), pos2(x, r.top() + 5.0)], Stroke::new(1.0, grey(110)));
            }
        }
    }
    // spectrum waveform: true signal shape (top = highest sample, bottom = lowest), coloured by
    // each moment's frequency balance, drawn as an opaque body (a dimmer outline over the whole
    // sample range, a brighter core at the RMS level) whose brightness follows the level
    // (HV-070). Columns are one PHYSICAL pixel wide (1 / pixels_per_point points) and sit on the
    // physical pixel grid, so the picture is sharp under Windows display scaling. The columns are
    // anchored to the track (column k holds frames k * fpp_px .. (k + 1) * fpp_px) and slide with
    // the play position, so a column keeps its outline while it scrolls instead of being
    // re-sampled at screen pixels that move by a fraction of a pixel each frame (HV-019).
    let ppp = ui.ctx().pixels_per_point().max(0.5);
    let fpp_px = fpp / ppp as f64; // frames per physical pixel
    let mut mesh = egui::Mesh::default();
    let (k0, k1) = ((start / fpp_px).floor() as i64, (end_f / fpp_px).ceil() as i64);
    if let Some(sr) = stems {
        // four rows, a thin line between them; each stem mirrored round its row's middle
        let rh = r.height() / 4.0;
        for (s, st) in sr.stems.iter().enumerate() {
            let rcy = r.top() + rh * (s as f32 + 0.5);
            let half = rh * 0.5 - 1.0;
            let lv = sr.level[s].clamp(0.0, 1.0);
            let col = if lv <= 0.0 { grey(0x3a) } else { st.color.gamma_multiply(0.35 + 0.65 * lv) };
            // the stems hold the song's frames at its rate: the same frame axis as the song
            let fpp_env = fpp_px * st.sr as f64 / t.sr as f64;
            for k in k0..k1 {
                let f0 = k as f64 * fpp_env;
                let Some(a) = st.env_peak(f0, f0 + fpp_env) else { continue };
                let x = snap(fx(k as f64 * fpp_px), ppp);
                let h = (a * half).max(0.5);
                mesh.add_colored_rect(Rect::from_min_max(pos2(x, rcy - h), pos2(x + 1.0 / ppp, rcy + h)), col);
            }
            if s > 0 {
                p.hline(r.x_range(), (r.top() + rh * s as f32).round() + 0.5, Stroke::new(1.0, grey(0x30)));
            }
        }
    } else {
        // HV-086 light mode: every second column, drawn twice as wide (half the work)
        let step = if crate::frameprof::detail_light() { 2 } else { 1 };
        // HV-214 step 2: the columns of a chunk are built once and shifted to where the play position puts
        // them; they are rebuilt only when the key (song, zoom, size, colour mode...) changes
        let key = WaveKey::new(&t, fpp_px, ppp, cy, hh, step);
        WAVE_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            let e = c.entry(d).or_default();
            e.use_key(key);
            let (c0, c1) = (k0.div_euclid(CHUNK), (k1 - 1).div_euclid(CHUNK));
            e.keep(c0 - 4, c1 + 4);
            for ck in c0..=c1 {
                let first = ck * CHUNK;
                let m = e.chunks.entry(ck).or_insert_with(|| build_chunk(first, fpp_px, t.frames, &t.wave, Some(&t.data), cy, hh, ppp, step));
                let xo = snap(fx(first as f64 * fpp_px), ppp);
                let v0 = mesh.vertices.len();
                mesh.append_ref(m);
                for v in &mut mesh.vertices[v0..] {
                    v.pos.x += xo;
                }
            }
        });
    }
    p.add(egui::Shape::mesh(mesh));
    // GRID page: the tempo zone being edited stands out against the rest (Grid Edit Contrast)
    if let Some(c) = o.grid_edit {
        let z = g.zone(deck.pos);
        let zs = if g.markers.is_empty() { 0.0 } else { g.m(z).pos };
        let ze = if z + 1 < g.markers.len() { g.markers[z + 1].pos } else { t.frames as f64 };
        let a = (c.min(100) as f32 / 100.0 * 170.0) as u8;
        let dark = Color32::from_black_alpha(a);
        p.rect_filled(Rect::from_min_max(r.min, pos2(fx(zs).max(r.left()), r.bottom())), CornerRadius::ZERO, dark);
        p.rect_filled(Rect::from_min_max(pos2(fx(ze).min(r.right()), r.top()), r.max), CornerRadius::ZERO, dark);
    }
    // grid markers: white triangles at the bottom
    for m in &g.markers {
        let gx = fx(m.pos);
        if gx >= r.left() - 8.0 && gx <= r.right() + 8.0 {
            tri(&p, gx, r.bottom(), 10.0, 9.0, true, Color32::WHITE);
        }
    }
    // stored cue points: a line in the type colour and, for hotcues, a numbered pentagon flag
    for c in &deck.cues {
        let x = fx(c.pos);
        if x < r.left() - 20.0 || x > r.right() + 20.0 {
            continue;
        }
        let col = cue_color(c.kind);
        p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, col));
        if c.kind == CueType::Loop && c.len > 0.0 {
            let x1 = fx(c.pos + c.len);
            p.line_segment([pos2(x, r.top() + 1.0), pos2(x1, r.top() + 1.0)], Stroke::new(2.0, col));
        }
        let txt = c.hotcue.map(|h| format!("{}", h + 1)).unwrap_or_default();
        flag(&p, x, r.top() + 1.0, if txt.is_empty() { 10.0 } else { 16.0 }, 12.0, col, &txt, 9.0);
    }
    // Floating Cue Point: a white line with a white triangle at the top (manual 2520-2521)
    let cx = fx(deck.cue);
    if cx >= r.left() - 6.0 && cx <= r.right() + 6.0 {
        p.line_segment([pos2(cx, r.top()), pos2(cx, r.bottom())], Stroke::new(1.0, Color32::WHITE));
        tri(&p, cx, r.top() + 1.0, 9.0, 7.0, false, Color32::WHITE);
    }
    // the Flux timeline: a green playhead (manual 2302)
    if let Some(f) = deck.flux_pos {
        let x = fx(f);
        p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, GREEN));
    }
    // playhead: 1 px with a small cap, no triangles
    p.line_segment([pos2(px, r.top()), pos2(px, r.bottom())], Stroke::new(1.0, PLAYHEAD));
    p.add(egui::Shape::convex_polygon(
        vec![pos2(px - 3.5, r.top()), pos2(px + 3.5, r.top()), pos2(px + 3.5, r.top() + 3.0), pos2(px, r.top() + 6.5), pos2(px - 3.5, r.top() + 3.0)],
        PLAYHEAD,
        Stroke::NONE,
    ));
    // zoom controls (manual 2468-2471), as Traktor 4.4.1 draws them (rc.32 review: "not in the
    // right orientation / placement"; measured on reference/visual/traktor-4.4.1/p2/deckA-playing):
    // a column inside the waveform's right edge, 5 px grey glyphs centred 7 px in: "+" 10 px
    // below the top, "=" in the middle on a 13 x 15 px box of the strip's colour that hides the
    // waveform behind it, "-" 12 px above the bottom. Shown while the mouse is over the waveform
    // (the user's choice, rc.39 review: "show on hover"); each button takes a third of the
    // column, so the click lands even a little off the glyph
    let gx = r.right() - 7.0;
    let items = [(r.top() + 10.0, 2usize), (r.center().y, 1), (r.bottom() - 12.0, 0)];
    let resps: Vec<_> = items.iter().map(|&(_, i)| ui.interact(zoom_hit(col, i), ui.scope_id().with(("zoom", d, i)), Sense::click_and_drag())).collect();
    let shown = ui.rect_contains_pointer(r) || resps.iter().any(|z| z.is_pointer_button_down_on());
    for (&(cy, i), resp) in items.iter().zip(resps) {
        if resp.clicked() {
            *zoom = match i {
                0 => (*zoom - crate::ui_deck::ZOOM_STEP).max(-1.0),
                1 => default_zoom,
                _ => (*zoom + crate::ui_deck::ZOOM_STEP).min(1.0),
            };
        }
        if !shown {
            continue;
        }
        let tip = match i {
            0 => "Zoom out",
            1 => "Reset the zoom (Preferences > Track Decks > Default Zoom)",
            _ => "Zoom in",
        };
        let resp = resp.on_hover_text(tip);
        if i == 1 {
            p.rect_filled(Rect::from_min_max(pos2(r.right() - 13.0, cy - 7.5), pos2(r.right(), cy + 7.5)), CornerRadius::ZERO, WAVE_BG);
        }
        let c = if resp.hovered() { Color32::WHITE } else { ZOOM_GLYPH };
        let st = Stroke::new(1.0, c);
        let (x0, x1) = (gx - 2.5, gx + 2.5);
        match i {
            0 => {
                p.line_segment([pos2(x0, cy), pos2(x1, cy)], st);
            }
            1 => {
                p.line_segment([pos2(x0, cy - 1.0), pos2(x1, cy - 1.0)], st);
                p.line_segment([pos2(x0, cy + 1.0), pos2(x1, cy + 1.0)], st);
            }
            _ => {
                p.line_segment([pos2(x0, cy), pos2(x1, cy)], st);
                p.line_segment([pos2(gx, cy - 2.5), pos2(gx, cy + 2.5)], st);
            }
        }
    }
}

/// Width of the zoom column at the waveform's right edge (the buttons' hit area).
const ZOOM_COL_W: f32 = 18.0;

/// The zoom column of a waveform rect.
fn zoom_column(r: Rect) -> Rect {
    Rect::from_min_max(pos2(r.right() - ZOOM_COL_W, r.top()), r.max)
}

/// A zoom button's hit area: the top third of the column zooms in (2), the middle resets (1),
/// the bottom third zooms out (0).
fn zoom_hit(col: Rect, i: usize) -> Rect {
    let h = col.height() / 3.0;
    let top = match i {
        2 => col.top(),
        1 => col.top() + h,
        _ => col.top() + 2.0 * h,
    };
    Rect::from_min_size(pos2(col.left(), top), vec2(col.width(), h))
}

/// The Track End Warning's red, added to the played part of the stripe (HV-073: Traktor 4.4.1
/// raises red by about 150 and leaves green and blue).
pub const WARN_RED: Color32 = Color32::from_rgba_premultiplied(150, 0, 0, 0);

/// The zoom glyphs' grey (Traktor 4.4.1: #A0A0A0).
const ZOOM_GLYPH: Color32 = Color32::from_rgb(0xA0, 0xA0, 0xA0);

/// Whole-track overview with the position, cue points, loops and grid markers; a click jumps
/// (with SNAP and QUANT). #212121 background; the part already played is dimmed and darker.
pub fn draw_overview(ui: &mut Ui, r: Rect, d: usize, deck: &mut Deck, o: &WaveOpts) {
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, CornerRadius::ZERO, STRIPE_BG);
    let resp = ui.interact(r, ui.scope_id().with(("ov", d)), Sense::click_and_drag());
    let Some(t) = deck.track.clone() else {
        // empty deck: the stripe stays, with Traktor's start markers (HV-076): the stripe's first
        // 3 px are the deck's #181818 with the 1 px red playhead in the middle one, and the lime
        // cue marker is a 4 x 10 px right triangle on the stripe's left edge
        p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius::ZERO, DECK_BG);
        p.rect_filled(Rect::from_min_size(pos2(r.left() + 1.0, r.top()), vec2(1.0, r.height())), CornerRadius::ZERO, PLAYHEAD);
        let (x0, y1) = (r.left() + 3.0, r.bottom());
        p.add(egui::Shape::convex_polygon(vec![pos2(x0, y1), pos2(x0, y1 - 10.0), pos2(x0 + 4.0, y1)], LOOP_GREEN, Stroke::NONE));
        return;
    };
    let (pressed, _) = press_edges(ui, &resp);
    if o.mouse_snap && deck.playing && deck.hold.is_none() {
        // HV-294: same touch jump as the zoomed waveform (a press only, a drag does not scrub)
        if let (true, Some(pp)) = (pressed, resp.interact_pointer_pos()) {
            deck.touch_jump(((pp.x - r.left()) / r.width()) as f64 * t.frames as f64, o.master_beat, o.jump_step, o.phrase_beats);
        }
    } else if resp.clicked() || resp.dragged() {
        if let Some(pp) = resp.interact_pointer_pos() {
            deck.seek_fraction(((pp.x - r.left()) / r.width()) as f64);
        }
    }
    // one column per physical pixel (HV-070)
    let ppp = ui.ctx().pixels_per_point().max(0.5);
    let w = phys_columns(r.width(), ppp);
    let n = t.wave.len();
    let cy = r.center().y;
    let hh = r.height() * 0.5 - 1.0;
    let okey = (WaveKey::new(&t, w as f64, ppp, cy, hh, 0), r.height().to_bits());
    let xo = snap(r.left(), ppp);
    let mut mesh = OV_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, m)) = c.get(&d) {
            if *k == okey {
                return m.clone();
            }
        }
        let mut mesh = egui::Mesh::default();
    // HV-077: Traktor's stripe columns (150 per second, height = peak^2 x 31), coloured by the stripe's own
    // HSV pipeline and the mode function of the chosen Color Mode (0 Ultraviolet, 1 Infrared, 2 X-Ray, 3 Spectrum)
    let st = crate::stripe::of(&t, wave_mode().index());
    let sn = st.cols.len();
    for x in 0..w {
        let b0 = x * n / w;
        let b1 = ((x + 1) * n / w).max(b0 + 1).min(n) - 1;
        let s = column(&t.wave, b0, b1);
        let c0 = (x * sn / w).min(sn.saturating_sub(1));
        let c1 = ((x + 1) * sn / w).max(c0 + 1).min(sn);
        let cols = &st.cols[c0..c1.max(c0)];
        let hgt = cols.iter().map(|c| c.height).max().unwrap_or(0) as f32 / crate::stripe::HEIGHT_MAX;
        let col = if !cols.is_empty() {
            let m = cols.iter().fold([0.0f32; 3], |a, c| [a[0] + c.rgb[0], a[1] + c.rgb[1], a[2] + c.rgb[2]]).map(|v| v / cols.len() as f32);
            let [r, g, b] = crate::stripe::apply_mode(wave_mode().index(), m);
            Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
        } else {
            wave_color(s.lo, s.mid, s.hi)
        }
        .gamma_multiply(STRIPE_BRIGHTNESS);
        let (top, bottom) = (cy - hgt * hh, cy + hgt * hh);
        let (top, bottom) = if bottom - top < 1.0 { (cy - 0.5, cy + 0.5) } else { (top, bottom) };
        let xx = x as f32 / ppp;
        mesh.add_colored_rect(Rect::from_min_max(pos2(xx, top), pos2(xx + 1.0 / ppp, bottom)), col);
    }
        c.insert(d, (okey, mesh.clone()));
        mesh
    });
    for v in &mut mesh.vertices {
        v.pos.x += xo;
    }
    p.add(egui::Shape::mesh(mesh));
    let frames = t.frames as f64;
    let fx = |f: f64| r.left() + (f / frames) as f32 * r.width();
    let x = fx(deck.pos).round();
    // what has been played is dark (#0b0b0b behind it, the colours at about a third)
    p.rect_filled(Rect::from_min_max(r.min, pos2(x, r.bottom())), CornerRadius::ZERO, Color32::from_black_alpha(175));
    // Track End Warning: the played part of the stripe flashes red (manual 2482, 6953-6956).
    // HV-073, measured on Traktor 4.4.1 (rc.33): only the part left of the playhead, red raised by
    // about 150 with green and blue unchanged (an additive red: alpha 0 in egui's premultiplied
    // blending adds the colour)
    if o.warn {
        // screenshot runs with --end-flash show the moment at the very end of the track: the whole stripe has been played
        let xw = if crate::ui_deck::SHOT_FORCE_WARN.load(std::sync::atomic::Ordering::Relaxed) { r.right() } else { x };
        p.rect_filled(Rect::from_min_max(r.min, pos2(xw, r.bottom())), CornerRadius::ZERO, WARN_RED);
    }
    // minute markers (Wavedisplay.ShowMinuteMarkers = 1)
    if o.minute_markers {
        let mins = (t.seconds() / 60.0).floor() as usize;
        for m in 1..=mins {
            let mx = fx(m as f64 * 60.0 * t.sr as f64);
            p.line_segment([pos2(mx, r.top()), pos2(mx, r.top() + 4.0)], Stroke::new(1.0, grey(170)));
            p.line_segment([pos2(mx, r.bottom() - 4.0), pos2(mx, r.bottom())], Stroke::new(1.0, grey(170)));
        }
    }
    if deck.loop_out > deck.loop_in {
        let (x0, x1) = (fx(deck.loop_in), fx(deck.loop_out).max(fx(deck.loop_in) + 2.0));
        if deck.loop_on {
            p.rect_filled(Rect::from_min_max(pos2(x0, r.top()), pos2(x1, r.bottom())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0xbd, 0xf1, 0x64, 60));
        }
        let lc = if deck.loop_on { LOOP_GREEN } else { LOOP_GREEN.gamma_multiply(0.6) };
        for xx in [x0, x1] {
            p.line_segment([pos2(xx, r.top()), pos2(xx, r.bottom())], Stroke::new(1.0, lc));
            tri(&p, xx, r.bottom(), 8.0, 8.0, true, lc);
        }
    }
    if o.stripe_grid < 2 {
        let (w, h) = if o.stripe_grid == 1 { (4.0, 3.0) } else { (7.0, 6.0) };
        for m in &deck.grid.markers {
            tri(&p, fx(m.pos), r.bottom(), w, h, true, Color32::WHITE);
        }
    }
    for c in &deck.cues {
        let col = cue_color(c.kind);
        let hx = fx(c.pos);
        p.line_segment([pos2(hx, r.top()), pos2(hx, r.bottom())], Stroke::new(1.0, col));
        if o.stripe_cues == 0 {
            let txt = c.hotcue.map(|h| format!("{}", h + 1)).unwrap_or_default();
            flag(&p, hx, r.top(), if txt.is_empty() { 8.0 } else { 13.0 }, 10.0, col, &txt, 8.0);
        } else if o.stripe_cues == 1 {
            // minimized: a small flag without its number
            flag(&p, hx, r.top(), 5.0, 5.0, col, "", 8.0);
        }
    }
    // floating cue: a white line with a small triangle at the top; playhead: red, 2 px
    let cx = fx(deck.cue).round();
    p.line_segment([pos2(cx, r.top()), pos2(cx, r.bottom())], Stroke::new(1.5, Color32::WHITE));
    tri(&p, cx, r.top() + 1.0, 8.0, 5.0, false, Color32::WHITE);
    p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0, PLAYHEAD));
}

/// The waveform bins column `k` of the scrolling waveform shows: frames k * fpp .. (k + 1) * fpp
/// of the track, whatever the play position (None outside the track).
fn column_bins(k: i64, fpp: f64, frames: usize, bins: usize) -> Option<(usize, usize)> {
    let f0 = k as f64 * fpp;
    let f1 = f0 + fpp;
    if f1 < 0.0 || f0 >= frames as f64 || bins == 0 {
        return None;
    }
    let b0 = (f0.max(0.0) as usize) / WAVE_HOP;
    let b1 = ((f1.max(0.0) as usize) / WAVE_HOP).min(bins - 1).max(b0);
    Some((b0.min(b1), b1))
}

/// Height scale: a full-scale sample reaches 92 % of the half height, so the drawing follows the
/// audio's real level (quiet passages look quiet, loud ones loud).
const WAVE_GAIN: f32 = 0.92;

/// Aggregated waveform data for one screen column.
pub struct Col {
    pub lo: f32,
    pub mid: f32,
    pub hi: f32,
    pub max: f32,
    pub min: f32,
    pub rms: f32,
}

/// Combine waveform columns b0..=b1: extremes of the samples, energy averages of the bands.
pub fn column(wave: &[[f32; 6]], b0: usize, b1: usize) -> Col {
    let last = wave.len().saturating_sub(1);
    let b1 = b1.min(last);
    let b0 = b0.min(b1);
    let (mut lo, mut mid, mut hi, mut rms) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut mx, mut mn) = (f32::MIN, f32::MAX);
    let n = (b1 - b0 + 1) as f32;
    for c in &wave[b0..=b1] {
        lo += c[0] * c[0];
        mid += c[1] * c[1];
        hi += c[2] * c[2];
        mx = mx.max(c[3]);
        mn = mn.min(c[4]);
        rms += c[5] * c[5];
    }
    Col { lo: (lo / n).sqrt(), mid: (mid / n).sqrt(), hi: (hi / n).sqrt(), max: mx, min: mn, rms: (rms / n).sqrt() }
}

fn span(cy: f32, hh: f32, s: &Col) -> (f32, f32) {
    let top = cy - s.max.clamp(-1.0, 1.0) * hh * WAVE_GAIN;
    let bottom = cy - s.min.clamp(-1.0, 1.0) * hh * WAVE_GAIN;
    let (top, bottom) = (top.min(bottom), top.max(bottom));
    if bottom - top < 1.0 { (cy - 0.5, cy + 0.5) } else { (top, bottom) }
}

/// Snap a coordinate (points) to the physical pixel grid.
fn snap(v: f32, ppp: f32) -> f32 {
    (v * ppp).round() / ppp
}

/// Number of one-physical-pixel columns across `width` points.
pub fn phys_columns(width: f32, ppp: f32) -> usize {
    ((width * ppp).round() as usize).max(1)
}

/// The column RMS that counts as "full level" for the brightness (a loud, dense mix reaches
/// about this). The reference is fixed, not the track's own peak: the same sound looks the same
/// on every track, and no pass over the whole track is needed per frame.
pub const WAVE_LEVEL_REF: f32 = 0.30;

/// Brightness factor 0.55 ..= 1.0 for a column of this RMS: quiet passages are dimmer, loud ones
/// full colour (HV-070).
pub fn level_brightness(rms: f32) -> f32 {
    0.55 + 0.45 * (rms / WAVE_LEVEL_REF).clamp(0.0, 1.0)
}

/// An opaque colour scaled channel-wise (above 1 brightens, saturating).
fn scale_rgb(c: Color32, f: f32) -> [u8; 3] {
    let m = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
    [m(c.r()), m(c.g()), m(c.b())]
}

/// One physical-pixel column at `xx` (already on the pixel grid): an almost opaque envelope over
/// the whole sample range in a dim shade, and a full-alpha brighter core at the RMS level.
fn draw_column(mesh: &mut egui::Mesh, xx: f32, cy: f32, hh: f32, s: &Col, ppp: f32) {
    if wave_look() == WaveLook::Fitted {
        return draw_column_depth(mesh, xx, cy, hh, s, ppp);
    }
    let col = zoom_colour(s.lo, s.mid, s.hi);
    let b = level_brightness(s.rms);
    let (top, bottom) = span(cy, hh, s);
    let top = snap(top, ppp);
    let bottom = snap(bottom, ppp).max(top + 1.0 / ppp);
    let w = if crate::frameprof::detail_light() { 2.0 } else { 1.0 } / ppp;
    let [r, g, bl] = scale_rgb(col, b * 0.7);
    mesh.add_colored_rect(Rect::from_min_max(pos2(xx, top), pos2(xx + w, bottom)), Color32::from_rgba_unmultiplied(r, g, bl, 224));
    // brighter core around the average level, kept inside the envelope
    let rh = s.rms * hh;
    let (c0, c1) = (snap((cy - rh).max(top), ppp), snap((cy + rh).min(bottom), ppp));
    if c1 - c0 >= 1.0 / ppp {
        let [r, g, bl] = scale_rgb(col, b * 1.15);
        mesh.add_colored_rect(Rect::from_min_max(pos2(xx, c0), pos2(xx + w, c1)), Color32::from_rgb(r, g, bl));
    }
}

/// The colour stops of a column from its centre to its edge (rc.33, HV-077 "colour depth": Traktor
/// shades each column from a bass-led core to treble-led fringes; Harvesta drew two flat tones):
/// the centre leans to the bass and is brightest, the average level is the column's own colour,
/// the edge leans to the treble and is dimmer. The shape (top and bottom) does not change.
pub fn depth_stops(s: &Col) -> [[u8; 4]; 3] {
    let b = level_brightness(s.rms);
    let core = zoom_colour(s.lo * 1.6, s.mid, s.hi * 0.6);
    let own = zoom_colour(s.lo, s.mid, s.hi);
    let edge = zoom_colour(s.lo * 0.45, s.mid * 1.1, s.hi * 1.9);
    let with = |c: Color32, f: f32, a: u8| {
        let [r, g, bl] = scale_rgb(c, f);
        [r, g, bl, a]
    };
    [with(core, b * 1.25, 255), with(own, b * 0.9, 255), with(edge, b * 0.45, 224)]
}

/// A quad from `y0` (colour `c0`) to `y1` (colour `c1`), the colours blended down the column.
fn gradient_rect(mesh: &mut egui::Mesh, x0: f32, x1: f32, y0: f32, y1: f32, c0: [u8; 4], c1: [u8; 4]) {
    if y1 - y0 <= 0.0 {
        return;
    }
    let c = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let i = mesh.vertices.len() as u32;
    for (x, y, col) in [(x0, y0, c0), (x1, y0, c0), (x1, y1, c1), (x0, y1, c1)] {
        mesh.vertices.push(egui::epaint::Vertex { pos: pos2(x, y), uv: egui::epaint::WHITE_UV, color: c(col) });
    }
    mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
}

/// The fitted look's column: the same span as `draw_column`, shaded centre to edge by
/// `depth_stops` (the centre stop at the middle line, the own colour at the RMS level, the edge
/// stop at the envelope), both halves.
fn draw_column_depth(mesh: &mut egui::Mesh, xx: f32, cy: f32, hh: f32, s: &Col, ppp: f32) {
    let (top, bottom) = span(cy, hh, s);
    let top = snap(top, ppp);
    let bottom = snap(bottom, ppp).max(top + 1.0 / ppp);
    let w = if crate::frameprof::detail_light() { 2.0 } else { 1.0 } / ppp;
    let [c0, c1, c2] = depth_stops(s);
    let rh = (s.rms * hh).max(0.0);
    let mix = |a: [u8; 4], b: [u8; 4], t: f32| -> [u8; 4] {
        let t = t.clamp(0.0, 1.0);
        std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
    };
    // the stop at a distance d from the middle line, on a side whose envelope reaches `reach`
    let at = |d: f32, reach: f32| -> [u8; 4] {
        if rh >= reach || d <= rh {
            mix(c0, c1, if rh > 0.0 { d / rh } else { 1.0 })
        } else {
            mix(c1, c2, (d - rh) / (reach - rh).max(1e-3))
        }
    };
    for (outer, sign) in [(top, -1.0f32), (bottom, 1.0)] {
        let reach = (outer - cy).abs();
        if reach <= 0.0 {
            continue;
        }
        // the middle line (or the envelope's inner end when the span does not cross it) to the RMS level, then to the edge
        let inner = if (top <= cy) == (bottom >= cy) { 0.0 } else { (if sign < 0.0 { bottom } else { top } - cy).abs().min(reach) };
        let knee = rh.clamp(inner, reach);
        for (d0, d1) in [(inner, knee), (knee, reach)] {
            if d1 - d0 <= 0.0 {
                continue;
            }
            let (y0, y1) = (cy + sign * d0, cy + sign * d1);
            let (ya, yb, ca, cb) = if y0 <= y1 { (y0, y1, at(d0, reach), at(d1, reach)) } else { (y1, y0, at(d1, reach), at(d0, reach)) };
            gradient_rect(mesh, xx, xx + w, ya.max(top), yb.min(bottom), ca, cb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws deck A's waveform for a few frames with the mouse at `at`, pressed and released;
    /// returns the zoom after.
    fn click_wave(deck: &mut Deck, r: Rect, at: egui::Pos2, snap: bool) -> f32 {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 200.0));
        let mut zoom = -0.75f32;
        let o = WaveOpts { mouse_snap: snap, ..Default::default() };
        let mut t = 0.0;
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let steps: Vec<Vec<egui::Event>> = vec![vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![], vec![press(false)], vec![]];
        for ev in steps {
            t += 1.0 / 60.0;
            let raw = egui::RawInput { screen_rect: Some(screen), time: Some(t), events: ev, ..Default::default() };
            ctx.run_ui(raw, |ui| draw_waveform_with(ui, r, 0, deck, &o, &mut zoom, -0.75, None)).textures_delta.clear();
        }
        zoom
    }

    #[test]
    fn a_shifted_chunk_is_the_column_drawn_in_place() {
        // HV-214 step 2: the cached chunk moved by the play position equals the columns built at their place
        let wave: Vec<[f32; 6]> = (0..4000).map(|i| { let f = (i as f32 * 0.37).sin().abs(); [f, f * 0.5, 0.2, f, -f * 0.8, f * 0.4] }).collect();
        let frames = wave.len() * crate::track::WAVE_HOP;
        let (ppp, cy, hh) = (1.25f32, 45.0f32, 40.0f32);
        let fpp_px = 700.0f64;
        for first in [0i64, 256, 512] {
            let m = build_chunk(first, fpp_px, frames, &wave, None, cy, hh, ppp, 1);
            assert!(!m.vertices.is_empty());
            let xo = snap(37.3 + first as f32 / ppp, ppp);
            let mut direct = egui::Mesh::default();
            for k in first..first + CHUNK {
                let Some((b0, b1)) = column_bins(k, fpp_px, frames, wave.len()) else { continue };
                let s = column(&wave, b0, b1);
                draw_column(&mut direct, snap(37.3 + k as f32 / ppp, ppp), cy, hh, &s, ppp);
            }
            assert_eq!(m.vertices.len(), direct.vertices.len());
            for (a, b) in m.vertices.iter().zip(&direct.vertices) {
                assert!((a.pos.x + xo - b.pos.x).abs() < 0.01, "x {} vs {}", a.pos.x + xo, b.pos.x);
                assert_eq!((a.pos.y, a.color), (b.pos.y, b.color));
            }
        }
    }

    #[test]
    fn build_chunk_uses_pcm_peaks_inside_single_bin_when_zoomed_in() {
        let frames = WAVE_HOP * 2;
        let wave = vec![[0.2, 0.2, 0.2, 1.0, -1.0, 0.2]; 2];
        let mut pcm = vec![0.0f32; frames * 2];
        // Inside bin 0 (0..WAVE_HOP): quiet frames 0..32 (k=0), loud frames 192..224 (k=6).
        for f in 0..32 {
            pcm[f * 2] = 0.1;
            pcm[f * 2 + 1] = -0.1;
        }
        for f in 192..224 {
            pcm[f * 2] = 0.9;
            pcm[f * 2 + 1] = -0.9;
        }

        let (fpp_px, cy, hh, ppp) = (32.0f64, 50.0f32, 40.0f32, 1.0f32);
        assert!(fpp_px < WAVE_HOP as f64);
        assert_eq!(column_bins(0, fpp_px, frames, wave.len()), Some((0, 0)));
        assert_eq!(column_bins(6, fpp_px, frames, wave.len()), Some((0, 0)));

        let col_height = |mesh: &egui::Mesh, k: i64| -> f32 {
            let x0 = k as f32 / ppp;
            let mut min_y = f32::MAX;
            let mut max_y = f32::MIN;
            for v in &mesh.vertices {
                if (v.pos.x - x0).abs() < 1e-4 {
                    min_y = min_y.min(v.pos.y);
                    max_y = max_y.max(v.pos.y);
                }
            }
            assert!(max_y > min_y, "missing vertices for column {k}");
            max_y - min_y
        };

        let bin_only = build_chunk(0, fpp_px, frames, &wave, None, cy, hh, ppp, 1);
        assert_eq!(col_height(&bin_only, 0), col_height(&bin_only, 6));

        let with_pcm = build_chunk(0, fpp_px, frames, &wave, Some(&pcm), cy, hh, ppp, 1);
        let h_quiet = col_height(&with_pcm, 0);
        let h_loud = col_height(&with_pcm, 6);
        assert!(h_loud > h_quiet * 4.0, "expected loud sub-bin peak > 4x quiet, got quiet={h_quiet} loud={h_loud}");
        assert!((h_quiet - 2.0 * 0.1 * hh * WAVE_GAIN).abs() <= 2.0, "quiet height {h_quiet}");
        assert!((h_loud - 2.0 * 0.9 * hh * WAVE_GAIN).abs() <= 2.0, "loud height {h_loud}");
    }

    #[test]
    fn the_cache_key_changes_with_each_input_that_changes_the_picture() {
        let mk = |n: usize| std::sync::Arc::new(crate::track::Track { title: String::new(), artist: String::new(), sr: 44100, data: vec![], frames: 44100, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: vec![[0.0; 6]; n], key: None });
        let t = mk(50);
        let base = WaveKey::new(&t, 700.0, 1.0, 45.0, 40.0, 1);
        assert_eq!(base, WaveKey::new(&t, 700.0, 1.0, 45.0, 40.0, 1));
        assert_ne!(base, WaveKey::new(&t, 701.0, 1.0, 45.0, 40.0, 1), "zoom");
        assert_ne!(base, WaveKey::new(&t, 700.0, 1.25, 45.0, 40.0, 1), "scaling");
        assert_ne!(base, WaveKey::new(&t, 700.0, 1.0, 46.0, 40.0, 1), "position");
        assert_ne!(base, WaveKey::new(&t, 700.0, 1.0, 45.0, 41.0, 1), "height");
        assert_ne!(base, WaveKey::new(&t, 700.0, 1.0, 45.0, 40.0, 2), "light mode step");
        let t2 = mk(50);
        assert_ne!(base, WaveKey::new(&t2, 700.0, 1.0, 45.0, 40.0, 1), "another song");
    }

    #[test]
    fn clicking_a_zoom_button_on_a_playing_deck_leaves_the_deck_playing() {
        // rc.39 review (high priority): a click on a zoom button stopped the playing deck; the
        // waveform's mouse area lay under the buttons. In Snap and Vinyl mode alike
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(600.0, 90.0));
        let col = zoom_column(r);
        for snap in [true, false] {
            for (i, want) in [(2usize, 1), (1, 0), (0, -1)] {
                let mut e = crate::engine::Engine::new(44100.0);
                let frames = 44100 * 20;
                let track = crate::track::Track {
                    title: "tone".into(),
                    artist: String::new(),
                    sr: 44100,
                    data: vec![0.1; frames * 2],
                    frames,
                    bpm: 120.0,
                    grid_offset: 0.0,
                    auto_bpm: 120.0,
                    auto_grid: 0.0,
                    stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
                    key: None,
                };
                let deck = &mut e.decks[0];
                deck.load(std::sync::Arc::new(track), Some(0));
                deck.pos = 44100.0 * 5.3;
                deck.playing = true;
                // a little off the glyph: near the hit area's edge
                let hit = zoom_hit(col, i);
                let at = pos2(hit.left() + 2.0, hit.top() + 3.0);
                let zoom = click_wave(deck, r, at, snap);
                assert!(deck.playing, "snap {snap} button {i}: the deck stopped");
                assert!((deck.pos - 44100.0 * 5.3).abs() < 1.0, "snap {snap} button {i}: the position moved to {}", deck.pos);
                assert!(deck.hold.is_none(), "snap {snap} button {i}: the deck is held");
                let expect = match want {
                    1 => -0.75 + crate::ui_deck::ZOOM_STEP,
                    0 => -0.75,
                    _ => -0.75 - crate::ui_deck::ZOOM_STEP,
                };
                assert!((zoom - expect).abs() < 1e-6, "snap {snap} button {i}: zoom {zoom}, want {expect}");
            }
        }
        // and a click on the waveform itself still works as before (Snap: stops and jumps)
        {
                let mut e = crate::engine::Engine::new(44100.0);
                let frames = 44100 * 20;
                let track = crate::track::Track {
                    title: "tone".into(),
                    artist: String::new(),
                    sr: 44100,
                    data: vec![0.1; frames * 2],
                    frames,
                    bpm: 120.0,
                    grid_offset: 0.0,
                    auto_bpm: 120.0,
                    auto_grid: 0.0,
                    stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
                    key: None,
                };
                let deck = &mut e.decks[0];
                deck.load(std::sync::Arc::new(track), Some(0));
                deck.pos = 44100.0 * 5.3;
                deck.playing = true;
                let _ = click_wave(deck, r, pos2(r.left() + 200.0, r.center().y), true);
                assert!(deck.playing, "HV-294: a click on a playing deck's waveform in Snap mode jumps and never stops it");
        }
    }

    #[test]
    fn the_fitted_column_shades_from_a_bass_core_to_treble_fringes_within_the_same_shape() {
        // rc.33 HV-077 colour depth: one column of a kick with hats
        let s = Col { lo: 0.4, mid: 0.08, hi: 0.06, max: 0.8, min: -0.75, rms: 0.3 };
        let [core, own, edge] = depth_stops(&s);
        assert_ne!(core, own);
        assert_ne!(own, edge);
        let lum = |c: [u8; 4]| c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32;
        assert!(lum(core) > lum(edge), "the centre is brighter than the fringe");
        // the same span as before: the mesh covers exactly top..bottom
        let mut m = egui::Mesh::default();
        draw_column_depth(&mut m, 10.0, 50.0, 40.0, &s, 1.0);
        let ys: Vec<f32> = m.vertices.iter().map(|v| v.pos.y).collect();
        let (top, bottom) = span(50.0, 40.0, &s);
        let (lo, hi) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
        assert!((lo - snap(top, 1.0)).abs() < 1e-3 && (hi - snap(bottom, 1.0)).abs() < 1e-3, "{lo}..{hi} vs {top}..{bottom}");
        // and many shades down the column: one per pixel row between the stops
        let rows = (hi - lo) as usize;
        let mut shades = std::collections::BTreeSet::new();
        for k in 0..rows {
            let y = lo + k as f32 + 0.5;
            // the colour the rasteriser blends at y, from the quad that covers it
            for q in m.indices.chunks(6) {
                let (a, c) = (m.vertices[q[0] as usize], m.vertices[q[2] as usize]);
                if y >= a.pos.y && y <= c.pos.y {
                    let t = (y - a.pos.y) / (c.pos.y - a.pos.y).max(1e-3);
                    let px: [u8; 3] = std::array::from_fn(|i| (a.color.to_array()[i] as f32 + (c.color.to_array()[i] as f32 - a.color.to_array()[i] as f32) * t) as u8 / 8);
                    shades.insert(px);
                }
            }
        }
        assert!(shades.len() >= 13, "{} shades down the column (Traktor: 13 per column)", shades.len());
    }

    #[test]
    fn default_zoom_shows_a_beat_every_23_px_at_135_bpm() {
        // Traktor's captures: 23.4 px per beat at 135 BPM, whatever the deck's width
        let beat = 60.0 / 135.0;
        assert!((zoom_px_per_sec(-0.75) * beat - 23.4).abs() < 0.1);
        assert!((zoom_span_secs(-0.75, 1841.0) - 1841.0 / 52.7).abs() < 1e-9);
        // a step of 1/3 doubles the scale; the range ends stay inside -1..+1
        assert!((zoom_px_per_sec(-0.75 + 1.0 / 3.0) / zoom_px_per_sec(-0.75) - 2.0).abs() < 1e-5);
        assert_eq!(zoom_px_per_sec(-3.0), zoom_px_per_sec(-1.0));
    }

    /// Hue in degrees (0 red, 120 green, 220 Traktor's blue) and saturation 0..1.
    fn hue_sat(c: Color32) -> (f32, f32) {
        let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        if mx - mn < 1.0 {
            return (0.0, 0.0);
        }
        let d = mx - mn;
        let h = if mx == r {
            60.0 * ((g - b) / d)
        } else if mx == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h.rem_euclid(360.0), d / mx)
    }
    fn hue(lo: f32, mid: f32, hi: f32) -> f32 {
        hue_sat(spectrum_color(lo, mid, hi)).0
    }
    /// Red family: red to a warm pink, never orange.
    fn reddish(h: f32) -> bool {
        h >= 335.0 || h <= 15.0
    }
    fn bluish(h: f32) -> bool {
        (195.0..=245.0).contains(&h)
    }
    /// Orange to yellow-green: hues Traktor's Spectrum mode shows only in passing.
    fn yellowish(h: f32) -> bool {
        (25.0..=95.0).contains(&h)
    }

    /// HV-020: the four colour modes; bass is darker and treble lighter in the three single-hue
    /// modes, Spectrum keeps its own colours, the setting round-trips through its index.
    #[test]
    fn colour_modes_are_distinct_and_light_means_treble() {
        let lum = |c: Color32| c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32;
        for m in [WaveMode::Ultraviolet, WaveMode::Infrared, WaveMode::XRay] {
            let bass = mode_color(m, 0.5, 0.05, 0.005);
            let treb = mode_color(m, 0.005, 0.03, 0.2);
            assert!(lum(treb) > lum(bass) + 300, "{m:?}: {bass:?} {treb:?}");
            assert_eq!(mode_color(m, 0.0, 0.0, 0.0), SPEC_SILENT);
        }
        let kick = (0.5, 0.05, 0.005);
        let cols: Vec<Color32> = WAVE_MODES.iter().map(|&m| mode_color(m, kick.0, kick.1, kick.2)).collect();
        for i in 0..4 {
            for j in 0..i {
                assert_ne!(cols[i], cols[j], "{:?} vs {:?}", WAVE_MODES[i], WAVE_MODES[j]);
            }
        }
        assert_eq!(cols[3], spectrum_color(kick.0, kick.1, kick.2));
        // ultraviolet is blue-violet, infrared red-orange
        let uv = mode_color(WaveMode::Ultraviolet, 0.1, 0.1, 0.1);
        assert!(uv.b() > uv.g() + 60, "{uv:?}");
        let ir = mode_color(WaveMode::Infrared, 0.1, 0.1, 0.1);
        assert!(ir.r() > ir.b() + 100, "{ir:?}");
        for (i, m) in WAVE_MODES.iter().enumerate() {
            assert_eq!(m.index() as usize, i);
            assert_eq!(WaveMode::from_index(i as u8), *m);
        }
        assert_eq!(WaveMode::from_index(9), WaveMode::Spectrum);
        assert_eq!(WaveMode::Spectrum.index(), 3, "ColorMode 3 is Spectrum");
        set_wave_mode_unsaved(WaveMode::XRay);
        assert_eq!(wave_color(0.5, 0.05, 0.005), mode_color(WaveMode::XRay, 0.5, 0.05, 0.005));
        set_wave_mode_unsaved(WaveMode::Spectrum);
    }

    /// HV-040: bass reads red and treble blue, as in the user's Traktor 3.11.1 (ColorMode 3,
    /// Spectrum). Band levels are those track.rs measures for these sounds (200 Hz / 2 kHz split).
    #[test]
    fn bass_is_red_and_treble_is_blue() {
        // kick, sub bass, a filtered saw bassline, a raw saw bass
        for (lo, mid, hi) in [(0.253, 0.085, 0.009), (0.682, 0.168, 0.017), (0.463, 0.290, 0.045), (0.504, 0.240, 0.080)] {
            let h = hue(lo, mid, hi);
            assert!(reddish(h), "bass {lo} {mid} {hi}: hue {h}");
            let c = spectrum_color(lo, mid, hi);
            assert!(c.r() > 200 && c.r() > c.g() + 100, "bass {c:?}");
        }
        // closed hat, open hat, clap, snare
        for (lo, mid, hi) in [(0.002, 0.015, 0.072), (0.008, 0.068, 0.315), (0.007, 0.037, 0.102), (0.043, 0.045, 0.080)] {
            let h = hue(lo, mid, hi);
            assert!(bluish(h), "treble {lo} {mid} {hi}: hue {h}");
            let c = spectrum_color(lo, mid, hi);
            assert!(c.b() > 200 && c.r() < 80, "treble {c:?}");
        }
        // mids alone (a pad) are green, mids + highs cyan
        assert!((100.0..=160.0).contains(&hue(0.1, 0.3, 0.02)), "pad {}", hue(0.1, 0.3, 0.02));
        assert!((160.0..=200.0).contains(&hue(0.02, 0.2, 0.06)), "cyan {}", hue(0.02, 0.2, 0.06));
    }

    /// From pure bass to pure treble the colour runs red, pink, purple, blue: never green, yellow
    /// or orange on the way.
    #[test]
    fn bass_to_treble_blends_through_pink_and_purple() {
        let mut seen_pink = false;
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            // a kick fading into a hat: hats are about 3.4 times quieter in the RMS
            let (lo, mid, hi) = (0.4 * (1.0 - t), 0.03, 0.4 / 3.4 * t);
            let (h, s) = hue_sat(spectrum_color(lo, mid, hi));
            assert!(h >= 195.0 || h <= 15.0, "step {i}: hue {h}");
            assert!(s > 0.4, "step {i}: saturation {s}");
            seen_pink |= (280.0..335.0).contains(&h);
        }
        assert!(seen_pink, "the middle of the blend is pink/purple");
        // kick + hat together is pink
        let h = hue(0.25, 0.08, 0.075);
        assert!((285.0..=345.0).contains(&h), "kick + hat {h}");
    }

    /// Bass against mids: the stronger takes the colour, so a bassline stays red and a pad green;
    /// orange and yellow only in a narrow band where the two are equal (the old additive mix made
    /// every bassline yellow).
    #[test]
    fn bass_and_mids_do_not_turn_yellow() {
        let mut yellow = 0;
        let n = 200;
        for i in 0..=n {
            // mid / bass ratio from 0 to 4, on a log scale
            let ratio = 10f32.powf(-2.0 + 2.6 * i as f32 / n as f32);
            let (lo, mid) = (0.4 / ratio.max(1.0), 0.4 * ratio.min(1.0));
            let (h, s) = hue_sat(spectrum_color(lo, mid, 0.01));
            if yellowish(h) && s > 0.3 {
                yellow += 1;
            }
            if ratio < 0.7 {
                assert!(reddish(h), "ratio {ratio}: hue {h}");
            }
            if ratio > 1.45 {
                assert!((95.0..=160.0).contains(&h), "ratio {ratio}: hue {h}");
            }
        }
        assert!(yellow * 100 / n < 12, "{yellow} of {n} steps orange or yellow");
    }

    /// The full mix of a track goes pale, but keeps a hue; silence is dark.
    #[test]
    fn silence_is_dark() {
        for c in [spectrum_color(0.0, 0.0, 0.0), spectrum_color(1e-6, 0.0, 0.0), spectrum_color(f32::NAN, 0.0, 0.0)] {
            assert_eq!(c, SPEC_SILENT);
            assert!(c.r() < 50 && c.g() < 50 && c.b() < 60 && c.b() > 0, "{c:?}");
        }
        let c = spectrum_color(0.3, 0.3, 0.1);
        assert!(c.r().max(c.g()).max(c.b()) >= 240, "{c:?}");
    }

    /// The whole chain: sounds analysed by track.rs come out in the right colour family.
    #[test]
    fn analysed_kick_is_red_and_hat_is_blue() {
        let sr = 44100u32;
        let n = sr as usize; // one second
        let mut seed = 99u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0
        };
        let mut kick = vec![0.0f32; n * 2];
        let mut hat = vec![0.0f32; n * 2];
        let (mut hp_prev, mut hp_out) = (0.0f32, 0.0f32);
        for i in 0..n {
            // a kick and an off-beat hat every half second
            let kt = (i % (n / 2)) as f32 / sr as f32;
            let f = 45.0 + 90.0 * (-kt * 30.0).exp();
            let k = (2.0 * std::f32::consts::PI * f * kt).sin() * (-kt * 7.0).exp() * 0.8;
            let x = noise();
            hp_out = 0.3 * (hp_out + x - hp_prev);
            hp_prev = x;
            let h = hp_out * (-kt * 30.0).exp() * 0.8;
            kick[i * 2] = k;
            kick[i * 2 + 1] = k;
            hat[i * 2] = h;
            hat[i * 2 + 1] = h;
        }
        let colour = |data: Vec<f32>| {
            let t = crate::track::analyse("t".into(), "a".into(), sr, data);
            let s = column(&t.wave, 0, t.wave.len() - 1);
            spectrum_color(s.lo, s.mid, s.hi)
        };
        let k = colour(kick);
        assert!(reddish(hue_sat(k).0), "kick {k:?}");
        let h = colour(hat);
        assert!(bluish(hue_sat(h).0), "hat {h:?}");
    }

    /// HV-070: brightness follows the level, 0.55 at silence up to 1.0 at the reference level.
    #[test]
    fn brightness_follows_level() {
        assert!((level_brightness(0.0) - 0.55).abs() < 1e-6);
        assert!((level_brightness(WAVE_LEVEL_REF) - 1.0).abs() < 1e-6);
        assert!((level_brightness(WAVE_LEVEL_REF * 0.5) - 0.775).abs() < 1e-6);
        assert_eq!(level_brightness(5.0), 1.0, "clamped above the reference");
        assert_eq!(level_brightness(-1.0), 0.55);
        let mut last = 0.0;
        for i in 0..=100 {
            let b = level_brightness(i as f32 * 0.005);
            assert!(b >= last);
            last = b;
        }
    }

    /// HV-070: one column per physical pixel, on the physical pixel grid.
    #[test]
    fn columns_are_physical_pixels() {
        assert_eq!(phys_columns(1700.0, 1.0), 1700);
        assert_eq!(phys_columns(1700.0, 1.5), 2550);
        assert_eq!(phys_columns(1841.0, 1.5), 2762); // 2761.5 rounds up
        assert_eq!(phys_columns(0.0, 1.5), 1);
        for ppp in [1.0f32, 1.5, 2.0] {
            for x in [0.0f32, 10.37, 1234.567] {
                let s = snap(x, ppp);
                assert!((s * ppp - (s * ppp).round()).abs() < 1e-3, "{x} at {ppp}: {s}");
                assert!((s - x).abs() <= 0.5 / ppp + 1e-4);
            }
        }
        // every drawn rectangle is a whole number of physical pixels wide and sits on the grid
        let s = Col { lo: 0.3, mid: 0.1, hi: 0.02, max: 0.6, min: -0.6, rms: 0.2 };
        for ppp in [1.0f32, 1.5] {
            let mut mesh = egui::Mesh::default();
            for k in 0..4 {
                draw_column(&mut mesh, snap(100.3, ppp) + k as f32 / ppp, 50.0, 40.0, &s, ppp);
            }
            assert_eq!(mesh.vertices.len(), 4 * 2 * 4, "envelope and core per column");
            for q in mesh.vertices.chunks(4) {
                let x0 = q.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min);
                let x1 = q.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max);
                assert!(((x1 - x0) * ppp - 1.0).abs() < 1e-3, "{ppp}: width {}", x1 - x0);
                assert!((x0 * ppp - (x0 * ppp).round()).abs() < 1e-3);
            }
        }
    }

    /// HV-019: each column of the scrolling waveform shows the same bins wherever the play
    /// position is, so the outline does not shimmer while it scrolls.
    #[test]
    fn columns_are_anchored_to_the_track() {
        let (frames, bins) = (44100 * 60, 44100 * 60 / WAVE_HOP + 1);
        let fpp: f64 = 246.3; // about 9.5 s across 1700 px
        for start in [1000.0f64, 1000.3 * 7.0, 123_456.78] {
            let shifted = start + fpp * 0.37; // the play position moved by a fraction of a pixel
            let k0 = (start / fpp).floor() as i64;
            for k in k0..k0 + 50 {
                // the bins depend on k alone, not on the play position
                let (b0, b1) = column_bins(k, fpp, frames, bins).unwrap();
                assert_eq!((b0, b1), (((k as f64 * fpp) as usize) / WAVE_HOP, (((k + 1) as f64 * fpp) as usize / WAVE_HOP).max(b0)));
                assert!(b0 <= b1 && b1 < bins);
                // the column's pixel moves with the position, its content does not
                let (x, xs) = (k as f64 * fpp - start, k as f64 * fpp - shifted);
                assert!((x - xs - fpp * 0.37).abs() < 1e-6);
            }
        }
        // neighbouring columns cover the track without gaps
        for k in 0..2000 {
            let (_, b1) = column_bins(k, fpp, frames, bins).unwrap();
            let (n0, _) = column_bins(k + 1, fpp, frames, bins).unwrap();
            assert!(n0 == b1 || n0 == b1 + 1, "column {k}: {b1} then {n0}");
        }
        assert_eq!(column_bins(-2, fpp, frames, bins), None);
        assert_eq!(column_bins((frames as f64 / fpp) as i64 + 2, fpp, frames, bins), None);
    }

    /// The audio callback publishes every 10.7 ms, the frames come every 16.7 ms: the drawn
    /// position moves the same amount each frame instead of one or two callbacks' worth.
    #[test]
    fn glide_moves_evenly_between_status_updates() {
        let rate = 44100.0 * 1.02; // frames per second
        let (cb, frame) = (512.0 / 48000.0, 1.0 / 60.0);
        let mut g = Glide::default();
        let (mut raw_steps, mut shown_steps) = (Vec::new(), Vec::new());
        let (mut last_raw, mut last_shown) = (0.0, 0.0);
        for i in 0..600 {
            let now = 1.0 + i as f64 * frame;
            // the newest status: the callbacks finished by now
            let raw = ((now - 1.0) / cb).floor() * cb * rate;
            let shown = glide(&mut g, raw, rate, now, None);
            if i > 60 {
                raw_steps.push(raw - last_raw);
                shown_steps.push(shown - last_shown);
                // never far from the true position
                assert!((shown - (now - 1.0) * rate).abs() < 0.03 * rate, "frame {i}");
            }
            (last_raw, last_shown) = (raw, shown);
        }
        let spread = |v: &[f64]| {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / v.len() as f64).sqrt()
        };
        let (sr, ss) = (spread(&raw_steps), spread(&shown_steps));
        assert!(ss < sr * 0.2, "raw steps vary by {sr:.1} frames, drawn steps by {ss:.1}");
        assert!(ss < 0.002 * rate, "drawn steps vary by {ss:.1} frames");
    }

    /// Jumps, stops and loops are drawn at once; a stalled position (track end) is not run past.
    #[test]
    fn glide_snaps_to_jumps_and_stops() {
        let rate = 44100.0;
        let mut g = Glide::default();
        let f = 1.0 / 60.0;
        let mut t = 0.0;
        let mut raw = 10_000.0;
        for _ in 0..30 {
            t += f;
            raw += rate * f;
            glide(&mut g, raw, rate, t, None);
        }
        // a seek
        t += f;
        assert_eq!(glide(&mut g, 500_000.0, rate, t, None), 500_000.0);
        // stopped
        t += f;
        assert_eq!(glide(&mut g, 500_100.0, 0.0, t, None), 500_100.0);
        // playing, then the position stops moving (track end): back on it within GLIDE_STALL
        let end = 600_000.0;
        let mut last = 0.0;
        for i in 0..40 {
            t += f;
            last = glide(&mut g, if i < 10 { end - (10 - i) as f64 * rate * f } else { end }, rate, t, None);
        }
        assert_eq!(last, end);
        // a loop: the glide wraps with it and never runs far past the loop end
        let (a, b) = (100_000.0, 100_000.0 + 0.5 * rate);
        let mut raw = a;
        let mut g = Glide::default();
        for _ in 0..200 {
            t += f;
            raw += rate * f;
            if raw >= b {
                raw -= b - a;
            }
            let s = glide(&mut g, raw, rate, t, Some((a, b)));
            assert!(s < b + 0.01 * rate && s > a - 0.05 * rate, "{s}");
        }
    }
}
