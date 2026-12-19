//! HV-085 cold-rig rehearsal, headless (no window, no sound card): every guide step drawn on a
//! fresh App, timed; the real device scan timed. Run with
//! `cargo test --release rig_rehearsal -- --ignored --nocapture`.

#[test]
#[ignore = "hardware: scans live USB/MIDI hardware and times rig guide render"]
fn rig_rehearsal_times_each_step() {
    use crate::visual_tests::{render_with, RenderSpec};
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 760], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    let t = std::time::Instant::now();
    let found = crate::rig::scan();
    println!("device scan (USB + MIDI, real): {:.0} ms, {} known devices", t.elapsed().as_secs_f64() * 1000.0, found.len());
    let t = std::time::Instant::now();
    let midi = crate::sys::midi_in_names();
    println!("MIDI inputs (real): {:.0} ms: {:?}", t.elapsed().as_secs_f64() * 1000.0, midi);
    for (i, name) in crate::ui_rig::STEPS.iter().enumerate() {
        let t = std::time::Instant::now();
        let r = render_with(&spec, |app| app.open_rig_guide(i)).expect("render");
        println!("step {} {name}: drawn in {:.0} ms ({}x{})", i + 1, t.elapsed().as_secs_f64() * 1000.0, r.image.width(), r.image.height());
    }
}

#[test]
fn rig_guide_renders_every_step_headless() {
    use crate::visual_tests::{render_with, RenderSpec};
    let spec = RenderSpec { layout: "Mixer".into(), size: [1000, 760], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
    for (i, name) in crate::ui_rig::STEPS.iter().enumerate() {
        let r = render_with(&spec, |app| app.open_rig_guide(i)).unwrap_or_else(|e| panic!("step {i} ({name}) failed to render: {e}"));
        assert_eq!((r.image.width(), r.image.height()), (1000, 760), "step {i} ({name})");
    }
}
