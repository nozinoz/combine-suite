//! HV-065: automatic visual regression tests, run by `cargo test`.
//!
//! The screen is drawn with no window, no GPU and no sound card: the real `App` runs on an egui
//! `Context` (eframe's test constructors), and its shapes are tessellated and filled into a pixel
//! buffer by the small software rasteriser below (egui's blending is plain premultiplied
//! "source over" in gamma space, which is easy to match). Regions listed in
//! `reference/visual/regions.toml` are cut out of the render and compared two ways:
//!
//! 1. against the Traktor 4.4.1 capture (the parity check: per-channel tolerance, a maximum
//!    share of differing pixels, text boxes counted separately);
//! 2. against Harvesta's own accepted render of the region (`reference/visual/golden/<id>.png`,
//!    tight), so any change to the drawing shows up and has to be accepted on purpose.
//!
//! On a failure the reference crop, the render crop and a diff image go to a temp folder and the
//! test prints the path and the share of differing pixels. Environment variables:
//! - `HARVESTA_ACCEPT_BASELINE=all` (or a comma list of region ids): write the golden crops of
//!   those regions from the current render. Never done by a normal run.
//! - `HARVESTA_VISUAL_ONLY=id1,id2`: run only those regions.
//! - `HARVESTA_VISUAL_DUMP=<folder>`: also save every full render there (to pick new rectangles).
//! - `HARVESTA_VISUAL_TIMEOUT=<seconds>`: per render (default 180); a render that cannot finish
//!   fails the test with a message instead of hanging.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use eframe::egui::{self, Color32, TextureId};
use image::RgbaImage;

// ---------------------------------------------------------------------------------------------
// the software renderer
// ---------------------------------------------------------------------------------------------

/// What to draw: the options of the `--screenshot` mode.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenderSpec {
    pub layout: String,
    pub size: [u32; 2],
    pub decks: Option<u8>,
    pub deck_size: Option<String>,
    pub external: bool,
    pub no_mixer: bool,
    /// Eject the demo tracks the screenshot mode loads (state matching for the empty-deck captures).
    pub empty_decks: bool,
    /// Advanced Panel page of every deck ("MOVE", "CUE" or "GRID"); None: the default.
    pub adv_page: Option<String>,
    /// A track file loaded on deck A, and its play position in milliseconds (HV-076: the loaded-deck
    /// captures use "C:/HvCapture/Test Tone 124 BPM.wav"; a region whose file is missing is skipped).
    pub load: Option<String>,
    pub load_pos_ms: Option<u32>,
}

impl RenderSpec {
    fn key(&self) -> String {
        format!("{self:?}")
    }
}

/// A finished render and where the text was drawn (boxes in pixels: x0, y0, x1, y1).
pub struct Rendered {
    pub image: RgbaImage,
    pub text_boxes: Vec<[i32; 4]>,
}

struct Tex {
    w: usize,
    h: usize,
    px: Vec<[u8; 4]>,
    linear: bool,
}

fn apply_deltas(texs: &mut HashMap<TextureId, Tex>, delta: &egui::TexturesDelta) {
    for (id, ds) in &delta.set {
      for d in ds {
        let egui::ImageData::Color(img) = &d.image;
        let [iw, ih] = img.size;
        let linear = matches!(d.options.magnification, egui::TextureFilter::Linear);
        match d.pos {
            None => {
                texs.insert(*id, Tex { w: iw, h: ih, px: img.pixels.iter().map(|c| c.to_array()).collect(), linear });
            }
            Some([px, py]) => {
                if let Some(t) = texs.get_mut(id) {
                    for y in 0..ih {
                        for x in 0..iw {
                            if px + x < t.w && py + y < t.h {
                                t.px[(py + y) * t.w + px + x] = img.pixels[y * iw + x].to_array();
                            }
                        }
                    }
                }
            }
        }
      }
    }
    for id in &delta.free {
        texs.remove(id);
    }
}

impl Tex {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, self.w as i64 - 1) as usize;
        let y = y.clamp(0, self.h as i64 - 1) as usize;
        let p = self.px[y * self.w + x];
        [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
    }
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (fx, fy) = (u * self.w as f32, v * self.h as f32);
        if !self.linear {
            return self.texel(fx.floor() as i64, fy.floor() as i64);
        }
        let (fx, fy) = (fx - 0.5, fy - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (self.texel(x0, y0), self.texel(x0 + 1, y0), self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1));
        let mut o = [0.0; 4];
        for i in 0..4 {
            o[i] = (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty;
        }
        o
    }
}

/// Fill one egui mesh into `fb` (premultiplied RGBA, `w` x `h`), clipped to `clip` (pixels).
fn raster_mesh(fb: &mut [[u8; 4]], w: i32, h: i32, mesh: &egui::epaint::Mesh, clip: [i32; 4], tex: Option<&Tex>) {
    let vs = &mesh.vertices;
    let (cx0, cy0, cx1, cy1) = (clip[0].max(0), clip[1].max(0), clip[2].min(w), clip[3].min(h));
    for t in mesh.indices.chunks_exact(3) {
        let (a, mut b, mut c) = (&vs[t[0] as usize], &vs[t[1] as usize], &vs[t[2] as usize]);
        let edge = |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, x: f64, y: f64| -> f64 {
            (q.pos.x as f64 - p.pos.x as f64) * (y - p.pos.y as f64) - (q.pos.y as f64 - p.pos.y as f64) * (x - p.pos.x as f64)
        };
        let mut area = edge(a, b, c.pos.x as f64, c.pos.y as f64);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        if area < 0.0 {
            std::mem::swap(&mut b, &mut c);
            area = -area;
        }
        let min_x = a.pos.x.min(b.pos.x).min(c.pos.x).floor() as i32;
        let max_x = a.pos.x.max(b.pos.x).max(c.pos.x).ceil() as i32;
        let min_y = a.pos.y.min(b.pos.y).min(c.pos.y).floor() as i32;
        let max_y = a.pos.y.max(b.pos.y).max(c.pos.y).ceil() as i32;
        let (x0, x1, y0, y1) = (min_x.max(cx0), max_x.min(cx1), min_y.max(cy0), max_y.min(cy1));
        // top-left fill rule: a pixel centre exactly on a shared edge belongs to one triangle only
        let top_left = |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex| {
            let (dx, dy) = (q.pos.x - p.pos.x, q.pos.y - p.pos.y);
            dy < 0.0 || (dy == 0.0 && dx > 0.0)
        };
        let (tl_ab, tl_bc, tl_ca) = (top_left(a, b), top_left(b, c), top_left(c, a));
        let inside = |e: f64, tl: bool| e > 0.0 || (e == 0.0 && tl);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let (e_ab, e_bc, e_ca) = (edge(a, b, px, py), edge(b, c, px, py), edge(c, a, px, py));
                if !(inside(e_ab, tl_ab) && inside(e_bc, tl_bc) && inside(e_ca, tl_ca)) {
                    continue;
                }
                // weights: e_bc belongs to a, e_ca to b, e_ab to c
                let (la, lb, lc) = ((e_bc / area) as f32, (e_ca / area) as f32, (e_ab / area) as f32);
                let mut col = [0.0f32; 4];
                for i in 0..4 {
                    col[i] = a.color.to_array()[i] as f32 * la + b.color.to_array()[i] as f32 * lb + c.color.to_array()[i] as f32 * lc;
                }
                if let Some(tx) = tex {
                    let u = a.uv.x * la + b.uv.x * lb + c.uv.x * lc;
                    let v = a.uv.y * la + b.uv.y * lb + c.uv.y * lc;
                    let s = tx.sample(u, v);
                    for i in 0..4 {
                        col[i] = col[i] * s[i] / 255.0;
                    }
                }
                let d = &mut fb[(y * w + x) as usize];
                let inv = 1.0 - col[3] / 255.0;
                for i in 0..4 {
                    d[i] = (col[i] + d[i] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn collect_text(shape: &egui::epaint::Shape, clip: egui::Rect, out: &mut Vec<[i32; 4]>) {
    use egui::epaint::Shape;
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| collect_text(s, clip, out)),
        Shape::Text(t) => {
            // an empty galley (a label with no text) paints nothing; its bounds are NaN, which
            // the clip would turn into a box over the whole clip rect
            if t.galley.text().is_empty() {
                return;
            }
            let r = t.visual_bounding_rect().intersect(clip);
            if r.is_positive() {
                out.push([r.min.x.floor() as i32, r.min.y.floor() as i32, r.max.x.ceil() as i32, r.max.y.ceil() as i32]);
            }
        }
        _ => {}
    }
}

/// Frames run before the one that is drawn: the layout, fonts and animations settle.
const SETTLE_FRAMES: usize = 24;

fn render_now(spec: &RenderSpec) -> Result<Rendered, String> {
    render_with(spec, |_| {})
}

/// `render_now` with a set-up step on the app before the first frame (HV-077: a real track on a deck).
pub fn render_with(spec: &RenderSpec, setup: impl FnOnce(&mut crate::app::App)) -> Result<Rendered, String> {
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    // HV-305: the header clock is frozen, so two renders of one picture are the same picture
    *crate::library::FROZEN_CLOCK.lock().unwrap_or_else(|e| e.into_inner()) = Some((9, 41));
    let [w, h] = spec.size;
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    crate::app::ShotOpts { layout: Some(spec.layout.clone()), decks: spec.decks, deck_size: spec.deck_size.clone(), external: spec.external, no_mixer: spec.no_mixer, wave_mode: None }.apply(&mut app);
    if spec.empty_decks {
        let mut eng = app.engine.lock().unwrap();
        for d in eng.decks.iter_mut() {
            d.eject();
        }
        eng.master_deck = None;
    }
    if let Some(p) = spec.adv_page.as_deref().and_then(crate::ui_deck::AdvPage::from_name) {
        app.dui.adv_page = [p; crate::engine::NDECKS];
    }
    if let Some(path) = &spec.load {
        let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let t = crate::track::load_file_quiet(Path::new(path), stem, String::new())?;
        let mut eng = app.engine.lock().unwrap();
        let sr = t.sr as f64;
        eng.decks[0].load(std::sync::Arc::new(t), None);
        eng.decks[0].pos = spec.load_pos_ms.unwrap_or(0) as f64 / 1000.0 * sr;
    }
    if crate::app::Layout::from_name(&spec.layout).is_none() {
        return Err(format!("unknown layout {:?}", spec.layout));
    }
    setup(&mut app);
    let mut frame = eframe::Frame::_new_kittest();
    let mut texs: HashMap<TextureId, Tex> = HashMap::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
    let mut result = None;
    for n in 0..=SETTLE_FRAMES {
        let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(n as f64 / 60.0), ..Default::default() };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() },
        );
        let mut out = ctx.run_ui(raw, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        apply_deltas(&mut texs, &out.textures_delta);
        out.textures_delta.clear();
        if n == SETTLE_FRAMES {
            let mut text_boxes = Vec::new();
            for cs in &out.shapes {
                collect_text(&cs.shape, cs.clip_rect, &mut text_boxes);
            }
            let bg = ctx.global_style().visuals.panel_fill;
            let mut fb = vec![[bg.r(), bg.g(), bg.b(), 255]; (w * h) as usize];
            for cp in ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(m) = &cp.primitive {
                    let c = cp.clip_rect;
                    let clip = [c.min.x.round() as i32, c.min.y.round() as i32, c.max.x.round() as i32, c.max.y.round() as i32];
                    let t = match m.texture_id {
                        TextureId::Managed(_) | TextureId::User(_) => texs.get(&m.texture_id),
                    };
                    raster_mesh(&mut fb, w as i32, h as i32, m, clip, t);
                }
            }
            let mut img = RgbaImage::new(w, h);
            for (i, p) in img.pixels_mut().enumerate() {
                // opaque: the window has no transparency
                *p = image::Rgba([fb[i][0], fb[i][1], fb[i][2], 255]);
            }
            result = Some(Rendered { image: img, text_boxes });
        }
    }
    result.ok_or_else(|| "no frame was drawn".to_string())
}

pub(crate) fn render_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

/// Render `spec` headless. Runs on a thread of its own (the UI needs a big stack) and gives up
/// after `HARVESTA_VISUAL_TIMEOUT` seconds (default 180) with an error, instead of hanging. Renders
/// are cached, one per distinct spec.
pub fn render(spec: &RenderSpec) -> Result<Arc<Rendered>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Rendered>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let _one_at_a_time = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = cache.lock().unwrap().get(&spec.key()) {
        return Ok(r.clone());
    }
    let secs: u64 = std::env::var("HARVESTA_VISUAL_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(180);
    let (tx, rx) = std::sync::mpsc::channel();
    let s = spec.clone();
    std::thread::Builder::new()
        .name("visual render".into())
        .stack_size(256 << 20)
        .spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_now(&s)));
            let _ = tx.send(r.unwrap_or_else(|p| {
                Err(format!("the render panicked: {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()))
            }));
        })
        .map_err(|e| format!("could not start the render thread: {e}"))?;
    let r = match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(r) => r?,
        Err(_) => return Err(format!("the render of {spec:?} did not finish within {secs} s (set HARVESTA_VISUAL_TIMEOUT to wait longer)")),
    };
    if let Some(dir) = std::env::var_os("HARVESTA_VISUAL_DUMP") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("{}-{}x{}-{}d{}{}{}.png", spec.layout, spec.size[0], spec.size[1], spec.decks.unwrap_or(0), if spec.empty_decks { "-empty" } else { "" }, spec.adv_page.as_deref().map(|p| format!("-{p}")).unwrap_or_default(), if spec.external { "-ext" } else { "" });
        let _ = r.image.save(dir.join(name));
    }
    let r = Arc::new(r);
    cache.lock().unwrap().insert(spec.key(), r.clone());
    Ok(r)
}

// ---------------------------------------------------------------------------------------------
// the region file: a small TOML subset ([[region]] tables, key = value; strings, numbers,
// booleans, nested arrays, # comments), since the project has no TOML crate
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Str(String),
    Num(f64),
    Bool(bool),
    Arr(Vec<Val>),
}

fn parse_val(s: &str) -> Result<(Val, &str), String> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"').ok_or("unterminated string")?;
        return Ok((Val::Str(rest[..end].to_string()), &rest[end + 1..]));
    }
    if let Some(mut rest) = s.strip_prefix('[') {
        let mut items = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix(']') {
                return Ok((Val::Arr(items), r));
            }
            let (v, r) = parse_val(rest)?;
            items.push(v);
            rest = r.trim_start();
            if let Some(r) = rest.strip_prefix(',') {
                rest = r;
            }
        }
    }
    let end = s.find(|c: char| c == ',' || c == ']' || c.is_whitespace()).unwrap_or(s.len());
    let (tok, rest) = (&s[..end], &s[end..]);
    match tok {
        "true" => Ok((Val::Bool(true), rest)),
        "false" => Ok((Val::Bool(false), rest)),
        _ => tok.parse::<f64>().map(|n| (Val::Num(n), rest)).map_err(|_| format!("cannot read the value {tok:?}")),
    }
}

/// The `[[region]]` tables of the file as key/value maps.
fn parse_tables(text: &str) -> Result<Vec<HashMap<String, Val>>, String> {
    let mut tables: Vec<HashMap<String, Val>> = Vec::new();
    // a value may run over several lines while its brackets are open
    let mut pending = String::new();
    for (n, raw) in text.lines().enumerate() {
        let line = match raw.find('#') {
            Some(i) if !raw[..i].contains('"') || raw[..i].matches('"').count() % 2 == 0 => &raw[..i],
            _ => raw,
        };
        let line = line.trim();
        if line.is_empty() && pending.is_empty() {
            continue;
        }
        if pending.is_empty() && line == "[[region]]" {
            tables.push(HashMap::new());
            continue;
        }
        pending.push(' ');
        pending.push_str(line);
        let open = pending.matches('[').count();
        let close = pending.matches(']').count();
        if open != close {
            continue;
        }
        let stmt = std::mem::take(&mut pending);
        let (k, v) = stmt.split_once('=').ok_or_else(|| format!("line {}: expected key = value", n + 1))?;
        let (val, rest) = parse_val(v).map_err(|e| format!("line {}: {e}", n + 1))?;
        if !rest.trim().is_empty() {
            return Err(format!("line {}: unexpected text after the value: {:?}", n + 1, rest.trim()));
        }
        tables.last_mut().ok_or_else(|| format!("line {}: a key before the first [[region]]", n + 1))?.insert(k.trim().to_string(), val);
    }
    if !pending.trim().is_empty() {
        return Err("the file ends inside an open bracket".into());
    }
    Ok(tables)
}

type Rect = [i32; 4]; // x, y, w, h

#[derive(Clone, Debug)]
pub struct Region {
    pub id: String,
    pub note: String,
    pub spec: RenderSpec,
    /// Path under `reference/` of the Traktor capture.
    pub reference: String,
    /// Where the region is in the capture, and in the render (same width and height).
    pub ref_rect: Rect,
    pub render_rect: Rect,
    /// Per colour channel (0..255) a pixel may differ this much from the reference.
    pub tolerance: u8,
    /// Largest share (0..1) of the compared pixels that may differ.
    pub max_diff_share: f64,
    /// Text drawn by Harvesta (its boxes grown by `text_pad` px) is taken out of the share above
    /// and measured on its own.
    pub mask_text: bool,
    pub text_pad: i32,
    /// With `mask_text`: the largest share of the text pixels that may differ (none: reported only).
    pub text_max_share: Option<f64>,
    /// More areas (relative to the region) left out of the comparison.
    pub mask_rects: Vec<Rect>,
    /// A known failure: the share measured when it was recorded (0..1). The test passes while the
    /// region is no worse; it never loosens `tolerance` or `max_diff_share`.
    pub known_share: Option<f64>,
    /// Tolerance and share for the comparison with the accepted render.
    pub golden_tolerance: u8,
    pub golden_max_share: f64,
}

fn get<'a>(t: &'a HashMap<String, Val>, k: &str) -> Option<&'a Val> {
    t.get(k)
}
fn num(t: &HashMap<String, Val>, k: &str) -> Option<f64> {
    match get(t, k) {
        Some(Val::Num(n)) => Some(*n),
        _ => None,
    }
}
fn string(t: &HashMap<String, Val>, k: &str) -> Option<String> {
    match get(t, k) {
        Some(Val::Str(s)) => Some(s.clone()),
        _ => None,
    }
}
fn boolean(t: &HashMap<String, Val>, k: &str, default: bool) -> bool {
    match get(t, k) {
        Some(Val::Bool(b)) => *b,
        _ => default,
    }
}
fn rect_of(v: &Val) -> Option<Rect> {
    match v {
        Val::Arr(a) if a.len() == 4 => {
            let mut r = [0; 4];
            for (i, x) in a.iter().enumerate() {
                match x {
                    Val::Num(n) => r[i] = *n as i32,
                    _ => return None,
                }
            }
            Some(r)
        }
        _ => None,
    }
}

pub fn parse_regions(text: &str) -> Result<Vec<Region>, String> {
    let mut out = Vec::new();
    for (n, t) in parse_tables(text)?.iter().enumerate() {
        let id = string(t, "id").ok_or(format!("region {}: no id", n + 1))?;
        let need = |k: &str| -> Result<Rect, String> { get(t, k).and_then(rect_of).ok_or(format!("{id}: {k} must be [x, y, w, h]")) };
        let size = match get(t, "size") {
            Some(Val::Str(s)) => s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])).ok_or(format!("{id}: size must be \"WxH\""))?,
            _ => return Err(format!("{id}: no size")),
        };
        let (ref_rect, render_rect) = (need("ref_rect")?, need("render_rect")?);
        if ref_rect[2] != render_rect[2] || ref_rect[3] != render_rect[3] {
            return Err(format!("{id}: ref_rect and render_rect must have the same width and height"));
        }
        out.push(Region {
            note: string(t, "note").unwrap_or_default(),
            spec: RenderSpec {
                layout: string(t, "layout").ok_or(format!("{id}: no layout"))?,
                size,
                decks: num(t, "decks").map(|d| d as u8),
                deck_size: string(t, "deck_size"),
                external: boolean(t, "external", false),
                no_mixer: boolean(t, "no_mixer", false),
                empty_decks: boolean(t, "empty_decks", false),
                adv_page: string(t, "adv_page"),
                load: string(t, "load"),
                load_pos_ms: num(t, "load_pos_ms").map(|v| v as u32),
            },
            reference: string(t, "reference").ok_or(format!("{id}: no reference"))?,
            ref_rect,
            render_rect,
            tolerance: num(t, "tolerance").unwrap_or(8.0) as u8,
            max_diff_share: num(t, "max_diff_share").unwrap_or(0.02),
            mask_text: boolean(t, "mask_text", false),
            text_pad: num(t, "text_pad").unwrap_or(3.0) as i32,
            text_max_share: num(t, "text_max_share"),
            mask_rects: match get(t, "mask_rects") {
                Some(Val::Arr(a)) => a.iter().filter_map(rect_of).collect(),
                _ => Vec::new(),
            },
            known_share: num(t, "known_share"),
            golden_tolerance: num(t, "golden_tolerance").unwrap_or(2.0) as u8,
            golden_max_share: num(t, "golden_max_share").unwrap_or(0.0005),
            id,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// comparing
// ---------------------------------------------------------------------------------------------

/// The outcome of comparing two same-sized crops.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared {
    /// Pixels compared outside the masks, and how many of them differ by more than the tolerance.
    pub compared: usize,
    pub differing: usize,
    /// The same for pixels inside the text boxes (only when the text mask is on).
    pub text_compared: usize,
    pub text_differing: usize,
    /// Largest channel difference seen outside the masks.
    pub worst: u8,
}

impl Compared {
    pub fn share(&self) -> f64 {
        if self.compared == 0 { 0.0 } else { self.differing as f64 / self.compared as f64 }
    }
    pub fn text_share(&self) -> f64 {
        if self.text_compared == 0 { 0.0 } else { self.text_differing as f64 / self.text_compared as f64 }
    }
}

/// Per-pixel class from the masks: 0 compared, 1 text, 2 left out.
fn mask_classes(w: u32, h: u32, text_boxes: &[Rect], rects: &[Rect]) -> Vec<u8> {
    let mut m = vec![0u8; (w * h) as usize];
    let mut paint = |r: &Rect, v: u8| {
        for y in r[1].max(0)..(r[1] + r[3]).min(h as i32) {
            for x in r[0].max(0)..(r[0] + r[2]).min(w as i32) {
                let i = (y as u32 * w + x as u32) as usize;
                if v == 2 || m[i] == 0 {
                    m[i] = v;
                }
            }
        }
    };
    for r in text_boxes {
        paint(r, 1);
    }
    for r in rects {
        paint(r, 2);
    }
    m
}

pub fn compare(a: &RgbaImage, b: &RgbaImage, tol: u8, classes: &[u8]) -> (Compared, RgbaImage) {
    assert_eq!(a.dimensions(), b.dimensions());
    let (w, h) = a.dimensions();
    let mut diff = RgbaImage::new(w, h);
    let mut c = Compared { compared: 0, differing: 0, text_compared: 0, text_differing: 0, worst: 0 };
    for y in 0..h {
        for x in 0..w {
            let (pa, pb) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            let d = (0..3).map(|i| pa[i].abs_diff(pb[i])).max().unwrap_or(0);
            let class = classes[(y * w + x) as usize];
            let bad = d > tol;
            // the diff image: the render dimmed where equal, red where a pixel differs, orange in text, blue-grey where masked
            let dim = |p: [u8; 4]| image::Rgba([p[0] / 3, p[1] / 3, p[2] / 3, 255]);
            diff.put_pixel(
                x,
                y,
                match (class, bad) {
                    (2, _) => image::Rgba([40, 40, 90, 255]),
                    (1, true) => image::Rgba([255, 150, 0, 255]),
                    (_, true) => image::Rgba([255, 0, 0, 255]),
                    _ => dim(pb),
                },
            );
            match class {
                0 => {
                    c.compared += 1;
                    c.differing += bad as usize;
                    c.worst = c.worst.max(d);
                }
                1 => {
                    c.text_compared += 1;
                    c.text_differing += bad as usize;
                }
                _ => {}
            }
        }
    }
    (c, diff)
}

/// `compare` with no text-mask class (everything counts as compared) is `classes` of zeros.
fn no_mask(w: u32, h: u32) -> Vec<u8> {
    vec![0; (w * h) as usize]
}

fn crop(img: &RgbaImage, r: Rect) -> Result<RgbaImage, String> {
    let (iw, ih) = img.dimensions();
    if r[0] < 0 || r[1] < 0 || r[2] <= 0 || r[3] <= 0 || (r[0] + r[2]) as u32 > iw || (r[1] + r[3]) as u32 > ih {
        return Err(format!("the rectangle {r:?} is outside the {iw}x{ih} image"));
    }
    Ok(image::imageops::crop_imm(img, r[0] as u32, r[1] as u32, r[2] as u32, r[3] as u32).to_image())
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("app/ has a parent").to_path_buf()
}
fn regions_file() -> PathBuf {
    repo_root().join("reference").join("visual").join("regions.toml")
}
fn golden_file(id: &str) -> PathBuf {
    repo_root().join("reference").join("visual").join("golden").join(format!("{id}.png"))
}

fn out_dir(id: &str) -> PathBuf {
    let d = std::env::temp_dir().join("harvesta-visual").join(id);
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Reference, render and diff side by side in the temp folder; returns the folder.
fn write_failure(id: &str, tag: &str, reference: &RgbaImage, rendered: &RgbaImage, diff: &RgbaImage) -> PathBuf {
    let dir = out_dir(id);
    let _ = reference.save(dir.join(format!("{tag}-reference.png")));
    let _ = rendered.save(dir.join(format!("{tag}-render.png")));
    let _ = diff.save(dir.join(format!("{tag}-diff.png")));
    let (w, h) = reference.dimensions();
    let mut sheet = RgbaImage::new(w * 3 + 8, h);
    for (i, im) in [reference, rendered, diff].iter().enumerate() {
        image::imageops::replace(&mut sheet, *im, (i as u32 * (w + 4)) as i64, 0);
    }
    let _ = sheet.save(dir.join(format!("{tag}-side-by-side.png")));
    dir
}

fn load_png(path: &Path) -> Result<RgbaImage, String> {
    image::open(path).map(|i| i.to_rgba8()).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn accept_list() -> Option<Vec<String>> {
    std::env::var("HARVESTA_ACCEPT_BASELINE").ok().map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
}

/// What happened to one region.
#[derive(Debug)]
pub enum Verdict {
    Pass(String),
    KnownFailure(String),
    Accepted(String),
    Fail(String),
}

pub fn check_region(r: &Region, rendered: &Rendered) -> Verdict {
    let run = || -> Result<Verdict, String> {
        let ref_img = load_png_or_jpg(&repo_root().join("reference").join(&r.reference))?;
        let ref_crop = crop(&ref_img, r.ref_rect)?;
        let render_crop = crop(&rendered.image, r.render_rect)?;
        let (w, h) = render_crop.dimensions();
        // text boxes of the render, moved into crop coordinates and grown
        let boxes: Vec<Rect> = if r.mask_text {
            rendered
                .text_boxes
                .iter()
                .map(|b| [b[0] - r.render_rect[0] - r.text_pad, b[1] - r.render_rect[1] - r.text_pad, b[2] - b[0] + 2 * r.text_pad, b[3] - b[1] + 2 * r.text_pad])
                .collect()
        } else {
            Vec::new()
        };
        let classes = mask_classes(w, h, &boxes, &r.mask_rects);
        let mut notes = Vec::new();
        let mut failed = false;

        // 1. the Traktor capture
        let (c, diff) = compare(&ref_crop, &render_crop, r.tolerance, &classes);
        let share_ok = c.share() <= r.max_diff_share;
        let text_ok = match r.text_max_share {
            Some(m) => c.text_share() <= m,
            None => true,
        };
        let line = format!(
            "{}: {:.3}% of {} px differ by more than {} (limit {:.3}%), worst {}; text {:.1}% of {} px",
            r.id,
            c.share() * 100.0,
            c.compared,
            r.tolerance,
            r.max_diff_share * 100.0,
            c.worst,
            c.text_share() * 100.0,
            c.text_compared
        );
        let mut known = false;
        if !(share_ok && text_ok) {
            let dir = write_failure(&r.id, "traktor", &ref_crop, &render_crop, &diff);
            let worse = match r.known_share {
                Some(k) => c.share() > k * 1.02 + 1e-5,
                None => true,
            };
            if r.known_share.is_some() && !worse {
                known = true;
                notes.push(format!("known failure, no worse than recorded {:.3}%: {line}; images: {}", r.known_share.unwrap() * 100.0, dir.display()));
            } else {
                failed = true;
                notes.push(format!("DIFFERS FROM TRAKTOR: {line}; images: {}", dir.display()));
            }
        } else {
            notes.push(format!("matches Traktor: {line}"));
            if r.known_share.is_some() {
                notes.push(format!("{} now passes: remove known_share from regions.toml", r.id));
            }
        }

        // 2. the accepted render of this region
        let gf = golden_file(&r.id);
        let accept = accept_list().map(|l| l.iter().any(|x| x == "all" || *x == r.id)).unwrap_or(false);
        if accept {
            std::fs::create_dir_all(gf.parent().unwrap()).map_err(|e| e.to_string())?;
            render_crop.save(&gf).map_err(|e| e.to_string())?;
            return Ok(Verdict::Accepted(format!("{}: baseline written to {}", r.id, gf.display())));
        }
        if gf.is_file() {
            let golden = load_png(&gf)?;
            if golden.dimensions() != render_crop.dimensions() {
                failed = true;
                notes.push(format!("{}: the accepted baseline is {:?} but the region is {:?}; accept a new one with HARVESTA_ACCEPT_BASELINE={}", r.id, golden.dimensions(), render_crop.dimensions(), r.id));
            } else {
                let (gc, gdiff) = compare(&golden, &render_crop, r.golden_tolerance, &no_mask(w, h));
                if gc.share() > r.golden_max_share {
                    failed = true;
                    let dir = write_failure(&r.id, "baseline", &golden, &render_crop, &gdiff);
                    notes.push(format!(
                        "DRAWING CHANGED: {:.3}% of {} px differ from the accepted baseline (limit {:.3}%); images: {}; if the change is wanted: HARVESTA_ACCEPT_BASELINE={} cargo test visual",
                        gc.share() * 100.0,
                        gc.compared,
                        r.golden_max_share * 100.0,
                        dir.display(),
                        r.id
                    ));
                }
            }
        } else {
            failed = true;
            notes.push(format!("{}: no accepted baseline yet ({}); create it on purpose with HARVESTA_ACCEPT_BASELINE={}", r.id, gf.display(), r.id));
        }
        let msg = notes.join("\n    ");
        Ok(if failed {
            Verdict::Fail(msg)
        } else if known {
            Verdict::KnownFailure(msg)
        } else {
            Verdict::Pass(msg)
        })
    };
    run().unwrap_or_else(|e| Verdict::Fail(format!("{}: {e}", r.id)))
}

fn load_png_or_jpg(p: &Path) -> Result<RgbaImage, String> {
    load_png(p)
}

// ---------------------------------------------------------------------------------------------
// the tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_file_reads_and_its_rectangles_agree() {
        let text = std::fs::read_to_string(regions_file()).expect("reference/visual/regions.toml");
        let regions = parse_regions(&text).expect("regions.toml");
        assert!(!regions.is_empty());
        let mut ids: Vec<_> = regions.iter().map(|r| r.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), regions.len(), "region ids must be unique");
        for r in &regions {
            assert!(repo_root().join("reference").join(&r.reference).is_file(), "{}: reference {} is missing", r.id, r.reference);
            assert!(crate::app::Layout::from_name(&r.spec.layout).is_some(), "{}: unknown layout {}", r.id, r.spec.layout);
        }
    }

    #[test]
    fn the_parser_reads_nested_arrays_comments_and_multiline_values() {
        let t = parse_tables("# c\n[[region]]\nid = \"a\" # x\nmask_rects = [[1,2,3,4],\n [5,6,7,8]]\nok = true\nn = 0.25\n[[region]]\nid = \"b\"\n").unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(string(&t[0], "id").unwrap(), "a");
        assert_eq!(num(&t[0], "n"), Some(0.25));
        assert!(boolean(&t[0], "ok", false));
        match get(&t[0], "mask_rects") {
            Some(Val::Arr(a)) => assert_eq!(a.iter().filter_map(rect_of).collect::<Vec<_>>(), vec![[1, 2, 3, 4], [5, 6, 7, 8]]),
            other => panic!("{other:?}"),
        }
        assert!(parse_tables("id = 1\n").is_err(), "a key before the first table");
        assert!(parse_tables("[[region]]\nid = \n").is_err());
    }

    #[test]
    fn the_rasteriser_fills_a_rect_with_alpha_and_clips() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let mut mesh = egui::epaint::Mesh::default();
        mesh.add_colored_rect(egui::Rect::from_min_max(egui::pos2(2.0, 1.0), egui::pos2(6.0, 4.0)), Color32::from_rgb(200, 100, 50));
        let mut fb = vec![[10u8, 10, 10, 255]; 8 * 6];
        raster_mesh(&mut fb, 8, 6, &mesh, [3, 0, 8, 6], None);
        // inside the rectangle and the clip: the colour; left of the clip and outside: untouched
        assert_eq!(fb[2 * 8 + 4], [200, 100, 50, 255]);
        assert_eq!(fb[2 * 8 + 2], [10, 10, 10, 255]);
        assert_eq!(fb[5 * 8 + 4], [10, 10, 10, 255]);
        // the two triangles of the rectangle meet on a diagonal that must not be painted twice
        let mut half = egui::epaint::Mesh::default();
        half.add_colored_rect(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(4.0, 4.0)), Color32::from_rgba_unmultiplied(255, 255, 255, 128));
        let mut fb = vec![[0u8, 0, 0, 255]; 8 * 6];
        raster_mesh(&mut fb, 8, 6, &half, [0, 0, 8, 6], None);
        let first = fb[0][0];
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(fb[y * 8 + x][0], first, "pixel {x},{y} was blended a different number of times");
            }
        }
    }

    #[test]
    fn compare_counts_differences_and_masks() {
        let mut a = RgbaImage::from_pixel(10, 10, image::Rgba([100, 100, 100, 255]));
        let b = a.clone();
        a.put_pixel(1, 1, image::Rgba([110, 100, 100, 255])); // 10 apart
        a.put_pixel(2, 2, image::Rgba([103, 100, 100, 255])); // 3 apart
        let none = no_mask(10, 10);
        let (c, _) = compare(&a, &b, 5, &none);
        assert_eq!((c.compared, c.differing, c.worst), (100, 1, 10));
        let (c, _) = compare(&a, &b, 2, &none);
        assert_eq!(c.differing, 2);
        let m = mask_classes(10, 10, &[[0, 0, 3, 3]], &[]);
        let (c, _) = compare(&a, &b, 2, &m);
        assert_eq!((c.compared, c.differing, c.text_compared, c.text_differing), (91, 0, 9, 2));
        let m = mask_classes(10, 10, &[], &[[0, 0, 3, 3]]);
        let (c, _) = compare(&a, &b, 2, &m);
        assert_eq!((c.compared, c.differing, c.text_compared), (91, 0, 0));
    }

    #[test]
    fn a_render_that_cannot_finish_fails_with_a_message_and_does_not_hang() {
        let bad = RenderSpec { layout: "No Such Layout".into(), size: [200, 100], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: false, adv_page: None, load: None, load_pos_ms: None };
        let e = render(&bad).err().expect("an unknown layout is an error");
        assert!(e.contains("unknown layout"), "{e}");
    }

    /// Cover pictures for the Vinyl picture tests: the embedded art of the files named by HARVESTA_VINYL_COVERS (paths separated by `|`),
    /// read only and kept as a local render input (never committed); a plain gradient when none is given.
    fn test_covers() -> Vec<std::sync::Arc<egui::ColorImage>> {
        let from_files: Vec<_> = std::env::var("HARVESTA_VINYL_COVERS")
            .unwrap_or_default()
            .split('|')
            .filter(|p| !p.is_empty())
            .filter_map(|p| {
                // a picture file as it is, or a song file whose embedded front cover is read (both read only)
                let is_pic = p.to_ascii_lowercase().ends_with(".jpg") || p.to_ascii_lowercase().ends_with(".png");
                let bytes = if is_pic { std::fs::read(p).ok() } else { crate::tags::read_cover(Path::new(p)) };
                bytes.and_then(|b| crate::tags::decode_image(&b, 256))
            })
            .map(std::sync::Arc::new)
            .collect();
        if !from_files.is_empty() {
            return from_files;
        }
        let n = 256usize;
        let mut px = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&[(40 + x / 2) as u8, 90, (200 - y / 2) as u8, 255]);
            }
        }
        vec![std::sync::Arc::new(egui::ColorImage::from_rgba_unmultiplied([n, n], &px))]
    }

    /// HV-288 design check: render the Vinyl layout at 1920 x 1080 with a look, save the picture as `name` in
    /// HARVESTA_VISUAL_DUMP (else the temp folder) and return it. Decks 1-4 get the test tone, a test cover is the label.
    fn vinyl_shot(name: &str, look: crate::ui_vinyl::Look) -> RgbaImage {
        vinyl_shot_sized(name, look, [1920, 1080])
    }

    fn vinyl_shot_sized(name: &str, mut look: crate::ui_vinyl::Look, size: [u32; 2]) -> RgbaImage {
        let _one_at_a_time = render_lock().lock().unwrap_or_else(|e| e.into_inner());
        look.cover_images = test_covers();
        let four = look.four;
        let spec = RenderSpec { layout: "Vinyl".into(), size, decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: false, adv_page: None, load: Some("C:/HvCapture/Test Tone 124 BPM.wav".into()), load_pos_ms: Some(30_000) };
        let name = name.to_string();
        let handle = std::thread::Builder::new()
            .name("vinyl render".into())
            .stack_size(256 << 20)
            .spawn(move || {
                render_with(&spec, |app| {
                    app.vinyl = look;
                    let engine = app.engine.clone();
                    let mut eng = engine.lock().unwrap();
                    // Vinyl mode's own setup first (the first frame would otherwise run it over these values)
                    app.vinyl_sync(&mut eng, true);
                    // a typical level on each channel; channel 2 runs into amber so the colours read
                    for (d, lv) in [0.3f32, 0.85, 0.2, 0.5].into_iter().enumerate() {
                        eng.decks[d].meter = lv;
                    }
                    eng.master_meter = [0.5, 0.6];
                    // FX1 lit on channel A so the button state reads
                    eng.decks[0].fx[0] = true;
                    // FX1 DELAY on, the dials at typical settings
                    eng.fx.units[0].on = true;
                    eng.fx.units[1].on = true;
                    eng.fx.units[0].dw = 0.35;
                    eng.fx.units[0].k[1] = 0.5; // FEEDB fixed at medium
                    eng.fx.units[0].k[2] = 4.0 / 6.0; // RATE: step 5 of 7 (1/4 bar)
                    eng.fx.units[1].dw = 0.25;
                    eng.fx.units[1].k[2] = 0.6; // SIZE
                    if four {
                        for d in 1..4 {
                            let t = crate::track::load_file_quiet(Path::new("C:/HvCapture/Test Tone 124 BPM.wav"), format!("Test Tone {}", d + 1), String::new()).unwrap();
                            let sr = t.sr as f64;
                            eng.decks[d].load(std::sync::Arc::new(t), None);
                            eng.decks[d].pos = (20.0 + 12.0 * d as f64) * sr;
                        }
                    }
                })
            })
            .unwrap();
        let r = handle.join().expect("the render thread finished").expect("the Vinyl layout renders");
        let dir = std::env::var_os("HARVESTA_VISUAL_DUMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        r.image.save(dir.join(name)).expect("the picture is saved");
        r.image
    }

    fn gold_px(img: &RgbaImage) -> usize {
        img.pixels().filter(|p| p[0] > 200 && p[1] > 150 && p[1] < 210 && p[2] < 80).count()
    }

    /// HV-288: the zoomed base look (as the skin 3 capture), then with four records.
    #[test]
    fn the_vinyl_zoomed_base_look_and_its_variations_render() {
        let l = crate::ui_vinyl::Look::default;
        let img = vinyl_shot("vinyl-1-zoomed.png", l());
        assert!(gold_px(&img) > 50, "the gold wedge is drawn");
        assert!(img.pixels().filter(|p| p[0] < 30 && p[1] < 30 && p[2] < 30).count() > 1920 * 1080 / 4, "a near-black ground");
        assert!(gold_px(&vinyl_shot("vinyl-1b-zoomed-4records.png", crate::ui_vinyl::Look { four: true, ..l() })) > 50);
    }

    /// HV-288: the TRM-402 style rotary mixer between the records, on the zoomed base: 2 records and 4 records.
    #[test]
    fn the_vinyl_rotary_mixer_renders_with_two_and_four_records() {
        let l = || crate::ui_vinyl::Look { mixer: true, ..Default::default() };
        assert!(gold_px(&vinyl_shot("vinyl-3-mixer-2records.png", l())) > 50);
        let four = vinyl_shot("vinyl-3b-mixer-4records.png", crate::ui_vinyl::Look { four: true, ..l() });
        assert!(gold_px(&four) > 50);
        // a side-by-side with the user's mock-up (HARVESTA_VINYL_MOCK, read only, never committed), at the same height
        if let Some(mock) = std::env::var_os("HARVESTA_VINYL_MOCK").and_then(|p| image::open(p).ok()) {
            let mock = mock.to_rgba8();
            let h = (mock.height() as f32 * 0.73).round() as u32;
            let w = (mock.width() as f32 * 0.73).round() as u32;
            let mock = image::imageops::resize(&mock, w, h, image::imageops::FilterType::Lanczos3);
            // the panel sits in the middle of the area under the 53 px header
            let (cx, cy) = (960u32, (53 + 1080) / 2);
            let crop = image::imageops::crop_imm(&four, cx - w / 2, cy - h / 2, w, h).to_image();
            let mut sheet = RgbaImage::from_pixel(w * 2 + 30, h, image::Rgba([40, 40, 40, 255]));
            image::imageops::overlay(&mut sheet, &mock, 0, 0);
            image::imageops::overlay(&mut sheet, &crop, (w + 30) as i64, 0);
            let dir = std::env::var_os("HARVESTA_VISUAL_DUMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
            sheet.save(dir.join("set10-compare.png")).expect("the comparison is saved");
        }
    }

    /// HV-288 design check: four options for the level ring round the VOLUME dial, side by side at 2x zoom.
    #[test]
    fn the_vinyl_led_ring_options_render() {
        let img = vinyl_shot_sized("set8-ledring.png", crate::ui_vinyl::Look { ring_compare: true, ..Default::default() }, [1280, 520]);
        assert!(img.pixels().filter(|p| p[1] > 150 && p[0] < 120 && p[2] < 120).count() > 100, "green LEDs are drawn");
    }

    /// HV-288 phase 2: the approved Vinyl mixer panel (set 10, with the EFFECTS and MASTER headers) as it renders now, 4 records, against its
    /// golden picture (`reference/visual/golden/vinyl-mixer-panel-4.png`, the panel only: no cover art in it). HARVESTA_VINYL_WRITE_GOLDEN=1 writes it.
    #[test]
    fn the_vinyl_mixer_panel_matches_its_golden() {
        let img = vinyl_shot("vinyl-mixer-panel-render.png", crate::ui_vinyl::Look { mixer: true, four: true, ..Default::default() });
        let (w, h) = ((637.0f32 * 0.73).round() as u32, (1395.0f32 * 0.73).round() as u32);
        let crop = image::imageops::crop_imm(&img, 960 - w / 2, (53 + 1080) / 2 - h / 2, w, h).to_image();
        let gf = golden_file("vinyl-mixer-panel-4");
        if std::env::var_os("HARVESTA_VINYL_WRITE_GOLDEN").is_some() {
            std::fs::create_dir_all(gf.parent().unwrap()).unwrap();
            crop.save(&gf).unwrap();
        }
        let golden = load_png(&gf).expect("the golden picture exists (HARVESTA_VINYL_WRITE_GOLDEN=1 writes it)");
        assert_eq!(golden.dimensions(), crop.dimensions());
        let (c, _diff) = compare(&golden, &crop, 12, &no_mask(w, h));
        assert!(c.differing * 1000 <= c.compared, "{} of {} pixels differ from the golden", c.differing, c.compared);
    }

    /// HV-288: the full record view (each whole record in its half), then with four records.
    #[test]
    fn the_vinyl_full_record_view_and_its_variations_render() {
        let l = || crate::ui_vinyl::Look { full: true, ..Default::default() };
        assert!(gold_px(&vinyl_shot("vinyl-2-full.png", l())) > 50);
        assert!(gold_px(&vinyl_shot("vinyl-2b-full-4records.png", crate::ui_vinyl::Look { four: true, ..l() })) > 50);
    }

    /// HV-285: a real render of the controller editor (Mixtrack Pro FX layout, grey placeholder picture) in its states, 1920 x 1080 into
    /// HARVESTA_VISUAL_DUMP (else the temp folder).
    #[test]
    fn the_ceditor_renders_its_states() {
        use crate::midi::MidiSrc;
        use crate::ui_ceditor::{CEditor, Layer};
        let hot = |ed: &CEditor, id: &str| ed.layout.hots.iter().position(|h| h.id == id).unwrap();
        let shots: Vec<(&str, Box<dyn Fn(&mut CEditor) + Send>)> = vec![
            ("ceditor-1-nothing-selected.png", Box::new(|_| {})),
            ("ceditor-2-selected.png", Box::new(move |ed| ed.selected = Some(hot(ed, "d0.play")))),
            ("ceditor-3-learning.png", Box::new(move |ed| {
                ed.selected = Some(hot(ed, "d0.play"));
                ed.learning = true;
            })),
            ("ceditor-4-shift-layer.png", Box::new(move |ed| {
                ed.selected = Some(hot(ed, "d0.cue"));
                ed.layer = Layer::Shift;
            })),
            ("ceditor-5-list.png", Box::new(move |ed| {
                ed.selected = Some(hot(ed, "d0.play"));
                ed.list = true;
            })),
            ("ceditor-6-change-function.png", Box::new(move |ed| {
                ed.selected = Some(hot(ed, "d0.cue"));
                ed.picking = true;
            })),
            // deck 2's Play was pressed on the controller a moment ago: its twin is lit
            ("ceditor-7-twin-light.png", Box::new(move |ed| ed.last = Some((MidiSrc::note(1, 0x00), 0.2)))),
            ("ceditor-8-deck-3-4-layer.png", Box::new(move |ed| {
                ed.layer = Layer::Deck34;
                ed.selected = Some(hot(ed, "d0.play"));
            })),
        ];
        for (name, setup) in shots {
            let img = app_shot(name, "Essential", [1920, 1080], move |app| {
                app.kb.maps.push(crate::controllers::mixtrack_pro_fx(None, None));
                let mut ed = CEditor::mixtrack(app.kb.maps.len() - 1);
                setup(&mut ed);
                app.ceditor = Some(ed);
            });
            // the editor window is there: its title bar (#2c2c2c, 640 or 1180 px wide, 34 high) is on the screen
            let bar = img.pixels().filter(|p| (p[0] as i32 - 0x2c).abs() < 3 && (p[1] as i32 - 0x2c).abs() < 3 && (p[2] as i32 - 0x2c).abs() < 3).count();
            assert!(bar > 15_000, "{name}: no editor title bar ({bar} px)");
            if name.contains("twin") {
                let green = img.pixels().filter(|p| p[0] > 70 && p[0] < 130 && p[1] > 150 && p[2] > 100 && p[2] < 160).count();
                assert!(green > 100, "{name}: the lit twin is drawn ({green} px)");
            }
        }
    }

    /// HV-285: "Set up by learning..." on the table's note asks for the editor in learn mode (`kb.edit_request`): the frame opens it waiting
    /// for a press (the amber "Waiting" box and the amber control).
    #[test]
    fn the_ceditor_opens_in_learn_mode_when_the_table_note_asks() {
        let img = app_shot("ceditor-9-from-the-note.png", "Essential", [1920, 1080], |app| {
            app.kb.maps.push(crate::controllers::mixtrack_pro_fx(None, None));
            app.kb.edit_request = Some((app.kb.maps.len() - 1, true));
        });
        let waiting = img.pixels().filter(|p| p[0] == 0x3b && p[1] == 0x32 && p[2] == 0x20).count();
        assert!(waiting > 500, "the Waiting box is drawn ({waiting} px)");
    }

    /// The app at `layout`, `size`, after `setup`, saved as `name`.
    fn app_shot(name: &str, layout: &str, size: [u32; 2], setup: impl FnOnce(&mut crate::app::App) + Send + 'static) -> RgbaImage {
        let _one_at_a_time = render_lock().lock().unwrap_or_else(|e| e.into_inner());
        let spec = RenderSpec { layout: layout.into(), size, decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: false, adv_page: None, load: None, load_pos_ms: None };
        let handle = std::thread::Builder::new().name("app render".into()).stack_size(256 << 20).spawn(move || render_with(&spec, setup)).unwrap();
        let r = handle.join().expect("the render thread finished").expect("the app renders");
        let dir = std::env::var_os("HARVESTA_VISUAL_DUMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        r.image.save(dir.join(name)).expect("the picture is saved");
        r.image
    }

    /// HV-070: the scrolling waveform of deck A has a solid body with no grain. The Traktor
    /// capture plays another, spiky track, so the pixel comparison of `essential-deckA-waveform`
    /// is a measurement only (old drawing 32.918 % of pixels differ, new 32.699 %) and this test
    /// measures the look instead, on Harvesta's own demo track: the mean luminance step between
    /// horizontally neighbouring body pixels (the grain). The old drawing (random dots) measured
    /// 31.9, the new one 3.9; the limit is 8. (Traktor's capture measures 35.7, but that is its
    /// spiky content, not grain, so it is no yardstick.)
    #[test]
    fn deck_waveform_body_is_solid() {
        let text = std::fs::read_to_string(regions_file()).expect("reference/visual/regions.toml");
        let regions = parse_regions(&text).expect("regions.toml");
        let r = regions.iter().find(|r| r.id == "essential-deckA-waveform").expect("region");
        let rendered = render(&r.spec).expect("render");
        let crop = crop(&rendered.image, r.render_rect).expect("crop");
        let lum = |p: &image::Rgba<u8>| p[0].max(p[1]).max(p[2]) as f64;
        let (w, h) = crop.dimensions();
        let (mut sum, mut n) = (0.0, 0u64);
        for y in 0..h {
            for x in 0..w - 1 {
                let (a, b) = (lum(crop.get_pixel(x, y)), lum(crop.get_pixel(x + 1, y)));
                if a > 40.0 && b > 40.0 {
                    sum += (a - b).abs();
                    n += 1;
                }
            }
        }
        assert!(n > 5000, "only {n} body pixel pairs: is a track loaded?");
        let grain = sum / n as f64;
        println!("deck A waveform grain {grain:.2} over {n} pixel pairs (limit 8, old drawing 31.9)");
        assert!(grain < 8.0, "waveform grain {grain:.2}");
    }

    /// The driver: renders every region's screen once (cached), checks each region, and fails at
    /// the end listing all that differ.
    #[test]
    fn visual_regions_match_their_references() {
        let text = std::fs::read_to_string(regions_file()).expect("reference/visual/regions.toml");
        let regions = parse_regions(&text).expect("regions.toml");
        let only: Option<Vec<String>> = std::env::var("HARVESTA_VISUAL_ONLY").ok().map(|s| s.split(',').map(|x| x.trim().to_string()).collect());
        let mut failures = Vec::new();
        let (mut passes, mut known, mut accepted) = (0, 0, 0);
        for r in regions.iter().filter(|r| only.as_ref().map(|o| o.contains(&r.id)).unwrap_or(true)) {
            if r.spec.load.as_ref().is_some_and(|p| !Path::new(p).exists()) {
                println!("SKIP  {}: the track file {} is not on this machine", r.id, r.spec.load.as_deref().unwrap_or_default());
                continue;
            }
            let rendered = match render(&r.spec) {
                Ok(x) => x,
                Err(e) => {
                    failures.push(format!("{}: {e}", r.id));
                    continue;
                }
            };
            match check_region(r, &rendered) {
                Verdict::Pass(m) => {
                    passes += 1;
                    println!("PASS  {m}");
                }
                Verdict::KnownFailure(m) => {
                    known += 1;
                    println!("KNOWN {m}");
                }
                Verdict::Accepted(m) => {
                    accepted += 1;
                    println!("ACCEPT {m}");
                }
                Verdict::Fail(m) => {
                    println!("FAIL  {m}");
                    failures.push(m);
                }
            }
        }
        println!("visual regions: {passes} pass, {known} known failures, {accepted} baselines written, {} fail", failures.len());
        assert!(failures.is_empty(), "visual regression:\n  {}", failures.join("\n  "));
    }

    #[test]
    fn shotstate_vmx_039_vinyl_mixer_set10_matches_golden() {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                crate::shotstate::reset_for_test();
            }
        }
        let _g = ResetGuard;
        let four = app_shot("vmx-039-shotstate-4.png", "Vinyl", [1920, 1080], |app| {
            crate::shotstate::reset_for_test();
            crate::shotstate::apply(app, "skin=mixer4,vmx=set10");
            assert_eq!(app.prefs.decks, 4);
            assert!(app.vinyl.mixer && app.vinyl.four && app.vinyl.full);
        });
        let (w, h) = ((637.0f32 * 0.73).round() as u32, (1395.0f32 * 0.73).round() as u32);
        let crop4 = image::imageops::crop_imm(&four, 960 - w / 2, (53 + 1080) / 2 - h / 2, w, h).to_image();
        let golden = load_png(&golden_file("vinyl-mixer-panel-4")).expect("vinyl-mixer-panel-4 golden");
        assert_eq!(golden.dimensions(), crop4.dimensions());
        let (c, _diff) = compare(&golden, &crop4, 12, &no_mask(w, h));
        assert!(
            c.differing * 1000 <= c.compared,
            "VMX-039 shot-state skin=mixer4,vmx=set10 differs from golden: {} / {} px",
            c.differing,
            c.compared
        );

        let two = app_shot("vmx-039-shotstate-2.png", "Vinyl", [1920, 1080], |app| {
            crate::shotstate::reset_for_test();
            crate::shotstate::apply(app, "skin=mixer,vmx=set10");
            assert!(app.vinyl.mixer && !app.vinyl.four && app.vinyl.full);
        });
        let crop2 = image::imageops::crop_imm(&two, 960 - w / 2, (53 + 1080) / 2 - h / 2, w, h).to_image();
        assert!(
            crop2.pixels().filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40).count() > 5000,
            "2-deck Vinyl rotary mixer panel should draw populated controls under skin=mixer,vmx=set10"
        );
    }

    #[test]
    fn shotstate_secondary_screens_render_cleanly() {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                crate::shotstate::reset_for_test();
            }
        }
        let _g = ResetGuard;
        let run_prefs = |name: &str, page: usize, state: &'static str| -> RgbaImage {
            let img = app_shot(name, "Mixer", [1920, 1080], move |app| {
                crate::shotstate::reset_for_test();
                app.show_settings = true;
                app.settings_page = page;
                crate::shotstate::apply(app, state);
            });
            assert!(img.pixels().any(|p| p[0] > 40 || p[1] > 40 || p[2] > 40), "{name} should render content");
            img
        };

        let ticks_110 = run_prefs("sprint-close-ticks-110.png", 10, "ticks=110");
        let ticks_000 = run_prefs("sprint-close-ticks-000.png", 10, "ticks=000");
        assert_ne!(ticks_110.as_raw(), ticks_000.as_raw(), "ticks=110 and ticks=000 should produce distinct Mixer Layout renders");

        let _ = run_prefs("sprint-close-lay-skin.png", 19, "rig,board,lay=skin-open");
        let _ = run_prefs("sprint-close-x1-both.png", 22, "x1=both,dka=picker");
        let _ = run_prefs("sprint-close-x1-one.png", 22, "x1=one,midi=unrecognised,drv=confirm");
        let _ = run_prefs("sprint-close-x1-nodrv.png", 22, "x1=nodriver");
        let _ = run_prefs("sprint-close-global-expand.png", 12, "expand");

        let _ = app_shot("sprint-close-first-run-7.png", "Mixer", [1920, 1080], |app| {
            crate::shotstate::reset_for_test();
            crate::shotstate::apply(app, "first-run=7");
            assert!(app.rig.open && app.rig.step == 7, "first-run=7 should open the guided setup dialog at step 7");
        });
    }
}

/// HV-065, end to end: the real browser drawn headless; every keyboard or encoder move of the
/// selection (steps, a fast turn, top, bottom) leaves the selected row fully inside the list.
#[test]
fn the_track_list_follows_the_selection() {
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let (w, h) = (1920u32, 1080u32);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    crate::app::ShotOpts { layout: Some("Browser".into()), decks: None, deck_size: None, external: false, no_mixer: false, wave_mode: None }.apply(&mut app);
    // enough rows to scroll: copies of the demo entries
    let base = app.entries.clone();
    assert!(!base.is_empty(), "the headless app has no entries");
    while app.entries.len() < 300 {
        let mut e = base[app.entries.len() % base.len()].clone();
        e.title = format!("{} {}", e.title, app.entries.len());
        app.entries.push(e);
    }
    app.lib.generation += 1;
    let mut frame = eframe::Frame::_new_kittest();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
    let mut t = 0.0;
    let mut run = |app: &mut crate::app::App, frames: usize| {
        for _ in 0..frames {
            t += 1.0 / 60.0;
            let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(t), ..Default::default() };
            raw.viewports.insert(egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() });
            ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut frame)).textures_delta.clear();
        }
    };
    run(&mut app, SETTLE_FRAMES);
    assert!(app.vis.len() >= 100, "only {} rows listed", app.vis.len());
    let check = |app: &crate::app::App, what: &str| {
        let (row_h, view_h) = app.list_view;
        let p = app.selected.and_then(|s| app.vis.iter().position(|&x| x == s)).expect("a selection") as f32;
        let (top, bot) = (p * row_h, (p + 1.0) * row_h);
        assert!(top >= app.list_off - 0.5 && bot <= app.list_off + view_h + 0.5, "{what}: row {p} ({top}..{bot}) outside {}..{}", app.list_off, app.list_off + view_h);
    };
    app.select_row(0, false);
    run(&mut app, 2);
    for i in 0..60 {
        app.list_step(1, false);
        run(&mut app, 1);
        check(&app, &format!("step down {i}"));
    }
    // a fast encoder turn: several steps in one frame
    for _ in 0..12 {
        app.list_step(1, false);
    }
    run(&mut app, 1);
    check(&app, "fast turn");
    app.select_row(app.vis.len() - 1, false);
    run(&mut app, 1);
    check(&app, "bottom");
    for i in 0..40 {
        app.list_step(-3, false);
        run(&mut app, 1);
        check(&app, &format!("step up {i}"));
    }
    app.select_row(0, false);
    run(&mut app, 1);
    check(&app, "top");
}

#[test]
fn a_soak_starts_from_track_decks_whatever_the_saved_settings_say() {
    // HV-086: the Yoga's one-hour benchmark read Stem Decks from the saved settings and started a
    // separation for every load
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    app.prefs.stem_flavor = [true; crate::engine::NDECKS];
    app.prefs.remix_flavor[1] = true;
    app.prefs.live_flavor[2] = true;
    app.prefs.stems_library = true;
    app.prefs.stems_speed = crate::app::StemSpeed::Instant;
    app.soak_deck_setup();
    assert!(app.prefs.stem_flavor.iter().all(|f| !f), "all Track Decks");
    assert!(!app.prefs.remix_flavor.iter().any(|f| *f) && !app.prefs.live_flavor.iter().any(|f| *f));
    assert!(!app.prefs.stems_library && app.prefs.stems_speed == crate::app::StemSpeed::Live, "a soak keeps the default live stems path");
}

#[test]
fn a_plain_soak_load_starts_no_stems() {
    // HV-086 (rc.53): the default Load as Stem gesture made every load in a soak a Stem Deck, and a
    // song without stems then started HT-Demucs; a soak's loads follow the deck's flavour
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    assert!(app.prefs.stem_on_alt, "the default (HV-122): a plain load is a Track load; Load as Stem is on Shift");
    app.soak_deck_setup();
    let engine = app.engine.clone();
    for d in 0..2 {
        app.prefs.duplicate_same = false;
        app.request_load(d, d, &mut engine.lock().unwrap(), false);
        let t0 = std::time::Instant::now();
        while app.loading[d].is_some() && t0.elapsed() < std::time::Duration::from_secs(120) {
            app.poll(&mut engine.lock().unwrap());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.loading[d].is_none(), "the load finished");
        for _ in 0..30 {
            app.poll(&mut engine.lock().unwrap());
        }
        assert!(!app.prefs.stem_flavor[d], "deck {d} stays a Track Deck");
        assert!(app.live_stems[d].is_none() && app.stem_loading[d].is_none(), "no stems started for deck {d}");
        assert!(engine.lock().unwrap().decks[d].stems.is_none());
    }
}

#[test]
fn loading_onto_a_playing_deck_follows_the_loading_preference() {
    // HV-068: with Preferences > Loading > "Loading only into stopped Deck" off, a load onto a
    // playing deck (X1 browse push, keyboard or drop) puts the track in; with it on, it is refused
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    assert!(app.entries.len() >= 2, "the headless app needs two demo entries");
    let engine = app.engine.clone();
    // the load runs on a thread of its own: on a busy machine (the whole suite, a build) it took
    // over 5 s, the old wait's limit (14 Nov 2026); the test is about the outcome, not the speed
    let wait = |app: &mut crate::app::App, d: usize| {
        let t0 = std::time::Instant::now();
        while t0.elapsed() < std::time::Duration::from_secs(120) {
            app.poll(&mut engine.lock().unwrap());
            if app.loading[d].is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the load never finished (120 s)");
    };
    // a track on deck A, playing
    app.prefs.loading_only_stopped = false;
    app.prefs.duplicate_same = false; // the decks start with demo tracks: no Duplicate Deck here
    app.request_load(0, 0, &mut engine.lock().unwrap(), false);
    wait(&mut app, 0);
    engine.lock().unwrap().decks[0].playing = true;
    // off: the next track goes in (stopped at its cue: the manual says nothing more)
    app.request_load(0, 1, &mut engine.lock().unwrap(), false);
    assert!(app.loading[0].is_some(), "the load starts: {}", app.message);
    wait(&mut app, 0);
    assert_eq!(engine.lock().unwrap().decks[0].lib_idx, Some(1), "the new track is on the deck");
    // a deck that starts playing while the load runs gets the track too
    app.request_load(0, 0, &mut engine.lock().unwrap(), false);
    engine.lock().unwrap().decks[0].playing = true;
    wait(&mut app, 0);
    assert_eq!(engine.lock().unwrap().decks[0].lib_idx, Some(0));
    // on: a playing deck refuses, at the request and at the end of a load alike
    app.prefs.loading_only_stopped = true;
    engine.lock().unwrap().decks[0].playing = true;
    app.request_load(0, 1, &mut engine.lock().unwrap(), false);
    assert!(app.loading[0].is_none(), "refused at the request");
    engine.lock().unwrap().decks[0].playing = false;
    app.request_load(0, 1, &mut engine.lock().unwrap(), false);
    engine.lock().unwrap().decks[0].playing = true;
    wait(&mut app, 0);
    assert_eq!(engine.lock().unwrap().decks[0].lib_idx, Some(0), "refused when the deck started meanwhile");
}

#[test]
fn a_new_recording_shows_in_audio_recordings_without_refresh() {
    // HV-071: with Audio Recordings open, a file that appears when the recorder stops is listed
    // at once (the stop calls refresh_recordings, which redraws the list)
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let dir = std::env::temp_dir().join(format!("hv071-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    app.prefs.rec_dir = Some(dir.clone());
    app.set_view(crate::collection::View::Recordings);
    let engine = app.engine.clone();
    app.refresh_vis(&engine.lock().unwrap());
    let listed = |app: &crate::app::App| app.vis.iter().filter(|&&i| app.entries[i].path.as_ref().is_some_and(|p| p.starts_with(&dir))).count();
    assert_eq!(listed(&app), 0);
    std::fs::write(dir.join("Mix 2026-11-08 22-00-00.wav"), b"RIFF").unwrap();
    app.refresh_recordings();
    app.refresh_vis(&engine.lock().unwrap());
    assert_eq!(listed(&app), 1, "the new recording is listed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "env: HV-077 working-session render requires HV077_TRACK and HV077_POS"]
fn hv077_render_a_real_track_on_deck_a() {
    // the same track and position as a Traktor 4.4.1 capture, for side-by-side looks at the
    // waveform; writes target/hv077/<layout>.png
    let track = std::env::var("HV077_TRACK").expect("HV077_TRACK");
    let pos: f64 = std::env::var("HV077_POS").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let layout = std::env::var("HV077_LAYOUT").unwrap_or_else(|_| "Essential".into());
    // HV077_MODE: the colour mode by name (Ultraviolet, Infrared, X-Ray, Spectrum), not saved
    let mode = std::env::var("HV077_MODE").ok().and_then(|n| crate::widgets::WAVE_MODES.into_iter().find(|m| m.name().eq_ignore_ascii_case(&n)));
    if let Some(m) = mode {
        crate::widgets::set_wave_mode_unsaved(m);
    }
    // HV077_LOOK=classic: the look of rc.27/28 (`WaveLook`)
    let classic = std::env::var("HV077_LOOK").is_ok_and(|l| l == "classic");
    crate::widgets::set_wave_look_unsaved(if classic { crate::widgets::WaveLook::Classic } else { crate::widgets::WaveLook::Fitted });
    let t = crate::track::load_file_quiet(Path::new(&track), "track".into(), String::new()).expect("load");
    // HV077_SIZE=3840x2097: the render size (the Traktor captures are 4K unscaled)
    let size: [u32; 2] = std::env::var("HV077_SIZE").ok().and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1920, 1080]);
    let spec = RenderSpec { layout: layout.clone(), size, decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let r = render_with(&spec, |app| {
        let mut eng = app.engine.lock().unwrap();
        let sr = t.sr as f64;
        eng.decks[0].load(std::sync::Arc::new(t), None);
        eng.decks[0].pos = pos * sr;
    })
    .expect("render");
    let dir = repo_root().join("app").join("target").join("hv077");
    std::fs::create_dir_all(&dir).unwrap();
    let tag = mode.map(|m| format!("-{}", m.name().to_lowercase())).unwrap_or_default() + if classic { "-classic" } else { "" };
    r.image.save(dir.join(format!("{layout}{tag}.png"))).unwrap();
}

#[test]
#[ignore = "env: HV-077 color/dynamics scoring requires HV077_DIR"]
fn hv077_score_tracks_for_colour_range() {
    // per quarter-second column (loud enough to show): the share of low and high band energy,
    // which sets the colour. Colour range = how far those shares spread over the track (p90 - p10
    // of each); dynamics = loud vs quiet columns in dB (p95 / p10 of the level)
    let dir = PathBuf::from(std::env::var("HV077_DIR").expect("HV077_DIR"));
    let pct = |v: &mut Vec<f32>, p: f32| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[((v.len() - 1) as f32 * p) as usize]
    };
    println!("score|lo_spread|hi_spread|dyn_db|file");
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let Ok(t) = crate::track::load_file_quiet(&e.path(), "t".into(), String::new()) else { continue };
        let per = ((t.wave.len() as f64 / (t.frames as f64 / t.sr as f64)) * 0.25).max(1.0) as usize;
        let cols: Vec<_> = (0..t.wave.len() / per).map(|i| crate::wave::column(&t.wave, i * per, i * per + per - 1)).collect();
        let mut lv: Vec<f32> = cols.iter().map(|c| c.rms).collect();
        let loud = pct(&mut lv.clone(), 0.95);
        let (mut lo, mut hi) = (Vec::new(), Vec::new());
        for c in cols.iter().filter(|c| c.rms > loud * 0.1) {
            let s = c.lo + c.mid + c.hi + 1e-9;
            lo.push(c.lo / s);
            hi.push(c.hi / s);
        }
        if lo.len() < 20 {
            continue;
        }
        let los = pct(&mut lo, 0.9) - pct(&mut lo, 0.1);
        let his = pct(&mut hi, 0.9) - pct(&mut hi, 0.1);
        lv.retain(|&r| r > 1e-4);
        let dynd = 20.0 * (pct(&mut lv, 0.95) / pct(&mut lv, 0.1)).log10();
        println!("{:.3}|{los:.3}|{his:.3}|{dynd:.1}|{}", los + his + dynd / 100.0, e.file_name().to_string_lossy());
    }
}

#[test]
#[ignore = "env: HV-077 waveform band export requires HV077_TRACK and HV077_CSV"]
fn hv077_dump_bands() {
    // one row per waveform bin: time (s), low, mid, high band RMS, sample max and min, full RMS
    let track = std::env::var("HV077_TRACK").expect("HV077_TRACK");
    let from: f64 = std::env::var("HV077_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let to: f64 = std::env::var("HV077_TO").ok().and_then(|s| s.parse().ok()).unwrap_or(f64::MAX);
    let t = crate::track::load_file_quiet(Path::new(&track), "t".into(), String::new()).expect("load");
    let secs_per_bin = t.frames as f64 / t.sr as f64 / t.wave.len() as f64;
    let mut out = String::from("t,lo,mid,hi,max,min,rms\n");
    for (i, c) in t.wave.iter().enumerate() {
        let s = i as f64 * secs_per_bin;
        if (from..to).contains(&s) {
            out.push_str(&format!("{s:.4},{},{},{},{},{},{}\n", c[0], c[1], c[2], c[3], c[4], c[5]));
        }
    }
    std::fs::write(std::env::var("HV077_CSV").expect("HV077_CSV"), out).unwrap();
}

#[test]
#[ignore = "env: gain.autogain comparison requires HV_GAIN_NML and HV_GAIN_CSV"]
fn autogain_compare_with_traktor() {
    // per analysed track: Traktor's gain (PERCEIVED_DB, else ANALYZED_DB), Harvesta's auto gain
    // today, the plain RMS (dBFS), a K-weighted loudness (BS.1770 pre-filter and RLB, ungated,
    // dB) and the peak; files are read only
    let nml = std::fs::read_to_string(std::env::var("HV_GAIN_NML").expect("HV_GAIN_NML")).unwrap();
    let imp = crate::collection::parse_nml_collection(&nml);
    let mut out = String::from("traktor_db,harvesta_db,rms_db,k_db,peak_db,file\n");
    for e in imp.tracks.iter().filter(|e| e.gain_db.is_some()) {
        let Some(p) = e.path.clone() else { continue };
        let Ok(t) = crate::track::load_file_quiet(&p, "t".into(), String::new()) else { continue };
        let sr = t.sr as f64;
        // BS.1770 K-weighting: high shelf then high pass (biquads for the file's rate)
        let shelf = biquad_shelf(sr);
        let hp = biquad_hp(sr);
        let (mut sum_sq, mut k_sq, mut peak) = (0.0f64, 0.0f64, 0.0f32);
        for ch in 0..2 {
            let (mut s1, mut s2) = ([0.0f64; 4], [0.0f64; 4]);
            for f in 0..t.frames {
                let x = t.data[f * 2 + ch];
                peak = peak.max(x.abs());
                sum_sq += (x as f64) * (x as f64);
                let y = run(&shelf, &mut s1, x as f64);
                let z = run(&hp, &mut s2, y);
                k_sq += z * z;
            }
        }
        let n = (t.frames * 2).max(1) as f64;
        let rms_db = 10.0 * (sum_sq / n).max(1e-12).log10();
        let k_db = -0.691 + 10.0 * (k_sq / n * 2.0).max(1e-12).log10();
        out.push_str(&format!("{},{},{rms_db:.2},{k_db:.2},{:.2},{}\n", e.gain_db.unwrap(), crate::library::auto_gain_db(&t), 20.0 * peak.max(1e-6).log10(), p.display().to_string().replace(',', ";")));
    }
    std::fs::write(std::env::var("HV_GAIN_CSV").expect("HV_GAIN_CSV"), out).unwrap();

    fn run(c: &[f64; 5], s: &mut [f64; 4], x: f64) -> f64 {
        // direct form I: b0 b1 b2 a1 a2; s = x1 x2 y1 y2
        let y = c[0] * x + c[1] * s[0] + c[2] * s[1] - c[3] * s[2] - c[4] * s[3];
        *s = [x, s[0], y, s[2]];
        y
    }
    fn biquad_shelf(sr: f64) -> [f64; 5] {
        let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
        let k = (std::f64::consts::PI * f0 / sr).tan();
        let vh = 10f64.powf(g / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    }
    fn biquad_hp(sr: f64) -> [f64; 5] {
        let (f0, q) = (38.13547087602444, 0.5003270373238773);
        let k = (std::f64::consts::PI * f0 / sr).tan();
        let a0 = 1.0 + k / q + k * k;
        [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    }
}

#[test]
#[ignore = "artifact-dump: HV-078 renders every Preferences page to reference/visual/hv078/ (or HV078_OUT)"]
fn hv078_render_the_preferences_pages() {
    let dir = std::env::var_os("HV078_OUT").map(PathBuf::from).unwrap_or_else(|| repo_root().join("reference").join("visual").join("hv078"));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    for (i, name) in crate::ui_settings::PAGES.iter().enumerate() {
        let r = render_with(&spec, |app| {
            app.prefs_full = false;
            app.show_settings = true;
            app.settings_page = i;
        })
        .expect("render");
        r.image.save(dir.join(format!("{:02}-{}.png", i + 1, name.to_lowercase().replace(' ', "-")))).unwrap();
    }
    // Output Routing again with External mixing (the page differs)
    let r = render_with(&spec, |app| {
        app.prefs_full = false;
        app.show_settings = true;
        app.settings_page = 1;
        app.engine.lock().unwrap().mixing = crate::outputs::MixingMode::External;
    })
    .expect("render");
    r.image.save(dir.join("02b-output-routing-external.png")).unwrap();
}

/// Fails the test run instead of hanging it when `f` does not return in time (a deadlock).
fn within<T>(secs: u64, what: &'static str, f: impl FnOnce() -> T) -> T {
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d2 = done.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(secs));
        if !d2.load(Ordering::SeqCst) {
            eprintln!("DEADLOCK: {what} did not return in {secs} s");
            std::process::exit(101);
        }
    });
    let r = f();
    done.store(true, Ordering::SeqCst);
    r
}

#[test]
fn the_no_stems_window_does_not_lock_the_engine_the_frame_holds() {
    // rc.34: the Carbon froze (white window) when a Stem Deck got a song without stems: the
    // "This song has no stems yet" window locked the engine again inside the frame's own lock
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    app.stem_offer = Some((3, Some(0)));
    within(20, "the no-stems window with the engine held", || {
        let mut eng = engine.lock().unwrap();
        ctx.run_ui(egui::RawInput::default(), |ui| app.library_windows(ui.ctx(), &mut eng)).textures_delta.clear();
    });
    // Import Settings runs inside the frame too: applying them uses the engine it is given
    within(20, "applying imported settings with the engine held", || {
        let mut eng = engine.lock().unwrap();
        app.apply_settings(crate::app::Settings::default(), &mut eng);
    });
}

#[test]
fn the_user_interface_never_locks_the_engine_inside_a_frame() {
    // rc.34: std's Mutex is not re-entrant, and a frame holds the engine from its start to
    // `drop(eng)`; code that runs in a frame takes the `eng` it is given. The only locks of the
    // engine by name are the start-up ones and those after the frame has let it go, listed here.
    // app.rs: App::new (2), the start-up screenshot set-up, start_audio (4, after drop(eng); HV-079 reads the Loop Recorder source),
    // the frame's own lock, the recording folder chooser (after drop(eng)), the settings save
    // and (rc.37) App::logic while the window is hidden (no frame then; its lock ends before `ui`)
    // ui_rig.rs: switching rig profiles, from rig_after_frame (after drop(eng))
    let allowed: &[(&str, usize)] = &[("app.rs", 11), ("ui_rig.rs", 2)];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let p = entry.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !(name.starts_with("ui_") || name == "app.rs" || name == "browser_logic.rs" || name == "widgets.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&p).unwrap();
        // the code before the file's tests
        let code = src.split("#[cfg(test)]").next().unwrap();
        let n = code.lines().filter(|l| l.contains("engine.lock()") || l.contains("e.lock().unwrap()")).count();
        let ok = allowed.iter().find(|(f, _)| *f == name).map(|(_, n)| *n).unwrap_or(0);
        assert!(n <= ok, "{name}: {n} engine locks outside a frame's `eng` (allowed {ok}); a lock inside a frame deadlocks");
    }
}

#[test]
fn a_close_while_minimized_still_runs_the_closing_work() {
    // rc.37: the Yoga, 12 Nov 2026: a Windows Update restart with Harvesta minimized. eframe
    // calls only App::logic for a hidden window, so the closing work (recording finished,
    // collection and settings saved, sound card closed) runs from there too
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let mut frame = eframe::Frame::_new_kittest();
    let input = |minimized: bool| {
        let mut raw = egui::RawInput::default();
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo { minimized: Some(minimized), occluded: Some(false), events: vec![egui::ViewportEvent::Close], ..Default::default() },
        );
        raw
    };
    // shown: `ui` does the closing work, `logic` leaves it
    let _ = ctx.run_logic(&input(false), |c| eframe::App::logic(&mut app, c, &mut frame));
    assert!(!app.closed_once, "a shown window closes in its frame");
    // minimized: no frame comes, `logic` does it
    let _ = ctx.run_logic(&input(true), |c| eframe::App::logic(&mut app, c, &mut frame));
    assert!(app.closed_once, "a minimized window's close runs the closing work");
}

/// HV-085: the rig guide's steps, for the report (reference/handoff/hv085/). Run with
/// `cargo test --release hv085_render_the_rig_guide -- --ignored`.
#[test]
#[ignore = "artifact-dump: renders rig guide PNGs to reference/handoff/hv085"]
fn hv085_render_the_rig_guide() {
    use crate::rig::{Driver, Found, KNOWN};
    let dir = repo_root().join("reference").join("handoff").join("hv085");
    std::fs::create_dir_all(&dir).unwrap();
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 760], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let cards = || {
        vec![
            crate::audio::DevInfo { host: "WASAPI".into(), name: "Speakers (Realtek(R) Audio)".into(), outputs: 2, rates: vec![48000], format: "F32".into(), buffer: None },
            crate::audio::DevInfo { host: "ASIO".into(), name: "Xone:DB2 USB ASIO driver".into(), outputs: 8, rates: vec![48000], format: "I24".into(), buffer: Some((512, 512)) },
            crate::audio::DevInfo { host: "ASIO".into(), name: "MIXTRACK PRO FX ASIO".into(), outputs: 4, rates: vec![44100, 48000], format: "I24".into(), buffer: Some((64, 2048)) },
        ]
    };
    let found = || {
        vec![
            Found { known: &KNOWN[0], count: 1, driver: Driver::Ok(Some("2.9.91.0".into())) },
            Found { known: &KNOWN[1], count: 2, driver: Driver::Missing },
        ]
    };
    for step in 0..crate::ui_rig::STEPS.len() {
        let r = render_with(&spec, |app| {
            app.dev_infos = cards();
            app.open_rig_guide(step);
            app.rig.set_found(found(), vec!["Launchkey Mini MK3".into()]);
            app.rig.new_name = "Gig: DB2 + 2 X1".into();
        })
        .expect("render");
        r.image.save(dir.join(format!("{}-{}.png", step + 1, crate::ui_rig::STEPS[step].to_lowercase().replace(' ', "-")))).unwrap();
    }
    // the guided set-up, a few controls in
    let r = render_with(&spec, |app| {
        app.dev_infos = cards();
        app.open_rig_guide(crate::firstrun::Step::Controllers.index());
        app.rig.set_found(found(), vec!["Launchkey Mini MK3".into()]);
        let mut g = crate::ui_rig::Guided::new("Launchkey Mini MK3");
        for n in 0..4u8 {
            g.feed("Launchkey Mini MK3", crate::midi::MidiSrc::note(0, 40 + n), 127);
        }
        g.feed("Launchkey Mini MK3", crate::midi::MidiSrc::note(0, 40), 127);
        app.kb.guided = Some(g);
    })
    .expect("render");
    r.image.save(dir.join("5b-guided-set-up.png")).unwrap();
    // the live picture of a guided mapping in the Controller Manager (with SHIFT)
    let r = render_with(&RenderSpec { size: [1100, 900], ..spec.clone() }, |app| {
        use crate::midi::MidiSrc;
        let mut learned: Vec<Option<MidiSrc>> = vec![None; crate::rig::GUIDE.len()];
        for (k, l) in learned.iter_mut().enumerate().take(crate::rig::shift_at()) {
            *l = Some(if k < 11 || (11..22).contains(&k) { MidiSrc::note(if k < 11 { 0 } else { 1 }, 10 + k as u8) } else { MidiSrc::cc(15, k as u8) });
        }
        let at = crate::rig::shift_at();
        learned[at] = Some(MidiSrc::note(15, 63));
        learned[at + 1] = learned[0];
        learned[at + 4] = learned[11];
        app.kb.maps.push(crate::rig::guided_mapping("Launchkey Mini MK3", Some("Launchkey Mini MK3"), &learned));
        app.kb.sel = app.kb.maps.len() - 1;
        app.kb.show_keyboard = true;
        app.prefs_full = false;
        app.show_settings = true;
        app.settings_page = crate::ui_settings::PAGES.iter().position(|p| *p == "Controller Manager").unwrap_or(0);
    })
    .expect("render");
    r.image.save(dir.join("8-device-picture.png")).unwrap();
}

/// rc.40: the test commands end to end on the headless app: `--load` puts a file on deck A,
/// `--fx` sets FX unit 1 to the Pattern Player, and the script's actions run in time and log the
/// decks' and the clock's state.
#[test]
fn the_test_commands_load_a_file_and_run_a_script() {
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("hv-testrun-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // a 10 s 16-bit stereo WAV of a quiet tone
    let wav = dir.join("tone.wav");
    let (sr, n) = (44100u32, 44100usize * 10);
    let mut b = Vec::new();
    let data_len = (n * 4) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let v = ((i as f32 * 0.0313).sin() * 3000.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&wav, b).unwrap();
    let script = dir.join("s.txt");
    std::fs::write(&script, "t=0.2 play A\nt=0.3 master clock\nt=0.4 clock 124\nt=0.5 log\nt=0.6 pp stop 1\n").unwrap();
    let args: Vec<String> = ["harvesta", "--load", &format!("A={}", wav.display()), "--track", "--fx", "1=pattern:snare,2", "--script", &script.display().to_string()].iter().map(|s| s.to_string()).collect();
    let cmds = crate::testrun::TestCmds::parse(&args).unwrap().unwrap();
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    app.test = Some(crate::testrun::TestRun::new(cmds));
    let engine = app.engine.clone();
    let _ = crate::health::take_events();
    for _ in 0..800 {
        let mut eng = engine.lock().unwrap();
        app.poll(&mut eng);
        app.testrun_step(&ctx, &mut eng, 0.01);
        drop(eng);
        std::thread::sleep(Duration::from_millis(5));
    }
    let ev = crate::health::take_events();
    let find = |kind: &str, has: &str| ev.iter().any(|e| e.0 == kind && e.1.contains(has));
    assert!(find("test_run", "start: load A="), "{ev:?}");
    assert!(find("test_run", "deck A: tone as a track: loaded"), "{ev:?}");
    assert!(find("pattern_player", "FX unit 1: play (Snare, pattern 2)"), "{ev:?}");
    assert!(find("pattern_player", "FX unit 1: stop"), "{ev:?}");
    let state = ev.iter().filter(|e| e.0 == "script_state").map(|e| e.1.clone()).collect::<Vec<_>>();
    assert!(state.iter().any(|s| s.contains("clock 124.000 BPM") && s.contains("master clock") && s.contains("| A: ") && s.contains(" playing") && s.contains("| pp1: ")), "{state:#?}");
    let eng = engine.lock().unwrap();
    assert!(eng.decks[0].playing && eng.master_deck.is_none() && !eng.auto_master);
    assert_eq!(eng.fx.units[0].mode, crate::fx::FxMode::PatternPlayer);
    assert!(eng.decks[0].fx[0], "the unit was assigned to deck A");
    drop(eng);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "artifact-dump: HV-077 stripe CSV export to app/target/hv077/stripe.csv requires HV077_TRACK"]
fn hv077_dump_stripe() {
    let track = std::env::var("HV077_TRACK").expect("HV077_TRACK");
    let t = crate::track::load_file_quiet(Path::new(&track), "track".into(), String::new()).expect("load");
    // HV077_PATH=legacy dumps the earlier (one-pole, HSV) pipeline, anything else the traced one
    let st = crate::stripe::analyse(&t.data, t.sr, std::env::var("HV077_PATH").map_or(true, |p| p != "legacy"));
    let dir = repo_root().join("app").join("target").join("hv077");
    std::fs::create_dir_all(&dir).unwrap();
    let mut out = String::from("height,low,mid,high
");
    for c in &st.cols {
        out.push_str(&format!("{},{},{},{}
", c.height, c.band[0], c.band[1], c.band[2]));
    }
    std::fs::write(dir.join("stripe.csv"), out).unwrap();
    println!("{} columns, {:.1} s, norm {}", st.cols.len(), t.seconds(), st.norm);
}

#[test]
fn the_stem_button_turns_a_deck_into_a_stem_deck_and_back_and_lights_while_it_is_one() {
    // HV-122 (2), (5): a press asks for what the deck letter menu asks for, and the button is lit on a Stem Deck
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    let d = 1;
    assert_eq!(app.deck_flavor(d), crate::ui_remix::Flavor::Track);
    for (was_stem, now_stem) in [(false, true), (true, false)] {
        app.rmx_ui.flavor_req.push((d, crate::ui_deck::stem_toggle_target(was_stem)));
        app.poll(&mut engine.lock().unwrap());
        assert_eq!(app.prefs.stem_flavor[d], now_stem, "a press on a {} turns it into a {}", if was_stem { "Stem Deck" } else { "Track Deck" }, if now_stem { "Stem Deck" } else { "Track Deck" });
        assert_eq!(engine.lock().unwrap().decks[d].stems_off, !now_stem, "the engine follows (the HV-096 ramps do the change without a click)");
    }
    // a Remix Deck pressed with STEM ends as a Stem Deck, as the menu does
    app.prefs.remix_flavor[d] = true;
    app.rmx_ui.flavor_req.push((d, crate::ui_deck::stem_toggle_target(false)));
    app.poll(&mut engine.lock().unwrap());
    assert!(app.prefs.stem_flavor[d] && !app.prefs.remix_flavor[d]);
}

#[test]
fn the_stem_button_is_drawn_beside_master_and_lit_on_a_stem_deck() {
    let spec = RenderSpec { layout: "Extended".into(), size: [3840, 2097], decks: Some(4), deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let off = render_with(&spec, |_| {}).expect("render");
    // a second render of the same thing: pixels that differ between the two change by themselves (a clock, a
    // blinking light, a status line) and are left out of the comparison
    let off2 = render_with(&spec, |_| {}).expect("render");
    let on = render_with(&spec, |app| app.prefs.stem_flavor[0] = true).expect("render");
    // the sync row of deck A: the lit button changes a block of pixels about 50 x 19 (at 3840 wide, in 2x scale)
    let (mut minx, mut maxx, mut miny, mut maxy, mut n) = (u32::MAX, 0u32, u32::MAX, 0u32, 0u32);
    for (x, y, p) in off.image.enumerate_pixels() {
        let q = on.image.get_pixel(x, y);
        let own = off2.image.get_pixel(x, y);
        if p.0.iter().zip(own.0.iter()).any(|(a, b)| a.abs_diff(*b) > 24) {
            continue;
        }
        // the title strip above the decks has a few pixels that change by themselves now and then (the
        // clock): only the deck's rows count (the STEM button is in the sync row, below y 100)
        if y < 100 {
            continue;
        }
        if p.0.iter().zip(q.0.iter()).any(|(a, b)| a.abs_diff(*b) > 24) {
            n += 1;
            (minx, maxx, miny, maxy) = (minx.min(x), maxx.max(x), miny.min(y), maxy.max(y));
        }
    }
    assert!(n > 200, "the button lights: {n} pixels changed");
    assert!(maxx - minx < 160 && maxy - miny < 60, "only the STEM button changes: {minx}..{maxx} x {miny}..{maxy}");
}

#[test]
fn a_loop_is_saved_when_its_first_pass_ends_and_deleting_it_from_the_list_clears_the_recorder() {
    // HV-114 as the user does it: record a loop (the first pass ends), it is kept in the loops folder, it is listed, deleting
    // it from the list clears the recorder, and a loop brought back from the list is cleared the same way
    use crate::loop_store::LoopStore;
    use crate::looprec::State;
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let dir = std::env::temp_dir().join(format!("hv114-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Arc::new(LoopStore::open(&dir, 1 << 30).unwrap());
    app.mx.loops.use_store(store.clone());
    let engine = app.engine.clone();
    {
        let mut eng = engine.lock().unwrap();
        eng.looprec.state = State::Recording;
        eng.looprec.size = 4;
        app.keep_finished_loops(&eng);
        eng.looprec.state = State::Ready;
        eng.looprec.len = 2000;
        app.keep_finished_loops(&eng); // the first pass has ended: a copy is asked for
    }
    // the audio side's copy comes back (the loop's frames), and the frame queues it for the saver thread
    let tag = crate::ui_master::LOOP_SAVE_TAG + 1;
    app.mx.saved_bufs.push((tag, vec![[0.25, -0.25]; 2000]));
    app.keep_finished_loops(&engine.lock().unwrap());
    app.mx.loops.flush();
    let items = store.list();
    assert_eq!(items.len(), 1, "the first loop is in the loops folder: {}", dir.display());
    assert!(dir.join(&items[0].id).is_dir() && items[0].error.is_none());
    app.keep_finished_loops(&engine.lock().unwrap()); // the saver's id reaches the user interface
    assert_eq!(app.mx.lr_origin_for_test().as_deref(), Some(items[0].id.as_str()), "the recorder knows which stored loop it holds");
    // deleting that loop from the list: the recorder is cleared (the delete op goes to the audio thread)
    store.delete(&items[0].id).unwrap();
    app.on_list_action(crate::ui_loop_list::ListAction::Deleted(items[0].id.clone()), &engine.lock().unwrap());
    assert!(app.mx.lr_origin_for_test().is_none(), "the recorder was told to clear");
    // a second loop is added next to the first
    {
        let mut eng = engine.lock().unwrap();
        eng.looprec.state = State::Empty;
        app.keep_finished_loops(&eng);
        eng.looprec.state = State::Recording;
        app.keep_finished_loops(&eng);
        eng.looprec.state = State::Ready;
        app.keep_finished_loops(&eng);
    }
    app.mx.saved_bufs.push((crate::ui_master::LOOP_SAVE_TAG + 2, vec![[0.1; 2]; 2000]));
    app.keep_finished_loops(&engine.lock().unwrap());
    app.mx.loops.flush();
    assert_eq!(store.list().len(), 1, "only the second loop is listed now");
    // bringing a stored loop back sets what the recorder holds; deleting another one leaves the recorder alone
    let id = store.list()[0].id.clone();
    app.load_stored_loop(&id, &engine.lock().unwrap());
    assert_eq!(app.mx.lr_origin_for_test().as_deref(), Some(id.as_str()));
    app.on_list_action(crate::ui_loop_list::ListAction::Deleted("another".into()), &engine.lock().unwrap());
    assert_eq!(app.mx.lr_origin_for_test().as_deref(), Some(id.as_str()), "another loop's deletion keeps it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "stems")]
#[test]
fn two_stem_decks_loaded_in_the_same_frame_load_their_stems_one_after_the_other() {
    // HV-021 (the 3-hour soak's two loads in one second): the stems of two decks whose songs arrive in the same
    // frame are not read at the same time; the second waits (logged) and follows
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let dir = std::env::temp_dir().join(format!("hv-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mode = app.stems_mode();
    let mut idx = Vec::new();
    for (name, hz) in [("a.wav", 220.0), ("b.wav", 330.0)] {
        let f = dir.join(name);
        crate::track::write_test_wav(&f, 6, hz);
        // the stems of the song, as the store holds them (a quarter of the song each)
        let t = crate::track::load_file_quiet(&f, String::new(), String::new()).unwrap();
        let quarter: Vec<f32> = t.data.iter().map(|v| v * 0.25).collect();
        crate::stems::write_cache(&crate::stems::cache_dir(), &f, mode, t.sr, &[quarter.clone(), quarter.clone(), quarter.clone(), quarter]).unwrap();
        idx.push(app.add_file_entry(&f));
    }
    // a plain load is Load as Stem here
    app.prefs.stem_on_alt = false;
    app.prefs.duplicate_same = false;
    let engine = app.engine.clone();
    let _ = crate::health::take_events();
    for d in 0..2 {
        app.request_load(d, idx[d], &mut engine.lock().unwrap(), false);
    }
    // both songs are decoded and waiting: one poll hands both to their decks in the same frame
    std::thread::sleep(std::time::Duration::from_millis(1500));
    app.poll(&mut engine.lock().unwrap());
    let started = (0..2).filter(|&d| app.stem_loading[d].is_some()).count();
    assert_eq!((started, app.load_gate.waiting()), (1, 1), "one stems load runs, the other waits");
    let t0 = std::time::Instant::now();
    while (0..2).any(|d| engine.lock().unwrap().decks[d].stems.is_none()) && t0.elapsed() < std::time::Duration::from_secs(60) {
        app.poll(&mut engine.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!((0..2).all(|d| engine.lock().unwrap().decks[d].stems.is_some()), "both decks got their stems, one after the other");
    assert_eq!(app.load_gate.waiting(), 0);
    let ev = crate::health::take_events();
    assert!(ev.iter().any(|(k, d)| k == "load_gate" && d.contains("waited")), "the wait is logged: {ev:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// HV-149: one picture per step of the guided setup, for a look at the pages (generic gear: a laptop card, a USB card with four
/// outputs, one unknown MIDI controller). Run with a fresh data folder:
/// `HARVESTA_DATA_DIR=<empty folder> HV149_SHOTS=<out folder> cargo test hv149_render_the_first_run_guide -- --ignored`.
#[test]
fn hv149_render_the_first_run_guide() {
    // only when HV149_SHOTS names a folder: it writes one picture per guide step there
    let Ok(out) = std::env::var("HV149_SHOTS") else { return };
    let dir = PathBuf::from(out);
    std::fs::create_dir_all(&dir).unwrap();
    let spec = RenderSpec { layout: "Mixer".into(), size: [1100, 860], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let cards = || {
        vec![
            crate::audio::DevInfo { host: "WASAPI".into(), name: "Speakers (Realtek(R) Audio)".into(), outputs: 2, rates: vec![48000], format: "F32".into(), buffer: None },
            crate::audio::DevInfo { host: "ASIO".into(), name: "USB Audio Interface".into(), outputs: 4, rates: vec![44100, 48000], format: "I24".into(), buffer: Some((64, 2048)) },
        ]
    };
    for step in 0..crate::ui_rig::STEPS.len() {
        let r = render_with(&spec, |app| {
            app.dev_infos = cards();
            app.open_rig_guide(step);
            app.rig.set_found(Vec::new(), vec!["Pad Controller MK2".into()]);
            // a little progress, so the strip shows the states
            use crate::firstrun::{State, Step};
            app.rig.progress.set(Step::Music, State::Done);
            app.rig.progress.set(Step::Previous, State::Skipped);
        })
        .expect("render");
        r.image.save(dir.join(format!("{:02}-{}.png", step + 1, crate::ui_rig::STEPS[step].to_lowercase().replace(' ', "-")))).unwrap();
    }
    // the proof of the card -> Mixer fix: the 4-output card picked and in use, then the Mixer step with the cue on 3/4
    for (name, step) in [("13-sound-card-4-outputs-in-use.png", crate::firstrun::Step::Sound.index()), ("14-mixer-cue-on-3-4.png", crate::firstrun::Step::Mixer.index())] {
        let r = render_with(&spec, |app| {
            let host = crate::audio::driver();
            app.dev_infos = vec![
                crate::audio::DevInfo { host: host.clone(), name: "Speakers (Realtek(R) Audio)".into(), outputs: 2, rates: vec![48000], format: "F32".into(), buffer: None },
                crate::audio::DevInfo { host, name: "USB Audio Interface".into(), outputs: 4, rates: vec![44100, 48000], format: "I24".into(), buffer: Some((64, 2048)) },
            ];
            app.main_device = Some("USB Audio Interface".into());
            {
                let mut eng = app.engine.lock().unwrap();
                eng.mixing = crate::outputs::MixingMode::Internal;
                eng.outputs = crate::outputs::OutputMap::for_device("USB Audio Interface", 4);
            }
            app.open_rig_guide(step);
            app.rig.set_found(Vec::new(), vec!["Pad Controller MK2".into()]);
            use crate::firstrun::{State, Step};
            app.rig.progress.set(Step::Music, State::Done);
            app.rig.progress.set(Step::Sound, State::Done);
        })
        .expect("render");
        r.image.save(dir.join(name)).unwrap();
    }
}

/// HV-164: one picture per step of the restyled guide, at 1920x1080 and at the Yoga's 1366x768, for the user's look. Only when HV164_SHOTS
/// names a folder: `HARVESTA_DATA_DIR=<empty folder> HV164_SHOTS=<out folder> cargo test hv164_render_the_restyled_guide`.
#[test]
fn hv164_render_the_restyled_guide() {
    let Ok(out) = std::env::var("HV164_SHOTS") else { return };
    use crate::rig::{Driver, Found, KNOWN};
    let dir = PathBuf::from(out);
    std::fs::create_dir_all(&dir).unwrap();
    for (tag, size) in [("1920", [1920u32, 1080u32]), ("1366", [1366u32, 768u32])] {
        let spec = RenderSpec { layout: "Mixer".into(), size, decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
        for step in 0..crate::ui_rig::STEPS.len() {
            let r = render_with(&spec, |app| {
                let host = crate::audio::driver();
                app.dev_infos = vec![
                    crate::audio::DevInfo { host: host.clone(), name: "Speakers (Realtek(R) Audio)".into(), outputs: 2, rates: vec![48000], format: "F32".into(), buffer: None },
                    crate::audio::DevInfo { host: host.clone(), name: "USB Audio Interface".into(), outputs: 4, rates: vec![44100, 48000], format: "I24".into(), buffer: Some((64, 2048)) },
                    crate::audio::DevInfo { host, name: "Eight-output mixer card".into(), outputs: 8, rates: vec![48000], format: "I24".into(), buffer: Some((512, 512)) },
                ];
                app.main_device = Some("USB Audio Interface".into());
                app.open_rig_guide(step);
                app.rig.set_found(vec![Found { known: &KNOWN[0], count: 1, driver: Driver::Ok(None) }, Found { known: &KNOWN[1], count: 2, driver: Driver::Missing }], vec!["Pad Controller MK2".into()]);
                use crate::firstrun::{State, Step};
                app.rig.progress.set(Step::Music, State::Done);
                app.rig.progress.set(Step::Previous, State::Skipped);
                app.rig.progress.set(Step::Connect, State::Attention);
                app.rig.progress.set_gear(0, true, crate::ui_firstrun::NOT_SURE);
                app.rig.progress.set_gear(2, true, crate::ui_firstrun::NOT_SURE);
            })
            .expect("render");
            r.image.save(dir.join(format!("{tag}-{:02}-{}.png", step + 1, crate::ui_rig::STEPS[step].to_lowercase().replace(' ', "-")))).unwrap();
        }
    }
}

#[test]
fn the_script_guide_actions_do_what_the_guides_buttons_do() {
    // HV-149: "guide <step>", next, skip and finish move the walk and mark the steps as the buttons do
    use crate::firstrun::{Marker, State, Step};
    use crate::testrun::GuideOp;
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let _ = crate::health::take_events();
    app.guide_script(&GuideOp::Step(2), &ctx);
    assert!(app.rig.open && app.rig.step == 2, "opened at Files");
    app.guide_script(&GuideOp::Next, &ctx);
    assert_eq!(app.rig.step, 3);
    assert_eq!(app.rig.progress.state(Step::Locations), State::Done);
    app.guide_script(&GuideOp::Skip, &ctx);
    assert_eq!(app.rig.step, 4);
    assert_eq!(app.rig.progress.state(Step::Previous), State::Skipped);
    app.guide_script(&GuideOp::Finish, &ctx);
    assert!(!app.rig.open && app.rig.progress.marker == Some(Marker::Completed));
    let ev = crate::health::take_events();
    assert_eq!(ev.iter().filter(|(k, d)| k == "test_run" && d.starts_with("guide ")).count(), 4, "{ev:?}");
    assert!(ev.iter().any(|(_, d)| d.contains("guide-03-files.png")), "{ev:?}");
}

#[cfg(feature = "stems")]
#[test]
fn a_stem_deck_load_of_cached_stems_reads_them_straight_to_16_bit() {
    // HV-153: the deck's real load goes through the chunked 16-bit decode (4 stems), not a 32-bit decode of each
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let dir = std::env::temp_dir().join(format!("hv-i16-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("c.wav");
    crate::track::write_test_wav(&f, 6, 277.0);
    let t = crate::track::load_file_quiet(&f, String::new(), String::new()).unwrap();
    let quarter: Vec<f32> = t.data.iter().map(|v| v * 0.25).collect();
    crate::stems::write_cache(&crate::stems::cache_dir(), &f, app.stems_mode(), t.sr, &[quarter.clone(), quarter.clone(), quarter.clone(), quarter]).unwrap();
    let idx = app.add_file_entry(&f);
    app.prefs.stem_on_alt = false;
    app.prefs.duplicate_same = false;
    let engine = app.engine.clone();
    let before = crate::track::I16_DECODES.load(Ordering::Relaxed);
    app.request_load(0, idx, &mut engine.lock().unwrap(), false);
    let t0 = std::time::Instant::now();
    while engine.lock().unwrap().decks[0].stems.is_none() && t0.elapsed() < std::time::Duration::from_secs(60) {
        app.poll(&mut engine.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(engine.lock().unwrap().decks[0].stems.is_some(), "the deck got its stems");
    let used = crate::track::I16_DECODES.load(Ordering::Relaxed) - before;
    assert!(used >= 4, "the four stems were each decoded straight to 16-bit by the deck load, saw {used}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// HV-150 (closing run of 1.0.1): the cost window of "Analyze new imported tracks" (and of a large import) was drawn
/// only on the frame a scan ended, so ticking the box showed nothing and it snapped back off. A question that is
/// open must have its window on screen frame after frame, whether it was set by the checkbox or by a large import.
#[test]
fn an_open_import_question_shows_its_window_on_every_frame() {
    use crate::browser_logic::ImportConfirm;
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let mut frame = eframe::Frame::_new_kittest();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let mut t = 0.0;
    let mut run = |app: &mut crate::app::App, frames: usize| {
        for _ in 0..frames {
            t += 1.0 / 60.0;
            let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(t), ..Default::default() };
            raw.viewports.insert(egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), ..Default::default() });
            ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut frame)).textures_delta.clear();
        }
    };
    // an egui Window is an area: it counts among the visible layers while it is drawn
    let layers = || ctx.memory(|m| m.areas().visible_layer_ids().len());
    run(&mut app, SETTLE_FRAMES);
    let base = layers();
    // the checkbox path: Preferences / the guide set TurnOn and no scan ends
    app.lib.import_confirm = Some(ImportConfirm::TurnOn(120));
    run(&mut app, 12);
    assert_eq!(layers(), base + 1, "the cost window of the checkbox is drawn without a scan ending");
    assert!(matches!(app.lib.import_confirm, Some(ImportConfirm::TurnOn(_))), "it waits for the answer");
    // the large-import path: the question holds the imported songs
    app.lib.import_confirm = Some(ImportConfirm::Import(vec![PathBuf::from("a.wav"), PathBuf::from("b.wav")]));
    run(&mut app, 12);
    assert_eq!(layers(), base + 1, "a large import's question stays on screen");
    assert!(matches!(app.lib.import_confirm, Some(ImportConfirm::Import(ref v)) if v.len() == 2), "the imported songs wait with it");
}

#[test]
fn key_match_shifts_the_pressed_deck_to_the_playing_decks_key_or_says_why() {
    // HV-129: the press through the app: reference deck, heard key, shift, key lock on, the status line
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    let mut e = engine.lock().unwrap();
    let mk = |key: Option<u8>| {
        let d = &crate::library::DEMOS[0];
        let mut t = crate::track::demo_track(d.title, d.bpm, d.bars, d.root, d.style);
        t.key = key;
        Arc::new(t)
    };
    // deck A plays in D major (2), deck B holds a song in C major (0)
    e.decks[0].load(mk(Some(2)), None);
    e.decks[1].load(mk(Some(0)), None);
    // nothing plays: it says so and changes nothing
    app.key_match(1, &mut e);
    assert_eq!(app.message, "Key Match: no other deck is playing.");
    assert!(!e.decks[1].keylock && e.decks[1].key_shift == 0);
    e.decks[0].playing = true;
    app.key_match(1, &mut e);
    assert!(e.decks[1].keylock && e.decks[1].key_shift == 2 && e.decks[1].key_fine == 0.0, "{} {}", e.decks[1].key_shift, app.message);
    assert!(app.message.starts_with("Key Match: deck B shifted +2 to fit deck A"), "{}", app.message);
    // the reference with its own key shift: A moved to E major (4) by +2: B follows what is heard, by the smallest
    // shift to E or its fifth neighbour B (-1)
    e.decks[0].keylock = true;
    e.decks[0].key_shift = 2;
    app.key_match(1, &mut e);
    assert_eq!(e.decks[1].key_shift, -1);
    // the reference's cents are copied: A at +0.3 semitones (30 cents sharp) -> B gets the whole shift and 0.3 fine
    e.decks[0].key_shift = 2;
    e.decks[0].key_fine = 0.3;
    e.decks[1].key_fine = 0.0;
    app.key_match(1, &mut e);
    assert_eq!(e.decks[1].key_shift, -1);
    assert!((e.decks[1].key_fine - 0.3).abs() < 1e-9, "{}", e.decks[1].key_fine);
    assert!(app.message.contains("+30 cents"), "{}", app.message);
    e.decks[0].key_fine = 0.0;
    // a minor reference gives its relative major: A minor (21) = C major: no shift
    e.decks[0].load(mk(Some(21)), None);
    e.decks[0].playing = true;
    e.decks[0].keylock = false;
    e.decks[0].key_shift = 0;
    e.decks[1].key_shift = 3;
    app.key_match(1, &mut e);
    assert_eq!(e.decks[1].key_shift, 0);
    // a song with no key known: says why, changes nothing
    e.decks[1].load(mk(None), None);
    e.decks[1].key_shift = 1;
    app.key_match(1, &mut e);
    assert_eq!(app.message, "Key Match: this song's key is not known yet.");
    assert_eq!(e.decks[1].key_shift, 1);
    // the reference without a key
    e.decks[1].load(mk(Some(0)), None);
    e.decks[0].load(mk(None), None);
    e.decks[0].playing = true;
    app.key_match(1, &mut e);
    assert_eq!(app.message, "Key Match: the playing deck's key is not known.", "an unkeyed deck is no reference");
}

#[test]
fn a_finished_set_puts_a_marker_at_every_track_start_on_the_recordings_entry() {
    // HV-126: the markers reach the collection (memory cues named Artist - Title, none twice); auto-record is off
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    assert!(!app.prefs.rec_auto_start, "start at the first play is off by default");
    let wav = std::env::temp_dir().join(format!("hv126-{}-rec.wav", std::process::id()));
    let send = |app: &mut crate::app::App, m: Vec<crate::rectracklist::FileMarkers>| {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(m).unwrap();
        app.rec_sheets = Some((rx, std::thread::spawn(|| {})));
    };
    let fm = || vec![crate::rectracklist::FileMarkers { wav: wav.clone(), markers: vec![(0.0, "A - One".to_string()), (95.5, "B - Two".to_string())] }];
    let engine = app.engine.clone();
    send(&mut app, fm());
    std::thread::sleep(Duration::from_millis(50));
    app.take_rec_markers(&mut engine.lock().unwrap());
    let i = app.add_file_entry(&wav);
    assert!(app.entries[i].in_collection);
    let cues: Vec<(String, f64, bool)> = app.entries[i].cues.iter().map(|c| (c.name.clone(), c.pos, c.hotcue.is_some())).collect();
    assert_eq!(cues, vec![("A - One".to_string(), 0.0, false), ("B - Two".to_string(), 95.5, false)]);
    // the same set again adds nothing
    send(&mut app, fm());
    app.take_rec_markers(&mut engine.lock().unwrap());
    assert_eq!(app.entries[i].cues.len(), 2);
    assert!(app.rec_sheets.is_none());
}

#[test]
fn a_recording_loaded_before_its_markers_arrive_keeps_them() {
    // HV-126: while the sheet writer runs the deck's edits are not written back; the markers also go on the deck
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    let wav = std::env::temp_dir().join(format!("hv126b-{}", std::process::id())).join("Mix 2026-11-17 20-00-00.wav");
    let i = app.add_file_entry(&wav);
    app.ensure_in_collection(i);
    let d0 = &crate::library::DEMOS[0];
    let t = Arc::new(crate::track::demo_track(d0.title, d0.bpm, d0.bars, d0.root, d0.style));
    let sr = t.sr as f64;
    {
        let mut e = engine.lock().unwrap();
        e.decks[0].load(t, Some(i));
        // the user adds a cue of their own while the recording's sheets are still being written
        let mut c = crate::grid::CuePoint::new(crate::grid::CueType::Cue, 5.0 * sr, 0.0);
        c.name = "mine".into();
        e.decks[0].cues.push(c);
        e.decks[0].edits += 1;
    }
    let names = |v: &[crate::grid::CuePoint]| v.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    // the writer is still running: nothing arrives yet
    let (tx, rx) = std::sync::mpsc::channel::<Vec<crate::rectracklist::FileMarkers>>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let h = std::thread::spawn(move || {
        let _ = go_rx.recv();
        let _ = tx.send(vec![crate::rectracklist::FileMarkers { wav: PathBuf::from("x"), markers: vec![] }]);
    });
    app.rec_sheets = Some((rx, h));
    app.deck_housekeeping(&mut engine.lock().unwrap());
    assert_eq!(names(&app.entries[i].cues), vec!["mine"], "the user's own cue is stored as always");
    // the markers arrive: merged into the entry and onto the deck; the user's own cue is kept
    let (tx2, rx2) = std::sync::mpsc::channel();
    tx2.send(vec![crate::rectracklist::FileMarkers { wav: wav.clone(), markers: vec![(0.0, "A - One".to_string()), (95.5, "B - Two".to_string())] }]).unwrap();
    app.rec_sheets = Some((rx2, std::thread::spawn(|| {})));
    let _ = go_tx.send(());
    std::thread::sleep(Duration::from_millis(50));
    app.take_rec_markers(&mut engine.lock().unwrap());
    assert_eq!(names(&engine.lock().unwrap().decks[0].cues), vec!["mine", "A - One", "B - Two"]);
    assert_eq!(names(&app.entries[i].cues), vec!["mine", "A - One", "B - Two"]);
    // the deck's cues are stored back (it had a further edit): the markers are still there with the user's own
    engine.lock().unwrap().decks[0].edits += 1;
    app.deck_housekeeping(&mut engine.lock().unwrap());
    assert_eq!(names(&app.entries[i].cues), vec!["mine", "A - One", "B - Two"]);
    // and after an unload
    {
        let mut e = engine.lock().unwrap();
        e.decks[0].edits += 1;
        e.decks[0].eject();
    }
    app.deck_housekeeping(&mut engine.lock().unwrap());
    assert_eq!(names(&app.entries[i].cues), vec!["mine", "A - One", "B - Two"], "after the write and an unload both survive");
}

#[test]
fn hv156_the_loop_deck_draws_its_layer_view_in_place_of_the_waveform() {
    // HV-156: deck A as a Loop Deck draws four rows (REC, PLAY, UNDO, DEL, size, mute, state); the picture differs from the plain deck's in the deck's
    // waveform area, and nowhere else changes much (the other deck is the same). The image is kept in app/target/hv156 to look at.
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let plain = render_with(&spec, |_| {}).expect("render");
    let r = render_with(&spec, |app| {
        let engine = app.engine.clone();
        let mut eng = engine.lock().unwrap();
        app.enter_loop_deck(0, &mut eng);
    })
    .expect("render");
    let dir = repo_root().join("app").join("target").join("hv156");
    std::fs::create_dir_all(&dir).unwrap();
    r.image.save(dir.join("loop-deck.png")).unwrap();
    let differing = |x0: u32, x1: u32| (0..800u32).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| plain.image.get_pixel(x, y) != r.image.get_pixel(x, y)).count();
    assert!(differing(0, 370) > 1500, "deck A's area shows the layer view");
    assert!(differing(630, 1000) < 100, "deck B is not touched");
}

#[test]
fn choosing_large_switches_a_two_deck_layout_to_four_decks_with_a_deck_playing_and_leaving_large_keeps_it() {
    // HV-156 (layout): nothing audible changes: the playing deck keeps playing, the audio is not restarted
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    app.set_screen_layout(crate::app::Layout::Parallel);
    app.prefs.decks = 2;
    app.sync_decks();
    app.restart_audio = false;
    assert_eq!(app.shown_decks(), 2);
    let engine = app.engine.clone();
    engine.lock().unwrap().decks[0].playing = true;
    let change = app.ensure_layout_for_large();
    assert_eq!(change, crate::loopdeck::LayoutChange::ToFourDeckExtended);
    assert_eq!((app.layout, app.shown_decks()), (crate::app::Layout::Extended, 4), "the four-deck Extended layout");
    assert!(engine.lock().unwrap().decks[0].playing, "the deck keeps playing");
    assert!(!app.restart_audio, "the audio is not restarted");
    // a layout that already has four decks is kept as it is
    assert_eq!(app.ensure_layout_for_large(), crate::loopdeck::LayoutChange::Keep);
    // leaving Large changes no layout: the screen stays in the 4-deck Extended layout and the playing deck keeps playing
    assert_eq!((app.layout, app.shown_decks()), (crate::app::Layout::Extended, 4), "stays in the 4-deck layout");
    assert!(engine.lock().unwrap().decks[0].playing);
}

#[test]
fn a_playing_deck_is_never_turned_into_a_loop_deck_and_the_status_line_says_why() {
    // HV-156 (the user: you shouldn't be able to swap out a deck that's playing)
    use crate::ui_remix::Flavor;
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    {
        let mut eng = engine.lock().unwrap();
        eng.decks[1].playing = true;
        app.set_deck_flavor(1, Flavor::Loop, &mut eng);
        assert!(!eng.decks[1].loopdeck && app.deck_flavor(1) != Flavor::Loop, "a playing deck is not converted");
        assert_eq!(app.message, "Deck B is playing. Stop it before it can become a Loop Deck.");
        assert!(eng.decks[1].playing, "and it keeps playing");
        eng.decks[1].playing = false;
        app.set_deck_flavor(1, Flavor::Loop, &mut eng);
        assert!(eng.decks[1].loopdeck, "stopped: it converts");
    }
}

/// HV-230 stage 2 (the Mini PC tester's rep5 pass C found it): the audio side switches a Loop Deck's key lock off by itself (count limit or
/// guard); the screen's per-frame housekeeping used to copy the SAVED state back into the engine, which turned it straight on again (20 flaps
/// in 40 s). After the switch the frame must leave it off.
#[test]
fn hv230_a_loop_deck_switched_off_by_the_audio_side_is_not_switched_back_on_by_the_frame() {
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let _ = render_with(&spec, |app| {
        let engine = app.engine.clone();
        let mut eng = engine.lock().unwrap();
        app.enter_loop_deck(0, &mut eng);
        assert!(eng.decks[0].loop_keylock, "key lock is on when a deck becomes a Loop Deck");
        eng.decks[0].loop_keylock = false; // the audio side's automatic switch, as the screen's copy receives it
        for _ in 0..200 {
            app.deck_housekeeping(&mut eng);
        }
        assert!(!eng.decks[0].loop_keylock, "the frame switched the key lock back on");
        assert!(!eng.decks[0].loop_keylock_hand);
        // HV-230 (Strategy's rule): after an AUTOMATIC switch the key lock stays off over 100 frames with no input, and the settings keep the USER'S
        // choice (on), not the guard's state; then ONE real press turns it on, and the next one off again (and that choice is saved)
        eng.decks[0].loop_keylock = true;
        eng.decks[0].loop_keylock_hand = false;
        app.prefs.loop_keylock[0] = true;
        eng.loops_kl_auto = 1; // the audio side's automatic switch: off, counted
        eng.loops_kl_auto_decks = 0b1;
        eng.decks[0].loop_keylock = false;
        for _ in 0..100 {
            app.deck_housekeeping(&mut eng);
            app.loop_keylock_frame(0, &mut eng);
        }
        assert!(!eng.decks[0].loop_keylock, "no input, yet the key lock came back on");
        assert!(app.prefs.loop_keylock[0], "the settings kept the guard's state instead of the user's choice");
        assert!(app.message.contains("Key lock turned off for Loop Deck A"), "{}", app.message);
        app.press_loop_keylock(0, &mut eng.decks[0]);
        assert!(eng.decks[0].loop_keylock && eng.decks[0].loop_keylock_hand && app.prefs.loop_keylock[0], "a real press turns it on");
        app.press_loop_keylock(0, &mut eng.decks[0]);
        assert!(!eng.decks[0].loop_keylock && !app.prefs.loop_keylock[0], "the next press turns it off and that choice is kept");
    })
    .expect("render");
}

/// HV-230 stage 2: frames of the Loop Deck's key lock button (the note in the empty STEM slot of the SYNC row) at Mini, Small and Large, lit, dark
/// and amber, kept in app/target/hv230/frames (no flag in the product: the visual test renders the real screen).
#[test]
fn hv230_loop_deck_key_lock_frames() {
    use crate::loopdeck::LoopSize;
    let _g = render_lock().lock().unwrap_or_else(|e| e.into_inner());
    let dir = repo_root().join("app").join("target").join("hv230").join("frames");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size, decks) in [("mini", LoopSize::Mini, None), ("small", LoopSize::Small, None), ("large", LoopSize::Large, Some(4u8))] {
        for (state, on, full) in [("lit", true, false), ("dark", false, false), ("amber", true, true)] {
            let spec = RenderSpec { layout: "Mixer".into(), size: [1500, 900], decks, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let r = render_with(&spec, |app| {
                let engine = app.engine.clone();
                let mut eng = engine.lock().unwrap();
                app.enter_loop_deck(0, &mut eng);
                app.mx.lview[0].size = size;
                eng.decks[0].loop_keylock = on;
                eng.decks[0].loop_kl_full = full;
            })
            .expect("render");
            r.image.save(dir.join(format!("loopdeck-{name}-{state}.png"))).unwrap();
        }
    }
}

/// HV-290: the real default Mixer layout (Advanced decks, 324 px, PAN under the headphone button) at 1920 x 1080 into `HV290_OUT`
/// (nothing is written without it). No Traktor capture exists at that height, so the Traktor gate does not cover it.
#[test]
fn hv290_default_mixer_picture() {
    let Some(out) = std::env::var_os("HV290_OUT").map(std::path::PathBuf::from) else { return };
    let spec = RenderSpec { layout: "Mixer".into(), size: [1920, 1080], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let r = render(&spec).expect("render");
    r.image.save(out).unwrap();
}

/// MIX-010/011/096 (3 Dec): the default mixer is Traktor 4.4.1's for each of the eight Mixer Layout tick combinations, width included.
/// Captures: reference/visual/traktor-4.4.1/05-layouts/mixer-ticks-<EQ+Fader><Filter+Key+Gain+Cue+Balance><Crossfader>.png (Traktor, empty decks,
/// Mixer layout, Full decks, 3840 x 2120 with the 23 px title bar). The mixer column (and the crossfader row when ticked) is compared at tolerance 8.
#[test]
fn hv289_the_eight_mixer_layouts_match_traktor() {
    use crate::visual_tests::{compare, crop, mask_classes};
    let mut report = String::new();
    let mut bad = Vec::new();
    for bits in 0..8u8 {
        let (eq, fk, xf) = (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0);
        let tag = format!("{}{}{}", eq as u8, fk as u8, xf as u8);
        let spec = RenderSpec { layout: "Mixer".into(), size: [3840, 2097], decks: Some(2), deck_size: Some("Full/Full".into()), external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
        let r = render_with(&spec, move |app| {
            app.prefs.mixer_eq_fader = eq;
            app.prefs.mixer_fkgcb = fk;
            app.prefs.mixer_xfader = xf;
            // the capture's state: both channels' auto-gain on (GAIN dot blue) and FX unit 1 assigned to channel A
            let engine = app.engine.clone();
            let mut eng = engine.lock().unwrap();
            eng.decks[0].auto_gain_db = Some(0.0);
            eng.decks[1].auto_gain_db = Some(0.0);
            eng.decks[0].fx[0] = true;
        })
        .expect("render");
        let ref_img = load_png(&repo_root().join("reference").join(format!("visual/traktor-4.4.1/05-layouts/mixer-ticks-{tag}.png"))).expect("capture");
        let width = match (eq, fk) {
            (true, true) => 248,
            (true, false) => 122,
            (false, true) => 120,
            _ => 0,
        };
        let mut regions: Vec<(String, Rect)> = Vec::new();
        if width > 0 {
            regions.push((format!("{tag}-mixer"), [1920 - width / 2 - 2, 160, width + 4, 277]));
        }
        if xf {
            regions.push((format!("{tag}-xfader"), [1700, 440, 520, 40]));
        }
        for (id, rr) in regions {
            let ref_crop = crop(&ref_img, rr).expect("ref crop");
            let rend_rect = [rr[0], rr[1] - 23, rr[2], rr[3]];
            let rend_crop = crop(&r.image, rend_rect).expect("render crop");
            let (w, h) = rend_crop.dimensions();
            let boxes: Vec<Rect> = r.text_boxes.iter().map(|b| [b[0] - rend_rect[0] - 3, b[1] - rend_rect[1] - 3, b[2] - b[0] + 6, b[3] - b[1] + 6]).collect();
            // the lit parts of the two channel meters are audio state of the capture (as in regions.toml mixer-channels)
            let meters: Vec<Rect> = if id.ends_with("-mixer") && eq { vec![[1857 - rr[0], 0, 10, rr[3]], [1973 - rr[0], 0, 10, rr[3]]] } else { Vec::new() };
            // MIX-005: the two crossfader-assign letter grids (Harvesta draws squares, the user's rule: no channel letters) are the only crossfader-row mask
            let mut meters = meters;
            if id.ends_with("-xfader") {
                meters = vec![[98, 0, 42, 40], [304, 0, 42, 40]];
            }
            let classes = mask_classes(w, h, &boxes, &meters);
            let (c, diff) = compare(&ref_crop, &rend_crop, 8, &classes);
            report += &format!("{id}: {:.3}% of {} px differ (worst {}); text {:.1}% of {}\n", c.share() * 100.0, c.compared, c.worst, c.text_share() * 100.0, c.text_compared);
            if let Some(dir) = std::env::var_os("HV289_TICKS_OUT").map(PathBuf::from) {
                let _ = std::fs::create_dir_all(&dir);
                let _ = ref_crop.save(dir.join(format!("{id}-traktor.png")));
                let _ = rend_crop.save(dir.join(format!("{id}-harvesta.png")));
                let _ = diff.save(dir.join(format!("{id}-diff.png")));
            }
            if c.share() > 0.02 {
                bad.push(id);
            }
        }
    }
    println!("{report}");
    assert!(bad.is_empty(), "differ from Traktor: {bad:?}\n{report}");
}
