//! Q-18: the Columns view. Above the table a browser strip holds one column per chosen field (Genre, Artist, Key), each listing its values with
//! the number of songs. A click on a value narrows the table and the OTHER columns to those songs (a second click lets go); a column's own
//! list stays whole for the other choices, so the counts always match the table. Nothing is written: it only builds search terms.
use crate::table::Table;
use combine_library::api::Column;
use combine_library::LibraryHandle;

pub const FIELDS: [(Column, &str, &str); 3] = [(Column::Genre, "Genre", "genre"), (Column::Artist, "Artist", "artist"), (Column::Key, "Key", "key")];

#[derive(Default)]
pub struct Browser {
    /// the chosen value of each column (None = no choice; Some(None) = the songs with no value)
    pub sel: [Option<Option<String>>; 3],
    pub lists: [Vec<(Option<String>, u64)>; 3],
    key: String,
}

impl Browser {
    /// The search term a choice stands for.
    pub fn term(field: usize, v: &Option<String>) -> String {
        let name = FIELDS[field].2;
        match v {
            Some(v) if field == 2 => format!("key:{}", crate::keys::show(v)),
            Some(v) => format!("{name}:=\"{}\"", v.replace('"', "")),
            None => format!("{name}:\"\""),
        }
    }

    fn terms(&self, skip: Option<usize>) -> Vec<String> {
        (0..3).filter(|i| Some(*i) != skip).filter_map(|i| self.sel[i].as_ref().map(|v| Self::term(i, v))).collect()
    }

    /// Put the choices into the table's filter; true when that changed it (the table must be read again).
    pub fn apply(&self, table: &mut Table) -> bool {
        let t = self.terms(None);
        if table.col_terms == t {
            return false;
        }
        table.col_terms = t;
        true
    }

    /// Read every column's list again when the table's filter, the choices or the song count changed.
    pub fn refresh(&mut self, h: &LibraryHandle, table: &mut Table) -> Result<(), String> {
        let key = format!("{:?}|{:?}|{:?}|{:?}|{:?}", table.search, format!("{:?}", table.scope), table.tag_filter, self.sel, table.total);
        if key == self.key {
            return Ok(());
        }
        let keep = std::mem::take(&mut table.col_terms);
        for (i, (col, _, _)) in FIELDS.iter().enumerate() {
            table.col_terms = self.terms(Some(i));
            let f = table.filter();
            let mut v = h.value_counts(*col, f, 10_000).map_err(|e| e.plain)?;
            v.sort_by(|a, b| (a.value.is_none(), std::cmp::Reverse(a.count), a.value.as_deref().map(str::to_lowercase)).cmp(&(b.value.is_none(), std::cmp::Reverse(b.count), b.value.as_deref().map(str::to_lowercase))));
            self.lists[i] = v.into_iter().map(|x| (x.value, x.count)).collect();
        }
        table.col_terms = keep;
        self.key = key;
        Ok(())
    }

    pub fn click(&mut self, field: usize, v: Option<String>) {
        if self.sel[field].as_ref() == Some(&v) {
            self.sel[field] = None;
        } else {
            self.sel[field] = Some(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{LibrarySource, Table};
    use std::sync::{atomic::AtomicU64, Mutex};

    #[test]
    fn a_click_on_a_value_narrows_the_table_and_the_other_columns_and_the_counts_match() {
        let dir = std::env::temp_dir().join(format!("crate-columns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let h = lib.handle.clone();
        let src = LibrarySource(h.clone());
        let mut t = Table::new();
        t.reset(&src);
        let mut b = Browser::default();
        b.refresh(&h, &mut t).unwrap();
        let all = t.total.unwrap();
        assert_eq!(b.lists[0].iter().map(|x| x.1).sum::<u64>(), all, "a column's counts add up to the table");
        let (v, n) = b.lists[0].iter().find(|x| x.0.is_some()).cloned().unwrap();
        b.click(0, v);
        assert!(b.apply(&mut t));
        t.reset(&src);
        assert_eq!(t.total.unwrap(), n, "the table holds that value's songs");
        b.refresh(&h, &mut t).unwrap();
        assert_eq!(b.lists[1].iter().map(|x| x.1).sum::<u64>(), n, "the other columns narrow to them");
        assert_eq!(b.lists[0].iter().map(|x| x.1).sum::<u64>(), all, "the chosen column stays whole");
        let v = b.lists[0].iter().find(|x| x.1 == n).unwrap().0.clone();
        b.click(0, v);
        assert!(b.apply(&mut t) && t.col_terms.is_empty(), "a second click lets go");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
