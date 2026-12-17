//! Shared Advanced Deck egui drawing primitives for Combine Crate and Combine DECKS.
//!
//! Keeps waveform playhead caps, grid markers, numbered cue flags, and the hover-revealed
//! right-edge `+ / = / -` zoom bar visually identical across both apps.

use combine_wave::{WaveColorMode, color_for_mode, peaks, sample_peak_window, time_to_x};
use egui::{Align2, Color32, FontId, Mesh, Painter, Rect, Response, Sense, Shape, Stroke, Ui, pos2, vec2};

/// DECKS signature orange-red playhead colour (`#e3423f`).
pub const DECK_PLAYHEAD: Color32 = Color32::from_rgb(0xe3, 0x42, 0x3f);

/// DECKS active loop highlight green (`#bdf164`).
pub const DECK_LOOP_GREEN: Color32 = Color32::from_rgb(0xbd, 0xf1, 0x64);

/// Interaction outcome from the hover-revealed `+ / = / -` waveform zoom column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomAction {
    None,
    In,
    Reset,
    Out,
}

/// Draw a filled triangle marker anchored at `(x, y)` (pointing up for bottom grid triangles or
/// down for top floating-cue caps).
pub fn draw_triangle(
    painter: &Painter,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    point_up: bool,
    color: Color32,
) {
    let pts = if point_up {
        vec![
            pos2(x - width * 0.5, y),
            pos2(x + width * 0.5, y),
            pos2(x, y - height),
        ]
    } else {
        vec![
            pos2(x - width * 0.5, y),
            pos2(x + width * 0.5, y),
            pos2(x, y + height),
        ]
    };
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draw a DECKS-style pentagonal hotcue / marker flag with an optional centered number label.
pub fn draw_cue_flag(
    painter: &Painter,
    x: f32,
    top: f32,
    width: f32,
    height: f32,
    color: Color32,
    label: &str,
    text_color: Color32,
) {
    let tip = (height * 0.4).min(width * 0.4);
    let pts = vec![
        pos2(x, top),
        pos2(x + width - tip, top),
        pos2(x + width, top + height * 0.5),
        pos2(x + width - tip, top + height),
        pos2(x, top + height),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    if !label.is_empty() {
        painter.text(
            pos2(x + (width - tip) * 0.5 + 0.5, top + height * 0.5 + 0.5),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(9.0),
            text_color,
        );
    }
}

/// Draw the 1.5 px vertical playhead line with its top pentagon cap and an optional clock/bar readout
/// positioned cleanly inside `rect` (flipping left near the right zoom column).
pub fn draw_playhead_needle(
    painter: &Painter,
    rect: Rect,
    x: f32,
    color: Color32,
    label: Option<(&str, Color32)>,
) {
    painter.vline(x, rect.y_range(), Stroke::new(1.5, color));
    painter.add(Shape::convex_polygon(
        vec![
            pos2(x - 3.5, rect.top()),
            pos2(x + 3.5, rect.top()),
            pos2(x + 3.5, rect.top() + 3.0),
            pos2(x, rect.top() + 6.5),
            pos2(x - 3.5, rect.top() + 3.0),
        ],
        color,
        Stroke::NONE,
    ));
    if let Some((text, text_color)) = label {
        let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(10.0), text_color);
        let lx = if x + 10.0 + galley.size().x <= rect.right() - 24.0 {
            x + 10.0
        } else {
            (x - 8.0 - galley.size().x).max(rect.left() + 4.0)
        };
        painter.galley(pos2(lx, rect.top() + 3.0), galley, text_color);
    }
}

/// Render and handle clicks on the hover-revealed right-edge `+ / = / -` waveform zoom column.
pub fn draw_zoom_controls(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl egui::AsIdSalt,
    reset_bg: Color32,
) -> ZoomAction {
    let painter = ui.painter().clone();
    let zoom_col = Rect::from_min_max(pos2(rect.right() - 18.0, rect.top()), rect.max);
    let base_id = ui.scope_id().with(id_salt);
    let h = (zoom_col.height() / 3.0).max(1.0);
    let hits: Vec<_> = (0..3)
        .map(|idx| {
            let r = Rect::from_min_size(
                pos2(zoom_col.left(), zoom_col.top() + idx as f32 * h),
                vec2(zoom_col.width(), h),
            );
            (idx, ui.interact(r, base_id.with(idx), Sense::click()))
        })
        .collect();

    let show = ui.rect_contains_pointer(rect) || hits.iter().any(|(_, resp)| resp.hovered());
    let mut action = ZoomAction::None;

    for (idx, resp) in hits {
        if resp.clicked() {
            action = match idx {
                0 => ZoomAction::In,
                1 => ZoomAction::Reset,
                _ => ZoomAction::Out,
            };
        }
        if !show {
            continue;
        }
        let cy = match idx {
            0 => rect.top() + 11.0,
            1 => rect.center().y,
            _ => rect.bottom() - 11.0,
        };
        let tip = match idx {
            0 => "Zoom in",
            1 => "Reset zoom (=)",
            _ => "Zoom out",
        };
        let resp = resp.on_hover_text(tip);
        if idx == 1 {
            painter.rect_filled(
                Rect::from_min_max(pos2(rect.right() - 14.0, cy - 7.5), pos2(rect.right(), cy + 7.5)),
                0.0,
                reset_bg,
            );
        }
        let gx = rect.right() - 7.0;
        let col = if resp.hovered() {
            Color32::WHITE
        } else {
            Color32::from_rgb(0xA0, 0xA0, 0xA0)
        };
        let stroke = Stroke::new(1.0, col);
        match idx {
            0 => {
                painter.line_segment([pos2(gx - 2.5, cy), pos2(gx + 2.5, cy)], stroke);
                painter.line_segment([pos2(gx, cy - 2.5), pos2(gx, cy + 2.5)], stroke);
            }
            1 => {
                painter.line_segment([pos2(gx - 2.5, cy - 1.0), pos2(gx + 2.5, cy - 1.0)], stroke);
                painter.line_segment([pos2(gx - 2.5, cy + 1.0), pos2(gx + 2.5, cy + 1.0)], stroke);
            }
            _ => {
                painter.line_segment([pos2(gx - 2.5, cy), pos2(gx + 2.5, cy)], stroke);
            }
        }
    }

    action
}

/// Cue or hotcue marker rendered on the overview stripe.
#[derive(Debug, Clone)]
pub struct OverviewCueMarker {
    /// Normalized track position in `0.0..=1.0`.
    pub norm_pos: f64,
    /// Marker color.
    pub color: Color32,
    /// Optional short label (e.g. `"1"`..`"8"`).
    pub label: Option<String>,
}

/// Beatgrid tempo-zone marker rendered as a white bottom triangle on the overview stripe.
#[derive(Debug, Clone, Copy)]
pub struct OverviewGridMarker {
    /// Normalized track position in `0.0..=1.0`.
    pub norm_pos: f64,
}

/// Active or stored loop range rendered on the overview stripe.
#[derive(Debug, Clone, Copy)]
pub struct OverviewLoopRange {
    /// Normalized loop-in position in `0.0..=1.0`.
    pub start_norm: f64,
    /// Normalized loop-out position in `0.0..=1.0`.
    pub end_norm: f64,
    /// Loop accent color (typically `DECK_LOOP_GREEN`).
    pub color: Color32,
    /// True when the loop is active (fills the bracket area).
    pub active: bool,
}

/// Configuration for `draw_overview_stripe`.
#[derive(Debug, Clone)]
pub struct OverviewOpts {
    /// Waveform color palette mode.
    pub color_mode: WaveColorMode,
    /// Total track duration in seconds (used for minute markers when `> 0.0`).
    pub duration_secs: f64,
    /// Current playhead normalized position in `0.0..=1.0`.
    pub playhead_norm: f64,
    /// Optional floating cue normalized position in `0.0..=1.0`.
    pub floating_cue_norm: Option<f64>,
    /// Optional zoomed-view window `(start_norm, end_norm)` box.
    pub visible_window: Option<(f64, f64)>,
    /// Optional loop bracket/fill overlay.
    pub loop_range: Option<OverviewLoopRange>,
    /// Dim the played region (`0..playhead_norm`).
    pub dim_played: bool,
    /// Draw 1-minute ticks along the top and bottom edges.
    pub show_minute_markers: bool,
    /// Stripe background color.
    pub background: Color32,
    /// Playhead needle color.
    pub playhead_color: Color32,
    /// Cue marker visibility: `0` = full flags, `1` = minimized flags, `2` = hidden.
    pub cue_visibility: u8,
    /// Grid marker visibility: `0` = full triangles, `1` = minimized, `2` = hidden.
    pub grid_visibility: u8,
}

impl Default for OverviewOpts {
    fn default() -> Self {
        Self {
            color_mode: WaveColorMode::Spectrum,
            duration_secs: 0.0,
            playhead_norm: 0.0,
            floating_cue_norm: None,
            visible_window: None,
            loop_range: None,
            dim_played: true,
            show_minute_markers: true,
            background: Color32::from_rgb(0x21, 0x21, 0x21),
            playhead_color: DECK_PLAYHEAD,
            cue_visibility: 0,
            grid_visibility: 0,
        }
    }
}

fn norm_to_x(rect: Rect, norm: f64) -> f32 {
    rect.left() + norm.clamp(0.0, 1.0) as f32 * rect.width()
}

/// Render the whole-track overview stripe with waveform peaks, played-region dimming,
/// minute markers, loop bracket/fill, grid triangles, cue ticks/flags, floating cue marker,
/// and playhead needle. Returns `Some(norm_pos)` in `0.0..=1.0` when clicked or dragged.
pub fn draw_overview_stripe(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl egui::AsIdSalt,
    wave: &[[f32; 6]],
    cues: &[OverviewCueMarker],
    grid_markers: &[OverviewGridMarker],
    opts: &OverviewOpts,
) -> Option<f64> {
    let resp = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, opts.background);

    let cols = (rect.width().floor() as usize).max(1);
    if !wave.is_empty() && rect.width() > 0.0 && rect.height() > 0.0 {
        let pks = peaks(wave, cols);
        let mid_y = rect.center().y;
        let half_h = (rect.height() * 0.5 - 1.0).max(1.0);
        let bins = wave.len();
        let mut mesh = Mesh::default();
        for (i, &(lo_pk, hi_pk)) in pks.iter().enumerate() {
            let b0 = i * bins / cols;
            let b1 = ((i + 1) * bins / cols).clamp(b0 + 1, bins);
            let slice = &wave[b0.min(bins - 1)..b1];
            let (mut lo_b, mut mid_b, mut hi_b) = (0.0f32, 0.0f32, 0.0f32);
            for c in slice {
                lo_b += c[0] * c[0];
                mid_b += c[1] * c[1];
                hi_b += c[2] * c[2];
            }
            let n = slice.len().max(1) as f32;
            let [r, g, b] = color_for_mode(
                opts.color_mode,
                (lo_b / n).sqrt(),
                (mid_b / n).sqrt(),
                (hi_b / n).sqrt(),
            );
            let top = mid_y - hi_pk.clamp(-1.0, 1.0) * half_h;
            let bot = (mid_y - lo_pk.clamp(-1.0, 1.0) * half_h).max(top + 1.0);
            let x = rect.left() + i as f32;
            mesh.add_colored_rect(
                Rect::from_min_max(pos2(x, top), pos2(x + 1.0, bot)),
                Color32::from_rgb(r, g, b),
            );
        }
        painter.add(Shape::mesh(mesh));
    }

    let head_x = norm_to_x(rect, opts.playhead_norm);
    if opts.dim_played && head_x > rect.left() {
        painter.rect_filled(
            Rect::from_min_max(rect.min, pos2(head_x, rect.bottom())),
            0.0,
            Color32::from_black_alpha(155),
        );
    }

    if opts.show_minute_markers && opts.duration_secs > 0.0 {
        let mins = (opts.duration_secs / 60.0).floor() as usize;
        let tick_stroke = Stroke::new(1.0, Color32::from_gray(165));
        for m in 1..=mins {
            let mx = norm_to_x(rect, (m as f64 * 60.0) / opts.duration_secs);
            painter.line_segment([pos2(mx, rect.top()), pos2(mx, rect.top() + 3.5)], tick_stroke);
            painter.line_segment(
                [pos2(mx, rect.bottom() - 3.5), pos2(mx, rect.bottom())],
                tick_stroke,
            );
        }
    }

    if let Some(lp) = opts.loop_range {
        if lp.end_norm > lp.start_norm {
            let lx0 = norm_to_x(rect, lp.start_norm);
            let lx1 = norm_to_x(rect, lp.end_norm).max(lx0 + 2.0);
            if lp.active {
                painter.rect_filled(
                    Rect::from_min_max(pos2(lx0, rect.top()), pos2(lx1, rect.bottom())),
                    0.0,
                    lp.color.gamma_multiply(0.28),
                );
            }
            let lc = if lp.active { lp.color } else { lp.color.gamma_multiply(0.6) };
            for xx in [lx0, lx1] {
                painter.vline(xx, rect.y_range(), Stroke::new(1.0, lc));
                draw_triangle(&painter, xx, rect.bottom(), 7.0, 6.0, true, lc);
            }
        }
    }

    if opts.grid_visibility < 2 {
        let (tw, th) = if opts.grid_visibility == 1 { (4.0, 3.0) } else { (6.0, 5.0) };
        for gm in grid_markers {
            draw_triangle(
                &painter,
                norm_to_x(rect, gm.norm_pos),
                rect.bottom(),
                tw,
                th,
                true,
                Color32::WHITE,
            );
        }
    }

    if opts.cue_visibility < 2 {
        let flag_text = Color32::from_rgb(0x10, 0x10, 0x10);
        for cue in cues {
            let cx = norm_to_x(rect, cue.norm_pos);
            painter.vline(cx, rect.y_range(), Stroke::new(1.2, cue.color));
            if opts.cue_visibility == 0 {
                let lbl = cue.label.as_deref().unwrap_or("");
                let fw = if lbl.is_empty() { 8.0 } else { 13.0 };
                draw_cue_flag(&painter, cx, rect.top(), fw, 10.0, cue.color, lbl, flag_text);
            } else {
                draw_cue_flag(&painter, cx, rect.top(), 5.0, 5.0, cue.color, "", flag_text);
            }
        }
    }

    if let Some((w0, w1)) = opts.visible_window {
        if w1 > w0 {
            let x0 = norm_to_x(rect, w0);
            let x1 = norm_to_x(rect, w1).max(x0 + (rect.width() * 0.008).max(2.0));
            painter.rect_stroke(
                Rect::from_min_max(pos2(x0, rect.top() + 1.0), pos2(x1, rect.bottom() - 1.0)),
                2.0,
                Stroke::new(1.0, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
    }

    if let Some(fc) = opts.floating_cue_norm {
        let fx = norm_to_x(rect, fc);
        painter.vline(fx, rect.y_range(), Stroke::new(1.5, Color32::WHITE));
        draw_triangle(&painter, fx, rect.top() + 1.0, 8.0, 5.0, false, Color32::WHITE);
    }

    draw_playhead_needle(&painter, rect, head_x, opts.playhead_color, None);

    if (resp.clicked() || resp.dragged()) && rect.width() > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            return Some(((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64);
        }
    }
    None
}

/// A single beat tick rendered by `draw_beatgrid_overlay`.
#[derive(Debug, Clone, Copy)]
pub struct BeatTick {
    /// Beat time in seconds.
    pub time_s: f64,
    /// True when this beat starts a bar (draws stronger line + downbeat serifs).
    pub is_bar: bool,
}

/// A tempo-zone / grid marker drawn as a white bottom triangle with an optional BPM readout.
#[derive(Debug, Clone, Copy)]
pub struct GridMarkerTick {
    /// Marker time in seconds.
    pub time_s: f64,
    /// Optional BPM value displayed next to the bottom triangle.
    pub bpm: Option<f64>,
}

/// Configuration for `draw_beatgrid_overlay`.
#[derive(Debug, Clone, Copy)]
pub struct BeatgridOverlayOpts {
    /// Visible window start time in seconds.
    pub start_s: f64,
    /// Visible window span in seconds.
    pub span_s: f64,
    /// Optional active tempo zone `(zone_start_s, zone_end_s)` for Grid Edit Contrast dimming.
    pub active_tempo_zone: Option<(f64, f64)>,
    /// Dimming opacity (`0..=255`) outside `active_tempo_zone`.
    pub contrast_alpha: u8,
    /// Beatgrid display style: `0` = Full, `1` = Dim + downbeat serifs, `2` = Ticks, `3` = Downbeat ticks only.
    pub grid_mode: u8,
    /// Draw white bottom triangles for `grid_markers`.
    pub show_markers: bool,
}

impl Default for BeatgridOverlayOpts {
    fn default() -> Self {
        Self {
            start_s: 0.0,
            span_s: 10.0,
            active_tempo_zone: None,
            contrast_alpha: 120,
            grid_mode: 1,
            show_markers: true,
        }
    }
}

/// Draw beatgrid lines, downbeat serifs, optional Grid Edit Contrast dimming outside the active
/// tempo zone, and white bottom grid-marker triangles over `rect`.
pub fn draw_beatgrid_overlay(
    painter: &Painter,
    rect: Rect,
    ticks: &[BeatTick],
    grid_markers: &[GridMarkerTick],
    opts: &BeatgridOverlayOpts,
) {
    if opts.span_s <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let p = painter.with_clip_rect(rect);

    if let Some((zs, ze)) = opts.active_tempo_zone {
        let dark = Color32::from_black_alpha(opts.contrast_alpha);
        let xs = time_to_x(zs, opts.start_s, opts.span_s, rect.left(), rect.width()).max(rect.left());
        let xe = time_to_x(ze, opts.start_s, opts.span_s, rect.left(), rect.width()).min(rect.right());
        if xs > rect.left() {
            p.rect_filled(Rect::from_min_max(rect.min, pos2(xs, rect.bottom())), 0.0, dark);
        }
        if xe < rect.right() {
            p.rect_filled(Rect::from_min_max(pos2(xe, rect.top()), rect.max), 0.0, dark);
        }
    }

    for tick in ticks {
        let x = time_to_x(tick.time_s, opts.start_s, opts.span_s, rect.left(), rect.width());
        if x < rect.left() - 2.0 || x > rect.right() + 2.0 {
            continue;
        }
        match opts.grid_mode {
            0 => {
                let c = Color32::from_gray(if tick.is_bar { 170 } else { 110 });
                p.vline(x, rect.y_range(), Stroke::new(1.0, c));
            }
            1 => {
                let c = Color32::from_gray(if tick.is_bar { 110 } else { 50 });
                p.vline(x, rect.y_range(), Stroke::new(1.0, c));
                if tick.is_bar {
                    let serif = Stroke::new(1.0, c);
                    for y in [rect.top() + 0.5, rect.bottom() - 0.5] {
                        p.line_segment([pos2(x - 2.0, y), pos2(x + 3.0, y)], serif);
                    }
                }
            }
            2 => {
                let len = if tick.is_bar { 8.0 } else { 4.0 };
                let s = Stroke::new(1.0, Color32::from_gray(130));
                p.line_segment([pos2(x, rect.top()), pos2(x, rect.top() + len)], s);
                p.line_segment([pos2(x, rect.bottom() - len), pos2(x, rect.bottom())], s);
            }
            _ => {
                if tick.is_bar {
                    p.line_segment(
                        [pos2(x, rect.top()), pos2(x, rect.top() + 5.0)],
                        Stroke::new(1.0, Color32::from_gray(110)),
                    );
                }
            }
        }
    }

    if opts.show_markers {
        for gm in grid_markers {
            let x = time_to_x(gm.time_s, opts.start_s, opts.span_s, rect.left(), rect.width());
            if x >= rect.left() - 12.0 && x <= rect.right() + 12.0 {
                draw_triangle(&p, x, rect.bottom(), 10.0, 9.0, true, Color32::WHITE);
                if let Some(bpm) = gm.bpm {
                    p.text(
                        pos2(x + 6.0, rect.bottom() - 12.0),
                        Align2::LEFT_BOTTOM,
                        format!("{bpm:.2}"),
                        FontId::proportional(9.5),
                        Color32::from_white_alpha(190),
                    );
                }
            }
        }
    }
}

/// One stem lane row rendered inside `draw_spectrum_waveform` when stem lanes are provided.
#[derive(Debug, Clone, Copy)]
pub struct StemWaveLane<'a> {
    /// Display name (e.g. `"Vocals"`, `"Drums"`, `"Bass"`, `"Other"`).
    pub name: &'a str,
    /// Accent color for this stem lane.
    pub color: Color32,
    /// Audible level in `0.0..=1.0` (`0.0` dims to muted grey).
    pub level: f32,
    /// Peak envelope amplitude samples (`0.0..=1.0`).
    pub envelope: &'a [f32],
    /// Audio frames per envelope sample.
    pub hop_frames: usize,
    /// Stem sample rate in Hz.
    pub sample_rate: u32,
}

/// Rendering options for `draw_spectrum_waveform`.
#[derive(Debug, Clone, Copy)]
pub struct SpectrumWaveOpts<'a> {
    /// Visible window start time in seconds.
    pub start_s: f64,
    /// Visible window duration in seconds.
    pub span_s: f64,
    /// Track sample rate in Hz.
    pub sample_rate: u32,
    /// Waveform color mode (`Spectrum`, `Ultraviolet`, `Infrared`, `XRay`, `Monochrome`).
    pub color_mode: WaveColorMode,
    /// Optional interleaved PCM (`(samples, channels)`) for sub-bin zoom peaks.
    pub pcm: Option<(&'a [f32], usize)>,
    /// Optional stacked stem lanes; when `Some` and non-empty, renders multi-lane stems.
    pub stem_lanes: Option<&'a [StemWaveLane<'a>]>,
    /// Draw a subtle center hairline in single-track mode.
    pub show_center_line: bool,
}

/// Render a track-time-locked scrolling zoomed waveform (or stacked multi-lane stem rows) into `rect`.
pub fn draw_spectrum_waveform(
    painter: &Painter,
    rect: Rect,
    wave: &[[f32; 6]],
    opts: &SpectrumWaveOpts<'_>,
) {
    if opts.span_s <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let p = painter.with_clip_rect(rect);
    let dt = opts.span_s / rect.width().max(1.0) as f64;
    let k0 = (opts.start_s / dt).floor() as i64;
    let k1 = ((opts.start_s + opts.span_s) / dt).ceil() as i64;

    if let Some(lanes) = opts.stem_lanes.filter(|l| !l.is_empty()) {
        draw_stem_lanes(&p, rect, lanes, opts.start_s, opts.span_s, dt, k0, k1);
        return;
    }

    if opts.show_center_line {
        p.hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, Color32::from_white_alpha(20)),
        );
    }
    if wave.is_empty() || opts.sample_rate == 0 {
        return;
    }

    let col_s = combine_wave::WAVE_HOP as f64 / opts.sample_rate as f64;
    let mid = rect.center().y;
    let half = (rect.height() * 0.5 - 4.0).max(1.0) * 0.92;
    let mut mesh = Mesh::default();

    for k in k0..=k1 {
        let t0 = k as f64 * dt;
        let t1 = t0 + dt;
        if t1 <= 0.0 {
            continue;
        }
        let i0 = (t0.max(0.0) / col_s).floor() as usize;
        if i0 >= wave.len() {
            continue;
        }
        let i1 = ((t1.max(0.0) / col_s).ceil() as usize)
            .max(i0 + 1)
            .min(wave.len());
        let slice = &wave[i0..i1];
        let (mut hi, mut lo, mut lo_b, mut mid_b, mut hi_b) = (f32::MIN, f32::MAX, 0.0f32, 0.0f32, 0.0f32);
        for c in slice {
            lo_b += c[0] * c[0];
            mid_b += c[1] * c[1];
            hi_b += c[2] * c[2];
            hi = hi.max(c[3]);
            lo = lo.min(c[4]);
        }
        let n = slice.len().max(1) as f32;
        if dt < col_s {
            if let Some((pcm, ch)) = opts.pcm {
                let (slo, shi) = sample_peak_window(pcm, ch, opts.sample_rate, t0, t1);
                if slo < shi || slo != 0.0 || shi != 0.0 {
                    lo = slo;
                    hi = shi;
                }
            }
        }
        let [r, g, b] = color_for_mode(
            opts.color_mode,
            (lo_b / n).sqrt(),
            (mid_b / n).sqrt(),
            (hi_b / n).sqrt(),
        );
        let x0 = time_to_x(t0, opts.start_s, opts.span_s, rect.left(), rect.width());
        let x1 = time_to_x(t1, opts.start_s, opts.span_s, rect.left(), rect.width()).max(x0 + 1.0);
        let y_top = mid - hi.clamp(-1.0, 1.0) * half;
        let y_bot = (mid - lo.clamp(-1.0, 1.0) * half).max(y_top + 1.0);
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(x0, y_top), pos2(x1, y_bot)),
            Color32::from_rgb(r, g, b),
        );
    }
    p.add(Shape::mesh(mesh));
}

#[allow(clippy::too_many_arguments)]
fn draw_stem_lanes(
    painter: &Painter,
    rect: Rect,
    lanes: &[StemWaveLane<'_>],
    start_s: f64,
    span_s: f64,
    dt: f64,
    k0: i64,
    k1: i64,
) {
    let row_h = rect.height() / lanes.len() as f32;
    let mut mesh = Mesh::default();
    let divider_col = Color32::from_rgb(0x30, 0x33, 0x3C);

    for (idx, lane) in lanes.iter().enumerate() {
        let lane_rect = Rect::from_min_size(
            pos2(rect.left(), rect.top() + idx as f32 * row_h),
            vec2(rect.width(), row_h),
        );
        let mid = lane_rect.center().y;
        let half = (row_h * 0.5 - 2.0).max(1.0);
        let lv = lane.level.clamp(0.0, 1.0);
        let col = if lv <= 0.0 {
            Color32::from_rgb(0x3A, 0x3A, 0x3A)
        } else {
            lane.color.gamma_multiply(0.35 + 0.65 * lv)
        };

        if lane.sample_rate > 0 && lane.hop_frames > 0 && !lane.envelope.is_empty() {
            let col_s = lane.hop_frames as f64 / lane.sample_rate as f64;
            for k in k0..=k1 {
                let t0 = k as f64 * dt;
                let t1 = t0 + dt;
                if t1 <= 0.0 {
                    continue;
                }
                let i0 = (t0.max(0.0) / col_s).floor() as usize;
                if i0 >= lane.envelope.len() {
                    continue;
                }
                let i1 = ((t1.max(0.0) / col_s).ceil() as usize)
                    .max(i0 + 1)
                    .min(lane.envelope.len());
                let pk = lane.envelope[i0..i1]
                    .iter()
                    .copied()
                    .fold(0.0f32, f32::max);
                let amp = (pk.clamp(0.0, 1.0) * half).max(0.5);
                let x0 = time_to_x(t0, start_s, span_s, rect.left(), rect.width());
                let x1 = time_to_x(t1, start_s, span_s, rect.left(), rect.width()).max(x0 + 1.0);
                mesh.add_colored_rect(
                    Rect::from_min_max(pos2(x0, mid - amp), pos2(x1, mid + amp)),
                    col,
                );
            }
        }

        if idx > 0 {
            painter.hline(rect.x_range(), lane_rect.top(), Stroke::new(1.0, divider_col));
        }
    }
    painter.add(Shape::mesh(mesh));

    for (idx, lane) in lanes.iter().enumerate() {
        let top = rect.top() + idx as f32 * row_h;
        if !lane.name.is_empty() {
            painter.text(
                pos2(rect.left() + 6.0, top + 2.0),
                Align2::LEFT_TOP,
                lane.name,
                FontId::proportional(9.5),
                lane.color,
            );
        }
    }
}

/// Descriptor for one hotcue slot in `draw_hotcue_pad_bar`.
#[derive(Debug, Clone)]
pub struct HotcueSlot {
    /// Fill color when `exists` is true.
    pub color: Color32,
    /// Optional label displayed next to the 1-based slot number.
    pub label: String,
    /// True if a cue or loop is stored in this slot.
    pub exists: bool,
    /// True if this slot stores a loop cue.
    pub is_loop: bool,
}

/// Interaction outcome from `draw_hotcue_pad_bar`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotcueAction {
    None,
    Trigger(usize),
    Release(usize),
    Delete(usize),
    Store(usize),
}

fn press_edges(ui: &Ui, resp: &Response) -> (bool, bool) {
    let down = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let id = resp.id.with("held");
    let was = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if down != was {
        ui.data_mut(|d| d.insert_temp(id, down));
    }
    (down && !was, !down && was)
}

/// Render an 8-cell (or `slots.len()`-cell) DECKS-style hotcue pad bar and return any interaction.
///
/// - Pressing an occupied slot emits `HotcueAction::Trigger(idx)` and releasing emits
///   `HotcueAction::Release(idx)`.
/// - Pressing an empty slot emits `HotcueAction::Store(idx)`.
/// - Right-clicking or Shift-clicking an occupied slot emits `HotcueAction::Delete(idx)`.
pub fn draw_hotcue_pad_bar(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    slots: &[HotcueSlot],
    selected_slot: Option<usize>,
    width: f32,
    height: f32,
) -> HotcueAction {
    if slots.is_empty() {
        return HotcueAction::None;
    }
    let gap = 2.0;
    let n = slots.len();
    let cell_w = ((width - gap * (n.saturating_sub(1) as f32)) / n as f32).max(16.0);
    let cell_h = height.max(12.0);
    let base_id = ui.scope_id().with(id_salt);
    let shift_held = ui.input(|i| i.modifiers.shift);
    let mut action = HotcueAction::None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (idx, slot) in slots.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(cell_w, cell_h), Sense::hover());
            let resp = ui.interact(r, base_id.with(idx), Sense::click_and_drag());
            let painter = ui.painter();

            if slot.exists {
                let dark_text = Color32::from_rgb(0x10, 0x12, 0x16);
                painter.rect_filled(r, 2.0, slot.color);
                painter.text(
                    r.left_center() + vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{}", idx + 1),
                    FontId::proportional(11.0),
                    dark_text,
                );
                if !slot.label.is_empty() {
                    let right_pad = if slot.is_loop { 14.0 } else { 4.0 };
                    let text_clip = Rect::from_min_max(
                        pos2((r.left() + 18.0).min(r.right()), r.top()),
                        pos2((r.right() - right_pad).max(r.left() + 18.0), r.bottom()),
                    );
                    painter.with_clip_rect(text_clip).text(
                        pos2(r.left() + 18.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &slot.label,
                        FontId::proportional(10.5),
                        dark_text,
                    );
                }
                if slot.is_loop {
                    painter.text(
                        r.right_center() - vec2(4.0, 0.0),
                        Align2::RIGHT_CENTER,
                        "\u{27F3}",
                        FontId::proportional(9.5),
                        dark_text,
                    );
                }
            } else {
                painter.rect_filled(r, 2.0, Color32::from_rgb(0x20, 0x23, 0x2A));
                painter.text(
                    r.left_center() + vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{}", idx + 1),
                    FontId::proportional(11.0),
                    Color32::from_rgb(0x88, 0x8D, 0x96),
                );
            }

            if selected_slot == Some(idx) {
                painter.rect_stroke(
                    r,
                    2.0,
                    Stroke::new(1.0, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }

            let (pressed, released) = press_edges(ui, &resp);
            if slot.exists && (resp.secondary_clicked() || (pressed && shift_held)) {
                action = HotcueAction::Delete(idx);
            } else if pressed {
                action = if slot.exists {
                    HotcueAction::Trigger(idx)
                } else {
                    HotcueAction::Store(idx)
                };
            } else if released && slot.exists && action == HotcueAction::None {
                action = HotcueAction::Release(idx);
            }
        }
    });

    action
}

/// Reference RMS level considered full waveform brightness.
pub const WAVE_LEVEL_REF: f32 = 0.30;

/// Vertical gain factor applied to clamped `[-1, 1]` peak envelopes in zoomed waveforms.
pub const WAVE_GAIN: f32 = 0.92;

/// Waveform colour palettes shared across DECKS and Combine Crate, including 3-Band CDJ mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckWaveColorMode {
    Spectrum,
    Ultraviolet,
    Infrared,
    XRay,
    Monochrome,
    ThreeBand,
}

impl From<WaveColorMode> for DeckWaveColorMode {
    fn from(m: WaveColorMode) -> Self {
        match m {
            WaveColorMode::Spectrum => Self::Spectrum,
            WaveColorMode::Ultraviolet => Self::Ultraviolet,
            WaveColorMode::Infrared => Self::Infrared,
            WaveColorMode::XRay => Self::XRay,
            WaveColorMode::Monochrome => Self::Monochrome,
        }
    }
}

/// CDJ-style 3-Band waveform colour (`#0054D8` lows, `#B46400` mids, `#F2E8D0` highs on black).
pub fn three_band_color(lo: f32, mid: f32, hi: f32) -> Color32 {
    const LOW: [f32; 3] = [0x00 as f32, 0x54 as f32, 0xD8 as f32];
    const MID: [f32; 3] = [0xB4 as f32, 0x64 as f32, 0x00 as f32];
    const HIGH: [f32; 3] = [0xF2 as f32, 0xE8 as f32, 0xD0 as f32];
    let (a, b, c) = (lo.max(0.0), mid.max(0.0), (hi * 3.4).max(0.0));
    let m = a.max(b).max(c);
    if !(m > 1e-4) {
        return Color32::BLACK;
    }
    let (wa, wb, wc) = (a / m, b / m, c / m);
    let wsum = (wa + wb + wc).max(1e-6);
    let ch = |i: usize| ((wa * LOW[i] + wb * MID[i] + wc * HIGH[i]) / wsum).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(ch(0), ch(1), ch(2))
}

/// Compute waveform RGB colour for a given [`DeckWaveColorMode`] and low/mid/high band energy.
pub fn color_for_deck_mode(mode: DeckWaveColorMode, lo: f32, mid: f32, hi: f32) -> Color32 {
    let rgb = |m: WaveColorMode| {
        let [r, g, b] = color_for_mode(m, lo, mid, hi);
        Color32::from_rgb(r, g, b)
    };
    match mode {
        DeckWaveColorMode::ThreeBand => three_band_color(lo, mid, hi),
        DeckWaveColorMode::Spectrum => rgb(WaveColorMode::Spectrum),
        DeckWaveColorMode::Ultraviolet => rgb(WaveColorMode::Ultraviolet),
        DeckWaveColorMode::Infrared => rgb(WaveColorMode::Infrared),
        DeckWaveColorMode::XRay => rgb(WaveColorMode::XRay),
        DeckWaveColorMode::Monochrome => rgb(WaveColorMode::Monochrome),
    }
}

/// Brightness multiplier `0.55 ..= 1.0` from RMS amplitude against [`WAVE_LEVEL_REF`].
#[inline]
pub fn wave_level_brightness(rms: f32) -> f32 {
    0.55 + 0.45 * (rms / WAVE_LEVEL_REF).clamp(0.0, 1.0)
}

/// Aggregated band energy, sample extremes, and RMS amplitude for one physical waveform column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveColumnSample {
    pub lo: f32,
    pub mid: f32,
    pub hi: f32,
    pub max: f32,
    pub min: f32,
    pub rms: f32,
}

/// Combine waveform bins `b0..=b1` into extremes of samples and RMS averages of frequency bands.
pub fn aggregate_wave_column(wave: &[[f32; 6]], b0: usize, b1: usize) -> WaveColumnSample {
    if wave.is_empty() {
        return WaveColumnSample {
            lo: 0.0,
            mid: 0.0,
            hi: 0.0,
            max: 0.0,
            min: 0.0,
            rms: 0.0,
        };
    }
    let last = wave.len() - 1;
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
    WaveColumnSample {
        lo: (lo / n).sqrt(),
        mid: (mid / n).sqrt(),
        hi: (hi / n).sqrt(),
        max: mx,
        min: mn,
        rms: (rms / n).sqrt(),
    }
}

#[inline]
fn scale_rgb(c: Color32, f: f32) -> [u8; 3] {
    let m = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
    [m(c.r()), m(c.g()), m(c.b())]
}

#[inline]
fn snap_px(v: f32, ppp: f32) -> f32 {
    (v * ppp).round() / ppp
}

/// Core -> RMS -> Edge RGBA stops for depth-shaded waveform columns using a custom colouriser.
pub fn depth_color_stops_with(
    s: WaveColumnSample,
    color_fn: impl Fn(f32, f32, f32) -> Color32,
) -> [[u8; 4]; 3] {
    let b = wave_level_brightness(s.rms);
    let core = color_fn(s.lo * 1.6, s.mid, s.hi * 0.6);
    let own = color_fn(s.lo, s.mid, s.hi);
    let edge = color_fn(s.lo * 0.45, s.mid * 1.1, s.hi * 1.9);
    let with = |c: Color32, f: f32, a: u8| {
        let [r, g, bl] = scale_rgb(c, f);
        [r, g, bl, a]
    };
    [with(core, b * 1.25, 255), with(own, b * 0.9, 255), with(edge, b * 0.45, 224)]
}

/// Core -> RMS -> Edge RGBA stops using a built-in [`DeckWaveColorMode`].
pub fn depth_color_stops(s: WaveColumnSample, mode: DeckWaveColorMode) -> [[u8; 4]; 3] {
    depth_color_stops_with(s, |lo, mid, hi| color_for_deck_mode(mode, lo, mid, hi))
}

fn push_vertical_gradient_rect(
    mesh: &mut Mesh,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    c0: [u8; 4],
    c1: [u8; 4],
) {
    if y1 - y0 <= 0.0 {
        return;
    }
    let to_col = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let i = mesh.vertices.len() as u32;
    for (x, y, col) in [(x0, y0, c0), (x1, y0, c0), (x1, y1, c1), (x0, y1, c1)] {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(x, y),
            uv: egui::epaint::WHITE_UV,
            color: to_col(col),
        });
    }
    mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
}

/// Append one physical-pixel zoomed waveform column (two-tone crisp or depth-gradient shaded) into `mesh`.
#[allow(clippy::too_many_arguments)]
pub fn draw_wave_column_with(
    mesh: &mut Mesh,
    x: f32,
    col_w: f32,
    cy: f32,
    hh: f32,
    s: WaveColumnSample,
    ppp: f32,
    fitted_depth: bool,
    color_fn: impl Fn(f32, f32, f32) -> Color32,
) {
    let raw_top = cy - s.max.clamp(-1.0, 1.0) * hh * WAVE_GAIN;
    let raw_bot = cy - s.min.clamp(-1.0, 1.0) * hh * WAVE_GAIN;
    let (lo_y, hi_y) = (raw_top.min(raw_bot), raw_top.max(raw_bot));
    let (span_t, span_b) = if hi_y - lo_y < 1.0 {
        (cy - 0.5, cy + 0.5)
    } else {
        (lo_y, hi_y)
    };
    let top = snap_px(span_t, ppp);
    let bottom = snap_px(span_b, ppp).max(top + 1.0 / ppp);

    if fitted_depth {
        let [c0, c1, c2] = depth_color_stops_with(s, &color_fn);
        let rh = (s.rms * hh).max(0.0);
        let mix = |a: [u8; 4], b: [u8; 4], t: f32| -> [u8; 4] {
            let t = t.clamp(0.0, 1.0);
            std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
        };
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
            let inner = if (top <= cy) == (bottom >= cy) {
                0.0
            } else {
                (if sign < 0.0 { bottom } else { top } - cy)
                    .abs()
                    .min(reach)
            };
            let knee = rh.clamp(inner, reach);
            for (d0, d1) in [(inner, knee), (knee, reach)] {
                if d1 - d0 <= 0.0 {
                    continue;
                }
                let (y0, y1) = (cy + sign * d0, cy + sign * d1);
                let (ya, yb, ca, cb) = if y0 <= y1 {
                    (y0, y1, at(d0, reach), at(d1, reach))
                } else {
                    (y1, y0, at(d1, reach), at(d0, reach))
                };
                push_vertical_gradient_rect(mesh, x, x + col_w, ya.max(top), yb.min(bottom), ca, cb);
            }
        }
        return;
    }

    let col = color_fn(s.lo, s.mid, s.hi);
    let b = wave_level_brightness(s.rms);
    let [r, g, bl] = scale_rgb(col, b * 0.7);
    mesh.add_colored_rect(
        Rect::from_min_max(pos2(x, top), pos2(x + col_w, bottom)),
        Color32::from_rgba_unmultiplied(r, g, bl, 224),
    );
    let rh = s.rms * hh;
    let (c0, c1) = (
        snap_px((cy - rh).max(top), ppp),
        snap_px((cy + rh).min(bottom), ppp),
    );
    if c1 - c0 >= 1.0 / ppp {
        let [r, g, bl] = scale_rgb(col, b * 1.15);
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(x, c0), pos2(x + col_w, c1)),
            Color32::from_rgb(r, g, bl),
        );
    }
}

/// Convenience wrapper for [`draw_wave_column_with`] using a [`DeckWaveColorMode`].
#[allow(clippy::too_many_arguments)]
pub fn draw_wave_column(
    mesh: &mut Mesh,
    x: f32,
    col_w: f32,
    cy: f32,
    hh: f32,
    s: WaveColumnSample,
    ppp: f32,
    fitted_depth: bool,
    mode: DeckWaveColorMode,
) {
    draw_wave_column_with(mesh, x, col_w, cy, hh, s, ppp, fitted_depth, |lo, mid, hi| {
        color_for_deck_mode(mode, lo, mid, hi)
    });
}

/// Trim in/out and fade-in/fade-out markers rendered inside Crate's Super-Editor or preview waveforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimRange {
    pub in_s: f64,
    pub out_s: f64,
    pub fade_in_s: Option<f64>,
    pub fade_out_s: Option<f64>,
}

/// Shade trimmed regions outside `trim.in_s..trim.out_s` and draw In/Out bracket markers + fade ramps.
pub fn draw_trim_markers(
    painter: &Painter,
    rect: Rect,
    trim: TrimRange,
    start_s: f64,
    span_s: f64,
) {
    let span_s = span_s.max(0.001);
    let shade = Color32::from_black_alpha(150);
    let bracket_col = Color32::from_rgb(0xFF, 0xB8, 0x38);
    let fade_col = Color32::from_rgba_unmultiplied(0xFF, 0xB8, 0x38, 175);

    let x_in = time_to_x(trim.in_s, start_s, span_s, rect.left(), rect.width());
    let x_out = time_to_x(trim.out_s, start_s, span_s, rect.left(), rect.width());

    if x_in > rect.left() {
        let xr = x_in.min(rect.right());
        painter.rect_filled(Rect::from_min_max(rect.min, pos2(xr, rect.bottom())), 0.0, shade);
    }
    if x_out < rect.right() {
        let xl = x_out.max(rect.left());
        painter.rect_filled(Rect::from_min_max(pos2(xl, rect.top()), rect.max), 0.0, shade);
    }
    if x_in >= rect.left() - 6.0 && x_in <= rect.right() + 6.0 {
        painter.line_segment([pos2(x_in, rect.top()), pos2(x_in, rect.bottom())], Stroke::new(1.5, bracket_col));
        painter.line_segment([pos2(x_in, rect.top() + 1.0), pos2(x_in + 6.0, rect.top() + 1.0)], Stroke::new(2.0, bracket_col));
        painter.line_segment([pos2(x_in, rect.bottom() - 1.0), pos2(x_in + 6.0, rect.bottom() - 1.0)], Stroke::new(2.0, bracket_col));
        if let Some(fi) = trim.fade_in_s.filter(|&f| f > 0.0) {
            let xf = time_to_x(trim.in_s + fi, start_s, span_s, rect.left(), rect.width()).clamp(rect.left(), rect.right());
            painter.line_segment([pos2(x_in, rect.bottom()), pos2(xf, rect.top())], Stroke::new(1.2, fade_col));
        }
    }
    if x_out >= rect.left() - 6.0 && x_out <= rect.right() + 6.0 {
        painter.line_segment([pos2(x_out, rect.top()), pos2(x_out, rect.bottom())], Stroke::new(1.5, bracket_col));
        painter.line_segment([pos2(x_out - 6.0, rect.top() + 1.0), pos2(x_out, rect.top() + 1.0)], Stroke::new(2.0, bracket_col));
        painter.line_segment([pos2(x_out - 6.0, rect.bottom() - 1.0), pos2(x_out, rect.bottom() - 1.0)], Stroke::new(2.0, bracket_col));
        if let Some(fo) = trim.fade_out_s.filter(|&f| f > 0.0) {
            let xf = time_to_x(trim.out_s - fo, start_s, span_s, rect.left(), rect.width()).clamp(rect.left(), rect.right());
            painter.line_segment([pos2(xf, rect.top()), pos2(x_out, rect.bottom())], Stroke::new(1.2, fade_col));
        }
    }
}

/// Draw a stored cue or loop marker (vertical bar, optional loop top rail, and pentagon flag).
#[allow(clippy::too_many_arguments)]
pub fn draw_stored_cue_marker(
    painter: &Painter,
    rect: Rect,
    x: f32,
    loop_end_x: Option<f32>,
    label: &str,
    color: Color32,
    text_color: Color32,
) {
    if x < rect.left() - 20.0 || x > rect.right() + 20.0 {
        return;
    }
    painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, color));
    if let Some(x1) = loop_end_x {
        painter.line_segment(
            [pos2(x, rect.top() + 1.0), pos2(x1, rect.top() + 1.0)],
            Stroke::new(2.0, color),
        );
    }
    let width = if label.is_empty() { 10.0 } else { 16.0 };
    draw_cue_flag(painter, x, rect.top() + 1.0, width, 12.0, color, label, text_color);
}

/// Draw the white floating Cue marker + top down-triangle and optional green Flux playhead.
pub fn draw_floating_cue_and_flux(
    painter: &Painter,
    rect: Rect,
    cue_x: f32,
    flux_x: Option<f32>,
    flux_color: Color32,
) {
    if cue_x >= rect.left() - 6.0 && cue_x <= rect.right() + 6.0 {
        painter.line_segment([pos2(cue_x, rect.top()), pos2(cue_x, rect.bottom())], Stroke::new(1.0, Color32::WHITE));
        draw_triangle(painter, cue_x, rect.top() + 1.0, 9.0, 7.0, false, Color32::WHITE);
    }
    if let Some(fx) = flux_x {
        painter.line_segment([pos2(fx, rect.top()), pos2(fx, rect.bottom())], Stroke::new(1.0, flux_color));
    }
}

/// Draw an overview/zoom loop span with shaded active body and bottom up-pointing triangles.
pub fn draw_loop_span_overlay(
    painter: &Painter,
    rect: Rect,
    x0: f32,
    x1: f32,
    active: bool,
    loop_color: Color32,
    tri_size: f32,
) {
    let x1 = x1.max(x0 + 2.0);
    if active {
        painter.rect_filled(
            Rect::from_min_max(pos2(x0, rect.top()), pos2(x1, rect.bottom())),
            0.0,
            Color32::from_rgba_unmultiplied(0xbd, 0xf1, 0x64, 60),
        );
    }
    let lc = if active { loop_color } else { loop_color.gamma_multiply(0.6) };
    for xx in [x0, x1] {
        painter.line_segment([pos2(xx, rect.top()), pos2(xx, rect.bottom())], Stroke::new(1.0, lc));
        draw_triangle(painter, xx, rect.bottom(), tri_size, tri_size, true, lc);
    }
}

/// Draw played-region dimming left of `played_x` and optional additive Track End Warning flash.
pub fn draw_played_and_end_warning_overlay(
    painter: &Painter,
    rect: Rect,
    played_x: f32,
    warn_active: bool,
    force_full_warn: bool,
    warn_color: Color32,
) {
    painter.rect_filled(
        Rect::from_min_max(rect.min, pos2(played_x, rect.bottom())),
        0.0,
        Color32::from_black_alpha(175),
    );
    if warn_active {
        let xw = if force_full_warn { rect.right() } else { played_x };
        painter.rect_filled(
            Rect::from_min_max(rect.min, pos2(xw, rect.bottom())),
            0.0,
            warn_color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    fn synthetic_wave(len: usize) -> Vec<[f32; 6]> {
        (0..len)
            .map(|i| {
                let p = (i as f32 / len.max(1) as f32).sin().abs().max(0.2);
                [0.4 * p, 0.3 * p, 0.2 * p, 0.8 * p, -0.75 * p, 0.35 * p]
            })
            .collect()
    }

    fn click_input(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> RawInput {
        RawInput {
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn deck_ui_constants_and_zoom_enum() {
        assert_eq!(DECK_PLAYHEAD, Color32::from_rgb(0xe3, 0x42, 0x3f));
        assert_eq!(DECK_LOOP_GREEN, Color32::from_rgb(0xbd, 0xf1, 0x64));
        assert_ne!(ZoomAction::In, ZoomAction::Out);
    }

    #[test]
    fn painters_execute_cleanly_in_headless_ctx() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(320.0, 96.0), Sense::hover());
            let p = ui.painter();
            draw_triangle(p, rect.center().x, rect.bottom(), 10.0, 9.0, true, Color32::WHITE);
            draw_cue_flag(p, rect.left() + 20.0, rect.top() + 1.0, 16.0, 12.0, DECK_LOOP_GREEN, "1", Color32::BLACK);
            draw_playhead_needle(p, rect, rect.center().x, DECK_PLAYHEAD, Some(("1:02.3   bar 4.1", Color32::WHITE)));
            let act = draw_zoom_controls(ui, rect, "test-zoom", Color32::BLACK);
            assert_eq!(act, ZoomAction::None);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn overview_stripe_renders_and_seeks_on_click_and_drag() {
        let ctx = egui::Context::default();
        let wave = synthetic_wave(256);
        let cues = vec![
            OverviewCueMarker {
                norm_pos: 0.25,
                color: Color32::from_rgb(0x44, 0x8B, 0xF6),
                label: Some("1".into()),
            },
            OverviewCueMarker {
                norm_pos: 0.75,
                color: DECK_LOOP_GREEN,
                label: None,
            },
        ];
        let grid_markers = vec![OverviewGridMarker { norm_pos: 0.1 }];
        let opts = OverviewOpts {
            color_mode: WaveColorMode::Spectrum,
            duration_secs: 185.0,
            playhead_norm: 0.4,
            floating_cue_norm: Some(0.15),
            visible_window: Some((0.35, 0.45)),
            loop_range: Some(OverviewLoopRange {
                start_norm: 0.5,
                end_norm: 0.65,
                color: DECK_LOOP_GREEN,
                active: true,
            }),
            ..Default::default()
        };

        let mut ov_rect = Rect::NOTHING;
        let mut seek = None;
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(400.0, 39.0), Sense::hover());
            ov_rect = rect;
            seek = draw_overview_stripe(ui, rect, "ov-test", &wave, &cues, &grid_markers, &opts);
        });
        out.textures_delta.clear();
        assert!(seek.is_none());

        // Click at 75% across the overview stripe
        let click_pos = pos2(ov_rect.left() + ov_rect.width() * 0.75, ov_rect.center().y);
        let mut out = ctx.run_ui(
            click_input(click_pos, PointerButton::Primary, true, Modifiers::NONE),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(400.0, 39.0), Sense::hover());
                seek = draw_overview_stripe(ui, rect, "ov-test", &wave, &cues, &grid_markers, &opts);
            },
        );
        out.textures_delta.clear();
        let mut out = ctx.run_ui(
            click_input(click_pos, PointerButton::Primary, false, Modifiers::NONE),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(400.0, 39.0), Sense::hover());
                seek = draw_overview_stripe(ui, rect, "ov-test", &wave, &cues, &grid_markers, &opts);
            },
        );
        out.textures_delta.clear();
        let s = seek.expect("click should emit normalized seek");
        assert!((s - 0.75).abs() < 0.02, "seek={s}");
    }

    #[test]
    fn zoom_controls_emit_in_reset_and_out_on_clicks() {
        let ctx = egui::Context::default();
        let mut zoom_rect = Rect::NOTHING;
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(300.0, 120.0), Sense::hover());
            zoom_rect = rect;
            assert_eq!(draw_zoom_controls(ui, rect, "z", Color32::BLACK), ZoomAction::None);
        });
        out.textures_delta.clear();

        let gx = zoom_rect.right() - 9.0;
        let cases = [
            (pos2(gx, zoom_rect.top() + 15.0), ZoomAction::In),
            (pos2(gx, zoom_rect.center().y), ZoomAction::Reset),
            (pos2(gx, zoom_rect.bottom() - 15.0), ZoomAction::Out),
        ];

        for (pos, expected) in cases {
            let mut got = ZoomAction::None;
            let mut o1 = ctx.run_ui(
                click_input(pos, PointerButton::Primary, true, Modifiers::NONE),
                |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(300.0, 120.0), Sense::hover());
                    got = draw_zoom_controls(ui, rect, "z", Color32::BLACK);
                },
            );
            o1.textures_delta.clear();
            let mut o2 = ctx.run_ui(
                click_input(pos, PointerButton::Primary, false, Modifiers::NONE),
                |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(300.0, 120.0), Sense::hover());
                    got = draw_zoom_controls(ui, rect, "z", Color32::BLACK);
                },
            );
            o2.textures_delta.clear();
            assert_eq!(got, expected, "click at {pos:?}");
        }
    }

    #[test]
    fn hotcue_pad_bar_handles_trigger_release_store_and_delete() {
        let ctx = egui::Context::default();
        let slots = vec![
            HotcueSlot {
                color: Color32::from_rgb(0x44, 0x8B, 0xF6),
                label: "Intro".into(),
                exists: true,
                is_loop: false,
            },
            HotcueSlot {
                color: DECK_LOOP_GREEN,
                label: "Hook".into(),
                exists: true,
                is_loop: true,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
            HotcueSlot {
                color: Color32::GRAY,
                label: String::new(),
                exists: false,
                is_loop: false,
            },
        ];

        let mut bar_rect = Rect::NOTHING;
        let mut act = HotcueAction::None;
        let mut o0 = ctx.run_ui(RawInput::default(), |ui| {
            let before = ui.cursor().min;
            act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(0), 400.0, 20.0);
            let after = ui.min_rect();
            bar_rect = Rect::from_min_max(before, pos2(before.x + 400.0, after.bottom()));
        });
        o0.textures_delta.clear();
        assert_eq!(act, HotcueAction::None);

        let cell_step = (400.0 - 2.0 * 7.0) / 8.0 + 2.0;
        let slot_center = |idx: usize| {
            pos2(
                bar_rect.left() + idx as f32 * cell_step + cell_step * 0.4,
                bar_rect.center().y,
            )
        };

        // Press & release occupied slot 0 -> Trigger(0) then Release(0)
        let p0 = slot_center(0);
        let mut o1 = ctx.run_ui(
            click_input(p0, PointerButton::Primary, true, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(0), 400.0, 20.0);
            },
        );
        o1.textures_delta.clear();
        assert_eq!(act, HotcueAction::Trigger(0));

        let mut o2 = ctx.run_ui(
            click_input(p0, PointerButton::Primary, false, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(0), 400.0, 20.0);
            },
        );
        o2.textures_delta.clear();
        assert_eq!(act, HotcueAction::Release(0));

        // Press empty slot 2 -> Store(2)
        let p2 = slot_center(2);
        let mut o3 = ctx.run_ui(
            click_input(p2, PointerButton::Primary, true, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(0), 400.0, 20.0);
            },
        );
        o3.textures_delta.clear();
        assert_eq!(act, HotcueAction::Store(2));

        let mut o4 = ctx.run_ui(
            click_input(p2, PointerButton::Primary, false, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(0), 400.0, 20.0);
            },
        );
        o4.textures_delta.clear();
        assert_eq!(act, HotcueAction::None);

        // Right-click occupied slot 1 -> Delete(1)
        let p1 = slot_center(1);
        let mut o5 = ctx.run_ui(
            click_input(p1, PointerButton::Secondary, true, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(1), 400.0, 20.0);
            },
        );
        o5.textures_delta.clear();
        let mut o6 = ctx.run_ui(
            click_input(p1, PointerButton::Secondary, false, Modifiers::NONE),
            |ui| {
                act = draw_hotcue_pad_bar(ui, "hc-bar", &slots, Some(1), 400.0, 20.0);
            },
        );
        o6.textures_delta.clear();
        assert_eq!(act, HotcueAction::Delete(1));
    }

    #[test]
    fn beatgrid_overlay_and_spectrum_waveform_render_single_and_stem_modes() {
        let ctx = egui::Context::default();
        let wave = synthetic_wave(600);
        let pcm = vec![0.4f32; 44_100 * 2];
        let stem_env = vec![0.35f32; 300];
        let stem_lanes = [
            StemWaveLane {
                name: "Vocals",
                color: Color32::from_rgb(0x44, 0x8B, 0xF6),
                level: 1.0,
                envelope: &stem_env,
                hop_frames: 512,
                sample_rate: 44_100,
            },
            StemWaveLane {
                name: "Drums",
                color: Color32::from_rgb(0xFF, 0x6B, 0x4A),
                level: 0.7,
                envelope: &stem_env,
                hop_frames: 512,
                sample_rate: 44_100,
            },
            StemWaveLane {
                name: "Bass",
                color: Color32::from_rgb(0xBD, 0xF1, 0x64),
                level: 0.0,
                envelope: &stem_env,
                hop_frames: 512,
                sample_rate: 44_100,
            },
            StemWaveLane {
                name: "Other",
                color: Color32::from_rgb(0xB6, 0x7A, 0xFF),
                level: 0.9,
                envelope: &stem_env,
                hop_frames: 512,
                sample_rate: 44_100,
            },
        ];
        let ticks = [
            BeatTick { time_s: 0.5, is_bar: true },
            BeatTick { time_s: 1.0, is_bar: false },
            BeatTick { time_s: 1.5, is_bar: false },
            BeatTick { time_s: 2.0, is_bar: false },
            BeatTick { time_s: 2.5, is_bar: true },
        ];
        let markers = [GridMarkerTick {
            time_s: 0.5,
            bpm: Some(120.0),
        }];

        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(480.0, 124.0), Sense::hover());
            let painter = ui.painter();

            for mode in [
                WaveColorMode::Spectrum,
                WaveColorMode::Ultraviolet,
                WaveColorMode::Infrared,
                WaveColorMode::XRay,
                WaveColorMode::Monochrome,
            ] {
                draw_spectrum_waveform(
                    painter,
                    rect,
                    &wave,
                    &SpectrumWaveOpts {
                        start_s: 0.0,
                        span_s: 3.0,
                        sample_rate: 44_100,
                        color_mode: mode,
                        pcm: Some((&pcm, 2)),
                        stem_lanes: None,
                        show_center_line: true,
                    },
                );
            }

            draw_spectrum_waveform(
                painter,
                rect,
                &wave,
                &SpectrumWaveOpts {
                    start_s: 0.0,
                    span_s: 3.0,
                    sample_rate: 44_100,
                    color_mode: WaveColorMode::Spectrum,
                    pcm: None,
                    stem_lanes: Some(&stem_lanes),
                    show_center_line: false,
                },
            );

            for grid_mode in 0..=3 {
                draw_beatgrid_overlay(
                    painter,
                    rect,
                    &ticks,
                    &markers,
                    &BeatgridOverlayOpts {
                        start_s: 0.0,
                        span_s: 3.0,
                        active_tempo_zone: Some((0.5, 2.5)),
                        contrast_alpha: 120,
                        grid_mode,
                        show_markers: true,
                    },
                );
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn three_band_colors_match_cdj_bands_and_silence() {
        assert_eq!(three_band_color(0.0, 0.0, 0.0), Color32::BLACK);
        assert_eq!(three_band_color(1.0, 0.0, 0.0), Color32::from_rgb(0x00, 0x54, 0xD8));
        assert_eq!(three_band_color(0.0, 1.0, 0.0), Color32::from_rgb(0xB4, 0x64, 0x00));
        assert_eq!(three_band_color(0.0, 0.0, 1.0), Color32::from_rgb(0xF2, 0xE8, 0xD0));
        assert_eq!(
            color_for_deck_mode(DeckWaveColorMode::ThreeBand, 1.0, 0.0, 0.0),
            Color32::from_rgb(0x00, 0x54, 0xD8)
        );
    }

    #[test]
    fn wave_column_aggregation_depth_stops_and_overlays_render_cleanly() {
        let wave = synthetic_wave(16);
        let col = aggregate_wave_column(&wave, 0, 7);
        assert!(col.max > 0.0 && col.min < 0.0 && col.rms > 0.0);
        let stops = depth_color_stops(col, DeckWaveColorMode::ThreeBand);
        assert_eq!(stops[0][3], 255);
        assert_eq!(stops[2][3], 224);

        let mut mesh_crisp = Mesh::default();
        draw_wave_column(&mut mesh_crisp, 10.0, 1.0, 50.0, 40.0, col, 1.0, false, DeckWaveColorMode::ThreeBand);
        assert!(!mesh_crisp.vertices.is_empty());

        let mut mesh_depth = Mesh::default();
        draw_wave_column(&mut mesh_depth, 10.0, 1.0, 50.0, 40.0, col, 1.0, true, DeckWaveColorMode::ThreeBand);
        assert!(!mesh_depth.vertices.is_empty());

        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(320.0, 80.0), Sense::hover());
            let painter = ui.painter();
            draw_trim_markers(
                painter,
                rect,
                TrimRange {
                    in_s: 0.4,
                    out_s: 2.6,
                    fade_in_s: Some(0.25),
                    fade_out_s: Some(0.25),
                },
                0.0,
                3.0,
            );
            draw_stored_cue_marker(painter, rect, rect.left() + 40.0, Some(rect.left() + 90.0), "1", DECK_LOOP_GREEN, Color32::BLACK);
            draw_floating_cue_and_flux(painter, rect, rect.left() + 20.0, Some(rect.left() + 60.0), DECK_LOOP_GREEN);
            draw_loop_span_overlay(painter, rect, rect.left() + 40.0, rect.left() + 90.0, true, DECK_LOOP_GREEN, 8.0);
            draw_played_and_end_warning_overlay(painter, rect, rect.center().x, true, false, Color32::from_rgba_unmultiplied(150, 0, 0, 0));
        });
        out.textures_delta.clear();
    }
}
