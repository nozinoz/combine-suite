//! Q-14: smart playlists on the C6 grammar (engine and data part; the editing window waits for its design). A smart playlist is a name and a
//! rule in the search grammar; its rule may name other playlists (`crate:Name`), smart ones included, up to four levels. The library checks every
//! make and change: a rule that does not read, names a playlist that is not there, would make a list contain itself, or goes past four levels is
//! refused with nothing written, and the text comes back here in plain words.
use crate::table::{filter_for, search_view, SearchView};
use combine_library::api::{Filter, PlaylistKind};
use combine_library::{LibraryHandle, Role};

/// Make a smart playlist (in the folder `parent`, or at the top).
pub fn create(h: &LibraryHandle, parent: Option<i64>, name: &str, rule: &str) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A playlist needs a name.".to_string());
    }
    h.create_playlist(Role::Prep, parent, name, PlaylistKind::Smart, Some(rule.trim())).map_err(|e| e.plain)
}

/// Change a smart playlist's rule.
#[cfg_attr(not(test), allow(dead_code))]
pub fn set_rule(h: &LibraryHandle, id: i64, rule: &str) -> Result<(), String> {
    h.set_playlist_rule(Role::Prep, id, rule).map(|_| ()).map_err(|e| e.plain)
}

/// What the editor shows while a rule is typed, before Save: the chips and canonical text, and how many songs it matches now (None while
/// the rule cannot be used). An error comes back in the same words Save would refuse with.
pub struct Preview {
    pub view: SearchView,
    pub matches: Option<u64>,
}

pub fn preview(h: &LibraryHandle, rule: &str) -> Preview {
    let view = search_view(rule);
    if view.error.is_some() {
        return Preview { view, matches: None };
    }
    let (f, _): (Filter, _) = filter_for(rule);
    match h.count(f) {
        Ok(n) => Preview { view, matches: Some(n) },
        Err(e) => Preview { view: SearchView { error: Some(e.plain), ..view }, matches: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{LibrarySource, Scope, Table};
    use std::sync::{atomic::AtomicU64, Mutex};
    use std::time::{Duration, Instant};

    fn library(name: &str) -> (std::path::PathBuf, crate::library::Library) {
        let dir = std::env::temp_dir().join(format!("crate-smart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = crate::library::Library::open(&dir).unwrap();
        (dir, lib)
    }

    fn import(lib: &crate::library::Library, nml: &std::path::Path) {
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        crate::import_run::write_import(&lib.handle, &lib.dir, nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
    }

    #[test]
    fn a_smart_playlist_is_made_changed_previewed_and_the_bad_ones_are_refused_in_plain_words() {
        let (dir, mut lib) = library("edit");
        import(&lib, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml"));
        let h = &lib.handle;
        let all = h.count(Filter::default()).unwrap();
        let fast = create(h, None, "Fast", "bpm:>120").unwrap();
        let p = preview(h, "bpm:>120");
        assert!(p.matches.unwrap() > 0 && p.matches.unwrap() < all, "the preview counts what the rule matches now");
        assert_eq!(p.view.canonical.as_deref().is_some(), true);
        // a nested list, then the refusals: nothing is written by a refused one
        let both = create(h, None, "Fast and warm", "crate:Fast rating:>=3").unwrap();
        let before = h.playlist_tree().unwrap();
        for (what, err) in [
            ("cycle", set_rule(h, fast, "crate:\"Fast and warm\"").unwrap_err()),
            ("itself", set_rule(h, fast, "crate:Fast").unwrap_err()),
            ("missing", set_rule(h, both, "crate:Nowhere").unwrap_err()),
            ("unreadable", set_rule(h, both, "((").unwrap_err()),
        ] {
            assert!(!err.is_empty() && !err.contains("Refused"), "{what}: {err}");
        }
        assert!(set_rule(h, fast, "crate:\"Fast and warm\"").unwrap_err().contains("contain itself"));
        assert!(create(h, None, "", "bpm:>1").is_err(), "a name is needed");
        assert_eq!(h.playlist_tree().unwrap(), before, "refused changes left the library as it was");
        // an accepted change shows in what the playlist holds
        let n_before = h.count(Filter { playlist: Some(both), ..Default::default() }).unwrap();
        set_rule(h, both, "crate:Fast").unwrap();
        let n_after = h.count(Filter { playlist: Some(both), ..Default::default() }).unwrap();
        assert!(n_after >= n_before);
        assert_eq!(n_after, h.count(Filter { playlist: Some(fast), ..Default::default() }).unwrap(), "a list that is only another smart list holds the same songs");
        // the preview of a rule that cannot be used says why
        let bad = preview(h, "crate:Nowhere");
        assert!(bad.matches.is_none() && bad.view.error.is_some());
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn four_levels_of_smart_playlists_refresh_in_under_a_second_at_20000_songs_and_a_fifth_is_refused() {
        let (dir, mut lib) = library("four");
        let nml = dir.join("synthetic.nml");
        std::fs::create_dir_all(&dir).unwrap();
        crate::nml::synth::write_synthetic_nml(std::io::BufWriter::new(std::fs::File::create(&nml).unwrap()), 20_000, "E:").unwrap();
        import(&lib, &nml);
        let h = &lib.handle;
        assert_eq!(h.status().unwrap().records, 20_000);
        let l1 = create(h, None, "L1", "bpm:>=90").unwrap();
        let l2 = create(h, None, "L2", "crate:L1 bpm:<=170").unwrap();
        let l3 = create(h, None, "L3", "crate:L2 -artist:neon").unwrap();
        let l4 = create(h, None, "L4", "crate:L3 -title:glass").unwrap();
        let n_of = |id: i64| h.count(Filter { playlist: Some(id), ..Default::default() }).unwrap();
        let (c1, c2, c3, c4) = (n_of(l1), n_of(l2), n_of(l3), n_of(l4));
        assert!(c1 >= c2 && c2 >= c3 && c3 >= c4 && c4 > 1000, "each level narrows the one below: {c1} {c2} {c3} {c4}");
        eprintln!("MEASURE smart levels: all {} L1 {} L2 {} L3 {} L4 {}; direct bpm>=90: {}", h.count(Filter::default()).unwrap(), n_of(l1), n_of(l2), n_of(l3), n_of(l4), h.count(Filter { text: Some("bpm:>=90".into()), ..Default::default() }).unwrap());
        assert!(create(h, None, "L5", "crate:L4").is_err(), "a fifth level is refused");
        assert!(set_rule(h, l1, "crate:L4").is_err(), "and so is a loop");
        // the table on the top level, then an edit, then the refresh the window does (count and the first page)
        let src = LibrarySource(h.clone());
        let mut t = Table::new();
        t.scope = Scope::Playlist(l4);
        let first = Instant::now();
        t.reset(&src);
        let cold = first.elapsed();
        let n = t.total.unwrap();
        assert!(n > 1000 && n < 20_000, "{n} songs on the top level");
        let victim = t.rows[0].uid;
        h.edit_fields(Role::Prep, victim, None, vec![combine_library::api::FieldEdit { field: combine_library::api::Field::Rating, value: combine_library::api::FieldValue::Int(1) }]).unwrap();
        let mut worst = Duration::ZERO;
        for _ in 0..5 {
            let t0 = Instant::now();
            t.reset(&src);
            worst = worst.max(t0.elapsed());
        }
        eprintln!("MEASURE smart L4 at 20000 songs: {n} matches; first {cold:?}; refresh worst of 5 {worst:?}");
        assert!(worst < Duration::from_secs(1), "four levels refresh in {worst:?}");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
