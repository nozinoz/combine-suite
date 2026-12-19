//! HV-289 (1.2, Rig board GHSzThEjakcNLbQXewEs8g): a controller RIG is the whole set of controllers played together (2 X1, the DB2, a tablet,
//! the keyboard) as ONE named entry with its own preferred views (layout, skin, decks). Copy it, add a controller to the copy, and the
//! original stays as it was; "Switch back" returns to it. One small text file per rig in the data folder's `ControllerRigs` folder.
//! (Not `rig.rs`: that is the machine profile, audio cards and devices.) Settings data only: nothing runs at play time.

use std::path::{Path, PathBuf};

use crate::setups::{clean_name, Skin};

const HEADER: &str = "# DECKS controller rig v1";
const LEGACY_HEADER: &str = "# Harvesta controller rig v1";
const EXT: &str = "ctlrig";
const ACTIVE: &str = "active.txt";

/// What a device of a rig is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A Traktor X1 unit (by serial).
    X1,
    /// A MIDI or keyboard mapping (by its name).
    Mapping,
    /// A tablet screen over the network (listed by name; the app has no device data for it yet).
    Screen,
}

impl Kind {
    fn code(self) -> &'static str {
        match self {
            Kind::X1 => "x1",
            Kind::Mapping => "map",
            Kind::Screen => "screen",
        }
    }
    fn from_code(s: &str) -> Option<Kind> {
        Some(match s {
            "x1" => Kind::X1,
            "map" => Kind::Mapping,
            "screen" => Kind::Screen,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dev {
    pub kind: Kind,
    /// Serial (X1) or mapping name.
    pub id: String,
    /// The words of the list ("1st controller", "Xone:DB2").
    pub label: String,
    /// Its connection ("USB", "MIDI USB", "network", "built in").
    pub link: String,
}

/// The rig's preferred views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Views {
    /// Name of the Personal Layout to show (empty: leave it).
    pub layout: String,
    pub skin: Option<Skin>,
    pub decks: u8,
}

impl Default for Views {
    fn default() -> Self {
        Views { layout: String::new(), skin: None, decks: 2 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtlRig {
    pub name: String,
    /// The rig this one was copied from (the one "Switch back" returns to).
    pub original: Option<String>,
    pub devices: Vec<Dev>,
    pub views: Views,
}

impl CtlRig {
    pub fn new(name: &str) -> Option<CtlRig> {
        Some(CtlRig { name: clean_name(name)?, original: None, devices: Vec::new(), views: Views::default() })
    }

    /// "Copy this rig": same controllers and views, named "<name> copy" (then "copy 2" ...) among `taken`; it remembers its original.
    pub fn copy(&self, taken: &[String]) -> CtlRig {
        let base = self.original.clone().unwrap_or_else(|| self.name.clone());
        let mut n = format!("{} copy", self.name);
        let mut i = 2;
        while taken.iter().any(|t| t.eq_ignore_ascii_case(&n)) || clean_name(&n).is_none() {
            n = format!("{} copy {i}", self.name);
            i += 1;
            if i > 99 {
                break;
            }
        }
        // a copy of a copy still goes back to the first original
        CtlRig { name: clean_name(&n).unwrap_or(n), original: Some(base), devices: self.devices.clone(), views: self.views.clone() }
    }

    /// Adds a controller unless it is in the rig already (same kind and id). True when it was added.
    pub fn add(&mut self, d: Dev) -> bool {
        if self.devices.iter().any(|x| x.kind == d.kind && x.id.eq_ignore_ascii_case(&d.id)) {
            return false;
        }
        self.devices.push(d);
        true
    }

    pub fn has(&self, kind: Kind, id: &str) -> bool {
        self.devices.iter().any(|x| x.kind == kind && x.id.eq_ignore_ascii_case(id))
    }

    /// The words of a drop-down entry: "Booth rig (5 controllers)".
    pub fn menu_text(&self) -> String {
        let n = self.devices.len();
        format!("{} ({} controller{})", self.name, n, if n == 1 { "" } else { "s" })
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("{HEADER}\nname={}\n", self.name);
        if let Some(o) = &self.original {
            s += &format!("original={o}\n");
        }
        s += &format!("layout={}\nskin={}\ndecks={}\n", self.views.layout.replace(['|', '\n'], " "), self.views.skin.map(|k| k.code()).unwrap_or_default(), self.views.decks);
        for d in &self.devices {
            s += &format!("dev={}|{}|{}|{}\n", d.kind.code(), d.id.replace(['|', '\n'], " "), d.label.replace(['|', '\n'], " "), d.link.replace(['|', '\n'], " "));
        }
        s
    }

    pub fn parse(text: &str) -> Option<CtlRig> {
        let mut lines = text.lines();
        if !matches!(lines.next()?.trim(), HEADER | LEGACY_HEADER) {
            return None;
        }
        let (mut name, mut original, mut views, mut devices) = (None, None, Views::default(), Vec::new());
        for line in lines {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k {
                "name" => name = clean_name(v),
                "original" => original = clean_name(v),
                "layout" => views.layout = v.trim().to_string(),
                "skin" => views.skin = Skin::from_code(v.trim()),
                "decks" => views.decks = v.trim().parse::<u8>().map(|d| d.clamp(1, 4)).unwrap_or(2),
                "dev" => {
                    let f: Vec<&str> = v.split('|').collect();
                    if let (Some(kind), true) = (f.first().and_then(|k| Kind::from_code(k)), f.len() == 4) {
                        devices.push(Dev { kind, id: f[1].to_string(), label: f[2].to_string(), link: f[3].to_string() });
                    }
                }
                _ => {}
            }
        }
        Some(CtlRig { name: name?, original, devices, views })
    }
}

/// The ControllerRigs folder.
pub fn dir() -> PathBuf {
    crate::library::data_dir().join("ControllerRigs")
}

fn file(dir: &Path, name: &str) -> Option<PathBuf> {
    Some(dir.join(format!("{}.{EXT}", clean_name(name)?)))
}

/// Every saved rig, sorted by name; other files and unreadable ones are not listed.
pub fn list(dir: &Path) -> Vec<CtlRig> {
    let mut v: Vec<CtlRig> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT)))
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|t| CtlRig::parse(&t))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|r| r.name.to_lowercase());
    v
}

pub fn save(dir: &Path, r: &CtlRig) -> std::io::Result<()> {
    let path = file(dir, &r.name).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a usable rig name"))?;
    std::fs::create_dir_all(dir)?;
    crate::safe_write::write_atomic(&path, r.to_text().as_bytes(), false)
}

pub fn load(dir: &Path, name: &str) -> Option<CtlRig> {
    CtlRig::parse(&std::fs::read_to_string(file(dir, name)?).ok()?)
}

/// The rig in use now (None: none chosen yet, or its file is gone).
pub fn active(dir: &Path) -> Option<String> {
    let n = std::fs::read_to_string(dir.join(ACTIVE)).ok()?;
    let n = clean_name(&n)?;
    file(dir, &n)?.exists().then_some(n)
}

pub fn set_active(dir: &Path, name: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    crate::safe_write::write_atomic(&dir.join(ACTIVE), name.as_bytes(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(kind: Kind, id: &str, label: &str, link: &str) -> Dev {
        Dev { kind, id: id.into(), label: label.into(), link: link.into() }
    }

    fn booth() -> CtlRig {
        let mut r = CtlRig::new("Booth rig").unwrap();
        r.add(dev(Kind::X1, "KOQMMTS7", "1st controller", "USB"));
        r.add(dev(Kind::X1, "MX0P8RO2", "2nd controller", "USB"));
        r.add(dev(Kind::Mapping, "Mixer controller", "Mixer controller", "MIDI USB"));
        r.add(dev(Kind::Screen, "Tablet screen", "Tablet screen", "network"));
        r.add(dev(Kind::Mapping, "Keyboard", "Computer keyboard", "built in"));
        r.views = Views { layout: "Mixer".into(), skin: Some(Skin { full: true, four: false, mixer: false }), decks: 2 };
        r
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta-ctlrigs-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_rig_is_one_entry_that_keeps_all_its_controllers_and_views_through_its_file() {
        let r = booth();
        assert_eq!((r.devices.len(), r.menu_text()), (5, "Booth rig (5 controllers)".to_string()));
        assert_eq!(CtlRig::parse(&r.to_text()), Some(r));
    }

    #[test]
    fn a_copy_has_the_same_controllers_and_views_and_changing_it_leaves_the_original_alone() {
        let o = booth();
        let mut c = o.copy(&[o.name.clone()]);
        assert_eq!((c.name.as_str(), c.original.as_deref(), c.devices.len(), &c.views), ("Booth rig copy", Some("Booth rig"), 5, &o.views));
        assert!(c.add(dev(Kind::Mapping, "Pad controller", "Pad controller", "USB")));
        assert!(!c.add(dev(Kind::Mapping, "pad controller", "again", "USB")), "no controller twice");
        c.views.decks = 4;
        c.views.layout = "Vinyl".into();
        assert_eq!((c.devices.len(), o.devices.len(), o.views.decks, o.views.layout.as_str()), (6, 5, 2, "Mixer"));
        // a copy of the copy still goes back to the first original, and names do not clash
        let cc = c.copy(&["Booth rig".into(), "Booth rig copy".into()]);
        assert_eq!((cc.name.as_str(), cc.original.as_deref()), ("Booth rig copy copy", Some("Booth rig")));
        let again = o.copy(&["Booth rig".into(), "Booth rig copy".into()]);
        assert_eq!(again.name, "Booth rig copy 2");
    }

    #[test]
    fn saving_listing_activating_and_switching_back() {
        let d = temp("files");
        assert!(list(&d).is_empty() && active(&d).is_none(), "no folder yet");
        let o = booth();
        let c = o.copy(&[o.name.clone()]);
        save(&d, &c).unwrap();
        save(&d, &o).unwrap();
        assert_eq!(list(&d).iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Booth rig", "Booth rig copy"]);
        set_active(&d, &c.name).unwrap();
        let now = load(&d, &active(&d).unwrap()).unwrap();
        // "Switch back to Booth rig": the original is still there as it was, the copy is not deleted
        let back = load(&d, now.original.as_deref().unwrap()).unwrap();
        assert_eq!(back, o);
        assert!(load(&d, &c.name).is_some());
        // an active name whose file is gone is no active rig
        std::fs::remove_file(d.join("Booth rig copy.ctlrig")).unwrap();
        assert!(active(&d).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_are_safe_and_foreign_files_are_not_rigs() {
        assert!(CtlRig::new("../x").is_none() && CtlRig::new("").is_none());
        assert!(CtlRig::parse("").is_none() && CtlRig::parse("# Harvesta personal setup v1\nname=x\n").is_none());
        assert!(CtlRig::parse(&booth().to_text().replace("name=Booth rig", "name=../escape")).is_none());
        // a device line with a field too few is skipped, not a rig that fails
        let t = booth().to_text() + "dev=x1|only|three\n";
        assert_eq!(CtlRig::parse(&t).unwrap().devices.len(), 5);
    }
}
