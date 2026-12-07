//! Q-17: the four views of the library (List, Columns, Covers, Grouped) and which one a library was left in. The choice is a small text file
//! in the library's own folder, so it follows the library, survives a restart and never touches the library's data or any music file.
//! List is the table; the other three show their own empty state until their item lands.
use std::path::Path;

pub const FILE: &str = "view.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    List,
    Columns,
    Covers,
    Grouped,
}

pub const ALL: [View; 4] = [View::List, View::Columns, View::Covers, View::Grouped];

impl View {
    pub fn title(self) -> &'static str {
        match self {
            View::List => "List",
            View::Columns => "Columns",
            View::Covers => "Covers",
            View::Grouped => "Grouped",
        }
    }

    /// What a view that is not built yet says in its place.
    pub fn empty_state(self) -> &'static str {
        match self {
            View::List => "",
            View::Columns => "Columns view: one column per field, a click on a value filters the others. Coming next.",
            View::Covers => "Covers view: a grid of cover art. Coming next.",
            View::Grouped => "Grouped view: rows grouped by a field with a count per group. Coming next.",
        }
    }
}

/// The right-hand panel's state, kept the same way: open unless the library was left with it closed.
pub const PANEL_FILE: &str = "panel.txt";

pub fn load_panel(library_dir: &Path) -> bool {
    std::fs::read_to_string(library_dir.join(PANEL_FILE)).map(|t| t.trim() != "closed").unwrap_or(true)
}

pub fn save_panel(library_dir: &Path, open: bool) -> Result<(), String> {
    std::fs::write(library_dir.join(PANEL_FILE), if open { "open" } else { "closed" }).map_err(|e| e.to_string())
}

/// The Library playlists sidebar state: open unless the library was left with it closed.
pub const TREE_FILE: &str = "tree.txt";

pub fn load_tree(library_dir: &Path) -> bool {
    std::fs::read_to_string(library_dir.join(TREE_FILE)).map(|t| t.trim() != "closed").unwrap_or(true)
}

pub fn save_tree(library_dir: &Path, open: bool) -> Result<(), String> {
    std::fs::write(library_dir.join(TREE_FILE), if open { "open" } else { "closed" }).map_err(|e| e.to_string())
}

/// The view a library was left in (List when none was saved, or the file cannot be read).
pub fn load(library_dir: &Path) -> View {
    let t = std::fs::read_to_string(library_dir.join(FILE)).unwrap_or_default();
    ALL.iter().copied().find(|v| v.title().eq_ignore_ascii_case(t.trim())).unwrap_or_default()
}

/// Remember the choice. A failure to write is not fatal: the window keeps the view it has for this run.
pub fn save(library_dir: &Path, v: View) -> Result<(), String> {
    std::fs::write(library_dir.join(FILE), v.title()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_is_remembered_per_library_and_switching_changes_no_data() {
        let (a, b) = (std::env::temp_dir().join(format!("crate-views-a-{}", std::process::id())), std::env::temp_dir().join(format!("crate-views-b-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
        let mut la = crate::library::Library::open(&a).unwrap();
        let mut lb = crate::library::Library::open(&b).unwrap();
        assert_eq!(load(&a), View::List, "List until a view is chosen");
        // import songs so that there is data to leave alone
        let (done, phase) = (std::sync::atomic::AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let nml = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        crate::import_run::write_import(&la.handle, &la.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let before = la.handle.status().unwrap();
        for v in ALL {
            save(&a, v).unwrap();
            assert_eq!(load(&a), v);
        }
        // the panel: open until closed, and the choice is per library
        assert!(load_panel(&a) && load_panel(&b));
        save_panel(&a, false).unwrap();
        assert_eq!((load_panel(&a), load_panel(&b)), (false, true));
        save(&a, View::Grouped).unwrap();
        save(&b, View::Covers).unwrap();
        assert_eq!((load(&a), load(&b)), (View::Grouped, View::Covers), "each library has its own view");
        // "restart": close the library and open it again; the choice is still there
        la.close();
        let mut la = crate::library::Library::open(&a).unwrap();
        assert_eq!(load(&la.dir), View::Grouped);
        assert!(!load_panel(&la.dir), "the closed panel is still closed after a restart");
        let after = la.handle.status().unwrap();
        assert_eq!((before.records, before.rev), (after.records, after.rev), "switching views wrote nothing to the library");
        // a file that is not a view name is read as List, never an error
        std::fs::write(a.join(FILE), "nonsense \u{0} 12").unwrap();
        assert_eq!(load(&a), View::List);
        la.close();
        lb.close();
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn the_panel_state_is_kept_per_library() {
        let d = std::env::temp_dir().join(format!("crate-panel-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(load_panel(&d), "open when nothing is saved");
        save_panel(&d, false).unwrap();
        assert!(!load_panel(&d));
        save_panel(&d, true).unwrap();
        assert!(load_panel(&d));

        assert!(load_tree(&d), "tree open when nothing is saved");
        save_tree(&d, false).unwrap();
        assert!(!load_tree(&d));
        save_tree(&d, true).unwrap();
        assert!(load_tree(&d));
        let _ = std::fs::remove_dir_all(&d);
    }
}
