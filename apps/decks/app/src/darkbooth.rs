//! HV-136: the dark-booth display mode.
//!
//! A filter painted as the very last thing of every frame: one full-screen triangle that multiplies what is already on
//! screen by a colour (dimmed red, amber or a plain dim), so every pixel changes, the waveforms included, and it costs
//! no work on the processor per frame. It is a monochrome look: what only colour says (a warning, a lit button) must
//! also say it in words or a symbol; the places that do not yet are listed in `COLOUR_ONLY_NOTE` for the review.
//!
//! The mode is one key (a mappable control, remembered per laptop) and a few settings (`settings_block`).

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

/// What the filter multiplies the picture by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tint {
    #[default]
    Red,
    Amber,
    Dim,
}

impl Tint {
    pub const ALL: [Tint; 3] = [Tint::Red, Tint::Amber, Tint::Dim];

    pub fn from_index(i: u8) -> Tint {
        match i {
            1 => Tint::Amber,
            2 => Tint::Dim,
            _ => Tint::Red,
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Tint::Red => 0,
            Tint::Amber => 1,
            Tint::Dim => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tint::Red => "Dimmed red",
            Tint::Amber => "Amber",
            Tint::Dim => "Plain dim",
        }
    }

    /// The per-channel factor the picture is multiplied by (red, green, blue).
    pub fn multiply(self) -> [f32; 3] {
        match self {
            // red light keeps the eyes dark-adapted: only the red channel is left, a little dimmed
            Tint::Red => [0.85, 0.0, 0.0],
            // amber: red and part of the green
            Tint::Amber => [0.95, 0.50, 0.0],
            Tint::Dim => [0.50, 0.50, 0.50],
        }
    }
}

/// Text size in booth mode, as a share of the normal one (the UI scale, `egui::Context::set_zoom_factor`).
pub const SCALES: [(f32, &str); 3] = [(1.0, "100 %"), (1.1, "110 %"), (1.25, "125 %")];

pub fn scale_of(index: u8) -> f32 {
    SCALES[(index as usize).min(SCALES.len() - 1)].0
}

/// What booth mode does not yet say in words (for the review before the first release): the filter is one colour.
pub const COLOUR_ONLY_NOTE: &str = "In booth mode the screen is one colour: anything that only a colour says (a warning, a lit button) must also be said in text or a symbol.";

static BOOTH_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Booth mode is on (set once a frame by `booth_frame`; the widgets read it, so no setting is passed around).
pub fn active() -> bool {
    BOOTH_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// An "on" colour for booth mode: under a one-colour multiply a blue lamp can come out darker than the grey off state
/// (blue has little red in it), so a lit state is white there, and brightness alone tells it from off.
pub fn lit(c: egui::Color32) -> egui::Color32 {
    if active() { egui::Color32::WHITE } else { c }
}

/// In booth mode, a "!" beside a signal that says "not as it should be" by colour alone (the colour is gone).
pub fn bad_mark(painter: &egui::Painter, pos: egui::Pos2, bad: bool) {
    if bad && active() {
        painter.text(pos, egui::Align2::LEFT_CENTER, "!", egui::FontId::proportional(13.0), egui::Color32::WHITE);
    }
}

/// Screenshot runs only (`--no-devices none|some`): what the header's MIDI and controller icons show, whatever is plugged
/// in: 0 = the real state, 1 = no MIDI device and no controller, 2 = no MIDI device and some controllers missing.
pub static SHOT_DEVICES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Screenshot runs only (`--clip`): the main output meter is drawn 3 dB past 0, for the booth pictures.
pub static SHOT_FORCE_CLIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// In booth mode, a short word or mark (a cross, "CLIP") beside a signal whose colour is gone.
pub fn mark(painter: &egui::Painter, pos: egui::Pos2, show: bool, text: &str, size: f32) {
    if show && active() {
        painter.text(pos, egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(size), egui::Color32::WHITE);
    }
}

/// A short word for a state shown by colour alone, for booth mode (a warning gets "!" and its words, a lit button "ON").
pub fn cue_word(on: bool, booth: bool, word: &str) -> String {
    if booth && on { format!("{word} !") } else { word.to_string() }
}

// ---- the filter on the graphics card ---------------------------------------------------------------------------

const SHADER: &str = "
struct U { c: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    return vec4<f32>(p[i], 0.0, 1.0);
}
@fragment fn fs() -> @location(0) vec4<f32> { return u.c; }
";

static GPU_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct FilterGpu {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
}

/// Makes the filter's pipeline once, when the window's graphics are there (not in the headless tests).
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("dark_booth"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("dark_booth_layout"),
        entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("dark_booth_uniform"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("dark_booth_bind"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }] });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("dark_booth_pl"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let multiply = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add };
    let keep_alpha = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("dark_booth_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), buffers: &[], compilation_options: wgpu::PipelineCompilationOptions::default() },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: Some(wgpu::BlendState { color: multiply, alpha: keep_alpha }), write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    rs.renderer.write().callback_resources.insert(FilterGpu { pipeline, bind_group, uniform });
    GPU_READY.store(true, std::sync::atomic::Ordering::SeqCst);
}

struct FilterCallback {
    rgb: [f32; 3],
}

impl egui_wgpu::CallbackTrait for FilterCallback {
    fn prepare(&self, _device: &wgpu::Device, queue: &wgpu::Queue, _screen: &egui_wgpu::ScreenDescriptor, _encoder: &mut wgpu::CommandEncoder, resources: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        if let Some(g) = resources.get::<FilterGpu>() {
            let mut bytes = [0u8; 16];
            for (i, v) in [self.rgb[0], self.rgb[1], self.rgb[2], 1.0f32].iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            queue.write_buffer(&g.uniform, 0, &bytes);
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &egui_wgpu::CallbackResources) {
        if let Some(g) = resources.get::<FilterGpu>() {
            pass.set_pipeline(&g.pipeline);
            pass.set_bind_group(0, &g.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Paints the filter over everything, on the topmost layer: call it last in every frame while booth mode is on.
/// Nothing is painted without graphics (the headless tests).
pub fn paint_filter(ctx: &egui::Context, tint: Tint) {
    if !GPU_READY.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::unique("hv_dark_booth_filter")));
    painter.add(egui_wgpu::Callback::new_paint_callback(ctx.content_rect(), FilterCallback { rgb: tint.multiply() }));
}

// ---- the settings --------------------------------------------------------------------------------------------------

/// The booth mode's settings, kept per laptop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Booth {
    /// The mode is on (one key switches it).
    pub on: bool,
    pub tint: Tint,
    /// Index into `SCALES`.
    pub scale: u8,
}

impl Default for Booth {
    fn default() -> Self {
        Booth { on: false, tint: Tint::Red, scale: 0 }
    }
}

impl Booth {
    /// The text size factor now: the chosen one in booth mode, 1 otherwise.
    pub fn zoom(&self) -> f32 {
        if self.on { scale_of(self.scale) } else { 1.0 }
    }
}

/// The Preferences block (a single call from the Global Settings page): the tint, the text size and an on/off box.
pub fn settings_block(ui: &mut egui::Ui, booth: &mut Booth) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut booth.on, "Dark booth mode").on_hover_text("A dim one-colour screen for a dark booth. One key switches it on and off (Preferences > Keyboard / controllers: Dark Booth).").changed();
    });
    ui.horizontal(|ui| {
        ui.label("Colour");
        for t in Tint::ALL {
            if ui.selectable_label(booth.tint == t, t.name()).clicked() {
                booth.tint = t;
                changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Text size");
        for (i, (_, name)) in SCALES.iter().enumerate() {
            if ui.selectable_label(booth.scale as usize == i, *name).clicked() {
                booth.scale = i as u8;
                changed = true;
            }
        }
    });
    changed
}


impl Booth {
    pub fn of(p: &crate::app::Prefs) -> Booth {
        Booth { on: p.booth_on, tint: Tint::from_index(p.booth_tint), scale: p.booth_scale.min(SCALES.len() as u8 - 1) }
    }

    pub fn store(&self, p: &mut crate::app::Prefs) {
        p.booth_on = self.on;
        p.booth_tint = self.tint.index();
        p.booth_scale = self.scale;
    }
}

/// The one call the Global Settings page makes: the block, reading and writing the saved settings.
pub fn settings_ui(ui: &mut egui::Ui, prefs: &mut crate::app::Prefs) -> bool {
    let mut b = Booth::of(prefs);
    let changed = settings_block(ui, &mut b);
    if changed {
        b.store(prefs);
    }
    changed
}

impl crate::app::App {
    /// Every frame, last: the text size of the mode, the cheat sheet while its key is held, and the filter over everything.
    pub fn booth_frame(&mut self, ctx: &egui::Context) {
        let b = Booth::of(&self.prefs);
        BOOTH_ON.store(b.on, std::sync::atomic::Ordering::Relaxed);
        let z = b.zoom();
        if (ctx.zoom_factor() - z).abs() > 1e-3 {
            ctx.set_zoom_factor(z);
        }
        if self.cheat_open {
            let kb = self.kb.maps.iter().find(|m| m.device == crate::keyboard::Device::Keyboard).map(crate::cheatsheet::keyboard_sections).unwrap_or_default();
            let x1 = crate::ui_controller::with_x1(|st| st.maps.first().map(|(_, m)| m.map.clone())).flatten().unwrap_or_else(crate::x1::Mapping::traktor_default);
            crate::cheatsheet::show(ctx, &kb, &crate::cheatsheet::x1_sections(&x1));
        }
        if b.on {
            paint_filter(ctx, b.tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tints_are_one_colour_each_and_none_adds_light() {
        for t in Tint::ALL {
            let m = t.multiply();
            assert!(m.iter().all(|c| (0.0..=1.0).contains(c)), "{t:?}: a multiply never brightens");
            assert_eq!(Tint::from_index(t.index()), t);
        }
        // red keeps only the red channel, amber red and some green, a plain dim all three alike
        assert_eq!(Tint::Red.multiply()[1..], [0.0, 0.0]);
        assert!(Tint::Amber.multiply()[0] > Tint::Amber.multiply()[1] && Tint::Amber.multiply()[2] == 0.0);
        let d = Tint::Dim.multiply();
        assert!(d[0] == d[1] && d[1] == d[2]);
    }

    #[test]
    fn booth_text_is_bigger_only_while_the_mode_is_on() {
        let mut b = Booth { on: false, tint: Tint::Amber, scale: 2 };
        assert_eq!(b.zoom(), 1.0);
        b.on = true;
        assert_eq!(b.zoom(), 1.25);
        b.scale = 0;
        assert_eq!(b.zoom(), 1.0);
        assert_eq!(scale_of(99), 1.25, "a bad saved index is the largest, not a crash");
    }

    #[test]
    fn a_state_that_only_colour_says_gets_a_word_in_booth_mode() {
        assert_eq!(cue_word(true, true, "Clipping"), "Clipping !");
        assert_eq!(cue_word(true, false, "Clipping"), "Clipping");
        assert_eq!(cue_word(false, true, "Clipping"), "Clipping");
    }

    #[test]
    fn the_booth_settings_survive_save_and_load_and_a_bad_value_is_clamped() {
        let mut p = crate::app::Prefs::default();
        Booth { on: true, tint: Tint::Amber, scale: 2 }.store(&mut p);
        let saved = p.deck_kv();
        let mut q = crate::app::Prefs::default();
        for (k, v) in &saved {
            q.load_deck_kv(k, v);
        }
        assert_eq!(Booth::of(&q), Booth { on: true, tint: Tint::Amber, scale: 2 });
        q.load_deck_kv("booth_tint", "9");
        q.load_deck_kv("booth_scale", "x");
        assert_eq!((q.booth_tint, q.booth_scale), (2, 0));
        assert!(!Booth::of(&crate::app::Prefs::default()).on, "off on a fresh install");
    }

    #[test]
    fn the_two_keys_are_in_the_default_map_alone_on_their_keys() {
        use crate::keyboard::{Combo, Ctl, Mapping, Mode};
        let m = Mapping::default_keyboard();
        let on_key = |k: eframe::egui::Key| m.rows.iter().filter(|a| a.key == Some(Combo::new(k))).map(|a| a.ctl).collect::<Vec<_>>();
        assert_eq!(on_key(eframe::egui::Key::F9), vec![Ctl::DarkBooth]);
        assert_eq!(on_key(eframe::egui::Key::F8), vec![Ctl::CheatSheet]);
        assert!(m.rows.iter().any(|a| a.ctl == Ctl::DarkBooth && a.mode == Mode::Toggle));
        assert!(m.rows.iter().any(|a| a.ctl == Ctl::CheatSheet && a.mode == Mode::Hold));
        assert!(Ctl::CheatSheet.out_unreadable().is_some() && Ctl::DarkBooth.out_unreadable().is_none());
    }

    #[test]
    fn the_x1_jobs_exist_and_have_no_default_place() {
        use crate::x1::{all_controls, all_jobs, Job, Layer, Mapping, LAYERS};
        assert!(all_jobs().contains(&Job::DarkBooth) && all_jobs().contains(&Job::CheatSheet));
        let m = Mapping::traktor_default();
        for c in all_controls() {
            for l in LAYERS {
                assert!(!matches!(m.get(c, l), Job::DarkBooth | Job::CheatSheet), "{c:?} {l:?}");
            }
        }
        let _ = Layer::Normal;
    }

    #[test]
    fn a_lit_state_is_white_in_booth_mode_and_keeps_its_colour_otherwise() {
        let blue = egui::Color32::from_rgb(0x44, 0x8b, 0xf6);
        BOOTH_ON.store(false, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(lit(blue), blue);
        assert_eq!(crate::widgets::lit_fill(blue, false), blue);
        BOOTH_ON.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(lit(blue), egui::Color32::WHITE);
        assert_eq!(crate::widgets::lit_fill(blue, false), egui::Color32::WHITE);
        BOOTH_ON.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn without_graphics_no_filter_is_painted() {
        // the headless tests have no graphics card: the filter must not add a callback the test renderer cannot run
        assert!(!GPU_READY.load(std::sync::atomic::Ordering::SeqCst), "no pipeline is made in a test");
        paint_filter(&egui::Context::default(), Tint::Red);
    }
}
