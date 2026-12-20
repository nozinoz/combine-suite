//! HV-149: the new pages of the guided setup (the pages of the old rig guide are in ui_rig.rs). Wording is hardware-agnostic
//! (HV-148): "your mixer", "your sound card", "your controller"; names only as a device itself reports them.

use eframe::egui::{self, Color32, RichText};

use crate::app::App;
use crate::engine::Engine;
use crate::firstrun::{Marker, Step};
use crate::outputs::MixingMode;
use crate::ui_guide::Icon;

const WARN: Color32 = Color32::from_rgb(0xf0, 0xa0, 0x30);
const GOOD: Color32 = Color32::from_rgb(0x8c, 0xd0, 0x6c);
const DIM: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);

/// The data folder needs this much room (bytes) before the guide warns.
pub const DATA_FREE_WARN: u64 = 5 * 1024 * 1024 * 1024;

/// "12.3 GB" for a byte count.
pub fn size_text(bytes: u64) -> String {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64) }
}

/// Can DECKS write in its own data folder? A small file is written and removed there (never anywhere else).
pub fn can_write_in(dir: &std::path::Path) -> bool {
    let f = dir.join(".DECKS-write-test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&f, b"x").is_ok();
    let _ = std::fs::remove_file(&f);
    ok
}

/// The messages that switch every LED (Out row) of the Generic MIDI mappings on or off, each for its mapping's output port.
pub fn led_messages(maps: &[crate::keyboard::Mapping], on: bool) -> Vec<(crate::midi::Port, u32)> {
    let mut v = Vec::new();
    for m in maps.iter().filter(|m| m.is_midi()) {
        let port = m.out_port();
        for a in m.rows.iter().filter(|a| a.io == crate::keyboard::Io::Out) {
            if let Some(src) = a.midi {
                v.push((port.clone(), crate::midi::encode(src, if on { 127 } else { 0 })));
            }
        }
    }
    v
}

/// What a sound card with this many outputs can do for a headphone cue (HV-149, gap 18): with two outputs there is no separate pair,
/// so the choices are none, a split cable (master on the left, cue on the right of the one stereo output) or another sound card.
pub fn cue_choices(outputs: u16) -> Vec<(crate::engine::Routing, &'static str)> {
    use crate::engine::Routing;
    if outputs >= 4 {
        vec![(Routing::Outputs34, "Headphones on the card's second pair of outputs")]
    } else {
        vec![
            (Routing::Off, "No headphone cue"),
            (Routing::Split, "A split cable: main on the left, cue on the right of the one stereo output (each in mono)"),
            (Routing::Device, "Headphones on another sound card (chosen in Preferences > Output Routing)"),
        ]
    }
}

/// A card was picked in the Sound card step that is not the one in use (the pick is not applied yet).
pub fn card_unconfirmed(picked: Option<usize>, current: Option<usize>) -> bool {
    picked.is_some() && picked != current
}

/// Is this control a Play button (by its name)?
pub fn is_play(ctl_name: &str) -> bool {
    ctl_name.starts_with("Play")
}

/// The page is satisfied when Play and at least one other control have been heard.
pub fn test_controls_done(play_moved: bool, other_moved: bool) -> bool {
    play_moved && other_moved
}

/// A DJ program the user may have used before, and whether its data is on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Previous {
    pub name: &'static str,
    pub found: bool,
    /// What DECKS can bring in from it.
    pub what: &'static str,
}

/// The folders the other programs keep their data in (the guide only checks that they exist; it reads nothing from them here).
#[derive(Clone, Debug, Default)]
pub struct PrevRoots {
    pub documents: std::path::PathBuf,
    pub music: std::path::PathBuf,
    pub appdata: std::path::PathBuf,
    pub localappdata: std::path::PathBuf,
}

impl PrevRoots {
    pub fn from_env() -> PrevRoots {
        let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default();
        PrevRoots {
            documents: home.join("Documents"),
            music: crate::library::user_music_folder(),
            appdata: std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_default(),
            localappdata: std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_default(),
        }
    }
}

/// Which of the other programs left data on this computer.
pub fn detect_previous(r: &PrevRoots) -> Vec<Previous> {
    let traktor = std::fs::read_dir(r.documents.join("Native Instruments")).map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("Traktor"))).unwrap_or(false);
    vec![
        Previous { name: "Traktor", found: traktor, what: "Collection, playlists, cue points and controller mappings can be brought in." },
        Previous { name: "iTunes or Apple Music", found: crate::collection::itunes_xml_path(None).is_some_and(|p| p.is_file()), what: "Playlists can be browsed from the library file; nothing is imported." },
        Previous { name: "rekordbox", found: r.appdata.join("Pioneer").join("rekordbox").is_dir(), what: "Use Combine Crate to import your rekordbox library, hot cues, and playlists, or export a playlist." },
        Previous { name: "Serato", found: r.music.join("_Serato_").is_dir(), what: "Use Combine Crate to import your Serato crates and cue points, or export a playlist." },
        Previous { name: "Mixxx", found: r.localappdata.join("Mixxx").is_dir(), what: "Use Combine Crate to import your Mixxx library and playlists, or export a playlist." },
    ]
}

/// DJ power mode as the guide offers it (the two presets of HV-088, or off).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PowerChoice {
    Off,
    Mild,
    Aggressive,
    /// The user's own mix of ticks in Preferences.
    Custom,
}

/// Which of the guide's choices the settings are.
pub fn power_choice(d: &crate::djmode::DjSettings) -> PowerChoice {
    use crate::djmode::{AGGRESSIVE, ALL, MILD};
    let on: Vec<_> = ALL.iter().copied().filter(|f| d.on(*f)).collect();
    if on.is_empty() {
        PowerChoice::Off
    } else if on.len() == MILD.len() && MILD.iter().all(|f| d.on(*f)) {
        PowerChoice::Mild
    } else if on.len() == AGGRESSIVE.len() && AGGRESSIVE.iter().all(|f| d.on(*f)) {
        PowerChoice::Aggressive
    } else {
        PowerChoice::Custom
    }
}

pub fn set_power(d: &mut crate::djmode::DjSettings, c: PowerChoice) {
    use crate::djmode::{AGGRESSIVE, ALL, MILD};
    match c {
        PowerChoice::Off => {
            for f in ALL {
                *d.tick_mut(f) = false;
            }
        }
        PowerChoice::Mild => d.preset(MILD),
        PowerChoice::Aggressive => d.preset(AGGRESSIVE),
        // Custom keeps an own mix as it is; from Off/Mild/Aggressive it means the default (Lid and USB)
        PowerChoice::Custom => {
            if power_choice(d) != PowerChoice::Custom {
                *d = crate::djmode::DjSettings::default();
            }
        }
    }
}

/// "Your gear" (HV-164): the tiles, one per answer (crate::firstrun::GEAR_NAMES has the same five): an icon, a title and one grey line. Several can be ticked.
pub const GEAR_TILES: [(Icon, &str, &str); 5] = [
    (Icon::Pad, "A controller", "DECKS does the mixing on the laptop"),
    (Icon::Keys, "Keyboard and mouse only", "Nothing else to plug in"),
    (Icon::Mixer, "A separate DJ mixer", "An outside mixer does the mixing"),
    (Icon::AllInOne, "An all-in-one controller", "It has its own sound card and mixer"),
    (Icon::Ask, "I am not sure", "DECKS suggests from what it finds"),
];
/// The answer that stands alone.
pub const NOT_SURE: usize = 4;

/// What the found gear suggests for "how will you mix?" (0-based index into GEAR_TILES): a sound card with 8 or more outputs looks
/// like a mixer's; a controller and no big card is a laptop-and-controller set-up; nothing found is the keyboard.
/// A device list where the card in use, listed with 0 outputs because it is open, gets the channel count of its open stream.
pub fn with_open_channels(mut list: Vec<crate::audio::DevInfo>, driver: &str, main: Option<&str>, open: u16) -> Vec<crate::audio::DevInfo> {
    if open > 0 {
        for d in list.iter_mut().filter(|d| d.outputs == 0 && d.host == driver && Some(d.name.as_str()) == main) {
            d.outputs = open;
        }
    }
    list
}

pub fn suggested_mix(max_outputs: u16, controllers: usize) -> usize {
    if max_outputs >= 8 {
        2
    } else if controllers > 0 {
        0
    } else {
        1
    }
}

impl App {
    pub(crate) fn fr_welcome(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        ui.add_space(10.0);
        ui.add(egui::Image::new(&crate::ui_master::logo_texture(ui.ctx())).fit_to_exact_size(egui::vec2(64.0, 64.0)));
        ui.add_space(4.0);
        ui.label(RichText::new(g::page_title(Step::Welcome)).size(30.0).strong().color(Color32::WHITE));
        ui.add(egui::Label::new(RichText::new(g::page_line(Step::Welcome)).size(15.0).color(crate::widgets::grey(160))).wrap());
        ui.add_space(14.0);
        for (icon, text) in [(Icon::Note, "Your music, and the DJ software you used before"), (Icon::Card, "Your sound card and your mixer"), (Icon::Pad, "Your controllers, set up and tested")] {
            ui.horizontal(|ui| {
                g::icon_label(ui, icon, 22.0, g::ACCENT);
                ui.label(RichText::new(text).size(15.0).color(Color32::WHITE));
            });
        }
        ui.add_space(10.0);
        let (mut music, cards, mut midi) = (self.lib.prefs.music_folders.len(), self.dev_infos.len(), self.rig.found.len());
        if music == 0 && crate::library::user_music_folder().is_dir() {
            music = 1;
        }
        midi += self.rig.unknown.len();
        use crate::firstrun::count_text;
        ui.label(RichText::new(format!(
            "Found here: {}, {}, {}.",
            count_text(music, "music folder", "music folders", "no music folder yet"),
            count_text(cards, "sound card", "sound cards", "no sound card"),
            count_text(midi, "controller or DJ device", "controllers or DJ devices", "no controller")
        ))
        .color(DIM));
        if let Some(h) = crate::handover::read_from(&crate::library::data_dir()) {
            if !h.seen.is_empty() {
                g::more(ui, &h.seen.iter().take(4).map(|l| format!("Setup saw: {l}")).collect::<Vec<_>>().join("\n"));
            }
        }
        g::more(ui, "Every step can be skipped, and every setting can be changed later in Preferences. Help > Set Up DECKS opens this again. Your music files are only ever read: DECKS never changes, moves or renames them.");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("Start").size(17.0).strong().color(Color32::WHITE)).fill(g::ACCENT).min_size(egui::vec2(180.0, 46.0))).clicked() {
                self.rig.step = Step::Music.index();
            }
            if ui.link("Skip, set up later").on_hover_text("Nothing is changed and the guide does not come back by itself; Help > Set Up DECKS opens it").clicked() {
                self.rig.progress.marker = Some(Marker::SkippedAll);
                crate::firstrun::save(&self.rig.progress);
                self.rig.open = false;
            }
        });
    }

    pub(crate) fn fr_music(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let mut folders = self.lib.prefs.music_folders.clone();
        let mut remove: Option<usize> = None;
        for (i, f) in folders.iter().enumerate() {
            g::card(ui, Icon::Folder, &f.display().to_string(), "", 90.0, |ui| {
                if g::small(ui, "Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            folders.remove(i);
            self.lib.prefs.music_folders = folders.clone();
        }
        if folders.is_empty() {
            g::dim(ui, "No music folder yet.");
        }
        let suggested = crate::library::user_music_folder();
        if suggested.is_dir() && !folders.contains(&suggested) {
            g::card(ui, Icon::Note, "Your Windows Music folder", &suggested.display().to_string(), 90.0, |ui| {
                if g::small(ui, "Use it").clicked() {
                    self.lib.prefs.music_folders.push(suggested.clone());
                }
            });
        }
        g::card(ui, Icon::Plus, "Another folder", "Pick any folder, a drive or a USB stick", 110.0, |ui| {
            if g::small(ui, "Add a folder\u{2026}").clicked() {
                self.rig.pending.push(crate::ui_rig::Pending::AddMusicFolder);
            }
        });
        let dirs = self.lib.prefs.music_folders.clone();
        let n = self.entries.len();
        g::card(ui, Icon::Refresh, "Add these folders to my library", &format!("{n} songs in the library now"), 120.0, |ui| {
            if ui.add_enabled(!dirs.is_empty(), egui::Button::new("Add them now").min_size(egui::vec2(110.0, 30.0))).clicked() {
                let ctx = ui.ctx().clone();
                self.import_folders(dirs, &ctx);
                self.message = "Reading your music folders\u{2026}".into();
            }
        });
        g::more(ui, "Adding them to the library reads the names and tags only. Analysing every track is a separate, optional choice in the Library jobs step. You can add more folders later in Preferences > File Management.");
    }

    pub(crate) fn fr_locations(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let dir = crate::library::data_dir();
        let free = crate::syscheck::free_space(&dir);
        let sub = match free {
            Some(f) => format!("{} free on that drive", size_text(f)),
            None => String::new(),
        };
        g::card(ui, Icon::Folder, &dir.display().to_string(), &sub, 190.0, |ui| {
            if g::small(ui, "Change\u{2026}").on_hover_text("Choose another folder. Nothing moves now: your files are moved safely, once, the next time DECKS starts. Not inside your music or in Program Files.").clicked() {
                self.rig.pending.push(crate::ui_rig::Pending::ChangeDataFolder);
            }
            if g::small(ui, "Open folder").on_hover_text("Shows the folder in Windows Explorer").clicked() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
        });
        if let Some(f) = free.filter(|f| *f < DATA_FREE_WARN) {
            g::warn(ui, &format!("Only {} is free on that drive: that is little for recordings and stems.", size_text(f)));
        }
        if !can_write_in(&dir) {
            g::warn(ui, "DECKS cannot write in this folder. Use Change\u{2026} to pick another one.");
        }
        if let Some(n) = crate::datafolder::root_next(&crate::datafolder::base()).filter(|n| *n != dir) {
            g::warn(ui, &format!("Chosen for the next start: {}. Your files move there then.", n.display()));
        }
        g::more(ui, "Your music stays where it is. Nothing is ever written to your music folders: no tags, no analysis files, nothing. Settings, your library data and recordings are kept in the folder above.");
    }

    pub(crate) fn fr_previous(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        if self.rig.prev_found.is_none() {
            self.rig.prev_found = Some(detect_previous(&PrevRoots::from_env()));
        }
        let found = self.rig.prev_found.clone().unwrap_or_default();
        for p in found {
            let sub = format!("{}. {}", if p.found { "Found on this computer" } else { "Not found" }, p.what);
            let trak = p.name == "Traktor";
            g::card(ui, Icon::Swap, p.name, &sub, if trak { 240.0 } else { 120.0 }, |ui| {
                let mut used = self.rig.prev_used.contains(p.name);
                if trak && g::small(ui, "Bring in\u{2026}").on_hover_text("The collection, playlists, cue points and controller mappings").clicked() {
                    self.open_traktor_offer(false);
                }
                if ui.checkbox(&mut used, "I used it").changed() {
                    if used {
                        self.rig.prev_used.insert(p.name.to_string());
                    } else {
                        self.rig.prev_used.remove(p.name);
                    }
                }
            });
        }
        g::more(ui, "DECKS only reads what the other program left behind; nothing in it is changed. Combine Crate can import your rekordbox, Serato, Mixxx, and Traktor libraries, or you can export a playlist from them and open it in DECKS.");
    }

    pub(crate) fn fr_hardware(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let max_out = self.cards_known().iter().map(|d| d.outputs).max().unwrap_or(2);
        let suggested = suggested_mix(max_out, self.rig.found.len() + self.rig.unknown.len());
        // nothing ticked yet: the one that looks like this set-up is ticked, as the single answer was before
        if self.rig.progress.gear == 0 {
            self.rig.progress.set_gear(suggested, true, NOT_SURE);
        }
        let w = g::tile_width(ui, 190.0);
        ui.horizontal_wrapped(|ui| {
            for (i, (icon, title, sub)) in GEAR_TILES.iter().enumerate() {
                let on = self.rig.progress.gear_has(i);
                let badge = if i == suggested { Some("Looks like yours") } else { None };
                if g::tile(ui, egui::vec2(w, 122.0), on, &g::TileInfo { icon: *icon, title, sub, badge, status: None, tick: true }).clicked() {
                    self.rig.progress.set_gear(i, !on, NOT_SURE);
                }
            }
        });
        g::section(ui, "Also");
        g::card(ui, Icon::Phones, "Headphone cue", "Listen ahead to the next song in headphones", 70.0, |ui| {
            ui.checkbox(&mut self.rig.progress.cue, "");
        });
        g::card(ui, Icon::Disc, "Decks to show", "Two or four", 160.0, |ui| {
            g::segmented(ui, &mut self.rig.progress.decks, &[(2u8, "2"), (4u8, "4")]);
        });
        g::more(ui, "Nothing is applied yet: this only decides what the next steps show first. You can tick several, for example a controller and a separate mixer, and change it later.");
    }

    pub(crate) fn fr_fundamentals(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        use crate::ui_guide as g;
        self.rig_buffer(ui, eng);
        let mut choice = power_choice(&self.prefs.dj);
        let before = choice;
        g::card(ui, Icon::Bolt, "DJ power mode", "On the charger, DECKS keeps the laptop awake with the lid closed and stops USB power saving. Off leaves Windows alone; Mild and Aggressive do more. Everything it changes is put back when DECKS closes.", 335.0, |ui| {
            g::segmented(ui, &mut choice, &[(PowerChoice::Off, "Off"), (PowerChoice::Mild, "Mild"), (PowerChoice::Aggressive, "Aggressive"), (PowerChoice::Custom, "Custom")]);
        });
        if choice == PowerChoice::Custom {
            if self.prefs.dj == crate::djmode::DjSettings::default() {
                g::dim(ui, "Lid and USB, on the charger only");
            } else {
                g::dim(ui, "Your own mix of settings is kept (Preferences > Power).");
            }
        }
        if choice != before {
            set_power(&mut self.prefs.dj, choice);
            self.save_settings(eng);
        }
        let mut upd = self.prefs.update_check;
        g::card(ui, Icon::Refresh, "Updates", "Look for a newer version from time to time. The only thing DECKS does on the internet.", 70.0, |ui| {
            if ui.checkbox(&mut upd, "").changed() {
                self.prefs.update_check = upd;
                self.updater.set_auto(upd);
                self.save_settings(eng);
            }
        });
        g::more(ui, "Mild: no sleep or screen-off, best performance settings, USB power saving off, lid close does nothing, notifications off, warn on battery. Aggressive adds closing other apps (with confirm) and setting processor minimum to 100%. Without a connection the update check just skips.");
    }

    pub(crate) fn fr_heavy(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let n = self.entries.len();
        // analysing the whole library: DEV2's cost window (HV-150) asks, the setting changes only after the yes
        let mut an = self.lib.prefs.analyze_on_import;
        g::card(ui, Icon::Jobs, "Analyse every track on import", &format!("Tempo, key and beat grid. Your library: {n} songs. Off."), 70.0, |ui| {
            if ui.checkbox(&mut an, "").changed() {
                if an {
                    self.lib.import_confirm = Some(crate::browser_logic::ImportConfirm::TurnOn(self.entries.len()));
                } else {
                    self.lib.prefs.analyze_on_import = false;
                    self.save_browser_prefs();
                }
            }
        });
        // library stems: DEV4's warning (HV-146) asks, and only a yes turns it on
        let mut stems = self.prefs.stems_library;
        g::card(ui, Icon::Bars, "Make stems for every track", "Vocals, drums, bass and the rest as separate tracks. Off.", 70.0, |ui| {
            if ui.checkbox(&mut stems, "").changed() {
                if stems {
                    self.ask_stems_library();
                } else {
                    self.prefs.stems_library = false;
                }
            }
        });
        g::more(ui, "Each one can take a long time and a lot of the processor and disk, so DECKS only does them if you ask, and shows what they cost first. A single song can always be prepared with a right-click. They can be turned on or off later in Preferences, where the same cost is shown first.");
    }

    pub(crate) fn fr_summary(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        use crate::ui_guide as g;
        let input = self.summary_input(eng);
        let lines = crate::firstrun::summary_lines(&self.rig.progress, &input);
        let rows = crate::firstrun::summary_cards(&self.rig.progress, &input);
        let mut go: Option<usize> = None;
        for r in &rows {
            let st = self.rig.progress.state(r.step);
            let mark = match st {
                crate::firstrun::State::Done => Icon::Check,
                crate::firstrun::State::Skipped => Icon::Dash,
                crate::firstrun::State::Attention => Icon::Alert,
                crate::firstrun::State::NotDone => Icon::Ring,
            };
            g::card(ui, mark, r.step.title(), &r.text, 80.0, |ui| {
                if g::small(ui, "Change").clicked() {
                    go = Some(r.step.index());
                }
            });
            if st == crate::firstrun::State::Attention {
                g::warn(ui, &format!("{} needs attention.", r.step.title()));
            }
        }
        if let Some(i) = go {
            self.rig.step = i;
        }
        ui.horizontal(|ui| {
            if g::small(ui, "Copy this summary").on_hover_text("Plain text, for a note or for support").clicked() {
                ui.ctx().copy_text(lines.join("\n"));
            }
        });
        ui.add_space(2.0);
        ui.collapsing("Save this set-up as a rig profile", |ui| {
            self.rig_profiles(ui, eng);
        });
    }

    /// The summary's facts, read from what is in force now.
    pub(crate) fn summary_input(&self, eng: &Engine) -> crate::firstrun::SummaryInput {
        let mut controllers: Vec<String> = self.kb.maps.iter().filter(|m| m.is_midi()).map(|m| m.name.clone()).collect();
        // known controllers that are plugged in but have no mapping yet: said as found, not as set up
        let covered = |key: &str| self.kb.maps.iter().any(|m| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if p.to_ascii_lowercase().contains(key)));
        for f in self.rig.found.iter().filter(|f| f.known.kind == crate::rig::Kind::Controller) {
            if f.known.midi_name.is_none() && f.known.usb.is_some() {
                // driven natively over USB (the X1): no MIDI mapping exists or is needed; HV-047 sets each unit up by its serial
                controllers.push(crate::firstrun::controller_native_text(f.known.maker, f.known.name, f.count));
            } else if !f.known.midi_name.is_some_and(covered) {
                controllers.push(crate::firstrun::controller_found_text(f.known.maker, f.known.name, f.count));
            }
        }
        crate::firstrun::SummaryInput {
            music_folders: self.lib.prefs.music_folders.len(),
            songs: self.entries.len(),
            data_folder: crate::library::data_dir().display().to_string(),
            previous_used: self.rig.prev_used.iter().cloned().collect(),
            mix_answer: self.rig.progress.mix,
            card: self.main_device.clone().unwrap_or_default(),
            external: eng.mixing == MixingMode::External,
            buffer: crate::audio::preferred_buffer(),
            power: match power_choice(&self.prefs.dj) {
                PowerChoice::Off => "off".into(),
                PowerChoice::Mild => "Mild".into(),
                PowerChoice::Aggressive => "Aggressive".into(),
                PowerChoice::Custom if self.prefs.dj == crate::djmode::DjSettings::default() => "Custom (lid and USB, on the charger only)".into(),
                PowerChoice::Custom => "Custom (your own settings)".into(),
            },
            controllers,
            analysis_on: self.lib.prefs.analyze_on_import,
            stems_on: self.prefs.stems_library,
            decks: self.rig.progress.decks,
        }
    }

    /// HV-149: the lights of every Generic MIDI mapping with LED (Out) rows: all on for a moment, then off. Returns whether any mapping
    /// has lights. The messages go to each mapping's own output port, never to all ports.
    pub(crate) fn fr_led_test_start(&mut self, time: f64) -> bool {
        let msgs = led_messages(&self.kb.maps, true);
        if msgs.is_empty() {
            return false;
        }
        for (port, m) in msgs {
            self.kb.send_midi(&port, m);
        }
        self.rig.led_off_at = Some(time + 1.5);
        true
    }

    /// Every frame: the test lights go off again after a moment (also when the user left the page).
    pub fn fr_led_tick(&mut self, time: f64) {
        if self.rig.led_off_at.is_some_and(|t| time >= t) {
            self.rig.led_off_at = None;
            for (port, m) in led_messages(&self.kb.maps, false) {
                self.kb.send_midi(&port, m);
            }
        }
    }

    /// The Connect step's extra: a hot-plug device list refresh and the controller light test.
    pub(crate) fn fr_connect_extras(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let time = ui.ctx().input(|i| i.time);
        let any_lights = !led_messages(&self.kb.maps, true).is_empty();
        if any_lights {
            g::card(ui, Icon::Pad, "Controller lights", "Every light of a mapped controller comes on for a moment. Do they?", 330.0, |ui| {
                if g::small(ui, "No").clicked() {
                    self.rig.progress.set(Step::Connect, crate::firstrun::State::Attention);
                    self.message = "Check the controller's USB cable and driver, then press Scan again; its mapping needs an output port for the lights.".into();
                }
                if g::small(ui, "Yes, they came on").clicked() {
                    self.rig.progress.set(Step::Connect, crate::firstrun::State::Done);
                }
                if g::small(ui, "Test the lights").clicked() {
                    self.fr_led_test_start(time);
                }
            });
        } else {
            g::dim(ui, "No mapped controller has lights to test.");
        }
        // devices plugged in or out while this page is open show up by themselves
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// HV-149: "test your controls": every control of every Generic MIDI mapping lights when the controller sends it; the page asks
    /// for Play and one more control to be moved, and says which have not been seen. Nothing is played by this page.
    pub(crate) fn fr_test_controls(&mut self, ui: &mut egui::Ui) {
        crate::ui_guide::section(ui, "Test your controls");
        let time = ui.ctx().input(|i| i.time);
        let mut any_midi = false;
        let mut play_moved = false;
        let mut other_moved = false;
        for (mi, m) in self.kb.maps.iter().enumerate() {
            if !m.is_midi() {
                continue;
            }
            any_midi = true;
            for (ri, a) in m.rows.iter().enumerate() {
                if a.io != crate::keyboard::Io::In || a.midi.is_none() {
                    continue;
                }
                if self.kb.row_seen(mi, ri).is_some_and(|t| time - t < 0.3) {
                    self.rig.moved.insert((mi, ri));
                }
                if self.rig.moved.contains(&(mi, ri)) {
                    if is_play(&format!("{:?}", a.ctl)) {
                        play_moved = true;
                    } else {
                        other_moved = true;
                    }
                }
            }
        }
        if !any_midi {
            ui.label(RichText::new("No controller mapping to test yet. Set one up above, then move the controls here.").color(DIM));
            return;
        }
        crate::ui_guide::dim(ui, "Move controls on your controller: each lights up here when DECKS hears it. Nothing is played.");
        for (mi, m) in self.kb.maps.iter().enumerate() {
            if !m.is_midi() {
                continue;
            }
            ui.label(RichText::new(&m.name).color(DIM));
            ui.horizontal_wrapped(|ui| {
                for (ri, a) in m.rows.iter().enumerate() {
                    if a.io != crate::keyboard::Io::In || a.midi.is_none() {
                        continue;
                    }
                    let now = self.kb.row_seen(mi, ri).is_some_and(|t| time - t < 0.3);
                    let seen = self.rig.moved.contains(&(mi, ri));
                    let col = if now { Color32::from_rgb(0xf0, 0x8c, 0x28) } else if seen { Color32::from_rgb(0x3c, 0x7a, 0x3c) } else { Color32::from_rgb(0x3a, 0x3a, 0x3a) };
                    ui.add(egui::Button::new(RichText::new(a.ctl.name()).small().color(Color32::WHITE)).fill(col).min_size(egui::vec2(56.0, 20.0)));
                }
            });
        }
        let ok = test_controls_done(play_moved, other_moved);
        ui.add_space(4.0);
        if ok {
            ui.label(RichText::new("Play and another control were heard: your controller works.").color(GOOD));
            self.rig.progress.set(Step::Controllers, crate::firstrun::State::Done);
        } else {
            ui.label(RichText::new(format!("Still to hear: {}{}", if play_moved { "" } else { "Play  " }, if other_moved { "" } else { "a fader, knob or another button" })).color(WARN));
        }
        if ui.small_button("Start over").clicked() {
            self.rig.moved.clear();
        }
    }

    /// One tone button: plays the test tone on `pair`, refused while a deck plays.
    fn tone_button(&mut self, ui: &mut egui::Ui, eng: &Engine, label: &str, pair: crate::outputs::Pair) {
        let playing = eng.decks.iter().any(|d| d.playing);
        let wait = crate::testtone::must_wait(playing);
        let r = ui.add_enabled(!wait && pair != crate::outputs::NONE, egui::Button::new(format!("Play test tone: {label}")).min_size(egui::vec2(64.0, crate::ui_guide::TOUCH - 4.0)));
        let r = if wait { r.on_disabled_hover_text("Stop the decks first: the tone would be mixed into the music") } else { r };
        if r.clicked() {
            self.link.send(crate::rt::Cmd::Tone(Some(crate::testtone::Tone::new(pair))));
            crate::health::event("tone", &format!("test tone on {label}"));
        }
    }

    /// The sound cards as Windows lists them, except that the card in use shows the channels it really opened: a driver that is
    /// open (ASIO) cannot be asked again and lists 0 outputs for itself.
    pub(crate) fn cards_known(&self) -> Vec<crate::audio::DevInfo> {
        let open = self.audio_sys.status.lock().map(|s| s.channels).unwrap_or(0);
        with_open_channels(self.dev_infos.clone(), &crate::audio::driver(), self.main_device.as_deref(), open)
    }

    /// What the Mixer and tone buttons should believe about the sound card: the one in use, unless the user has picked another one in
    /// the Sound card step and not yet pressed "Use this sound card" (then None: it says so and links back).
    pub(crate) fn guide_card_outputs(&self) -> Option<u16> {
        let list = self.cards_known();
        let current = list.iter().position(|d| Some(&d.name) == self.main_device.as_ref() && d.host == crate::audio::driver());
        if card_unconfirmed(self.rig.card, current) {
            return None;
        }
        Some(current.map(|i| list[i].outputs).unwrap_or(2))
    }

    /// Shown instead of the cue options and tone buttons while a picked card is not applied.
    pub(crate) fn fr_pick_card_first(&mut self, ui: &mut egui::Ui) {
        crate::ui_guide::warn(ui, "You picked a sound card but have not pressed \"Use this sound card\" yet. Do that first.");
        if crate::ui_guide::small(ui, "Go to Sound card").clicked() {
            self.rig.step = Step::Sound.index();
        }
    }

    /// The sound-card step's tone buttons: one per stereo pair the card has.
    pub(crate) fn fr_card_tones(&mut self, ui: &mut egui::Ui, eng: &Engine) {
        let Some(outs) = self.guide_card_outputs() else {
            crate::ui_guide::dim(ui, "The test tones play on the card in use: press \"Use this sound card\" first.");
            return;
        };
        crate::ui_guide::section(ui, "Hear it");
        crate::ui_guide::outputs_picture(ui, outs, &[]);
        crate::ui_guide::dim(ui, "A quiet tone plays left, then right, on the pair you pick. Turn your speakers or headphones down first.");
        ui.horizontal_wrapped(|ui| {
            for k in 0..(outs / 2).max(1) {
                let pair: crate::outputs::Pair = [Some((2 * k) as u8), Some((2 * k + 1) as u8)];
                self.tone_button(ui, eng, &format!("outputs {}/{}", 2 * k + 1, 2 * k + 2), pair);
            }
        });
    }

    /// The mixer step's tone buttons: the main output, the headphone cue and, with a separate mixer, each deck's pair.
    pub(crate) fn fr_role_tones(&mut self, ui: &mut egui::Ui, eng: &Engine) {
        if self.guide_card_outputs().is_none() || self.main_device.is_none() {
            return;
        }
        crate::ui_guide::section(ui, "Check each output");
        crate::ui_guide::dim(ui, "Main output in your speakers only? Headphone cue in your headphones only? Each button plays a quiet tone there.");
        let o = eng.outputs;
        let outs = self.guide_card_outputs().unwrap_or(2);
        let mut roles: Vec<(crate::outputs::Pair, &'static str)> = vec![(o.master, "Main")];
        roles.push((if eng.routing == crate::engine::Routing::Split { [None, o.master[1]] } else { o.monitor }, "Cue"));
        if eng.mixing == MixingMode::External {
            const DECKS: [&str; 4] = ["Deck 1", "Deck 2", "Deck 3", "Deck 4"];
            roles.extend(o.decks.iter().enumerate().map(|(i, p)| (*p, DECKS[i.min(3)])));
        }
        crate::ui_guide::outputs_picture(ui, outs, &roles);
        ui.horizontal_wrapped(|ui| {
            self.tone_button(ui, eng, "main output", o.master);
            // a split cable carries the cue on the right of the main pair
            let cue = if eng.routing == crate::engine::Routing::Split { [None, o.master[1]] } else { o.monitor };
            self.tone_button(ui, eng, "headphone cue", cue);
            if eng.mixing == MixingMode::External {
                for (i, p) in o.decks.iter().enumerate() {
                    self.tone_button(ui, eng, &format!("deck {}", i + 1), *p);
                }
            }
        });
    }

    /// "Make stems for the whole library" is on.
    pub(crate) fn stems_library_on(&self) -> bool {
        self.prefs.stems_library
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dj_power_mode_is_offered_as_off_mild_or_aggressive_and_starts_off() {
        // HV-237: a fresh install keeps Lid and USB on (charger only): not "Off", and the guide says so in its hint; Off is one click and clears every tick
        let mut d = crate::djmode::DjSettings::default();
        assert_eq!(power_choice(&d), PowerChoice::Custom, "the default is lid and USB only");
        assert_eq!(power_choice(&crate::djmode::DjSettings::none()), PowerChoice::Off);
        set_power(&mut d, PowerChoice::Off);
        assert!(crate::djmode::ALL.iter().all(|f| !d.on(*f)), "Off makes every tick false (saved as explicit 0 lines)");
        assert!(!d.any_on());
        set_power(&mut d, PowerChoice::Mild);
        assert_eq!(power_choice(&d), PowerChoice::Mild);
        set_power(&mut d, PowerChoice::Aggressive);
        assert_eq!(power_choice(&d), PowerChoice::Aggressive);
        set_power(&mut d, PowerChoice::Off);
        assert_eq!(power_choice(&d), PowerChoice::Off);
        // a hand-made mix is recognised and never overwritten by looking at it
        *d.tick_mut(crate::djmode::Feature::NoSleep) = true;
        assert_eq!(power_choice(&d), PowerChoice::Custom);
        set_power(&mut d, PowerChoice::Custom);
        assert_eq!(power_choice(&d), PowerChoice::Custom);
        assert!(d.on(crate::djmode::Feature::NoSleep), "choosing Custom while on a mix keeps the mix");
        // HV-237: Custom from a preset or Off is the default (Lid and USB, charger only)
        set_power(&mut d, PowerChoice::Mild);
        set_power(&mut d, PowerChoice::Custom);
        assert_eq!(d, crate::djmode::DjSettings::default());
        set_power(&mut d, PowerChoice::Off);
        set_power(&mut d, PowerChoice::Custom);
        assert_eq!(d, crate::djmode::DjSettings::default());
    }

    #[test]
    fn the_four_clean_start_cases_get_sensible_defaults() {
        use crate::firstrun::{start_rule, Start};
        // an empty data folder (no settings file, no marker): the walk opens, whatever is plugged in
        assert_eq!(start_rule(false, None), Start::Open);
        // (1) no controller, a laptop card: keyboard and mouse, a split cable or none for the cue, nothing heavy on
        assert_eq!(suggested_mix(2, 0), 1);
        assert_eq!(cue_choices(2)[0].0, crate::engine::Routing::Off, "no headphone cue is the first, safe choice");
        // (2) an unknown MIDI controller on a laptop card: laptop with a controller; the guided set-up is what the page offers
        assert_eq!(suggested_mix(2, 1), 0);
        // (3) an all-in-one controller with its own four-output card: a controller, and the card's second pair is the cue
        assert_eq!(suggested_mix(4, 1), 0);
        assert_eq!(cue_choices(4)[0].0, crate::engine::Routing::Outputs34);
        // (4) a mixer's card with eight outputs: a separate mixer
        assert_eq!(suggested_mix(8, 2), 2);
        // nothing heavy is chosen for the user: power mode starts with the light default (HV-237) and every library job is off
        assert_eq!(power_choice(&crate::djmode::DjSettings::default()), PowerChoice::Custom);
        assert!(!crate::app::Prefs::default().stems_library && !crate::collection::BrowserPrefs::default().analyze_on_import);
        // Traktor present or absent: found by its folder only
        let root = std::env::temp_dir().join(format!("hv149-clean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let r = PrevRoots { documents: root.join("D"), music: root.join("M"), appdata: root.join("A"), localappdata: root.join("L") };
        assert!(!detect_previous(&r).iter().any(|p| p.name == "Traktor" && p.found));
        std::fs::create_dir_all(r.documents.join("Native Instruments").join("Traktor 4.4.1")).unwrap();
        assert!(detect_previous(&r).iter().any(|p| p.name == "Traktor" && p.found));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn other_dj_programs_are_found_by_their_folders_only() {
        let root = std::env::temp_dir().join(format!("hv149-prev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let r = PrevRoots { documents: root.join("Documents"), music: root.join("Music"), appdata: root.join("AppData"), localappdata: root.join("Local") };
        let names = |v: &[Previous]| v.iter().filter(|p| p.found).map(|p| p.name).collect::<Vec<_>>();
        assert!(!detect_previous(&r).iter().any(|p| p.name != "iTunes or Apple Music" && p.found), "a clean account finds nothing");
        std::fs::create_dir_all(r.documents.join("Native Instruments").join("Traktor 4.4.1")).unwrap();
        std::fs::create_dir_all(r.music.join("_Serato_")).unwrap();
        std::fs::create_dir_all(r.localappdata.join("Mixxx")).unwrap();
        let found = names(&detect_previous(&r));
        assert!(found.contains(&"Traktor") && found.contains(&"Serato") && found.contains(&"Mixxx") && !found.contains(&"rekordbox"), "{found:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_light_test_switches_every_led_row_on_and_then_off() {
        use crate::keyboard::{Assign, Io, Mapping};
        use crate::midi::{MidiSrc, SrcKind};
        let mut m = Mapping::generic_midi();
        let led = |n: u8| {
            let mut a = m_row(Io::Out);
            a.midi = Some(MidiSrc { kind: SrcKind::Note, ch: 0, num: n });
            a
        };
        fn m_row(io: Io) -> Assign {
            let mut a = Assign::new(crate::keyboard::Ctl::PlayPause);
            a.io = io;
            a
        }
        m.rows.push(led(10));
        m.rows.push(led(11));
        let mut input = m_row(Io::In);
        input.midi = Some(MidiSrc { kind: SrcKind::Note, ch: 0, num: 12 });
        m.rows.push(input);
        let on = led_messages(&[m.clone()], true);
        let off = led_messages(&[m], false);
        assert_eq!(on.len(), 2, "only the output rows");
        assert_eq!(on[0].1, 0x90 | (10 << 8) | (127 << 16));
        assert_eq!(off[1].1, 0x90 | (11 << 8));
        assert!(led_messages(&[], true).is_empty());
    }

    #[test]
    fn a_two_output_card_offers_none_a_split_cable_or_another_card_for_the_cue() {
        use crate::engine::Routing;
        let two = cue_choices(2);
        assert_eq!(two.iter().map(|c| c.0).collect::<Vec<_>>(), vec![Routing::Off, Routing::Split, Routing::Device]);
        assert!(two[1].1.contains("split cable") && two[1].1.contains("left") && two[1].1.contains("right"));
        assert_eq!(cue_choices(4).len(), 1, "a second pair of outputs is the cue");
        assert_eq!(cue_choices(8)[0].0, Routing::Outputs34);
    }

    #[test]
    fn a_picked_card_that_is_not_applied_is_not_the_card_the_mixer_step_describes() {
        let dev = |n: &str, o: u16| crate::audio::DevInfo { host: "ASIO".into(), name: n.into(), outputs: o, rates: vec![], format: String::new(), buffer: None };
        let l = with_open_channels(vec![dev("Xone:DB2 USB ASIO driver", 0), dev("Other", 0)], "ASIO", Some("Xone:DB2 USB ASIO driver"), 8);
        assert_eq!((l[0].outputs, l[1].outputs), (8, 0), "only the card in use gets the open stream's channels");
        let l = with_open_channels(vec![dev("Xone:DB2 USB ASIO driver", 6)], "ASIO", Some("Xone:DB2 USB ASIO driver"), 8);
        assert_eq!(l[0].outputs, 6, "a real count is never replaced");
        assert!(!card_unconfirmed(None, Some(0)), "nothing picked: the card in use");
        assert!(!card_unconfirmed(Some(1), Some(1)), "the pick is the card in use");
        assert!(card_unconfirmed(Some(1), Some(0)), "another card picked, not applied");
        assert!(card_unconfirmed(Some(0), None), "a card picked while none is in use");
    }

    #[test]
    fn the_controls_page_wants_play_and_one_more_control() {
        assert!(!test_controls_done(false, false));
        assert!(!test_controls_done(true, false), "Play alone is not enough");
        assert!(!test_controls_done(false, true));
        assert!(test_controls_done(true, true));
        assert!(is_play("PlayPause") && !is_play("Cue") && !is_play("PreviewPlay"));
    }

    #[test]
    fn the_answers_start_from_what_was_found() {
        assert_eq!(suggested_mix(8, 0), 2, "an eight-output card looks like a mixer's");
        assert_eq!(suggested_mix(2, 1), 0, "one controller and a plain card: the laptop with a controller");
        assert_eq!(suggested_mix(2, 0), 1, "nothing found: the keyboard");
        assert_eq!(GEAR_TILES.len(), 5);
        assert_eq!(crate::firstrun::GEAR_NAMES.len(), GEAR_TILES.len(), "a tile and a summary name for every answer");
        assert_eq!(NOT_SURE, GEAR_TILES.len() - 1, "the last answer is the one that stands alone");
    }

    #[test]
    fn sizes_read_plainly_and_the_data_folder_is_checked_without_touching_music() {
        assert_eq!(size_text(5 * 1024 * 1024 * 1024), "5.0 GB");
        assert_eq!(size_text(300 * 1024 * 1024), "300 MB");
        let dir = std::env::temp_dir().join(format!("hv149-write-{}", std::process::id()));
        assert!(can_write_in(&dir));
        assert!(!dir.join(".DECKS-write-test").exists(), "the test file is removed again");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
