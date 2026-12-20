//! Preferences window, laid out after the reference pictures of the original's Preferences
//! (HV-078): the same 23 categories in the same order, section headings, right-aligned labels,
//! control types and the "Reset Settings to Default / Import / Export / Close" bar. What the
//! original has and this app does not is shown greyed ("Not available yet in Harvesta").
//! What this app has and the original does not sits on the Traktor page it belongs to (rc.33, the
//! user's "Yes, in rc.33": the old last page "Harvesta" is gone), as do the items the user asked
//! for by name: the Xone:DB2 set-up (HV-047), the driver's control panel and reported
//! latency (HV-060), the browser font (HV-057), the key reference (HV-056), the recorder's
//! External input and last recording (HV-031, HV-071), the DJ power plan (HV-043, HV-044),
//! updates (HV-001), the Preview output (HV-053) and the X1 mapping editor (HV-008, HV-048).

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};

use crate::app::{App, StemSpeed, deck_name};
use crate::engine::{AUTO_FADE_SECS, BEND_SENS, Engine, EqType, NDECKS, Routing, TEMPO_RANGES, XfSide};
use crate::fx;
use crate::library;
use crate::outputs::{MixingMode, OutputMap, Pair};
use crate::ui_prefs2::Swap;
use crate::track;
use crate::widgets::*;

/// The driver control panel's request (HV-060): the supervisor's answer while it is awaited, and
/// the last answer.
type PanelAnswer = Result<String, String>;
thread_local! {
    static PANEL_ASK: std::cell::RefCell<(Option<std::sync::mpsc::Receiver<PanelAnswer>>, Option<PanelAnswer>)> = const { std::cell::RefCell::new((None, None)) };
}

/// The page list: Traktor Pro 4's 23 pages in its order.
pub const PAGES: [&str; 23] = [
    "Audio Setup",
    "Output Routing",
    "Input Routing",
    "External Sync",
    "Timecode Setup",
    "Loading",
    "Transport",
    "Decks Layout",
    "Track Decks",
    "Remix Decks",
    "Mixer",
    "Maximizer",
    "Global Settings",
    "Effects",
    "Mix Recorder",
    "Loop Recorder",
    "Streaming",
    "Broadcasting",
    "Browser Details",
    "Layout Manager",
    "File Management",
    "Analyze Options",
    "Controller Manager",
];

/// Mix Recorder > Split File at Size: the sizes offered, MB (the default is 650, a CD).
const SPLIT_SIZES_MB: [u32; 9] = [100, 250, 500, 650, 700, 1024, 1500, 2000, crate::recorder::MAX_SPLIT_MB];

const LABEL_W: f32 = 128.0;
/// Layout scale for the full-window setup screen (1.0 for the floating dialog).
static LAYOUT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
pub fn scale() -> f32 {
    f32::from_bits(LAYOUT_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}
/// Label column width: the original's labels end at 46 % of the dialog width.
fn label_w() -> f32 {
    if scale() > 1.0 { 238.0 } else { LABEL_W }
}
/// Field shades sampled from picture 3: menus and boxes 50, read-only displays 30.
const FIELD: Color32 = Color32::from_rgb(50, 50, 50);
const DISPLAY: Color32 = Color32::from_rgb(30, 30, 30);
const DIALOG_BG: Color32 = Color32::from_rgb(38, 38, 38);
const TITLE_BG: Color32 = Color32::from_rgb(75, 84, 89);

/// HV-063: what Audio Setup shows for an ASIO driver's channels and rates before its first open
/// (listing ASIO loads no driver, so they are known only from an open).
pub const NOT_YET_OPENED: &str = "known after the first open";

fn cached_stem_backends() -> combine_io::stems_runtime::BackendDetection {
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, combine_io::stems_runtime::BackendDetection)>> = std::sync::Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let refresh = guard
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() >= std::time::Duration::from_secs(3));
    if refresh {
        let det = crate::stemjobs::StemJobs::detect_stem_backends();
        *guard = Some((std::time::Instant::now(), det.clone()));
        return det;
    }
    guard.as_ref().map(|(_, d)| d.clone()).unwrap_or_else(crate::stemjobs::StemJobs::detect_stem_backends)
}

/// Sample rates of the chosen device, read once per device (enumerating devices is slow); an
/// ASIO driver not opened yet has none, and is asked again.
fn cached_rates(dev: Option<&str>) -> Vec<u32> {
    static CACHE: std::sync::Mutex<Option<(Option<String>, Vec<u32>)>> = std::sync::Mutex::new(None);
    let mut c = CACHE.lock().unwrap();
    let key = dev.map(str::to_string);
    let asio = crate::audio::driver() == crate::audio::ASIO;
    if c.as_ref().map(|(k, v)| k != &key || (asio && v.is_empty())).unwrap_or(true) {
        *c = Some((key.clone(), crate::audio::supported_rates(dev)));
    }
    c.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
}

/// Vertical scale of the full-window setup screen against the original 732 px tall dialog.
pub(crate) fn vs() -> f32 {
    if scale() > 1.0 { 1.35 } else { 1.0 }
}
/// Row height: the original's rows are 21 px apart (picture 3).
pub(crate) fn row_h() -> f32 {
    if scale() > 1.0 { 24.0 } else { 18.0 }
}
/// Text size: the setup screen is stretched wider than tall against the original dialog, so its
/// text is sized between the two scales to keep the original's text widths (picture 3).
pub(crate) fn fs(x: f32) -> f32 {
    if scale() > 1.0 { x * 1.6 } else { x }
}

/// Traktor's check box: a dark field with a blue box (ticked or empty) and the label inside it.
pub fn tk_check(ui: &mut Ui, on: &mut bool, text: &str, w: f32) -> egui::Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::click());
    crate::prefs_tidy::lone_check(ui, text, r);
    paint_check(ui, r, *on, text, true, resp.hovered());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp
}

/// The same, greyed and not clickable (a setting of a feature Harvesta does not have).
pub fn tk_check_off(ui: &mut Ui, on: bool, text: &str, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    crate::prefs_tidy::lone_check(ui, text, r);
    paint_check(ui, r, on, text, false, false);
    resp
}

fn paint_check(ui: &Ui, r: Rect, on: bool, text: &str, live: bool, hot: bool) {
    ui.painter().rect_filled(r, CornerRadius::from(1.0), if hot { grey(58) } else { FIELD });
    // 4 px in, 11 px square (blue with a tick when on), label 25 px in (capture 1)
    let sx = scale();
    let side = 11.0 * vs();
    let b = Rect::from_min_size(pos2(r.left() + 4.0 * sx, r.center().y - side * 0.5), vec2(side, side));
    if on {
        ui.painter().rect_filled(b, CornerRadius::from(2.0), if live { HOTCUE_BLUE } else { grey(80) });
        let p = |x: f32, y: f32| pos2(b.left() + x * side, b.top() + y * side);
        ui.painter().line(vec![p(0.22, 0.52), p(0.42, 0.72), p(0.8, 0.3)], egui::Stroke::new(1.8, Color32::WHITE));
    } else {
        ui.painter().rect_filled(b, CornerRadius::from(2.0), grey(32));
        ui.painter().rect_stroke(b, CornerRadius::from(2.0), egui::Stroke::new(1.0, grey(95)), egui::StrokeKind::Inside);
    }
    ui.painter().text(pos2(r.left() + 25.0 * sx, r.center().y), Align2::LEFT_CENTER, text, font(fs(11.0)), grey(if live { 205 } else { 120 }));
}

/// HV-196: a greyed item says why (one plain reason) and when it comes; the text is shared by the items with one cause.
pub const WHY_SEND: &str = "Send effects are not scheduled for a release yet";
pub const WHY_NI_MIXER: &str = "DECKS has no Native Instruments mixer support, so this is always on and not planned";
pub const WHY_FULLSCREEN: &str = "DECKS runs at the desktop resolution; changing it is not planned";
pub const WHY_USAGE: &str = "DECKS sends no usage data at all, so there is nothing to switch on; not planned";
pub const WHY_INPUT_DECK: &str = "Per-deck and FX-send inputs are not planned in this configuration: use Input Aux for a line input";
pub const WHY_STRIPE_FIT: &str = "The Record fit of the overview stripe is not built and not scheduled for a release yet; Track is always used";
pub const WHY_REC_LATENCY: &str = "The record delay is not adjustable and not scheduled for a release yet; DECKS records at the sound card's own latency";
pub const WHY_LOOPS_SAVE: &str = "The Loop Recorder keeps its loop in memory while DECKS runs; saving loops and samples to files is not scheduled for a release yet";
pub const WHY_REMIX_DIR: &str = "There are no Remix Sets in this bank (Remix Decks are not scheduled for a release yet)";
pub const WHY_STEMS_DIR: &str = "Choose the folder new stems are kept in. Stems already made stay where they are, and the folder must be outside your music folders";
pub const WHY_REMIX_TEMPO: &str = "Remix Decks are not active in this mode, so this has no effect; not scheduled for a release yet";
/// HV-269: the visible line on the External Sync page (the same facts as the hover text, shown without hovering).
pub const SYNC_PAGE_NOTE: &str = "External MIDI clock sync is not scheduled for a release yet, so those controls stay off.";
pub const WHY_SYNC: &str = "External MIDI clock sync is not scheduled for a release yet";
pub const WHY_TIMECODE: &str = "DECKS has no timecode vinyl or CD control; not planned";
/// Preferences > Loading > Loading to Deck, Traktor 4.4.1's two gestures (default, alternative).
pub const LOAD_GESTURES: [&str; 2] = ["Drag-drop / Push (controller default)", "Shift + drag-drop / Double Push (controller alternative)"];
/// Decks Layout > Overview Stripe lists, Traktor 4.4.1 (capture 12 Nov 2026); the index is the
/// saved value (Wavedisplay.Stripe.CueVisibility / GridVisibility).
pub const STRIPE_CUE_CHOICES: [&str; 3] = ["Always", "Minimized in GRID mode", "Hidden in GRID mode"];
pub const STRIPE_GRID_CHOICES: [&str; 3] = ["Always", "Minimized in CUE and MOVE mode", "Hidden in CUE and MOVE mode"];
/// Analyze Options > Musical Key > Written to File Tags: Traktor 4.4.1's choices (manual
/// 7570-7584, capture prefs-22).
pub const KEY_TAG_CHOICES: [&str; 4] = ["Musical", "Musical (all sharps)", "Open Key", "Key Text"];
/// Why the key is not written to tags (HV-050).
pub const NO_TAG_WRITES: &str = "DECKS never writes tags to your music files, so the key is not written: the choices are shown as in Traktor, greyed";
/// rc.33 (review 13.2, 13.6): what a page of features DECKS does not have says.
pub fn not_in_harvesta(what: &str, why: &str) -> String {
    format!("{what} is not part of DECKS v{}: {why}. Shown greyed so the page matches Traktor's.", crate::version())
}
/// Hover text of the eye icon of a section DECKS saves in each layout (as Traktor does).
pub const EYE_LAYOUT: &str = "Saved in the active layout (see Layout Manager).";
/// Hover text of the eye icon of a section Traktor saves in each layout but DECKS keeps for all.
pub const EYE_SHARED: &str = "Traktor saves this section in each layout; DECKS keeps it for all layouts.";

/// One of Traktor's radio choices: a dark field with a dot (blue when chosen) and the label.
pub fn tk_radio(ui: &mut Ui, on: bool, text: &str, w: f32, live: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), if live { Sense::click() } else { Sense::hover() });
    ui.painter().rect_filled(r, CornerRadius::from(1.0), if live && resp.hovered() { grey(58) } else { FIELD });
    let c = pos2(r.left() + 9.0 * scale(), r.center().y);
    let rad = 3.0 * vs();
    if on {
        ui.painter().circle_filled(c, rad, if live { HOTCUE_BLUE } else { grey(90) });
    } else {
        ui.painter().circle_stroke(c, rad, egui::Stroke::new(1.0, grey(if live { 150 } else { 90 })));
    }
    let col = if !live { grey(120) } else if on { Color32::WHITE } else { grey(160) };
    ui.painter().text(pos2(r.center().x + 6.0 * scale(), r.center().y), Align2::CENTER_CENTER, text, font(fs(11.0)), col);
    resp
}

/// Radio choices side by side (label, hover text); the index of the one clicked.
pub fn tk_radios(ui: &mut Ui, choices: &[(&str, &str)], sel: usize, w: f32, live: bool) -> Option<usize> {
    let mut hit = None;
    let old = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 2.0;
    for (i, (text, tip)) in choices.iter().enumerate() {
        let mut resp = tk_radio(ui, sel == i, text, w, live);
        if !tip.is_empty() {
            resp = resp.on_hover_text(*tip);
        }
        if live && resp.clicked() {
            hit = Some(i);
        }
    }
    ui.spacing_mut().item_spacing.x = old;
    hit
}

/// Traktor's slider: a dark bar with a light thumb and the value in a box at its right. `wide`
/// is the longer bar (218 px, box 68) the Mixer, Tempo Bend and Browser pages use; the shorter
/// one is 182 px with a 62 px box. `fmt` words the value. `changed()` on the answer says it moved.
pub fn tk_slider(ui: &mut Ui, v: &mut f64, lo: f64, hi: f64, step: f64, wide: bool, fmt: impl Fn(f64) -> String, live: bool) -> egui::Response {
    let (bar_w, box_w) = if wide { (218.0, 68.0) } else { (182.0, 62.0) };
    let (r, mut resp) = ui.allocate_exact_size(vec2(bar_w * scale(), row_h()), if live { Sense::click_and_drag() } else { Sense::hover() });
    if live {
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
            let f = ((p.x - r.left() - 3.0) / (r.width() - 6.0)).clamp(0.0, 1.0) as f64;
            let mut nv = lo + f * (hi - lo);
            if step > 0.0 {
                nv = (nv / step).round() * step;
            }
            let nv = nv.clamp(lo, hi);
            if (nv - *v).abs() > 1e-9 {
                *v = nv;
                resp.mark_changed();
            }
        }
    }
    ui.painter().rect_filled(r, CornerRadius::ZERO, grey(20));
    let f = if hi > lo { ((*v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let hx = r.left() + 3.0 + f * (r.width() - 6.0);
    ui.painter().rect_filled(Rect::from_center_size(pos2(hx, r.center().y), vec2(5.0, r.height() - 6.0)), CornerRadius::from(1.0), grey(if live { 225 } else { 110 }));
    ui.add_space(-ui.spacing().item_spacing.x + 2.0);
    centred_box(ui, &fmt(*v), box_w, if live { Color32::WHITE } else { grey(130) }, DISPLAY);
    resp
}

/// A drop-down shown greyed (a choice Harvesta does not have); hover for the reason.
pub fn tk_combo_off(ui: &mut Ui, text: &str, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::from(1.0), FIELD);
    ui.painter().with_clip_rect(r.shrink(2.0)).text(pos2(r.left() + 6.0 * scale(), r.center().y), Align2::LEFT_CENTER, text, font(fs(11.0)), grey(120));
    let c = pos2(r.right() - 10.0 * scale(), r.center().y);
    let s = 3.0 * vs();
    ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-s, -s * 0.5), c + vec2(s, -s * 0.5), c + vec2(0.0, s * 0.6)], grey(110), egui::Stroke::NONE));
    resp
}

/// A grey label right-aligned in `w` px, for a second control on the same row.
pub fn rlabel(ui: &mut Ui, text: &str, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    ui.painter().text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, text, font(fs(11.0)), grey(186));
}

/// Extra space on a row, `w` px of the original's dialog (on top of the usual spacing).
pub fn gap(ui: &mut Ui, w: f32) {
    ui.add_space(w * scale());
}

/// The eye icon beside a section title: the section is saved in each layout.
fn eye_icon(ui: &mut Ui, tip: &str) {
    let k = if scale() > 1.0 { 1.5 } else { 1.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(18.0 * k, 12.0 * k), Sense::hover());
    let (c, col) = (r.center(), grey(175));
    let n = 14;
    let mut pts = Vec::new();
    for s in [-1.0f32, 1.0] {
        for i in 0..=n {
            let t = if s < 0.0 { i as f32 / n as f32 } else { 1.0 - i as f32 / n as f32 };
            let x = -1.0 + 2.0 * t;
            pts.push(pos2(c.x + x * 7.0 * k, c.y + s * (1.0 - x * x) * 3.6 * k));
        }
    }
    ui.painter().add(egui::Shape::closed_line(pts, egui::Stroke::new(1.2, col)));
    ui.painter().circle_filled(c, 2.2 * k, col);
    resp.on_hover_text(tip);
}

fn section_title(ui: &mut Ui, title: &str) {
    if scale() > 1.0 {
        // the original's section titles are bold; drawn twice, a pixel apart, for the weight
        let galley = ui.painter().layout_no_wrap(title.to_string(), font(fs(11.5)), Color32::WHITE);
        let (r, _) = ui.allocate_exact_size(galley.size() + vec2(1.0, 0.0), Sense::hover());
        ui.painter().galley(r.min, galley.clone(), Color32::WHITE);
        ui.painter().galley(r.min + vec2(1.0, 0.0), galley, Color32::WHITE);
    } else {
        ui.label(RichText::new(title).strong().color(Color32::WHITE).size(fs(11.5)));
    }
}

pub fn section(ui: &mut Ui, title: &str) {
    section_eye(ui, title, None);
}

/// A section title; with `eye` the original's eye icon follows it (hover text `eye`).
pub fn section_eye(ui: &mut Ui, title: &str, eye: Option<&str>) {
    ui.add_space(5.0 * vs());
    match eye {
        Some(tip) => {
            ui.horizontal(|ui| {
                section_title(ui, title);
                eye_icon(ui, tip);
            });
        }
        None => section_title(ui, title),
    }
    ui.add_space(2.0 * vs());
}

/// A row with a right-aligned grey label, like the original's preference rows.
pub fn row(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui)) {
    crate::prefs_tidy::row_begin(text);
    let r = ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(label_w(), row_h()), Sense::hover());
        ui.painter().text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, text, font(fs(11.0)), grey(186));
        add(ui);
    });
    crate::prefs_tidy::row_end(ui, r.response.rect);
}

/// Small grey help text under a row, wrapped to the page width.
/// Tooltip of a choice that comes in a later version (greyed, HV-020).
pub fn later_version(what: &str) -> String {
    format!("{what}: not scheduled for a release yet; not part of DECKS v{}", crate::version())
}

/// Audio Setup's latency row (ms): Processing is the buffer, Output the driver's reported output
/// latency when it has one (ASIOGetLatencies, in frames) and else the buffer again, Overall both.
pub fn latency_columns(frames: u32, rate: f32, reported: Option<(u32, u32)>) -> [(&'static str, f32); 3] {
    let ms = |f: u32| f as f32 * 1000.0 / rate.max(1.0);
    let processing = if frames > 0 { ms(frames) } else { 0.0 };
    let output = match reported {
        Some((_, o)) if o > 0 => ms(o),
        _ => processing,
    };
    [("Processing", processing), ("Output", output), ("Overall", processing + output)]
}

/// HV-060: the latencies the driver reports, in samples and ms.
pub fn reported_text(input: u32, output: u32, rate: f32) -> String {
    let ms = |f: u32| f as f32 * 1000.0 / rate.max(1.0);
    format!("Reported by the driver: input {input} samples ({:.1} ms), output {output} samples ({:.1} ms).", ms(input), ms(output))
}

/// HV-267: a small heading inside a long panel (the stem options), in the label column's width.
pub fn sub_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0 * vs());
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(RichText::new(text).small().strong().color(grey(205)));
    });
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(label_w());
        ui.vertical(|ui| {
            ui.set_max_width(310.0);
            ui.add(egui::Label::new(RichText::new(text).small().color(TEXT_DIM)).wrap());
        });
    });
}

pub fn warn_hint(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(label_w());
        ui.vertical(|ui| {
            ui.set_max_width(310.0);
            ui.add(egui::Label::new(RichText::new(text).small().color(Color32::from_rgb(240, 175, 70))).wrap());
        });
    });
}

/// A read-only value box (dark field).
fn value_box(ui: &mut Ui, text: &str, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::from(1.0), FIELD);
    let clip = ui.painter().with_clip_rect(r.shrink(2.0));
    // the original indents box text about 8 px (picture 3)
    clip.text(pos2(r.left() + if scale() > 1.0 { 16.0 } else { 6.0 }, r.center().y), Align2::LEFT_CENTER, text, font(fs(11.0)), TEXT);
}

/// A dark field with centred text (the original's "not supported" style boxes).
fn centred_box(ui: &mut Ui, text: &str, w: f32, col: Color32, fill: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::from(1.0), fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font(fs(11.0)), col);
    resp
}

/// A text box shown greyed (a setting of a feature Harvesta does not have).
pub fn tk_field_off(ui: &mut Ui, text: &str, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w * scale(), row_h()), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::from(1.0), FIELD);
    ui.painter().with_clip_rect(r.shrink(2.0)).text(pos2(r.left() + 6.0 * scale(), r.center().y), Align2::LEFT_CENTER, text, font(fs(11.0)), grey(120));
    resp
}

/// A greyed button (an action of a feature Harvesta does not have).
fn button_off(ui: &mut Ui, text: &str, why: &str) {
    ui.add_enabled(false, egui::Button::new(text)).on_disabled_hover_text(why);
}

/// External Sync (manual, capture 4): Ableton Link and MIDI clock are not built.
fn page_external_sync(ui: &mut Ui) {
    if crate::prefs_tidy::panel(ui, "External Clock Source", true) {
        hint(ui, SYNC_PAGE_NOTE);
        row(ui, "", |ui| {
            tk_radios(ui, &[("LINK", WHY_SYNC), ("EXT", WHY_SYNC)], 0, 80.0, false);
        });
    }
    if crate::prefs_tidy::panel(ui, "MIDI Clock Settings", true) {
        row(ui, "", |ui| {
            tk_check_off(ui, false, "Enable MIDI Clock", 165.0).on_hover_text(WHY_SYNC);
        });
    }
}

/// One control signal scope of Timecode Setup: the picture and the mode under it.
fn scope_box(ui: &mut Ui, letter: &str) {
    ui.vertical(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(118.0 * scale(), 118.0 * scale()), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::ZERO, grey(34));
        ui.painter().circle_filled(r.center() + vec2(0.0, -6.0 * scale()), 46.0 * scale(), grey(46));
        ui.painter().text(r.min + vec2(7.0, 6.0), Align2::LEFT_TOP, letter, font(fs(14.0)), grey(75));
        ui.painter().text(pos2(r.left() + 4.0, r.bottom() - 8.0 * scale()), Align2::LEFT_CENTER, "OFF", font(fs(9.0)), grey(190));
        ui.painter().line_segment([pos2(r.left(), r.bottom() - 16.0 * scale()), pos2(r.right(), r.bottom() - 16.0 * scale())], egui::Stroke::new(1.0, grey(15)));
        resp.on_hover_text(WHY_TIMECODE);
        tk_combo_off(ui, "Internal Playback", 118.0).on_hover_text(WHY_TIMECODE);
    });
}

/// Timecode Setup (manual, capture 5): no timecode control in Harvesta.
fn page_timecode(ui: &mut Ui) {
    if crate::prefs_tidy::panel(ui, "Timecode Inputs", true) {
        for (a, b) in [("A", "B"), ("C", "D")] {
            row(ui, "", |ui| {
                gap(ui, 8.0);
                scope_box(ui, a);
                scope_box(ui, b);
            });
        }
    }
    if crate::prefs_tidy::panel(ui, "Tracking", true) {
        row(ui, "Track Start Position:", |ui| {
            tk_combo_off(ui, "0 min", 75.0).on_hover_text(WHY_TIMECODE);
        });
        for (on, text) in [
            (false, "Turntable Speed: [] 45 rpm"),
            (false, "Tracking Alert"),
            (false, "Load next track when flipping record"),
            (false, "Use playlist scrolling zone"),
            (false, "Switch to Absolute Mode in lead-in"),
            (false, "Switch to Absolute Mode when loading"),
            (true, "Skip to start in lead-in"),
        ] {
            row(ui, "", |ui| {
                tk_check_off(ui, on, text, 245.0).on_hover_text(WHY_TIMECODE);
            });
        }
    }
}

/// Remix Decks (manual, Preferences > Remix Decks Page): Harvesta has no Remix Decks (HV-020, later).
fn page_remix(ui: &mut Ui) {
    if crate::prefs_tidy::panel(ui, "Remix Deck Layout", true) {
        for text in ["Show Volume Fader", "Show Filter Fader", "Permanently Show Slot Indicators", "Set Auto-Gain When Loading Samples"] {
            row(ui, "", |ui| {
                tk_check_off(ui, false, text, 290.0).on_hover_text(not_in_harvesta("Remix Decks", "not scheduled for a release yet"));
            });
        }
    }
    if crate::prefs_tidy::panel(ui, "Behaviors", true) {
        for text in ["Auto-Enable Deck Play on Sample Trigger", "One-Shot Samples Ignore Punch Mode", "One-Shot Samples Ignore Quantize Mode"] {
            row(ui, "", |ui| {
                tk_check_off(ui, false, text, 290.0).on_hover_text(not_in_harvesta("Remix Decks", "not scheduled for a release yet"));
            });
        }
    }
    if crate::prefs_tidy::panel(ui, "Saving", true) {
        row(ui, "", |ui| {
            tk_check_off(ui, false, "Auto-Save Edited Remix Sets", 290.0).on_hover_text(not_in_harvesta("Remix Decks", "not scheduled for a release yet"));
        });
    }
}

/// Streaming (manual, Preferences > Streaming Page): Beatport and Beatsource sign-in; streaming is not part of Harvesta.
fn page_streaming(ui: &mut Ui) {
    // rc.33 (review 13.5): Traktor shows the sign-in state under each button (manual 7328-7340)
    let why = not_in_harvesta("Streaming", "it needs an internet connection and a streaming account, and the gig laptop is offline; not planned");
    for name in ["Beatport Streaming", "Beatsource Streaming"] {
        if crate::prefs_tidy::panel(ui, name, true) {
            row(ui, "", |ui| {
                button_off(ui, name, &why);
            });
            row(ui, "", |ui| {
                ui.label(egui::RichText::new("Not logged in").color(grey(120))).on_hover_text(&why);
            });
        }
    }
}

/// Broadcasting (manual, Preferences > Broadcasting Page): streaming a set to a server is not part of Harvesta.
fn page_broadcasting(ui: &mut Ui) {
    // rc.33 (review 13.6): the reason in every tooltip
    let why = not_in_harvesta("Broadcasting", "sending a set to a streaming server needs an internet connection; not scheduled for a release yet");
    if crate::prefs_tidy::panel(ui, "Proxy Settings", true) {
        row(ui, "", |ui| {
            tk_radios(ui, &[("Custom", why.as_str()), ("Default", why.as_str()), ("None", why.as_str())], 1, 80.0, false);
        });
        row(ui, "Proxy Address", |ui| {
            tk_field_off(ui, "", 245.0).on_hover_text(&why);
        });
        row(ui, "Port", |ui| {
            tk_field_off(ui, "8000", 80.0).on_hover_text(&why);
        });
    }
    if crate::prefs_tidy::panel(ui, "Server Settings", true) {
        for (name, text) in [("Address", ""), ("Port", "8000"), ("Mount Path", ""), ("Password", "")] {
            row(ui, name, |ui| {
                tk_field_off(ui, text, if name == "Port" { 80.0 } else { 245.0 }).on_hover_text(&why);
            });
        }
        row(ui, "Format", |ui| {
            tk_combo_off(ui, "", 245.0).on_hover_text(&why);
        });
    }
    if crate::prefs_tidy::panel(ui, "Metadata Settings", true) {
        for name in ["Stream URL", "Stream Name", "Stream Description", "Stream Genre"] {
            row(ui, name, |ui| {
                tk_field_off(ui, "", 245.0).on_hover_text(&why);
            });
        }
    }
}

/// Left and right output channel of a pair ("-" = not connected), channels 1..=n.
/// An output pair as the original's Output Routing page draws it: an L row and an R row, each a
/// wide list of the card's channels named "1: Out 1" (or "- not connected -").
/// The pair Output Monitor's L and R rows show: the monitor pair when the headphones take a pair
/// of the main card, else "- not connected -" in both.
pub fn monitor_shown(routing: Routing, pair: Pair) -> Pair {
    if routing == Routing::Outputs34 { pair } else { [None, None] }
}

/// The headphone routing after a channel is picked in the L or R row: that pair of the main
/// card, or off when none is left.
pub fn monitor_routing(picked: Pair) -> Routing {
    if picked.iter().any(Option::is_some) { Routing::Outputs34 } else { Routing::Off }
}

/// `mono` puts Traktor's Mono check box to the right of the L row.
fn pair_rows(ui: &mut Ui, id: &str, p: &mut Pair, n: u16, mut mono: Option<(&mut bool, &str)>) -> bool {
    let name = |c: Option<u8>| c.map(|c| format!("{}: Out {}", c as u32 + 1, c as u32 + 1)).unwrap_or_else(|| "- not connected -".into());
    let mut mono_changed = false;
    for (side, c) in ["L", "R"].iter().zip(p.iter_mut()) {
        row(ui, side, |ui| {
            egui::ComboBox::from_id_salt((id, *side)).width(245.0 * scale()).selected_text(name(*c)).show_ui(ui, |ui| {
                if ui.selectable_label(c.is_none(), name(None)).clicked() {
                    *c = None;
                }
                // channels the card has, and the chosen one even if this card has fewer
                let top = n.max(c.map(|c| c as u16 + 1).unwrap_or(0)).min(64);
                for k in 0..top {
                    if ui.selectable_label(*c == Some(k as u8), name(Some(k as u8))).clicked() {
                        *c = Some(k as u8);
                    }
                }
            });
            if *side == "L" {
                if let Some((m, tip)) = mono.as_mut() {
                    mono_changed = tk_check(ui, m, "Mono", 78.0).on_hover_text(*tip).changed();
                }
            }
        });
    }
    mono_changed
}

/// HV-276: the Preferences window: its size when it opens, its smallest size, and the narrowest page column it lays out (a narrower
/// column keeps this width and scrolls sideways).
pub const PREFS_DEFAULT: Vec2 = Vec2::new(720.0, 700.0);
/// The smallest window: its page column (the window less 16 px of margins, the 150 px category list and 18 px) is `PAGE_MIN_W`, the
/// width the widest page (Audio Setup, 514 px) needs, so at this size every page fits without scrolling sideways.
pub const PREFS_MIN: Vec2 = Vec2::new(704.0, 540.0);
const PAGE_MIN_W: f32 = 520.0;
/// The screen's height left for a taskbar and the window's own title bar when the window's size is chosen (logical px).
const PREFS_TASKBAR: f32 = 48.0;
const PREFS_MARGIN: f32 = 24.0;

/// The size the window opens at on a screen of `monitor` (logical px): 720 x 700, smaller if the screen (less its taskbar and a margin)
/// is smaller, never below the minimum.
pub fn prefs_window_size(monitor: Vec2) -> Vec2 {
    let work = vec2(monitor.x, monitor.y - PREFS_TASKBAR);
    vec2(PREFS_DEFAULT.x.min(work.x - 2.0 * PREFS_MARGIN).max(PREFS_MIN.x), PREFS_DEFAULT.y.min(work.y - 2.0 * PREFS_MARGIN).max(PREFS_MIN.y))
}

/// Where the window opens: `at`, moved so the whole window (its title bar above all) is on the screen.
pub fn clamp_prefs_pos(at: egui::Pos2, size: Vec2, monitor: Vec2) -> egui::Pos2 {
    let max_x = (monitor.x - size.x - PREFS_MARGIN).max(0.0);
    let max_y = (monitor.y - PREFS_TASKBAR - size.y - PREFS_MARGIN).max(0.0);
    pos2(at.x.clamp(0.0, max_x), at.y.clamp(0.0, max_y))
}

/// A size forced on the window: by the tests, and for screenshots by `HARVESTA_PREFS_SIZE=WxH`.
#[cfg(test)]
pub static TEST_WINDOW: std::sync::Mutex<Option<Vec2>> = std::sync::Mutex::new(None);
fn prefs_size_override() -> Option<Vec2> {
    #[cfg(test)]
    if let Some(s) = TEST_WINDOW.lock().ok().and_then(|g| *g) {
        return Some(s);
    }
    static ENV: std::sync::OnceLock<Option<Vec2>> = std::sync::OnceLock::new();
    *ENV.get_or_init(|| {
        let v = std::env::var("HARVESTA_PREFS_SIZE").ok()?;
        let (w, h) = v.split_once('x')?;
        Some(vec2(w.parse().ok()?, h.parse().ok()?))
    })
}

/// HV-276 (tests only): what the pages measured in the frame just drawn: (name, content width, view width). A content wider than its view
/// is something that runs off the page's right edge.
#[cfg(test)]
pub static EXTENTS: std::sync::Mutex<Vec<(String, f32, f32)>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
pub fn note_extent(tag: &str, content_w: f32, view_w: f32) {
    if let Ok(mut g) = EXTENTS.lock() {
        g.push((tag.to_string(), content_w, view_w));
    }
}

/// HV-258: keys typed in the Preferences window (the Keyboard page's Learn reads them in the main frame).
static PREF_EVENTS: std::sync::Mutex<Vec<egui::Event>> = std::sync::Mutex::new(Vec::new());
fn put_pref_events(evs: Vec<egui::Event>) {
    if evs.is_empty() {
        return;
    }
    if let Ok(mut g) = PREF_EVENTS.lock() {
        g.extend(evs);
        let n = g.len();
        if n > 64 {
            g.drain(..n - 64);
        }
    }
}
/// The keys typed in the Preferences window since the last look.
pub fn take_pref_events() -> Vec<egui::Event> {
    PREF_EVENTS.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
}

/// HV-258: the Preferences window stays above Harvesta's own window while Harvesta is in use, and is an ordinary window again
/// 400 ms after neither window has the focus (another program in front).
fn prefs_window_level(ctx: &egui::Context, root_focused: bool) {
    static STATE: std::sync::Mutex<(Option<bool>, Option<std::time::Instant>)> = std::sync::Mutex::new((None, None));
    let child_focused = ctx.input(|i| i.viewport().focused) == Some(true);
    let Ok(mut g) = STATE.lock() else { return };
    let want_top = if root_focused || child_focused {
        g.1 = None;
        true
    } else {
        let since = *g.1.get_or_insert_with(std::time::Instant::now);
        since.elapsed() < std::time::Duration::from_millis(400)
    };
    if g.0 != Some(want_top) {
        g.0 = Some(want_top);
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if want_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
    }
    if !want_top || g.1.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(450));
    }
}

impl App {
    pub fn settings_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        if !self.show_settings {
            return;
        }
        let open = true;
        let mut changed = false;
        let mut close = false;
        // HV-172: the panels' saved states and the summaries a closed panel shows
        crate::prefs_tidy::load_if_new(&self.prefs.panels);
        crate::prefs_tidy::set_summaries(crate::prefs_summary::build(self, eng));
        // what needs a new headphone stream (Output Routing > Device)
        let phones_before = (eng.routing, self.phones_device.clone());
        // colours sampled from the reference pictures of the original's Preferences
        let frame = egui::Frame::new()
            .fill(DIALOG_BG)
            .stroke(egui::Stroke::new(1.0, grey(60)))
            .inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 8 });
        // HV-047, HV-061: first start shows Preferences as a full-window setup screen, keeping the original
        // dialog's proportions (list 23.6 % of the width, 86 % of the height); otherwise it is
        // the usual floating 640 x 668 dialog.
        let full = self.prefs_full;
        let sc: f32 = if full { 1.95 } else { 1.0 };
        LAYOUT_SCALE.store(sc.to_bits(), std::sync::atomic::Ordering::Relaxed);
        let screen = ctx.content_rect();
        let (inner, pos) = if full {
            (vec2(screen.width() - 20.0, screen.height() - 4.0), Some(screen.min))
        } else {
            (vec2(640.0, 668.0), None)
        };
        // original dialog (656 px wide): list from x 10 to 165, content from x 178
        let list_w = if full { (screen.width() * 0.237).round() } else { 150.0 };
        let list_x = if full { (screen.width() * 0.015).round() - 8.0 } else { 0.0 };
        let list_gap = if full { (screen.width() * 0.02).round() } else { 10.0 };
        let title_h = if full { (screen.height() * 0.041).round() } else { 28.0 };
        let list_h = if full { (screen.height() * 0.86).round() } else { 600.0 };
        let step = list_h / if full { 31.6 } else { 31.6 };
        // the setup screen is stretched more across than down against the original dialog;
        // text is sized to keep the original's text widths (picture 3)
        let item_font = if full { (screen.height() * 0.0245).round() } else { 11.5 };
        // HV-258: the floating dialog is a real window of its own (below); `body` draws the page for it and for the first-run setup screen
        let mut body = |ui: &mut Ui, floating: bool| {
                #[cfg(test)]
                let top0 = ui.min_rect().top();
                // HV-276: the floating window is resizable: its page area, category list and page column follow the size the window has
                let (list_h, step, inner) = if floating {
                    let avail = prefs_size_override().map(|s| s - vec2(16.0, 16.0)).unwrap_or_else(|| ui.available_size());
                    ((avail.y - 44.0).max(380.0), 19.0, avail)
                } else {
                    (list_h, step, inner)
                };
                let col_w = inner.x - list_w - 18.0;
                let page_w = if floating { col_w.max(PAGE_MIN_W) } else { col_w };
                if floating {
                    // the window's own title bar and close cross are the system's; keys typed here reach the Keyboard page's Learn
                    let evs: Vec<egui::Event> = ui.ctx().input(|i| i.events.iter().filter(|e| matches!(e, egui::Event::Key { .. })).cloned().collect());
                    put_pref_events(evs);
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        close = true;
                    }
                }
                if !floating {
                // title bar: icon, left-aligned title, close cross
                let (tb, _) = ui.allocate_exact_size(vec2(inner.x, title_h), Sense::hover());
                let tb = tb.expand2(vec2(8.0, 0.0));
                ui.painter().rect_filled(tb, CornerRadius::ZERO, TITLE_BG);
                let (iw, ih) = if full { (24.0, 16.0) } else { (14.0, 12.0) };
                let icon = Rect::from_min_size(pos2(tb.left() + 10.0, tb.center().y - ih * 0.5 - if full { 4.0 } else { 0.0 }), vec2(iw, ih));
                ui.painter().rect_filled(icon, CornerRadius::from(1.0), grey(225));
                ui.painter().rect_filled(Rect::from_min_size(icon.min + vec2(2.0, 2.0), vec2(4.0, 8.0)), CornerRadius::ZERO, TITLE_BG);
                // the original's title sits a little above the bar's middle (picture 3)
                let ty = tb.center().y - if full { 4.0 } else { 0.0 };
                label(ui, pos2(icon.right() + 8.0, ty), Align2::LEFT_CENTER, "Preferences", if full { 22.0 } else { 12.5 }, Color32::WHITE);
                let xr = Rect::from_center_size(pos2(tb.right() - 18.0, tb.center().y), vec2(22.0, 22.0));
                let xresp = ui.interact(xr, ui.scope_id().with("pref_close"), Sense::click());
                let xc = if xresp.hovered() { Color32::WHITE } else { grey(175) };
                let c = xr.center();
                ui.painter().line_segment([c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)], egui::Stroke::new(1.3, xc));
                ui.painter().line_segment([c + vec2(-6.0, 6.0), c + vec2(6.0, -6.0)], egui::Stroke::new(1.3, xc));
                if xresp.clicked() {
                    close = true;
                }
                }
                ui.add_space(8.0);
                // button and field colours of the original dialog
                ui.visuals_mut().widgets.inactive.weak_bg_fill = grey(54);
                ui.visuals_mut().widgets.inactive.bg_fill = grey(53);
                ui.horizontal_top(|ui| {
                    // category list
                    ui.add_space(list_x);
                    let (list_rect, _) = ui.allocate_exact_size(vec2(list_w, list_h), Sense::hover());
                    ui.painter().rect_filled(list_rect, CornerRadius::ZERO, grey(20));
                    for (i, name) in PAGES.iter().enumerate() {
                        let ir = Rect::from_min_size(
                            pos2(list_rect.left() + 2.0, list_rect.top() + if full { 2.0 } else { 6.0 } + i as f32 * step),
                            vec2(list_rect.width() - 4.0, step - 1.0),
                        );
                        let resp = ui.interact(ir, ui.scope_id().with(("pref", i)), Sense::click());
                        let sel = self.settings_page == i;
                        if sel {
                            ui.painter().rect_filled(ir, CornerRadius::ZERO, grey(56));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(ir, CornerRadius::ZERO, grey(30));
                        }
                        let lp = pos2(ir.left() + if full { 21.0 } else { 10.0 }, ir.center().y);
                        let lc = if sel { Color32::WHITE } else { grey(175) };
                        label(ui, lp, Align2::LEFT_CENTER, *name, item_font, lc);
                        if self.prefs_marks.get(i) == Some(&true) {
                            // HV-172: a value on this page differs from the default
                            ui.painter().circle_filled(pos2(ir.right() - 10.0, ir.center().y), 2.5 * scale().max(1.0), Color32::from_rgb(0x44, 0x8b, 0xf6));
                        }
                        if resp.clicked() {
                            self.settings_page = i;
                        }
                    }
                    ui.add_space(list_gap);
                    let mut column = |ui: &mut Ui| {
                        ui.set_width(page_w);
                        ui.set_min_height(list_h);
                        if !full {
                            // HV-264: rows sit a little closer on every page (3 -> 2 px between them); the setup screen keeps its spacing
                            ui.spacing_mut().item_spacing.y = 2.0;
                        }
                        if full {
                            // the setup screen's text at the original dialog's proportions
                            for (style, size) in [(egui::TextStyle::Body, 17.5), (egui::TextStyle::Button, 17.5), (egui::TextStyle::Small, 14.0)] {
                                ui.style_mut().text_styles.insert(style, font(size));
                            }
                            ui.spacing_mut().interact_size.y = row_h();                        }
                        // HV-172: what the pages hold, read again after a change (at most twice a second)
                        let now = ui.input(|i| i.time);
                        if self.prefs_index.is_none() || (self.prefs_stale && now - self.prefs_indexed_at > 0.5) {
                            self.index_pages(ui, eng);
                            self.prefs_stale = false;
                            self.prefs_indexed_at = now;
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.prefs_query).hint_text("Search settings").desired_width(150.0 * scale()))
                                .on_hover_text("Type a word such as latency, headphones or key to find a setting on any page");
                            if !self.prefs_query.is_empty() && ui.button("Clear").clicked() {
                                self.prefs_query.clear();
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(6.0 * scale());
                                if ui.button("Collapse all").on_hover_text("Close every section on this page").clicked() {
                                    crate::prefs_tidy::expand_all(self.settings_page, false);
                                }
                                if ui.button("Expand all").on_hover_text("Open every section on this page").clicked() {
                                    crate::prefs_tidy::expand_all(self.settings_page, true);
                                }
                            });
                        });
                        // HV-276: the page area is a little shorter than the category list (the search row above it takes its own height), so the bottom
                        // bar always ends inside the window
                        let _sa = egui::ScrollArea::vertical().max_height(if floating { list_h - 24.0 } else { list_h }).show(ui, |ui| {
                            if self.prefs_query.trim().is_empty() {
                                self.page(ui, eng, &mut changed);
                            } else {
                                self.search_results(ui);
                            }
                        });
                        #[cfg(test)]
                        note_extent(PAGES.get(self.settings_page).copied().unwrap_or("?"), _sa.content_size.x, _sa.inner_rect.width());
                    };
                    if floating && col_w < PAGE_MIN_W {
                        // narrower than the page needs: the page keeps its width and the column scrolls sideways
                        egui::ScrollArea::horizontal().id_salt("pref_hscroll").auto_shrink([false, true]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
                            ui.vertical(|ui| column(ui));
                        });
                    } else {
                        ui.vertical(|ui| column(ui));
                    }
                });
                // buttons sit at the bottom edge, as in the original dialog
                let rem = ui.available_height() - 30.0;
                ui.add_space(if full && rem > 6.0 { rem } else { 6.0 });
                if full {
                    // buttons are drawn in their own layer below (bottom edge of the window)
                    return;
                }
                ui.horizontal(|ui| {
                    if !self.confirm_reset_settings {
                        let rst = egui::Button::new(egui::RichText::new("Reset Settings to Default").color(Color32::from_rgb(245, 200, 200)))
                            .fill(Color32::from_rgb(105, 34, 34));
                        if ui.add(rst).on_hover_text("Reset all preferences and layout settings to defaults").clicked() {
                            self.confirm_reset_settings = true;
                        }
                    } else {
                        ui.label(egui::RichText::new("Reset all settings?").small().color(Color32::from_rgb(240, 140, 90)));
                        let confirm = egui::Button::new(egui::RichText::new("Confirm Reset").color(Color32::WHITE))
                            .fill(Color32::from_rgb(165, 38, 38));
                        if ui.add(confirm).clicked() {
                            self.reset_settings(eng);
                            self.confirm_reset_settings = false;
                            changed = true;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_reset_settings = false;
                        }
                    }
                    ui.add_space(12.0);
                    if ui.button("   Import   ").on_hover_text("Load preferences from a file").clicked() {
                        self.want_import = true;
                    }
                    if ui.button("   Export   ").on_hover_text("Save these preferences to a file").clicked() {
                        self.want_export = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.0);
                        if ui.button("     Close     ").clicked() {
                            self.confirm_reset_settings = false;
                            close = true;
                        }
                    });
                });
                // HV-276 (tests only): the bottom bar must end inside the window: what the dialog used in height against what it has
                #[cfg(test)]
                if floating {
                    note_extent(&format!("{} (bottom bar, height)", PAGES.get(self.settings_page).copied().unwrap_or("?")), ui.min_rect().bottom() - top0, inner.y);
                }
        };
        if full {
            let mut win = egui::Window::new("Preferences").title_bar(false).frame(frame).collapsible(false).resizable(false).fixed_size(inner);
            win = match pos {
                Some(p) => win.fixed_pos(p),
                None => win.default_pos(pos2(320.0, 66.0)),
            };
            win.show(ctx, |ui| body(ui, false));
        } else {
            // screenshot runs (--screenshot takes the main window only): HARVESTA_PREFS_EMBED=1 draws the dialog inside the main window
            static EMBED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *EMBED.get_or_init(|| std::env::var_os("HARVESTA_PREFS_EMBED").is_some_and(|v| v == "1")) {
                ctx.set_embed_viewports(true);
            }
            let root_focused = ctx.input(|i| i.viewport().focused) == Some(true);
            let at = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min + vec2(80.0, 60.0)).unwrap_or(pos2(320.0, 66.0));
            let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
            let size = prefs_size_override().unwrap_or_else(|| prefs_window_size(monitor));
            let at = clamp_prefs_pos(at, size, monitor);
            let builder = egui::ViewportBuilder::default()
                .with_title("Preferences")
                .with_inner_size(size)
                .with_min_inner_size(PREFS_MIN)
                .with_resizable(true)
                .with_maximize_button(false)
                .with_minimize_button(false)
                .with_taskbar(false)
                .with_position(at);
            let mut vp_close = false;
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("decks_preferences"), builder, |ui, _class| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    vp_close = true;
                }
                ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, DIALOG_BG);
                prefs_window_level(ui.ctx(), root_focused);
                egui::Frame::new().fill(DIALOG_BG).inner_margin(egui::Margin::same(8)).show(ui, |ui| body(ui, true));
            });
            close |= vp_close;
        }
        if full {
            // Full-window setup screen: the button bar at the window's bottom edge, at the original
            // dialog's proportions (Reset 1.5-24.4 %, Import 26.2-37.2 %, Export 38.9-49.8 %,
            // Close 87.3-98.3 %), drawn in its own layer so the window edge doesn't clip it.
            let w = screen.width();
            egui::Area::new(egui::Id::unique("setup_buttons"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.left_top())
                .show(ctx, |ui| {
                    let bar = |a: f32, b: f32| {
                        Rect::from_min_max(pos2(screen.left() + w * a, screen.bottom() - 36.0), pos2(screen.left() + w * b, screen.bottom() - 10.0))
                    };
                    let strip = Rect::from_min_max(pos2(screen.left(), screen.bottom() - 40.0), screen.right_bottom());
                    ui.painter().rect_filled(strip, CornerRadius::ZERO, DIALOG_BG);
                    let pressed_style = |ui: &mut Ui, r: Rect, id: &str, text: &str, base: Color32, hover: Color32| {
                        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
                        let fill = if resp.hovered() { hover } else { base };
                        ui.painter().rect_filled(r, CornerRadius::from(1.0), fill);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font(21.0), grey(225));
                        resp.clicked()
                    };
                    let pressed = |ui: &mut Ui, r: Rect, id: &str, text: &str| {
                        pressed_style(ui, r, id, text, grey(49), grey(64))
                    };
                    if !self.confirm_reset_settings {
                        if pressed_style(ui, bar(0.015, 0.244), "p_reset", "Reset Settings to Default", Color32::from_rgb(105, 34, 34), Color32::from_rgb(138, 44, 44)) {
                            self.confirm_reset_settings = true;
                        }
                    } else {
                        if pressed_style(ui, bar(0.015, 0.145), "p_reset_ok", "Confirm Reset", Color32::from_rgb(165, 38, 38), Color32::from_rgb(195, 48, 48)) {
                            self.reset_settings(eng);
                            self.confirm_reset_settings = false;
                            changed = true;
                        }
                        if pressed(ui, bar(0.153, 0.244), "p_reset_no", "Cancel") {
                            self.confirm_reset_settings = false;
                        }
                    }
                    if pressed(ui, bar(0.262, 0.372), "p_import", "Import") {
                        self.want_import = true;
                    }
                    if pressed(ui, bar(0.389, 0.498), "p_export", "Export") {
                        self.want_export = true;
                    }
                    if pressed(ui, bar(0.873, 0.983), "p_close", "Close") {
                        self.confirm_reset_settings = false;
                        close = true;
                    }
                });
        }
        // only a change of the headphone device or of routing to or from it restarts the sound;
        // other Preferences changes reach the audio thread without a restart (HV-016 M5). The
        // sound card, driver, rate, buffer and output pairs restart it where they are set.
        let phones_now = (eng.routing, self.phones_device.clone());
        if phones_now != phones_before && (phones_before.0 == Routing::Device || phones_now.0 == Routing::Device) {
            self.restart_audio = true;
            changed = true;
        }
        if changed {
            self.prefs_stale = true;
        }
        if crate::prefs_tidy::take_dirty() {
            self.prefs.panels = crate::prefs_tidy::save();
            crate::prefs_tidy::mark_synced(&self.prefs.panels);
            changed = true;
        }
        if changed {
            self.save_settings(eng);
        }
        if close {
            self.prefs_full = false;
        }
        if !open || close {
            self.show_settings = false;
            crate::ui_deck::recheck_stems_model(crate::ui_deck::ModelCheck::PrefsClosed);
        }
    }

    fn reset_settings(&mut self, eng: &mut Engine) {
        eng.eq_type = EqType::Classic;
        eng.routing = Routing::Off;
        eng.xf_curve = 0.0;
        eng.auto_fade_secs = AUTO_FADE_SECS;
        eng.bend_sens = BEND_SENS;
        eng.beat_sync = true;
        eng.phase_sync_on_exit = true;
        eng.multicore = false;
        eng.fx.reset_prefs();
        let sides = [XfSide::Left, XfSide::Right, XfSide::Left, XfSide::Right];
        for (dk, s) in eng.decks.iter_mut().zip(sides) {
            dk.xf_side = s;
        }
        self.four_decks = false;
        self.layout = crate::app::Layout::Mixer;
        self.global = [crate::app::GlobalPanel::Fx(0), crate::app::GlobalPanel::Fx(1)];
        self.main_device = None;
        self.phones_device = None;
        // HV-047: back to "never chosen": the Xone:DB2 is set up by itself again
        self.audio_by_user = false;
        self.prefs = crate::app::Prefs::default();
        eng.snap = true;
        eng.quant = true;
        crate::ui_master::reset_mixer_settings(eng);
        self.dui.zoom = [self.prefs.default_zoom; NDECKS];
        track::set_key_open(true);
        track::set_bpm_preset(track::BPM_AUTOMATIC);
        // Browser Details, File Management and Analyze Options go back to their defaults too
        // (music folders, favorites and list columns are kept)
        let old = self.lib.prefs.clone();
        self.lib.prefs = crate::collection::BrowserPrefs {
            music_folders: old.music_folders,
            favorites: old.favorites,
            columns: old.columns,
            itunes_xml: old.itunes_xml,
            ..Default::default()
        };
        track::set_bpm_custom(85.0, 170.0);
        self.save_browser_prefs();
        self.restart_audio = true;
    }

    /// HV-172: draws every page once, out of sight, to learn what each holds: the search index, the settings counted in each
    /// panel, and which pages have a value that differs from the default. Nothing is clicked and nothing is changed.
    fn index_pages(&mut self, ui: &mut Ui, eng: &mut Engine) {
        crate::prefs_tidy::begin_collect();
        let keep = self.settings_page;
        let rect = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width().max(400.0), 20000.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).invisible().disabled());
        for p in 0..PAGES.len() {
            // Controller Manager draws its own large editor; it is found by its name
            if p == 22 {
                continue;
            }
            self.settings_page = p;
            let mut scratch = false;
            self.page(&mut child, eng, &mut scratch);
        }
        self.settings_page = keep;
        let (mut items, panels) = crate::prefs_tidy::end_collect();
        let mut counts = std::collections::HashMap::new();
        for it in &items {
            *counts.entry(it.panel_key.clone()).or_insert(0usize) += 1;
        }
        crate::prefs_tidy::set_counts(counts);
        let mut marks = vec![false; PAGES.len()];
        for p in &panels {
            if p.changed {
                marks[p.page] = true;
            }
        }
        self.prefs_marks = marks;
        for (i, name) in PAGES.iter().enumerate() {
            items.push(crate::prefs_tidy::Item { page: i, panel_key: String::new(), panel: String::new(), label: name.to_string(), extra: "page".into() });
        }
        self.prefs_index = Some((items, panels));
    }

    /// HV-172: the settings that match the search box, each a link to its page, panel and row.
    fn search_results(&mut self, ui: &mut Ui) {
        let hits = match &self.prefs_index {
            Some((items, _)) => crate::prefs_search::search(&self.prefs_query, items),
            None => Vec::new(),
        };
        if hits.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Nothing found. Try another word, or a page name.").color(TEXT_DIM));
            return;
        }
        let mut pick = None;
        for h in hits.iter().take(60) {
            let Some((items, _)) = &self.prefs_index else { return };
            let it = &items[h.item];
            let place = if it.panel.is_empty() { "page".to_string() } else { format!("{} > {}", PAGES[it.page], it.panel) };
            ui.horizontal(|ui| {
                if ui.link(if it.label.is_empty() { &it.panel } else { &it.label }).clicked() {
                    pick = Some(it.clone());
                }
                ui.label(RichText::new(place).small().color(TEXT_DIM));
            });
        }
        if let Some(it) = pick {
            if !it.panel_key.is_empty() {
                crate::prefs_tidy::open_panel(&it.panel_key);
                crate::prefs_tidy::set_target(it.page, &it.label);
            }
            self.settings_page = it.page;
            self.prefs_query.clear();
        }
    }

    fn page(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        let title = PAGES[self.settings_page];
        crate::prefs_tidy::begin_page(self.settings_page);
        match self.settings_page {
            0 => {
                let rate = eng.out_sr;
                self.page_audio(ui, rate, &mut eng.multicore, &mut eng.outputs, changed)
            }
            1 => self.page_routing(ui, eng, changed),
            5 => self.page_loading(ui, changed),
            6 => self.page_transport(ui, eng, changed),
            7 => self.page_decks(ui, changed),
            10 => self.page_mixer(ui, eng, changed),
            2 => self.page_input(ui, eng, changed),
            15 => self.page_loop_recorder(ui, eng, changed),
            22 => self.page_controller(ui),
            13 => page_effects(ui, eng, changed),
            14 => self.page_recorder(ui, eng.mixing == MixingMode::External, changed),
            20 => self.page_files(ui, changed),
            21 => self.page_analyze(ui, changed),
            8 => self.page_track_decks(ui, changed),
            11 => self.page_maximizer(ui, eng, changed),
            12 => {
                self.page_global(ui, eng, changed);
            }
            18 => self.page_browser(ui),
            19 => self.page_layouts(ui, eng, changed),
            3 => page_external_sync(ui),
            4 => page_timecode(ui),
            9 => page_remix(ui),
            16 => page_streaming(ui),
            17 => page_broadcasting(ui),
            _ => section(ui, title),
        }
        crate::prefs_tidy::end_page();
    }

    fn page_audio(&mut self, ui: &mut Ui, rate: f32, multicore: &mut bool, outputs: &mut OutputMap, changed: &mut bool) {
        if scale() > 1.0 {
            ui.add_space(-10.0);
        }
        if crate::prefs_tidy::panel(ui, "Audio Setup", true) {
            // rc.33: the sound system (ASIO / WASAPI) heads the page; it decides the device list
            self.driver_row(ui, changed);
            let drv = crate::audio::driver();
            // a new device takes effect at once (the original has no Apply button)
            let before = self.main_device.clone();
            let infos: Vec<crate::audio::DevInfo> = self.dev_infos.iter().filter(|d| d.host == drv).cloned().collect();
            row(ui, "Audio Device", |ui| {
                let default = self.default_device.clone().unwrap_or_else(|| "System default".into());
                let cur = self.main_device.clone().unwrap_or_else(|| default.clone());
                // a long name is cut at the box's edge, as in the original (picture 3)
                let fid = egui::TextStyle::Button.resolve(ui.style());
                let maxw = 250.0 * scale() - 44.0;
                let mut shown = cur.clone();
                if ui.painter().layout_no_wrap(shown.clone(), fid.clone(), TEXT).size().x > maxw {
                    while shown.len() > 4 && ui.painter().layout_no_wrap(format!("{shown}…"), fid.clone(), TEXT).size().x > maxw {
                        shown.pop();
                        while !shown.is_char_boundary(shown.len()) {
                            shown.pop();
                        }
                    }
                    shown.push('…');
                }
                egui::ComboBox::from_id_salt("main_dev")
                    .width(250.0 * scale())
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                    if ui.selectable_label(self.main_device.is_none(), format!("System default: {default}")).clicked() {
                        self.main_device = None;
                    }
                    for dname in &self.devices {
                        if ui.selectable_label(self.main_device.as_deref() == Some(dname), dname).clicked() {
                            self.main_device = Some(dname.clone());
                        }
                    }
                });
            });
            if self.main_device != before {
                self.restart_audio = true;
                self.audio_by_user = true;
                *changed = true;
            }
            self.db2_setup_row(ui, false);
            let cur_info = self.main_device.as_ref().and_then(|n| infos.iter().find(|d| &d.name == n)).cloned();
            // the rates the device offers (read once per device), as a drop-down like the original's
            let st = format!("{:.0} Hz", rate);
            let rates = match &cur_info {
                Some(d) if !d.rates.is_empty() => d.rates.clone(),
                _ => cached_rates(self.main_device.as_deref()),
            };
            row(ui, "Sample Rate", |ui| {
                egui::ComboBox::from_id_salt("sample_rate").width(160.0 * scale()).selected_text(st.clone()).show_ui(ui, |ui| {
                    if rates.is_empty() && drv == crate::audio::ASIO {
                        ui.label(NOT_YET_OPENED);
                    }
                    for &r in &rates {
                        if ui.selectable_label(rate as u32 == r, format!("{r} Hz")).clicked() && rate as u32 != r {
                            crate::audio::set_preferred_rate(r);
                            self.restart_audio = true;
                            self.audio_by_user = true;
                            *changed = true;
                        }
                    }
                });
            });
            self.channels_row(ui);
            // buffer: the frames the sound card asks for each time (set by the card, shown as the
            // original's bar + value); latency rows as in picture 3: processing = output = buffer /
            // rate, overall = both (512 frames at 48 kHz -> 10.7 + 10.7 = 21.4 ms there)
            let frames = crate::audio::buffer_frames();
            // Buffer Size is a bar the person drags where the driver allows a range (it snaps to the
            // sizes below and takes effect on release); an ASIO driver with one fixed size (the
            // Xone:DB2: 512) is set in its own control panel and the bar only shows it
            let range = cur_info.as_ref().and_then(|d| d.buffer);
            let sizes: Vec<u32> = match range {
                Some((lo, hi)) if lo < hi => [64u32, 128, 256, 384, 512, 768, 1024, 2048].into_iter().filter(|b| (lo..=hi).contains(b)).collect(),
                _ => Vec::new(),
            };
            let can_set = sizes.len() > 1;
            let want = crate::audio::preferred_buffer();
            let drag_id = ui.scope_id().with("buffer_size_drag");
            row(ui, "Buffer Size", |ui| {
                let sense = if can_set { Sense::click_and_drag() } else { Sense::hover() };
                let (r, resp) = ui.allocate_exact_size(vec2(154.0 * scale(), row_h()), sense);
                let mut pending: Option<u32> = ui.data(|d| d.get_temp(drag_id));
                if can_set {
                    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                        let f = ((p.x - r.left() - 3.0) / (r.width() - 6.0)).clamp(0.0, 1.0) * 2770.0;
                        pending = sizes.iter().copied().min_by(|a, b| (*a as f32 - f).abs().total_cmp(&(*b as f32 - f).abs()));
                        if let Some(b) = pending {
                            ui.data_mut(|d| d.insert_temp(drag_id, b));
                        }
                    }
                    if resp.drag_stopped() || resp.clicked() {
                        ui.data_mut(|d| d.remove_temp::<u32>(drag_id));
                        if let Some(b) = pending.take().filter(|&b| b != want && b != frames) {
                            crate::audio::set_preferred_buffer(b);
                            self.restart_audio = true;
                            self.audio_by_user = true;
                            *changed = true;
                        }
                    }
                }
                let shown = if can_set { pending.unwrap_or(frames) } else { frames };
                ui.painter().rect_filled(r, CornerRadius::ZERO, grey(20));
                // marker position: 512 frames sits 18.5 % along the bar in picture 3 (scale from that
                // one point, linear in frames)
                let f = shown as f32 / 2770.0;
                let hx = r.left() + 3.0 + f.clamp(0.0, 1.0) * (r.width() - 6.0);
                ui.painter().rect_filled(Rect::from_center_size(pos2(hx, r.center().y), vec2(5.0, r.height() - 6.0)), CornerRadius::from(1.0), grey(225));
                if can_set {
                    resp.on_hover_text("Drag to choose the buffer size in frames; it takes effect when you let go. A smaller buffer is quicker but needs more of the processor.");
                } else {
                    resp.on_hover_text("Set by the sound card");
                }
                ui.add_space(-ui.spacing().item_spacing.x);
                let txt = if shown > 0 { format!("{shown} samples") } else { "-".into() };
                centred_box(ui, &txt, 90.0, Color32::WHITE, DISPLAY);
                // HV-060 (asked by the user): the original's Settings button on Windows, the driver's own control panel
                if drv == crate::audio::ASIO {
                    let waiting = PANEL_ASK.with(|p| p.borrow().0.is_some());
                    let b = ui.add_enabled(!waiting, egui::Button::new("Settings"));
                    if b.on_hover_text("Opens the ASIO driver's own control panel (its buffer size and other settings). The sound is off while the panel is open.").clicked() {
                        let rx = self.audio_sys.request_control_panel();
                        PANEL_ASK.with(|p| *p.borrow_mut() = (Some(rx), None));
                    }
                }
                // rc.33 (was on the Harvesta page): back to the driver's own buffer size
                if want != 0 && ui.button("Default").on_hover_text("Back to the driver's own buffer size").clicked() {
                    crate::audio::set_preferred_buffer(0);
                    self.restart_audio = true;
                    self.audio_by_user = true;
                    *changed = true;
                }
            });
            // the control panel's answer, once it has come
            let said = PANEL_ASK.with(|p| {
                let mut p = p.borrow_mut();
                if let Some(rx) = &p.0 {
                    match rx.try_recv() {
                        Ok(r) => *p = (None, Some(r)),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => p.0 = None,
                        Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
                    }
                }
                p.1.clone()
            });
            let (panel_up, reported) = self.audio_sys.status.lock().map(|s| (s.description == crate::audio::PANEL_STATUS, s.latency)).unwrap_or_default();
            if panel_up {
                hint(ui, "The driver's control panel is open: the sound comes back when you close it.");
            } else if let Some(Err(e)) = &said {
                hint(ui, &format!("Settings: {e}."));
            }
            match range {
                Some((lo, hi)) if lo < hi => {}
                Some((lo, _)) if drv == crate::audio::ASIO => hint(ui, &format!("The {drv} driver fixes the buffer at {lo} frames; press Settings to change it in the driver's own control panel.")),
                Some((lo, _)) => hint(ui, &format!("The {drv} driver fixes the buffer at {lo} frames; change it in the driver's own control panel.")),
                None if drv == crate::audio::ASIO => hint(ui, "The ASIO driver sets the buffer size; press Settings to change it in the driver's own control panel."),
                None => {}
            }
            // HV-060: Output is the latency the driver reports when it says (ASIO), as the original
            // shows it; otherwise the buffer again
            let cols = latency_columns(frames, rate, reported);
            let col_w = [82.0, 82.0, 82.0];
            row(ui, "Latency", |ui| {
                for (i, (name, _)) in cols.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(col_w[i] * scale(), row_h() * 0.75), Sense::hover());
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, *name, font(fs(11.0)), grey(205));
                }
            });
            row(ui, "", |ui| {
                for (i, (_, v)) in cols.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(col_w[i] * scale(), row_h() * 0.75), Sense::hover());
                    let t = if frames > 0 { format!("{v:.1} ms") } else { "-".into() };
                    if i == 2 {
                        ui.painter().text(pos2(r.left() - 4.0, r.center().y), Align2::CENTER_CENTER, "=", font(fs(11.0)), grey(205));
                    }
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, t, font(fs(11.0)), grey(215));
                }
            });
            if let Some((i, o)) = reported {
                hint(ui, &reported_text(i, o, rate));
            }
            let active_dev = self.main_device.as_deref().or(self.default_device.as_deref()).unwrap_or("");
            let dev_low = active_dev.to_ascii_lowercase();
            if dev_low.contains("bluetooth") || dev_low.contains("airpods") || dev_low.contains("hands-free") || dev_low.contains("hdmi") {
                warn_hint(ui, "Warning: Bluetooth / HDMI outputs add high, variable latency and are unsuitable for beatmatching.");
            }
            let pref_rate = crate::audio::preferred_rate();
            let rate_u32 = rate.round() as u32;
            let rate_mismatch = (pref_rate > 0 && pref_rate != rate_u32) || (!rates.is_empty() && !rates.contains(&rate_u32));
            if rate_mismatch {
                let msg = if pref_rate > 0 && pref_rate != rate_u32 {
                    format!("Sample-rate mismatch: device is running at {rate_u32} Hz (preferred {pref_rate} Hz).")
                } else {
                    format!("Sample-rate notice: active rate {rate_u32} Hz differs from device list {rates:?}.")
                };
                warn_hint(ui, &msg);
            }
            // the original's other Audio Setup sections; they belong to its hardware features
            // (vertical gaps as in picture 3)
            ui.add_space(27.0 * vs());
        }
        if crate::prefs_tidy::panel(ui, "Phono / Line", false) {
            ui.add_space(13.0 * vs());
            row(ui, "Input Channel", |ui| {
                centred_box(ui, "not supported", 245.0, grey(190), DISPLAY);
            });
            ui.add_space(15.0 * vs());
        }
        if crate::prefs_tidy::panel(ui, "Routing", false) {
            ui.add_space(2.0 * vs());
            // Swap Channels (manual 6578-6580): the output pairs trade places, as if the leads were
            // swapped on the card. The four arrows swap A and B, C and D, A and C, B and D; the middle
            // button turns the four one place round. Only External mixing sends each deck to its own
            // pair, so in Internal mode a swap changes what External mode will use.
            let grid = [["A", "\u{2194}", "B"], ["\u{2195}", "\u{21bb}", "\u{2195}"], ["C", "\u{2194}", "D"]];
            const SWAPS: [[Option<Swap>; 3]; 3] = [[None, Some(Swap::AB), None], [Some(Swap::AC), Some(Swap::Rotate), Some(Swap::BD)], [None, Some(Swap::CD), None]];
            const SWAP_TIPS: [&str; 5] = [
                "Swap the output pairs of decks A and B",
                "Swap the output pairs of decks C and D",
                "Swap the output pairs of decks A and C",
                "Swap the output pairs of decks B and D",
                "Turn the output pairs one place round: A to B, B to D, D to C, C to A",
            ];
            let mut swap = None;
            for (ri, line) in grid.iter().enumerate() {
                if ri > 0 {
                    ui.add_space(2.0 * vs());
                }
                row(ui, if ri == 0 { "Swap Channels" } else { "" }, |ui| {
                    // the original's grid: three 77 px columns with 7 px gaps, starting 6 px in
                    ui.add_space(6.0 * scale() - ui.spacing().item_spacing.x);
                    ui.spacing_mut().item_spacing.x = 7.5 * scale();
                    for (ci, cell) in line.iter().enumerate() {
                        match SWAPS[ri][ci] {
                            None => {
                                let (r, _) = ui.allocate_exact_size(vec2(77.0 * scale(), row_h()), Sense::hover());
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, *cell, font(fs(12.5)), grey(90));
                            }
                            Some(sw) => {
                                let (r, resp) = ui.allocate_exact_size(vec2(77.0 * scale(), row_h()), Sense::click());
                                let hot = resp.hovered();
                                ui.painter().rect_filled(r, CornerRadius::from(1.0), if hot { grey(62) } else { FIELD });
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, *cell, font(fs(11.0)), grey(if hot { 235 } else { 205 }));
                                if resp.on_hover_text(SWAP_TIPS[sw as usize]).clicked() {
                                    swap = Some(sw);
                                }
                            }
                        }
                    }
                });
            }
            if let Some(sw) = swap {
                crate::ui_prefs2::swap_channels(outputs, sw);
                if let Some(d) = self.routed_for.clone() {
                    self.dev_mem.remember_map(&d, *outputs);
                }
                self.audio_by_user = true;
                *changed = true;
            }
        }
        if crate::prefs_tidy::panel(ui, "Built-in Soundcard", false) {
            ui.add_space(0.5 * vs());
            // the output to fall back to when the chosen Audio Device is missing (manual 6541-6591)
            row(ui, "Win Built-In", |ui| {
                let cur = crate::audio::fallback();
                egui::ComboBox::from_id_salt("fallback_dev")
                    .width(245.0 * scale())
                    .selected_text(cur.clone().unwrap_or_else(|| "Please choose...".into()))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_none(), "Please choose...").clicked() && cur.is_some() {
                            crate::audio::set_fallback(None);
                            *changed = true;
                        }
                        for dname in &self.devices {
                            if ui.selectable_label(cur.as_deref() == Some(dname), dname).clicked() && cur.as_deref() != Some(dname) {
                                crate::audio::set_fallback(Some(dname.clone()));
                                *changed = true;
                            }
                        }
                    });
            });
            ui.add_space(2.5 * vs());
            // HV-085 (rc.37): the rig guide, findable here too (it also opens on a first start and
            // from Help); it was on the Harvesta page in hv085, which rc.33 folded into these pages
        }
        if crate::prefs_tidy::panel(ui, "This Rig", false) {
            row(ui, "", |ui| {
                if ui.button("Set Up DECKS\u{2026}").on_hover_text("The guided set-up: music folders, sound card, mixer, controllers and the rest, step by step").clicked() {
                    self.open_rig_guide(0);
                    self.show_settings = false;
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Multi-Core", false) {
            ui.add_space(1.0 * vs());
            row(ui, "", |ui| {
                // each playing deck (track reading and key lock) runs on its own processor core
                *changed |= tk_check(ui, multicore, "Multi-Core Processing", 245.0)
                    .on_hover_text("Each playing deck (track reading and key lock) runs on its own processor core. Off is the safest for live use. Turn off when another real-time program needs the cores.")
                    .changed();
            });
            hint(ui, "Off is safest for live booth use; a finishing background stem job can cause a brief audio glitch when On.");
        }
        // HV-093: a graphics backend Harvesta gave up on (shown only then)
        let gone = crate::gpu::given_up(&crate::gpu::data_dir());
        if !gone.is_empty() {
            if crate::prefs_tidy::panel(ui, "Graphics", true) {
                let names: Vec<&str> = gone.iter().map(|b| crate::gpu::label(b)).collect();
                row(ui, "", |ui| {
                    ui.label(format!("{} did not draw a first frame on this computer and is turned off; DECKS uses another. To try it again, delete gpu_bad.txt in DECKS's data folder.", names.join(", ")));
                });
            }
        }
    }

    fn page_routing(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        let n = self.out_channels();
        if crate::prefs_tidy::panel(ui, "Mixing Mode", true) {
            row(ui, "", |ui| {
                let tips = [
                    ("Internal", "DECKS mixes the decks: master, headphones and record outputs."),
                    ("External", "Each deck goes to its own output pair; an outside mixer does EQ, faders and crossfader."),
                ];
                if let Some(i) = tk_radios(ui, &tips, (eng.mixing == MixingMode::External) as usize, 80.0, true) {
                    let m = if i == 1 { MixingMode::External } else { MixingMode::Internal };
                    if eng.mixing != m {
                        eng.mixing = m;
                        self.audio_by_user = true;
                        *changed = true;
                    }
                }
            });
            self.db2_setup_row(ui, true);
        }
        let before = eng.outputs;
        let dev = self.routed_for.clone().unwrap_or_else(|| "the sound card".into());
        if eng.mixing == MixingMode::External {
            let mut map = eng.outputs;
            for (name, p) in map.external_mut() {
                if crate::prefs_tidy::panel(ui, name, true) {
                    pair_rows(ui, name, p, n, None);
                }
            }
            eng.outputs = map;
            // HV-053: unassigned until the user picks a pair
            if let Some(why) = crate::outputs::preview_unassigned(eng.mixing, eng.routing, &eng.outputs) {
                hint(ui, why);
            }
            // HV-047 (asked by the user): the Xone:DB2's routing
            row(ui, "", |ui| {
                let tip = format!(
                    "A mixer with 8+ outputs: A 1/2, C 3/4, B 5/6, D 7/8.\n\n{dev} has {n} outputs. Each deck plays post deck-FX, at its gain, through its own limiter; the internal EQ, filter, faders, crossfader and master section are not used (Mixer page: External Mixing Mode options). Decks sent to the same pair are summed. Output Preview carries the Preview Player and may share a deck's pair. Output FX Return is for send effects, which need Input FX Send (not yet there); it stays silent."
                );
                if ui.button("Default routing for this card").on_hover_text(tip).clicked() {
                    let d = OutputMap::for_device(&dev, n);
                    eng.outputs.decks = d.decks;
                    eng.outputs.preview = d.preview;
                    eng.outputs.send = d.send;
                }
            });
            // HV-155: where the Loop Recorder plays
            if crate::prefs_tidy::panel(ui, "Loop Recorder output", false) {
                {
                    use crate::outputs::{loop_shared_deck, LoopOutput};
                    let mut sel = eng.ext.loop_output;
                    let free = crate::outputs::free_pair(&eng.outputs, n);
                    let name = |l: LoopOutput| match l {
                        LoopOutput::AsNow => "As now (Output Send, else the main output)".to_string(),
                        LoopOutput::Own(_) => "Its own mixer channel".to_string(),
                        LoopOutput::Deck(d) => format!("Share deck {}'s mixer channel", (b'A' + d) as char),
                        LoopOutput::Source => "Follow its source deck".to_string(),
                    };
                    row(ui, "Plays on", |ui| {
                        egui::ComboBox::from_id_salt("loop_output_choice").selected_text(name(sel)).width(300.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut sel, LoopOutput::AsNow, name(LoopOutput::AsNow));
                            let own = match sel {
                                LoopOutput::Own(p) => Some(p),
                                _ => free,
                            };
                            if let Some(p) = own {
                                if ui.selectable_label(matches!(sel, LoopOutput::Own(_)), name(LoopOutput::Own(p))).clicked() {
                                    sel = LoopOutput::Own(p);
                                }
                            } else {
                                ui.add_enabled(false, egui::Label::new("Its own mixer channel (no free output pair on this card)"));
                            }
                            for d in 0..4u8 {
                                ui.selectable_value(&mut sel, LoopOutput::Deck(d), name(LoopOutput::Deck(d)));
                            }
                            ui.selectable_value(&mut sel, LoopOutput::Source, name(LoopOutput::Source));
                        });
                    });
                    if let LoopOutput::Own(mut p) = sel {
                        pair_rows(ui, "Loop Recorder", &mut p, n, None);
                        sel = LoopOutput::Own(p);
                    }
                    // a new choice is saved at once like every other setting here (it was only saved with the next change)
                    if eng.ext.loop_output != sel {
                        *changed = true;
                    }
                    eng.ext.loop_output = sel;
                    match loop_shared_deck(sel, &eng.outputs, eng.looprec.lock_deck) {
                        Some(d) => hint(ui, &format!("The loop shares deck {}'s mixer channel: that channel's fader, EQ and mute also act on the loop. Choose its own mixer channel to play it apart from the decks.", (b'A' + d as u8) as char)),
                        None => hint(ui, "The loop plays on a mixer channel of its own: no deck's fader or EQ acts on it."),
                    }
                }
            }
        } else {
            if crate::prefs_tidy::panel(ui, "Output Monitor", true) {
                // rc.33 (was on the Harvesta page): what carries the monitor, a pair of the card, the
                // card split in two, or a second sound device
                let before_r = eng.routing;
                let before_dev = self.phones_device.clone();
                row(ui, "Monitor via", |ui| {
                    let names = |r: Routing| match r {
                        Routing::Off => "- not connected -",
                        Routing::Outputs34 => "A pair of the main sound card",
                        Routing::Split => "Split: left = shop, right = headphones (mono)",
                        Routing::Device => "A second sound device",
                    };
                    egui::ComboBox::from_id_salt("monitor").width(300.0 * scale()).selected_text(names(eng.routing)).show_ui(ui, |ui| {
                        for r in [Routing::Off, Routing::Outputs34, Routing::Split, Routing::Device] {
                            ui.selectable_value(&mut eng.routing, r, names(r));
                        }
                    });
                });
                if eng.routing == Routing::Device {
                    row(ui, "Device", |ui| {
                        let cur = self.phones_device.clone().unwrap_or_else(|| "System default".into());
                        egui::ComboBox::from_id_salt("phones_dev").width(300.0 * scale()).selected_text(cur).show_ui(ui, |ui| {
                            for dname in &self.phones_devices {
                                if ui.selectable_label(self.phones_device.as_deref() == Some(dname), dname).clicked() {
                                    self.phones_device = Some(dname.clone());
                                }
                            }
                        });
                    });
                }
                if eng.routing != before_r || self.phones_device != before_dev {
                    // the sound opens again with the new monitor routing (the old Restart button)
                    self.restart_audio = true;
                    *changed = true;
                }
                // Traktor's L / R pair and Mono: a channel chosen switches the monitor to that pair of
                // the main card, none left switches it off
                let shown = monitor_shown(eng.routing, eng.outputs.monitor);
                let mut picked = shown;
                *changed |= pair_rows(ui, "monitor_pair", &mut picked, n, Some((&mut eng.monitor_mono, "Output Monitor: merge the channels into mono")));
                if picked != shown {
                    eng.outputs.monitor = picked;
                    eng.routing = monitor_routing(picked);
                    *changed = true;
                }
            }
            if crate::prefs_tidy::panel(ui, "Output Master", true) {
                *changed |= pair_rows(ui, "master_pair", &mut eng.outputs.master, n, Some((&mut eng.master_mono, "Output Master: merge the channels into mono")));
            }
            if crate::prefs_tidy::panel(ui, "Output Record", false) {
                pair_rows(ui, "record_pair", &mut eng.outputs.record, n, None);
            }
        }
        if eng.outputs != before {
            // remembered for this card (saved with the settings), and the user's own routing
            if let Some(d) = self.routed_for.clone() {
                self.dev_mem.remember_map(&d, eng.outputs);
            }
            self.audio_by_user = true;
            *changed = true;
            // Traktor applies a new pair at once (it has no Apply button)
            if eng.mixing == MixingMode::Internal {
                self.restart_audio = true;
            }
        }
    }

    /// Audio Setup > Driver: the sound system (ASIO when this build has it, WASAPI);
    /// a change lists that driver's devices and opens its default one.
    fn driver_row(&mut self, ui: &mut Ui, changed: &mut bool) {
        let drv = crate::audio::driver();
        row(ui, "Driver", |ui| {
            egui::ComboBox::from_id_salt("audio_driver").width(160.0 * scale()).selected_text(drv.clone()).show_ui(ui, |ui| {
                for d in crate::audio::drivers() {
                    if ui.selectable_label(d == drv, &d).clicked() && d != drv {
                        crate::audio::set_driver(&d);
                        self.main_device = None;
                        self.default_device = crate::audio::default_output_label();
                        self.refresh_devices();
                        self.restart_audio = true;
                        self.audio_by_user = true;
                        *changed = true;
                    }
                }
            });
        });
    }

    /// Audio Setup > Channels: the open card's channels and format (Output Routing
    /// picks the pairs).
    fn channels_row(&mut self, ui: &mut Ui) {
        let drv = crate::audio::driver();
        let infos: Vec<crate::audio::DevInfo> = self.dev_infos.iter().filter(|d| d.host == drv).cloned().collect();
        let cur_info = self.main_device.as_ref().and_then(|n| infos.iter().find(|d| &d.name == n)).cloned();
        let (open_dev, open_ch) = self.audio_sys.status.lock().map(|s| (s.device.clone(), s.channels)).unwrap_or_default();
        row(ui, "Channels", |ui| {
            let txt = match (&cur_info, open_ch) {
                (Some(d), _) if d.outputs > 0 => format!("{} outputs, {}", d.outputs, d.format),
                (Some(d), n) if n > 0 && d.name == open_dev => format!("{n} outputs ({open_dev})"),
                (Some(_), _) => NOT_YET_OPENED.into(),
                (None, n) if n > 0 => format!("{n} outputs ({open_dev})"),
                _ => "-".into(),
            };
            let fid = egui::TextStyle::Body.resolve(ui.style());
            let maxw = 245.0 * scale() - 16.0;
            let mut shown = txt;
            if ui.painter().layout_no_wrap(shown.clone(), fid.clone(), TEXT).size().x > maxw {
                while shown.len() > 4 && ui.painter().layout_no_wrap(format!("{shown}…"), fid.clone(), TEXT).size().x > maxw {
                    shown.pop();
                    while !shown.is_char_boundary(shown.len()) {
                        shown.pop();
                    }
                }
                shown.push('…');
            }
            value_box(ui, &shown, 245.0);
        });
    }

    /// HV-047: "Use the Xone:DB2 set-up": its ASIO driver, External mixing, 48 kHz, 512 frames
    /// and A 1/2, C 3/4, B 5/6, D 7/8, and set up by itself again from now on (also after a
    /// replug). Done by `App::auto_setup_step` on the next frame.
    /// Shown only when the DB2's driver is listed unless `always` (Audio Setup keeps the
    /// original's layout on other computers).
    fn db2_setup_row(&mut self, ui: &mut Ui, always: bool) {
        let listed = self.dev_infos.iter().any(|d| d.host.eq_ignore_ascii_case(crate::outputs::DB2_HOST) && crate::outputs::is_xone_db2(&d.name));
        // HV-148: on a computer without the mixer's driver the row is not shown at all
        let _ = always;
        if !listed {
            return;
        }
        let mut clicked = false;
        row(ui, "", |ui| {
            let tip = "Back to the mixer set-up: its ASIO driver, External mixing, 48 kHz, 512 frames, Deck A on 1/2, C on 3/4, B on 5/6, D on 7/8. DECKS then sets it up by itself whenever it is plugged in, until you choose something else here.";
            let b = ui.add_enabled(listed, egui::Button::new("Use the mixer set-up"));
            clicked = b.on_hover_text(tip).on_disabled_hover_text("The mixer's ASIO driver is not listed (is it installed?).").clicked();
        });
        if clicked {
            self.db2_asked = true;
        }
        if listed {
            hint(ui, if self.audio_by_user { "Your own audio set-up is kept when the mixer is plugged in." } else { "The mixer is set up by itself when it is plugged in." });
        }
    }

    fn page_loading(&mut self, ui: &mut Ui, changed: &mut bool) {
        // manual 6717-6765; defaults from sub_140c04fe0 (Loading.Security.*, Loading.Advanced.*,
        // Transport.Synchronize.FadeMarkers, Loading.Reset.*)
        let p = &mut self.prefs;
        let mut check = |ui: &mut Ui, v: &mut bool, text: &str, tip: &str| {
            row(ui, "", |ui| {
                *changed |= ui.checkbox(v, text).on_hover_text(tip).changed();
            });
        };
        let mut flip = false;
        if crate::prefs_tidy::panel(ui, "Loading", true) {
            check(ui, &mut p.loading_only_stopped, "Loading only into stopped deck", "Prevents loading a track into a playing deck.");
            check(ui, &mut p.stop_at_end, "Stop playback at end of track", "Deck playback stops when the loaded track is at its end.");
            check(ui, &mut p.duplicate_same, "Duplicate deck when loading same track", "Copies a track and its playback position from one deck to another: drag the deck header onto the other deck, or load the same track.");
            check(ui, &mut p.load_next_at_end, "Load next at end of track", "Loads the next track of the track list when a track ends.");
            check(ui, &mut p.cue_to_load, "Initially cue to load marker", "A track cues to its Load marker when it is loaded.");
            check(ui, &mut p.cue_first_beat, "Initially cue to the first beat", "A track with no cue of its own is cued on its first beat with sound, past any silence at the start, when it is loaded.");
            check(ui, &mut p.fade_markers, "Activate fade in and fade out markers", "When a deck passes a Fade Out marker, the other deck of the pair starts from its Fade In marker (also in Cruise).");
            check(ui, &mut p.cruise_loops, "Cruise loops playlist", "Cruise starts the list again at the top.");
            // Loading to Deck (Traktor Pro 4.4.1, rc.33): which gesture loads a song's stems (a Stem
            // Deck) and which the original song; the two are mutually exclusive (manual 6745-6755)
        }
        if crate::prefs_tidy::panel(ui, "Loading to Deck", true) {
            for (label, id, stem_row) in [("Load as Stem", "load_as_stem", true), ("Load as Track", "load_as_track", false)] {
                row(ui, label, |ui| {
                    // this row's gesture is the alternative one when Load as Stem is on Shift (and so
                    // Load as Track on the default gesture), or the other way round
                    let alt = p.stem_on_alt == stem_row;
                    egui::ComboBox::from_id_salt(id).width(330.0 * scale()).selected_text(LOAD_GESTURES[alt as usize]).show_ui(ui, |ui| {
                        for (n, g) in LOAD_GESTURES.iter().enumerate() {
                            if ui.selectable_label(alt as usize == n, *g).clicked() && alt as usize != n {
                                flip = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text(if stem_row { "Selects the action for loading the Stem version of a track (a song whose stems were made)" } else { "Selects the action for loading the original track" });
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Resetting Controls", false) {
            check(ui, &mut p.reset_deck_on_load, "Reset all deck controls when loading track", "Tempo, bend, sync, key lock, Flux and loop size go back to their defaults.");
            check(ui, &mut p.reset_mixer_on_load, "Reset all mixer controls when loading track", "Gain, EQ, filter, channel volume and FX assignment go back to their defaults.");
            if flip {
                p.stem_on_alt = !p.stem_on_alt;
                *changed = true;
            }
        }
    }

    fn page_transport(&mut self, ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
        // manual 6767-6882, capture 7
        if crate::prefs_tidy::panel_eye(ui, "Tempo", Some(EYE_SHARED), true) {
            row(ui, "Set Tempo Range To", |ui| {
                let cur = eng.decks[0].range;
                egui::ComboBox::from_id_salt("tempo_range").width(60.0 * scale()).selected_text(format!("{}%", cur as i32)).show_ui(ui, |ui| {
                    for &rg in TEMPO_RANGES.iter() {
                        if ui.selectable_label(cur == rg, format!("{}%", rg as i32)).clicked() {
                            for dk in eng.decks.iter_mut() {
                                dk.range = rg;
                            }
                        }
                    }
                });
            });
            // Current Tempo Range: the deck letters over four read-only boxes
            row(ui, "", |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for d in 0..NDECKS {
                    let (r, _) = ui.allocate_exact_size(vec2(64.0 * scale(), row_h() * 0.75), Sense::hover());
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, deck_name(d), font(fs(11.0)), grey(205));
                }
            });
            row(ui, "Current Tempo Range", |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for d in 0..NDECKS {
                    centred_box(ui, &format!("{} %", eng.decks[d].range as i32), 64.0, TEXT, FIELD);
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Tempo Bend", true) {
            row(ui, "Sensitivity", |ui| {
                let mut v = eng.bend_sens as f64;
                if tk_slider(ui, &mut v, 0.0, 200.0, 1.0, true, |v| format!("{v:.0} %"), true).changed() {
                    eng.bend_sens = v as f32;
                    *changed = true;
                }
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.bend_progressive, "Tempo Bend Progressive Sensitivity", 248.0)
                    .on_hover_text("The tempo bend buttons speed up or slow down progressively while held.")
                    .changed();
            });
        }
        if crate::prefs_tidy::panel(ui, "Sync Mode", true) {
            row(ui, "", |ui| {
                if let Some(i) = tk_radios(ui, &[("Tempo Sync", ""), ("Beat Sync", "")], eng.beat_sync as usize, 110.0, true) {
                    eng.beat_sync = i == 1;
                    *changed = true;
                }
            });
            // HV-089 (the user's requirement, beyond Traktor): SYNC on the tempo master
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut eng.sync_to_clock, "SYNC on the master hands it to the Master Clock", 275.0)
                    .on_hover_text("Pressing SYNC on the deck that is tempo master makes the Master Clock the tempo master at that deck's tempo and beat. The deck turns from MASTER to SYNC and follows the clock, with the other synced decks, without a jump. The clock holds that tempo until you change it or press MASTER on a deck. Off: as in Traktor.")
                    .changed();
            });
            // HV-230 stage 2: how many loops of the Loop Decks keep their pitch (key lock) before the deck follows the tempo by speed change
            row(ui, "Loop Decks", |ui| {
                let mut v = eng.loop_kl_limit as f64;
                let r = tk_slider(ui, &mut v, 0.0, 16.0, 1.0, false, |v| if v < 0.5 { "never keep pitch".to_string() } else if v > 15.5 { "always (no limit)".to_string() } else { format!("{v:.0} loops keep pitch") }, true);
                if r.changed() {
                    eng.loop_kl_limit = v.round() as u8;
                    *changed = true;
                }
                r.on_hover_text("How many loops on the Loop Decks keep their pitch (key lock) when the tempo changes. More loops than this make the whole Loop Deck follow the tempo by plain speed change (the pitch moves with the tempo, it costs the computer almost nothing). 0: never keep the pitch. 16: no limit. The key lock button is on the Loop Deck's SYNC row; it is not shown on Micro decks.");
            });
            // Auto Master Mode (manual 6812-6824). Remix Decks are not part of this app, so that option
            // is shown on and greyed. With an external mixer every playing deck counts as on air.
            row(ui, "Auto Master Mode", |ui| {
                tk_check_off(ui, true, "Remix Decks can be Tempo Master", 275.0).on_hover_text(WHY_REMIX_TEMPO);
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut eng.on_air_master, "Only On Air Decks can be Tempo Master", 275.0)
                    .on_hover_text("In AUTO mode only decks heard on the main output (channel fader up, crossfader open) become tempo master. With an external mixer every playing deck counts as on air.")
                    .changed();
            });
        }
        if crate::prefs_tidy::panel(ui, "Key Lock", true) {
            row(ui, "Mode", |ui| {
                let tips = [("Scratch", "Key lock is off below -30 % or above +50 % speed."), ("Normal", "Key lock within the full tempo range.")];
                if let Some(i) = tk_radios(ui, &tips, !self.prefs.keylock_scratch as usize, 90.0, true) {
                    self.prefs.keylock_scratch = i == 0;
                    *changed = true;
                }
            });
            row(ui, "Appearance", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.show_result_key, "Show Resulting Key and Offset", 275.0)
                    .on_hover_text("Unchecked, the Key Lock button is blue without key information.")
                    .changed();
            });
        }
        if crate::prefs_tidy::panel(ui, "Loops", false) {
            row(ui, "Auto-Detect Size", |ui| {
                let mut v = self.prefs.autodetect_secs as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 60.0, 1.0, false, |v| format!("{v:.0} sec"), true);
                if resp.on_hover_text("Tracks shorter than this are looped as a whole when loaded.").changed() {
                    self.prefs.autodetect_secs = v as u32;
                    *changed = true;
                }
            });
        }

        if crate::prefs_tidy::panel(ui, "Play Count", false) {
            row(ui, "Min. Playtime", |ui| {
                let mut v = self.prefs.min_playtime;
                if tk_slider(ui, &mut v, 0.0, 60.0, 0.5, false, |v| format!("{v:.1} sec"), true).changed() {
                    self.prefs.min_playtime = v;
                    *changed = true;
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Beat Counter", false) {
            row(ui, "Bars per Phrase", |ui| {
                let mut v = self.prefs.bars_per_phrase as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 64.0, 1.0, false, |v| format!("{v:.0} bars"), true);
                if resp.on_hover_text("Used by the Beats and Beats to Cue fields of the deck header.").changed() {
                    self.prefs.bars_per_phrase = v as u32;
                    *changed = true;
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Mouse Control", false) {
            row(ui, "Mode", |ui| {
                let tips = [
                    ("Vinyl", "Clicking the waveform stops the track like a hand on a record; dragging scratches."),
                    ("Snap", "On a paused deck a click jumps to the nearest beat and holds like CUE; on a playing deck it jumps and plays on; right-click plays."),
                ];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.mouse_snap as usize, 90.0, true) {
                    self.prefs.mouse_snap = i == 1;
                    *changed = true;
                }
            });
            row(ui, "Touch jump lands", |ui| {
                let tips = [
                    ("Phrase start", "In Snap mode a touch on a playing deck's waveform jumps without stopping, to the nearest 32-beat phrase start of that song."),
                    ("Master phrase", "In Snap mode a touch jumps without stopping, to the place in its phrase where the playing master deck is in its own."),
                ];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.touch_master as usize, 110.0, true) {
                    self.prefs.touch_master = i == 1;
                    *changed = true;
                }
            });
            row(ui, "Touch jump phrase", |ui| {
                let tips = [("32 beats", "A touch jump lands on 8-bar phrases (default)."), ("16 beats", "A touch jump lands on 4-bar phrases.")];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.touch_phrase16 as usize, 90.0, true) {
                    self.prefs.touch_phrase16 = i == 1;
                    *changed = true;
                }
            });
        }
        if crate::prefs_tidy::panel(ui, "Cue Play (CUP) Mode", false) {
            row(ui, "Mode", |ui| {
                let tips = [("Instant", "Playback starts when CUP is clicked."), ("On Release", "Playback starts when CUP is released.")];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.cup_release as usize, 90.0, true) {
                    self.prefs.cup_release = i == 1;
                    *changed = true;
                }
            });
            // rc.33 (was on the Harvesta page): Harvesta's own, kept on Traktor's Transport page
        }
        if crate::prefs_tidy::panel(ui, "DECKS", true) {
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut eng.phase_sync_on_exit, "Phase Sync on Loop Exit", 275.0).changed();
            });
            row(ui, "Cue stab on a synced deck", |ui| {
                let tips = [
                    ("Performative", "A stab from CUE plays from the cue point and is not corrected while you hold it. PLAY, pressed during the stab, puts the deck on the beat."),
                    ("Glide", "A stab plays from the cue point at once, then the deck is pulled into step with the other deck by speeding up or slowing down (at most 6 %). A stab within an eighth of a beat is left as it is."),
                ];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.cue_stab_glide as usize, 110.0, true) {
                    self.prefs.cue_stab_glide = i == 1;
                    *changed = true;
                }
            });
        }
    }

    fn page_decks(&mut self, ui: &mut Ui, changed: &mut bool) {
        // manual 6884-6928, capture 8
        if crate::prefs_tidy::panel(ui, "Deck Flavor", false) {
            // Track Deck and Stem Deck (rc.33), Remix Deck and Live Input (HV-020)
            use crate::ui_remix::Flavor;
            let mut reqs = Vec::new();
            let mut flavor = |ui: &mut Ui, d: usize, now: Flavor| {
                let name = match now {
                    Flavor::Track => "Track Deck",
                    Flavor::Remix => "Remix Deck",
                    Flavor::Stem => "Stem Deck",
                    Flavor::Live => "Live Input",
                    Flavor::Loop => "Loop Deck",
                };
                egui::ComboBox::from_id_salt(("deck_flavor", d)).width(125.0 * scale()).selected_text(name).show_ui(ui, |ui| {
                    if ui.selectable_label(now == Flavor::Track, "Track Deck").clicked() && now != Flavor::Track {
                        reqs.push((d, Flavor::Track));
                    }
                    if ui.selectable_label(now == Flavor::Remix, "Remix Deck").on_hover_text("4 sample slots of 16 cells, played in time with the master clock").clicked() && now != Flavor::Remix {
                        reqs.push((d, Flavor::Remix));
                    }
                    if ui.selectable_label(now == Flavor::Stem, "Stem Deck").on_hover_text("Plays the song's stems; a song without stems is offered Generate Stems").clicked() && now != Flavor::Stem {
                        reqs.push((d, Flavor::Stem));
                    }
                    if ui.selectable_label(now == Flavor::Live, "Live Input").on_hover_text("Plays the Input Aux device (Preferences > Input Routing) through the deck's channel").clicked() && now != Flavor::Live {
                        reqs.push((d, Flavor::Live));
                    }
                    if crate::build_info::loop_deck_offered() && ui.selectable_label(now == Flavor::Loop, "Loop Deck").on_hover_text("The Loop Recorder in a deck: its own channel, fader and EQ").clicked() && now != Flavor::Loop {
                        reqs.push((d, Flavor::Loop));
                    }
                });
            };
            let fl: [Flavor; 4] = std::array::from_fn(|d| self.deck_flavor(d));
            for (a, b) in [(0usize, 1usize), (2, 3)] {
                row(ui, deck_name(a), |ui| {
                    flavor(ui, a, fl[a]);
                    rlabel(ui, deck_name(b), 24.0);
                    flavor(ui, b, fl[b]);
                });
            }
            if !reqs.is_empty() {
                self.rmx_ui.flavor_req.extend(reqs);
                *changed = true;
            }
        }
        if crate::prefs_tidy::panel_eye(ui, "Deck Layout", Some(EYE_LAYOUT), true) {
            row(ui, "Decks", |ui| {
                // 1, 2 or 4 decks for the active layout (4 in every layout and deck size, HV-015 D1)
                let cur = self.shown_decks() as u8;
                let name = |n: u8| if n == 1 { "1 Deck".to_string() } else { format!("{n} Decks") };
                egui::ComboBox::from_id_salt("deck_count").width(75.0 * scale()).selected_text(name(cur)).show_ui(ui, |ui| {
                    for n in [1u8, 2, 4] {
                        let ok = self.layout.deck_counts().contains(&n);
                        let r = ui.add_enabled_ui(ok, |ui| ui.selectable_label(cur == n, name(n))).inner;
                        let r = r.on_disabled_hover_text("This layout does not draw that many decks.");
                        if ok && r.clicked() {
                            self.prefs.decks = n;
                            self.sync_decks();
                            *changed = true;
                        }
                    }
                });
                self.size_combo(ui, 0, "Size A & B", changed);
            });
            row(ui, "", |ui| {
                gap(ui, 75.0);
                self.size_combo(ui, 1, "Size C & D", changed);
            });
        }
        if crate::prefs_tidy::panel_eye(ui, "Tempo Fader", Some(EYE_LAYOUT), false) {
            for (a, b) in [(0usize, 1usize), (2, 3)] {
                row(ui, "", |ui| {
                    *changed |= tk_check(ui, &mut self.prefs.tempo_fader[a], &format!("Deck {}", deck_name(a)), 125.0).changed();
                    gap(ui, 23.0);
                    *changed |= tk_check(ui, &mut self.prefs.tempo_fader[b], &format!("Deck {}", deck_name(b)), 125.0).changed();
                });
            }
        }
        if crate::prefs_tidy::panel_eye(ui, "Platter / Scope", Some(EYE_LAYOUT), false) {
            for (a, b) in [(0usize, 1usize), (2, 3)] {
                row(ui, deck_name(a), |ui| {
                    tk_combo_off(ui, "Off", 125.0).on_hover_text("Scratch control is not part of DECKS");
                    rlabel(ui, deck_name(b), 24.0);
                    tk_combo_off(ui, "Off", 125.0).on_hover_text("Scratch control is not part of DECKS");
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Waveform", true) {
            row(ui, "Grid Mode", |ui| {
                let names = ["Full", "Dim", "Ticks", "Invisible"];
                egui::ComboBox::from_id_salt("grid_mode").width(217.0 * scale()).selected_text(names[self.prefs.grid_mode.min(3) as usize]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_label(self.prefs.grid_mode as usize == i, *n).clicked() {
                            self.prefs.grid_mode = i as u8;
                            *changed = true;
                        }
                    }
                });
            });
            row(ui, "Grid Edit Contrast", |ui| {
                let mut v = self.prefs.grid_contrast as f64;
                if tk_slider(ui, &mut v, 0.0, 100.0, 1.0, false, |v| format!("{v:.0} %"), true).changed() {
                    self.prefs.grid_contrast = v as u32;
                    *changed = true;
                }
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.grid_reset_downbeat, "Grid Markers reset Downbeat", 290.0).changed();
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.minute_markers, "Show Minute Markers", 290.0).changed();
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.bar_markers, "Show Bar Markers", 290.0).changed();
            });
            // Ultraviolet, Infrared, X-Ray and Spectrum (manual 6923): one mode for the waveforms and
            // the stripes, saved in the data folder (widgets.rs)
            row(ui, "Color Mode", |ui| {
                let cur = crate::widgets::wave_mode();
                egui::ComboBox::from_id_salt("color_mode").width(217.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
                    for m in crate::widgets::WAVE_MODES {
                        if ui.selectable_label(cur == m, m.name()).clicked() {
                            crate::widgets::set_wave_mode(m);
                        }
                    }
                });
            });
            // Overview Stripe (rc.33 HV-077): Traktor 4.4.1's lists and tooltips (capture 12 Nov 2026)
        }
        if crate::prefs_tidy::panel(ui, "Overview Stripe", false) {
            let stripe: [(&str, &str, [&str; 3], &str); 2] = [
                ("Cue Point Visibility", "stripe_cue_vis", STRIPE_CUE_CHOICES, "Selects visibility of Cue Points in Grid Editing mode"),
                ("Grid Marker Visibility", "stripe_grid_vis", STRIPE_GRID_CHOICES, "Selects visibility of Grid Markers in Cue Editing mode"),
            ];
            for (i, (name, id, choices, tip)) in stripe.into_iter().enumerate() {
                let v = if i == 0 { &mut self.prefs.stripe_cue_vis } else { &mut self.prefs.stripe_grid_vis };
                row(ui, name, |ui| {
                    egui::ComboBox::from_id_salt(id).width(217.0 * scale()).selected_text(choices[(*v as usize).min(2)]).show_ui(ui, |ui| {
                        for (n, c) in choices.iter().enumerate() {
                            if ui.selectable_label(*v as usize == n, *c).clicked() && *v as usize != n {
                                *v = n as u8;
                                *changed = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text(tip);
                });
            }
        }
        if crate::prefs_tidy::panel_eye(ui, "Deck Header", Some(EYE_LAYOUT), false) {
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.show_cover, "Show Cover Art", 290.0).changed();
            });
            row(ui, "", |ui| {
                *changed |= tk_check(ui, &mut self.prefs.show_phase, "Show Phase Meter", 290.0).changed();
            });
        }
    }

    /// A deck size drop-down of Decks Layout, with its label on the left of it.
    fn size_combo(&mut self, ui: &mut Ui, pair: usize, name: &str, changed: &mut bool) {
        rlabel(ui, name, 74.0);
        let cur = self.prefs.deck_size(self.layout, pair);
        // the seven sizes of the original's list (manual 443), in every layout
        egui::ComboBox::from_id_salt(("deck_size", pair)).width(125.0 * scale()).selected_text(crate::layouts::size_label(self.layout, cur)).show_ui(ui, |ui| {
            for sz in crate::ui_deck::DECK_SIZES {
                if ui.selectable_label(cur == sz, crate::layouts::size_label(self.layout, sz)).clicked() {
                    self.set_pair_size(pair, sz);
                    *changed = true;
                }
            }
        });
    }

    fn page_track_decks(&mut self, ui: &mut Ui, changed: &mut bool) {
        // manual 6931-6970, capture 9
        if crate::prefs_tidy::panel(ui, "Deck Header", false) {
            for (r, name) in ["Top Row", "Middle Row", "Bottom Row"].iter().enumerate() {
                row(ui, name, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for c in 0..3 {
                        let cur = self.prefs.header[r][c];
                        egui::ComboBox::from_id_salt(("hdr", r, c)).width(96.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
                            for f in crate::ui_deck::HEADER_FIELDS {
                                if ui.selectable_label(cur == f, f.name()).clicked() {
                                    self.prefs.header[r][c] = f;
                                    *changed = true;
                                }
                            }
                        });
                    }
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Advanced Tabs", false) {
            for (a, b) in [(0usize, 1usize), (2, 3)] {
                row(ui, deck_name(a), |ui| {
                    for (k, d) in [a, b].into_iter().enumerate() {
                        if k == 1 {
                            rlabel(ui, deck_name(d), 24.0);
                        }
                        let cur = self.prefs.adv_tabs[d];
                        egui::ComboBox::from_id_salt(("advtab", d)).width(125.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
                            for pg in crate::ui_deck::ADV_PAGES {
                                if ui.selectable_label(cur == pg, pg.name()).clicked() {
                                    self.prefs.adv_tabs[d] = pg;
                                    *changed = true;
                                }
                            }
                        });
                    }
                });
            }
        }
        if crate::prefs_tidy::panel(ui, "Miscellaneous", true) {
            row(ui, "Track End Warning", |ui| {
                let mut v = self.prefs.warning_secs as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 120.0, 1.0, true, |v| format!("{v:.0} s"), true);
                if resp.on_hover_text("The stripe flashes red from this many seconds before the end of the track (0 = off).").changed() {
                    self.prefs.warning_secs = v as u32;
                    *changed = true;
                }
            });
            row(ui, "PlayMarker Position", |ui| {
                let mut v = self.prefs.playmarker as f64;
                let resp = tk_slider(ui, &mut v, 0.0, 100.0, 1.0, true, |v| format!("{v:.0}"), true);
                if resp.on_hover_text("0 = playhead at the far left, 50 = middle, 100 = far right.").changed() {
                    self.prefs.playmarker = v as u32;
                    *changed = true;
                }
            });
            row(ui, "Stripe View Fit", |ui| {
                let old = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = 2.0;
                tk_radio(ui, false, "Record", 110.0, false).on_hover_text(WHY_STRIPE_FIT);
                tk_radio(ui, true, "Track", 110.0, true);
                ui.spacing_mut().item_spacing.x = old;
            });
            row(ui, "Default Zoom", |ui| {
                let mut v = self.prefs.default_zoom as f64;
                let resp = tk_slider(ui, &mut v, -1.0, 1.0, 0.01, true, |v| format!("{v:.2}"), true);
                if resp.on_hover_text("-1.00 zooms out as far as possible, +1.00 zooms in as close as possible.").changed() {
                    self.prefs.default_zoom = v as f32;
                    self.dui.zoom = [self.prefs.default_zoom; NDECKS];
                    *changed = true;
                }
            });
        }
    }

    fn page_recorder(&mut self, ui: &mut Ui, external_mixing: bool, changed: &mut bool) {
        // HV-031: Source External records an input pair of the sound card (the Xone:DB2's mix as
        // it returns it over USB); the input opens with the sound card, so a change reopens it
        if crate::prefs_tidy::panel(ui, "Source", true) {
            let idle = self.recording.is_none();
            let before = (self.prefs.rec_external, self.prefs.rec_input);
            row(ui, "Source", |ui| {
                let tips = [("Internal", "Records DECKS's own mix (the record bus)"), ("External", "Records an input of the sound card, e.g. the mix of an external mixer")];
                if let Some(i) = tk_radios(ui, &tips, self.prefs.rec_external as usize, 80.0, idle) {
                    self.prefs.rec_external = i == 1;
                }
            });
            // HV-126: with an outside mixer and the recording of Harvesta's own mix, the tracklist can only go by deck play
            if crate::rectracklist::listed_by_play(external_mixing, self.prefs.rec_external) {
                hint(ui, crate::rectracklist::LISTED_BY_PLAY_HINT);
            }
            // V1+ REQ (1.1): Source External with Internal mixing records the sound card's input, not the record bus
            if let Some(h) = crate::rectracklist::external_source_hint(external_mixing, self.prefs.rec_external) {
                hint(ui, h);
            }
            row(ui, "External Input", |ui| {
                ui.add_enabled_ui(idle && self.prefs.rec_external, |ui| {
                    let name = |c: u8| format!("Input {}/{}", c as u32 + 1, c as u32 + 2);
                    egui::ComboBox::from_id_salt("rec_input").width(245.0).selected_text(name(self.prefs.rec_input)).show_ui(ui, |ui| {
                        for c in (0..16u8).step_by(2) {
                            ui.selectable_value(&mut self.prefs.rec_input, c, name(c));
                        }
                    });
                });
            });
            if (self.prefs.rec_external, self.prefs.rec_input) != before {
                *changed = true;
                self.restart_audio = true;
            }
            if self.prefs.rec_external {
                // HV-031 (asked by the user): what the External Input did when the card opened it
                let s = crate::recorder::capture_status();
                hint(ui, &if s.is_empty() { "The External Input opens with the sound card (ASIO driver).".to_string() } else { format!("External Input: {s}") });
            }
        }
        if crate::prefs_tidy::panel(ui, "File", true) {
            let dir = self.rec_dir().to_string_lossy().to_string();
            row(ui, "Directory", |ui| {
                value_box(ui, &dir, 240.0);
                if ui.button(" … ").on_hover_text("Choose the folder for recordings").clicked() {
                    self.want_rec_dir = true;
                }
            });
            let p = &mut self.prefs;
            row(ui, "Prefix", |ui| {
                *changed |= ui.add(egui::TextEdit::singleline(&mut p.rec_prefix).desired_width(240.0).hint_text("Mix")).changed();
            });
            row(ui, "Split File at Size", |ui| {
                // Traktor Pro 4.4.1 offers a list (650 MB by default); a value saved from the earlier
                // slider is shown as it is
                egui::ComboBox::from_id_salt("rec_split")
                    .width(120.0)
                    .selected_text(format!("{} MB", p.rec_split_mb))
                    .show_ui(ui, |ui| {
                        for mb in SPLIT_SIZES_MB {
                            if ui.selectable_label(p.rec_split_mb == mb, format!("{mb} MB")).clicked() {
                                p.rec_split_mb = mb;
                                *changed = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text("A recording goes on in a new file each time this size is reached (2048 MB at most).");
            });
            row(ui, "Start at the first play", |ui| {
                *changed |= ui
                    .checkbox(&mut p.rec_auto_start, "")
                    .on_hover_text("Recording starts by itself when the first deck plays, once each time DECKS runs. Off unless you turn it on. A recording always writes a tracklist and cue sheets beside the file.")
                    .changed();
            });
            if let Some(last) = self.last_recording.clone() {
                row(ui, "Last recording", |ui| {
                    value_box(ui, &last.to_string_lossy(), 240.0);
                });
            }
            // HV-031, HV-071 (asked by the user): the recording is easy to find
            row(ui, "", |ui| {
                if ui.button("Open folder").on_hover_text("Shows the recordings folder (with the last recording selected)").clicked() {
                    self.open_recordings_folder();
                }
            });
        }
    }

    /// Preferences > Browser Details (manual lines 7397-7440).
    fn page_browser(&mut self, ui: &mut Ui) {
        let before = self.lib.prefs.clone();
        let p = &mut self.lib.prefs;
        if crate::prefs_tidy::panel(ui, "Editing", true) {
            row(ui, "", |ui| {
                tk_check(ui, &mut p.inline_edit, "Allow Inline Editing in List Window", 220.0)
                    .on_hover_text("When on, double-click a tag in the track list to edit it; Enter confirms, Esc cancels.");
            });
            // HV-057: the browser's font face can be chosen (the list starts with "Default")
            row(ui, "Font & Font Size", |ui| {
                let shown = if p.font_face.is_empty() { "Default".to_string() } else { p.font_face.clone() };
                egui::ComboBox::from_id_salt("br_face").width(217.0 * scale()).selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut p.font_face, String::new(), "Default");
                    for n in crate::browser_logic::available_fonts(&crate::browser_logic::windows_fonts_dir()) {
                        ui.selectable_value(&mut p.font_face, n.to_string(), n);
                    }
                });
                egui::ComboBox::from_id_salt("br_font").width(64.0 * scale()).selected_text(format!("{}", p.font_size as i32)).show_ui(ui, |ui| {
                    for s in crate::collection::FONT_SIZES {
                        let old = p.font_size;
                        if ui.selectable_value(&mut p.font_size, s, format!("{}", s as i32)).clicked() && s != old {
                            // the row height follows the text size (it can still be set below)
                            p.row_height = crate::collection::row_for_font(p.row_height, old, s);
                        }
                    }
                });
            });
            row(ui, "List Row Height", |ui| {
                let mut v = p.row_height as f64;
                if tk_slider(ui, &mut v, 14.0, 64.0, 1.0, true, |v| format!("{v:.0} px"), true).changed() {
                    p.row_height = v as f32;
                }
            });
        }
        if crate::prefs_tidy::panel_eye(ui, "Browser Details", Some(EYE_SHARED), false) {
            for (v, name) in [
                (&mut p.show_preview, "Show Preview Player"),
                (&mut p.show_cover, "Show Cover Art"),
                (&mut p.show_favorites, "Show Playlist Favorites"),
                (&mut p.show_track_info, "Show Track Info"),
                (&mut p.show_status, "Show Status Bar/Error Messages"),
            ] {
                row(ui, "", |ui| {
                    tk_check(ui, v, name, 220.0);
                });
            }
            const KEY_HL: [&str; 4] = ["Do not color any keys", "Only color matching keys", "Also color adjacent keys", "Color all keys"];
            row(ui, "Key Highlighting", |ui| {
                egui::ComboBox::from_id_salt("br_keyhl").width(217.0 * scale()).selected_text(KEY_HL[p.key_highlight.min(3) as usize]).show_ui(ui, |ui| {
                    for (i, n) in KEY_HL.iter().enumerate() {
                        ui.selectable_value(&mut p.key_highlight, i as u8, *n);
                    }
                });
            });
            // HV-056: the reference of the key highlight is the master deck or the focused deck
            row(ui, "Key Reference", |ui| {
                let tips = [
                    ("Master Deck", "Keys that mix well with the tempo master's key are shown in colour (same key, one step on the key wheel, or the relative major / minor)."),
                    ("Deck Focus", "The reference is the focused deck's key."),
                ];
                if let Some(i) = tk_radios(ui, &tips, p.key_ref_focus as usize, 110.0, true) {
                    p.key_ref_focus = i == 1;
                }
            });
            // Beatport Search: there is no Beatport streaming here
        }
        if crate::prefs_tidy::panel(ui, "Beatport Search", false) {
            row(ui, "Results Retrieved", |ui| {
                let mut v = 100.0;
                tk_slider(ui, &mut v, 0.0, 1000.0, 1.0, true, |v| format!("{v:.0}"), false).on_hover_text(WHY_REC_LATENCY);
            });
            row(ui, "", |ui| {
                ui.label(RichText::new("For faster search choose a smaller number").color(grey(150)));
            });
        }
        if self.lib.prefs != before {
            self.save_browser_prefs();
        }
    }

    /// Preferences > File Management (manual lines 7480-7560).
    /// A new Root Dir (Preferences > File Management, and the guide's Files step): checked, then kept for the next start, when
    /// the data folder moves there safely (datafolder.rs). Nothing moves now. The answer goes to the status line.
    pub(crate) fn set_data_root(&mut self, dir: std::path::PathBuf) {
        let base = crate::datafolder::base();
        let default = crate::datafolder::new_dir(&base);
        let cur = library::data_dir();
        let ok = crate::datafolder::check_root(&dir, &cur, &default, &crate::datafolder::program_dirs(), &library::user_music_folder())
            .and_then(|t| library::check_outside_music(&t, &self.entries).map(|_| t))
            .and_then(|t| library::check_outside(&t, &self.lib.prefs.music_folders).map(|_| t))
            .and_then(|t| crate::datafolder::set_root_next(&base, &cur, &t).map_err(|e| format!("The Root Dir could not be saved ({e}).")));
        match ok {
            Ok(t) if t == cur => self.message = format!("Root Dir stays {}.", cur.to_string_lossy()),
            Ok(t) => self.message = format!("DECKS's data moves to {} at the next start.", t.to_string_lossy()),
            Err(m) => self.message = m,
        }
    }

    fn page_files(&mut self, ui: &mut Ui, changed: &mut bool) {
        let before = self.lib.prefs.clone();
        let p = &mut self.lib.prefs;
        if crate::prefs_tidy::panel(ui, "File Management", true) {
            for (v, name) in [
                (&mut p.import_at_startup, "Import Music-Folders at Startup"),
                (&mut p.read_time, "Determine track-time automatically (before analysis)"),
                (&mut p.analyze_on_import, "Analyze new imported tracks"),
                (&mut p.analyze_on_load, "Analyze new tracks when loading into deck"),
            ] {
                row(ui, "", |ui| {
                    tk_check(ui, v, name, 330.0);
                });
            }
            row(ui, "", |ui| {
                tk_check_off(ui, false, "Save created Loops and Samples automatically", 330.0).on_hover_text(WHY_LOOPS_SAVE);
            });
            // the four modes as radios, as in the original (what each does is the hover text)
        }
        if crate::prefs_tidy::panel(ui, "File structure mode", false) {
            row(ui, "", |ui| {
                let tips = [
                    "None: file names are not changed during export.",
                    "Flat: exported files are named \"01 Artist - Title\".",
                    "Artist: exported files go into a folder per artist.",
                    "Label: exported files go into a folder per label.",
                ];
                let choices: Vec<(&str, &str)> = crate::collection::FILE_STRUCTURES.iter().copied().zip(tips).collect();
                if let Some(i) = tk_radios(ui, &choices, p.file_structure.min(3), 82.0, true) {
                    p.file_structure = i;
                }
            });
            // Tag writing mode (manual 7502-7508; Traktor's three choices, in its order): Harvesta
            // never writes tags to music files (HV-050), so it is shown greyed on "Do not write any
            // tags to files" (rc.40, Harvesta-test's rc.39 screenshots)
        }
        if crate::prefs_tidy::panel(ui, "Tag writing mode", false) {
            let why = "DECKS never writes tags to your music files: it keeps what it learns in its own collection, so this stays on \"Do not write any tags to files\"";
            for (i, text) in ["Write all tags to files", "Only write custom Traktor tags", "Do not write any tags to files"].into_iter().enumerate() {
                row(ui, "", |ui| {
                    tk_radio(ui, i == 2, text, 290.0, false).on_hover_text(why);
                });
            }
        }
        let mut want_xml = false;
        let mut xml_default = false;
        if crate::prefs_tidy::panel(ui, "Directories", false) {
            let root = library::data_dir().to_string_lossy().to_string();
            // Root Dir (manual 7514): where the collection, playlists, settings, history and mappings
            // live. A new one is kept and the data folder moves there at the next start, before
            // anything reads it (datafolder.rs); never into a music folder or Program Files.
            let base = crate::datafolder::base();
            let default = crate::datafolder::new_dir(&base);
            let next = crate::datafolder::root_next(&base);
            let (mut want_root, mut reset_root) = (false, false);
            let away = next.as_ref().map_or(library::data_dir() != default, |n| *n != default);
            row(ui, "Root Dir", |ui| {
                value_box(ui, &root, 243.0);
                let tip = match &next {
                    Some(n) => format!("Choose the folder for DECKS's data. It moves to {} at the next start of DECKS.", n.to_string_lossy()),
                    None => "Choose the folder for DECKS's data (it moves there at the next start).".to_string(),
                };
                want_root = ui.button(" … ").on_hover_text(tip).clicked();
            });
            row(ui, "", |ui| {
                reset_root = ui.add_enabled(away, egui::Button::new("Default Dir")).on_hover_text(default.to_string_lossy()).clicked();
            });
            let picked = if want_root { rfd::FileDialog::new().set_title("Root Dir").pick_folder() } else if reset_root { Some(default.clone()) } else { None };
            if let Some(dir) = picked {
                self.set_data_root(dir);
            }
            // Sample Dir (manual 7515): where Samples are kept; never inside a music folder
            let sample = crate::ui_prefs2::sample_dir(&self.prefs).to_string_lossy().to_string();
            let sample_set = self.prefs.sample_dir.is_some();
            let (mut want_sample, mut reset_sample) = (false, false);
            row(ui, "Sample Dir", |ui| {
                value_box(ui, &sample, 243.0);
                want_sample = ui.button(" … ").on_hover_text("Choose the folder for Samples").clicked();
            });
            row(ui, "", |ui| {
                reset_sample = ui.add_enabled(sample_set, egui::Button::new("Default Dir")).clicked();
            });
            if want_sample {
                if let Some(dir) = rfd::FileDialog::new().set_title("Sample Dir").pick_folder() {
                    match library::check_outside_music(&dir, &self.entries).and_then(|_| library::check_outside(&dir, &self.lib.prefs.music_folders)) {
                        Ok(()) => {
                            self.prefs.sample_dir = Some(dir);
                            *changed = true;
                        }
                        Err(m) => self.message = m,
                    }
                }
            }
            if reset_sample {
                self.prefs.sample_dir = None;
                *changed = true;
            }
            // Remix Sets Dir: there are no Remix Sets in Harvesta (HV-020, later)
            let remix = crate::ui_prefs2::default_sample_dir().with_file_name("Remix Sets");
            row(ui, "Remix Sets Dir", |ui| {
                tk_field_off(ui, &remix.to_string_lossy(), 243.0).on_hover_text(WHY_REMIX_DIR);
                button_off(ui, " … ", WHY_REMIX_DIR);
            });
            row(ui, "", |ui| button_off(ui, "Default Dir", WHY_REMIX_DIR));
            let p = &mut self.lib.prefs;
            let xml = p.itunes_xml.as_ref().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "found in the Music folder".into());
            row(ui, "iTunes/Music", |ui| {
                value_box(ui, &xml, 243.0);
                want_xml = ui.button(" … ").on_hover_text("Choose the iTunes Library XML file").clicked();
            });
            // rc.33 (was on the Harvesta page): back to the iTunes library found in the Music folder
            row(ui, "", |ui| {
                xml_default = ui.button("Default Dir").on_hover_text("Back to the iTunes library found in the Music folder").clicked();
            });
        }

        if crate::prefs_tidy::panel(ui, "Music Folders", true) {
            let sel = self.lib.ui.music_folder_sel.filter(|&i| i < self.lib.prefs.music_folders.len());
            let mut new_sel = sel;
            row(ui, "", |ui| {
                egui::Frame::new().fill(grey(20)).inner_margin(4.0).show(ui, |ui| {
                    ui.set_min_size(vec2(300.0, 70.0));
                    egui::ScrollArea::vertical().id_salt("fm_folders").max_height(110.0).show(ui, |ui| {
                        if self.lib.prefs.music_folders.is_empty() {
                            ui.label(RichText::new("No music folders yet").color(TEXT_DIM));
                        }
                        for (i, f) in self.lib.prefs.music_folders.iter().enumerate() {
                            if ui.selectable_label(sel == Some(i), f.to_string_lossy()).clicked() {
                                new_sel = Some(i);
                            }
                        }
                    });
                });
            });
            let (mut add, mut del, mut change) = (false, false, false);
            row(ui, "", |ui| {
                add = ui.button("Add...").on_hover_text("Subfolders are included. \"Import Music-Folders at Startup\" imports new files from these folders each time DECKS starts.").clicked();
                del = ui.add_enabled(sel.is_some(), egui::Button::new("Delete")).clicked();
                change = ui.add_enabled(sel.is_some(), egui::Button::new("Change...")).clicked();
            });
            self.lib.ui.music_folder_sel = new_sel;
            if xml_default {
                self.lib.prefs.itunes_xml = None;
                self.lib.itunes_tried = false;
                self.lib.itunes = None;
                self.save_browser_prefs();
            }
            if want_xml {
                self.lib.dlg.file_req = Some(crate::ui_dialogs::FileReq::ITunesXml);
            }

            if add {
                self.lib.dlg.file_req = Some(crate::ui_dialogs::FileReq::AddMusicFolder);
            }
            if let (true, Some(i)) = (del, sel) {
                self.lib.prefs.music_folders.remove(i);
                self.lib.ui.music_folder_sel = None;
            }
            if let (true, Some(i)) = (change, sel) {
                self.lib.dlg.file_req = Some(crate::ui_dialogs::FileReq::ChangeMusicFolder(i));
            }
        }
        if crate::prefs_tidy::panel(ui, "Advanced", false) {
            row(ui, "", |ui| {
                tk_check(ui, &mut self.lib.prefs.consistency_on_startup, "Show Consistency Check Report on Startup", 330.0);
            });
        }
        // HV-150: turning the whole-library analysis on shows its cost first
        if !before.analyze_on_import && self.lib.prefs.analyze_on_import {
            self.lib.prefs.analyze_on_import = false;
            self.lib.import_confirm = Some(crate::browser_logic::ImportConfirm::TurnOn(self.entries.len()));
        }
        if self.lib.prefs != before {
            self.save_browser_prefs();
        }
        // HV-175: an older Harvesta left in Program Files, removable later (asks first)
        crate::ui_oldcopy::row(ui);
    }

    /// Preferences > Analyze Options (manual lines 7565-7602). BPM Range: Automatic (Traktor's
    /// default, rc.40), the tempo presets the user asked for, and Custom (Min / Max).
    fn page_analyze(&mut self, ui: &mut Ui, changed: &mut bool) {
        let before = self.lib.prefs.clone();
        if crate::prefs_tidy::panel(ui, "Analyze Options", true) {
            let presets = track::BPM_PRESETS;
            let cur = track::bpm_preset();
            let name = |i: usize| match i {
                i if i < presets.len() => presets[i].0.to_string(),
                track::BPM_AUTOMATIC => "Automatic".to_string(),
                _ => "Custom (Min / Max)".to_string(),
            };
            row(ui, "BPM Range", |ui| {
                egui::ComboBox::from_id_salt("bpm_range").width(245.0 * scale()).selected_text(name(cur)).show_ui(ui, |ui| {
                    // Traktor Pro 4.4.1's default, first in its list (rc.40, the user's "Build Automatic")
                    if ui
                        .selectable_label(cur == track::BPM_AUTOMATIC, "Automatic")
                        .on_hover_text("Finds each song's tempo between 55 and 240 BPM, preferring tempos near 125 where half and double are as likely: Drum and Bass at 174 rather than 87, hip-hop at 90 rather than 180")
                        .clicked()
                        && cur != track::BPM_AUTOMATIC
                    {
                        track::set_bpm_preset(track::BPM_AUTOMATIC);
                        *changed = true;
                    }
                    // rc.33: the custom Min / Max range is the last choice (was on the Harvesta page)
                    for i in 0..=presets.len() {
                        if ui.selectable_label(cur == i, name(i)).clicked() && cur != i {
                            track::set_bpm_preset(i);
                            *changed = true;
                        }
                    }
                });
            });
            let custom = cur == presets.len();
            if custom {
                let (mut lo, mut hi) = track::bpm_custom();
                let mut moved = false;
                row(ui, "", |ui| {
                    ui.label("Min");
                    moved |= ui.add(egui::DragValue::new(&mut lo).range(40.0..=250.0).speed(1.0)).changed();
                    ui.label("Max");
                    moved |= ui.add(egui::DragValue::new(&mut hi).range(41.0..=300.0).speed(1.0)).changed();
                });
                if moved {
                    track::set_bpm_custom(lo, hi);
                    *changed = true;
                }
            }

            const MARKERS: [&str; 3] = ["No Markers", "Only Grid Marker", "Grid Marker and Cue Point"];
            let p = &mut self.lib.prefs;
            row(ui, "Automatic Markers", |ui| {
                egui::ComboBox::from_id_salt("an_markers").width(245.0 * scale()).selected_text(MARKERS[p.auto_markers.min(2) as usize]).show_ui(ui, |ui| {
                    for (i, n) in MARKERS.iter().enumerate() {
                        ui.selectable_value(&mut p.auto_markers, i as u8, *n);
                    }
                });
            });
        }
        if crate::prefs_tidy::panel(ui, "Musical Key", false) {
            // shown in the original's order: Musical, Musical (all sharps), Open Key
            let km = track::key_mode();
            row(ui, "Displayed in DECKS", |ui| {
                egui::ComboBox::from_id_salt("key_disp").width(245.0 * scale()).selected_text(track::KEY_MODES[km.min(2) as usize]).show_ui(ui, |ui| {
                    for m in [1u8, 2, 0] {
                        if ui.selectable_label(km == m, track::KEY_MODES[m as usize]).clicked() && km != m {
                            track::set_key_mode(m);
                            *changed = true;
                        }
                    }
                });
            });
            // HV-101: the notation of the keys in an export, apart from the one shown
            let ke = track::key_export_mode();
            row(ui, "Written to exports", |ui| {
                egui::ComboBox::from_id_salt("key_export").width(245.0 * scale()).selected_text(track::KEY_MODES[ke.min(3) as usize]).show_ui(ui, |ui| {
                    for m in [1u8, 2, 0, 3] {
                        if ui.selectable_label(ke == m, track::KEY_MODES[m as usize]).clicked() && ke != m {
                            track::set_key_export_mode(m);
                            *changed = true;
                        }
                    }
                });
            });
            // Written to File Tags: Harvesta never writes tags to music files (HV-050)
            // rc.33 (review 13.7): the list opens and shows Traktor's four choices, each greyed
            row(ui, "Written to File Tags", |ui| {
                egui::ComboBox::from_id_salt("key_tags").width(245.0 * scale()).selected_text("Open Key").show_ui(ui, |ui| {
                    for n in KEY_TAG_CHOICES {
                        ui.add_enabled_ui(false, |ui| ui.selectable_label(n == "Open Key", n)).inner.on_disabled_hover_text(NO_TAG_WRITES);
                    }
                })
                .response
                .on_hover_text(NO_TAG_WRITES);
            });
        }
        self.stems_settings_section(ui, changed);
        if crate::prefs_tidy::panel(ui, "Advanced", false) {
            // Experimental: the vocal model, kept as it was (never remove an option); last in the block so HV-172's Experimental panel can take it
            row(ui, "Experimental", |ui| {
                let before = self.prefs.stems_vocal;
                ui.radio_value(&mut self.prefs.stems_vocal, false, "Standard").on_hover_text("HT-Demucs alone. Standard scored better on both quality tests (MUSDB18 and against Traktor 4).");
                ui.radio_value(&mut self.prefs.stems_vocal, true, "Vocal model (slower)").on_hover_text("HT-Demucs, with the vocals from its fine-tuned vocal model (about twice as long to make).");
                if self.prefs.stems_vocal != before {
                    *changed = true;
                }
            });
        }
        if self.lib.prefs != before || *changed {
            self.save_browser_prefs();
        }
    }

    /// Preferences > Analyze Options > Stem Separation, all in one place (HV-145; HV-172 wraps it in a collapsible panel).
    fn stems_settings_section(&mut self, ui: &mut Ui, changed: &mut bool) {
        // Stem Separation: no stems are generated here
        if crate::prefs_tidy::panel(ui, "Stem Separation", false) {
            let stems_loc = crate::stems::cache_dir().to_string_lossy().to_string();
            let stems_set = self.prefs.stems_dir.is_some();
            let (mut want_stems, mut reset_stems) = (false, false);
            // HV-267: the location and its Default Dir button on one row
            row(ui, "Stem Files Location", |ui| {
                value_box(ui, &stems_loc, 190.0);
                want_stems = ui.button(" … ").on_hover_text(WHY_STEMS_DIR).clicked();
                reset_stems = ui.add_enabled(stems_set, egui::Button::new("Default Dir")).clicked();
            });
            if want_stems {
                if let Some(dir) = rfd::FileDialog::new().set_title("Stem Files Location").pick_folder() {
                    match library::check_outside_music(&dir, &self.entries).and_then(|_| library::check_outside(&dir, &self.lib.prefs.music_folders)) {
                        Ok(()) => {
                            crate::stems::set_store_override(Some(dir.clone()));
                            self.prefs.stems_dir = Some(dir);
                            *changed = true;
                        }
                        Err(m) => self.message = m,
                    }
                }
            }
            if reset_stems {
                crate::stems::set_store_override(None);
                self.prefs.stems_dir = None;
                *changed = true;
            }
            sub_title(ui, "Backend & quality");
            let det = cached_stem_backends();
            let photon_line = match &det.photon {
                Some(ph) if ph.has_models() => {
                    let gpu = if ph.available_backends.is_empty() { "CPU".to_string() } else { ph.available_backends.join(", ") };
                    format!("Photon: ready ({} models, {gpu})", ph.model_file_count)
                }
                Some(ph) => format!("Photon: runtime found ({}), awaiting models", ph.models_dir.display()),
                None => "Photon: not installed".to_string(),
            };
            let onnx_line = if crate::stems::onnx_models_ready() {
                "ONNX: HT-Demucs ready".to_string()
            } else {
                "ONNX: models not installed".to_string()
            };
            row(ui, "Detected Backends", |ui| {
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(photon_line).small()).wrap());
                    ui.add(egui::Label::new(egui::RichText::new(onnx_line).small()).wrap());
                });
            });
            row(ui, "Separation Backend", |ui| {
                let cur = self.prefs.stems_backend;
                egui::ComboBox::from_id_salt("stems_backend")
                    .width(245.0 * scale())
                    .selected_text(cur.label())
                    .show_ui(ui, |ui| {
                        for b in crate::stems::StemsBackend::ALL {
                            if ui.selectable_label(cur == b, b.label()).clicked() && cur != b {
                                self.prefs.stems_backend = b;
                                *changed = true;
                            }
                        }
                    });
            });
            row(ui, "Stem Model", |ui| {
                let cur = self.prefs.stems_algorithm;
                egui::ComboBox::from_id_salt("stems_algorithm")
                    .width(245.0 * scale())
                    .selected_text(cur.label())
                    .show_ui(ui, |ui| {
                        for algo in crate::stems::SELECTABLE_ALGORITHMS {
                            if ui.selectable_label(cur == algo, algo.label()).clicked() && cur != algo {
                                self.prefs.stems_algorithm = algo;
                                *changed = true;
                            }
                        }
                    });
            });
            let photon_wanted = self.prefs.stems_backend == crate::stems::StemsBackend::Photon
                || self.prefs.stems_algorithm == combine_engine::stems::StemAlgorithm::DrumSep;
            if photon_wanted && !crate::stems::photon_ready() {
                warn_hint(ui, "Warning: Photon / DrumSep selected, but Photon is not ready. Live stems automatically fall back to ONNX (Auto) — install Photon via Combine Package Manager -> Stems & Packs.");
            }
            row(ui, "Stem De-Bleed", |ui| {
                let cur = self.prefs.stems_debleed;
                egui::ComboBox::from_id_salt("stems_debleed")
                    .width(245.0 * scale())
                    .selected_text(cur.label())
                    .show_ui(ui, |ui| {
                        for &preset in combine_engine::stems::DeBleedPreset::ALL {
                            if ui.selectable_label(cur == preset, preset.label()).clicked() && cur != preset {
                                self.prefs.stems_debleed = preset;
                                *changed = true;
                            }
                        }
                    });
            });
            // HV-145: two settings replace the old stem options (Make stems live, Keep stems compact)
            sub_title(ui, "Making stems");
            row(ui, "Speed while playing", |ui| {
                let before = self.prefs.stems_speed;
                for sp in [StemSpeed::Instant, StemSpeed::Live, StemSpeed::Wait] {
                    ui.radio_value(&mut self.prefs.stems_speed, sp, sp.label()).on_hover_text(sp.help());
                }
                if self.prefs.stems_speed != before {
                    *changed = true;
                }
            });
            row(ui, "Saved format", |ui| {
                let before = self.prefs.stems_compact;
                ui.radio_value(&mut self.prefs.stems_compact, false, "16-bit FLAC")
                    .on_hover_text("Stems are kept as 16-bit FLAC at the song's own sample rate: about 16 MB per minute of song, the best quality.");
                ui.radio_value(&mut self.prefs.stems_compact, true, "Compact")
                    .on_hover_text("Stems made from now on are kept as small masks and made again from the song when it loads: about 16 times smaller (a 6-minute song about 6 MB instead of about 95 MB), with a little more bleed. Stems already made are not changed.");
                if self.prefs.stems_compact != before {
                    *changed = true;
                }
            });
            // HV-222: fewer threads for the separation
            row(ui, "", |ui| {
                let before = self.prefs.stems_eco;
                ui.checkbox(&mut self.prefs.stems_eco, "Eco stems (fewer threads)")
                    .on_hover_text("Makes stems on at most 4 threads: less heat and processor load, but a song takes about a fifth longer (about 85 seconds instead of 70 for 5 minutes on an 8-core machine). The stems are the same. Applies to the next song made. Off by default.");
                if self.prefs.stems_eco != before {
                    *changed = true;
                }
            });
            // HV-084: the whole library, in the background
            row(ui, "", |ui| {
                // HV-146: off by default; switching it on first shows the size and time warning and stays off unless confirmed
                let mut on = self.prefs.stems_library;
                let r = ui.checkbox(&mut on, "Make stems for the whole library")
                    .on_hover_text("Songs without stems are queued one at a time and made while no deck plays (a song takes a few minutes; a big library takes days, so leave DECKS open overnight). Remove Stems on a song keeps it out of this until DECKS restarts.");
                if r.changed() {
                    if on {
                        self.ask_stems_library();
                    } else {
                        self.prefs.stems_library = false;
                        *changed = true;
                        self.stems_lib_at = None;
                    }
                }
            });
            // HV-173: the library's own songs can be compact (a cheap default for a big library); compact stems can be redone later
            row(ui, "", |ui| {
                let before = self.prefs.stems_library_compact;
                ui.checkbox(&mut self.prefs.stems_library_compact, "Songs the library option makes are compact")
                    .on_hover_text("Songs made by 'Make stems for the whole library' are kept as small masks (about 1 MB a minute instead of 16). Songs you ask for yourself follow Saved format. Compact stems can be made again as 16-bit FLAC with Upgrade below.");
                if self.prefs.stems_library_compact != before {
                    *changed = true;
                }
            });
            row(ui, "", |ui| {
                let (n, _) = self.stems_store_info().compact;
                ui.label(egui::RichText::new(format!("Compact stems in the store: {n} song{}.", if n == 1 { "" } else { "s" })).small());
                if ui.add_enabled(n > 0 && crate::stems::can_separate(), egui::Button::new("Upgrade to 16-bit FLAC…")).on_hover_text("Makes them again at the best quality, one song at a time and only while no deck plays. It shows the time and disk it takes first; the compact stems stay until the new ones are checked.").clicked() {
                    self.ask_stems_upgrade();
                }
            });
            // HV-146: what the stems use on the disk, and a way to look at it
            sub_title(ui, "Stems on the disk");
            row(ui, "", |ui| {
                let info = self.stems_store_info();
                let free = crate::syscheck::free_space(&info.dir);
                ui.vertical(|ui| {
                    for l in crate::stems_store::storage_lines(&info, free) {
                        ui.label(egui::RichText::new(l).small());
                    }
                });
                if ui.small_button("Open folder").on_hover_text("DECKS's own stems folder (DECKS's data only; no music file is in it)").clicked() {
                    let _ = std::fs::create_dir_all(&info.dir);
                    let _ = std::process::Command::new("explorer").arg(&info.dir).spawn();
                }
            });
            let note = if crate::stems::can_separate() {
                "Generate Stems (track or playlist menu) separates tracks while no deck plays."
            } else {
                "Stem models are not installed: download in Preferences > Stems model below or Combine Package Manager -> Stems & Packs."
            };
            hint(ui, note);
            // HV-121: the stems model is its own hash-checked download
            sub_title(ui, "Stems model");
            row(ui, "", |ui| {
                let dl = crate::model_dl::global();
                let st = dl.state();
                if st == crate::model_dl::ModelState::UpToDate {
                    crate::ui_deck::model_download_may_have_finished();
                }
                let busy = matches!(st, crate::model_dl::ModelState::Checking | crate::model_dl::ModelState::Downloading { .. });
                // like the updater (HV-118): not while a deck plays or DJ power mode is on
                let waiting = crate::update::busy();
                if ui.add_enabled(!busy && !waiting, egui::Button::new("Download stem model")).on_hover_text("Fetches the stems model (~475 MB, 33 files) into DECKS's data folder, checks hashes, and keeps them unless updated. Or install via Combine Package Manager -> Stems & Packs. Not while a deck plays or DJ power mode is on.").clicked() {
                    dl.download();
                }
                if st != crate::model_dl::ModelState::Idle {
                    ui.label(egui::RichText::new(st.text()).small());
                }
                if busy {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                }
            });
            // portable stems: made on another computer, exported there (playlist menu > Export Stems…)
            row(ui, "", |ui| {
                if ui.button("Import Stems…").on_hover_text("Copies stems exported on another computer (a folder or USB stick) into DECKS's data folder; stems of a song that differs here are skipped").clicked() {
                    self.import_stems();
                }
            });
        }
    }
}

/// Preferences > Effects (manual 7236-7286).
fn page_effects(ui: &mut Ui, eng: &mut Engine, changed: &mut bool) {
    // manual 7236-7286, capture 14: two units to a row
    let n = eng.fx.count();
    if crate::prefs_tidy::panel(ui, "FX Unit Routing", true) {
        for (a, b) in [(0usize, 1usize), (2, 3)] {
            row(ui, &format!("FX{}", a + 1), |ui| {
                for (k, u) in [a, b].into_iter().enumerate() {
                    if k == 1 {
                        rlabel(ui, &format!("FX{}", u + 1), 36.0);
                    }
                    ui.add_enabled_ui(u < n, |ui| {
                        let cur = eng.fx.units[u].routing;
                        egui::ComboBox::from_id_salt(("fx_routing", u)).width(100.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
                            for r in [fx::FxRouting::Insert, fx::FxRouting::Send, fx::FxRouting::PostFader] {
                                if r == fx::FxRouting::Send {
                                    ui.add_enabled_ui(false, |ui| ui.selectable_label(false, "Send")).inner.on_disabled_hover_text(WHY_SEND);
                                } else if ui
                                    .selectable_label(cur == r, r.name())
                                    .on_hover_text(if r == fx::FxRouting::Insert {
                                        "The unit sits right before the channel filter."
                                    } else {
                                        "After the channel fader, so it is still heard with the fader down."
                                    })
                                    .clicked()
                                {
                                    eng.fx.units[u].routing = r;
                                    *changed = true;
                                }
                            }
                        });
                    });
                }
            });
        }
        row(ui, "", |ui| {
            let choices = [("2 FX Units", ""), ("4 FX Units", "")];
            if let Some(i) = tk_radios(ui, &choices, eng.fx.four as usize, 85.0, true) {
                eng.fx.four = i == 1;
                if i == 0 {
                    eng.fx.shown = [0, 1];
                }
                *changed = true;
            }
        });
        row(ui, "", |ui| {
            *changed |= tk_check(ui, &mut eng.fx.restore_on_switch, "Restore parameters when switching FX", 250.0).changed();
        });
    }
    if crate::prefs_tidy::panel(ui, "FX Panel Mode", true) {
        for (a, b) in [(0usize, 1usize), (2, 3)] {
            row(ui, &format!("FX{}", a + 1), |ui| {
                for (k, u) in [a, b].into_iter().enumerate() {
                    if k == 1 {
                        rlabel(ui, &format!("FX{}", u + 1), 36.0);
                    }
                    ui.add_enabled_ui(u < n, |ui| {
                        let cur = eng.fx.units[u].mode;
                        // Single, Group or the Pattern Player (rc.41; manual 2808-2812)
                        egui::ComboBox::from_id_salt(("fx_mode", u)).width(110.0 * scale()).selected_text(cur.name()).show_ui(ui, |ui| {
                            for m in [fx::FxMode::Single, fx::FxMode::Group, fx::FxMode::PatternPlayer] {
                                if ui.selectable_label(cur == m, m.name()).clicked() {
                                    eng.fx.set_mode(u, m);
                                    *changed = true;
                                }
                            }
                        });
                    });
                }
            });
        }
    }
    if crate::prefs_tidy::panel(ui, "FX Pre-Selection", false) {
        // the selected line of each column is kept in the window's memory
        let id_av = ui.scope_id().with("fx_presel_av");
        let id_pre = ui.scope_id().with("fx_presel_pre");
        let mut sel_av: Option<fx::FxKind> = ui.data(|d| d.get_temp(id_av)).flatten();
        let mut sel_pre: Option<fx::FxKind> = ui.data(|d| d.get_temp(id_pre)).flatten();
        let available: Vec<fx::FxKind> = fx::ALL_FX.iter().copied().filter(|k| !eng.fx.presel.contains(k)).collect();
        let presel = eng.fx.presel.clone();
        // Add and Remove above the two lists, Move Up and Move Down below them (capture 14)
        row(ui, "", |ui| {
            gap(ui, 84.0);
            if ui.add_enabled(sel_av.is_some_and(|k| available.contains(&k)), egui::Button::new("Add").min_size(vec2(77.0 * scale(), 0.0))).on_hover_text("Only the Pre-Selected Effects appear in the FX units' effect menus, in this order.").clicked() {
                if let Some(k) = sel_av.take() {
                    eng.fx.presel.push(k);
                    *changed = true;
                }
            }
            let pos = sel_pre.and_then(|k| eng.fx.presel.iter().position(|&x| x == k));
            if ui.add_enabled(pos.is_some(), egui::Button::new("Remove").min_size(vec2(77.0 * scale(), 0.0))).clicked() {
                if let Some(i) = pos {
                    eng.fx.presel.remove(i);
                    sel_pre = None;
                    *changed = true;
                }
            }
        });
        row(ui, "", |ui| {
            let list = |ui: &mut Ui, title: &str, items: &[fx::FxKind], sel: &mut Option<fx::FxKind>, salt: &str| {
                egui::Frame::new().fill(grey(20)).inner_margin(2.0).show(ui, |ui| {
                    ui.set_min_size(vec2(158.0 * scale(), 205.0));
                    egui::ScrollArea::vertical().id_salt(salt).max_height(205.0).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(158.0 * scale());
                            // HV-266: smaller text and tighter lines in the two FX pre-selection lists
                            for style in [egui::TextStyle::Body, egui::TextStyle::Button] {
                                ui.style_mut().text_styles.insert(style, font(fs(10.0)));
                            }
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.spacing_mut().button_padding.y = 1.0;
                            ui.label(RichText::new(title).strong().color(grey(205)));
                            for &k in items {
                                if ui.selectable_label(*sel == Some(k), k.name()).clicked() {
                                    *sel = Some(k);
                                }
                            }
                        });
                    });
                });
            };
            list(ui, "Available Effects", &available, &mut sel_av, "fx_av_list");
            list(ui, "Pre-Selected Effects", &presel, &mut sel_pre, "fx_pre_list");
        });
        let pos = sel_pre.and_then(|k| eng.fx.presel.iter().position(|&x| x == k));
        row(ui, "", |ui| {
            gap(ui, 252.0);
            if ui.add_enabled(pos.is_some_and(|i| i > 0), egui::Button::new("Move Up").min_size(vec2(77.0 * scale(), 0.0))).clicked() {
                if let Some(i) = pos {
                    eng.fx.presel.swap(i, i - 1);
                    *changed = true;
                }
            }
        });
        row(ui, "", |ui| {
            gap(ui, 252.0);
            if ui.add_enabled(pos.is_some_and(|i| i + 1 < eng.fx.presel.len()), egui::Button::new("Move Down").min_size(vec2(77.0 * scale(), 0.0))).clicked() {
                if let Some(i) = pos {
                    eng.fx.presel.swap(i, i + 1);
                    *changed = true;
                }
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(id_av, sel_av);
            d.insert_temp(id_pre, sel_pre);
        });
    }
    if crate::prefs_tidy::panel(ui, "Advanced", false) {
        for (label, flag) in [("Ramp Delay: Traktor port", &fx::PORT_RAMP), ("Tape Delay: Traktor port", &fx::PORT_TAPE)] {
            row(ui, "", |ui| {
                let mut on = flag.load(std::sync::atomic::Ordering::Relaxed);
                if tk_check(ui, &mut on, label, 250.0).changed() {
                    flag.store(on, std::sync::atomic::Ordering::Relaxed);
                    *changed = true;
                }
            });
        }
    }
}

#[cfg(test)]
mod why_tests {
    use super::*;
    /// HV-194 (2): every greyed item's reason says when it comes: a release word, "not scheduled for a release yet" or "not planned".
    #[test]
    fn every_greyed_reason_names_its_release_or_says_not_planned() {
        let reasons = [WHY_SEND, WHY_NI_MIXER, WHY_FULLSCREEN, WHY_USAGE, WHY_INPUT_DECK, SYNC_PAGE_NOTE, WHY_STRIPE_FIT, WHY_REC_LATENCY, WHY_LOOPS_SAVE, WHY_REMIX_DIR, WHY_REMIX_TEMPO, WHY_SYNC, WHY_TIMECODE];
        for w in reasons {
            let l = w.to_lowercase();
            assert!(l.contains("not planned") || l.contains("not scheduled for a release"), "no release or 'not planned': {w}");
        }
        for w in [later_version("X"), not_in_harvesta("Remix Decks", "not scheduled for a release yet")] {
            assert!(!w.contains("later version;") && !w.contains("planned for a later"), "{w}");
        }
        assert!(!reasons.iter().any(|w| w.to_lowercase().contains("four")), "wording: no 'four' near decks or mixer");
    }
}
