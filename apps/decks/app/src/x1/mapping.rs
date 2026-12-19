use super::*;

// ---- settings (Preferences > Traktor X1) ---------------------------------------------------------

/// Preferences > Traktor X1 > Page/Layer Switches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerMode {
    Hold,
    Toggle,
}
impl LayerMode {
    pub fn id(self) -> &'static str {
        match self {
            LayerMode::Hold => "hold",
            LayerMode::Toggle => "toggle",
        }
    }
    pub(crate) fn from_id(s: &str) -> Option<LayerMode> {
        match s {
            "hold" => Some(LayerMode::Hold),
            "toggle" => Some(LayerMode::Toggle),
            _ => None,
        }
    }
}

pub fn led_level(pct: u32) -> u8 {
    ((127 * pct.min(100) + 50) / 100) as u8
}

/// The deck pairs Default Setups offers (Traktor's DefaultMapping value 0-3).
pub const PAIR_CHOICES: [[usize; 2]; 4] = [[0, 1], [2, 3], [0, 2], [1, 3]];

/// Knob calibration of one unit: per knob (in `Knob::index` order) the low and high end it reaches.
pub type Calib = [(f32, f32); 8];
pub const CALIB_NONE: Calib = [(0.0, 1.0); 8];

/// The Traktor X1 Preferences page: what Traktor keeps in DeviceIO.KontrolX1.* (the user's
/// Traktor 3.11.1: ModMode.Shift 0 = Hold, ModMode.Hotcue 1 = Toggle, LED.Brightness 100,
/// LED.Brightness.Off 10, DefaultMapping.1st 2 = A+C, .2nd 3 = B+D).
#[derive(Clone, PartialEq, Debug)]
pub struct X1Settings {
    pub shift_mode: LayerMode,
    pub hotcue_mode: LayerMode,
    /// On-State and Off-State Brightness, percent.
    pub led_on: u32,
    pub led_off: u32,
    /// Default Setups: the decks of the 1st and the 2nd X1 (left half, right half).
    pub first: [usize; 2],
    pub second: [usize; 2],
    /// Which unit (serial) is the 1st and which the 2nd.
    pub units: [Option<String>; 2],
    /// Effect Knobs > Calibration, per serial.
    pub calib: Vec<(String, Calib)>,
}

impl Default for X1Settings {
    fn default() -> Self {
        X1Settings {
            shift_mode: LayerMode::Hold,
            hotcue_mode: LayerMode::Toggle,
            led_on: 100,
            led_off: 10,
            first: UNIT_PAIRS[0].1,
            second: UNIT_PAIRS[1].1,
            units: [Some(UNIT_PAIRS[0].0.to_string()), Some(UNIT_PAIRS[1].0.to_string())],
            calib: Vec::new(),
        }
    }
}

impl X1Settings {
    /// Decks for a unit: the 1st or 2nd unit's setup; another unit gets the setup no other unit
    /// has taken.
    pub fn decks_for(&self, serial: &str, taken: &[[usize; 2]]) -> [usize; 2] {
        let pairs = [self.first, self.second];
        for (i, u) in self.units.iter().enumerate() {
            if u.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(serial)) {
                return pairs[i];
            }
        }
        pairs.iter().copied().find(|p| !taken.contains(p)).unwrap_or(pairs[0])
    }
    pub fn calib_of(&self, serial: &str) -> Calib {
        self.calib.iter().find(|(s, _)| s.eq_ignore_ascii_case(serial)).map(|(_, c)| *c).unwrap_or(CALIB_NONE)
    }
    pub fn set_calib(&mut self, serial: &str, c: Calib) {
        self.calib.retain(|(s, _)| !s.eq_ignore_ascii_case(serial));
        if c != CALIB_NONE {
            self.calib.push((serial.to_ascii_uppercase(), c));
        }
    }
    /// Default Setups > Restore: 1st X1 A+C, 2nd X1 B+D.
    pub fn restore_setups(&mut self) {
        self.first = UNIT_PAIRS[0].1;
        self.second = UNIT_PAIRS[1].1;
    }
    /// Default Setups > Swap: the two units change places (each drives the other's decks).
    pub fn swap_units(&mut self) {
        self.units.swap(0, 1);
    }
    pub fn to_text(&self) -> String {
        let mut t = String::from("# DECKS Kontrol X1 MK1 preferences v1\n");
        t += &format!("shift={}\nhotcue={}\nled_on={}\nled_off={}\n", self.shift_mode.id(), self.hotcue_mode.id(), self.led_on, self.led_off);
        t += &format!("first={},{}\nsecond={},{}\n", self.first[0], self.first[1], self.second[0], self.second[1]);
        for (i, u) in self.units.iter().enumerate() {
            t += &format!("unit{}={}\n", i + 1, u.as_deref().unwrap_or(""));
        }
        for (s, c) in &self.calib {
            let v: Vec<String> = c.iter().map(|(lo, hi)| format!("{lo:.4}:{hi:.4}")).collect();
            t += &format!("calib.{s}={}\n", v.join(","));
        }
        t
    }
    /// Unknown or broken lines keep their default.
    pub fn parse(text: &str) -> X1Settings {
        let mut s = X1Settings::default();
        let pair = |v: &str| -> Option<[usize; 2]> {
            let mut it = v.split(',').map(|x| x.trim().parse::<usize>().ok().filter(|&d| d < NDECKS));
            Some([it.next()??, it.next()??])
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "shift" => s.shift_mode = LayerMode::from_id(v).unwrap_or(s.shift_mode),
                "hotcue" => s.hotcue_mode = LayerMode::from_id(v).unwrap_or(s.hotcue_mode),
                "led_on" => s.led_on = v.parse::<u32>().map(|x| x.min(100)).unwrap_or(s.led_on),
                "led_off" => s.led_off = v.parse::<u32>().map(|x| x.min(100)).unwrap_or(s.led_off),
                "first" => s.first = pair(v).unwrap_or(s.first),
                "second" => s.second = pair(v).unwrap_or(s.second),
                "unit1" | "unit2" => {
                    let i = if k == "unit1" { 0 } else { 1 };
                    s.units[i] = (!v.is_empty()).then(|| v.to_ascii_uppercase());
                }
                _ => {
                    if let Some(serial) = k.strip_prefix("calib.") {
                        let mut c = CALIB_NONE;
                        let mut ok = true;
                        for (i, p) in v.split(',').enumerate().take(8) {
                            match p.split_once(':').and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))) {
                                Some(x) => c[i] = x,
                                None => ok = false,
                            }
                        }
                        if ok {
                            s.set_calib(serial, c);
                        }
                    }
                }
            }
        }
        s
    }
}

// ---- controls, layers and jobs ---------------------------------------------------------------------

/// What a control sends: a button, an encoder turn or a knob position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Button,
    Encoder,
    Knob,
}

/// One control of the unit (an encoder is two: its turn and its push button).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Control {
    Button(Button),
    Encoder(Encoder),
    Knob(Knob),
}

/// Every control, left half then right half, then SHIFT and HOTCUE.
pub fn all_controls() -> Vec<Control> {
    let mut v = Vec::new();
    for s in [LEFT, RIGHT] {
        v.push(Control::Knob(Knob::DryWet(s)));
        v.extend((0..3).map(|i| Control::Knob(Knob::Fx(s, i))));
        v.push(Control::Button(Button::FxOn(s)));
        v.extend((0..3).map(|i| Control::Button(Button::Fx(s, i))));
        v.extend((0..2).map(|i| Control::Button(Button::Assign(s, i))));
        v.push(Control::Encoder(Encoder::Browse(s)));
        v.push(Control::Button(Button::BrowsePush(s)));
        v.push(Control::Encoder(Encoder::Loop(s)));
        v.push(Control::Button(Button::LoopPush(s)));
        v.extend(TRANSPORT.iter().map(|&t| Control::Button(Button::Transport(s, t))));
    }
    v.push(Control::Button(Button::Shift));
    v.push(Control::Button(Button::Hotcue));
    v
}

impl Control {
    pub fn kind(self) -> Kind {
        match self {
            Control::Button(_) => Kind::Button,
            Control::Encoder(_) => Kind::Encoder,
            Control::Knob(_) => Kind::Knob,
        }
    }
    /// The half whose deck and FX unit the control drives (SHIFT counts as left, HOTCUE as right).
    pub fn side(self) -> Side {
        let s = match self {
            Control::Button(b) => match b {
                Button::FxOn(s) | Button::Fx(s, _) | Button::Assign(s, _) | Button::Transport(s, _) | Button::BrowsePush(s) | Button::LoopPush(s) => s,
                Button::Shift => LEFT,
                Button::Hotcue => RIGHT,
            },
            Control::Encoder(Encoder::Browse(s) | Encoder::Loop(s)) => s,
            Control::Knob(Knob::DryWet(s) | Knob::Fx(s, _)) => s,
        };
        s.min(1)
    }
    /// The name printed on the unit.
    pub fn label(self) -> String {
        match self {
            Control::Knob(Knob::DryWet(_)) => "DRY/WET".into(),
            Control::Knob(Knob::Fx(_, i)) => format!("KNOB {}", i + 1),
            Control::Button(b) => match b {
                Button::FxOn(_) => "ON".into(),
                Button::Fx(_, i) => format!("BUTTON {}", i + 1),
                Button::Assign(_, i) => format!("FX {}", i + 1),
                Button::BrowsePush(_) => "BROWSE push".into(),
                Button::LoopPush(_) => "LOOP push".into(),
                Button::Shift => "SHIFT".into(),
                Button::Hotcue => "HOTCUE".into(),
                Button::Transport(_, t) => ["IN", "OUT", "< BEAT", "BEAT >", "CUE", "CUP", "PLAY", "SYNC"][t.hotcue()].into(),
            },
            Control::Encoder(Encoder::Browse(_)) => "BROWSE turn".into(),
            Control::Encoder(Encoder::Loop(_)) => "LOOP turn".into(),
        }
    }
    /// "Left PLAY", for lists and messages.
    pub fn name(self) -> String {
        match self {
            Control::Button(Button::Shift | Button::Hotcue) => self.label(),
            _ => format!("{} {}", if self.side() == LEFT { "Left" } else { "Right" }, self.label()),
        }
    }
    /// The id in the mapping file: "L.PLAY", "R.FX2", "SHIFT".
    pub fn id(self) -> String {
        let core = match self {
            Control::Knob(Knob::DryWet(_)) => "DW".to_string(),
            Control::Knob(Knob::Fx(_, i)) => format!("K{}", i + 1),
            Control::Button(b) => match b {
                Button::FxOn(_) => "ON".into(),
                Button::Fx(_, i) => format!("B{}", i + 1),
                Button::Assign(_, i) => format!("FX{}", i + 1),
                Button::BrowsePush(_) => "LOAD".into(),
                Button::LoopPush(_) => "LOOPPUSH".into(),
                Button::Shift => return "SHIFT".into(),
                Button::Hotcue => return "HOTCUE".into(),
                Button::Transport(_, t) => ["IN", "OUT", "BEATBACK", "BEATFWD", "CUE", "CUP", "PLAY", "SYNC"][t.hotcue()].into(),
            },
            Control::Encoder(Encoder::Browse(_)) => "BROWSE".into(),
            Control::Encoder(Encoder::Loop(_)) => "LOOP".into(),
        };
        format!("{}.{core}", if self.side() == LEFT { "L" } else { "R" })
    }
    pub fn from_id(s: &str) -> Option<Control> {
        all_controls().into_iter().find(|c| c.id() == s)
    }
}

/// The unit's layers: SHIFT and HOTCUE are software layers kept per unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Layer {
    #[default]
    Normal,
    Shift,
    Hotcue,
    HotcueShift,
}
pub const LAYERS: [Layer; 4] = [Layer::Normal, Layer::Shift, Layer::Hotcue, Layer::HotcueShift];
impl Layer {
    pub fn of(shift: bool, hotcue: bool) -> Layer {
        match (hotcue, shift) {
            (false, false) => Layer::Normal,
            (false, true) => Layer::Shift,
            (true, false) => Layer::Hotcue,
            (true, true) => Layer::HotcueShift,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Layer::Normal => "Normal",
            Layer::Shift => "SHIFT",
            Layer::Hotcue => "HOTCUE",
            Layer::HotcueShift => "HOTCUE + SHIFT",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Layer::Normal => "normal",
            Layer::Shift => "shift",
            Layer::Hotcue => "hotcue",
            Layer::HotcueShift => "hotcue+shift",
        }
    }
    pub(crate) fn from_id(s: &str) -> Option<Layer> {
        LAYERS.into_iter().find(|l| l.id() == s)
    }
    /// A control with no job of its own in this layer does its job of this layer: HOTCUE changes
    /// only what it is given (the bottom buttons), the rest does its Normal / SHIFT job.
    pub fn fallback(self) -> Option<Layer> {
        match self {
            Layer::Hotcue => Some(Layer::Normal),
            Layer::HotcueShift => Some(Layer::Shift),
            _ => None,
        }
    }
}

/// What a control does. Deck and FX jobs act on the control's half: its deck and its FX unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Job {
    Nothing,
    /// The layer keys (Normal layer only; they work the same in every layer).
    ShiftKey,
    HotcueKey,
    Play,
    Cue,
    Cup,
    Sync,
    /// The deck's TAP (the GRID page's TAP: the BPM after the fourth tap).
    Tap,
    KeyLock,
    /// IN: loop in, IN again before OUT cancels.
    LoopIn,
    /// OUT: loop out after IN, otherwise an automatic loop of the selected size.
    LoopOut,
    /// Exactly 1 beat back / forward (the X1 MK1's BEAT buttons, as Traktor's default mapping).
    BeatJumpBack,
    BeatJumpFwd,
    /// HV-167: "Beatjump by move size": the deck's MOVE page size, for any button.
    MoveJumpBack,
    MoveJumpFwd,
    JumpStart,
    PrevCue,
    NextCue,
    TempoDown,
    TempoUp,
    BendDown,
    BendUp,
    /// HV-129: shift the deck's key to fit the playing deck (no default place on the X1).
    KeyMatch,
    /// Hotcue 1-8 (0-7).
    Hotcue(u8),
    DeleteHotcue(u8),
    Load,
    /// LOOP push: a loop of the selected size, or off when one runs (HV-018).
    LoopPush,
    LoopActive,
    SetMaster,
    Snap,
    Quant,
    /// HV-136: the dark-booth display mode on / off.
    DarkBooth,
    /// HV-136: while held, the cheat sheet is shown.
    CheatSheet,
    /// HV-168: toggles the Cue stab mode (on = Glide).
    CueStabGlide,
    OnlyBrowser,
    /// The half's deck on FX unit 1-2 of its block (0-1).
    FxAssign(u8),
    FxOn,
    /// Group mode: slot 1-3 on/off; Single mode: the effect's button 1-3.
    FxButton(u8),
    /// The next effect of the FX Pre-Selection: Group mode in slot 1-3, Single mode the effect.
    NextEffect(u8),
    // encoders
    Browse,
    Seek,
    LoopSize,
    LoopMove,
    /// Grid > BPM Adjust of the half's deck (HV-020): the GRID page's BPM - / + per detent.
    BpmAdjust,
    // knobs
    DryWet,
    /// Group mode: slot 1-3's amount; Single mode: the effect's knob 1-3.
    FxKnob(u8),
    /// A browser command (HV-054), as on the keyboard (its "Browser" controls).
    Command(Ctl),
    /// A cue or grid command of the half's deck (HV-020), as on the keyboard: Move Cue and the
    /// Grid > controls (TAP is `Tap`).
    DeckCommand(Ctl),
    /// HV-081 step 5: a knob on a stem of the half's deck (Volume, Filter, FX Amount of stem 1-4).
    DeckKnob(Ctl),
}

pub fn all_jobs() -> Vec<Job> {
    use Job::*;
    let mut v = vec![Nothing, ShiftKey, HotcueKey, Play, Cue, Cup, Sync, Tap, KeyLock, LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd, MoveJumpBack, MoveJumpFwd, JumpStart, PrevCue, NextCue, TempoDown, TempoUp, BendDown, BendUp, KeyMatch];
    v.extend((0..8).map(Hotcue));
    v.extend((0..8).map(DeleteHotcue));
    v.extend([Load, LoopPush, LoopActive, SetMaster, Snap, Quant, CueStabGlide, DarkBooth, CheatSheet, OnlyBrowser]);
    v.extend((0..2).map(FxAssign));
    v.push(FxOn);
    v.extend((0..3).map(FxButton));
    v.extend((0..3).map(NextEffect));
    v.extend([Browse, Seek, LoopSize, LoopMove, BpmAdjust, DryWet]);
    v.extend((0..3).map(FxKnob));
    v.extend(crate::keyboard::all().into_iter().filter(|c| c.info().1 == "Browser" && c.kind() != crate::keyboard::Kind::Continuous).map(Command));
    v.extend(deck_commands().into_iter().map(DeckCommand));
    v.extend(stem_knobs().into_iter().map(DeckKnob));
    v
}

/// HV-081 step 5: the stem knobs an X1 knob can be given.
pub fn stem_knobs() -> Vec<Ctl> {
    [Ctl::StemVolume, Ctl::StemFilter, Ctl::StemFxAmount].into_iter().flat_map(|f| (0..4).map(f)).collect()
}

/// A stem knob's value now on deck `d`.
pub fn stem_value(eng: &Engine, d: usize, c: Ctl) -> Option<f32> {
    let st = &eng.decks[d.min(eng.decks.len() - 1)].stem;
    Some(match c {
        Ctl::StemVolume(n) => st[(n as usize).min(3)].volume,
        Ctl::StemFilter(n) => st[(n as usize).min(3)].filter,
        Ctl::StemFxAmount(n) => st[(n as usize).min(3)].fx_send,
        _ => return None,
    })
}

/// The deck commands an X1 button can be given (HV-020): Move Cue BWD / FWD and the Grid >
/// controls but Beat Tap, which is the `Tap` job.
pub fn deck_commands() -> Vec<Ctl> {
    use crate::keyboard::{GR_ALL, Gr};
    let mut v = vec![Ctl::MoveCueBwd, Ctl::MoveCueFwd];
    v.extend(GR_ALL.iter().filter(|&&g| g != Gr::Tap).map(|&g| Ctl::Grid(g)));
    // HV-081 step 5: the deck's flavour and its stems' switches
    v.push(Ctl::StemDeck);
    for f in [Ctl::StemMute, Ctl::StemFilterOn, Ctl::StemFxOn] {
        v.extend((0..4).map(f));
    }
    v
}

impl Job {
    /// The kind of control the job needs (`None`: any).
    pub fn kind(self) -> Option<Kind> {
        match self {
            Job::Nothing => None,
            Job::Browse | Job::Seek | Job::LoopSize | Job::LoopMove | Job::BpmAdjust => Some(Kind::Encoder),
            Job::DryWet | Job::FxKnob(_) | Job::DeckKnob(_) => Some(Kind::Knob),
            _ => Some(Kind::Button),
        }
    }
    pub fn is_key(self) -> bool {
        matches!(self, Job::ShiftKey | Job::HotcueKey)
    }
    /// Acts on the whole app, not on the half's deck or FX unit.
    pub fn global(self) -> bool {
        matches!(self, Job::Snap | Job::Quant | Job::CueStabGlide | Job::DarkBooth | Job::CheatSheet | Job::OnlyBrowser | Job::Browse | Job::Command(_))
    }
    /// Traktor's default puts this job on both halves (two controls with it are no clash).
    pub(crate) fn shared_ok(self) -> bool {
        matches!(self, Job::OnlyBrowser | Job::Browse)
    }
    /// Jobs a control can be given in a layer (the layer keys only in Normal).
    pub fn choices(kind: Kind, layer: Layer) -> Vec<Job> {
        all_jobs().into_iter().filter(|j| j.kind().is_none_or(|k| k == kind) && (!j.is_key() || layer == Layer::Normal)).collect()
    }
    pub fn name(self) -> String {
        use Job::*;
        match self {
            Nothing => "Nothing".into(),
            ShiftKey => "SHIFT layer key".into(),
            HotcueKey => "HOTCUE layer key".into(),
            Play => "Play / Pause".into(),
            Cue => "Cue".into(),
            Cup => "Cue Play (CUP)".into(),
            Sync => "Sync".into(),
            Tap => "Tap tempo".into(),
            KeyLock => "Key Lock".into(),
            LoopIn => "Loop In".into(),
            LoopOut => "Loop Out / auto loop".into(),
            BeatJumpBack => "Beat Jump back".into(),
            BeatJumpFwd => "Beat Jump forward".into(),
            MoveJumpBack => "Beatjump by move size, back".into(),
            MoveJumpFwd => "Beatjump by move size, forward".into(),
            JumpStart => "Jump to track start".into(),
            PrevCue => "Previous Cue".into(),
            NextCue => "Next Cue".into(),
            TempoDown => "Tempo down".into(),
            TempoUp => "Tempo up".into(),
            BendDown => "Tempo Bend down".into(),
            BendUp => "Tempo Bend up".into(),
            KeyMatch => "Key Match (fit the playing deck)".into(),
            Hotcue(n) => format!("Hotcue {}", n + 1),
            DeleteHotcue(n) => format!("Delete Hotcue {}", n + 1),
            Load => "Load selected track".into(),
            LoopPush => "Loop (selected size / off)".into(),
            LoopActive => "Loop Active".into(),
            SetMaster => "Set as Tempo Master".into(),
            Snap => "Snap".into(),
            DarkBooth => "Dark booth on / off".into(),
            CheatSheet => "Cheat sheet (hold)".into(),
            CueStabGlide => "Cue stab: Glide on / off".into(),
            Quant => "Quantize".into(),
            OnlyBrowser => "Only Browser".into(),
            FxAssign(i) => format!("FX unit {} assign", i + 1),
            FxOn => "FX unit ON".into(),
            FxButton(i) => format!("FX button {}", i + 1),
            NextEffect(i) => format!("Next effect (slot {})", i + 1),
            Browse => "Browse list".into(),
            Seek => "Seek".into(),
            LoopSize => "Loop size".into(),
            LoopMove => "Loop move".into(),
            BpmAdjust => "Grid BPM adjust".into(),
            DryWet => "FX Dry/Wet".into(),
            FxKnob(i) => format!("FX knob {}", i + 1),
            Command(c) => format!("Browser: {}", c.name()),
            DeckCommand(c) => format!("Deck: {}", c.name()),
            DeckKnob(c) => format!("Deck: {}", c.name()),
        }
    }
    pub fn from_name(s: &str) -> Option<Job> {
        all_jobs().into_iter().find(|j| j.name() == s)
    }
}

// ---- the mapping table ---------------------------------------------------------------------------

/// One unit's mapping: a job per control and layer. A Hotcue layer without an entry for a control
/// falls back to Normal / SHIFT (`Layer::fallback`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mapping {
    pub(crate) table: HashMap<(Control, Layer), Job>,}

/// A problem in a mapping.
#[derive(Clone, PartialEq, Debug)]
pub enum Clash {
    /// Two or more controls do the same job (on the same half) in one layer.
    Twice { layer: Layer, job: Job, controls: Vec<Control> },
    /// No control is left with this layer key: the layer can not be reached.
    NoKey(Job),
}
impl Clash {
    pub fn text(&self) -> String {
        match self {
            Clash::Twice { layer, job, controls } => {
                let names: Vec<String> = controls.iter().map(|c| c.name()).collect();
                format!("{}: {} on {}", layer.name(), job.name(), names.join(" and "))
            }
            Clash::NoKey(j) => format!("No control is the {}: that layer can not be reached", j.name()),
        }
    }
    pub fn involves(&self, c: Control, layer: Layer) -> bool {
        match self {
            Clash::Twice { layer: l, controls, .. } => *l == layer && controls.contains(&c),
            Clash::NoKey(_) => false,
        }
    }
}

pub const MAPPING_HEADER: &str = "# DECKS Kontrol X1 MK1 mapping v1";
const LEGACY_MAPPING_HEADER: &str = "# Harvesta Kontrol X1 MK1 mapping v1";

impl Mapping {
    /// Traktor's default X1 MK1 mapping (the user's Traktor 3.11.1, read control by control from
    /// its settings; see `import_tsi`).
    pub fn traktor_default() -> Mapping {
        use Job::*;
        let mut m = Mapping::default();
        for s in [LEFT, RIGHT] {
            let b = |x: Button| Control::Button(x);
            let n = Layer::Normal;
            let sh = Layer::Shift;
            // FX section
            // the knobs do nothing while SHIFT is held (Traktor has no SHIFT knob assignments)
            m.set(Control::Knob(Knob::DryWet(s)), n, DryWet);
            m.set(Control::Knob(Knob::DryWet(s)), sh, Nothing);
            for i in 0..3 {
                m.set(Control::Knob(Knob::Fx(s, i)), n, FxKnob(i as u8));
                m.set(Control::Knob(Knob::Fx(s, i)), sh, Nothing);
            }
            m.set(b(Button::FxOn(s)), n, FxOn);
            m.set(b(Button::FxOn(s)), sh, Nothing);
            for i in 0..3u8 {
                m.set(b(Button::Fx(s, i as usize)), n, FxButton(i));
                m.set(b(Button::Fx(s, i as usize)), sh, NextEffect(i));
            }
            m.set(b(Button::Assign(s, 0)), n, FxAssign(0));
            m.set(b(Button::Assign(s, 1)), n, FxAssign(1));
            m.set(b(Button::Assign(s, 0)), sh, SetMaster);
            m.set(b(Button::Assign(s, 1)), sh, if s == LEFT { Snap } else { Quant });
            // browse and loop
            m.set(Control::Encoder(Encoder::Browse(s)), n, Browse);
            m.set(Control::Encoder(Encoder::Browse(s)), sh, Seek);
            m.set(b(Button::BrowsePush(s)), n, Load);
            m.set(b(Button::BrowsePush(s)), sh, OnlyBrowser);
            m.set(Control::Encoder(Encoder::Loop(s)), n, LoopSize);
            m.set(Control::Encoder(Encoder::Loop(s)), sh, LoopMove);
            m.set(b(Button::LoopPush(s)), n, LoopPush);
            m.set(b(Button::LoopPush(s)), sh, LoopActive);
            // transport
            let normal = [LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd, Cue, Cup, Play, Sync];
            let shifted = [TempoDown, TempoUp, BendDown, BendUp, JumpStart, NextCue, KeyLock, Tap];
            for (i, &t) in TRANSPORT.iter().enumerate() {
                let c = b(Button::Transport(s, t));
                m.set(c, n, normal[i]);
                m.set(c, sh, shifted[i]);
                m.set(c, Layer::Hotcue, Hotcue(i as u8));
                m.set(c, Layer::HotcueShift, DeleteHotcue(i as u8));
            }
        }
        m.set(Control::Button(Button::Shift), Layer::Normal, ShiftKey);
        m.set(Control::Button(Button::Hotcue), Layer::Normal, HotcueKey);
        m
    }
    /// The control's own entry in the layer.
    pub fn explicit(&self, c: Control, layer: Layer) -> Option<Job> {
        self.table.get(&(c, layer)).copied()
    }
    /// What the control does in the layer.
    pub fn get(&self, c: Control, layer: Layer) -> Job {
        self.explicit(c, layer).or_else(|| layer.fallback().and_then(|l| self.explicit(c, l))).unwrap_or(Job::Nothing)
    }
    /// A job that does not fit the control (a knob job on a button) is not set.
    pub fn set(&mut self, c: Control, layer: Layer, job: Job) {
        if job.kind().is_none_or(|k| k == c.kind()) && (!job.is_key() || layer == Layer::Normal) {
            self.table.insert((c, layer), job);
        }
    }
    /// The control does its Normal / SHIFT job again in a Hotcue layer.
    pub fn inherit(&mut self, c: Control, layer: Layer) {
        if layer.fallback().is_some() {
            self.table.remove(&(c, layer));
        }
    }
    pub fn len(&self) -> usize {
        self.table.len()
    }
    pub fn to_text(&self) -> String {
        let mut t = format!("{MAPPING_HEADER}\n# control<TAB>layer<TAB>job\n");
        for c in all_controls() {
            for l in LAYERS {
                if let Some(j) = self.explicit(c, l) {
                    t += &format!("{}\t{}\t{}\n", c.id(), l.id(), j.name());
                }
            }
        }
        t
    }
    /// None when the text is not a mapping file; lines it does not understand are skipped.
    pub fn parse(text: &str) -> Option<Mapping> {
        if !text.lines().next().is_some_and(|l| matches!(l.trim(), MAPPING_HEADER | LEGACY_MAPPING_HEADER)) {
            return None;
        }
        let mut m = Mapping::default();
        for line in text.lines().skip(1) {
            let mut f = line.split('\t');
            let (Some(c), Some(l), Some(j)) = (f.next(), f.next(), f.next()) else { continue };
            if let (Some(c), Some(l), Some(j)) = (Control::from_id(c.trim()), Layer::from_id(l.trim()), Job::from_name(j.trim())) {
                m.set(c, l, j);
            }
        }
        Some(m)
    }
    /// Controls doing the same job in one layer, and layer keys mapped away.
    pub fn clashes(&self) -> Vec<Clash> {
        let mut out = Vec::new();
        let controls = all_controls();
        for key in [Job::ShiftKey, Job::HotcueKey] {
            if !controls.iter().any(|&c| self.get(c, Layer::Normal) == key) {
                out.push(Clash::NoKey(key));
            }
        }
        for layer in LAYERS {
            let mut seen: Vec<((Job, Option<Side>), Vec<Control>)> = Vec::new();
            for &c in &controls {
                let j = self.get(c, layer);
                if j == Job::Nothing || (j.is_key() && layer != Layer::Normal) {
                    continue;
                }
                let target = (j, (!j.global()).then(|| c.side()));
                match seen.iter_mut().find(|(t, _)| *t == target) {
                    Some((_, v)) => v.push(c),
                    None => seen.push((target, vec![c])),
                }
            }
            for ((job, _), cs) in seen {
                if cs.len() > 1 && !(job.shared_ok() && cs.len() == 2 && cs[0].side() != cs[1].side()) {
                    out.push(Clash::Twice { layer, job, controls: cs });
                }
            }
        }
        out
    }
}

// ---- running a mapping -----------------------------------------------------------------------------

/// A knob's soft takeover: it sets its parameter only once it is at (or has passed) the value,
/// so a knob that does not match the screen does not make the parameter jump.
#[derive(Clone, Copy, Default, Debug)]
pub struct Takeover {
    pub(crate) prev: Option<f32>,    pub(crate) sent: Option<f32>,}
/// Within this distance a knob takes over at once (**estimated**).
pub const TAKEOVER_NEAR: f32 = 0.03;
impl Takeover {
    /// The knob is at `v`, the parameter at `p`: may the knob set it?
    pub fn take(&mut self, v: f32, p: f32) -> bool {
        let still_ours = self.sent.is_some_and(|s| (s - p).abs() < 1e-5);
        // HV-106: as Mixxx's soft takeover (its test matrix, checked in the test below): a value is
        // ignored only when it and the one before are both far from the parameter and on the
        // same side of it; near, or having crossed it, takes over
        let reached = (v - p).abs() <= TAKEOVER_NEAR || self.prev.is_some_and(|q| (q - p).abs() <= TAKEOVER_NEAR || (q - p) * (v - p) <= 0.0);
        let ok = still_ours || reached;
        self.prev = Some(v);
        self.sent = ok.then_some(v);
        ok
    }
}

/// An FX unit parameter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxParam {
    DryWet,
    /// Knob 1-3 (0-2): Group mode the slot's amount, Single mode the effect's knob.
    Knob(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FxAct {
    Value { unit: usize, param: FxParam, v: f32 },
    /// Button 1-3: Group mode the slot on/off, Single mode the effect's button.
    Button { unit: usize, slot: usize },
    On { unit: usize },
    /// The next effect of the FX Pre-Selection (Group mode in the slot, Single mode the effect).
    NextEffect { unit: usize, slot: usize },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DeckAct {
    /// LOOP push: a loop of the selected size, or off when one runs (HV-018).
    LoopPush,
    /// BEAT < / BEAT >: exactly this many beats (HV-167: 1, as Traktor's X1 MK1 default).
    BeatJump(f64),
    /// "Beatjump by move size": this many of the deck's Move size (its MOVE page's size); the app passes the
    /// size in (`apply_move_jump`).
    MoveJump(f64),
    JumpStart,
    /// SHIFT + BROWSE: seek, steps.
    Seek(i32),
    /// SHIFT + LOOP: move the loop, beats.
    LoopMove(i32),
    DeleteHotcue(usize),
    /// TAP: needs the tap times the app keeps (`tap`).
    Tap,
    /// HV-156: a bottom button of a half whose deck is a Loop Deck: loop `row` (0-7) is started or stopped (`instant`: at once, SHIFT; else
    /// queued to the Master Clock's next beat). The app sends it (`LaneOp::Trigger`), x1::apply does nothing with it.
    LoopRow { row: u8, instant: bool },
    /// HV-156: LOAD pushed on a Loop Deck half: the app opens the Recorded loops list in pick mode for the selected row, and a second push
    /// loads the highlighted loop into it.
    LoopLoad,
    /// HV-156: the BROWSE turn on a Loop Deck half: the list's highlight moves when the list is open for a pick; otherwise the browser's list.
    LoopBrowse(i32),
}

/// What the app is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Through the keyboard's paths (ui_controller.rs `apply_key`).
    Key(Effect),
    Fx(FxAct),
    Deck(usize, DeckAct),
}

/// Seek step of SHIFT + BROWSE, as a fraction of the track (**estimated**).
pub const SEEK_STEP: f64 = 0.01;
/// BEAT < / BEAT >: one beat back or forward (HV-167).
pub const BEAT_JUMP: f64 = 1.0;

/// One unit's layers and mapping.
pub struct Mapper {
    /// Left and right half's deck.
    pub decks: [usize; 2],
    pub shift_mode: LayerMode,
    pub hotcue_mode: LayerMode,
    pub shift: bool,
    pub hotcue: bool,
    pub map: Mapping,
    /// Effect Knobs > Calibration.
    pub calib: Calib,
    /// Recalibrating: the lowest and highest position seen per knob.
    pub(crate) recal: Option<Calib>,    /// IN pressed, waiting for OUT (the IN LED lights).
    pub(crate) in_pending: [bool; 2],    /// What to do when a held button goes up (whatever layer is on by then).
    pub(crate) held: HashMap<Button, Vec<Act>>,    pub(crate) takeover: [Takeover; 8],}

impl Mapper {
    /// Traktor's default mapping and the default preferences.
    pub fn new(decks: [usize; 2]) -> Mapper {
        Mapper::with(decks, &X1Settings::default(), Mapping::traktor_default())
    }
    pub fn with(decks: [usize; 2], s: &X1Settings, map: Mapping) -> Mapper {
        Mapper {
            decks: decks.map(|d| d.min(NDECKS - 1)),
            shift_mode: s.shift_mode,
            hotcue_mode: s.hotcue_mode,
            shift: false,
            hotcue: false,
            map,
            calib: CALIB_NONE,
            recal: None,
            in_pending: [false; 2],
            held: HashMap::new(),
            takeover: [Takeover::default(); 8],
        }
    }

    pub fn layer(&self) -> Layer {
        Layer::of(self.shift, self.hotcue)
    }

    /// The FX units of the left and right FX block: units 1 and 2; with 4 FX Units the B+D unit
    /// drives 3 and 4.
    pub fn fx_units(&self, four: bool) -> [usize; 2] {
        if four && self.decks[0] % 2 == 1 { [2, 3] } else { [0, 1] }
    }

    pub fn input(&mut self, ev: Input, eng: &Engine) -> Vec<Act> {
        match ev {
            Input::Button(b, true) => self.press(b, eng),
            Input::Button(b, false) => self.release(b),
            Input::Encoder(e, steps) => self.turn(e, steps, eng),
            Input::Knob(k, v) => self.knob(k, v, eng),
        }
    }

    /// Deck Focus: Hardware: the deck an input moves the focus to, the deck of the half last used.
    /// A press or an encoder turn counts; SHIFT and HOTCUE (layer keys of the whole unit),
    /// releases and the FX knobs (they drive an FX unit, not a deck) leave the focus alone.
    pub fn focus_deck(&self, ev: Input) -> Option<usize> {
        let side = match ev {
            Input::Button(Button::Shift | Button::Hotcue, _) | Input::Button(_, false) | Input::Knob(..) => return None,
            Input::Button(b, true) => Control::Button(b).side(),
            Input::Encoder(e, _) => Control::Encoder(e).side(),
        };
        Some(self.decks[side.min(1)])
    }

    /// Learn: the control an input comes from, in the layer the unit is in. The layer keys still
    /// switch layers (so SHIFT + PLAY learns PLAY's SHIFT job); nothing else is carried out.
    pub fn learn_input(&mut self, ev: Input, eng: &Engine) -> Option<(Control, Layer)> {
        let c = match ev {
            Input::Button(b, down) => {
                if self.map.get(Control::Button(b), Layer::Normal).is_key() {
                    self.input(ev, eng);
                    return None;
                }
                if !down {
                    return None;
                }
                Control::Button(b)
            }
            Input::Encoder(e, _) => Control::Encoder(e),
            Input::Knob(k, _) => Control::Knob(k),
        };
        Some((c, self.layer()))
    }

    /// The unit went away: let go of everything held (a held CUE or bend must not stick).
    pub fn release_all(&mut self) -> Vec<Act> {
        if self.shift_mode == LayerMode::Hold {
            self.shift = false;
        }
        if self.hotcue_mode == LayerMode::Hold {
            self.hotcue = false;
        }
        self.in_pending = [false; 2];
        self.held.drain().flat_map(|(_, a)| a).collect()
    }

    pub(crate) fn press(&mut self, b: Button, eng: &Engine) -> Vec<Act> {
        let c = Control::Button(b);
        match self.map.get(c, Layer::Normal) {
            Job::ShiftKey => {
                self.shift = match self.shift_mode {
                    LayerMode::Hold => true,
                    LayerMode::Toggle => !self.shift,
                };
                return Vec::new();
            }
            Job::HotcueKey => {
                // SHIFT + HOTCUE is the original's MIDI mode, which Harvesta does not have
                if !self.shift {
                    self.hotcue = match self.hotcue_mode {
                        LayerMode::Hold => true,
                        LayerMode::Toggle => !self.hotcue,
                    };
                }
                return Vec::new();
            }
            _ => {}
        }
        // HV-156: on a half whose deck is a Loop Deck the eight bottom buttons are loops 1-8 in EVERY layer (the user, 23 Nov: "make them
        // live"; no HOTCUE key needed): a press starts or stops the loop on the Master Clock's beat, SHIFT + press plays it at once. There is
        // no hardware delete (screen only). The other half, and the other buttons, keep the layer's jobs.
        if let Button::Transport(s, t) = b {
            let d = self.decks[s];
            if eng.decks[d.min(NDECKS - 1)].loopdeck {
                return vec![Act::Deck(d, DeckAct::LoopRow { row: t.hotcue() as u8, instant: self.shift })];
            }
        }
        // HV-156 (step 2): LOAD on a Loop Deck half picks a loop for the selected row (SHIFT + LOAD stays Only Browser)
        if let Button::BrowsePush(s) = b {
            let d = self.decks[s];
            if eng.decks[d.min(NDECKS - 1)].loopdeck && self.map.get(c, self.layer()) == Job::Load {
                return vec![Act::Deck(d, DeckAct::LoopLoad)];
            }
        }
        let job = self.map.get(c, self.layer());
        let (down, up) = self.button_job(job, c.side(), eng);
        if !up.is_empty() {
            self.held.insert(b, up);
        }
        down
    }

    pub(crate) fn release(&mut self, b: Button) -> Vec<Act> {
        match self.map.get(Control::Button(b), Layer::Normal) {
            Job::ShiftKey if self.shift_mode == LayerMode::Hold => self.shift = false,
            Job::HotcueKey if self.hotcue_mode == LayerMode::Hold => self.hotcue = false,
            _ => {}
        }
        self.held.remove(&b).unwrap_or_default()
    }

    /// Acts for a button's job going down, and for it going up.
    pub(crate) fn button_job(&mut self, job: Job, s: Side, eng: &Engine) -> (Vec<Act>, Vec<Act>) {
        let d = self.decks[s];
        let units = self.fx_units(eng.fx.four);
        let unit = units[s];
        let key = |e: Effect| (vec![Act::Key(e)], Vec::new());
        let hold = |c: Ctl| (vec![Act::Key(Effect::Press(c, Some(d)))], vec![Act::Key(Effect::Release(c, Some(d)))]);
        let deck = |a: DeckAct| (vec![Act::Deck(d, a)], Vec::new());
        let fx = |a: FxAct| (vec![Act::Fx(a)], Vec::new());
        use Job::*;
        match job {
            Nothing | ShiftKey | HotcueKey | Browse | Seek | LoopSize | LoopMove | BpmAdjust | DryWet | FxKnob(_) | DeckKnob(_) => (Vec::new(), Vec::new()),
            Play => key(Effect::Toggle(Ctl::PlayPause, Some(d))),
            Cue => hold(Ctl::Cue),
            Cup => hold(Ctl::Cup),
            Sync => key(Effect::Toggle(Ctl::Sync, Some(d))),
            Tap => deck(DeckAct::Tap),
            KeyLock => key(Effect::Toggle(Ctl::KeyLock, Some(d))),
            LoopIn => {
                // IN again before OUT cancels the manual loop
                if self.in_pending[s] {
                    self.in_pending[s] = false;
                    (Vec::new(), Vec::new())
                } else {
                    self.in_pending[s] = true;
                    key(Effect::Trigger(Ctl::LoopIn, Some(d)))
                }
            }
            LoopOut => {
                let after_in = std::mem::take(&mut self.in_pending[s]);
                // OUT alone (no IN, no loop): an automatic loop of the selected size
                if after_in || eng.decks[d].loop_on { key(Effect::Trigger(Ctl::LoopOut, Some(d))) } else { key(Effect::Trigger(Ctl::LoopSet, Some(d))) }
            }
            BeatJumpBack => deck(DeckAct::BeatJump(-BEAT_JUMP)),
            BeatJumpFwd => deck(DeckAct::BeatJump(BEAT_JUMP)),
            MoveJumpBack => deck(DeckAct::MoveJump(-1.0)),
            MoveJumpFwd => deck(DeckAct::MoveJump(1.0)),
            JumpStart => deck(DeckAct::JumpStart),
            PrevCue => key(Effect::Trigger(Ctl::PrevCue, Some(d))),
            NextCue => key(Effect::Trigger(Ctl::NextCue, Some(d))),
            TempoDown => key(Effect::Trigger(Ctl::TempoDown, Some(d))),
            TempoUp => key(Effect::Trigger(Ctl::TempoUp, Some(d))),
            BendDown => hold(Ctl::TempoBendDown),
            BendUp => hold(Ctl::TempoBendUp),
            KeyMatch => key(Effect::Trigger(Ctl::KeyMatch, Some(d))),
            Hotcue(n) => hold(Ctl::Hotcue(n.min(7))),
            DeleteHotcue(n) => deck(DeckAct::DeleteHotcue(n.min(7) as usize)),
            Load => key(Effect::Trigger(Ctl::LoadSelected, Some(d))),
            LoopPush => deck(DeckAct::LoopPush),
            LoopActive => key(Effect::Toggle(Ctl::LoopActive, Some(d))),
            SetMaster => key(Effect::Trigger(Ctl::SetMaster, Some(d))),
            Snap => key(Effect::Toggle(Ctl::Snap, None)),
            DarkBooth => key(Effect::Toggle(Ctl::DarkBooth, None)),
            CheatSheet => (vec![Act::Key(Effect::Press(Ctl::CheatSheet, None))], vec![Act::Key(Effect::Release(Ctl::CheatSheet, None))]),
            CueStabGlide => key(Effect::Toggle(Ctl::CueStabGlide, None)),
            Quant => key(Effect::Toggle(Ctl::Quant, None)),
            OnlyBrowser => key(Effect::Toggle(Ctl::OnlyBrowser, None)),
            FxAssign(i) => key(Effect::Toggle(Ctl::FxUnitOn(units[(i as usize).min(1)] as u8), Some(d))),
            FxOn => fx(FxAct::On { unit }),
            FxButton(i) => fx(FxAct::Button { unit, slot: (i as usize).min(2) }),
            NextEffect(i) => fx(FxAct::NextEffect { unit, slot: (i as usize).min(2) }),
            Command(c) => match c.kind() {
                crate::keyboard::Kind::State => key(Effect::Toggle(c, None)),
                crate::keyboard::Kind::Momentary => (vec![Act::Key(Effect::Press(c, None))], vec![Act::Key(Effect::Release(c, None))]),
                crate::keyboard::Kind::Trigger => key(Effect::Trigger(c, None)),
                crate::keyboard::Kind::Modifier | crate::keyboard::Kind::Continuous => (Vec::new(), Vec::new()),
            },
            DeckCommand(c) => match c.kind() {
                crate::keyboard::Kind::State => key(Effect::Toggle(c, Some(d))),
                _ => key(Effect::Trigger(c, Some(d))),
            },
        }
    }

    pub(crate) fn turn(&mut self, e: Encoder, steps: i32, eng: &Engine) -> Vec<Act> {
        let c = Control::Encoder(e);
        let d = self.decks[c.side()];
        let n = steps.unsigned_abs().min(16) as usize;
        match self.map.get(c, self.layer()) {
            // HV-156: on a Loop Deck half the browse turn moves the loop list's highlight (the app falls back to the browser's list
            // when no pick is open)
            Job::Browse if eng.decks[d.min(NDECKS - 1)].loopdeck => vec![Act::Deck(d, DeckAct::LoopBrowse(steps))],
            Job::Browse => {
                let k = if steps > 0 { Ctl::ListDown } else { Ctl::ListUp };
                vec![Act::Key(Effect::Trigger(k, None)); n]
            }
            Job::Seek => vec![Act::Deck(d, DeckAct::Seek(steps))],
            // no loop: the loop size; a loop running: resized (set_loop_idx)
            Job::LoopSize => {
                let k = if steps > 0 { Ctl::LoopDouble } else { Ctl::LoopHalve };
                vec![Act::Key(Effect::Trigger(k, Some(d))); n]
            }
            Job::LoopMove => vec![Act::Deck(d, DeckAct::LoopMove(steps))],
            // Grid > BPM Adjust, as on the keyboard and MIDI: a step per detent
            Job::BpmAdjust => vec![Act::Key(Effect::Step(Ctl::BpmAdjust, Some(d), steps as f32))],
            _ => Vec::new(),
        }
    }

    /// The knob's position through its calibration.
    pub fn calibrated(&self, k: Knob, v: f32) -> f32 {
        let (lo, hi) = self.calib[k.index()];
        if hi - lo > 0.2 { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { v }
    }

    /// Effect Knobs > Recalibrate: from now on the ends each knob reaches are recorded.
    pub fn start_recal(&mut self) {
        self.recal = Some([(1.0, 0.0); 8]);
    }
    pub fn recalibrating(&self) -> Option<Calib> {
        self.recal
    }
    /// Done: knobs turned end to end (at least half their range) get their new ends.
    pub fn finish_recal(&mut self) -> Calib {
        if let Some(r) = self.recal.take() {
            for (i, (lo, hi)) in r.into_iter().enumerate() {
                if hi - lo >= 0.5 {
                    self.calib[i] = (lo, hi);
                }
            }
        }
        self.calib
    }

    pub(crate) fn knob(&mut self, k: Knob, raw: f32, eng: &Engine) -> Vec<Act> {
        if let Some(r) = &mut self.recal {
            let e = &mut r[k.index()];
            *e = (e.0.min(raw), e.1.max(raw));
        }
        let v = self.calibrated(k, raw);
        let c = Control::Knob(k);
        let param = match self.map.get(c, self.layer()) {
            // HV-081 step 5: a stem knob of the half's deck, picked up where the stem is (takeover)
            Job::DeckKnob(sc) => {
                let d = self.decks[c.side()];
                let Some(p) = stem_value(eng, d, sc) else { return Vec::new() };
                return if self.takeover[k.index()].take(v, p) { vec![Act::Key(Effect::Value(sc, Some(d), v))] } else { Vec::new() };
            }
            Job::DryWet => FxParam::DryWet,
            Job::FxKnob(i) => FxParam::Knob((i as usize).min(2)),
            _ => return Vec::new(),
        };
        let unit = self.fx_units(eng.fx.four)[c.side()];
        if unit >= eng.fx.count() {
            return Vec::new();
        }
        let p = fx_value(eng, unit, param);
        if self.takeover[k.index()].take(v, p) { vec![Act::Fx(FxAct::Value { unit, param, v })] } else { Vec::new() }
    }

    /// IN is waiting for OUT on this half.
    pub fn in_pending(&self, s: Side) -> bool {
        self.in_pending[s.min(1)]
    }
}

/// The parameter's value now. A Pattern Player unit (rc.41) has its own controls on the same
/// knobs: D/W = Volume, knobs 1-3 = Pattern, Pitch, Decay.
pub fn fx_value(eng: &Engine, unit: usize, param: FxParam) -> f32 {
    let u = &eng.fx.units[unit.min(eng.fx.units.len() - 1)];
    match param {
        FxParam::DryWet if u.mode == FxMode::PatternPlayer => u.pp.volume,
        FxParam::DryWet => u.dw,
        FxParam::Knob(i) => match u.mode {
            FxMode::Group => u.amount[i.min(2)],
            FxMode::Single => u.k[i.min(2)],
            FxMode::PatternPlayer => match i {
                0 => u.pp.pattern_knob(),
                1 => u.pp.pitch,
                _ => u.pp.decay,
            },
        },
    }
}

/// The effect after the slot's one in the FX Pre-Selection (the first after the end or when it is
/// not there).
pub fn next_effect(presel: &[crate::fx::FxKind], cur: crate::fx::FxKind) -> Option<crate::fx::FxKind> {
    let n = presel.len();
    if n == 0 {
        return None;
    }
    Some(match presel.iter().position(|&k| k == cur) {
        Some(i) => presel[(i + 1) % n],
        None => presel[0],
    })
}

/// The deck's TAP (as the GRID page's): the BPM after the fourth tap within `TAP_RESET_SECS`.
pub fn tap(taps: &mut Vec<f64>, now: f64, deck: &mut crate::engine::Deck) -> Option<f64> {
    if taps.last().is_some_and(|&t| now - t > crate::grid::TAP_RESET_SECS) {
        taps.clear();
    }
    taps.push(now);
    if taps.len() > crate::grid::TAP_KEEP {
        taps.remove(0);
    }
    let b = crate::grid::tap_bpm(taps)?;
    let b = (b * 100.0).round() / 100.0;
    deck.grid_set_bpm(b);
    Some(b)
}

/// The FX and deck acts (the keyboard acts and TAP go through the app).
pub fn apply(act: &Act, eng: &mut Engine) {
    match *act {
        Act::Key(_) => {}
        Act::Fx(f) => {
            let count = eng.fx.count();
            match f {
                FxAct::Value { unit, param, v } if unit < count => {
                    let u = &mut eng.fx.units[unit];
                    let v = v.clamp(0.0, 1.0);
                    match param {
                        FxParam::DryWet if u.mode == FxMode::PatternPlayer => u.pp.volume = v,
                        FxParam::DryWet => u.dw = v,
                        FxParam::Knob(i) => match u.mode {
                            FxMode::Group => u.amount[i.min(2)] = v,
                            FxMode::Single => u.k[i.min(2)] = v,
                            FxMode::PatternPlayer => match i {
                                0 => u.pp.set_pattern_knob(v),
                                1 => u.pp.pitch = v,
                                _ => u.pp.decay = v,
                            },
                        },
                    }
                }
                FxAct::Button { unit, slot } if unit < count => {
                    let u = &mut eng.fx.units[unit];
                    let s = slot.min(2);
                    match u.mode {
                        FxMode::Group => u.slot_on[s] = !u.slot_on[s],
                        // Pattern Player: button 1 Ducking, 2 / 3 Sample previous / next
                        FxMode::PatternPlayer => match s {
                            0 => u.pp.ducking = !u.pp.ducking,
                            1 => u.pp.step_sample(-1),
                            _ => u.pp.step_sample(1),
                        },
                        FxMode::Single => {
                            if u.kinds[0].momentary(s) {
                                u.lfo_reset();
                            } else {
                                u.b[s] = !u.b[s];
                            }
                        }
                    }
                }
                // a Pattern Player unit's FX On is its Play / Stop
                FxAct::On { unit } if unit < count && eng.fx.units[unit].mode == FxMode::PatternPlayer => {
                    let beat = eng.fx_clock;
                    eng.fx.pp_play(unit, beat);
                }
                FxAct::On { unit } if unit < count => eng.fx.units[unit].on = !eng.fx.units[unit].on,
                FxAct::NextEffect { unit, slot } if unit < count => {
                    let u = &eng.fx.units[unit];
                    let s = match u.mode {
                        FxMode::Group => slot.min(2),
                        FxMode::Single => 0,
                        // no effect selector on a Pattern Player
                        FxMode::PatternPlayer => return,
                    };
                    if let Some(k) = next_effect(&eng.fx.presel, u.kinds[s]) {
                        eng.fx.select(unit, s, k);
                    }
                }
                _ => {}
            }
        }
        Act::Deck(d, a) => {
            let deck = &mut eng.decks[d.min(NDECKS - 1)];
            match a {
                DeckAct::LoopPush => {
                    let i = deck.loop_idx;
                    deck.loop_size_click(i);
                }
                // without the deck's MOVE page at hand: the MOVE page's default size
                DeckAct::BeatJump(n) => deck.beat_jump(n),
                // without the deck's MOVE page at hand: the MOVE page's default size
                DeckAct::MoveJump(n) => apply_move_jump(deck, n, MoveSize::Beats(7)),
                DeckAct::JumpStart => deck.jump_to_start(),
                DeckAct::Seek(n) => {
                    if let Some(frames) = deck.track.as_ref().map(|t| t.frames as f64) {
                        let target = deck.pos + n as f64 * SEEK_STEP * frames;
                        deck.seek_to(target.max(0.0));
                    }
                }
                DeckAct::LoopMove(n) => deck.move_by(MoveMode::Loop, MoveSize::Beats(5), n as f64),
                DeckAct::DeleteHotcue(n) => {
                    if let Some(i) = deck.hotcue_index(n.min(HOTCUES - 1)) {
                        deck.delete_cue(i);
                    }
                }
                DeckAct::Tap => {}
                // the app sends it to the Loop Deck (ui_controller.rs)
                DeckAct::LoopRow { .. } | DeckAct::LoopLoad | DeckAct::LoopBrowse(_) => {}
            }
        }
    }
}

/// "Beatjump by move size": `n` steps of the deck's Move size (HV-008; HV-167: no longer what the BEAT buttons do).
pub fn apply_move_jump(deck: &mut crate::engine::Deck, n: f64, size: MoveSize) {
    let beats = deck.move_beats(size);
    deck.beat_jump(n * beats);
}

// ---- LEDs ---------------------------------------------------------------------------------------

/// LED index of a bottom button.
pub fn transport_led(s: Side, t: Tb) -> usize {
    let left = [17, 16, 19, 18, 21, 20, 23, 22]; // IN OUT <BEAT BEAT> CUE CUP PLAY SYNC
    let right = [15, 14, 13, 12, 11, 10, 9, 8];
    (if s == LEFT { left } else { right })[t.hotcue()]
}
/// LED index of FX ON and FX buttons 1-3 of a half.
pub fn fx_led(s: Side, button: Option<usize>) -> usize {
    let base = if s == LEFT { 4 } else { 0 };
    match button {
        None => base + 3,
        Some(i) => base + 2 - i.min(2),
    }
}
pub fn assign_led(s: Side, i: usize) -> usize {
    24 + s.min(1) * 2 + i.min(1)
}
pub const SHIFT_LED: usize = 28;
pub const HOTCUE_LED: usize = 29;
/// The green HOTCUE light (the original's MIDI mode): always off here.
pub const MIDI_LED: usize = 30;

/// The LED of a button (the encoders' push buttons have none).
pub fn button_led(b: Button) -> Option<usize> {
    Some(match b {
        Button::FxOn(s) => fx_led(s, None),
        Button::Fx(s, i) => fx_led(s, Some(i)),
        Button::Assign(s, i) => assign_led(s, i),
        Button::Transport(s, t) => transport_led(s, t),
        Button::Shift => SHIFT_LED,
        Button::Hotcue => HOTCUE_LED,
        Button::BrowsePush(_) | Button::LoopPush(_) => return None,
    })
}

/// HV-167: how far deck `d` is from the tempo master's beat, as the deck's Phase Meter shows it (-0.5..0.5 beat,
/// negative: the bar goes left). None without a master deck other than `d`, or without a song.
pub fn phase_meter_offset(eng: &Engine, d: usize) -> Option<f64> {
    let deck = &eng.decks[d];
    deck.track.as_ref()?;
    let m = eng.master_deck.filter(|&m| m != d && eng.decks[m].track.is_some())?;
    let mut df = deck.phase() - eng.decks[m].phase();
    if df > 0.5 {
        df -= 1.0;
    }
    if df < -0.5 {
        df += 1.0;
    }
    Some(df)
}

/// The Phase Meter's "in phase" band (the meter's bar turns green inside it).
pub const PHASE_METER_BAND: f64 = 0.03;

/// Whether a button with this job on this half is lit.
pub(crate) fn job_lit(m: &Mapper, job: Job, s: Side, eng: &Engine) -> bool {    let d = m.decks[s];
    let deck = &eng.decks[d];
    let units = m.fx_units(eng.fx.four);
    let unit = (units[s] < eng.fx.count()).then(|| &eng.fx.units[units[s]]);
    use Job::*;
    match job {
        ShiftKey => m.shift,
        HotcueKey => m.hotcue,
        FxOn => unit.is_some_and(|u| if u.mode == FxMode::PatternPlayer { u.pp.playing } else { u.on }),
        FxButton(i) => unit.is_some_and(|u| {
            let i = (i as usize).min(2);
            match u.mode {
                FxMode::Group => u.slot_on[i],
                FxMode::PatternPlayer => i == 0 && u.pp.ducking,
                FxMode::Single => u.b[i] && !u.kinds[0].momentary(i),
            }
        }),
        FxAssign(i) => {
            let u = units[(i as usize).min(1)];
            u < eng.fx.count() && deck.fx[u.min(deck.fx.len() - 1)]
        }
        SetMaster => eng.master_deck == Some(d),
        Snap => eng.snap,
        CueStabGlide => eng.cue_stab_glide,
        Quant => eng.quant,
        LoopIn => m.in_pending(s) || deck.loop_on,
        LoopOut | LoopActive => deck.loop_on,
        Play => deck.playing,
        Sync => deck.sync,
        KeyLock => deck.keylock,
        Cue => deck.track.is_some() && !deck.playing,
        // flashes with the beat while playing
        Cup => deck.playing && deck.phase() < 0.5,
        Hotcue(n) | DeleteHotcue(n) => deck.hotcue_index((n as usize).min(HOTCUES - 1)).is_some(),
        // the BEAT buttons mimic the Phase Meter (X1 MK1 manual, "The BEAT JUMP buttons will light up mimicking
        // TRAKTOR's Phase Meter"): the side the meter's bar goes to, once the deck is out of phase
        BeatJumpBack => phase_meter_offset(eng, d).is_some_and(|o| o < -PHASE_METER_BAND),
        BeatJumpFwd => phase_meter_offset(eng, d).is_some_and(|o| o > PHASE_METER_BAND),
        _ => false,
    }
}

/// The 31 brightness values for a unit: each button lit by its job in the layer that is on.
pub fn led_frame(m: &Mapper, eng: &Engine, on: u8, off: u8) -> [u8; NLEDS] {
    let mut f = [off; NLEDS];
    let layer = m.layer();
    for c in all_controls() {
        let Control::Button(b) = c else { continue };
        let Some(i) = button_led(b) else { continue };
        let job = match m.map.get(c, Layer::Normal) {
            k if k.is_key() => k,
            _ => m.map.get(c, layer),
        };
        f[i] = if job_lit(m, job, c.side(), eng) { on } else { off };
    }
    // HV-156: a half whose deck is a Loop Deck shows its eight loops on the bottom buttons
    for s in [LEFT, RIGHT] {
        let d = m.decks[s].min(NDECKS - 1);
        if !eng.decks[d].loopdeck {
            continue;
        }
        for (row, &t) in TRANSPORT.iter().enumerate() {
            f[transport_led(s, t)] = loop_led(eng, d, row, on, off);
        }
    }
    f[MIDI_LED] = 0;
    f
}

/// HV-156: the row a loop picked on the X1 goes into: the row last touched (a button press or a click on screen), else the first empty
/// row, else row 1 (index 0).
pub fn selected_row(touched: Option<u8>, eng: &Engine, d: usize) -> usize {
    use crate::looprec::State;
    if let Some(k) = touched {
        return (k as usize).min(crate::loopdeck::LANES - 1);
    }
    eng.loopdecks[d.min(NDECKS - 1)].as_ref().and_then(|ld| ld.lanes.iter().position(|l| l.rec.state == State::Empty)).unwrap_or(0)
}

/// The DIM level of the loop buttons: a third of the way from off to on.
pub fn dim_level(on: u8, off: u8) -> u8 {
    (off as u16 + (on as u16).saturating_sub(off as u16) / 3) as u8
}

/// HV-156: the LED of loop `row` of Loop Deck `d`: off = empty, DIM = holds audio and is stopped, bright = playing, blinking with the
/// Master Clock's beat (bright in the first half of the beat) = armed or recording. (Queued starts and stops are DEV3's `queued` flag,
/// private to looprec.rs, so they show as the state the loop is in until the beat.)
pub fn loop_led(eng: &Engine, d: usize, row: usize, on: u8, off: u8) -> u8 {
    use crate::looprec::State;
    let Some(l) = eng.loopdecks[d].as_ref().and_then(|ld| ld.lanes.get(row)) else { return off };
    match l.rec.state {
        State::Empty => off,
        State::Armed | State::Recording => if l.rec.beat_now().rem_euclid(1.0) < 0.5 { on } else { off },
        State::Ready if l.rec.playing => on,
        State::Ready => dim_level(on, off),
    }
}

// ---- Traktor's settings file (.tsi) ------------------------------------------------------------

/// What a Traktor Settings.tsi says about the X1 MK1s.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TsiImport {
    pub shift_mode: Option<LayerMode>,
    pub hotcue_mode: Option<LayerMode>,
    pub led_on: Option<u32>,
    pub led_off: Option<u32>,
    pub first: Option<[usize; 2]>,
    pub second: Option<[usize; 2]>,
    /// Per unit in Traktor's order (1st, 2nd): its serial and its mapping.
    pub maps: Vec<(String, Mapping)>,
    /// What Harvesta can not do the same way, control by control.
    pub notes: Vec<String>,
}

impl TsiImport {
    /// The settings with what the file holds (units in Traktor's order become 1st and 2nd).
    pub fn apply_to(&self, s: &mut X1Settings) {
        if let Some(m) = self.shift_mode {
            s.shift_mode = m;
        }
        if let Some(m) = self.hotcue_mode {
            s.hotcue_mode = m;
        }
        if let Some(v) = self.led_on {
            s.led_on = v;
        }
        if let Some(v) = self.led_off {
            s.led_off = v;
        }
        if let Some(p) = self.first {
            s.first = p;
        }
        if let Some(p) = self.second {
            s.second = p;
        }
        for (i, (serial, _)) in self.maps.iter().enumerate().take(2) {
            s.units[i] = Some(serial.clone());
        }
    }
}

/// `Value` of a settings entry.
pub(crate) fn tsi_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("Name=\"{name}\"");
    let i = text.find(&key)? + key.len();
    let rest = &text[i..];
    let end = rest.find('>')?;
    let v = rest[..end].find("Value=\"")? + 7;
    let tail = &rest[v..];
    Some(&tail[..tail.find('"')?])
}

pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in s.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        acc = acc << 6 | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The chunks of a Traktor controller blob: 4-byte tag, big-endian u32 length, body.
pub(crate) fn tsi_chunks(b: &[u8]) -> Vec<(&str, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 8 <= b.len() {
        let tag = std::str::from_utf8(&b[i..i + 4]).unwrap_or("????");
        let len = u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let Some(body) = b.get(i + 8..i + 8 + len) else { break };
        out.push((tag, body));
        i += 8 + len;
    }
    out
}
pub(crate) fn be32(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}
/// A u32 character count and UTF-16 big-endian text; the text and the bytes used.
pub(crate) fn tsi_string(b: &[u8]) -> Option<(String, usize)> {
    let n = be32(b, 0)? as usize;
    let raw = b.get(4..4 + 2 * n)?;
    let units: Vec<u16> = raw.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    Some((String::from_utf16_lossy(&units), 4 + 2 * n))
}

/// One "In" assignment of Traktor's mapping.
#[derive(Clone, Debug)]
pub(crate) struct TsiRow {    pub(crate) cmd: u32,    /// The assignment's settings (CMAD): [2] interaction mode, [3] deck assignment, [11] value,
    /// [13]/[15] and [16]/[18] the two modifier conditions (modifier, value).
    pub(crate) f: Vec<u32>,}
impl TsiRow {
    pub(crate) fn field(&self, i: usize) -> u32 {
        self.f.get(i).copied().unwrap_or(0)
    }
    /// Interaction mode: 3 direct, 4 relative, 5 increment, 6 decrement.
    pub(crate) fn mode(&self) -> u32 {
        self.field(2)
    }
    pub(crate) fn value(&self) -> i32 {
        self.field(11) as i32
    }
    /// Applies with every modifier at 0, which is where Traktor starts (the FX units in Group
    /// mode, no IN waiting, no loop): the conditions Harvesta's jobs stand for.
    pub(crate) fn in_base_state(&self) -> bool {
        (self.field(13) == 0 || self.field(15) == 0) && (self.field(16) == 0 || self.field(18) == 0)
    }
}

/// Traktor commands that only set its modifiers or the move settings for another assignment.
pub(crate) const TSI_HELPERS: [u32; 6] = [2548, 2549, 2550, 2551, 2391, 2372];
/// Traktor's control name ("Shift.Left.PLAY", "Norm.Right.HOTCUE 3") as a control and layer.
pub(crate) fn tsi_control(name: &str) -> Option<(Control, Layer)> {    let mut p = name.splitn(3, '.');
    let (layer, side, ctl) = (p.next()?, p.next()?, p.next()?);
    let shift = match layer {
        "Norm" => false,
        "Shift" => true,
        _ => return None,
    };
    let s = match side {
        "Left" => LEFT,
        "Right" => RIGHT,
        _ => return None,
    };
    if let Some(n) = ctl.strip_prefix("HOTCUE ") {
        let n: usize = n.trim().parse().ok()?;
        let t = *TRANSPORT.get(n.checked_sub(1)?)?;
        return Some((Control::Button(Button::Transport(s, t)), if shift { Layer::HotcueShift } else { Layer::Hotcue }));
    }
    let b = |x: Button| Some(Control::Button(x));
    let c = match ctl {
        "BROWSE" => Some(Control::Encoder(Encoder::Browse(s))),
        "SIZE" => Some(Control::Encoder(Encoder::Loop(s))),
        "LOAD" => b(Button::BrowsePush(s)),
        "LOOP" => b(Button::LoopPush(s)),
        "FX 1" => b(Button::Assign(s, 0)),
        "FX 2" => b(Button::Assign(s, 1)),
        "ON" => b(Button::FxOn(s)),
        "1" | "2" | "3" => b(Button::Fx(s, ctl.parse::<usize>().ok()? - 1)),
        "D/W" => Some(Control::Knob(Knob::DryWet(s))),
        "P1" | "P2" | "P3" => Some(Control::Knob(Knob::Fx(s, ctl[1..].parse::<usize>().ok()? - 1))),
        _ => {
            let t = match ctl {
                "IN" => Tb::In,
                "OUT" => Tb::Out,
                "< BEAT" => Tb::BeatBack,
                "> BEAT" => Tb::BeatFwd,
                "CUE" => Tb::Cue,
                "CUP" => Tb::Cup,
                "PLAY" => Tb::Play,
                "SYNC" => Tb::Sync,
                _ => return None,
            };
            b(Button::Transport(s, t))
        }
    }?;
    Some((c, if shift { Layer::Shift } else { Layer::Normal }))
}

/// The Harvesta job of one of Traktor's assignments (`group`: all of the control's assignments in
/// the layer, for the move commands that take their mode from another one).
pub(crate) fn tsi_job(row: &TsiRow, c: Control, group: &[&TsiRow]) -> Option<Job> {    use Job::*;
    let v = row.value();
    let slot = |base: u32| (row.cmd - base) as u8;
    Some(match row.cmd {
        100 => Play,
        400 => KeyLock,
        125 => Sync,
        2240 => Tap,
        206 => Cue,
        204 => Cup,
        103 => JumpStart,
        2306 if row.mode() == 6 || (row.mode() != 5 && v < 0) => PrevCue,
        2306 => NextCue,
        123 if row.mode() == 6 => TempoDown,
        123 if row.mode() == 5 => TempoUp,
        406 if v < 0 => BendDown,
        406 => BendUp,
        2328 => Hotcue(v.clamp(0, 7) as u8),
        2331 => DeleteHotcue(v.clamp(0, 7) as u8),
        3076 => Load,
        4209 => OnlyBrowser,
        2192 => LoopPush,
        202 => LoopActive,
        2293 => SetMaster,
        2311 => Snap,
        2313 => Quant,
        369 => FxOn,
        370..=372 => FxButton(slot(370)),
        // the slot's effect, one step on (a direct pick of an effect has no Harvesta job)
        362..=364 if row.mode() == 5 => NextEffect(slot(362)),
        365 => DryWet,
        366..=368 => FxKnob(slot(366)),
        321 => FxAssign(0),
        338 => FxAssign(1),
        3200 => Browse,
        2196 => LoopSize,
        2392 => LoopIn,
        // 2317: OUT with no IN waiting (the automatic loop); 2393 after IN
        2393 | 2317 => LoopOut,
        // Move: the encoders move the loop (move mode 6) or seek; the buttons jump
        2351 if c.kind() == Kind::Encoder => {
            let mode = group.iter().find(|r| r.cmd == 2372).map(|r| r.value());
            if mode == Some(6) { LoopMove } else { Seek }
        }
        // Traktor's own X1 default: the BEAT buttons are 1 beat (HV-167)
        2351 if row.mode() == 6 => BeatJumpBack,
        2351 if row.mode() == 5 => BeatJumpFwd,
        _ => return None,
    })
}

/// Reads a Traktor 3.11.1 Traktor Settings.tsi: the Traktor X1 Preferences (DeviceIO.KontrolX1.*)
/// and, from DeviceIO.Config.Controller, each X1 MK1's serial and mapping, control by control.
/// Behaviour facts only: Traktor's command numbers stand for the jobs they do on the user's units.
pub fn import_tsi(text: &str) -> TsiImport {
    let mut out = TsiImport::default();
    let num = |k: &str| tsi_value(text, k).and_then(|v| v.trim().parse::<u32>().ok());
    let mode = |k: &str| num(k).map(|v| if v == 0 { LayerMode::Hold } else { LayerMode::Toggle });
    out.shift_mode = mode("DeviceIO.KontrolX1.ModMode.Shift");
    out.hotcue_mode = mode("DeviceIO.KontrolX1.ModMode.Hotcue");
    out.led_on = num("DeviceIO.KontrolX1.LED.Brightness").map(|v| v.min(100));
    out.led_off = num("DeviceIO.KontrolX1.LED.Brightness.Off").map(|v| v.min(100));
    out.first = num("DeviceIO.KontrolX1.DefaultMapping.1st").and_then(|v| PAIR_CHOICES.get(v as usize).copied());
    out.second = num("DeviceIO.KontrolX1.DefaultMapping.2nd").and_then(|v| PAIR_CHOICES.get(v as usize).copied());
    if num("DeviceIO.KontrolX1.Midi.Disable") == Some(0) {
        out.notes.push("MIDI mode (SHIFT + HOTCUE) is on in Traktor: DECKS has no MIDI mode for this controller, SHIFT + HOTCUE does nothing.".into());
    }
    let Some(blob) = tsi_value(text, "DeviceIO.Config.Controller").and_then(base64_decode) else {
        out.notes.push("No controller mappings in the file (DeviceIO.Config.Controller).".into());
        return out;
    };
    let top = tsi_chunks(&blob);
    let Some((_, diom)) = top.iter().find(|(t, _)| *t == "DIOM") else { return out };
    for (tag, devs) in tsi_chunks(diom) {
        if tag != "DEVS" || devs.len() < 4 {
            continue;
        }
        for (tag, devi) in tsi_chunks(&devs[4..]) {
            if tag != "DEVI" {
                continue;
            }
            let Some((name, used)) = tsi_string(devi) else { continue };
            if name != "Traktor.Kontrol X1" {
                continue;
            }
            if let Some(unit) = tsi_device(&devi[used..], &mut out.notes) {
                out.maps.push(unit);
            }
        }
    }
    if out.maps.is_empty() {
        out.notes.push("No mapping for this controller in the file.".into());
    }
    out
}

/// One X1's DDAT: its serial and its mapping (Traktor's default where the file says nothing).
pub(crate) fn tsi_device(b: &[u8], notes: &mut Vec<String>) -> Option<(String, Mapping)> {    let (_, ddat) = tsi_chunks(b).into_iter().find(|(t, _)| *t == "DDAT")?;
    let mut serial = None;
    let mut rows: Vec<(u32, u32, u32, Vec<u32>)> = Vec::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    for (tag, body) in tsi_chunks(ddat) {
        match tag {
            "DDPT" => {
                let (s, _) = tsi_string(body)?;
                let s = s.trim().trim_start_matches("SN-").trim_start_matches("sn-").trim().to_ascii_uppercase();
                serial = (!s.is_empty()).then_some(s);
            }
            "DDCB" => {
                for (tag, part) in tsi_chunks(body) {
                    if part.len() < 4 {
                        continue;
                    }
                    match tag {
                        "CMAS" => {
                            for (t, cmai) in tsi_chunks(&part[4..]) {
                                if t != "CMAI" {
                                    continue;
                                }
                                let (Some(idx), Some(typ), Some(cmd)) = (be32(cmai, 0), be32(cmai, 4), be32(cmai, 8)) else { continue };
                                let f = tsi_chunks(cmai.get(12..).unwrap_or(&[]))
                                    .into_iter()
                                    .find(|(t, _)| *t == "CMAD")
                                    .map(|(_, d)| d.chunks(4).filter(|c| c.len() == 4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect())
                                    .unwrap_or_default();
                                rows.push((idx, typ, cmd, f));
                            }
                        }
                        "DCBM" => {
                            for (t, e) in tsi_chunks(&part[4..]) {
                                if t != "DCBM" {
                                    continue;
                                }
                                if let (Some(idx), Some((n, _))) = (be32(e, 0), e.get(4..).and_then(tsi_string)) {
                                    names.insert(idx, n);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let serial = serial?;
    // the In assignments, per control and layer
    let mut groups: Vec<((Control, Layer), Vec<TsiRow>)> = Vec::new();
    for (idx, typ, cmd, f) in rows {
        if typ != 0 {
            continue;
        }
        let Some(name) = names.get(&idx) else { continue };
        let Some(key) = tsi_control(name) else {
            notes.push(format!("{serial}: Traktor control {name} is not known to DECKS (command {cmd})."));
            continue;
        };
        let row = TsiRow { cmd, f };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    let mut m = Mapping::traktor_default();
    // a control Traktor gives nothing in Normal or SHIFT does nothing there
    if !groups.is_empty() {
        for c in all_controls() {
            if matches!(c, Control::Button(Button::Shift | Button::Hotcue)) {
                continue;
            }
            for layer in [Layer::Normal, Layer::Shift] {
                if !groups.iter().any(|(k, _)| *k == (c, layer)) {
                    m.set(c, layer, Job::Nothing);
                }
            }
        }
    }
    for ((c, layer), rows) in &groups {
        let base: Vec<&TsiRow> = rows.iter().filter(|r| r.in_base_state()).collect();
        if base.is_empty() {
            continue;
        }
        let found = base.iter().find_map(|r| tsi_job(r, *c, &base).map(|j| (j, *r)));
        match found {
            Some((job, row)) => {
                m.set(*c, *layer, job);
                // Traktor's deck assignment: 0 the left deck, 2 the right deck of the unit
                let want = if c.side() == LEFT { 0 } else { 2 };
                let a = row.field(3);
                if !job.global() && a != want && a != 0 {
                    notes.push(format!("{serial}: {} ({}) drives another deck in Traktor (assignment {a}); DECKS uses the half's deck.", c.name(), layer.name()));
                }
            }
            None => {
                let cmds: Vec<String> = base
                    .iter()
                    .filter(|r| !TSI_HELPERS.contains(&r.cmd))
                    .map(|r| match r.cmd {
                        362..=364 => format!("{} (pick effect {} directly)", r.cmd, r.value()),
                        n => n.to_string(),
                    })
                    .collect();
                if !cmds.is_empty() {
                    notes.push(format!(
                        "{serial}: {} ({}): Traktor command {} has no DECKS job; DECKS keeps {}.",
                        c.name(),
                        layer.name(),
                        cmds.join(", "),
                        m.get(*c, *layer).name()
                    ));
                }
            }
        }
    }
    Some((serial, m))
}

// ---- files ------------------------------------------------------------------------------------------

/// The app's data folder (where settings.txt lives).
pub fn data_dir() -> Option<std::path::PathBuf> {
    crate::app::Settings::file().and_then(|f| f.parent().map(|p| p.to_path_buf()))
}
pub fn mapping_path(dir: &std::path::Path, serial: &str) -> std::path::PathBuf {
    let safe: String = serial.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_uppercase();
    dir.join(format!("x1-mapping-{safe}.txt"))
}
/// The unit's saved mapping, or Traktor's default.
pub fn load_mapping_from(dir: &std::path::Path, serial: &str) -> Mapping {
    std::fs::read_to_string(mapping_path(dir, serial)).ok().and_then(|t| Mapping::parse(&t)).unwrap_or_else(Mapping::traktor_default)
}
pub fn save_mapping_to(dir: &std::path::Path, serial: &str, m: &Mapping) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(mapping_path(dir, serial), m.to_text())
}
pub fn load_settings_from(dir: &std::path::Path) -> X1Settings {
    std::fs::read_to_string(dir.join("x1.txt")).map(|t| X1Settings::parse(&t)).unwrap_or_default()
}
pub fn save_settings_to(dir: &std::path::Path, s: &X1Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("x1.txt"), s.to_text())
}

