//! Q-51: which items the section rail shows and in what order. Home is always first and Preferences always last (neither is kept here); between them
//! go the items that are switched on. The choice is saved in `rail.txt` in Crate's own folder, one item name per line, so it survives a restart.
use std::path::{Path, PathBuf};

/// The rail's middle items by default, in the board's order.
pub const DEFAULT: [&str; 7] = ["Library", "Import", "Get music", "Organise", "Mashup", "Gigs", "Export"];
/// The items that start out of the rail ("Not in the rail"), in the board's order.
pub const EXTRA: [&str; 4] = ["Recordings", "Sounds", "Want list", "Devices"];

pub struct Rail {
    /// the middle items that are on, in rail order
    pub on: Vec<String>,
    file: Option<PathBuf>,
}

fn known(name: &str) -> bool {
    DEFAULT.contains(&name) || EXTRA.contains(&name)
}

impl Rail {
    pub fn default_rail() -> Rail {
        Rail { on: DEFAULT.iter().map(|s| s.to_string()).collect(), file: None }
    }

    /// The saved rail (names that are not known, and repeats, are dropped); the default when nothing is saved or the file cannot be read.
    pub fn load(dir: &Path) -> Rail {
        let file = dir.join("rail.txt");
        let mut r = match std::fs::read_to_string(&file) {
            Ok(t) => {
                let mut on: Vec<String> = Vec::new();
                for l in t.lines().map(str::trim) {
                    if known(l) && !on.iter().any(|o| o == l) {
                        on.push(l.to_string());
                    }
                }
                Rail { on, file: None }
            }
            Err(_) => Rail::default_rail(),
        };
        r.file = Some(file);
        r
    }

    fn save(&self) {
        if let Some(f) = &self.file {
            let _ = std::fs::write(f, self.on.join("\n"));
        }
    }

    /// The items that are off, in the board's order.
    pub fn off(&self) -> Vec<&'static str> {
        DEFAULT.iter().chain(EXTRA.iter()).copied().filter(|n| !self.on.iter().any(|o| o == n)).collect()
    }

    /// Switches an item on (it goes to the end of the rail's middle) or off.
    pub fn set(&mut self, name: &str, on: bool) {
        if !known(name) {
            return;
        }
        self.on.retain(|o| o != name);
        if on {
            self.on.push(name.to_string());
        }
        self.save();
    }

    /// Moves the item at `from` to position `to` among the items that are on.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from < self.on.len() && to < self.on.len() && from != to {
            let x = self.on.remove(from);
            self.on.insert(to, x);
            self.save();
        }
    }

    pub fn reset(&mut self) {
        self.on = DEFAULT.iter().map(|s| s.to_string()).collect();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rail_is_saved_reordered_switched_and_reset() {
        let d = std::env::temp_dir().join(format!("crate-rail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut r = Rail::load(&d);
        assert_eq!(r.on, DEFAULT);
        assert_eq!(r.off(), EXTRA);
        r.move_item(5, 0);
        r.set("Import", false);
        r.set("Recordings", true);
        let again = Rail::load(&d);
        assert_eq!(again.on, ["Gigs", "Library", "Get music", "Organise", "Mashup", "Export", "Recordings"]);
        assert_eq!(again.off(), ["Import", "Sounds", "Want list", "Devices"]);
        // names that are not known and repeats are dropped from a file
        std::fs::write(d.join("rail.txt"), "Gigs\nHome\nGigs\nExport").unwrap();
        assert_eq!(Rail::load(&d).on, ["Gigs", "Export"]);
        let mut r = Rail::load(&d);
        r.reset();
        assert_eq!(Rail::load(&d).on, DEFAULT);
        let _ = std::fs::remove_dir_all(&d);
    }
}
