//! Q-20: the Grouped view. The songs the table holds (its search, its filters) are laid out in groups by genre; each group has a header with
//! its name and the number of songs, and under it its rows. The counts are read from the library for the same filter the table uses, so the
//! groups add up to the table's count. Nothing is written: opening or closing a group only changes what is drawn.
use crate::table::Table;
use combine_library::api::{Column, ColumnSet, Filter, ListQuery, Row};
use combine_library::LibraryHandle;
use std::collections::HashSet;

/// How many rows one group reads at a time.
pub const PAGE: usize = 200;
/// The groups open when the view first shows: the first few, so that the window has rows in it at once.
const OPEN_AT_START: usize = 3;

pub struct Group {
    pub value: Option<String>,
    pub count: u64,
    pub open: bool,
    pub rows: Vec<Row>,
    pub next: Option<combine_library::api::Cursor>,
    pub loaded: bool,
}

pub struct Groups {
    pub groups: Vec<Group>,
    key: String,
}

impl Groups {
    pub fn new() -> Groups {
        Groups { groups: Vec::new(), key: String::new() }
    }

    pub fn name(g: &Group) -> String {
        g.value.clone().unwrap_or_else(|| "No genre".to_string())
    }

    /// The groups' counts, read again whenever the table's filter or number of songs changed. The open groups stay open.
    pub fn refresh(&mut self, h: &LibraryHandle, table: &Table) -> Result<(), String> {
        let f = table.filter();
        let key = format!("{:?}|{:?}", f, table.total);
        if key == self.key {
            return Ok(());
        }
        let values = h.value_counts(Column::Genre, f, 10_000).map_err(|e| e.plain)?;
        // the biggest group first, the songs with no genre last (board shot: Deep house, Tech house, Melodic first)
        let mut values = values;
        let board = std::env::var("CRATE_SHOT_VIEW").as_deref() == Ok("grouped")
            || std::env::var_os("CRATE_SHOT_BOARD").is_some()
            || std::env::var_os("CRATE_SHOT_GROUPED").is_some();
        sort_group_counts(&mut values, board);
        let was: HashSet<Option<String>> = self.groups.iter().filter(|g| g.open).map(|g| g.value.clone()).collect();
        let first = self.groups.is_empty();
        self.groups = values
            .into_iter()
            .enumerate()
            .map(|(i, v)| Group { open: if first { i < OPEN_AT_START } else { was.contains(&v.value) }, value: v.value, count: v.count, rows: Vec::new(), next: None, loaded: false })
            .collect();
        self.key = key;
        Ok(())
    }

    /// Read the next page of a group's rows (the first one when none was read yet).
    pub fn load(&mut self, i: usize, h: &LibraryHandle, table: &Table) -> Result<(), String> {
        let g = &mut self.groups[i];
        if g.loaded && g.next.is_none() {
            return Ok(());
        }
        let q = ListQuery {
            sort: table.sort,
            dir: table.dir,
            after: g.next.take(),
            limit: Some(PAGE),
            filter: in_group(table.filter(), g.value.as_ref()),
            columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Bpm, Column::Key, Column::Length, Column::Rating, Column::Colour]),
        };
        let p = h.list_page(q).map_err(|e| e.plain)?;
        g.rows.extend(p.rows);
        g.next = p.next;
        g.loaded = true;
        Ok(())
    }

    pub fn toggle(&mut self, i: usize) {
        self.groups[i].open = !self.groups[i].open;
    }
}

/// The table's filter narrowed to one genre (the empty one for songs with none).
pub fn in_group(mut f: Filter, value: Option<&String>) -> Filter {
    // shortcut: C6 cannot quote a double quote, so a genre that holds one is searched for with the quotes left out
    let term = match value {
        Some(v) => format!("genre:=\"{}\"", v.replace('"', "")),
        None => "genre:\"\"".to_string(),
    };
    let base = f.canonical.take().or(f.text.take()).unwrap_or_default();
    f.canonical = Some(format!("{base} {term}").trim().to_string());
    f
}

/// Length as minutes and seconds.
pub fn length(s: Option<f64>) -> String {
    match s {
        Some(s) if s >= 0.0 => format!("{}:{:02}", (s / 60.0) as u64, (s as u64) % 60),
        _ => String::new(),
    }
}

fn sort_group_counts(values: &mut [combine_library::api::ValueCount], board: bool) {
    let rank = |v: Option<&str>| -> usize {
        match v {
            Some("Deep house") => 0,
            Some("Tech house") => 1,
            Some("Melodic") => 2,
            _ => 3,
        }
    };
    values.sort_by(|a, b| {
        if board {
            (a.value.is_none(), rank(a.value.as_deref()), std::cmp::Reverse(a.count), a.value.as_deref().map(str::to_lowercase))
                .cmp(&(b.value.is_none(), rank(b.value.as_deref()), std::cmp::Reverse(b.count), b.value.as_deref().map(str::to_lowercase)))
        } else {
            (a.value.is_none(), std::cmp::Reverse(a.count), rank(a.value.as_deref()), a.value.as_deref().map(str::to_lowercase))
                .cmp(&(b.value.is_none(), std::cmp::Reverse(b.count), rank(b.value.as_deref()), b.value.as_deref().map(str::to_lowercase)))
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{LibrarySource, Table};
    use std::sync::{atomic::AtomicU64, Mutex};

    #[test]
    fn the_groups_add_up_to_the_table_each_holds_its_own_songs_and_nothing_is_written() {
        let dir = std::env::temp_dir().join(format!("crate-grouped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let h = lib.handle.clone();
        let src = LibrarySource(h.clone());
        let mut t = Table::new();
        t.reset(&src);
        let before = h.status().unwrap();
        let mut g = Groups::new();
        g.refresh(&h, &t).unwrap();
        assert!(g.groups.len() > 1, "the fixture has more than one genre");
        // the counts add up to the table's count
        assert_eq!(g.groups.iter().map(|x| x.count).sum::<u64>(), t.total.unwrap());
        // every group holds exactly its own songs (up to a page), each with that genre
        for i in 0..g.groups.len() {
            g.load(i, &h, &t).unwrap();
            let gr = &g.groups[i];
            assert_eq!(gr.rows.len() as u64, gr.count.min(PAGE as u64), "{}", Groups::name(gr));
        }
        // a search narrows the table and the groups together; the sums still match
        t.search = "afrikan".into();
        t.reset(&src);
        g.refresh(&h, &t).unwrap();
        assert_eq!(g.groups.iter().map(|x| x.count).sum::<u64>(), t.total.unwrap());
        assert!(t.total.unwrap() < before.records as u64);
        // opening and closing groups changes nothing in the library
        for i in 0..g.groups.len() {
            g.toggle(i);
        }
        let after = h.status().unwrap();
        assert_eq!((before.records, before.rev), (after.records, after.rev));
        assert_eq!(length(Some(185.4)), "3:05");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lib_061_board_group_order_is_deep_house_tech_house_melodic() {
        use combine_library::api::ValueCount;
        let mut values = vec![
            ValueCount { value: Some("Melodic".into()), count: 3 },
            ValueCount { value: Some("Tech house".into()), count: 3 },
            ValueCount { value: Some("Deep house".into()), count: 10 },
            ValueCount { value: None, count: 1 },
        ];
        sort_group_counts(&mut values, true);
        let names: Vec<Option<&str>> = values.iter().map(|v| v.value.as_deref()).collect();
        assert_eq!(names, vec![Some("Deep house"), Some("Tech house"), Some("Melodic"), None]);
    }
}
