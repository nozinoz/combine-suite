//! HV-149: the guided first-run setup. This file is the logic: the steps and their order, what state each one is in, the first-run
//! marker kept in the data folder, and the rule that says when the walk starts by itself. The pages are drawn in ui_rig.rs
//! (the old "Set Up This Rig" guide, whose pages are steps here) and ui_firstrun.rs (the new pages).

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The steps, in the order of the walk (spec 3.1). Welcome and Summary bracket the ten of the user's list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Step {
    Welcome,
    Music,
    Locations,
    Previous,
    Hardware,
    Sound,
    Mixer,
    Fundamentals,
    Connect,
    Controllers,
    HeavyJobs,
    Summary,
}

pub const STEPS: [Step; 12] = [
    Step::Welcome,
    Step::Music,
    Step::Locations,
    Step::Previous,
    Step::Hardware,
    Step::Sound,
    Step::Mixer,
    Step::Fundamentals,
    Step::Connect,
    Step::Controllers,
    Step::HeavyJobs,
    Step::Summary,
];

impl Step {
    pub fn index(self) -> usize {
        STEPS.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn from_index(i: usize) -> Step {
        STEPS[i.min(STEPS.len() - 1)]
    }
    /// The short name on the step strip.
    pub fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome",
            Step::Music => "Music",
            Step::Locations => "Files",
            Step::Previous => "Other DJ software",
            Step::Hardware => "Your gear",
            Step::Sound => "Sound card",
            Step::Mixer => "Mixer",
            Step::Fundamentals => "Settings",
            Step::Connect => "Connect",
            Step::Controllers => "Controllers",
            Step::HeavyJobs => "Library jobs",
            Step::Summary => "Summary",
        }
    }
    /// The key in the first-run file.
    fn key(self) -> &'static str {
        match self {
            Step::Welcome => "welcome",
            Step::Music => "music",
            Step::Locations => "locations",
            Step::Previous => "previous",
            Step::Hardware => "hardware",
            Step::Sound => "sound",
            Step::Mixer => "mixer",
            Step::Fundamentals => "fundamentals",
            Step::Connect => "connect",
            Step::Controllers => "controllers",
            Step::HeavyJobs => "heavyjobs",
            Step::Summary => "summary",
        }
    }
    fn from_key(k: &str) -> Option<Step> {
        STEPS.iter().copied().find(|s| s.key() == k)
    }
}

/// Where a step stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    NotDone,
    Done,
    Skipped,
    /// It was tried and something needs the user (a test failed, a driver is missing).
    Attention,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::NotDone => "notdone",
            State::Done => "done",
            State::Skipped => "skipped",
            State::Attention => "attention",
        }
    }
    fn from_word(w: &str) -> State {
        match w {
            "done" => State::Done,
            "skipped" => State::Skipped,
            "attention" => State::Attention,
            _ => State::NotDone,
        }
    }
    /// What the step strip's tooltip says.
    pub fn word_long(self) -> &'static str {
        match self {
            State::NotDone => "Not done yet",
            State::Done => "Done",
            State::Skipped => "Skipped",
            State::Attention => "Needs attention",
        }
    }
}

/// The marker: has the walk been finished, skipped altogether, or only started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Marker {
    Started,
    Completed,
    SkippedAll,
}

/// Everything the walk remembers, kept in `first-run.txt` in the data folder.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub marker: Option<Marker>,
    pub version: String,
    pub states: BTreeMap<Step, State>,
    /// The answers of the "your gear" step: how the user mixes, whether there is a headphone cue, how many decks to show.
    pub mix: Option<u8>,
    /// HV-164: everything the user ticked in "Your gear", one bit per answer (a set-up often has several). `mix` stays the first of them.
    pub gear: u8,
    pub cue: bool,
    pub decks: u8,
}

impl Progress {
    pub fn gear_has(&self, i: usize) -> bool {
        i < 8 && self.gear & (1 << i) != 0
    }
    /// Ticks or unticks one answer. "I am not sure" (the last answer) stands alone; every other tick takes it off.
    pub fn set_gear(&mut self, i: usize, on: bool, not_sure: usize) {
        if i >= 8 {
            return;
        }
        if on {
            self.gear = if i == not_sure { 1 << i } else { (self.gear & !(1 << not_sure)) | (1 << i) };
        } else {
            self.gear &= !(1 << i);
        }
        self.mix = (0..8).find(|b| self.gear & (1 << b) != 0).map(|b| b as u8);
    }
    pub fn state(&self, s: Step) -> State {
        self.states.get(&s).copied().unwrap_or(State::NotDone)
    }
    pub fn set(&mut self, s: Step, st: State) {
        self.states.insert(s, st);
    }
    /// Steps still to do (not done, not skipped), the Welcome and Summary not counted.
    pub fn left(&self) -> usize {
        STEPS.iter().filter(|s| !matches!(s, Step::Welcome | Step::Summary)).filter(|s| matches!(self.state(**s), State::NotDone | State::Attention)).count()
    }

    pub fn to_text(&self) -> String {
        let mut t = String::new();
        t.push_str(&format!("marker={}\n", match self.marker {
            None => "none",
            Some(Marker::Started) => "started",
            Some(Marker::Completed) => "completed",
            Some(Marker::SkippedAll) => "skipped",
        }));
        t.push_str(&format!("version={}\n", self.version));
        for (s, st) in &self.states {
            t.push_str(&format!("step.{}={}\n", s.key(), st.word()));
        }
        if let Some(m) = self.mix {
            t.push_str(&format!("mix={m}\n"));
        }
        if self.gear != 0 {
            t.push_str(&format!("gear={}\n", self.gear));
        }
        t.push_str(&format!("cue={}\n", self.cue as u8));
        t.push_str(&format!("decks={}\n", self.decks));
        t
    }

    pub fn from_text(text: &str) -> Progress {
        let mut p = Progress { decks: 2, cue: true, ..Progress::default() };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "marker" => {
                    p.marker = match v.trim() {
                        "started" => Some(Marker::Started),
                        "completed" => Some(Marker::Completed),
                        "skipped" => Some(Marker::SkippedAll),
                        _ => None,
                    }
                }
                "version" => p.version = v.trim().to_string(),
                "mix" => p.mix = v.trim().parse().ok(),
                "gear" => p.gear = v.trim().parse().unwrap_or(0),
                "cue" => p.cue = v.trim() == "1",
                "decks" => p.decks = v.trim().parse().ok().filter(|d| [2u8, 4].contains(d)).unwrap_or(2),
                k => {
                    if let Some(step) = k.strip_prefix("step.").and_then(Step::from_key) {
                        p.states.insert(step, State::from_word(v.trim()));
                    }
                }
            }
        }
        // a file from before the gear ticks held one answer: it is the one tick
        if p.gear == 0 {
            if let Some(m) = p.mix.filter(|m| *m < 8) {
                p.gear = 1 << m;
            }
        }
        p
    }
}

const FILE: &str = "first-run.txt";

fn path() -> PathBuf {
    crate::library::data_file(FILE)
}

/// The saved progress (None when the walk has never been opened).
pub fn load() -> Option<Progress> {
    std::fs::read_to_string(path()).ok().map(|t| Progress::from_text(&t))
}

pub fn save(p: &Progress) {
    let _ = crate::safe_write::write_atomic(&path(), p.to_text().as_bytes(), false);
}

/// What happens at start (spec 3.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    /// The walk opens by itself, at the Welcome.
    Open,
    /// A walk closed half-way: a small non-blocking reminder, no window.
    Remind(usize),
    /// Nothing.
    Nothing,
}

/// The trigger rule. `settings_exist`: the settings file was there at start (a returning user, an upgrade); `marker`: the saved
/// progress's marker. The walk opens by itself only for a new user: no settings file and no marker. A user with settings never
/// sees it unless they open it from Help. A walk that was started and closed half-way is only reminded of.
pub fn start_rule(settings_exist: bool, progress: Option<&Progress>) -> Start {
    match progress.and_then(|p| p.marker) {
        Some(Marker::Completed) | Some(Marker::SkippedAll) => Start::Nothing,
        Some(Marker::Started) => {
            let left = progress.map_or(0, |p| p.left());
            if left > 0 { Start::Remind(left) } else { Start::Nothing }
        }
        None if settings_exist => Start::Nothing,
        None => Start::Open,
    }
}

/// "1 music folder", "2 music folders", and `none` when there are none ("no music folders yet").
pub fn count_text(n: usize, one: &str, many: &str, none: &str) -> String {
    match n {
        0 => none.to_string(),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// The steps in a state, in the walk's order (the Welcome and Summary left out).
pub fn steps_in(p: &Progress, st: State) -> Vec<Step> {
    STEPS.iter().copied().filter(|s| !matches!(s, Step::Welcome | Step::Summary)).filter(|s| p.state(*s) == st).collect()
}

/// A plugged-in known controller that has no mapping yet, for the Summary (it is found, not set up).
pub fn controller_found_text(maker: &str, name: &str, count: usize) -> String {
    format!("{maker} {name}{} found, not set up yet: use its ready-made mapping or Guided set-up in the Controllers step", if count > 1 { format!(" x{count}") } else { String::new() })
}

/// A plugged-in controller that Harvesta drives natively over USB (the Kontrol X1 MK1: no MIDI mapping, HV-047 gives
/// each unit its decks by its serial), for the Summary: it IS set up.
pub fn controller_native_text(maker: &str, name: &str, count: usize) -> String {
    format!("{maker} {name}{} (driven directly over USB, set up by itself)", if count > 1 { format!(" x{count}") } else { String::new() })
}

/// What the summary page reports: the settings as they are SAVED now, not what the user clicked.
#[derive(Clone, Debug, Default)]
pub struct SummaryInput {
    pub music_folders: usize,
    pub songs: usize,
    pub data_folder: String,
    pub previous_used: Vec<String>,
    pub mix_answer: Option<u8>,
    /// The sound card in use (empty: none chosen).
    pub card: String,
    pub external: bool,
    pub buffer: u32,
    pub power: String,
    pub controllers: Vec<String>,
    pub analysis_on: bool,
    pub stems_on: bool,
    pub decks: u8,
}

/// The summary, one plain line each (also what "Copy this summary" puts on the clipboard).
pub fn summary_lines(p: &Progress, i: &SummaryInput) -> Vec<String> {
    let mut v = Vec::new();
    v.push(format!("Music: {}, {} in the library.", count_text(i.music_folders, "folder", "folders", "no folders yet"), count_text(i.songs, "song", "songs", "no songs yet")));
    v.push(format!("Harvesta's own files: {}", i.data_folder));
    v.push(if i.previous_used.is_empty() { "Other DJ software: none brought in.".to_string() } else { format!("Other DJ software: {}.", i.previous_used.join(", ")) });
    v.push(format!("Mixing: {}. Sound buffer: {}. Decks shown: {}.", if i.external { "with a separate mixer" } else { "on the laptop" }, if i.buffer == 0 { "not set".to_string() } else { format!("{} frames", i.buffer) }, i.decks));
    v.push(format!("DJ power mode: {}.", i.power));
    v.push(if i.controllers.is_empty() { "Controllers: none set up (mouse and keyboard).".to_string() } else { format!("Controllers: {}.", i.controllers.join(", ")) });
    v.push(format!("Library jobs: analysis {}, stems {}.", if i.analysis_on { "ON" } else { "off" }, if i.stems_on { "ON" } else { "off" }));
    for st in steps_in(p, State::Skipped) {
        v.push(format!("Skipped: {}.", st.title()));
    }
    for st in steps_in(p, State::Attention) {
        v.push(format!("Needs attention: {}.", st.title()));
    }
    let left = steps_in(p, State::NotDone);
    if !left.is_empty() {
        v.push(format!("Not done yet: {}.", left.iter().map(|s| s.title()).collect::<Vec<_>>().join(", ")));
    }
    v
}

/// What a ticked answer of "Your gear" is called in the summary (hardware-agnostic).
pub const GEAR_NAMES: [&str; 5] = ["a controller", "keyboard and mouse only", "a separate DJ mixer", "an all-in-one controller", "not sure yet"];

/// One card of the summary page: the step it belongs to and one plain line.
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryCard {
    pub step: Step,
    pub text: String,
}

/// The summary as cards, one per step of the walk (the Welcome and Summary left out), each with the line of what is set.
pub fn summary_cards(p: &Progress, i: &SummaryInput) -> Vec<SummaryCard> {
    let c = |step: Step, text: String| SummaryCard { step, text };
    let gear: Vec<&str> = (0..GEAR_NAMES.len()).filter(|b| p.gear_has(*b)).map(|b| GEAR_NAMES[b]).collect();
    vec![
        c(Step::Music, format!("{}, {} in the library.", count_text(i.music_folders, "folder", "folders", "no folders yet"), count_text(i.songs, "song", "songs", "no songs yet"))),
        c(Step::Locations, i.data_folder.clone()),
        c(Step::Previous, if i.previous_used.is_empty() { "None brought in.".to_string() } else { format!("{}.", i.previous_used.join(", ")) }),
        c(Step::Hardware, format!("{}. Decks shown: {}.", if gear.is_empty() { "Nothing ticked".to_string() } else { gear.join(", ") }, i.decks)),
        c(Step::Sound, if i.card.is_empty() { "No sound card chosen here: the one in use stays.".to_string() } else { i.card.clone() }),
        c(Step::Mixer, format!("Mixing {}.", if i.external { "with a separate mixer" } else { "on the laptop" })),
        c(Step::Fundamentals, format!("Sound buffer: {}. DJ power mode: {}.", if i.buffer == 0 { "not set".to_string() } else { format!("{} frames", i.buffer) }, i.power)),
        c(Step::Connect, "The pre-gig check can be run from here at any time.".to_string()),
        c(Step::Controllers, if i.controllers.is_empty() { "None set up: mouse and keyboard.".to_string() } else { format!("{}.", i.controllers.join(", ")) }),
        c(Step::HeavyJobs, format!("Analysis {}, stems {}.", if i.analysis_on { "ON" } else { "off" }, if i.stems_on { "ON" } else { "off" })),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(marker: Option<Marker>, done: &[Step]) -> Progress {
        let mut p = Progress { marker, decks: 2, cue: true, ..Progress::default() };
        for s in done {
            p.set(*s, State::Done);
        }
        p
    }

    #[test]
    fn the_walk_starts_by_itself_only_for_a_new_user() {
        // a new user: no settings file, no marker
        assert_eq!(start_rule(false, None), Start::Open);
        // a returning user or an upgrade: the settings are there, the walk never comes by itself
        assert_eq!(start_rule(true, None), Start::Nothing);
        // finished, or "skip all": never again by itself, settings or not
        assert_eq!(start_rule(false, Some(&with(Some(Marker::Completed), &[]))), Start::Nothing);
        assert_eq!(start_rule(true, Some(&with(Some(Marker::SkippedAll), &[]))), Start::Nothing);
        // closed half-way: a reminder with the steps that are left, not a window
        assert_eq!(start_rule(true, Some(&with(Some(Marker::Started), &[Step::Music]))), Start::Remind(9));
        // closed half-way with every step handled: nothing to remind of
        let all: Vec<Step> = STEPS.to_vec();
        assert_eq!(start_rule(true, Some(&with(Some(Marker::Started), &all))), Start::Nothing);
        // the user's rig (the DB2's set-up runs first, settings may not exist yet): still the walk, so its summary is the same
        assert_eq!(start_rule(false, None), Start::Open);
    }

    #[test]
    fn a_found_controller_without_a_mapping_is_not_called_set_up() {
        let t = controller_found_text("Native Instruments", "Traktor Kontrol X1 MK1", 2);
        assert!(t.contains("x2") && t.contains("found, not set up yet"), "{t}");
        assert!(!controller_found_text("A", "B", 1).contains("x1"));
    }

    #[test]
    fn a_native_x1_is_reported_as_set_up_not_as_missing_a_mapping() {
        let t = controller_native_text("Native Instruments", "Traktor Kontrol X1 MK1", 2);
        assert!(t.contains("x2") && t.contains("set up by itself") && !t.contains("not set up"), "{t}");
    }

    #[test]
    fn the_summary_reports_the_saved_settings_and_what_was_left() {
        let mut p = with(Some(Marker::Started), &[Step::Music, Step::Sound]);
        p.set(Step::Previous, State::Skipped);
        p.set(Step::Connect, State::Attention);
        let i = SummaryInput { music_folders: 2, songs: 1500, data_folder: "D:/data".into(), previous_used: vec!["Traktor".into()], external: true, buffer: 256, power: "off".into(), controllers: vec!["Pad Controller".into()], analysis_on: false, stems_on: false, decks: 4, ..Default::default() };
        let t = summary_lines(&p, &i).join("
");
        for want in ["2 folders, 1500 songs", "Traktor", "with a separate mixer", "256 frames", "Decks shown: 4", "DJ power mode: off", "Pad Controller", "analysis off, stems off", "Skipped: Other DJ software", "Needs attention: Connect", "Not done yet: Files, Your gear, Mixer"] {
            assert!(t.contains(want), "{want}: {t}");
        }
        // nothing about hardware models, and nothing done is listed as left
        assert!(!t.contains("Done"), "{t}");
        let none = summary_lines(&with(None, &[]), &SummaryInput::default()).join("
");
        assert!(none.contains("none brought in") && none.contains("mouse and keyboard"));
        assert!(none.contains("no folders yet") && none.contains("Sound buffer: not set"), "{none}");
        assert_eq!(count_text(1, "music folder", "music folders", "no music folders yet"), "1 music folder");
        assert_eq!(count_text(2, "sound card", "sound cards", "no sound card"), "2 sound cards");
    }

    #[test]
    fn the_summary_is_a_card_per_step_with_the_ticked_gear() {
        let mut p = with(Some(Marker::Started), &[Step::Music]);
        p.set_gear(0, true, 4);
        p.set_gear(2, true, 4);
        let i = SummaryInput { music_folders: 1, songs: 10, data_folder: "D:/data".into(), external: true, buffer: 0, power: "off".into(), decks: 4, card: "A Card".into(), ..Default::default() };
        let cards = summary_cards(&p, &i);
        assert_eq!(cards.len(), 10, "ten steps between Welcome and Summary");
        assert!(cards.iter().all(|c| !matches!(c.step, Step::Welcome | Step::Summary)));
        let t: Vec<&str> = cards.iter().map(|c| c.text.as_str()).collect();
        assert!(t[3].contains("a controller") && t[3].contains("a separate DJ mixer") && t[3].contains("Decks shown: 4"), "{}", t[3]);
        assert!(t[4] == "A Card" && t[5].contains("separate mixer") && t[6].contains("not set"), "{t:?}");
    }

    #[test]
    fn the_progress_is_kept_and_read_back() {
        let mut p = with(Some(Marker::Started), &[Step::Music, Step::Sound]);
        p.set(Step::Previous, State::Skipped);
        p.set(Step::Connect, State::Attention);
        p.mix = Some(3);
        p.cue = false;
        p.decks = 4;
        p.version = "1.0.1".into();
        let back = Progress::from_text(&p.to_text());
        assert_eq!(back.marker, Some(Marker::Started));
        assert_eq!(back.state(Step::Music), State::Done);
        assert_eq!(back.state(Step::Previous), State::Skipped);
        assert_eq!(back.state(Step::Connect), State::Attention);
        assert_eq!(back.state(Step::Mixer), State::NotDone);
        assert_eq!((back.mix, back.cue, back.decks, back.version.as_str()), (Some(3), false, 4, "1.0.1"));
        // a damaged file never breaks the start
        let junk = Progress::from_text("marker=banana\nstep.nothing=done\n\u{0}\u{1}=\ndecks=9\n");
        assert_eq!((junk.marker, junk.decks), (None, 2));
    }

    #[test]
    fn several_pieces_of_gear_can_be_ticked_and_are_kept() {
        let mut p = Progress { decks: 2, ..Default::default() };
        p.set_gear(0, true, 4);
        p.set_gear(2, true, 4);
        assert!(p.gear_has(0) && p.gear_has(2) && !p.gear_has(1), "two ticks stay");
        assert_eq!(p.mix, Some(0), "mix is the first tick");
        let back = Progress::from_text(&p.to_text());
        assert_eq!((back.gear, back.mix), (0b101, Some(0)), "kept in the file");
        // "not sure" stands alone; ticking anything else takes it off
        p.set_gear(4, true, 4);
        assert_eq!(p.gear, 0b10000);
        p.set_gear(1, true, 4);
        assert_eq!(p.gear, 0b00010);
        p.set_gear(1, false, 4);
        assert_eq!((p.gear, p.mix), (0, None), "everything unticked is allowed");
        // a file from before the ticks held one answer
        let old = Progress::from_text("marker=started\nmix=2\n");
        assert!(old.gear_has(2) && !old.gear_has(0));
    }

    #[test]
    fn the_strip_in_the_guide_has_the_steps_titles() {
        let t: Vec<&str> = STEPS.iter().map(|s| s.title()).collect();
        assert_eq!(t, crate::ui_rig::STEPS.to_vec());
    }

    #[test]
    fn the_steps_are_in_the_users_order() {
        let names: Vec<&str> = STEPS.iter().map(|s| s.title()).collect();
        assert_eq!(names.first(), Some(&"Welcome"));
        assert_eq!(names.last(), Some(&"Summary"));
        // music, files, previous tools, gear, sound cards, mixer, settings, connect, controllers, library jobs
        assert_eq!(STEPS[1], Step::Music);
        assert_eq!(STEPS[4], Step::Hardware);
        assert_eq!(STEPS[5], Step::Sound);
        assert_eq!(STEPS[9], Step::Controllers);
        assert_eq!(STEPS[10], Step::HeavyJobs);
        for (i, s) in STEPS.iter().enumerate() {
            assert_eq!(s.index(), i);
        }
    }
}
