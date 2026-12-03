//! HV-149: what Setup saw, handed to the app. Setup (the installer, a short wizard) asks nothing; it only writes the System check's
//! findings (the sound devices, the controllers, the free space) and where it installed to into one small file in Harvesta's data
//! folder, so the guide that runs on the first start can start from the same list. The app still scans for itself: this is only a head
//! start and a record. Nothing in it is private: no names, no paths other than the install folder.

use std::path::{Path, PathBuf};

const FILE: &str = "setup-handover.txt";

/// What Setup handed over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handover {
    pub install_dir: String,
    /// The System check's rows that name hardware, as "title: detail".
    pub seen: Vec<String>,
}

impl Handover {
    pub fn to_text(&self) -> String {
        let mut t = format!("install_dir={}\n", self.install_dir);
        for s in &self.seen {
            t.push_str(&format!("seen={}\n", s.replace('\n', " ")));
        }
        t
    }
    pub fn from_text(text: &str) -> Handover {
        let mut h = Handover::default();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("install_dir=") {
                h.install_dir = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("seen=") {
                h.seen.push(v.trim().to_string());
            }
        }
        h
    }
}

/// The System check rows worth handing over: the ones about sound and controllers.
pub fn seen_rows(checks: &[crate::syscheck::Check]) -> Vec<String> {
    checks
        .iter()
        .filter(|c| matches!(c.title, "Audio devices" | "Sound output" | "Controllers" | "Disk space"))
        .map(|c| format!("{}: {}", c.title, c.detail))
        .collect()
}

pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// Written by Setup (best effort: a failure never stops an install).
pub fn write_to(data_dir: &Path, h: &Handover) {
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(path_in(data_dir), h.to_text());
}

/// Read by the app's first start.
pub fn read_from(data_dir: &Path) -> Option<Handover> {
    std::fs::read_to_string(path_in(data_dir)).ok().map(|t| Handover::from_text(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_setup_saw_reaches_the_app() {
        let dir = std::env::temp_dir().join(format!("hv149-handover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read_from(&dir).is_none(), "nothing before Setup wrote it");
        let h = Handover { install_dir: "C:\\Program Files\\Harvesta".into(), seen: vec!["Audio devices: 3 found".into(), "Controllers: 1 MIDI port".into()] };
        write_to(&dir, &h);
        assert_eq!(read_from(&dir), Some(h));
        // a damaged file never breaks the start
        std::fs::write(path_in(&dir), "\u{0}garbage\nseen\n").unwrap();
        assert_eq!(read_from(&dir).map(|h| h.seen.len()), Some(0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
