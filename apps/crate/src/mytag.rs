//! Q-15: MyTag, the groups of tags on the right of the window. Tapping a tag tags the selected songs (a tap on a tag every selected song already
//! has takes it off); an Alt-click puts the tag in the table's filter. Tags live in the library only: no music file is opened or written.
use crate::table::Table;
use combine_library::api::{TagGroupView, Uid};
use combine_library::{LibraryHandle, Role};
use std::collections::HashMap;

/// How many of the selected songs carry a tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Have {
    None,
    Some,
    All,
}

/// The panel as the window draws it: the groups with their tags and counts, and for each tag how it stands on the selection.
pub struct Panel {
    pub groups: Vec<TagGroupView>,
    pub have: HashMap<i64, Have>,
}

pub fn load(h: &LibraryHandle, selected: &[Uid]) -> Result<Panel, String> {
    let groups = h.tag_tree().map_err(|e| e.plain)?;
    let mut seen: HashMap<i64, usize> = HashMap::new();
    for u in selected {
        for t in h.get_tags(*u).map_err(|e| e.plain)? {
            *seen.entry(t.tag).or_default() += 1;
        }
    }
    let have = groups
        .iter()
        .flat_map(|g| g.tags.iter())
        .map(|t| {
            let n = seen.get(&t.id).copied().unwrap_or(0);
            (t.id, if n == 0 { Have::None } else if n == selected.len() { Have::All } else { Have::Some })
        })
        .collect();
    Ok(Panel { groups, have })
}

/// A tap on a tag: it goes onto every selected song, unless every selected song has it already, and then it comes off.
pub fn tap(h: &LibraryHandle, tag: i64, selected: &[Uid], have: Have) -> Result<usize, String> {
    if selected.is_empty() {
        return Err("Select some songs first.".to_string());
    }
    let r = if have == Have::All { h.untag_records(Role::Prep, tag, selected.to_vec()) } else { h.tag_records(Role::Prep, tag, selected.to_vec()) };
    r.map_err(|e| e.plain)
}

pub fn add_group(h: &LibraryHandle, name: &str, exclusive: bool) -> Result<i64, String> {
    h.create_tag_group(Role::Prep, name, exclusive).map_err(|e| e.plain)
}

pub fn add_tag(h: &LibraryHandle, group: i64, name: &str) -> Result<i64, String> {
    h.create_tag(Role::Prep, group, name, None).map_err(|e| e.plain)
}

/// The search term for one tag, in the search grammar (the group's name narrows it to that group's tag of that name).
pub fn term(group: &str, tag: &str) -> String {
    format!("tag:\"{}/{}\"", group.replace('"', ""), tag.replace('"', ""))
}

/// Alt-click: put the tag in the table's filter, or take it out when it is in already. Returns whether it is in the filter now.
pub fn alt_click(table: &mut Table, group: &str, tag: &str) -> bool {
    let t = term(group, tag);
    if let Some(i) = table.tag_filter.iter().position(|x| *x == t) {
        table.tag_filter.remove(i);
        false
    } else {
        table.tag_filter.push(t);
        true
    }
}

/// The filter box of the panel follows what is typed: the tags whose names hold the text stay in the list, and the table is filtered to the
/// tag the text names (a tag name, or Group/Name, as the search grammar reads it). Empty text clears it.
pub fn typed(table: &mut Table, groups: &[TagGroupView], text: &str) -> Vec<(i64, i64)> {
    let t = text.trim().to_lowercase();
    table.typed_tag = if t.is_empty() { None } else { Some(format!("tag:\"{}\"", text.trim().replace('"', ""))) };
    groups
        .iter()
        .flat_map(|g| g.tags.iter().map(move |x| (g, x)))
        .filter(|(g, x)| t.is_empty() || x.name.to_lowercase().contains(&t) || format!("{}/{}", g.name, x.name).to_lowercase().contains(&t))
        .map(|(g, x)| (g.id, x.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{LibrarySource, Table};
    use std::sync::{atomic::AtomicU64, Mutex};

    #[test]
    fn a_tag_goes_onto_the_selection_alt_click_filters_to_it_typing_follows_and_no_file_changes() {
        let dir = std::env::temp_dir().join(format!("crate-mytag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let mut map = crate::nml::map::PathMap::new();
        map.add(r"C:\Users\nosta\Music", &dir.display().to_string());
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &map, &done, &phase).unwrap();
        let h = &lib.handle;
        let src = LibrarySource(h.clone());
        let mut t = Table::new();
        t.reset(&src);
        let all = t.total.unwrap();
        let picked: Vec<Uid> = t.rows.iter().take(3).map(|r| r.uid).collect();
        // real files at the paths of the songs that get tagged: their bytes and times must not move
        let files: Vec<std::path::PathBuf> = t.rows.iter().take(4).map(|r| std::path::PathBuf::from(r.path.clone().unwrap())).collect();
        for f in &files {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, format!("ID3 not really audio {}", f.display())).unwrap();
        }
        let snap = || -> Vec<(Vec<u8>, std::time::SystemTime)> { files.iter().map(|f| (std::fs::read(f).unwrap(), std::fs::metadata(f).unwrap().modified().unwrap())).collect() };
        let before = snap();

        let sit = add_group(h, "Situation", false).unwrap();
        let peak = add_tag(h, sit, "Peak").unwrap();
        let warm = add_tag(h, sit, "Warm-up").unwrap();
        let vibe = add_group(h, "Vibe", true).unwrap();
        let dark = add_tag(h, vibe, "Dark").unwrap();
        assert!(add_tag(h, sit, "  ").is_err(), "a tag needs a name");

        // tap: every selected song gets it; the panel says All; a second tap takes it off
        let p = load(h, &picked).unwrap();
        assert_eq!(p.have[&peak], Have::None);
        assert_eq!(tap(h, peak, &picked, p.have[&peak]).unwrap(), 3);
        let p = load(h, &picked).unwrap();
        assert_eq!(p.have[&peak], Have::All);
        let g = p.groups.iter().find(|g| g.id == sit).unwrap();
        assert_eq!(g.tags.iter().find(|x| x.id == peak).unwrap().count, 3);
        // a selection of one more song that does not have it: the tag stands as "some"
        let wider: Vec<Uid> = t.rows.iter().take(4).map(|r| r.uid).collect();
        assert_eq!(load(h, &wider).unwrap().have[&peak], Have::Some);
        tap(h, warm, &picked[..1], Have::None).unwrap();

        // Alt-click: the table shows exactly the songs with the tag; Alt-click again lifts the filter
        assert!(alt_click(&mut t, "Situation", "Peak"));
        t.reset(&src);
        assert_eq!(t.total, Some(3));
        let mut got: Vec<Uid> = t.rows.iter().map(|r| r.uid).collect();
        let mut want = picked.clone();
        got.sort();
        want.sort();
        assert_eq!(got, want, "the chip's songs");
        // it composes with the search box and with a second tag (all of them)
        assert!(alt_click(&mut t, "Situation", "Warm-up"));
        t.reset(&src);
        assert_eq!(t.total, Some(1));
        assert!(!alt_click(&mut t, "Situation", "Warm-up"));
        assert!(!alt_click(&mut t, "Situation", "Peak"));
        t.reset(&src);
        assert_eq!(t.total, Some(all));

        // typing follows: the list narrows to matching tags and the table to the tag the text names
        let shown = typed(&mut t, &p.groups, "peak");
        assert_eq!(shown, vec![(sit, peak)]);
        t.reset(&src);
        assert_eq!(t.total, Some(3), "the filter matches the typed value");
        let shown = typed(&mut t, &p.groups, "Situation/Peak");
        assert_eq!(shown, vec![(sit, peak)]);
        t.reset(&src);
        assert_eq!(t.total, Some(3));
        assert_eq!(typed(&mut t, &p.groups, "nothing like it"), Vec::<(i64, i64)>::new());
        t.reset(&src);
        assert_eq!(t.total, Some(0));
        typed(&mut t, &p.groups, "");
        t.reset(&src);
        assert_eq!(t.total, Some(all), "empty text clears the filter");

        // an exclusive group: the library keeps one tag of it per song
        tap(h, dark, &picked, Have::None).unwrap();
        // untag
        let p2 = load(h, &picked).unwrap();
        assert_eq!(tap(h, peak, &picked, p2.have[&peak]).unwrap(), 3, "all three have it, so the tap takes it off");
        assert_eq!(load(h, &picked).unwrap().have[&peak], Have::None);
        assert!(tap(h, peak, &[], Have::None).is_err());

        assert_eq!(before, snap(), "the files' bytes and times are as they were");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
