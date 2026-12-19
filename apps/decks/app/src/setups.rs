//! HV-289: personal setups. A named setup keeps the SKIN (the Vinyl skin's look), the controller MAPPING and the MODE (the screen layout,
//! Vinyl being the vinyl mode, with its deck count) together; loading it puts all three back. One small text file per setup in the data
//! folder's `Setups` folder, written atomically. Settings data only: nothing runs at play time.

use std::path::{Path, PathBuf};

use crate::app::Layout;
use crate::keyboard::Mapping;
use crate::ui_vinyl::Look;

pub const HEADER: &str = "# DECKS personal setup v1";
const LEGACY_HEADER: &str = "# Harvesta personal setup v1";
const MAPPING_MARK: &str = "mapping:";
const EXT: &str = "setup";

/// The Vinyl skin's look: the choices of `Look` that are a look and not a test input.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Skin {
    pub full: bool,
    pub four: bool,
    pub mixer: bool,
}

impl Skin {
    pub fn of(look: &Look) -> Skin {
        Skin { full: look.full, four: look.four, mixer: look.mixer }
    }
    pub fn apply(self, look: &mut Look) {
        look.full = self.full;
        look.four = self.four;
        look.mixer = self.mixer;
    }
    /// The four looks the Layout Manager's Skin drop-down offers after "Keep current", in the board's order (HV-289 board GHSzThEjakcNLbQXewEs8g).
    pub const CHOICES: [Skin; 4] = [
        Skin { full: false, four: false, mixer: false },
        Skin { full: true, four: false, mixer: false },
        Skin { full: false, four: true, mixer: false },
        Skin { full: false, four: false, mixer: true },
    ];
    /// The board's words for the list and the drop-down.
    pub fn name(self) -> String {
        match (self.full, self.four, self.mixer) {
            (false, false, false) => "Vinyl: standard",
            (true, false, false) => "Vinyl: full record",
            (false, true, false) => "Vinyl: 4 records",
            (false, false, true) => "Vinyl: with mixer",
            _ => "Vinyl: custom",
        }
        .to_string()
    }
    /// The list row's words (the board's row reads "Full record"): the option's name without its "Vinyl: " and with a capital.
    pub fn row_name(self) -> String {
        let n = self.name();
        let n = n.strip_prefix("Vinyl: ").unwrap_or(&n);
        let mut c = n.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }
    /// Three digits for the layouts file: full, four, mixer.
    pub fn code(self) -> String {
        [self.full, self.four, self.mixer].iter().map(|&b| if b { '1' } else { '0' }).collect()
    }
    pub fn from_code(s: &str) -> Option<Skin> {
        let b: Vec<bool> = s.chars().map(|c| c == '1').collect();
        (s.len() == 3 && s.chars().all(|c| c == '0' || c == '1')).then(|| Skin { full: b[0], four: b[1], mixer: b[2] })
    }
}

/// One personal setup.
#[derive(Clone, Debug)]
pub struct Setup {
    pub name: String,
    /// The mode: the screen layout (Vinyl is the vinyl mode) and its deck count.
    pub mode: Layout,
    pub decks: u8,
    pub skin: Skin,
    /// The controller mapping, kept whole (its rows, device and deck assignment), so it comes back as it was saved.
    pub mapping: Option<Mapping>,
}

/// A setup's name as a file name: letters, digits, spaces, `-`, `_` and `.` (not leading), 1 to 40 of them, not a Windows device name.
/// None for anything else, so a name can never reach outside the Setups folder.
pub fn clean_name(s: &str) -> Option<String> {
    let s = s.trim();
    let ok_char = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
    if s.is_empty() || s.chars().count() > 40 || !s.chars().all(ok_char) || s.starts_with('.') || s.ends_with('.') {
        return None;
    }
    let stem = s.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    const DEVICES: [&str; 8] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "LPT1", "LPT2"];
    if DEVICES.contains(&stem.as_str()) {
        return None;
    }
    Some(s.to_string())
}

impl Setup {
    /// What the app is showing now: the mode with its deck count, the Vinyl skin's look and the mapping chosen on the Controller Manager page.
    pub fn capture(name: &str, mode: Layout, decks: u8, look: &Look, mapping: Option<&Mapping>) -> Option<Setup> {
        Some(Setup { name: clean_name(name)?, mode, decks: mode.clamp_decks(decks), skin: Skin::of(look), mapping: mapping.cloned() })
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("{HEADER}\nname={}\nmode={}\ndecks={}\nskin.full={}\nskin.four={}\nskin.mixer={}\n", self.name, self.mode.name(), self.decks, self.skin.full as u8, self.skin.four as u8, self.skin.mixer as u8);
        if let Some(m) = &self.mapping {
            s += MAPPING_MARK;
            s.push('\n');
            s += &m.to_text();
        }
        s
    }

    /// Reads a setup; None for anything that is not one (another file, a mode this version does not know, a name that is not a clean one).
    pub fn parse(text: &str) -> Option<Setup> {
        let mut lines = text.lines();
        if !matches!(lines.next()?.trim(), HEADER | LEGACY_HEADER) {
            return None;
        }
        let (mut name, mut mode, mut decks, mut skin) = (None, None, None, Skin::default());
        let mut rest = String::new();
        let mut in_mapping = false;
        for line in lines {
            if in_mapping {
                rest += line;
                rest.push('\n');
                continue;
            }
            if line.trim() == MAPPING_MARK {
                in_mapping = true;
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k {
                "name" => name = clean_name(v),
                "mode" => mode = Layout::from_name(v),
                "decks" => decks = v.parse::<u8>().ok(),
                "skin.full" => skin.full = v == "1",
                "skin.four" => skin.four = v == "1",
                "skin.mixer" => skin.mixer = v == "1",
                _ => {}
            }
        }
        let mode = mode?;
        let mapping = if in_mapping { Mapping::parse_all(&rest).into_iter().next() } else { None };
        Some(Setup { name: name?, mode, decks: mode.clamp_decks(decks?), skin, mapping })
    }

    /// Puts the mapping back: the mapping of that name in `maps` is replaced (in its place), else it is added; it becomes the one shown.
    /// Returns its place, or None for a setup without a mapping.
    pub fn restore_mapping(&self, maps: &mut Vec<Mapping>, sel: &mut usize) -> Option<usize> {
        let m = self.mapping.clone()?;
        let at = match maps.iter().position(|x| x.name == m.name) {
            Some(i) => {
                maps[i] = m;
                i
            }
            None => {
                maps.push(m);
                maps.len() - 1
            }
        };
        *sel = at;
        Some(at)
    }
}

/// What the Controller Manager page asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Req {
    Save(String),
    Load(String),
    Delete(String),
}

/// The state of the page's list.
#[derive(Default)]
pub struct SetupsUi {
    pub names: Vec<String>,
    pub loaded: bool,
    pub sel: Option<usize>,
    pub name: String,
    pub msg: String,
    pub request: Option<Req>,
    /// Another folder than the data folder's Setups (the tests).
    pub dir: Option<PathBuf>,
}

impl crate::app::App {
    /// Once per frame: reads the list the first time, then carries out what the page asked for.
    pub fn setups_frame(&mut self) {
        let dir = self.kb.setups.dir.clone().unwrap_or_else(dir);
        if !self.kb.setups.loaded {
            self.kb.setups.names = list(&dir);
            self.kb.setups.loaded = true;
        }
        let Some(req) = self.kb.setups.request.take() else { return };
        let msg = match req {
            Req::Save(name) => match Setup::capture(&name, self.layout, self.prefs.decks, &self.vinyl, self.kb.maps.get(self.kb.sel)) {
                Some(s) => match save(&dir, &s) {
                    Ok(()) => format!("Saved the setup \"{}\".", s.name),
                    Err(e) => format!("Could not save the setup: {e}"),
                },
                None => "That is not a usable setup name (letters, digits, spaces, - _ . ; up to 40).".to_string(),
            },
            Req::Load(name) => match load(&dir, &name) {
                Some(s) => {
                    // the mode with its deck count, the skin, the mapping
                    self.set_screen_layout(s.mode);
                    self.prefs.decks = s.decks;
                    self.sync_decks();
                    s.skin.apply(&mut self.vinyl);
                    s.restore_mapping(&mut self.kb.maps, &mut self.kb.sel);
                    self.kb.save();
                    format!("Loaded the setup \"{}\".", s.name)
                }
                None => format!("Could not read the setup \"{name}\"."),
            },
            Req::Delete(name) => {
                if delete(&dir, &name) {
                    self.kb.setups.sel = None;
                    format!("Deleted the setup \"{name}\".")
                } else {
                    format!("Could not delete the setup \"{name}\".")
                }
            }
        };
        self.kb.setups.names = list(&dir);
        self.kb.setups.msg = msg;
    }
}

/// The Setups folder.
pub fn dir() -> PathBuf {
    crate::library::data_dir().join("Setups")
}

fn file(dir: &Path, name: &str) -> Option<PathBuf> {
    Some(dir.join(format!("{}.{EXT}", clean_name(name)?)))
}

/// The names of the saved setups, sorted; other files and unreadable setups are not listed.
pub fn list(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT)))
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|t| Setup::parse(&t))
                .map(|s| s.name)
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// Saves (or replaces) a setup.
pub fn save(dir: &Path, s: &Setup) -> std::io::Result<()> {
    let path = file(dir, &s.name).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a usable setup name"))?;
    std::fs::create_dir_all(dir)?;
    crate::safe_write::write_atomic(&path, s.to_text().as_bytes(), false)
}

pub fn load(dir: &Path, name: &str) -> Option<Setup> {
    Setup::parse(&std::fs::read_to_string(file(dir, name)?).ok()?)
}

pub fn delete(dir: &Path, name: &str) -> bool {
    file(dir, name).is_some_and(|p| std::fs::remove_file(p).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::mixtrack_pro_fx;
    use super::Req;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta-setups-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn vinyl_setup(name: &str) -> Setup {
        let mut map = mixtrack_pro_fx(Some("Mixtrack Pro FX"), Some("Mixtrack Pro FX"));
        map.deck_map = [1, 0, 2, 3];
        Setup { name: name.into(), mode: Layout::Vinyl, decks: 2, skin: Skin { full: true, four: false, mixer: true }, mapping: Some(map) }
    }

    #[test]
    fn a_name_is_a_safe_file_name_or_nothing() {
        for ok in ["Gig", "Brother's rig".replace('\'', "").as_str(), "vinyl mode 2", "a-b_c.d", "  padded  "] {
            assert!(clean_name(ok).is_some(), "{ok:?}");
        }
        assert_eq!(clean_name("  padded  ").as_deref(), Some("padded"));
        for bad in ["", "   ", "..", ".hidden", "a/b", "a\\b", "C:x", "x:", "a*b", "a?b", "con", "NUL.txt", "name.", &"x".repeat(41), "tab\there", "new\nline"] {
            assert!(clean_name(bad).is_none(), "{bad:?}");
        }
        assert_eq!(clean_name(&"x".repeat(40)).map(|s| s.len()), Some(40));
    }

    #[test]
    fn a_setup_keeps_skin_mapping_and_mode_through_its_file() {
        let s = vinyl_setup("Numark vinyl");
        let back = Setup::parse(&s.to_text()).expect("it reads back");
        assert_eq!((back.name.as_str(), back.mode, back.decks, back.skin), ("Numark vinyl", Layout::Vinyl, 2, Skin { full: true, four: false, mixer: true }));
        let (a, b) = (s.mapping.as_ref().unwrap(), back.mapping.as_ref().unwrap());
        assert_eq!((b.name.as_str(), b.deck_map, b.rows.len(), b.is_midi()), (a.name.as_str(), [1, 0, 2, 3], a.rows.len(), true));
        assert_eq!(b.rows, a.rows, "every row, its message and its function");
        assert_eq!(b.to_text(), a.to_text());
    }

    #[test]
    fn a_setup_without_a_mapping_and_files_that_are_not_setups() {
        let s = Setup { mapping: None, ..vinyl_setup("plain") };
        let back = Setup::parse(&s.to_text()).unwrap();
        assert!(back.mapping.is_none());
        assert!(Setup::parse("").is_none());
        assert!(Setup::parse("# Harvesta keyboard mapping\nname=x\n").is_none(), "a mapping file is not a setup");
        assert!(Setup::parse(&s.to_text().replace("mode=Vinyl", "mode=Hologram")).is_none(), "a mode this version does not know");
        assert!(Setup::parse(&s.to_text().replace("name=plain", "name=../escape")).is_none(), "a name that could leave the folder");
        assert!(Setup::parse(&s.to_text().replace("decks=2\n", "")).is_none(), "no deck count");
        // the deck count is held to what the mode can draw (Vinyl: two)
        assert_eq!(Setup::parse(&s.to_text().replace("decks=2", "decks=4")).unwrap().decks, 2);
    }

    #[test]
    fn saving_listing_loading_replacing_and_deleting() {
        let d = temp("files");
        assert!(list(&d).is_empty(), "no folder yet");
        save(&d, &vinyl_setup("Zebra")).unwrap();
        save(&d, &vinyl_setup("alpha")).unwrap();
        std::fs::write(d.join("notes.txt"), "not a setup").unwrap();
        std::fs::write(d.join("broken.setup"), "garbage").unwrap();
        assert_eq!(list(&d), vec!["alpha".to_string(), "Zebra".to_string()], "sorted, only real setups");
        // saving under a name again replaces that setup
        let mut again = vinyl_setup("alpha");
        again.skin.four = true;
        again.mode = Layout::Essential;
        again.decks = 4;
        save(&d, &again).unwrap();
        assert_eq!(list(&d).len(), 2);
        let got = load(&d, "alpha").unwrap();
        assert_eq!((got.mode, got.decks, got.skin.four), (Layout::Essential, 4, true));
        assert!(load(&d, "missing").is_none() && load(&d, "../alpha").is_none());
        assert!(delete(&d, "Zebra") && !delete(&d, "Zebra") && !delete(&d, "..\\x"));
        assert_eq!(list(&d), vec!["alpha".to_string()]);
        assert!(save(&d, &Setup { name: "a/b".into(), ..vinyl_setup("x") }).is_err(), "an unusable name is refused");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn capture_takes_the_mode_skin_and_mapping_and_holds_the_deck_count_to_the_mode() {
        let look = Look { full: true, mixer: true, ..Default::default() };
        let map = mixtrack_pro_fx(None, None);
        let s = Setup::capture("My setup", Layout::Vinyl, 4, &look, Some(&map)).unwrap();
        assert_eq!((s.mode, s.decks, s.skin), (Layout::Vinyl, 2, Skin { full: true, four: false, mixer: true }));
        assert_eq!(s.mapping.as_ref().map(|m| m.name.as_str()), Some("Numark Mixtrack Pro FX"));
        assert!(Setup::capture("bad/name", Layout::Vinyl, 2, &look, None).is_none());
        assert_eq!(Setup::capture("x", Layout::Extended, 4, &look, None).unwrap().decks, 4);
    }

    #[test]
    fn loading_puts_the_mapping_back_in_its_place_or_adds_it() {
        let s = vinyl_setup("x");
        // the mapping of that name was edited since: it is replaced, in its place
        let mut edited = mixtrack_pro_fx(Some("Mixtrack Pro FX"), Some("Mixtrack Pro FX"));
        edited.rows.truncate(3);
        edited.deck_map = [0, 1, 2, 3];
        let mut maps = vec![Mapping::default_keyboard(), edited, Mapping::generic_midi()];
        let mut sel = 0;
        assert_eq!(s.restore_mapping(&mut maps, &mut sel), Some(1));
        assert_eq!((maps.len(), sel, maps[1].deck_map), (3, 1, [1, 0, 2, 3]));
        assert!(maps[1].rows.len() > 3, "its rows are back");
        // a mapping the app does not have is added and shown
        let mut maps = vec![Mapping::default_keyboard()];
        assert_eq!(s.restore_mapping(&mut maps, &mut sel), Some(1));
        assert_eq!((maps.len(), sel), (2, 1));
        // a setup without a mapping leaves the mappings alone
        let none = Setup { mapping: None, ..s };
        assert_eq!(none.restore_mapping(&mut maps, &mut sel), None);
        assert_eq!(maps.len(), 2);
    }

    /// The whole thing on the app: a vinyl-mode setup is saved, the app is changed in all three ways, and loading puts all three back.
    #[test]
    fn saving_and_loading_a_setup_restores_the_mode_the_skin_and_the_mapping_on_the_app() {
        let dir = temp("app");
        let d2 = dir.clone();
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || {
                use crate::app::App;
                let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
                crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
                let ctx = eframe::egui::Context::default();
                let cc = eframe::CreationContext::_new_kittest(ctx.clone());
                let mut app = App::new(&cc, Some(PathBuf::from("headless.png")), false);
                app.kb.setups.dir = Some(d2.clone());
                // the vinyl mode, the zoomed-out skin with the mixer, the Mixtrack's mapping with a deck assignment, shown on the page
                app.set_screen_layout(Layout::Vinyl);
                app.vinyl.full = true;
                app.vinyl.mixer = true;
                let mut map = mixtrack_pro_fx(None, None);
                map.deck_map = [1, 0, 2, 3];
                app.kb.maps.push(map);
                let at = app.kb.maps.len() - 1;
                app.kb.sel = at;
                app.kb.setups.request = Some(Req::Save("Brother vinyl".into()));
                app.setups_frame();
                assert_eq!(app.kb.setups.names, vec!["Brother vinyl".to_string()], "{}", app.kb.setups.msg);
                // everything changes
                app.set_screen_layout(Layout::Essential);
                app.vinyl.full = false;
                app.vinyl.mixer = false;
                app.kb.maps[at].deck_map = [0, 1, 2, 3];
                app.kb.maps[at].rows.truncate(2);
                app.kb.sel = 0;
                // and loading it puts all three back
                app.kb.setups.request = Some(Req::Load("Brother vinyl".into()));
                app.setups_frame();
                assert_eq!(app.layout, Layout::Vinyl, "{}", app.kb.setups.msg);
                assert_eq!((app.vinyl.full, app.vinyl.mixer, app.vinyl.four), (true, true, false));
                assert_eq!((app.kb.sel, app.kb.maps[at].deck_map), (at, [1, 0, 2, 3]));
                assert!(app.kb.maps[at].rows.len() > 2, "its rows are back");
                assert_eq!(app.kb.maps.len(), at + 1, "the mapping was put back in its place, not added again");
                // a request to delete it
                app.kb.setups.request = Some(Req::Delete("Brother vinyl".into()));
                app.setups_frame();
                assert!(app.kb.setups.names.is_empty());
                // an unusable name is refused with a message
                app.kb.setups.request = Some(Req::Save("../x".into()));
                app.setups_frame();
                assert!(app.kb.setups.msg.contains("not a usable setup name") && app.kb.setups.names.is_empty());
            })
            .unwrap()
            .join()
            .expect("the app test ran");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-289: a Vinyl layout that holds a skin puts it on the app when it is shown; one without leaves the skin as it was.
    #[test]
    fn showing_a_layout_puts_its_skin_on_the_app() {
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(|| {
                use crate::app::App;
                let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
                crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
                let ctx = eframe::egui::Context::default();
                let cc = eframe::CreationContext::_new_kittest(ctx.clone());
                let mut app = App::new(&cc, Some(PathBuf::from("headless.png")), false);
                let v = app.prefs.layouts.list.iter().position(|l| l.base == Layout::Vinyl).expect("a Vinyl layout");
                app.vinyl.full = false;
                app.vinyl.four = false;
                app.vinyl.mixer = false;
                app.set_screen_layout(Layout::Vinyl);
                assert_eq!(Skin::of(&app.vinyl), Skin::default(), "no skin held: the look is left as it was");
                app.prefs.layouts.list[v].skin = Some(Skin { full: true, four: false, mixer: true });
                app.set_screen_layout(Layout::Essential);
                app.set_screen_layout(Layout::Vinyl);
                assert_eq!(Skin::of(&app.vinyl), Skin { full: true, four: false, mixer: true });
            })
            .unwrap()
            .join()
            .expect("the app test ran");
    }

    #[test]
    fn the_skin_is_applied_to_the_look_and_nothing_else_of_it() {
        let mut look = Look { ring_compare: true, ..Default::default() };
        Skin { full: true, four: true, mixer: false }.apply(&mut look);
        assert_eq!((look.full, look.four, look.mixer, look.ring_compare), (true, true, false, true));
        assert_eq!(Skin::of(&look), Skin { full: true, four: true, mixer: false });
    }
}
