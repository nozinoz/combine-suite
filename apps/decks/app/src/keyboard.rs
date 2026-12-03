//! Controller Manager > Generic Keyboard (manual 5422-5765, 5774-6467, 7605-7624): keyboard
//! mappings with an assignment table (Control, I/O, Assignment, Mode, Mapped to, Cond1, Cond2,
//! Comment), button modes Toggle / Hold / Direct, modifiers M1-M8 with conditions, Learn, and a
//! mapping file for Import / Export. This file holds the mapping logic; the app carries out the
//! controls (ui_controller.rs).

use eframe::egui::Key;

use crate::midi::{EncMode, MidiSrc, Port};

/// How a control reacts to a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// On / off state (Play, Sync, SNAP ...).
    State,
    /// Held while the key is held (CUE, hotcues, tempo bend ...).
    Momentary,
    /// Does something once when pressed (Load, beat jump ...).
    Trigger,
    /// Modifier #1-#8.
    Modifier,
    /// A knob, fader or encoder target (HV-010): set to a value or moved by steps.
    Continuous,
}

/// Assignable controls (In), named after the manual's lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Ctl {
    PlayPause,
    Cue,
    Cup,
    Sync,
    SetMaster,
    KeyLock,
    KeyLockPreserve,
    Flux,
    Reverse,
    LoadSelected,
    LoadNext,
    Unload,
    TempoBendDown,
    TempoBendUp,
    TempoDown,
    TempoUp,
    LoopActive,
    LoopSet,
    LoopHalve,
    LoopDouble,
    LoopIn,
    LoopOut,
    BeatJumpBack,
    BeatJumpFwd,
    Hotcue(u8),
    PrevCue,
    NextCue,
    StoreCue,
    SemitoneDown,
    SemitoneUp,
    /// HV-136: the dark-booth display mode on / off.
    DarkBooth,
    /// HV-136: while held, the cheat sheet of the keys and the controller is shown.
    CheatSheet,
    /// HV-168: Cue stab on a synced deck: on = Glide, off = Performative.
    CueStabGlide,
    /// HV-129: shift the key to fit the playing deck.
    KeyMatch,
    VolumeDown,
    VolumeUp,
    MonitorCue,
    KillHigh,
    KillMid,
    KillMidLow,
    KillLow,
    FxUnitOn(u8),
    MixerFxOn,
    XfAssignLeft,
    XfAssignRight,
    XfaderLeft,
    XfaderRight,
    XfaderCentre,
    AutoXfadeLeft,
    AutoXfadeRight,
    LimiterOn,
    Snap,
    Quant,
    Cruise,
    Tooltips,
    ShowValues,
    /// Global > Send Monitor State: sends every Out row's state to its controller again.
    SendMonitorState,
    Fullscreen,
    OnlyBrowser,
    AutoMaster,
    ClockMaster,
    ClockTap,
    ClockTick,
    ClockBendDown,
    ClockBendUp,
    ClockTempoDown,
    ClockTempoUp,
    RecRecord,
    RecCut,
    LoopRecRecord,
    LoopRecPlay,
    LoopRecDelete,
    LoopRecUndo,
    /// The Loop Recorder's LOOP GAIN dial, -18..+18 dB (0.5 = unity).
    LoopRecGain,
    ListUp,
    ListDown,
    PreviewPlay,
    /// The other browser actions (HV-054).
    Browser(Br),
    /// Favorites > Favorite 1-12 (0-11).
    Favorite(u8),
    /// Cue > Delete Hotcue 1-8 (0-7).
    DeleteHotcue(u8),
    /// Cue > Move current Hotcue BWD / FWD (HV-020): nudges the selected cue point by the MOVE
    /// page's size, as the CUE page's Move Cue buttons (manual 2568-2575).
    MoveCueBwd,
    MoveCueFwd,
    /// The GRID page's functions (HV-020), as Traktor's Controller Manager lists them.
    Grid(Gr),
    /// FX unit controls: the unit is the row's Assignment (FX Unit 1-4).
    FxOn,
    FxDryWetDown,
    FxDryWetUp,
    /// Knob 1-3 (0-2): Group mode the slot's amount, Single mode the effect's knob.
    FxKnobDown(u8),
    FxKnobUp(u8),
    /// Button 1-3: Group mode the slot on/off, Single mode the effect's button.
    FxButton(u8),
    /// Effect Selector of slot 1-3 (Single mode: the effect): the next / previous effect of the
    /// FX Pre-Selection.
    FxSelectNext(u8),
    FxSelectPrev(u8),
    /// Pattern Player (rc.41) of the row's FX unit: Play / Stop and Ducking (switches), Sample
    /// Next / Previous (one-shots); their knobs are PpVolume .. PpDecay below.
    PpPlay,
    PpDucking,
    PpSampleNext,
    PpSamplePrev,
    // ---- knobs, faders and encoders (HV-010): values 0..1 (Direct), steps (encoders, Inc / Dec)
    Volume,
    Gain,
    EqHigh,
    EqMid,
    EqMidLow,
    EqLow,
    Filter,
    Pan,
    /// The tempo fader: 0 = -range, 0.5 = 0 %, 1 = +range.
    Tempo,
    /// The playhead: 0 = start, 1 = end.
    Seek,
    /// The loop size selector (steps: halve / double).
    LoopSize,
    /// Grid > BPM Adjust (HV-020): the grid tempo of the current zone, a step being the GRID
    /// page's BPM Decrease / Increase; a fader moves it a step per `STEP` of its travel.
    BpmAdjust,
    FxDryWet,
    FxKnob(u8),
    /// Effect 1-3 Selector (0-2): a direct pick from the FX Pre-Selection, 0 = its first effect, 1 = its
    /// last (Group mode the slot's effect, Single mode the unit's effect).
    FxEffect(u8),
    /// Pattern Player knobs: Volume, the Pattern selector (0 = the first pattern, 1 = the last;
    /// steps: one pattern), Pitch (0.5 = as recorded), Decay.
    PpVolume,
    PpPattern,
    PpPitch,
    PpDecay,
    /// The crossfader: 0 = left, 1 = right.
    Crossfader,
    MasterVolume,
    MonitorMix,
    MonitorVolume,
    /// The track list's selection (steps: rows).
    ListSelect,
    /// The Browser Tree's selection (steps: items).
    TreeSelect,
    /// Out-only readouts (no input): Deck > Is In Active Loop, Deck Is Loaded, Deck Pre-Fader Level (L+R),
    /// Master Out Level (L+R).
    LoopInside,
    DeckLoaded,
    DeckLevel,
    MasterLevel,
    Modifier(u8),
    /// HV-081 step 5, a stem deck's stems 1-4 (0-3: drums, bass, other, vocals), as Traktor's
    /// Deck Common > Submix slot commands: Mute On, Filter On, FX On (switches) and Volume, Filter,
    /// FX Amount (knobs).
    StemMute(u8),
    StemFilterOn(u8),
    StemFxOn(u8),
    StemVolume(u8),
    StemFilter(u8),
    StemFxAmount(u8),
    /// The deck's flavour (Traktor's Deck Flavor Selector, Track or Stem Deck): on = Stem Deck,
    /// a deck with prepared stems plays them; off = Track Deck, it plays the song.
    StemDeck,
    /// HV-083 / HV-091: a controller's jog wheel. Jog Turn (an encoder): with the wheel touched
    /// (and Scratch Mode on) it moves the record like a hand on vinyl; untouched it nudges the
    /// tempo while it turns. Jog Touch: the hand on the platter. Scratch Mode On: whether a touch
    /// scratches (on, the default) or the wheel only nudges.
    JogTurn,
    JogTouch,
    JogScratch,
}

/// Browser actions (HV-054): the track menu, the tree menus, the search field and the tree, as
/// commands. Each does what its menu item does (destructive ones open the same question first).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Br {
    PageUp,
    PageDown,
    Top,
    Bottom,
    All,
    ExtendUp,
    ExtendDown,
    Edit,
    Analyze,
    Relocate,
    /// In a playlist: Delete from Playlist; elsewhere Delete from Collection (its dialog).
    Delete,
    DeleteFromCollection,
    DeleteFromPlaylist,
    ResetPlayed,
    LockOn,
    LockOff,
    ShowInExplorer,
    SearchInPlaylists,
    CheckConsistency,
    AppendPrep,
    AddNextPrep,
    ImportToCollection,
    RestoreAutoGain,
    PreviewLoad,
    Export,
    SaveWebpage,
    TreeUp,
    TreeDown,
    Expand,
    Collapse,
    ExpandCollapse,
    CreatePlaylist,
    CreateFolder,
    CreateSmartlist,
    DeletePlaylist,
    RenamePlaylist,
    DuplicatePlaylist,
    ClearPlaylist,
    Consolidate,
    RemoveDuplicates,
    SetPrep,
    SaveCollection,
    ImportMusicFolders,
    ShowCollection,
    ShowPlaylists,
    ShowExplorer,
    ShowHistory,
    ShowPrep,
    /// List > Search: the cursor goes to the search field.
    Search,
    SearchCollection,
    ClearSearch,
}

/// The deck's grid functions (HV-020): the Track Deck's "Grid >" controls (manual 6445-6467),
/// each doing what the GRID page's button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Gr {
    SetMarker,
    DeleteMarker,
    MoveMarkerBwd,
    MoveMarkerFwd,
    BpmDouble,
    BpmHalf,
    /// HV-069: BPM x2/3, Move Grid Left / Right and Set Downbeat have no Traktor command; they do
    /// what the GRID page's buttons do.
    BpmTwoThirds,
    MoveGridLeft,
    MoveGridRight,
    SetDownbeat,
    ResetBpm,
    Tap,
    /// Grid > BPM Lock On: the Analysis Lock.
    Lock,
    /// Grid > Tick On: the deck's Beat Tick.
    Tick,
}

pub const GR_ALL: [Gr; 14] = {
    use Gr::*;
    [SetMarker, DeleteMarker, MoveMarkerBwd, MoveMarkerFwd, BpmDouble, BpmHalf, BpmTwoThirds, MoveGridLeft, MoveGridRight, SetDownbeat, ResetBpm, Tap, Lock, Tick]
};

impl Gr {
    pub fn name(self) -> &'static str {
        use Gr::*;
        match self {
            SetMarker => "Grid > Set Grid Marker",
            DeleteMarker => "Grid > Delete Grid Marker",
            MoveMarkerBwd => "Grid > Move Grid Marker BWD",
            MoveMarkerFwd => "Grid > Move Grid Marker FWD",
            BpmDouble => "Grid > BPM x2",
            BpmHalf => "Grid > BPM /2",
            BpmTwoThirds => "Grid > BPM x2/3",
            MoveGridLeft => "Grid > Move Grid Left",
            MoveGridRight => "Grid > Move Grid Right",
            SetDownbeat => "Grid > Set Downbeat",
            ResetBpm => "Grid > Reset BPM",
            Tap => "Grid > Beat Tap",
            Lock => "Grid > BPM Lock On",
            Tick => "Grid > Tick On",
        }
    }
    /// An on / off state (lights an Out row), not a one-shot.
    pub fn is_state(self) -> bool {
        matches!(self, Gr::Lock | Gr::Tick)
    }
}

pub const BR_ALL: [Br; 51] = {
    use Br::*;
    [
        PageUp, PageDown, Top, Bottom, All, ExtendUp, ExtendDown, Edit, Analyze, Relocate, Delete, DeleteFromCollection, DeleteFromPlaylist, ResetPlayed, LockOn, LockOff,
        ShowInExplorer, SearchInPlaylists, CheckConsistency, AppendPrep, AddNextPrep, ImportToCollection, RestoreAutoGain, PreviewLoad, Export, SaveWebpage, TreeUp, TreeDown,
        Expand, Collapse, ExpandCollapse, CreatePlaylist, CreateFolder, CreateSmartlist, DeletePlaylist, RenamePlaylist, DuplicatePlaylist, ClearPlaylist, Consolidate,
        RemoveDuplicates, SetPrep, SaveCollection, ImportMusicFolders, ShowCollection, ShowPlaylists, ShowExplorer, ShowHistory, ShowPrep, Search, SearchCollection, ClearSearch,
    ]
};

impl Br {
    pub fn name(self) -> &'static str {
        use Br::*;
        match self {
            PageUp => "List > Select Page Up",
            PageDown => "List > Select Page Down",
            Top => "List > Select Top",
            Bottom => "List > Select Bottom",
            All => "List > Select All",
            ExtendUp => "List > Select Extend Up",
            ExtendDown => "List > Select Extend Down",
            Edit => "List > Edit",
            Analyze => "List > Analyze",
            Relocate => "List > Relocate",
            Delete => "List > Delete",
            DeleteFromCollection => "List > Delete from Collection",
            DeleteFromPlaylist => "List > Delete from Playlist",
            ResetPlayed => "List > Reset Played-State",
            LockOn => "List > Enable Analysis Lock",
            LockOff => "List > Disable Analysis Lock",
            ShowInExplorer => "List > Show Track In Explorer",
            SearchInPlaylists => "List > Search in Playlists",
            CheckConsistency => "List > Check Consistency",
            AppendPrep => "List > Append to Preparation List",
            AddNextPrep => "List > Add as Next to Preparation List",
            ImportToCollection => "List > Import to Collection",
            RestoreAutoGain => "List > Restore AutoGain",
            PreviewLoad => "Preview Player > Load Selected",
            Export => "List > Export",
            SaveWebpage => "List > Save as Webpage",
            TreeUp => "Tree > Select Up",
            TreeDown => "Tree > Select Down",
            Expand => "Tree > Expand",
            Collapse => "Tree > Collapse",
            ExpandCollapse => "Tree > Expand/Collapse",
            CreatePlaylist => "Tree > Create Playlist",
            CreateFolder => "Tree > Create Folder",
            CreateSmartlist => "Tree > Create Smartlist",
            DeletePlaylist => "Tree > Delete Playlist",
            RenamePlaylist => "Tree > Rename Playlist",
            DuplicatePlaylist => "Tree > Duplicate Playlist",
            ClearPlaylist => "Tree > Clear Playlist",
            Consolidate => "Tree > Consolidate Playlist",
            RemoveDuplicates => "Tree > Remove Duplicates from Playlist",
            SetPrep => "Tree > Select as Preparation List",
            SaveCollection => "Tree > Save Collection",
            ImportMusicFolders => "Tree > Import Music Folders",
            ShowCollection => "Tree > Show Track Collection",
            ShowPlaylists => "Tree > Show Playlists",
            ShowExplorer => "Tree > Show Explorer",
            ShowHistory => "Tree > Show History",
            ShowPrep => "Tree > Show Preparation List",
            Search => "List > Search",
            SearchCollection => "Search > Search the Track Collection",
            ClearSearch => "Search > Clear the search",
        }
    }
}

/// Every control, in the Add In... menu's order.
pub fn all() -> Vec<Ctl> {
    use Ctl::*;
    let mut v = vec![
        PlayPause, Cue, Cup, Sync, SetMaster, KeyLock, KeyLockPreserve, Flux, Reverse, LoadSelected, LoadNext, Unload, TempoBendDown, TempoBendUp, TempoDown, TempoUp,
        LoopActive, LoopSet, LoopHalve, LoopDouble, LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd,
    ];
    v.extend((0..8).map(Hotcue));
    v.extend((0..8).map(DeleteHotcue));
    v.extend([MoveCueBwd, MoveCueFwd]);
    v.extend(GR_ALL.iter().map(|&g| Grid(g)));
    v.extend([PrevCue, NextCue, StoreCue, SemitoneDown, SemitoneUp, KeyMatch, VolumeDown, VolumeUp, MonitorCue, KillHigh, KillMid, KillMidLow, KillLow]);
    v.extend((0..4).map(FxUnitOn));
    v.extend([MixerFxOn, XfAssignLeft, XfAssignRight, XfaderLeft, XfaderRight, XfaderCentre, AutoXfadeLeft, AutoXfadeRight, LimiterOn]);
    v.extend([FxOn, FxDryWetDown, FxDryWetUp]);
    v.extend((0..3).flat_map(|i| [FxKnobDown(i), FxKnobUp(i)]));
    v.extend((0..3).map(FxButton));
    v.extend((0..3).flat_map(|i| [FxSelectNext(i), FxSelectPrev(i)]));
    v.extend([PpPlay, PpDucking, PpSampleNext, PpSamplePrev]);
    v.extend([Snap, Quant, CueStabGlide, DarkBooth, CheatSheet, Cruise, Tooltips, ShowValues, Fullscreen, OnlyBrowser, SendMonitorState]);
    v.extend([AutoMaster, ClockMaster, ClockTap, ClockTick, ClockBendDown, ClockBendUp, ClockTempoDown, ClockTempoUp]);
    v.extend([RecRecord, RecCut, LoopRecRecord, LoopRecPlay, LoopRecDelete, LoopRecUndo, LoopRecGain]);
    v.extend([ListUp, ListDown, PreviewPlay]);
    v.extend(BR_ALL.iter().map(|&b| Browser(b)));
    v.extend((0..crate::collection::FAV_SLOTS as u8).map(Favorite));
    v.extend([Volume, Gain, EqHigh, EqMid, EqMidLow, EqLow, Filter, Pan, Tempo, Seek, LoopSize, BpmAdjust, FxDryWet]);
    v.extend((0..3).map(FxKnob));
    v.extend((0..3).map(FxEffect));
    v.extend([PpVolume, PpPattern, PpPitch, PpDecay]);
    v.extend([Crossfader, MasterVolume, MonitorMix, MonitorVolume, ListSelect, TreeSelect]);
    v.extend([LoopInside, DeckLoaded, DeckLevel, MasterLevel]);
    v.extend((0..8).map(Modifier));
    v.push(StemDeck);
    v.extend([JogTurn, JogTouch, JogScratch]);
    for f in [StemMute, StemFilterOn, StemFxOn, StemVolume, StemFilter, StemFxAmount] {
        v.extend((0..4).map(f));
    }
    v
}

impl Ctl {
    /// Name, category of the Add In... menu, deck control, kind.
    pub fn info(self) -> (String, &'static str, bool, Kind) {
        use Kind::*;
        let s = |n: &str| n.to_string();
        let (name, cat, deck, kind) = match self {
            Ctl::PlayPause => (s("Play/Pause"), "Track Deck", true, State),
            Ctl::Cue => (s("Cue"), "Track Deck", true, Momentary),
            Ctl::Cup => (s("CUP (Cue Play)"), "Track Deck", true, Momentary),
            Ctl::Sync => (s("Sync On"), "Track Deck", true, State),
            Ctl::SetMaster => (s("Set as Tempo Master"), "Track Deck", true, Trigger),
            Ctl::KeyLock => (s("Keylock On"), "Track Deck", true, State),
            Ctl::KeyLockPreserve => (s("Keylock On (Preserve Pitch)"), "Track Deck", true, Trigger),
            Ctl::Flux => (s("Flux Mode On"), "Track Deck", true, State),
            Ctl::Reverse => (s("Reverse"), "Track Deck", true, Momentary),
            Ctl::LoadSelected => (s("Load Selected"), "Track Deck", true, Trigger),
            Ctl::LoadNext => (s("Load Next"), "Track Deck", true, Trigger),
            Ctl::Unload => (s("Unload"), "Track Deck", true, Trigger),
            Ctl::TempoBendDown => (s("Tempo Bend Down"), "Track Deck", true, Momentary),
            Ctl::TempoBendUp => (s("Tempo Bend Up"), "Track Deck", true, Momentary),
            Ctl::TempoDown => (s("Tempo Adjust Down"), "Track Deck", true, Trigger),
            Ctl::TempoUp => (s("Tempo Adjust Up"), "Track Deck", true, Trigger),
            Ctl::LoopActive => (s("Loop > Loop Active On"), "Track Deck", true, State),
            Ctl::LoopSet => (s("Loop > Loop Set"), "Track Deck", true, Trigger),
            Ctl::LoopHalve => (s("Loop > Loop Size /2"), "Track Deck", true, Trigger),
            Ctl::LoopDouble => (s("Loop > Loop Size x2"), "Track Deck", true, Trigger),
            Ctl::LoopIn => (s("Loop > Loop In/Set Cue"), "Track Deck", true, Trigger),
            Ctl::LoopOut => (s("Loop > Loop Out"), "Track Deck", true, Trigger),
            Ctl::BeatJumpBack => (s("Move > Beatjump Backward"), "Track Deck", true, Trigger),
            Ctl::BeatJumpFwd => (s("Move > Beatjump Forward"), "Track Deck", true, Trigger),
            Ctl::Hotcue(n) => (format!("Cue > Hotcue {}", n + 1), "Track Deck", true, Momentary),
            Ctl::PrevCue => (s("Cue > Jump to Prev Cue/Loop"), "Track Deck", true, Trigger),
            Ctl::NextCue => (s("Cue > Jump to Next Cue/Loop"), "Track Deck", true, Trigger),
            Ctl::StoreCue => (s("Cue > Store Floating Cue/Loop as next Hotcue"), "Track Deck", true, Trigger),
            Ctl::SemitoneDown => (s("Semitone Down"), "Track Deck", true, Trigger),
            Ctl::SemitoneUp => (s("Semitone Up"), "Track Deck", true, Trigger),
            Ctl::KeyMatch => (s("Key Match (fit the playing deck)"), "Track Deck", true, Trigger),
            Ctl::VolumeDown => (s("Volume Adjust Down"), "Mixer", true, Trigger),
            Ctl::VolumeUp => (s("Volume Adjust Up"), "Mixer", true, Trigger),
            Ctl::MonitorCue => (s("Monitor Cue On"), "Mixer", true, State),
            Ctl::KillHigh => (s("EQ > High Kill"), "Mixer", true, State),
            Ctl::KillMid => (s("EQ > Mid Kill"), "Mixer", true, State),
            Ctl::KillMidLow => (s("EQ > MidLow Kill"), "Mixer", true, State),
            Ctl::KillLow => (s("EQ > Low Kill"), "Mixer", true, State),
            Ctl::FxUnitOn(n) => (format!("FX Unit {} On", n + 1), "Mixer", true, State),
            Ctl::MixerFxOn => (s("Mixer FX On"), "Mixer", true, State),
            Ctl::XfAssignLeft => (s("X-Fader > Assign Left"), "Mixer", true, State),
            Ctl::XfAssignRight => (s("X-Fader > Assign Right"), "Mixer", true, State),
            Ctl::XfaderLeft => (s("X-Fader > Position Left"), "Mixer", false, Trigger),
            Ctl::XfaderRight => (s("X-Fader > Position Right"), "Mixer", false, Trigger),
            Ctl::XfaderCentre => (s("X-Fader > Position Centre"), "Mixer", false, Trigger),
            Ctl::AutoXfadeLeft => (s("X-Fader > Auto X-Fade Left"), "Mixer", false, Trigger),
            Ctl::AutoXfadeRight => (s("X-Fader > Auto X-Fade Right"), "Mixer", false, Trigger),
            Ctl::LimiterOn => (s("Limiter On"), "Mixer", false, State),
            Ctl::Snap => (s("Snap On"), "Global", false, State),
            Ctl::DarkBooth => (s("Dark Booth On"), "Global", false, State),
            Ctl::CheatSheet => (s("Cheat Sheet (hold)"), "Global", false, Momentary),
            Ctl::CueStabGlide => (s("Cue Stab Glide On"), "Global", false, State),
            Ctl::Quant => (s("Quant On"), "Global", false, State),
            Ctl::Cruise => (s("Cruise Mode On"), "Global", false, State),
            Ctl::Tooltips => (s("Tool Tips On"), "Global", false, State),
            Ctl::ShowValues => (s("Show Slider Values On"), "Global", false, State),
            Ctl::SendMonitorState => (s("Send Monitor State"), "Global", false, Trigger),
            Ctl::Fullscreen => (s("Fullscreen On"), "Layout", false, State),
            Ctl::OnlyBrowser => (s("Only Browser On"), "Layout", false, State),
            Ctl::AutoMaster => (s("Auto Master Mode"), "Master Clock", false, State),
            Ctl::ClockMaster => (s("Master Tempo Selector: Clock"), "Master Clock", false, Trigger),
            Ctl::ClockTap => (s("Beat Tap"), "Master Clock", false, Trigger),
            Ctl::ClockTick => (s("Tick On"), "Master Clock", false, State),
            Ctl::ClockBendDown => (s("Tempo Bend Down"), "Master Clock", false, Momentary),
            Ctl::ClockBendUp => (s("Tempo Bend Up"), "Master Clock", false, Momentary),
            Ctl::ClockTempoDown => (s("Set Tempo Master Down"), "Master Clock", false, Trigger),
            Ctl::ClockTempoUp => (s("Set Tempo Master Up"), "Master Clock", false, Trigger),
            Ctl::RecRecord => (s("Record/Stop"), "Audio Recorder", false, State),
            Ctl::RecCut => (s("Cut"), "Audio Recorder", false, Trigger),
            Ctl::LoopRecRecord => (s("Record"), "Loop Recorder", false, Trigger),
            Ctl::LoopRecPlay => (s("Play/Pause"), "Loop Recorder", false, Trigger),
            Ctl::LoopRecDelete => (s("Delete"), "Loop Recorder", false, Trigger),
            Ctl::LoopRecUndo => (s("Undo/Redo"), "Loop Recorder", false, Trigger),
            Ctl::LoopRecGain => (s("Loop Gain"), "Loop Recorder", false, Continuous),
            Ctl::ListUp => (s("List > Select Up"), "Browser", false, Trigger),
            Ctl::ListDown => (s("List > Select Down"), "Browser", false, Trigger),
            Ctl::PreviewPlay => (s("Preview Player > Play/Pause"), "Browser", false, Trigger),
            Ctl::Browser(b) => (s(b.name()), "Browser", false, Trigger),
            Ctl::Favorite(n) => (format!("Favorites > Favorite {}", n + 1), "Browser", false, Trigger),
            Ctl::DeleteHotcue(n) => (format!("Cue > Delete Hotcue {}", n + 1), "Track Deck", true, Trigger),
            Ctl::MoveCueBwd => (s("Cue > Move current Hotcue BWD"), "Track Deck", true, Trigger),
            Ctl::MoveCueFwd => (s("Cue > Move current Hotcue FWD"), "Track Deck", true, Trigger),
            Ctl::Grid(g) => (s(g.name()), "Track Deck", true, if g.is_state() { State } else { Trigger }),
            Ctl::FxOn => (s("Unit On"), "FX Unit", false, State),
            Ctl::FxDryWetDown => (s("Dry/Wet Adjust Down"), "FX Unit", false, Trigger),
            Ctl::FxDryWetUp => (s("Dry/Wet Adjust Up"), "FX Unit", false, Trigger),
            Ctl::FxKnobDown(n) => (format!("Knob {} Adjust Down", n + 1), "FX Unit", false, Trigger),
            Ctl::FxKnobUp(n) => (format!("Knob {} Adjust Up", n + 1), "FX Unit", false, Trigger),
            Ctl::FxButton(n) => (format!("Button {}", n + 1), "FX Unit", false, Trigger),
            Ctl::FxSelectNext(n) => (format!("Effect {} Selector Next", n + 1), "FX Unit", false, Trigger),
            Ctl::FxSelectPrev(n) => (format!("Effect {} Selector Previous", n + 1), "FX Unit", false, Trigger),
            Ctl::PpPlay => (s("Pattern Player > Play/Stop"), "FX Unit", false, State),
            Ctl::PpDucking => (s("Pattern Player > Ducking On"), "FX Unit", false, State),
            Ctl::PpSampleNext => (s("Pattern Player > Sample Next"), "FX Unit", false, Trigger),
            Ctl::PpSamplePrev => (s("Pattern Player > Sample Previous"), "FX Unit", false, Trigger),
            Ctl::PpVolume => (s("Pattern Player > Volume Adjust"), "FX Unit", false, Continuous),
            Ctl::PpPattern => (s("Pattern Player > Pattern Selector"), "FX Unit", false, Continuous),
            Ctl::PpPitch => (s("Pattern Player > Pitch Adjust"), "FX Unit", false, Continuous),
            Ctl::PpDecay => (s("Pattern Player > Decay Adjust"), "FX Unit", false, Continuous),
            Ctl::Volume => (s("Volume Adjust"), "Mixer", true, Continuous),
            Ctl::Gain => (s("Gain Adjust"), "Mixer", true, Continuous),
            Ctl::EqHigh => (s("EQ > High Adjust"), "Mixer", true, Continuous),
            Ctl::EqMid => (s("EQ > Mid Adjust"), "Mixer", true, Continuous),
            Ctl::EqMidLow => (s("EQ > MidLow Adjust"), "Mixer", true, Continuous),
            Ctl::EqLow => (s("EQ > Low Adjust"), "Mixer", true, Continuous),
            Ctl::Filter => (s("Filter Adjust"), "Mixer", true, Continuous),
            Ctl::Pan => (s("Balance Adjust"), "Mixer", true, Continuous),
            Ctl::Tempo => (s("Tempo Adjust"), "Track Deck", true, Continuous),
            Ctl::Seek => (s("Move > Seek Position"), "Track Deck", true, Continuous),
            Ctl::BpmAdjust => (s("Grid > BPM Adjust"), "Track Deck", true, Continuous),
            Ctl::LoopSize => (s("Loop > Loop Size Selector"), "Track Deck", true, Continuous),
            Ctl::FxDryWet => (s("Dry/Wet Adjust"), "FX Unit", false, Continuous),
            Ctl::FxKnob(n) => (format!("Knob {} Adjust", n + 1), "FX Unit", false, Continuous),
            Ctl::FxEffect(n) => (format!("Effect {} Selector", n + 1), "FX Unit", false, Continuous),
            Ctl::Crossfader => (s("X-Fader > Position"), "Mixer", false, Continuous),
            Ctl::MasterVolume => (s("Master Volume Adjust"), "Mixer", false, Continuous),
            Ctl::MonitorMix => (s("Monitor Mix Adjust"), "Mixer", false, Continuous),
            Ctl::MonitorVolume => (s("Monitor Volume Adjust"), "Mixer", false, Continuous),
            Ctl::ListSelect => (s("List > Select Up/Down"), "Browser", false, Continuous),
            Ctl::TreeSelect => (s("Tree > Select Up/Down"), "Browser", false, Continuous),
            Ctl::LoopInside => (s("Is In Active Loop"), "Track Deck", true, Trigger),
            Ctl::DeckLoaded => (s("Deck Is Loaded"), "Track Deck", true, Trigger),
            Ctl::DeckLevel => (s("Deck Pre-Fader Level (L+R)"), "Mixer", true, Trigger),
            Ctl::MasterLevel => (s("Master Out Level (L+R)"), "Mixer", false, Trigger),
            Ctl::Modifier(n) => (format!("Modifier #{}", n + 1), "Modifier", false, Modifier),
            Ctl::StemMute(n) => (format!("Submix > Stem {} Mute On", n + 1), "Stem Deck", true, State),
            Ctl::StemFilterOn(n) => (format!("Submix > Stem {} Filter On", n + 1), "Stem Deck", true, State),
            Ctl::StemFxOn(n) => (format!("Submix > Stem {} FX On", n + 1), "Stem Deck", true, State),
            Ctl::StemVolume(n) => (format!("Submix > Stem {} Volume Adjust", n + 1), "Stem Deck", true, Continuous),
            Ctl::StemFilter(n) => (format!("Submix > Stem {} Filter Adjust", n + 1), "Stem Deck", true, Continuous),
            Ctl::StemFxAmount(n) => (format!("Submix > Stem {} FX Amount", n + 1), "Stem Deck", true, Continuous),
            Ctl::StemDeck => (s("Deck Flavor: Stem Deck"), "Stem Deck", true, State),
            Ctl::JogTurn => (s("Jog Turn"), "Track Deck", true, Continuous),
            Ctl::JogTouch => (s("Jog Touch On"), "Track Deck", true, Momentary),
            Ctl::JogScratch => (s("Jog Scratch Mode On"), "Track Deck", true, State),
        };
        (name, cat, deck, kind)
    }
    pub fn name(self) -> String {
        self.info().0
    }
    pub fn kind(self) -> Kind {
        self.info().3
    }
    pub fn is_deck(self) -> bool {
        self.info().2
    }
    /// A readout Traktor has as an Out command only: it is not offered as an input.
    pub fn out_only(self) -> bool {
        matches!(self, Ctl::LoopInside | Ctl::DeckLoaded | Ctl::DeckLevel | Ctl::MasterLevel)
    }
    /// Why an Out row for this control has nothing to show (`None`: the app reads its state or level;
    /// the Out-state reads are in `ui_controller.rs`).
    pub fn out_unreadable(self) -> Option<&'static str> {
        use Ctl::*;
        const ONE_SHOT: &str = "a one-shot action: Traktor has no state for it, so an Out row could only send 0";
        const LIST: &str = "a browser selection has no on / off or level to show";
        match self {
            LoadSelected | LoadNext | Unload | TempoDown | TempoUp | LoopHalve | LoopDouble | BeatJumpBack | BeatJumpFwd | PrevCue | NextCue | StoreCue | SemitoneDown | SemitoneUp | KeyMatch | VolumeDown
            | VolumeUp | XfaderLeft | XfaderRight | XfaderCentre | ClockTap | ClockTempoDown | ClockTempoUp | RecCut | ListUp | ListDown | Browser(_) | Favorite(_) | MoveCueBwd | MoveCueFwd
            | CheatSheet | FxDryWetDown | FxDryWetUp | FxKnobDown(_) | FxKnobUp(_) | FxSelectNext(_) | FxSelectPrev(_) | SendMonitorState | PpSampleNext | PpSamplePrev => Some(ONE_SHOT),
            Grid(g) if !g.is_state() => Some(ONE_SHOT),
            ListSelect | TreeSelect => Some(LIST),
            BpmAdjust => Some("an encoder-style step on the grid tempo: it has no position to show"),
            JogTurn => Some("a jog wheel's turn has no position to show"),
            _ => None,
        }
    }
    /// Its steps are whole moves (rows, loop sizes), not a share of a range.
    pub fn stepped(self) -> bool {
        matches!(self, Ctl::ListSelect | Ctl::TreeSelect | Ctl::LoopSize | Ctl::BpmAdjust | Ctl::FxEffect(_) | Ctl::PpPattern)
    }
    /// The value Reset puts it back to (`None`: it has none).
    pub fn default_value(self) -> Option<f32> {
        match self {
            Ctl::Volume | Ctl::StemVolume(_) | Ctl::StemFxAmount(_) => Some(1.0),
            Ctl::StemFilter(_) | Ctl::PpPitch | Ctl::LoopRecGain => Some(0.5),
            Ctl::Gain | Ctl::EqHigh | Ctl::EqMid | Ctl::EqMidLow | Ctl::EqLow | Ctl::Filter | Ctl::Pan | Ctl::Tempo | Ctl::Crossfader | Ctl::MasterVolume | Ctl::MonitorMix | Ctl::MonitorVolume => Some(0.5),
            Ctl::FxDryWet | Ctl::FxKnob(_) | Ctl::Seek => Some(0.0),
            _ => None,
        }
    }
    /// Acts on an FX unit (the row's Assignment picks it).
    pub fn is_fx(self) -> bool {
        self.info().1 == "FX Unit"
    }
    /// Name in the mapping file (category and name, so equal names stay apart).
    pub fn key(self) -> String {
        let (n, c, _, _) = self.info();
        format!("{c}/{n}")
    }
    pub fn from_key(s: &str) -> Option<Ctl> {
        all().into_iter().find(|c| c.key() == s)
    }
}

/// Assignment: a deck, the Device Target (Preferences: Focus or a deck), or Global.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Global,
    Deck(usize),
    DeviceTarget,
    /// FX Unit 1-4 (0-3), for the FX unit controls.
    FxUnit(u8),
}
impl Target {
    pub fn name(self) -> String {
        match self {
            Target::Global => "Global".into(),
            Target::Deck(d) => format!("Deck {}", ["A", "B", "C", "D"][d.min(3)]),
            Target::DeviceTarget => "Device Target".into(),
            Target::FxUnit(u) => format!("FX Unit {}", u + 1),
        }
    }
    pub fn from_name(s: &str) -> Target {
        match s {
            "Deck A" => Target::Deck(0),
            "Deck B" => Target::Deck(1),
            "Deck C" => Target::Deck(2),
            "Deck D" => Target::Deck(3),
            "Device Target" => Target::DeviceTarget,
            "FX Unit 1" => Target::FxUnit(0),
            "FX Unit 2" => Target::FxUnit(1),
            "FX Unit 3" => Target::FxUnit(2),
            "FX Unit 4" => Target::FxUnit(3),
            _ => Target::Global,
        }
    }
}
pub const TARGETS: [Target; 6] = [Target::Global, Target::Deck(0), Target::Deck(1), Target::Deck(2), Target::Deck(3), Target::DeviceTarget];
/// Assignments of the FX unit controls.
pub const FX_TARGETS: [Target; 4] = [Target::FxUnit(0), Target::FxUnit(1), Target::FxUnit(2), Target::FxUnit(3)];
/// The Assignments a control offers.
pub fn targets_for(c: Ctl) -> &'static [Target] {
    if c.is_fx() { &FX_TARGETS } else { &TARGETS }
}

/// Button interaction modes (manual 5611-5630); Inc, Dec and Reset move a knob or fader target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Toggle,
    Hold,
    Direct,
    Inc,
    Dec,
    Reset,
}
pub const MODES: [Mode; 6] = [Mode::Toggle, Mode::Hold, Mode::Direct, Mode::Inc, Mode::Dec, Mode::Reset];
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Toggle => "Toggle",
            Mode::Hold => "Hold",
            Mode::Direct => "Direct",
            Mode::Inc => "Inc",
            Mode::Dec => "Dec",
            Mode::Reset => "Reset",
        }
    }
    pub fn from_name(s: &str) -> Mode {
        MODES.iter().copied().find(|m| m.name() == s).unwrap_or(Mode::Hold)
    }
    /// The modes a control offers on a button.
    pub fn for_ctl(c: Ctl) -> &'static [Mode] {
        match c.kind() {
            Kind::Continuous => &[Mode::Direct, Mode::Inc, Mode::Dec, Mode::Reset],
            _ => &[Mode::Toggle, Mode::Hold, Mode::Direct],
        }
    }
}

/// Input or output row: In reads the controller, Out sends a control's state to it (LEDs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Io {
    In,
    Out,
}

/// What kind of control a MIDI row is (Mapping Details > Type of Controller).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CtlType {
    Button,
    /// Absolute: 0-127 is the target's range.
    FaderKnob,
    /// Relative: each message moves the target by its ticks (the Encoder Mode says how).
    Encoder,
}
pub const CTL_TYPES: [CtlType; 3] = [CtlType::Button, CtlType::FaderKnob, CtlType::Encoder];
impl CtlType {
    pub fn name(self) -> &'static str {
        match self {
            CtlType::Button => "Button",
            CtlType::FaderKnob => "Fader / Knob",
            CtlType::Encoder => "Encoder",
        }
    }
    pub fn from_name(s: &str) -> CtlType {
        CTL_TYPES.iter().copied().find(|t| t.name() == s).unwrap_or(CtlType::Button)
    }
}

/// Where a mapping's MIDI goes (a Generic MIDI device); the keyboard has no ports.
#[derive(Clone, PartialEq, Debug)]
pub enum Device {
    Keyboard,
    Midi { input: Port, output: Port },
}

/// Steps of a fader range per encoder tick or Inc / Dec press at 100 % sensitivity
/// (**estimated**: 1/64 of the range).
pub const STEP: f32 = 1.0 / 64.0;

/// A key with Shift / Ctrl / Alt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub key: Key,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}
impl Combo {
    pub fn new(key: Key) -> Combo {
        Combo { key, shift: false, ctrl: false, alt: false }
    }
    pub fn shift(key: Key) -> Combo {
        Combo { key, shift: true, ctrl: false, alt: false }
    }
    pub fn from_event(key: Key, m: eframe::egui::Modifiers) -> Combo {
        Combo { key, shift: m.shift, ctrl: m.ctrl || m.command, alt: m.alt }
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s += "Ctrl+";
        }
        if self.alt {
            s += "Alt+";
        }
        if self.shift {
            s += "Shift+";
        }
        s + self.key.name()
    }
    pub fn parse(s: &str) -> Option<Combo> {
        let mut c = Combo::new(Key::A);
        let mut rest = s;
        loop {
            if let Some(r) = rest.strip_prefix("Ctrl+") {
                c.ctrl = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("Alt+") {
                c.alt = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("Shift+") {
                c.shift = true;
                rest = r;
            } else {
                break;
            }
        }
        c.key = Key::from_name(rest)?;
        Some(c)
    }
}

/// One row of the Assignment Table.
#[derive(Clone, Debug, PartialEq)]
pub struct Assign {
    pub ctl: Ctl,
    pub target: Target,
    pub mode: Mode,
    /// Value for Direct mode (whole numbers or fractions: a fader target takes 0..1), and the value
    /// a modifier is set to (0-7).
    pub value: f32,
    pub key: Option<Combo>,
    /// Modifier conditions: (modifier 0-7, value 0-7).
    pub cond: [Option<(u8, u8)>; 2],
    pub comment: String,
    pub io: Io,
    /// The MIDI note or CC (Generic MIDI devices).
    pub midi: Option<MidiSrc>,
    pub ctype: CtlType,
    pub enc: EncMode,
    /// Rotary Sensitivity (encoders) and the Inc / Dec step, % of `STEP`.
    pub sens: f32,
    pub invert: bool,
    /// HV-106: Soft Takeover (Direct mode knobs and faders of a Generic MIDI device, as Traktor's
    /// Controller Manager has it): a control that is not where its parameter is does not make it
    /// jump, it takes over once it reaches (or passes) the value (the X1's `Takeover`).
    pub soft: bool,
    /// HV-107: a 14-bit fader or knob: the row's CC is the MSB and the CC 32 above it (on the same
    /// channel, as MIDI and Pioneer pair them) the LSB, 16,384 steps instead of 128.
    pub bits14: bool,
}
impl Assign {
    /// HV-107: the LSB message of a 14-bit row (the CC 32 above its MSB), if it is a CC below 96.
    pub fn lsb_src(&self) -> Option<MidiSrc> {
        let m = self.midi?;
        (m.kind == crate::midi::SrcKind::Cc && m.num < 96).then(|| MidiSrc::cc(m.ch, m.num + 32))
    }
    /// Does this row take the message `src`: its own, or (14-bit) its LSB.
    fn hears(&self, src: MidiSrc) -> bool {
        self.midi == Some(src) || (self.bits14 && self.lsb_src() == Some(src))
    }
    pub fn new(ctl: Ctl) -> Assign {
        let target = if ctl.is_fx() {
            Target::FxUnit(0)
        } else if ctl.is_deck() {
            Target::DeviceTarget
        } else {
            Target::Global
        };
        // Hold is the default for buttons (manual 5616); a fader target takes its value
        let continuous = ctl.kind() == Kind::Continuous;
        Assign {
            ctl,
            target,
            mode: if continuous { Mode::Direct } else { Mode::Hold },
            value: 1.0,
            key: None,
            cond: [None; 2],
            comment: String::new(),
            io: Io::In,
            midi: None,
            ctype: if continuous { CtlType::FaderKnob } else { CtlType::Button },
            enc: EncMode::E7F01,
            sens: 100.0,
            invert: false,
            soft: false,
            bits14: false,
        }
    }
    /// An Out row: the control's state to the controller.
    pub fn out(ctl: Ctl) -> Assign {
        Assign { io: Io::Out, ctype: CtlType::Button, mode: Mode::Direct, ..Assign::new(ctl) }
    }
    fn with(ctl: Ctl, target: Target, mode: Mode, key: Combo) -> Assign {
        Assign { target, mode, key: Some(key), ..Assign::new(ctl) }
    }
    pub fn mode_text(&self) -> String {
        if self.io == Io::Out {
            return "Output".into();
        }
        match (self.ctype, self.mode) {
            (CtlType::FaderKnob, _) => "Direct".into(),
            (CtlType::Encoder, _) => format!("Relative {}", self.enc.name()),
            (_, Mode::Direct) => format!("Direct {}", self.value),
            (_, m) => m.name().to_string(),
        }
    }
    pub fn cond_text(&self, i: usize) -> String {
        self.cond[i].map(|(m, v)| format!("M{}={v}", m + 1)).unwrap_or_default()
    }
    /// The Mapped to column: the key or the MIDI note / CC.
    pub fn mapped_text(&self) -> String {
        match (self.key, self.midi) {
            (Some(k), _) => k.text(),
            (None, Some(m)) => m.text(),
            _ => String::new(),
        }
    }
    /// A Direct value that does something on a button (Direct 0 on a trigger does nothing).
    fn direct_on(&self) -> bool {
        self.mode != Mode::Direct || self.value != 0.0
    }
    fn steps(&self, ticks: f32) -> f32 {
        let s = ticks * self.sens / 100.0;
        if self.invert { -s } else { s }
    }
}

/// What the app is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    /// Set a state control on (true) or off.
    Set(Ctl, Option<usize>, bool),
    /// Flip a state control.
    Toggle(Ctl, Option<usize>),
    Press(Ctl, Option<usize>),
    Release(Ctl, Option<usize>),
    Trigger(Ctl, Option<usize>),
    /// A knob or fader target set to a value 0..1.
    Value(Ctl, Option<usize>, f32),
    /// A knob, fader or selector moved by steps (a share of `STEP` of the range, or rows / sizes).
    Step(Ctl, Option<usize>, f32),
    /// Back to its default value.
    Reset(Ctl, Option<usize>),
}

/// One keyboard mapping (a "device" of the Controller Manager).
/// HV-188: the default key rows that came after the first default mapping, by set; a saved keyboard mapping is offered
/// each set once (`Mapping::add_new_default_rows`). Set 1 (1.1): HV-136's dark booth (F9) and held cheat sheet (F8).
pub const NEW_DEFAULT_ROWS: &[(u32, fn() -> Vec<Assign>)] = &[(1, || {
    vec![
        Assign::with(Ctl::DarkBooth, Target::Global, Mode::Toggle, Combo::new(Key::F9)),
        Assign::with(Ctl::CheatSheet, Target::Global, Mode::Hold, Combo::new(Key::F8)),
    ]
})];
/// HV-286: the deck assignment where every controller deck drives the deck of its own letter.
pub const DECKS_AS_THEY_ARE: [u8; 4] = [0, 1, 2, 3];

/// HV-286: a deck assignment as its four letters ("BADC": the controller's A side drives deck B ...); None unless exactly four of A to D.
pub fn parse_deck_map(s: &str) -> Option<[u8; 4]> {
    let v: Vec<u8> = s.trim().chars().map(|c| ["A", "B", "C", "D"].iter().position(|x| x.chars().next() == Some(c)).map(|p| p as u8)).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// HV-188: the newest set in `NEW_DEFAULT_ROWS`.
pub const DEFAULTS_NOW: u32 = 1;

#[derive(Clone, Debug)]
pub struct Mapping {
    pub name: String,
    pub comment: String,
    /// Device Target: None = Focus deck, Some(d) = deck d.
    pub device_target: Option<usize>,
    /// HV-286: deck assignment: which Harvesta deck (0-3 = A-D) each of the controller's own decks (the rows' Deck A-D) drives, in the
    /// controller's order. The default sends each to the deck of the same letter; two may drive one deck.
    pub deck_map: [u8; 4],
    pub rows: Vec<Assign>,
    /// Modifier State M1-M8.
    pub mods: [u8; 8],
    /// Keys held now and the rows they pressed (released when the key goes up, whatever
    /// modifier keys are still held).
    held: Vec<(Key, Vec<(Assign, Option<usize>)>)>,
    /// The keyboard, or a Generic MIDI device with its In and Out ports.
    pub device: Device,
    /// MIDI buttons held now and the rows they pressed.
    held_midi: Vec<(MidiSrc, Vec<(Assign, Option<usize>)>)>,
    /// HV-106: each Soft Takeover row's takeover state, by row.
    takeover: std::collections::HashMap<usize, crate::x1::Takeover>,
    /// HV-107: a 14-bit row's last MSB and LSB, by row.
    bits: std::collections::HashMap<usize, (u8, u8)>,
    /// HV-083: System Exclusive messages sent to the Out port when the device is there (a
    /// controller's start-up message, e.g. leaving demo mode), in order.
    pub sysex: Vec<Vec<u8>>,
    /// HV-188: the newest set of default key rows (`NEW_DEFAULT_ROWS`) this keyboard mapping has been offered (0: a
    /// mapping saved before the sets existed). Saved as "defaults=N", so a row the user deletes is never offered again.
    pub defaults_seen: u32,
}

impl Mapping {
    pub fn empty(name: &str) -> Mapping {
        Mapping { name: name.into(), comment: String::new(), device_target: None, deck_map: DECKS_AS_THEY_ARE, rows: Vec::new(), mods: [0; 8], held: Vec::new(), device: Device::Keyboard, held_midi: Vec::new(), takeover: Default::default(), bits: Default::default(), sysex: Vec::new(), defaults_seen: 0 }
    }
    /// A Generic MIDI device (Add... > Generic MIDI): all In ports, no Out port.
    pub fn generic_midi() -> Mapping {
        Mapping { device: Device::Midi { input: Port::All, output: Port::None }, ..Mapping::empty("Generic MIDI") }
    }
    pub fn is_midi(&self) -> bool {
        matches!(self.device, Device::Midi { .. })
    }
    pub fn out_port(&self) -> Port {
        match &self.device {
            Device::Midi { output, .. } => output.clone(),
            Device::Keyboard => Port::None,
        }
    }

    /// The default keyboard mapping (**estimated** layout; the original's default keyboard
    /// mapping file was not read): decks A and B on the left and right hand, C and D the same
    /// keys with Shift; the arrow keys run the crossfader.
    pub fn default_keyboard() -> Mapping {
        use Key::*;
        let mut m = Mapping::empty("Generic Keyboard");
        m.comment = "Default".into();
        let left: [(Ctl, Key, Mode); 17] = [
            (Ctl::PlayPause, Q, Mode::Toggle),
            (Ctl::Cue, A, Mode::Hold),
            (Ctl::Cup, Z, Mode::Hold),
            (Ctl::Sync, W, Mode::Toggle),
            (Ctl::LoadSelected, S, Mode::Hold),
            (Ctl::LoopActive, E, Mode::Toggle),
            (Ctl::LoopSet, D, Mode::Hold),
            (Ctl::LoopHalve, R, Mode::Hold),
            (Ctl::LoopDouble, F, Mode::Hold),
            (Ctl::BeatJumpBack, X, Mode::Hold),
            (Ctl::BeatJumpFwd, C, Mode::Hold),
            (Ctl::TempoBendDown, T, Mode::Hold),
            (Ctl::TempoBendUp, G, Mode::Hold),
            (Ctl::Hotcue(0), Num1, Mode::Hold),
            (Ctl::Hotcue(1), Num2, Mode::Hold),
            (Ctl::Hotcue(2), Num3, Mode::Hold),
            (Ctl::Hotcue(3), Num4, Mode::Hold),
        ];
        let right: [Key; 17] = [P, Semicolon, Slash, O, L, I, K, U, J, M, Comma, Y, H, Num7, Num8, Num9, Num0];
        for (pair, keys) in [(0usize, left.map(|x| x.1)), (1, right)] {
            for (i, (ctl, _, mode)) in left.iter().enumerate() {
                for (deck, shift) in [(pair, false), (pair + 2, true)] {
                    let c = Combo { key: keys[i], shift, ctrl: false, alt: false };
                    m.rows.push(Assign::with(*ctl, Target::Deck(deck), *mode, c));
                }
            }
        }
        for (ctl, c) in [
            (Ctl::XfaderLeft, Combo::new(ArrowLeft)),
            (Ctl::XfaderRight, Combo::new(ArrowRight)),
            (Ctl::XfaderCentre, Combo::shift(ArrowDown)),
            (Ctl::AutoXfadeLeft, Combo::shift(ArrowLeft)),
            (Ctl::AutoXfadeRight, Combo::shift(ArrowRight)),
            (Ctl::ListUp, Combo::new(ArrowUp)),
            (Ctl::ListDown, Combo::new(ArrowDown)),
        ] {
            m.rows.push(Assign::with(ctl, Target::Global, Mode::Hold, c));
        }
        // HV-136: one key for the dark booth (F9), one to hold for the cheat sheet (F8; not F10, which Windows takes for its menu)
        // (HV-188: these come from NEW_DEFAULT_ROWS, so a mapping saved before them gets them once)
        for (_, rows) in NEW_DEFAULT_ROWS {
            m.rows.extend(rows());
        }
        m.defaults_seen = DEFAULTS_NOW;
        m
    }

    /// HV-188 (V1+ REQ, 18 Nov): the default key rows that came after this keyboard mapping was saved are added to it
    /// ONCE: each row only where neither its key nor its command is used in any of the loaded mappings (`others`, and
    /// this one), so a mapping the user imported or made keeps its own keys. The marker then moves on, so a row the
    /// user deletes later is never added again. Keyboard mappings only: a MIDI or X1 mapping is never touched.
    /// Returns a line per row added (for the log).
    pub fn add_new_default_rows(&mut self, others: &[Mapping]) -> Vec<String> {
        let mut added = Vec::new();
        if self.device != Device::Keyboard || self.defaults_seen >= DEFAULTS_NOW {
            return added;
        }
        for (set, rows) in NEW_DEFAULT_ROWS {
            if *set <= self.defaults_seen {
                continue;
            }
            for a in rows() {
                let Some(c) = a.key else { continue };
                let taken = others.iter().flat_map(|m| m.rows.iter()).chain(self.rows.iter()).any(|r| r.key == Some(c) || r.ctl == a.ctl);
                if taken {
                    continue;
                }
                added.push(format!("{} on {} (mapping \"{}\")", a.ctl.name(), c.text(), self.name));
                self.rows.push(a);
            }
        }
        self.defaults_seen = DEFAULTS_NOW;
        added
    }

    /// The deck a row acts on; for the FX unit controls, the FX unit.
    fn deck_of(&self, a: &Assign, focus: usize) -> Option<usize> {
        if a.ctl.is_fx() {
            return Some(match a.target {
                Target::FxUnit(u) => u as usize,
                Target::Deck(d) => d,
                _ => 0,
            });
        }
        match a.target {
            Target::FxUnit(_) => a.ctl.is_deck().then_some(self.device_target.unwrap_or(focus)),
            Target::Deck(d) => Some(self.deck_map[d.min(3)] as usize),
            Target::DeviceTarget => Some(self.device_target.unwrap_or(focus)),
            Target::Global => a.ctl.is_deck().then_some(self.device_target.unwrap_or(focus)),
        }
    }
    fn conds_met(&self, a: &Assign) -> bool {
        a.cond.iter().flatten().all(|&(m, v)| self.mods[(m as usize).min(7)] == v)
    }

    /// A button row going down. Returns the row and the deck it acted on: what goes up with the
    /// button, whatever the focus or the mapping has become by then.
    fn press_row(&mut self, i: usize, focus: usize, out: &mut Vec<Effect>) -> (Assign, Option<usize>) {
        let a = self.rows[i].clone();
        let d = self.deck_of(&a, focus);
        self.press(&a, d, out);
        (a, d)
    }
    fn press(&mut self, a: &Assign, d: Option<usize>, out: &mut Vec<Effect>) {
        match a.ctl.kind() {
            Kind::Modifier => {
                let Ctl::Modifier(n) = a.ctl else { return };
                let n = n as usize;
                let v = (a.value.round().clamp(0.0, 7.0)) as u8;
                self.mods[n] = match a.mode {
                    Mode::Hold => v.max(1),
                    Mode::Toggle => if self.mods[n] == 0 { v.max(1) } else { 0 },
                    _ => v,
                };
            }
            Kind::State => out.push(match a.mode {
                Mode::Toggle => Effect::Toggle(a.ctl, d),
                Mode::Hold => Effect::Set(a.ctl, d, true),
                _ => Effect::Set(a.ctl, d, a.value != 0.0),
            }),
            Kind::Momentary => {
                if a.direct_on() {
                    out.push(Effect::Press(a.ctl, d));
                }
            }
            Kind::Trigger => {
                if a.direct_on() {
                    out.push(Effect::Trigger(a.ctl, d));
                }
            }
            Kind::Continuous => out.push(match a.mode {
                Mode::Inc => Effect::Step(a.ctl, d, a.steps(1.0)),
                Mode::Dec => Effect::Step(a.ctl, d, a.steps(-1.0)),
                Mode::Reset => Effect::Reset(a.ctl, d),
                _ => Effect::Value(a.ctl, d, a.value.clamp(0.0, 1.0)),
            }),
        }
    }
    /// A button row going up, on the deck (and as the row) it went down on.
    fn release_row(&mut self, a: &Assign, d: Option<usize>, out: &mut Vec<Effect>) {
        match (a.ctl.kind(), a.mode) {
            (Kind::Modifier, Mode::Hold) => {
                if let Ctl::Modifier(n) = a.ctl {
                    self.mods[n as usize] = 0;
                }
            }
            (Kind::State, Mode::Hold) => out.push(Effect::Set(a.ctl, d, false)),
            (Kind::Momentary, _) if a.direct_on() => out.push(Effect::Release(a.ctl, d)),
            _ => {}
        }
    }

    /// A key went down (`down`) or up. Returns what the app should do.
    pub fn dispatch(&mut self, combo: Combo, down: bool, focus: usize) -> Vec<Effect> {
        let mut out = Vec::new();
        if down {
            if self.held.iter().any(|(k, _)| *k == combo.key) {
                return out; // already held (key repeat)
            }
            let rows: Vec<usize> = (0..self.rows.len()).filter(|&i| self.rows[i].io == Io::In && self.rows[i].key == Some(combo) && self.conds_met(&self.rows[i])).collect();
            let pressed: Vec<(Assign, Option<usize>)> = rows.into_iter().map(|i| self.press_row(i, focus, &mut out)).collect();
            self.held.push((combo.key, pressed));
        } else if let Some(p) = self.held.iter().position(|(k, _)| *k == combo.key) {
            let (_, rows) = self.held.remove(p);
            for (a, d) in rows {
                self.release_row(&a, d, &mut out);
            }
        }
        out
    }

    /// A MIDI message from input port `port` (HV-010): what the device's In rows for that note or
    /// CC do. Buttons go down on a value above 0 (a Note Off is 0) and up on 0; faders and knobs
    /// set their target (0-127 is its range); encoders move it by their ticks.
    pub fn dispatch_midi(&mut self, port: &str, src: MidiSrc, value: u8, focus: usize) -> Vec<Effect> {
        self.dispatch_midi_cur(port, src, value, focus, &|_, _| None)
    }

    /// `dispatch_midi` with the parameters' values now (`current`: command, deck or FX unit, 0..1,
    /// None when it has none to show), which Soft Takeover rows need (HV-106): such a row sets
    /// its parameter only once the control is at (or has passed) the value.
    pub fn dispatch_midi_cur(&mut self, port: &str, src: MidiSrc, value: u8, focus: usize, current: &dyn Fn(Ctl, usize) -> Option<f32>) -> Vec<Effect> {
        self.dispatch_midi_cur14(port, src, value, value as u16, focus, current)
    }

    /// `dispatch_midi_cur` with the value at full resolution (HV-107): a pitch bend's 14 bits
    /// (`value14`, 0-16383, centre 8192) set a fader or knob in 16384 steps; for a note or CC
    /// `value14` is `value` and nothing changes.
    pub fn dispatch_midi_cur14(&mut self, port: &str, src: MidiSrc, value: u8, value14: u16, focus: usize, current: &dyn Fn(Ctl, usize) -> Option<f32>) -> Vec<Effect> {
        let mut out = Vec::new();
        let Device::Midi { input, .. } = &self.device else { return out };
        if !input.matches(port) {
            return out;
        }
        let bend = src.kind == crate::midi::SrcKind::PitchBend;
        let down = if bend { value14 > 0 } else { value > 0 };
        // a button let go: whatever it pressed, whatever modifiers changed since
        if !down {
            if let Some(p) = self.held_midi.iter().position(|(s, _)| *s == src) {
                let (_, rows) = self.held_midi.remove(p);
                for (a, d) in rows {
                    self.release_row(&a, d, &mut out);
                }
            }
        }
        let rows: Vec<usize> = (0..self.rows.len()).filter(|&i| self.rows[i].io == Io::In && self.rows[i].hears(src) && self.conds_met(&self.rows[i])).collect();
        let mut pressed = Vec::new();
        for i in rows {
            let a = self.rows[i].clone();
            let d = self.deck_of(&a, focus);
            match a.ctype {
                CtlType::Button => {
                    if down && !self.held_midi.iter().any(|(s, _)| *s == src) {
                        pressed.push(self.press_row(i, focus, &mut out));
                    }
                }
                CtlType::FaderKnob => {
                    let mut v = if bend { value14 as f32 / 16383.0 } else { value as f32 / 127.0 };
                    if a.bits14 && !bend {
                        // HV-107: the MSB and the LSB make 14 bits (a device sends the MSB, then the LSB)
                        let e = self.bits.entry(i).or_insert((0, 0));
                        if a.midi == Some(src) {
                            e.0 = value;
                        } else {
                            e.1 = value;
                        }
                        v = (((e.0 as u32) << 7) | e.1 as u32) as f32 / 16383.0;
                    }
                    if a.invert {
                        v = 1.0 - v;
                    }
                    match a.ctl.kind() {
                        Kind::Continuous => {
                            // Soft Takeover: the control sets the parameter only once it is at it
                            let take = !a.soft || current(a.ctl, d.unwrap_or(focus)).is_none_or(|p| self.takeover.entry(i).or_default().take(v, p));
                            if take {
                                out.push(Effect::Value(a.ctl, d, v));
                            }
                        }
                        Kind::State => out.push(Effect::Set(a.ctl, d, v >= 0.5)),
                        Kind::Modifier => {
                            if let Ctl::Modifier(n) = a.ctl {
                                self.mods[n as usize] = (v * 7.0).round() as u8;
                            }
                        }
                        _ => {}
                    }
                }
                CtlType::Encoder => {
                    let ticks = a.enc.delta(value);
                    if ticks == 0 {
                        continue;
                    }
                    let n = a.steps(ticks as f32);
                    match a.ctl.kind() {
                        Kind::Continuous => out.push(Effect::Step(a.ctl, d, n)),
                        // a button command on an encoder: once per turn message
                        Kind::Trigger => out.push(Effect::Trigger(a.ctl, d)),
                        _ => {}
                    }
                }
            }
        }
        if !pressed.is_empty() {
            self.held_midi.push((src, pressed));
        }
        out
    }

    /// Release everything held (when the window loses focus, or the MIDI device went away).
    pub fn release_all(&mut self, focus: usize) -> Vec<Effect> {
        let keys: Vec<Key> = self.held.iter().map(|h| h.0).collect();
        let mut out: Vec<Effect> = keys.into_iter().flat_map(|k| self.dispatch(Combo::new(k), false, focus)).collect();
        for (_, rows) in std::mem::take(&mut self.held_midi) {
            for (a, d) in rows {
                self.release_row(&a, d, &mut out);
            }
        }
        out
    }

    /// The Out rows with their MIDI note / CC and the deck (or FX unit) they show.
    pub fn out_rows(&self, focus: usize) -> Vec<(usize, Ctl, Option<usize>, MidiSrc, bool)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, a)| a.io == Io::Out && self.conds_met(a))
            .filter_map(|(i, a)| Some((i, a.ctl, self.deck_of(a, focus), a.midi?, a.invert)))
            .collect()
    }

    // ---- mapping file

    pub fn to_text(&self) -> String {
        let mut s = String::from("# Harvesta keyboard mapping\n");
        s += &format!("name={}\ncomment={}\n", one_line(&self.name), one_line(&self.comment));
        s += &format!("target={}\n", self.device_target.map(|d| ["A", "B", "C", "D"][d.min(3)]).unwrap_or("Focus"));
        // HV-286: the deck assignment, only when it is not the default (a file without it reads as the default)
        if self.deck_map != DECKS_AS_THEY_ARE {
            s += &format!("decks={}\n", self.deck_map.iter().map(|&d| ["A", "B", "C", "D"][d.min(3) as usize]).collect::<String>());
        }
        // HV-188: the default rows this keyboard mapping has been offered
        if self.device == Device::Keyboard {
            s += &format!("defaults={}\n", self.defaults_seen);
        }
        if let Device::Midi { input, output } = &self.device {
            s += &format!("device=midi\t{}\t{}\n", input.text(), output.text());
        }
        for m in &self.sysex {
            s += &format!("sysex={}\n", crate::midi::sysex_text(m));
        }
        for a in &self.rows {
            let cond = |i: usize| a.cond[i].map(|(m, v)| format!("M{}={v}", m + 1)).unwrap_or_default();
            s += &format!(
                "row={}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                a.ctl.key(),
                a.target.name(),
                a.mode.name(),
                a.value,
                a.key.map(|k| k.text()).unwrap_or_default(),
                cond(0),
                cond(1),
                one_line(&a.comment),
                if a.io == Io::Out { "Out" } else { "In" },
                a.midi.map(|m| m.saved_text()).unwrap_or_default(),
                a.ctype.name(),
                a.enc.name(),
                a.sens,
                if a.invert { "invert" } else { "" },
                if a.soft { "soft" } else { "" },
                if a.bits14 { "14bit" } else { "" },
            );
        }
        s
    }
    /// Read mappings from a file's text (one or more, each starting with its "name=" line).
    pub fn parse_all(text: &str) -> Vec<Mapping> {
        let mut out: Vec<Mapping> = Vec::new();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            if k == "name" {
                out.push(Mapping::empty(v));
                continue;
            }
            let Some(m) = out.last_mut() else { continue };
            match k {
                "comment" => m.comment = v.to_string(),
                "sysex" => m.sysex.extend(crate::midi::parse_sysex(v)),
                "target" => m.device_target = ["A", "B", "C", "D"].iter().position(|x| *x == v),
                "decks" => m.deck_map = parse_deck_map(v).unwrap_or(DECKS_AS_THEY_ARE),
                // HV-188 (a mapping saved before has none: 0)
                "defaults" => m.defaults_seen = v.trim().parse().unwrap_or(0),
                "device" => {
                    let f: Vec<&str> = v.split('\t').collect();
                    if f.first() == Some(&"midi") {
                        m.device = Device::Midi { input: Port::parse(f.get(1).copied().unwrap_or("All")), output: Port::parse(f.get(2).copied().unwrap_or("None")) };
                    }
                }
                "row" => {
                    let f: Vec<&str> = v.split('\t').collect();
                    let Some(ctl) = f.first().and_then(|c| Ctl::from_key(c)) else { continue };
                    let get = |i: usize| f.get(i).copied().unwrap_or("");
                    let cond = |s: &str| -> Option<(u8, u8)> {
                        let (m, val) = s.strip_prefix('M')?.split_once('=')?;
                        Some((m.parse::<u8>().ok()?.clamp(1, 8) - 1, val.parse::<u8>().ok()?.min(7)))
                    };
                    let base = Assign::new(ctl);
                    m.rows.push(Assign {
                        ctl,
                        target: Target::from_name(get(1)),
                        mode: Mode::from_name(get(2)),
                        value: get(3).parse().unwrap_or(1.0),
                        key: Combo::parse(get(4)),
                        cond: [cond(get(5)), cond(get(6))],
                        comment: get(7).to_string(),
                        // the MIDI fields came with HV-010; older files have none
                        io: if get(8) == "Out" { Io::Out } else { Io::In },
                        midi: MidiSrc::parse_saved(get(9)),
                        ctype: if get(10).is_empty() { base.ctype } else { CtlType::from_name(get(10)) },
                        enc: EncMode::from_name(get(11)),
                        sens: get(12).parse().unwrap_or(100.0),
                        invert: get(13) == "invert",
                        // HV-106 (older files have no such field)
                        soft: get(14) == "soft",
                        // HV-107
                        bits14: get(15) == "14bit",
                    });
                }
                _ => {}
            }
        }
        out
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\n', '\t'], " ")
}

/// Keys go to the mappings only when no text field has the keyboard (manual: the keyboard
/// mapping must not fire while typing) and Learn is not waiting for a key.
pub fn should_dispatch(typing: bool, learning: bool) -> bool {
    !typing && !learning
}

/// Table columns of the Assignment Table.
pub const COLUMNS: [&str; 8] = ["Control", "I/O", "Assignment", "Mode", "Mapped to", "Cond1", "Cond2", "Comment"];
/// Text of a table cell, also used for sorting.
pub fn cell(a: &Assign, col: usize) -> String {
    match col {
        0 => a.ctl.name(),
        1 => if a.io == Io::Out { "Out" } else { "In" }.into(),
        2 => a.target.name(),
        3 => a.mode_text(),
        4 => a.mapped_text(),
        5 => a.cond_text(0),
        6 => a.cond_text(1),
        _ => a.comment.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-286: deck assignment. A mapping's `deck_map` says which Harvesta deck each of the controller's decks (its A to D sides) drives.
    #[test]
    fn deck_assignment_sends_a_controllers_decks_to_the_decks_chosen() {
        let mut m = Mapping::empty("pad");
        let mut play = Assign::with(Ctl::PlayPause, Target::Deck(0), Mode::Toggle, Combo::new(Key::Q));
        let mut vol = Assign::with(Ctl::Volume, Target::Deck(1), Mode::Direct, Combo::new(Key::W));
        play.comment = "play".into();
        vol.comment = "vol".into();
        m.rows = vec![play, vol, { let mut o = Assign::out(Ctl::PlayPause); o.target = Target::Deck(0); o }, Assign::with(Ctl::Sync, Target::DeviceTarget, Mode::Toggle, Combo::new(Key::E))];
        // the default: every deck drives itself
        assert_eq!(m.deck_map, [0, 1, 2, 3]);
        assert_eq!(m.deck_of(&m.rows[0], 3), Some(0));
        assert_eq!(m.deck_of(&m.rows[1], 3), Some(1));
        // the controller's A side drives deck C and its B side deck D
        m.deck_map = [2, 3, 0, 1];
        assert_eq!(m.deck_of(&m.rows[0], 3), Some(2));
        assert_eq!(m.deck_of(&m.rows[1], 3), Some(3));
        assert_eq!(m.dispatch(Combo::new(Key::Q), true, 0), vec![Effect::Toggle(Ctl::PlayPause, Some(2))]);
        // the LEDs follow: an Out row of the A side shows deck C
        assert_eq!(m.deck_of(&m.rows[2], 0), Some(2));
        // Device Target rows still follow the device target or the focus, whatever the assignment
        assert_eq!(m.deck_of(&m.rows[3], 1), Some(1));
        m.device_target = Some(0);
        assert_eq!(m.deck_of(&m.rows[3], 1), Some(0));
    }

    #[test]
    fn deck_assignment_is_in_the_mapping_file_only_when_it_is_not_the_default() {
        let mut m = Mapping::empty("pad");
        assert!(!m.to_text().contains("decks="), "the default adds no line, so an old file is unchanged");
        m.deck_map = [1, 1, 3, 2];
        let text = m.to_text();
        assert!(text.contains("decks=BBDC\n"), "{text}");
        assert_eq!(Mapping::parse_all(&text)[0].deck_map, [1, 1, 3, 2], "two sides may drive one deck");
        // what is not four letters A to D is ignored: the default stays
        for bad in ["decks=ABC\n", "decks=ABCDE\n", "decks=ABCX\n", "decks=\n", "decks=abcd\n"] {
            let t = format!("name=pad\n{bad}");
            assert_eq!(Mapping::parse_all(&t)[0].deck_map, [0, 1, 2, 3], "{bad:?}");
        }
        // a file saved before the line existed reads as the default
        assert_eq!(Mapping::parse_all("name=old\ncomment=\n")[0].deck_map, [0, 1, 2, 3]);
    }

    #[test]
    fn deck_assignment_does_not_touch_fx_unit_rows() {
        let mut m = Mapping::empty("pad");
        m.deck_map = [3, 2, 1, 0];
        // source: Traktor parity, Controller Manager Assignment Table (an "FX Unit" control's Assignment is an FX Unit 1-4, not a deck); Strategy 30 Nov
        let a = Assign::with(Ctl::FxOn, Target::Deck(1), Mode::Toggle, Combo::new(Key::R));
        assert_eq!(m.deck_of(&a, 0), Some(1));
    }

    #[test]
    fn a_held_key_is_let_go_on_the_deck_it_went_down_on_even_when_the_focus_moved() {
        let mut m = Mapping::empty("k");
        m.rows.push(Assign::with(Ctl::Cue, Target::Global, Mode::Hold, Combo::new(Key::F1)));
        // CUE goes down with deck A in focus; the focus moves to B before the key goes up
        assert_eq!(m.dispatch(Combo::new(Key::F1), true, 0), vec![Effect::Press(Ctl::Cue, Some(0))]);
        assert_eq!(m.dispatch(Combo::new(Key::F1), false, 1), vec![Effect::Release(Ctl::Cue, Some(0))]);
        // release_all (focus lost, device gone) does the same
        m.dispatch(Combo::new(Key::F1), true, 2);
        assert_eq!(m.release_all(3), vec![Effect::Release(Ctl::Cue, Some(2))]);
        // and a mapping edited while the key is down (the row deleted) still lets go
        m.dispatch(Combo::new(Key::F1), true, 1);
        m.rows.clear();
        assert_eq!(m.dispatch(Combo::new(Key::F1), false, 0), vec![Effect::Release(Ctl::Cue, Some(1))]);
    }

    #[test]
    fn default_mapping_dispatches_to_decks() {
        let mut m = Mapping::default_keyboard();
        // Q: Play/Pause on deck A (toggle); Shift+Q on deck C
        assert_eq!(m.dispatch(Combo::new(Key::Q), true, 1), vec![Effect::Toggle(Ctl::PlayPause, Some(0))]);
        assert!(m.dispatch(Combo::new(Key::Q), false, 1).is_empty());
        assert_eq!(m.dispatch(Combo::shift(Key::Q), true, 1), vec![Effect::Toggle(Ctl::PlayPause, Some(2))]);
        m.dispatch(Combo::shift(Key::Q), false, 1);
        // P: deck B; hotcue keys hold
        assert_eq!(m.dispatch(Combo::new(Key::P), true, 0), vec![Effect::Toggle(Ctl::PlayPause, Some(1))]);
        m.dispatch(Combo::new(Key::P), false, 0);
        assert_eq!(m.dispatch(Combo::new(Key::Num7), true, 0), vec![Effect::Press(Ctl::Hotcue(0), Some(1))]);
        assert_eq!(m.dispatch(Combo::new(Key::Num7), false, 0), vec![Effect::Release(Ctl::Hotcue(0), Some(1))]);
        // pressed with Shift (deck D), Shift let go first: the hotcue is still released
        assert_eq!(m.dispatch(Combo::shift(Key::Num7), true, 0), vec![Effect::Press(Ctl::Hotcue(0), Some(3))]);
        assert_eq!(m.dispatch(Combo::new(Key::Num7), false, 0), vec![Effect::Release(Ctl::Hotcue(0), Some(3))]);
        assert_eq!(m.dispatch(Combo::new(Key::S), true, 0), vec![Effect::Trigger(Ctl::LoadSelected, Some(0))]);
        m.dispatch(Combo::new(Key::S), false, 0);
        assert_eq!(m.dispatch(Combo::new(Key::ArrowLeft), true, 0), vec![Effect::Trigger(Ctl::XfaderLeft, None)]);
        // key repeat does nothing more
        assert!(m.dispatch(Combo::new(Key::ArrowLeft), true, 0).is_empty());
        m.dispatch(Combo::new(Key::ArrowLeft), false, 0);
        // nothing assigned
        assert!(m.dispatch(Combo::new(Key::F12), true, 0).is_empty());
        // every deck has transport, loops, hotcues, sync and load
        for d in 0..4 {
            for c in [Ctl::PlayPause, Ctl::Cue, Ctl::Sync, Ctl::LoadSelected, Ctl::LoopActive, Ctl::Hotcue(3)] {
                assert!(m.rows.iter().any(|a| a.ctl == c && a.target == Target::Deck(d) && a.key.is_some()), "{c:?} deck {d}");
            }
        }
    }

    #[test]
    fn modes_modifiers_and_file() {
        let mut m = Mapping::empty("t");
        let mut shiftmod = Assign::new(Ctl::Modifier(0));
        shiftmod.key = Some(Combo::new(Key::Space));
        let mut sync = Assign::new(Ctl::Sync);
        sync.target = Target::DeviceTarget;
        sync.key = Some(Combo::new(Key::B));
        sync.cond[0] = Some((0, 1));
        let mut snap = Assign::new(Ctl::Snap);
        snap.mode = Mode::Direct;
        snap.value = 0.0;
        snap.key = Some(Combo::new(Key::B));
        snap.cond[0] = Some((0, 0));
        m.rows = vec![shiftmod, sync, snap];
        // M1 = 0: B sets SNAP off (Direct 0)
        assert_eq!(m.dispatch(Combo::new(Key::B), true, 3), vec![Effect::Set(Ctl::Snap, None, false)]);
        m.dispatch(Combo::new(Key::B), false, 3);
        // hold Space (M1 = 1): B is Sync on the focused deck, Hold: on while held
        m.dispatch(Combo::new(Key::Space), true, 3);
        assert_eq!(m.mods[0], 1);
        assert_eq!(m.dispatch(Combo::new(Key::B), true, 3), vec![Effect::Set(Ctl::Sync, Some(3), true)]);
        assert_eq!(m.dispatch(Combo::new(Key::B), false, 3), vec![Effect::Set(Ctl::Sync, Some(3), false)]);
        m.dispatch(Combo::new(Key::Space), false, 3);
        assert_eq!(m.mods[0], 0);
        // the file keeps everything
        m.device_target = Some(1);
        m.rows[1].comment = "sync with M1".into();
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].rows, m.rows);
        assert_eq!(back[0].device_target, Some(1));
        let d = Mapping::default_keyboard();
        assert_eq!(Mapping::parse_all(&d.to_text())[0].rows, d.rows);
        assert!(should_dispatch(false, false) && !should_dispatch(true, false) && !should_dispatch(false, true));
    }

    #[test]
    fn browser_fx_and_hotcue_commands_are_assignable() {
        let all = all();
        // HV-054: about 50 browser actions (with Select Up / Down, the Preview Player and the 12
        // Favorites) in the Add In... menu's Browser category
        let browser: Vec<Ctl> = all.iter().copied().filter(|c| c.info().1 == "Browser").collect();
        assert!(browser.len() >= 60, "{}", browser.len());
        for b in BR_ALL {
            assert!(browser.contains(&Ctl::Browser(b)), "{b:?}");
        }
        for need in ["List > Delete", "List > Analyze", "List > Relocate", "List > Edit", "Search > Search the Track Collection", "Tree > Consolidate Playlist", "List > Select All", "List > Select Top", "List > Select Bottom", "Tree > Create Playlist", "Tree > Delete Playlist", "List > Export", "List > Check Consistency", "Favorites > Favorite 12", "Tree > Select Up", "Tree > Select Down"] {
            assert!(browser.iter().any(|c| c.name() == need), "{need}");
        }
        // every control has its own name in the mapping file
        let mut keys = std::collections::HashSet::new();
        for c in &all {
            assert!(keys.insert(c.key()), "{}", c.key());
            assert_eq!(Ctl::from_key(&c.key()), Some(*c));
        }
        assert!(all.contains(&Ctl::DeleteHotcue(7)) && all.contains(&Ctl::FxSelectPrev(2)) && all.contains(&Ctl::FxOn));
        // a key on a browser command triggers it; an FX row acts on its FX Unit; Delete Hotcue on its deck
        let mut m = Mapping::empty("t");
        let mut del = Assign::new(Ctl::Browser(Br::Delete));
        del.key = Some(Combo::new(Key::Delete));
        let mut fx = Assign::new(Ctl::FxOn);
        assert_eq!(fx.target, Target::FxUnit(0));
        assert_eq!(targets_for(Ctl::FxOn), &FX_TARGETS);
        fx.target = Target::FxUnit(2);
        fx.mode = Mode::Toggle;
        fx.key = Some(Combo::new(Key::F3));
        let mut knob = Assign::new(Ctl::FxKnobUp(1));
        knob.target = Target::FxUnit(3);
        knob.key = Some(Combo::new(Key::F4));
        let mut dh = Assign::new(Ctl::DeleteHotcue(2));
        dh.target = Target::Deck(1);
        dh.key = Some(Combo::new(Key::F5));
        m.rows = vec![del, fx, knob, dh];
        assert_eq!(m.dispatch(Combo::new(Key::Delete), true, 0), vec![Effect::Trigger(Ctl::Browser(Br::Delete), None)]);
        assert_eq!(m.dispatch(Combo::new(Key::F3), true, 0), vec![Effect::Toggle(Ctl::FxOn, Some(2))]);
        assert_eq!(m.dispatch(Combo::new(Key::F4), true, 0), vec![Effect::Trigger(Ctl::FxKnobUp(1), Some(3))]);
        assert_eq!(m.dispatch(Combo::new(Key::F5), true, 0), vec![Effect::Trigger(Ctl::DeleteHotcue(2), Some(1))]);
        // the targets survive the file
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].rows, m.rows);
    }

    #[test]
    fn move_cue_beat_tick_and_grid_commands_are_assignable() {
        // HV-020: Move Cue, Beat Tick and the grid functions as Track Deck controls, named as
        // Traktor's Controller Manager lists them (HV-069: x2/3, Move Grid Left / Right and Set
        // Downbeat are Harvesta's own, Traktor has no command for them)
        let all = all();
        for need in [
            "Cue > Move current Hotcue BWD",
            "Cue > Move current Hotcue FWD",
            "Grid > Set Grid Marker",
            "Grid > Delete Grid Marker",
            "Grid > Move Grid Marker BWD",
            "Grid > Move Grid Marker FWD",
            "Grid > BPM x2",
            "Grid > BPM /2",
            "Grid > BPM x2/3",
            "Grid > Move Grid Left",
            "Grid > Move Grid Right",
            "Grid > Set Downbeat",
            "Grid > Reset BPM",
            "Grid > Beat Tap",
            "Grid > BPM Lock On",
            "Grid > Tick On",
        ] {
            let c = all.iter().find(|c| c.name() == need).unwrap_or_else(|| panic!("{need}"));
            assert_eq!(c.info().1, "Track Deck", "{need}");
            assert!(c.is_deck(), "{need}");
            assert_eq!(c.kind(), if need.ends_with(" On") { Kind::State } else { Kind::Trigger }, "{need}");
        }
        // List > Search puts the cursor in the search field
        assert!(all.contains(&Ctl::Browser(Br::Search)) && Ctl::Browser(Br::Search).name() == "List > Search");
        // a key on a deck: the Lock toggles that deck, Set Grid Marker the focused deck; MIDI the same
        let mut m = Mapping::empty("t");
        let mut lock = Assign::new(Ctl::Grid(Gr::Lock));
        lock.target = Target::Deck(1);
        lock.mode = Mode::Toggle;
        lock.key = Some(Combo::new(Key::F6));
        let mut set = Assign::new(Ctl::Grid(Gr::SetMarker));
        set.target = Target::DeviceTarget;
        set.key = Some(Combo::new(Key::F7));
        let mut nudge = Assign::new(Ctl::MoveCueFwd);
        nudge.target = Target::Deck(2);
        nudge.key = Some(Combo::new(Key::F8));
        m.rows = vec![lock, set, nudge];
        assert_eq!(m.dispatch(Combo::new(Key::F6), true, 0), vec![Effect::Toggle(Ctl::Grid(Gr::Lock), Some(1))]);
        assert_eq!(m.dispatch(Combo::new(Key::F7), true, 3), vec![Effect::Trigger(Ctl::Grid(Gr::SetMarker), Some(3))]);
        assert_eq!(m.dispatch(Combo::new(Key::F8), true, 0), vec![Effect::Trigger(Ctl::MoveCueFwd, Some(2))]);
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].rows, m.rows);
        let mut midi = Mapping::generic_midi();
        let mut tick = Assign { midi: Some(crate::midi::MidiSrc::note(0, 40)), ..Assign::new(Ctl::Grid(Gr::Tick)) };
        tick.target = Target::Deck(0);
        tick.mode = Mode::Toggle;
        midi.rows = vec![tick];
        assert_eq!(midi.dispatch_midi("p", crate::midi::MidiSrc::note(0, 40), 127, 0), vec![Effect::Toggle(Ctl::Grid(Gr::Tick), Some(0))]);
    }

    #[test]
    fn generic_midi_rows() {
        use crate::midi::{EncMode, MidiSrc, Port};
        let note = |n| MidiSrc::note(0, n);
        let cc = |n| MidiSrc::cc(0, n);
        let mut m = Mapping::generic_midi();
        assert_eq!(m.device, Device::Midi { input: Port::All, output: Port::None });
        let row = |ctl: Ctl, src: MidiSrc| Assign { midi: Some(src), ..Assign::new(ctl) };
        // buttons: CUE held, PLAY toggled, a Direct fraction on a fader target
        let mut cue = row(Ctl::Cue, note(36));
        cue.target = Target::Deck(0);
        let mut play = row(Ctl::PlayPause, note(37));
        play.mode = Mode::Toggle;
        let mut half = row(Ctl::Volume, note(38));
        half.ctype = CtlType::Button;
        half.value = 0.25;
        // a fader, an inverted knob, an encoder with sensitivity 200 %, the list encoder
        let vol = row(Ctl::Volume, cc(7));
        let mut xf = row(Ctl::Crossfader, cc(8));
        xf.invert = true;
        let mut tempo = row(Ctl::Tempo, cc(9));
        tempo.ctype = CtlType::Encoder;
        tempo.sens = 200.0;
        let mut list = row(Ctl::ListSelect, cc(10));
        list.ctype = CtlType::Encoder;
        list.enc = EncMode::E3F41;
        // M1 held from a pad: SYNC only while it is held
        let mut shift = row(Ctl::Modifier(0), note(40));
        shift.mode = Mode::Hold;
        let mut sync = row(Ctl::Sync, note(41));
        sync.mode = Mode::Toggle;
        sync.cond[0] = Some((0, 1));
        // an LED: PLAY's state out on the same note
        let mut led = Assign::out(Ctl::PlayPause);
        led.midi = Some(note(37));
        led.target = Target::Deck(1);
        m.rows = vec![cue, play, half, vol, xf, tempo, list, shift, sync, led];
        let p = "Launch Control";
        assert_eq!(m.dispatch_midi(p, note(36), 127, 1), vec![Effect::Press(Ctl::Cue, Some(0))]);
        // a second Note On while held does nothing more
        assert!(m.dispatch_midi(p, note(36), 100, 1).is_empty());
        assert_eq!(m.dispatch_midi(p, note(36), 0, 1), vec![Effect::Release(Ctl::Cue, Some(0))]);
        assert_eq!(m.dispatch_midi(p, note(37), 127, 1), vec![Effect::Toggle(Ctl::PlayPause, Some(1))]);
        assert!(m.dispatch_midi(p, note(37), 0, 1).is_empty());
        assert_eq!(m.dispatch_midi(p, note(38), 127, 2), vec![Effect::Value(Ctl::Volume, Some(2), 0.25)]);
        m.dispatch_midi(p, note(38), 0, 2);
        assert_eq!(m.dispatch_midi(p, cc(7), 127, 3), vec![Effect::Value(Ctl::Volume, Some(3), 1.0)]);
        assert_eq!(m.dispatch_midi(p, cc(8), 127, 3), vec![Effect::Value(Ctl::Crossfader, None, 0.0)]);
        assert_eq!(m.dispatch_midi(p, cc(9), 127, 0), vec![Effect::Step(Ctl::Tempo, Some(0), -2.0)]);
        assert_eq!(m.dispatch_midi(p, cc(9), 2, 0), vec![Effect::Step(Ctl::Tempo, Some(0), 4.0)]);
        assert_eq!(m.dispatch_midi(p, cc(10), 66, 0), vec![Effect::Step(Ctl::ListSelect, None, 2.0)]);
        assert!(m.dispatch_midi(p, cc(10), 64, 0).is_empty());
        // modifiers from MIDI
        assert!(m.dispatch_midi(p, note(41), 127, 0).is_empty());
        m.dispatch_midi(p, note(41), 0, 0);
        assert!(m.dispatch_midi(p, note(40), 127, 0).is_empty());
        assert_eq!(m.mods[0], 1);
        assert_eq!(m.dispatch_midi(p, note(41), 127, 0), vec![Effect::Toggle(Ctl::Sync, Some(0))]);
        m.dispatch_midi(p, note(41), 0, 0);
        m.dispatch_midi(p, note(40), 0, 0);
        assert_eq!(m.mods[0], 0);
        // a held button is let go when the device goes away
        m.dispatch_midi(p, note(36), 127, 0);
        assert_eq!(m.release_all(0), vec![Effect::Release(Ctl::Cue, Some(0))]);
        // Out rows are not inputs, and are listed for the LEDs
        assert_eq!(m.out_rows(0), vec![(9, Ctl::PlayPause, Some(1), note(37), false)]);
        // the In-Port picks the port; a keyboard mapping takes no MIDI
        m.device = Device::Midi { input: Port::Name("Other".into()), output: Port::Name(p.into()) };
        assert!(m.dispatch_midi(p, note(37), 127, 0).is_empty());
        assert!(Mapping::default_keyboard().dispatch_midi(p, note(37), 127, 0).is_empty());
        assert_eq!(m.out_port(), Port::Name(p.into()));
        // the file keeps the device and every MIDI field
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].device, m.device);
        assert_eq!(back[0].rows, m.rows);
        // a row from before HV-010 still reads, as an In row of its kind
        let old = Mapping::parse_all("name=k\nrow=Mixer/Volume Adjust\tDevice Target\tDirect\t1\tF1\t\t\t\n");
        assert_eq!(old[0].rows[0].io, Io::In);
        assert_eq!(old[0].rows[0].ctype, CtlType::FaderKnob);
        assert_eq!(old[0].device, Device::Keyboard);
        // keys on a fader target: Direct value, Inc / Dec steps, Reset
        let mut k = Mapping::empty("k");
        for (key, mode) in [(Key::F1, Mode::Direct), (Key::F2, Mode::Inc), (Key::F3, Mode::Dec), (Key::F4, Mode::Reset)] {
            let mut a = Assign::new(Ctl::FxDryWet);
            a.mode = mode;
            a.value = 0.5;
            a.target = Target::FxUnit(1);
            a.key = Some(Combo::new(key));
            k.rows.push(a);
        }
        let mut out = Vec::new();
        for key in [Key::F1, Key::F2, Key::F3, Key::F4] {
            out.extend(k.dispatch(Combo::new(key), true, 0));
            k.dispatch(Combo::new(key), false, 0);
        }
        assert_eq!(out, vec![Effect::Value(Ctl::FxDryWet, Some(1), 0.5), Effect::Step(Ctl::FxDryWet, Some(1), 1.0), Effect::Step(Ctl::FxDryWet, Some(1), -1.0), Effect::Reset(Ctl::FxDryWet, Some(1))]);
        assert_eq!(Mode::for_ctl(Ctl::FxDryWet), &[Mode::Direct, Mode::Inc, Mode::Dec, Mode::Reset]);
        assert_eq!(Ctl::Volume.default_value(), Some(1.0));
        assert!(Ctl::ListSelect.stepped() && !Ctl::Volume.stepped());
    }

    /// HV-106: a Soft Takeover row sets its parameter only once the control is at it.
    #[test]
    fn soft_takeover_waits_for_the_knob_to_reach_the_value() {
        let cc = |n| MidiSrc::cc(0, n);
        let mut m = Mapping::generic_midi();
        let mut soft = Assign { midi: Some(cc(7)), soft: true, ..Assign::new(Ctl::Volume) };
        soft.target = Target::Deck(0);
        let hard = Assign { midi: Some(cc(8)), target: Target::Deck(0), ..Assign::new(Ctl::Volume) };
        m.rows = vec![soft, hard];
        let p = "x";
        // the deck's volume is 0.8; the knob sits at 0.2 (25/127)
        let param = std::cell::Cell::new(0.8f32);
        let cur = |_: Ctl, _: usize| Some(param.get());
        let eff = |m: &mut Mapping, n: u8, v: u8| m.dispatch_midi_cur(p, cc(n), v, 0, &cur);
        assert!(eff(&mut m, 7, 25).is_empty(), "far below: no jump");
        assert!(eff(&mut m, 7, 60).is_empty(), "still below");
        assert!(eff(&mut m, 7, 90).is_empty(), "0.71, not yet");
        // it reaches 0.8 (within 3 %), takes over, and then follows
        let e = eff(&mut m, 7, 101);
        assert!(matches!(e.as_slice(), [Effect::Value(Ctl::Volume, Some(0), v)] if (v - 101.0 / 127.0).abs() < 1e-6), "{e:?}");
        param.set(101.0 / 127.0);
        assert_eq!(eff(&mut m, 7, 110).len(), 1, "it goes on following");
        param.set(110.0 / 127.0);
        // the parameter is moved on the screen: the knob does not drag it back until it passes it
        param.set(0.2);
        assert!(eff(&mut m, 7, 120).is_empty(), "the knob is far from where the screen put it");
        assert!(eff(&mut m, 7, 100).is_empty());
        assert!(eff(&mut m, 7, 20).len() == 1, "it crossed the value (from above to below): taken over");
        // a row without Soft Takeover always sets it
        assert_eq!(eff(&mut m, 8, 5).len(), 1);
        assert_eq!(eff(&mut m, 8, 120).len(), 1);
        // with no value to compare (dispatch_midi), a soft row passes as before
        assert_eq!(m.dispatch_midi(p, cc(7), 30, 0).len(), 1);
        // an inverted soft knob compares what it would set
        m.rows[0].invert = true;
        m.takeover.clear();
        param.set(0.5);
        assert!(eff(&mut m, 7, 20).is_empty(), "inverted 20 sets 0.84, far from 0.5");
        assert_eq!(eff(&mut m, 7, 64).len(), 1, "inverted 64 sets 0.5: at the value");
    }

    /// HV-107: a pitch bend fader has 16384 steps with its centre at 8192, a CC fader keeps its 128.
    #[test]
    fn hv107_pitch_bend_makes_a_fader_in_16384_steps_and_a_cc_stays_as_it_was() {
        use crate::midi::{MidiSrc, SrcKind, decode14};
        let bend = MidiSrc { kind: SrcKind::PitchBend, ch: 0, num: 0 };
        let mut m = Mapping::empty("pb");
        m.device = Device::Midi { input: Port::All, output: Port::All };
        m.rows = vec![
            Assign { midi: Some(bend), ..Assign::new(Ctl::Tempo) },
            Assign { midi: Some(MidiSrc::cc(0, 7)), ..Assign::new(Ctl::Volume) },
        ];
        let val = |m: &mut Mapping, src: MidiSrc, v7: u8, v14: u16| -> f32 {
            match m.dispatch_midi_cur14("p", src, v7, v14, 0, &|_, _| None).as_slice() {
                [Effect::Value(_, _, v)] => *v,
                other => panic!("{other:?}"),
            }
        };
        // the message's two bytes make the 14 bits (LSB first): 8192 is LSB 0, MSB 64
        assert_eq!(decode14(0xE0, 0, 64), 8192);
        assert_eq!(decode14(0xE0, 127, 127), 16383);
        assert_eq!(decode14(0xE0, 1, 0), 1);
        assert_eq!(decode14(0xB0, 7, 100), 100);
        assert_eq!(decode14(0x90, 60, 90), 90);
        // the full range, the centre and single steps
        assert_eq!(val(&mut m, bend, 0, 0), 0.0);
        assert_eq!(val(&mut m, bend, 127, 16383), 1.0);
        assert!((val(&mut m, bend, 64, 8192) - 0.5).abs() < 1e-4, "the centre");
        let (a, b) = (val(&mut m, bend, 64, 8192), val(&mut m, bend, 64, 8193));
        assert!(b > a && (b - a - 1.0 / 16383.0).abs() < 1e-7, "one step apart: {a} {b}");
        // 7 bits would not tell these apart: both have the MSB 64
        assert_eq!(val(&mut m, bend, 64, 8192 + 100) > val(&mut m, bend, 64, 8192 + 99), true);
        // a CC fader: 7 bits exactly as before, whether the 14-bit value is given or not
        for v in [0u8, 1, 64, 100, 127] {
            let old = m.dispatch_midi_cur("p", MidiSrc::cc(0, 7), v, 0, &|_, _| None);
            assert_eq!(old, vec![Effect::Value(Ctl::Volume, Some(0), v as f32 / 127.0)]);
            assert_eq!(m.dispatch_midi_cur14("p", MidiSrc::cc(0, 7), v, v as u16, 0, &|_, _| None), old);
        }
    }

    #[test]
    fn soft_takeover_is_saved_and_old_files_have_none() {
        let mut m = Mapping::generic_midi();
        m.name = "Soft".into();
        m.rows = vec![Assign { midi: Some(MidiSrc::cc(0, 7)), soft: true, ..Assign::new(Ctl::Volume) }, Assign { midi: Some(MidiSrc::cc(0, 8)), ..Assign::new(Ctl::Gain) }];
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back.len(), 1);
        assert!(back[0].rows[0].soft && !back[0].rows[1].soft);
        // a file written before HV-106: 14 fields, no soft (and no 14-bit field after it)
        let old = m.to_text().lines().map(|l| if l.starts_with("row=") { l.rsplit_once('\t').unwrap().0.rsplit_once('\t').unwrap().0.to_string() } else { l.to_string() }).collect::<Vec<_>>().join("\n");
        let old = Mapping::parse_all(&old);
        assert!(old[0].rows.iter().all(|r| !r.soft));
        assert_eq!(old[0].rows[0].ctl, Ctl::Volume);
    }

    /// HV-107: a 14-bit fader is its MSB and the LSB on the CC 32 above (channel and all).
    #[test]
    fn a_14_bit_fader_reads_msb_and_lsb() {
        let cc = |ch, n| MidiSrc::cc(ch, n);
        let mut m = Mapping::generic_midi();
        let mut tempo = Assign { midi: Some(cc(0, 0x00)), bits14: true, ..Assign::new(Ctl::Tempo) };
        tempo.target = Target::Deck(0);
        let seven = Assign { midi: Some(cc(0, 0x01)), target: Target::Deck(0), ..Assign::new(Ctl::Volume) };
        m.rows = vec![tempo, seven];
        assert_eq!(m.rows[0].lsb_src(), Some(cc(0, 0x20)));
        let p = "ddj";
        let val = |e: Vec<Effect>| match e.as_slice() {
            [Effect::Value(Ctl::Tempo, Some(0), v)] => *v,
            other => panic!("{other:?}"),
        };
        // the unit sends the MSB, then the LSB, for every move
        m.dispatch_midi(p, cc(0, 0x00), 64, 0);
        let mid = val(m.dispatch_midi(p, cc(0, 0x20), 0, 0));
        assert!((mid - 8192.0 / 16383.0).abs() < 1e-6, "{mid}");
        // the LSB alone is one step of 1/16383 (a 7-bit read has steps of 1/127)
        let up = val(m.dispatch_midi(p, cc(0, 0x20), 1, 0));
        assert!((up - mid - 1.0 / 16383.0).abs() < 1e-6 && up - mid < 1.0 / 127.0 / 100.0);
        // the ends
        m.dispatch_midi(p, cc(0, 0x00), 127, 0);
        assert_eq!(val(m.dispatch_midi(p, cc(0, 0x20), 127, 0)), 1.0);
        m.dispatch_midi(p, cc(0, 0x00), 0, 0);
        assert_eq!(val(m.dispatch_midi(p, cc(0, 0x20), 0, 0)), 0.0);
        // the MSB alone also moves it (a device that sends no LSB, or the first message of a move)
        assert_eq!(val(m.dispatch_midi(p, cc(0, 0x00), 127, 0)), 127.0 * 128.0 / 16383.0);
        // another channel's LSB, and the LSB number of a row that is not 14-bit, are not heard
        assert!(m.dispatch_midi(p, cc(1, 0x20), 5, 0).is_empty());
        assert!(m.dispatch_midi(p, cc(0, 0x21), 5, 0).is_empty(), "CC 0x21 is the LSB of a 7-bit row's MSB: not its business");
        // a CC from 96 up has no LSB partner
        let high = Assign { midi: Some(cc(0, 100)), bits14: true, ..Assign::new(Ctl::Volume) };
        assert_eq!(high.lsb_src(), None);
        // saved and read back; an older file (no such field) is 7-bit
        m.name = "D".into();
        let back = Mapping::parse_all(&m.to_text());
        assert!(back[0].rows[0].bits14 && !back[0].rows[1].bits14);
        let old = m.to_text().lines().map(|l| if l.starts_with("row=") { l.rsplit_once('\t').unwrap().0.to_string() } else { l.to_string() }).collect::<Vec<_>>().join("\n");
        assert!(Mapping::parse_all(&old)[0].rows.iter().all(|r| !r.bits14));
        // with Soft Takeover the 14-bit value is what is compared
        m.rows[0].soft = true;
        m.takeover.clear();
        let cur = |_: Ctl, _: usize| Some(0.9f32);
        m.dispatch_midi_cur(p, cc(0, 0x00), 10, 0, &cur);
        assert!(m.dispatch_midi_cur(p, cc(0, 0x20), 0, 0, &cur).is_empty(), "10 of 127 is far from 0.9");
        m.dispatch_midi_cur(p, cc(0, 0x00), 115, 0, &cur);
        assert_eq!(m.dispatch_midi_cur(p, cc(0, 0x20), 0, 0, &cur).len(), 1, "115/127 = 0.905: taken over");
    }

    /// HV-107: Mixxx's relative modes are the two Traktor has, with Invert: diff and hercjog read
    /// 7Fh/01h (forward 1.., back 127..), rot64 reads 3Fh/41h (65.. forward, 63.. back), and rot64_inv
    /// is 3Fh/41h inverted.
    #[test]
    fn the_relative_modes_of_the_mappings_are_the_two_traktor_modes() {
        // diff / hercjog: two's complement around 0 (hercjog's boundary is at 64 as 7Fh/01h's)
        for (v, want) in [(1u8, 1), (3, 3), (63, 63), (127, -1), (125, -3), (65, -63), (0, 0)] {
            assert_eq!(EncMode::E7F01.delta(v), want, "7Fh/01h {v}");
        }
        // rot64: 64 is still
        for (v, want) in [(65u8, 1), (66, 2), (63, -1), (62, -2), (64, 0), (127, 63), (0, -64)] {
            assert_eq!(EncMode::E3F41.delta(v), want, "3Fh/41h {v}");
        }
        // rot64_inv: the same, turned round by the row's Invert
        let fwd = Assign { ctype: CtlType::Encoder, enc: EncMode::E3F41, ..Assign::new(Ctl::Tempo) };
        let inv = Assign { invert: true, ..fwd.clone() };
        assert_eq!(fwd.steps(EncMode::E3F41.delta(66) as f32), -inv.steps(EncMode::E3F41.delta(66) as f32));
        assert!(fwd.steps(2.0) > 0.0);
    }
}
