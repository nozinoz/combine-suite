//! Verification of the Traktor import against the user's real collection (216 tracks, Traktor 3.11.1; a COPY kept in the Harvesta repo's
//! reference/baseline/laptop). Read-only: the file is copied into a temp folder and only the copy is read. Skipped when the file is not there.
#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU64;

    #[test]
    fn the_real_collection_brings_in_its_playlists_cues_and_loops() {
        let src = std::path::PathBuf::from(std::env::var("CRATE_REAL_NML").unwrap_or_else(|_| r"C:\Claude\ArtCraft\Harvesta\reference\baseline\laptop\traktor-3.11.1\collection.nml".into()));
        if !src.is_file() {
            eprintln!("no real collection at {src:?}: skipped");
            return;
        }
        let d = std::env::temp_dir().join(format!("crate-real-traktor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let nml = d.join("collection.nml");
        std::fs::copy(&src, &nml).unwrap();
        let text = std::fs::read_to_string(&nml).unwrap();
        let count = |pat: &str| text.matches(pat).count() as i64;
        let (nml_loops, nml_cues) = (count("TYPE=\"5\""), count("<CUE_V2 NAME") - count("TYPE=\"4\"") - count("TYPE=\"5\""));
        let playlist_section = text.split("<PLAYLISTS>").nth(1).unwrap_or("");
        let nml_items = playlist_section.matches("<PRIMARYKEY").count() as i64;
        let lib_dir = d.join("lib");
        let mut lib = crate::library::Library::open(&lib_dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let s = crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).expect("imports");
        lib.close();
        let c = rusqlite::Connection::open_with_flags(lib_dir.join(crate::library::DB_NAME), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        let (records, loops, cues, grids, lists, items) = (
            n("SELECT count(*) FROM record"),
            n("SELECT count(*) FROM cue WHERE kind LIKE '%loop%'"),
            n("SELECT count(*) FROM cue WHERE kind NOT LIKE '%loop%' AND kind NOT LIKE 'grid%'"),
            n("SELECT count(*) FROM grid"),
            n("SELECT count(*) FROM playlist"),
            n("SELECT count(*) FROM playlist_item"),
        );
        eprintln!("real Traktor import: created {} entries {}; records {records}, loops {loops} (file {nml_loops}), cues {cues} (file {nml_cues}), grids {grids}, playlists {lists}, playlist items {items} (file {nml_items})", s.created, s.entries);
        assert_eq!(records, count("<ENTRY ") , "every track of the collection");
        assert_eq!(loops, nml_loops, "every loop");
        assert_eq!(cues, nml_cues, "every cue");
        assert!(lists > 0, "playlists come in");
        assert_eq!(items, nml_items, "every playlist entry");
        let _ = std::fs::remove_dir_all(&d);
    }
}
