//! Screenshot states (`--shot-state a,b,c`, after `--layout` and `--prefs`): the states the trace-audit checker cannot reach with a click.
//! Nothing here runs without the flag, and nothing talks to a device. Tokens:
//! - `ticks=EFX`: the Mixer Layout ticks, three digits for EQ + Fader, Filter + Key + Gain + Cue + Balance, Crossfader (e.g. `ticks=110`).
//! - `rig`: two saved rigs (Booth rig, Booth rig copy), the copy active, each layout row naming one (Layout Manager Rig column, header Rig menu).
//! - `board`: the Layout Manager's list as the board draws it (0 Essential .. 7 Club night; use with `rig`, then Layout 3 is the active one).
//! - `x1=both|one|nodriver`: the Controller Manager table with two X1 units connected, one of them not connected now, or no driver installed.
//! - `expand`: every panel of the Preferences page open (`--prefs 12 --shot-state expand` shows the DJ Power Mode panel).
//! - `skin=mixer|mixer4`: the Vinyl layout's skin with the rotary mixer panel (`--layout Vinyl`, and `--decks 4` for four records).
//! - `first-run[=N]`: the guided set-up at step N (default 0 Welcome; 7 is the Settings step with the DJ power mode hint).
//! - `fresh`: the Mixer Layout ticks and deck count of a fresh install (middle row only), whatever this machine has saved.
//! - `ceditor[=learn]`: the Controller editor on the Mixtrack Pro FX mapping (CED rows), in learn mode with `=learn`.

use crate::app::App;
use std::sync::atomic::{AtomicU8, Ordering};

/// 0: the real controllers; 1: two X1 units connected, driver 3.4.1; 2: the second one not connected now; 3: connected, no driver.
pub static SHOT_X1: AtomicU8 = AtomicU8::new(0);
/// `dka=picker-changed`: the first X1 unit's routing differs from its default (B+D).
pub static SHOT_PICK_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn apply(a: &mut App, spec: &str) {
    for tok in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let (key, val) = tok.split_once('=').unwrap_or((tok, ""));
        match key {
            "ticks" => {
                let b: Vec<bool> = val.chars().map(|c| c == '1').collect();
                if b.len() == 3 {
                    (a.prefs.mixer_eq_fader, a.prefs.mixer_fkgcb, a.prefs.mixer_xfader) = (b[0], b[1], b[2]);
                }
            }
            "rig" => seed_rigs(a, val),
            "board" => seed_board_layouts(a),
            "x1" => SHOT_X1.store(match val { "one" => 2, "nodriver" => 3, _ => 1 }, Ordering::Relaxed),
            "expand" => {
                if a.show_settings {
                    crate::prefs_tidy::expand_all(a.settings_page, true);
                }
            }
            "skin" => {
                // Vinyl skin presets: `standard`, `full`, `4`/`four`, `mixer` (2 records), `mixer4` (4 records).
                let skin = match val {
                    "standard" | "2" => crate::setups::Skin { full: false, four: false, mixer: false },
                    "full" => crate::setups::Skin { full: true, four: false, mixer: false },
                    "4" | "four" => crate::setups::Skin { full: true, four: true, mixer: false },
                    "mixer" => crate::setups::Skin { full: true, four: false, mixer: true },
                    _ => crate::setups::Skin { full: true, four: val == "mixer4", mixer: true },
                };
                skin.apply(&mut a.vinyl);
                if skin.four {
                    a.prefs.decks = 4;
                    a.sync_decks();
                }
            }
            "first-run" => {
                // `first-run=N` opens the guide at step N (0 Welcome, 1 Music, ... 7 Settings, 11 Summary)
                a.refresh_devices();
                a.open_rig_guide(val.parse().unwrap_or(0));
            }
            "fresh" => {
                // the settings of a fresh install (Prefs::default): Mixer Layout ticks and deck count, whatever this machine has saved
                let d = crate::app::Prefs::default();
                (a.prefs.mixer_eq_fader, a.prefs.mixer_fkgcb, a.prefs.mixer_xfader) = (d.mixer_eq_fader, d.mixer_fkgcb, d.mixer_xfader);
                a.prefs.decks = d.decks;
                a.sync_decks();
            }
            "wave" => {
                if let Some(m) = crate::widgets::WaveMode::from_name(val) {
                    crate::widgets::set_wave_mode_unsaved(m);
                }
            }
            "eh" => {
                let on = val != "off";
                a.deck_bank_eh = on;
                a.hybrid_bar_open = on;
                a.hybrid_collapsed = !on;
                if on {
                    use combine_engine::deck_dsp::DeckKind;
                    a.v2_runtime.eh_slots[0].kind = DeckKind::Synth;
                    a.v2_runtime.eh_slots[0].active = true;
                    a.v2_runtime.eh_slots[1].kind = DeckKind::StemRemix;
                    a.v2_runtime.eh_slots[1].active = true;
                    a.v2_runtime.eh_slots[2].kind = DeckKind::LiveInput;
                    a.v2_runtime.eh_slots[3].kind = DeckKind::Synth;
                }
            }
            "fill" => {
                a.drum_fill_on = val != "off";
                a.fill_tray_open = a.drum_fill_on;
                a.fill_collapsed = !a.drum_fill_on;
                if a.drum_fill_on {
                    a.drum_fill_density = 0.75;
                    a.v2_runtime.shared.trigger_drum_fill_buildup();
                }
            }
            "ceditor" => {
                // the Controller editor on the Mixtrack Pro FX mapping; `ceditor=learn` opens it in learn mode
                let i = match a.kb.maps.iter().position(|m| m.name == crate::ui_ceditor::MIXTRACK_NAME) {
                    Some(i) => i,
                    None => {
                        a.kb.maps.push(crate::controllers::mixtrack_pro_fx(None, None));
                        a.kb.maps.len() - 1
                    }
                };
                match val {
                    // the same request the table's pencil / the HV-283 note make (CED-001/002)
                    "pencil" => a.kb.edit_request = Some((i, false)),
                    "learn-entry" => a.kb.edit_request = Some((i, true)),
                    _ => a.open_controller_editor(i, val == "learn"),
                }
                ceditor_state(a, i, val);
            }
            "midi" => seed_midi(a, val),
            "rcg" => {
                // the unrecognised-controller note's buttons: `learn-open` ("Set up by learning..." clicked: the editor in learn mode), `dismissed` ("Not now": the note closed)
                seed_midi(a, "unrecognised");
                if val == "dismissed" {
                    crate::ui_addctl::note_set(None);
                } else if let Some(i) = a.kb.maps.iter().position(|m| m.name == "Mystery Pad") {
                    a.open_controller_editor(i, true);
                }
            }
            "drv" => seed_drv(a, val),
            "dka" => {
                // the Decks picker of a row, open: `picker` (X1 unit 1), `picker-changed` (its routing changed), `picker-midi` (a MIDI controller),
                // `picker-midi-changed`
                use crate::ui_addctl::{pick_set, row_key};
                let x1 = matches!(val, "picker" | "picker-changed" | "reset");
                if x1 {
                    SHOT_X1.store(1, Ordering::Relaxed);
                    SHOT_PICK_CHANGED.store(val == "picker-changed", Ordering::Relaxed);
                    pick_set(Some("Traktor Kontrol X1 MK1|Unit 1 \u{b7} SN K0QMMTS7".into()));
                } else {
                    seed_midi(a, "mixtrack");
                    if val == "duplicate" {
                        // two controller decks on the same Harvesta deck (allowed, DKA-009)
                        if let Some(m) = a.kb.maps.iter_mut().find(|m| m.name == crate::ui_ceditor::MIXTRACK_NAME) {
                            m.deck_map = [0, 0, 2, 3];
                        }
                    }
                    if val == "picker-midi-changed" {
                        if let Some(m) = a.kb.maps.iter_mut().find(|m| m.name == crate::ui_ceditor::MIXTRACK_NAME) {
                            m.deck_map = [2, 1, 0, 3];
                        }
                    }
                    let _ = row_key;
                    pick_set(Some("Numark Mixtrack Pro FX|USB MIDI \u{b7} no serial".into()));
                }
            }
            "pwr" => {
                // `pwr=profiles`: a saved profile with every feature unticked, kept as it is (PWR-008); shows as Custom
                let mut d = crate::djmode::DjSettings::default();
                d.ticks = [false; crate::djmode::ALL.len()];
                a.prefs.dj = d;
            }
            "sig" => SIG.store(match val { "tone" => 1, "peak" => 3, "clip" => 4, _ => 2 }, Ordering::Relaxed),
            "mixstate" => queue(val.to_string()),
            "headroom" => open_combo("headroom"),
            // Vinyl mixer panel: vmx=set10|vmx-039 or k:v pairs (rate:0..6+fx1on:1+fx2on:1+dw1:x+dw2:x+size:x+fxret:x+isohi:-1..1+isomid:x+isolo:x+phono, joined by +)
            "vmx" => {
                if val.split('+').any(|k| k == "phono") {
                    a.mx.vmx_phono = [true; 4];
                }
                VMX_KEEP.lock().unwrap_or_else(|e| e.into_inner()).push(val.to_string());
            }
            "empty-decks" => queue("empty-decks".into()),
            "batt" => {
                HDR.fetch_or(1, Ordering::Relaxed);
            }
            "rec" => {
                HDR.fetch_or(if val == "hover" { 6 } else { 2 }, Ordering::Relaxed);
            }
            "lay" => {
                // Layout Manager states: `skin-open` (the Skin drop-down open on the Vinyl layout), `picked` (the status-bar line after a layout is picked)
                if val == "rig-open" {
                    seed_rigs(a, "");
                }
                seed_board_layouts(a);
                match val {
                    "skin-open" => open_combo("lm_skin"),
                    "rig-open" => open_combo("lm_rig"),
                    "picked" | "picked-keep" => {
                        a.prefs.layouts.active = if val == "picked-keep" { 2 } else { 6 };
                        a.prefs.decks = 2;
                        if let Some(l) = a.prefs.layouts.list.get(if val == "picked-keep" { 2 } else { 6 }) {
                            a.mx.lm_status = crate::ui_master::layout_status_line(l, 2);
                            a.message = a.mx.lm_status.clone();
                        }
                    }
                    "stem" => {
                // Synthetic 4-stem demo on Deck A (expanded) + Deck B (collapsed ACA/INST/DBOV strip)
                a.prefs.stem_flavor[0] = true;
                a.prefs.stem_flavor[1] = true;
                a.dui.stem_ctl_hidden[0] = val == "folded";
                a.dui.stem_ctl_hidden[1] = true;
                queue(if val == "aca" { "stem-demo:aca" } else { "stem-demo" }.into());
            }
            _ => {}
                }
            }
            "tbl" => match val {
                "hover-notread" => {
                    seed_midi(a, "unrecognised");
                    HDR.fetch_or(8, Ordering::Relaxed);
                }
                // the table's row opened as a double-click or the pencil would: the Advanced device setup (keyboard row), the controller editor (MIDI row)
                "advanced" | "dblclick" => {
                    if let Some(i) = a.kb.maps.iter().position(|m| matches!(m.device, crate::keyboard::Device::Keyboard)) {
                        a.kb.sel = i;
                        a.kb.row = None;
                        a.kb.show_keyboard = true;
                        a.kb.add.show_advanced = true;
                    }
                }
                _ => {
                    seed_midi(a, "mixtrack");
                    if let Some(i) = a.kb.maps.iter().position(|m| m.name == crate::ui_ceditor::MIXTRACK_NAME) {
                        a.kb.edit_request = Some((i, false));
                    }
                }
            },
            "stem" => {
                // Synthetic 4-stem demo on Deck A (expanded) + Deck B (collapsed ACA/INST/DBOV strip)
                a.prefs.stem_flavor[0] = true;
                a.prefs.stem_flavor[1] = true;
                a.dui.stem_ctl_hidden[0] = val == "folded";
                a.dui.stem_ctl_hidden[1] = true;
                queue(if val == "aca" { "stem-demo:aca" } else { "stem-demo" }.into());
            }
            _ => {}
        }
    }
}

fn seed_rigs(a: &mut App, mode: &str) {
    use crate::ctl_rigs::{CtlRig, Dev, Kind};
    let dev = |k, id: &str, l: &str, link: &str| Dev { kind: k, id: id.into(), label: l.into(), link: link.into() };
    let Some(mut booth) = CtlRig::new("Booth rig") else { return };
    for d in [
        dev(Kind::X1, "KOQMMTS7", "X1 MK1 left", "USB"),
        dev(Kind::X1, "MX0P8RO2", "X1 MK1 right", "USB"),
        dev(Kind::Mapping, "Mixer", "Xone:DB2 as MIDI", "USB"),
        dev(Kind::Screen, "Tablet", "Samsung tablet screen", "network"),
        dev(Kind::Mapping, "Keyboard", "Computer keyboard keys", "built in"),
    ] {
        booth.add(d);
    }
    booth.views = crate::ctl_rigs::Views { layout: "Mixer".into(), skin: Some(crate::setups::Skin { full: true, four: false, mixer: false }), decks: 2 };
    let mut copy = booth.copy(&["Booth rig".to_string()]);
    // copy-step1/2: the copy as "Copy this rig" makes it; from step 3 on it holds the added Mixtrack Pro FX (six)
    if !matches!(mode, "copy-step1" | "copy-step2") {
        copy.add(dev(Kind::Mapping, "Mixtrack Pro FX", "Mixtrack Pro FX extra deck", "USB"));
    }
    a.kb.rigs.dir = Some(std::env::temp_dir().join(format!("harvesta-shot-rigs-{}", std::process::id())));
    a.kb.rigs.list = vec![booth, copy];
    a.kb.rigs.loaded = true;
    a.kb.rigs.active = Some("Booth rig copy".into());
    if a.prefs.layouts.list.len() > 1 {
        a.prefs.layouts.list[0].rig = Some("Booth rig".into());
        a.prefs.layouts.list[1].rig = Some("Booth rig copy".into());
    }
    a.kb.rigs.sel = 1;
    match mode {
        "copy-step2" => {
            // Add a controller: what is plugged in and not in the copy (RIG-011)
            a.kb.rigs.add_open = true;
            let f = |id: &str| crate::ctl_rigs::Dev { kind: crate::ctl_rigs::Kind::Mapping, id: id.into(), label: id.into(), link: "USB found".into() };
            a.kb.rigs.found = vec![f("Mixtrack Pro FX"), f("MIDI keyboard")];
        }
        "switchback" => {
            a.kb.rigs.active = Some("Booth rig".into());
            a.kb.rigs.sel = 0;
        }
        "menu" => open_combo("rig_menu"),
        _ => {}
    }
}

/// The drop-down with this id salt opens on its next draw (`open_combo_now` is called by the combo's owner).
static COMBO: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
fn open_combo(salt: &str) {
    *COMBO.lock().unwrap_or_else(|e| e.into_inner()) = Some(salt.to_string());
}
/// Called just before a drop-down is drawn: opens it when a shot asked for it (screenshots only).

/// True while a shot asked for this drop-down to be shown open: its owner draws the list in an always-open area under the box
/// (a real drop-down does not stay open in a still screenshot).
pub fn combo_wanted(salt: &str) -> bool {
    COMBO.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(salt)
}


/// The Layout Manager's rows as the board draws them (LAY-004..006, RIG-002): Essential, Extended, Browser, Mixer (active), Parallel, Preparation, Vinyl home, Club night.
fn seed_board_layouts(a: &mut App) {
    use crate::app::Layout;
    use crate::layouts::PersonalLayout;
    let mk = |base: Layout, name: &str, decks: u8| {
        let mut l = PersonalLayout::standard(base);
        l.name = name.into();
        l.decks = base.clamp_decks(decks);
        l
    };
    let mut list = vec![
        mk(Layout::Essential, "Essential", 2),
        mk(Layout::Extended, "Extended", 4),
        mk(Layout::Browser, "Browser", 2),
        mk(Layout::Mixer, "Mixer", 2),
        mk(Layout::Parallel, "Parallel", 2),
        mk(Layout::Preparation, "Preparation", 1),
        mk(Layout::Vinyl, "Vinyl home", 2),
        mk(Layout::Extended, "Club night", 4),
    ];
    list[6].skin = Some(crate::setups::Skin { full: true, four: false, mixer: false });
    list[3].rig = Some("Booth rig".into());
    list[6].rig = Some("Booth rig".into());
    list[7].rig = Some("Booth rig copy".into());
    a.prefs.layouts.list = list;
    a.prefs.layouts.active = 3;
    a.mx.lm_sel = 6;
}

/// `ceditor=selected|mapped|list|nopic|myimage|press`: the editor's other states (CED rows), set the way the clicks would.
fn ceditor_state(a: &mut App, map_index: usize, val: &str) {
    use crate::ui_ceditor::find_row;
    if !matches!(val, "selected" | "mapped" | "list" | "nopic" | "myimage" | "press") {
        return;
    }
    if val == "nopic" {
        // a mapping with no layout file: its controls as a plain list (CED-017..019)
        let mut m = a.kb.maps[map_index].clone();
        m.name = "Mystery Pad".into();
        a.kb.maps.push(m);
        a.open_controller_editor(a.kb.maps.len() - 1, false);
        return;
    }
    let Some(mut ed) = a.ceditor.take() else { return };
    let shown = ed.shown();
    let map = &a.kb.maps[map_index];
    let mapped = shown.iter().position(|h| find_row(map, h).is_some());
    match val {
        "selected" => {
            // S2: a control selected that has no function yet (the Deck 3/4 layer of the Mixtrack has none): Change function / Learn / Clear, no check mark
            ed.layer = crate::ui_ceditor::Layer::Deck34;
            let sh = ed.shown();
            ed.selected = sh.iter().position(|h| !crate::ui_ceditor::panel(map, h, crate::ui_ceditor::Layer::Deck34).mapped).or(Some(0));
        }
        "mapped" | "press" => ed.selected = mapped.or(Some(0)),
        "list" => ed.list = true,
        "myimage" => {
            // a small picture made here, not the user's own file (nothing is remembered)
            let p = std::env::temp_dir().join("harvesta-shot-my-image.png");
            let img = image::RgbaImage::from_fn(640, 420, |x, y| image::Rgba([(40 + x / 8) as u8, (60 + y / 6) as u8, 90, 255]));
            let _ = img.save(&p);
            ed.my_image = Some(p);
            ed.mine = true;
        }
        _ => {}
    }
    if val == "press" {
        // a control pressed on the controller: its message lights the twin and selects the control (CED-016)
        if let Some(h) = ed.selected.and_then(|i| shown.get(i)) {
            let src = h.src.or_else(|| find_row(map, h).and_then(|r| map.rows[r].midi));
            ed.last = src.map(|s| (s, 1.0e12));
        }
    }
    a.ceditor = Some(ed);
}

/// `midi=mixtrack|unrecognised|curated-unmapped`: a MIDI controller row in the Controller Manager table (TBL, RCG rows), the mapping pushed as
/// the "Add a controller" flow builds it.
fn seed_midi(a: &mut App, val: &str) {
    use crate::ui_addctl::{build_mapping, note_set, row_key};
    let (m, port) = match val {
        "unrecognised" => (build_mapping("Mystery Pad", "Mystery Pad", ""), "Mystery Pad"),
        "curated-unmapped" => (build_mapping("Reloop Mixon 4", "MIDIIN2 (Reloop Mixon 4)", ""), "MIDIIN2 (Reloop Mixon 4)"),
        _ => {
            if a.kb.maps.iter().any(|m| m.name == crate::ui_ceditor::MIXTRACK_NAME) {
                return;
            }
            (crate::controllers::mixtrack_pro_fx(Some("Mixtrack"), None), "Mixtrack")
        }
    };
    // plugged in now: the row says "connected", and no new-device look runs over it
    a.kb.newdev.seen.get_or_insert_with(Vec::new).push(port.to_string());
    a.kb.newdev.last_look = 1.0e9;
    if val == "unrecognised" {
        // the row's note ("Set up by learning...") open, as one click on the row opens it
        let rows = crate::ui_addctl::table_rows(&[m.clone()], &[], None, &[port.to_string()]);
        if let Some(r) = rows.first() {
            note_set(Some(row_key(r)));
        }
    }
    a.kb.maps.push(m);
}

/// Set by `drv=exact-file`: the table offers "Download driver..." on every curated row (no curated entry has an exact file yet).
pub static SHOT_EXACT_FILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `drv=page-only|exact-file|confirm|downloading|done|failed`: the driver line's states with no real download. All seed the Mixtrack row.
fn seed_drv(a: &mut App, val: &str) {
    use crate::ui_addctl::{drv_set, DrvUi};
    seed_midi(a, "mixtrack");
    let link = crate::driver_links::LINKS.iter().position(|l| l.model == "Numark Mixtrack Pro FX").unwrap_or(0);
    let file = "Numark_Mixtrack_Pro_FX_Driver.exe".to_string();
    let size = 38_200_000u64;
    match val {
        "exact-file" => SHOT_EXACT_FILE.store(true, Ordering::Relaxed),
        "confirm" => {
            SHOT_EXACT_FILE.store(true, Ordering::Relaxed);
            drv_set(DrvUi::Confirm { link, file, size, host: "numark.com".into(), page: "https://www.numark.com/support".into() });
        }
        "downloading" => drv_set(DrvUi::Busy { file, done: size / 3, total: size }),
        "done" => drv_set(DrvUi::Saved { file, size, path: std::path::PathBuf::from("C:\\Users\\you\\AppData\\Local\\Harvesta\\drivers\\Numark_Mixtrack_Pro_FX_Driver.exe") }),
        "failed" => drv_set(DrvUi::Failed("the file did not match its checksum, so it was thrown away".into())),
        // the refusals of `driver_links::fetch_file`, in its own words
        "refused-unconfirmed" => drv_set(DrvUi::Failed("nothing is downloaded until you confirm it".into())),
        "refused-http" | "refused-foreign" => drv_set(DrvUi::Failed("the file is not from the maker's own site, so it is not downloaded".into())),
        "refused-ext" | "refused-incomplete" => drv_set(DrvUi::Failed("the list entry is not complete (a plain file, its size and its checksum), so it is not downloaded".into())),
        "page-only" => drv_set(DrvUi::Failed("this controller has only a page: open it and download from the maker".into())),
        _ => {}
    }
}

/// Header states for screenshots: bit 1 battery low, bit 2 recording, bit 4 the recording dot's tooltip open (`batt=low`, `rec=run`, `rec=hover`).
static HDR: AtomicU8 = AtomicU8::new(0);
pub fn hdr(bit: u8) -> bool {
    HDR.load(Ordering::Relaxed) & bit != 0
}

/// What `sig=`, `mixstate=` and `empty-decks` ask of the engine (screenshots only): done in `tick`, which has the engine.
static VMX_KEEP: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static PENDING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// `sig=tone|music-fixed`: fixed channel and master levels each frame, so meters, LEDs, ladders and rings light the same way every time.
static SIG: AtomicU8 = AtomicU8::new(0);
fn queue(s: String) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(s);
}

/// Clear global `--shot-state` flags and queues between headless visual tests.
#[cfg(test)]
pub fn reset_for_test() {
    SHOT_X1.store(0, Ordering::Relaxed);
    SHOT_PICK_CHANGED.store(false, Ordering::Relaxed);
    SHOT_EXACT_FILE.store(false, Ordering::Relaxed);
    SIG.store(0, Ordering::Relaxed);
    HDR.store(0, Ordering::Relaxed);
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    VMX_KEEP.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Per frame, from the mixer's update: the levels of `sig=`, and the one-time `mixstate=` / `empty-decks` settings.
pub fn tick(eng: &mut crate::engine::Engine) {
    let sig = SIG.load(Ordering::Relaxed);
    if sig != 0 {
        // a steady tone is louder on 1 and 2; the music-like set steps down through the four channels
        let lv: [f32; 4] = match sig { 1 => [0.8; 4], 3 => [1.0; 4], 4 => [1.1; 4], _ => [0.85, 0.62, 0.4, 0.18] };
        // post-fader: the channel meter falls with the channel fader and the master meter with the main volume (MIX-076..078)
        for (d, deck) in eng.decks.iter_mut().enumerate() {
            deck.meter = lv[d.min(3)] * deck.volume.clamp(0.0, 1.0);
        }
        let m = eng.master_vol.clamp(0.0, 1.0);
        eng.master_meter = if sig == 4 { [1.1, 1.1] } else if sig == 3 { [1.0 * m, 1.0 * m] } else { [0.75 * m, 0.7 * m] };
    }
    let mut todo: Vec<String> = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    // the Vinyl panel resets its dials when the layout is entered (a frame after the first tick), so its tokens are re-applied every frame
    todo.extend(VMX_KEEP.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
    for t in todo {
        if t == "stem-demo" || t == "stem-demo:aca" {
            use crate::stemdeck::{StemAudio, StemSet, default_labels};
            let labels = default_labels();
            for (d_idx, deck) in eng.decks.iter_mut().take(2).enumerate() {
                if deck.stems.is_none() {
                    let sr = deck.track.as_ref().map_or(48_000, |tr| tr.sr);
                    let frames = deck.track.as_ref().map_or(sr as usize * 120, |tr| tr.frames);
                    let len = frames.min(sr as usize * 120).max(4096);
                    let make_stem = |k: usize| {
                        let mut x = vec![0.0f32; len * 2];
                        let stride = (sr as usize / (4 + k * 2)).max(64);
                        for (i, s) in x.chunks_exact_mut(2).enumerate() {
                            let env = if (i % stride) < stride / 3 { 0.85 } else { 0.22 };
                            let v = env * (((i as f32) * 0.03 * (k as f32 + 1.0)).sin());
                            s[0] = v;
                            s[1] = v;
                        }
                        let st = StemAudio::new(sr, &x).labelled(&labels[k]);
                        st.refresh_env(0, len);
                        std::sync::Arc::new(st)
                    };
                    let parts = [make_stem(0), make_stem(1), make_stem(2), make_stem(3)];
                    deck.stems = Some(std::sync::Arc::new(StemSet { parts, mastering: None }));
                }
                deck.stems_off = false;
                if d_idx == 1 || t == "stem-demo:aca" {
                    // Showcase ACA isolation (Vocals unmuted, D/B/O muted) on Deck B or when stem=aca
                    deck.stem[0].mute = true;
                    deck.stem[1].mute = true;
                    deck.stem[2].mute = true;
                    deck.stem[3].mute = false;
                }
            }
            continue;
        }
        if t == "empty-decks" {
            for d in eng.decks.iter_mut() {
                d.eject();
            }
            continue;
        }
        // k:v pairs joined by '+': set10 / vmx-039 or gain0:0.7+hi1:0.2+killhi0:1+fx0_1:1+cue2:1+xf:-0.5+master:0.8+autofade:right
        for kv in t.split('+') {
            if kv == "set10" || kv == "vmx-039" {
                for (d, lv) in [0.3f32, 0.85, 0.2, 0.5].into_iter().enumerate() {
                    if d < eng.decks.len() {
                        eng.decks[d].meter = lv;
                    }
                }
                eng.master_meter = [0.5, 0.6];
                if !eng.decks.is_empty() {
                    eng.decks[0].fx[0] = true;
                }
                eng.fx.units[0].on = true;
                eng.fx.units[1].on = true;
                eng.fx.units[0].dw = 0.35;
                eng.fx.units[0].k[1] = 0.5;
                eng.fx.units[0].k[2] = 4.0 / 6.0;
                eng.fx.units[1].dw = 0.25;
                eng.fx.units[1].k[2] = 0.6;
                continue;
            }
            let Some((k, v)) = kv.split_once(':') else { continue };
            let f: f32 = v.parse().unwrap_or(0.0);
            let on = f >= 0.5 || v == "on";
            let idx = |p: &str| k.strip_prefix(p).and_then(|r| r.chars().next()).and_then(|c| c.to_digit(10)).map(|n| n as usize);
            let ch = |p: &str| idx(p).filter(|&d| d < eng.decks.len());
            if let Some(d) = ch("gain") { eng.decks[d].gain = f }
            else if let Some(d) = ch("vol") { eng.decks[d].volume = f }
            else if let Some(d) = ch("pan") { eng.decks[d].pan = f }
            else if let Some(d) = ch("fltr") { eng.decks[d].filter = f }
            else if let Some(d) = ch("mfx") { eng.decks[d].mfx_on = on }
            else if let Some(d) = ch("cue") { eng.decks[d].cue_phones = on }
            else if let Some(d) = ch("gainview") { eng.decks[d].gain_view = on }
            else if let Some(d) = ch("keylock") { eng.decks[d].keylock = on }
            else if let Some(d) = ch("key") { eng.decks[d].key_shift = f as i32 }
            else if let Some(d) = ch("autogain") { eng.decks[d].auto_gain_db = Some(f) }
            else if let Some(d) = ch("side") { eng.decks[d].xf_side = if v == "left" { crate::engine::XfSide::Left } else if v == "right" { crate::engine::XfSide::Right } else { crate::engine::XfSide::Thru } }
            else if let Some(d) = ch("killhi") { eng.decks[d].kill[0] = on }
            else if let Some(d) = ch("killmid") { eng.decks[d].kill[1] = on }
            else if let Some(d) = ch("killlo") { eng.decks[d].kill[2] = on }
            else if let Some(d) = ch("hi") { eng.decks[d].eq[0] = f }
            else if let Some(d) = ch("mid") { eng.decks[d].eq[1] = f }
            else if let Some(d) = ch("lo") { eng.decks[d].eq[2] = f }
            else if let Some(d) = ch("fx").filter(|_| k.contains('_')) {
                // fx<deck>_<unit>
                if let Some(u) = k.split('_').nth(1).and_then(|u| u.parse::<usize>().ok()) {
                    if u < eng.decks[d].fx.len() {
                        eng.decks[d].fx[u] = on;
                    }
                }
            } else if k == "xfstep" {
                eng.xf_target = None;
                eng.xfader = if v == "left" { (eng.xfader - 0.1).max(-1.0) } else { (eng.xfader + 0.1).min(1.0) };
            } else if k == "xf" {
                eng.xfader = f.clamp(-1.0, 1.0);
                eng.xf_target = None;
            } else if k == "rate" {
                eng.fx.units[0].k[2] = (f / 6.0).clamp(0.0, 1.0);
            } else if k == "size" {
                eng.fx.units[1].k[2] = f;
            } else if k == "dw1" {
                eng.fx.units[0].dw = f;
            } else if k == "dw2" {
                eng.fx.units[1].dw = f;
            } else if k == "fx1on" {
                eng.fx.units[0].on = on;
            } else if k == "fx2on" {
                eng.fx.units[1].on = on;
            } else if k == "fxret" {
                eng.fx_ret_knob = f;
            } else if k == "isohi" {
                eng.iso[2] = (f + 1.0) / 2.0;
            } else if k == "isomid" {
                eng.iso[1] = (f + 1.0) / 2.0;
            } else if k == "isolo" {
                eng.iso[0] = (f + 1.0) / 2.0;
            } else if k == "phones" {
                eng.cue_vol = f;
            } else if k == "cuemix" {
                eng.cue_mix = f;
            } else if k == "master" {
                eng.master_vol = f;
            } else if k == "autofade" {
                eng.start_auto_fade(v == "right");
            }
        }
    }
}
