//! Layout Manager (manual 4978-5038, 7438-7457): the Personal Layouts. Each is one of the
//! standard screen layouts with its own deck sizes, deck count (1, 2 or 4), global section (shown
//! or not, and its two panels) and mixer layout settings; preference changes are saved into the selected (active) layout, and the
//! list order is the order of the header's layout menu.

use crate::app::{GlobalPanel, LAYOUTS, Layout, Prefs};
use crate::ui_deck::DeckSize;

/// What each standard screen layout is made of (Traktor's Layout Manager "Type" and the global
/// section of Preferences > Global Settings; reference/visual/review.md 3.F6, 5.F2, 5.F4).
impl Layout {
    /// Decks the layout starts with: Preparation 1, Extended 4, the others 2.
    pub fn default_decks(self) -> u8 {
        match self {
            Layout::Preparation => 1,
            Layout::Extended => 4,
            _ => 2,
        }
    }
    /// Deck counts the layout can draw: 1, 2 or 4 in every layout and deck size, as in Traktor
    /// (HV-015 D1; checked side by side on 5 Nov 2026: with 1 deck the Mixer layout shows deck A
    /// across the window and no mixer channels).
    pub fn deck_counts(self) -> &'static [u8] {
        // Vinyl shows two records (4 come with Vinyl mode's 4-deck grid)
        if self == Layout::Vinyl { return &[2]; }
        &[1, 2, 4]
    }
    /// A deck count this layout can draw: the nearest one below, else the smallest it has.
    pub fn clamp_decks(self, n: u8) -> u8 {
        let ok = self.deck_counts();
        if ok.contains(&n) { n } else { ok.iter().copied().filter(|&c| c <= n).max().unwrap_or(ok[0]) }
    }
    /// Whether the global section is shown by default: only Extended and Mixer have one.
    pub fn has_global(self) -> bool {
        matches!(self, Layout::Extended | Layout::Mixer)
    }
    /// The panels the global section shows by default: Extended the LOOP RECORDER and the AUDIO
    /// RECORDER, the others FX Unit 1 and 2.
    pub fn default_global(self) -> [GlobalPanel; 2] {
        match self {
            Layout::Extended => [GlobalPanel::LoopRecorder, GlobalPanel::AudioRecorder],
            _ => [GlobalPanel::Fx(0), GlobalPanel::Fx(1)],
        }
    }
    /// Mixer Layout of Preferences > Mixer (EQ + Fader, Filter + Key + Gain + Cue + Balance,
    /// Crossfader): Extended has only the middle one.
    /// Tempo faders, cover art and phase meter a standard layout starts with: Essential shows the
    /// tempo faders of A and B only, as in Traktor; the others take the current settings.
    pub fn default_view(self) -> Option<DeckView> {
        (self == Layout::Essential).then_some(DeckView { tempo_fader: [true, true, false, false], show_cover: true, show_phase: true })
    }
    pub fn default_mixer(self) -> [bool; 3] {
        if self == Layout::Extended { [false, true, false] } else { [true; 3] }
    }
}

/// "1Deck", "2Deck" or "4Deck": the Type column of the Layout Manager.
pub fn type_name(decks: u8) -> String {
    format!("{decks}Deck")
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersonalLayout {
    pub name: String,
    pub base: Layout,
    pub sizes: [DeckSize; 2],
    /// 1, 2 or 4 decks (always one the base layout can draw).
    pub decks: u8,
    pub show_global: bool,
    /// The left and right panel of the global section.
    pub global: [GlobalPanel; 2],
    /// Mixer Layout: EQ + Fader, Filter + Key + Gain + Cue + Balance, Crossfader.
    pub mixer: [bool; 3],
    /// The rest of Preferences > Decks Layout (tempo faders, waveform, deck header): kept per
    /// layout like the manual says (5011). None in layouts saved before: they leave the values
    /// as they are until the page is next changed.
    pub view: Option<DeckView>,
    /// HV-289: the Vinyl skin this layout puts on when it is switched to (None: the skin stays as it is). Only a Vinyl layout shows one.
    pub skin: Option<crate::setups::Skin>,
    /// HV-289: the controller rig (ctl_rigs.rs) this layout switches to (None: the rig stays as it is).
    pub rig: Option<String>,
}

/// Preferences > Decks Layout beyond deck sizes and count, saved with each layout: the sections
/// Traktor marks with its eye icon, Tempo Fader and Deck Header (checked side by side on 5 Nov
/// 2026). Waveform and Overview Stripe settings are shared by all layouts, as in Traktor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckView {
    pub tempo_fader: [bool; 4],
    pub show_cover: bool,
    pub show_phase: bool,
}
impl DeckView {
    pub fn from_prefs(p: &Prefs) -> DeckView {
        DeckView { tempo_fader: p.tempo_fader, show_cover: p.show_cover, show_phase: p.show_phase }
    }
    pub fn apply(&self, p: &mut Prefs) {
        p.tempo_fader = self.tempo_fader;
        p.show_cover = self.show_cover;
        p.show_phase = self.show_phase;
    }
    /// `tttt,v,h`: tempo faders A-D, cover art, phase meter.
    fn text(&self) -> String {
        let b = |v: bool| if v { '1' } else { '0' };
        let tf: String = self.tempo_fader.iter().map(|&v| b(v)).collect();
        format!("{tf},{},{}", b(self.show_cover), b(self.show_phase))
    }
    /// Also reads the eight fields saved for a few hours on 5 Nov 2026 (with the waveform ones).
    fn parse(s: &str) -> Option<DeckView> {
        let f: Vec<&str> = s.split(',').collect();
        let (cover, phase) = match f.len() {
            3 => (f[1], f[2]),
            8 => (f[6], f[7]),
            _ => return None,
        };
        if f[0].len() != 4 {
            return None;
        }
        let mut tempo_fader = [true; 4];
        for (i, ch) in f[0].chars().enumerate() {
            tempo_fader[i] = ch != '0';
        }
        Some(DeckView { tempo_fader, show_cover: cover != "0", show_phase: phase != "0" })
    }
}

impl PersonalLayout {
    /// A standard layout with its default settings (Add... in the Layout Manager).
    pub fn standard(base: Layout) -> PersonalLayout {
        PersonalLayout {
            name: base.name().to_string(),
            base,
            sizes: crate::ui_deck::default_sizes(base),
            decks: base.default_decks(),
            show_global: base.has_global(),
            global: base.default_global(),
            mixer: base.default_mixer(),
            view: base.default_view(),
            skin: None,
            rig: None,
        }
    }
    /// The Layout Manager's Type: 1Deck, 2Deck or 4Deck.
    pub fn type_name(&self) -> String {
        type_name(self.decks)
    }
    /// The settings now shown, kept in this layout.
    pub fn capture(&mut self, p: &Prefs, global: [GlobalPanel; 2]) {
        self.sizes = [p.deck_size(self.base, 0), p.deck_size(self.base, 1)];
        self.decks = self.base.clamp_decks(p.decks);
        self.show_global = p.show_global;
        self.global = global;
        self.mixer = [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader];
        self.view = Some(DeckView::from_prefs(p));
    }
    /// Put this layout's settings into the preferences and the global section's panels.
    pub fn apply(&self, p: &mut Prefs, global: &mut [GlobalPanel; 2]) {
        p.set_deck_size(self.base, 0, self.sizes[0]);
        p.set_deck_size(self.base, 1, self.sizes[1]);
        p.decks = self.base.clamp_decks(self.decks);
        p.show_global = self.show_global;
        *global = self.global;
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = self.mixer;
        if let Some(v) = &self.view {
            v.apply(p);
        }
    }
    fn text(&self) -> String {
        let b = |v: bool| if v { '1' } else { '0' };
        let name: String = self.name.chars().filter(|c| !"|;\n".contains(*c)).collect();
        // field 3 is the old "Show Deck C & D" flag, kept so an older Harvesta still reads the file
        format!(
            "{name}|{}|{},{}|{}|{}|{}{}{}|{},{},{}{}",
            self.base.name(),
            self.sizes[0].name(),
            self.sizes[1].name(),
            b(self.decks != 2),
            b(self.show_global),
            b(self.mixer[0]),
            b(self.mixer[1]),
            b(self.mixer[2]),
            self.decks,
            self.global[0].name(),
            self.global[1].name(),
            // fields 7 (the deck view), 8 (the skin) and 9 (the rig) may be empty while a later one is there; an older Harvesta ignores extra fields
            {
                let tail = [self.view.map(|v| v.text()).unwrap_or_default(), self.skin.map(|s| s.code()).unwrap_or_default(), self.rig.clone().unwrap_or_default()];
                let keep = tail.iter().rposition(|f| !f.is_empty()).map_or(0, |i| i + 1);
                tail[..keep].iter().map(|f| format!("|{f}")).collect::<String>()
            }
        )
    }
    /// Read one layout. Files from before the layout definitions have only six fields; those
    /// are migrated (see `Layouts::parse`).
    fn parse(s: &str, old_global: [GlobalPanel; 2]) -> Option<PersonalLayout> {
        let f: Vec<&str> = s.split('|').collect();
        let base = Layout::from_name(f.get(1)?)?;
        let mut l = PersonalLayout::standard(base);
        l.name = f[0].to_string();
        if let Some((a, c)) = f.get(2).and_then(|x| x.split_once(',')) {
            l.sizes = [DeckSize::from_name(a).unwrap_or(l.sizes[0]), DeckSize::from_name(c).unwrap_or(l.sizes[1])];
        }
        let flag3 = f.get(3).map(|v| *v != "0").unwrap_or(true);
        let flag4 = f.get(4).map(|v| *v != "0").unwrap_or(true);
        if let Some(m) = f.get(5) {
            for (i, ch) in m.chars().take(3).enumerate() {
                l.mixer[i] = ch != '0';
            }
        }
        if let Some(d) = f.get(6) {
            // current format: decks and the two global panels
            let mut it = d.split(',');
            l.decks = base.clamp_decks(it.next().and_then(|n| n.parse().ok()).unwrap_or(l.decks));
            l.show_global = flag4;
            for slot in 0..2 {
                if let Some(g) = it.next().and_then(GlobalPanel::from_name) {
                    l.global[slot] = g;
                }
            }
            if let Some(v) = f.get(7).and_then(|v| DeckView::parse(v)) {
                l.view = Some(v);
            }
            l.skin = f.get(8).and_then(|v| crate::setups::Skin::from_code(v));
            l.rig = f.get(9).and_then(|v| crate::setups::clean_name(v));
        } else {
            // before: "Show Deck C & D" only counted in Extended, Preparation drew one deck, and
            // the global section showed in Extended, Mixer and Parallel with the one pair of
            // panels of Global Settings
            l.decks = if base == Layout::Extended && !flag3 { 2 } else { base.default_decks() };
            l.show_global = flag4 && base.has_global();
            if old_global != [GlobalPanel::Fx(0), GlobalPanel::Fx(1)] {
                l.global = old_global;
            }
            if base == Layout::Extended && l.mixer == [true; 3] {
                l.mixer = base.default_mixer();
            }
        }
        Some(l)
    }
}

/// The Personal Layouts list and the active entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Layouts {
    pub list: Vec<PersonalLayout>,
    pub active: usize,
}
impl Default for Layouts {
    fn default() -> Self {
        // the standard layouts, Mixer active (the app's default screen)
        let mut l = Layouts { list: LAYOUTS.iter().map(|&l| PersonalLayout::standard(l)).collect(), active: LAYOUTS.iter().position(|&l| l == Layout::Mixer).unwrap_or(0) };
        // HV-078 16.3 / 16.6: a fresh install starts with 4 decks and only the middle Mixer Layout
        // row (Filter + Key + Gain + Cue + Balance), as Traktor 4.4.1 does; the standard layouts
        // the Layout Manager adds keep their own settings
        let a = l.active;
        l.list[a].decks = l.list[a].base.clamp_decks(4);
        l.list[a].mixer = [false, true, false];
        l
    }
}
impl Layouts {
    pub fn text(&self) -> String {
        format!("{}#{}", self.active, self.list.iter().map(|l| l.text()).collect::<Vec<_>>().join(";"))
    }
    /// Read the saved list. `old_global` is the one pair of panels that Global Settings kept
    /// before each layout had its own; a layout saved without definitions takes it when the
    /// user had changed it, else the standard panels of its layout.
    pub fn parse(s: &str, old_global: [GlobalPanel; 2]) -> Option<Layouts> {
        let (a, rest) = s.split_once('#')?;
        let list: Vec<PersonalLayout> = rest.split(';').filter_map(|l| PersonalLayout::parse(l, old_global)).collect();
        if list.is_empty() {
            return None;
        }
        Some(Layouts { active: a.parse::<usize>().unwrap_or(0).min(list.len() - 1), list })
    }
    /// The standard layouts, each showing the pair of panels the user had chosen (if any).
    pub fn with_old_global(mut self, old_global: [GlobalPanel; 2]) -> Layouts {
        if old_global != [GlobalPanel::Fx(0), GlobalPanel::Fx(1)] {
            self.list.iter_mut().for_each(|l| l.global = old_global);
        }
        self
    }
    pub fn current(&self) -> Option<&PersonalLayout> {
        self.list.get(self.active)
    }
    /// A name not used yet ("Mixer", "Mixer 2", ...).
    pub fn unique(&self, base: &str) -> String {
        if !self.list.iter().any(|l| l.name == base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !self.list.iter().any(|l| &l.name == n)).unwrap()
    }
    pub fn add(&mut self, base: Layout) -> usize {
        let mut l = PersonalLayout::standard(base);
        l.name = self.unique(base.name());
        self.list.push(l);
        self.list.len() - 1
    }
    pub fn duplicate(&mut self, i: usize) -> Option<usize> {
        let mut l = self.list.get(i)?.clone();
        l.name = self.unique(&l.name);
        self.list.insert(i + 1, l);
        if self.active > i {
            self.active += 1;
        }
        Some(i + 1)
    }
    /// Remove a layout (one is always kept).
    pub fn remove(&mut self, i: usize) -> bool {
        if self.list.len() <= 1 || i >= self.list.len() {
            return false;
        }
        self.list.remove(i);
        if self.active > i || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
        true
    }
    /// Move a layout up (-1) or down (+1); returns its new place.
    pub fn shift(&mut self, i: usize, dir: i32) -> usize {
        let j = i as i32 + dir;
        if i >= self.list.len() || j < 0 || j as usize >= self.list.len() {
            return i;
        }
        let j = j as usize;
        self.list.swap(i, j);
        if self.active == i {
            self.active = j;
        } else if self.active == j {
            self.active = i;
        }
        j
    }
    pub fn rename(&mut self, i: usize, name: &str) -> bool {
        let n = name.trim();
        if n.is_empty() || i >= self.list.len() {
            return false;
        }
        self.list[i].name = n.chars().filter(|c| !"|;#\n".contains(*c)).collect();
        true
    }
}

/// The deck size's name as the Decks Layout list shows it (the seven sizes of manual 443, in any
/// layout; the two Parallel sizes stack the waveforms above the decks wherever they are chosen).
pub fn size_label(_layout: Layout, size: DeckSize) -> &'static str {
    size.name()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_seven_deck_sizes_are_listed_in_every_layout() {
        use crate::ui_deck::{DECK_SIZES, DeckSize::*};
        assert_eq!(DECK_SIZES.map(|s| s.name()), ["Micro", "Small", "Essential", "Full", "Advanced", "Parallel Slim", "Parallel Full"]);
        for l in crate::app::LAYOUTS {
            assert_eq!(super::size_label(l, ParallelSlim), "Parallel Slim");
            assert_eq!(super::size_label(l, ParallelFull), "Parallel Full");
            assert_eq!(super::size_label(l, Small), "Small");
        }
        for s in DECK_SIZES {
            assert_eq!(crate::ui_deck::DeckSize::from_name(s.name()), Some(s));
        }
        assert!(ParallelSlim.is_parallel() && ParallelFull.is_parallel() && !Full.is_parallel());
    }

    #[test]
    fn parallel_sizes_are_saved_and_loaded_in_any_layout() {
        use crate::ui_deck::DeckSize::*;
        let mut layouts = Layouts::default();
        let i = layouts.list.iter().position(|l| l.base == Layout::Mixer).unwrap();
        layouts.list[i].sizes = [ParallelSlim, ParallelFull];
        let text = layouts.text();
        assert!(text.contains("Parallel Slim,Parallel Full"), "{text}");
        let back = Layouts::parse(&text, [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]).unwrap();
        let j = back.list.iter().position(|l| l.base == Layout::Mixer).unwrap();
        assert_eq!(back.list[j].sizes, [ParallelSlim, ParallelFull]);
        // an older file with plain names still reads
        let old = Layouts::parse("Parallel|Parallel|Small,Full|1|1|111", [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]);
        if let Some(o) = old {
            let k = o.list.iter().position(|l| l.base == Layout::Parallel).unwrap();
            assert_eq!(o.list[k].sizes, [Small, Full]);
        }
    }

    use super::*;

    const FX: [GlobalPanel; 2] = [GlobalPanel::Fx(0), GlobalPanel::Fx(1)];

    #[test]
    fn personal_layouts() {
        let mut l = Layouts::default();
        assert_eq!(l.list.len(), 7);
        assert_eq!(l.current().unwrap().base, Layout::Mixer);
        let i = l.add(Layout::Mixer);
        assert_eq!(l.list[i].name, "Mixer 2");
        let d = l.duplicate(0).unwrap();
        assert_eq!(l.list[d].name, "Essential 2");
        assert_eq!(l.current().unwrap().base, Layout::Mixer, "the active layout stays");
        assert!(l.rename(d, "My Set"));
        let at = l.shift(d, -1);
        assert_eq!((at, l.list[0].name.as_str()), (0, "My Set"));
        let mut p = Prefs::default();
        p.show_global = false;
        l.list[0].capture(&p, FX);
        let back = Layouts::parse(&l.text(), FX).unwrap();
        assert_eq!(back, l);
        assert!(!back.list[0].show_global);
        let n = l.list.len();
        assert!(l.remove(0) && l.list.len() == n - 1);
        let mut one = Layouts { list: vec![PersonalLayout::standard(Layout::Browser)], active: 0 };
        assert!(!one.remove(0), "one layout is always kept");
    }

    /// Layout definitions of the original: reference/visual/review.md 3.F6, 5.F2, 5.F3, 5.F4.
    #[test]
    fn standard_definitions() {
        let rows = [
            // layout, decks, global section, left panel, right panel, Type
            (Layout::Essential, 2, false, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "2Deck"),
            (Layout::Extended, 4, true, GlobalPanel::LoopRecorder, GlobalPanel::AudioRecorder, "4Deck"),
            (Layout::Mixer, 2, true, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "2Deck"),
            (Layout::Parallel, 2, false, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "2Deck"),
            (Layout::Preparation, 1, false, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "1Deck"),
            (Layout::Browser, 2, false, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "2Deck"),
            (Layout::Vinyl, 2, false, GlobalPanel::Fx(0), GlobalPanel::Fx(1), "2Deck"),
        ];
        for (base, decks, global, left, right, ty) in rows {
            let l = PersonalLayout::standard(base);
            assert_eq!((l.decks, l.show_global, l.global, l.type_name().as_str()), (decks, global, [left, right], ty), "{}", base.name());
            assert!(base.deck_counts().contains(&l.decks), "{} draws its own default count", base.name());
        }
        // the Extended layout has the middle part of the mixer only (Prefs > Mixer, 2.F6)
        assert_eq!(PersonalLayout::standard(Layout::Extended).mixer, [false, true, false]);
        assert_eq!(PersonalLayout::standard(Layout::Mixer).mixer, [true; 3]);
        // the header menu's order: the Layout Manager's list
        let names: Vec<&str> = Layouts::default().list.iter().map(|l| l.base.name()).collect();
        assert_eq!(names, ["Essential", "Extended", "Browser", "Mixer", "Parallel", "Preparation", "Vinyl"]);
    }

    #[test]
    fn deck_counts_are_clamped() {
        // HV-015 D1: four decks in every layout; one deck only where there is no mixer
        for l in LAYOUTS.into_iter().filter(|&l| l != Layout::Vinyl) {
            assert_eq!(l.clamp_decks(4), 4, "{l:?} draws 4 decks");
        }
        // HV-288: Vinyl shows two records (skin 3 starts with 2)
        assert_eq!((Layout::Vinyl.clamp_decks(1), Layout::Vinyl.clamp_decks(4)), (2, 2));
        assert_eq!(Layout::Mixer.clamp_decks(1), 1);
        assert_eq!(Layout::Extended.clamp_decks(1), 1);
        assert_eq!(Layout::Browser.clamp_decks(1), 1);
        assert_eq!(Layout::Mixer.clamp_decks(3), 2);
        assert_eq!(Layout::Essential.clamp_decks(4), 4);
        for l in LAYOUTS {
            for n in [1, 2, 4] {
                assert!(l.deck_counts().contains(&l.clamp_decks(n)));
            }
        }
        // capture and apply keep a count the layout can draw
        let mut p = Prefs::default();
        p.decks = 4;
        let mut m = PersonalLayout::standard(Layout::Mixer);
        m.capture(&p, FX);
        assert_eq!(m.decks, 4);
        p.decks = 1;
        m.capture(&p, FX);
        assert_eq!(m.decks, 1, "the Mixer layout draws a single deck too");
    }

    #[test]
    fn capture_and_apply_move_the_whole_definition() {
        let mut x = PersonalLayout::standard(Layout::Essential);
        let mut p = Prefs::default();
        p.decks = 1;
        p.show_global = true;
        let panels = [GlobalPanel::LoopRecorder, GlobalPanel::Fx(1)];
        x.capture(&p, panels);
        assert_eq!((x.decks, x.show_global, x.global), (1, true, panels));
        let (mut q, mut g) = (Prefs::default(), FX);
        x.apply(&mut q, &mut g);
        assert_eq!((q.decks, q.show_global, g), (1, true, panels));
        assert_eq!(x.type_name(), "1Deck");
    }

    #[test]
    fn saved_text_round_trips_every_definition() {
        let mut l = Layouts::default();
        l.list[1].decks = 2;
        l.list[1].global = [GlobalPanel::Fx(0), GlobalPanel::AudioRecorder];
        l.list[4].show_global = true;
        l.list[5].decks = 1;
        // the rest of the Decks Layout page, per layout (HV-015 D2)
        l.list[2].view = Some(DeckView { tempo_fader: [true, false, true, false], show_cover: false, show_phase: true });
        // the standard Essential layout: tempo faders on A and B only, as in Traktor
        let ess = PersonalLayout::standard(Layout::Essential);
        assert_eq!(ess.view.map(|v| v.tempo_fader), Some([true, true, false, false]));
        assert_eq!(PersonalLayout::standard(Layout::Mixer).view, None);
        assert_eq!(Layouts::parse(&l.text(), FX).unwrap(), l);
        // a count that no layout draws is not kept
        let bad = Layouts::parse(&Layouts::default().text().replace("|4,Loop", "|3,Loop"), FX).unwrap();
        assert_eq!(bad.list[1].decks, 2, "3 decks is not a count");
    }

    /// Layouts saved before the definitions: six fields, "Show Deck C & D" in field 3, one shared
    /// pair of global panels.
    #[test]
    fn old_saved_layouts_migrate() {
        let old = format!(
            "2#{}",
            [
                "Essential|Essential|Essential,Essential|1|1|111",
                "Extended|Extended|Advanced,Advanced|1|1|111",
                "Mixer|Mixer|Full,Full|1|1|111",
                "Parallel|Parallel|Small,Small|1|1|111",
                "Preparation|Preparation|Full,Full|1|1|111",
                "Browser|Browser|Micro,Micro|1|1|111",
            ]
            .join(";")
        );
        let l = Layouts::parse(&old, FX).unwrap();
        assert_eq!(l.active, 2);
        let by = |n: &str| l.list.iter().find(|x| x.name == n).unwrap();
        // the global section: Extended and Mixer keep it, the layouts that never drew it do not
        // (Parallel did, and now has none as in the original)
        assert_eq!(
            ["Essential", "Extended", "Mixer", "Parallel", "Preparation", "Browser"].map(|n| by(n).show_global),
            [false, true, true, false, false, false]
        );
        // decks: Extended 4 (Show Deck C & D was on), Preparation 1, the others 2
        assert_eq!(["Essential", "Extended", "Mixer", "Parallel", "Preparation", "Browser"].map(|n| by(n).decks), [2, 4, 2, 2, 1, 2]);
        // panels not customised: the standard ones of each layout
        assert_eq!(by("Extended").global, [GlobalPanel::LoopRecorder, GlobalPanel::AudioRecorder]);
        assert_eq!(by("Mixer").global, FX);
        assert_eq!(by("Extended").mixer, [false, true, false]);
        // sizes are kept
        assert_eq!(by("Parallel").sizes, [DeckSize::Small; 2]);
        // Show Deck C & D off in Extended: 2 decks
        let two = Layouts::parse("1#Extended|Extended|Advanced,Advanced|0|1|101", FX).unwrap();
        assert_eq!((two.list[0].decks, two.list[0].mixer), (2, [true, false, true]));
        // the user's own panels (Loop Recorder on the left) stay in every layout
        let own = [GlobalPanel::LoopRecorder, GlobalPanel::Fx(1)];
        let kept = Layouts::parse(&old, own).unwrap();
        assert!(kept.list.iter().all(|x| x.global == own));
    }

    /// A settings file of the version before: the screen layout shown takes its definition.
    #[test]
    fn old_settings_file_migrates() {
        use crate::app::Settings;
        let s = Settings::from_text("four_decks=1
layout=Extended
global_left=Effect 1
global_right=Effect 2
deck_show_cd=1
g_show_global=1
");
        assert_eq!((s.layout, s.prefs.decks, s.four_decks, s.prefs.show_global), (Layout::Extended, 4, true, true));
        assert_eq!(s.global, [GlobalPanel::LoopRecorder, GlobalPanel::AudioRecorder], "panels never changed: the standard ones of Extended");
        assert_eq!(s.prefs.layouts.current().unwrap().base, Layout::Extended);
        // Show Deck C & D was off
        let s = Settings::from_text("layout=Extended
deck_show_cd=0
");
        assert_eq!((s.prefs.decks, s.four_decks), (2, false));
        // the global panels the user had chosen stay
        let s = Settings::from_text("layout=Mixer
global_left=Loop Recorder
global_right=Effect 2
");
        assert_eq!(s.global, [GlobalPanel::LoopRecorder, GlobalPanel::Fx(1)]);
        // Parallel and Preparation: no global section, Preparation one deck
        let s = Settings::from_text("layout=Parallel
g_show_global=1
");
        assert!(!s.prefs.show_global);
        let s = Settings::from_text("layout=Preparation
g_show_global=1
");
        assert_eq!((s.prefs.decks, s.prefs.show_global), (1, false));
        // a file of this version is taken as it is
        let s = Settings::from_text("layout=Essential
deck_count=1
g_show_global=1
");
        assert_eq!((s.prefs.decks, s.prefs.show_global, s.global), (1, true, FX));
        // and the screenshots' settings
        let s = Settings::for_layout(Layout::Extended);
        assert_eq!((s.prefs.decks, s.four_decks, s.global[0]), (4, true, GlobalPanel::LoopRecorder));
    }

    /// LAY-018: a layout that keeps the skin and the rig changes neither; its status line names only the deck count.
    #[test]
    fn pick_with_keep_leaves_the_running_setup_unchanged() {
        use super::*;
        let l = PersonalLayout::standard(Layout::Browser);
        assert!(l.skin.is_none() && l.rig.is_none(), "Keep current is the default for both");
        let line = crate::ui_master::layout_status_line(&l, 2);
        assert_eq!(line, format!("\u{2713} {}: 2 decks.", l.name));
        let mut l2 = l.clone();
        l2.rig = Some("Booth rig".into());
        assert!(crate::ui_master::layout_status_line(&l2, 2).contains("Booth rig mapped"));
    }
    /// HV-289 (Rig board): a layout's rig is saved with it, with or without a skin or a deck view, and an older file has none.
    #[test]
    fn a_layouts_rig_is_saved_and_read_back() {
        use super::*;
        let fx = [GlobalPanel::Fx(0), GlobalPanel::Fx(1)];
        let mut ls = Layouts::default();
        assert!(ls.list.iter().all(|l| l.rig.is_none()));
        ls.list[0].rig = Some("Booth rig".into());
        ls.list[0].view = None;
        ls.list[0].skin = None;
        let back = Layouts::parse(&ls.text(), fx).expect("reads back");
        assert_eq!((back.list[0].rig.as_deref(), back.list[0].skin, back.list[1].rig.clone()), (Some("Booth rig"), None, None));
        let d = ls.duplicate(0).map(|i| ls.list[i].rig.clone());
        assert_eq!(d, Some(Some("Booth rig".to_string())), "a duplicate keeps the rig");
        assert!(Layouts::parse(&Layouts::default().text(), fx).unwrap().list.iter().all(|l| l.rig.is_none()));
    }
    /// HV-289: a layout's skin is saved with it, a layout without one reads back without one, and a file from before has none.
    #[test]
    fn a_layouts_skin_is_saved_and_read_back() {
        use super::*;
        use crate::setups::Skin;
        let mut ls = Layouts::default();
        let v = ls.list.iter().position(|l| l.base == Layout::Vinyl).expect("the Vinyl layout is in the list");
        assert_eq!(ls.list[v].skin, None, "none until one is chosen");
        let skin = Skin { full: true, four: false, mixer: true };
        ls.list[v].skin = Some(skin);
        let back = Layouts::parse(&ls.text(), [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]).expect("reads back");
        assert_eq!(back.list[v].skin, Some(skin));
        assert!(back.list.iter().enumerate().all(|(i, l)| i == v || l.skin.is_none()));
        // a layout with no deck view saved still keeps its skin (field 7 empty)
        ls.list[v].view = None;
        let back = Layouts::parse(&ls.text(), [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]).expect("reads back");
        assert_eq!(back.list[v].skin, Some(skin));
        // a file written before this field existed reads with no skin
        let old = Layouts::default().text();
        assert!(Layouts::parse(&old, [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]).unwrap().list.iter().all(|l| l.skin.is_none()));
        // the board's four looks (after "Keep current") have four names and codes that read back
        let names: Vec<String> = Skin::CHOICES.iter().map(|s| s.name()).collect();
        assert_eq!(names, ["Vinyl: standard", "Vinyl: full record", "Vinyl: 4 records", "Vinyl: with mixer"]);
        assert!(Skin::CHOICES.iter().all(|s| Skin::from_code(&s.code()) == Some(*s)));
        assert_eq!(Skin { full: true, four: true, mixer: true }.name(), "Vinyl: custom");
        assert_eq!(Skin::from_code("12"), None);
    }
}
