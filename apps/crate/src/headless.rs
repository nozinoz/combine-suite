//! A headless test entry (test builds only: `cargo build --release --features headless-test`; a normal release build does not contain this code). It runs, with no window:
//!   1. an import of a Traktor collection (an NML, a COPY) into a test library folder, with optional path maps so the NML's tracks point at test files,
//!   2. the creation of a gig with one track list holding the first N songs of that library whose file exists,
//!   3. a full export of that gig (and optionally All music) to a destination folder, in any format, with the same writers as the Export page.
//!
//! crate.exe --headless --library <dir> [--import <file.nml>] [--map <from>=<to>]... [--gig <name>] [--gig-tracks <n>] [--all]
//!                      --export <traktor|serato|rekordbox|virtualdj|mixxx|other> --dest <dir> [--no-copy] [--no-cues] [--convert aiff|mp3]
//! It prints one `key=value` line per fact and exits 0, or prints `error: ...` and exits 2. It only ever writes into the library folder and the destination.

use crate::export_convert::To;
use crate::export_write::{GigOut, Plist, Track};
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

struct Args {
    library: PathBuf,
    import: Option<PathBuf>,
    maps: Vec<(String, String)>,
    gig: Option<String>,
    gig_tracks: usize,
    all: bool,
    export: Option<String>,
    dest: Option<PathBuf>,
    copy: bool,
    cues: bool,
    convert: Option<To>,
    setup_folder: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args { library: PathBuf::new(), import: None, maps: Vec::new(), gig: None, gig_tracks: 3, all: false, export: None, dest: None, copy: true, cues: true, convert: None, setup_folder: None };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut val = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match k.as_str() {
            "--library" => a.library = PathBuf::from(val("--library")?),
            "--import" => a.import = Some(PathBuf::from(val("--import")?)),
            "--map" => {
                let v = val("--map")?;
                let (f, t) = v.split_once('=').ok_or("--map is <from>=<to>")?;
                a.maps.push((f.to_string(), t.to_string()));
            }
            "--gig" => a.gig = Some(val("--gig")?),
            "--gig-tracks" => a.gig_tracks = val("--gig-tracks")?.parse().map_err(|_| "--gig-tracks is a number")?,
            "--all" => a.all = true,
            "--export" => a.export = Some(val("--export")?),
            "--dest" => a.dest = Some(PathBuf::from(val("--dest")?)),
            "--setup-folder" => a.setup_folder = Some(PathBuf::from(val("--setup-folder")?)),
            "--no-copy" => a.copy = false,
            "--no-cues" => a.cues = false,
            "--convert" => {
                a.convert = Some(match val("--convert")?.as_str() {
                    "aiff" => To::Aiff16,
                    "mp3" => To::Mp3_320,
                    o => return Err(format!("--convert is aiff or mp3, not {o}")),
                })
            }
            o => return Err(format!("unknown argument {o}")),
        }
    }
    if a.library.as_os_str().is_empty() {
        return Err("--library <dir> is required".into());
    }
    Ok(a)
}

/// The songs of the library with a file on disk, the first `n`.
fn songs_on_disk(h: &combine_library::LibraryHandle, n: usize) -> Vec<crate::gigs::ListTrack> {
    let mut out = Vec::new();
    let mut after = None;
    loop {
        let q = ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: Filter::default(), columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Bpm, Column::Key, Column::Length, Column::Path]) };
        let Ok(page) = h.list_page(q) else { break };
        for r in &page.rows {
            let path = r.path.clone().unwrap_or_default();
            if Path::new(&path).is_file() && out.len() < n {
                out.push(crate::gigs::ListTrack { record: r.uid, title: r.title.clone().unwrap_or_default(), artist: r.artist.clone().unwrap_or_default(), key: r.key.clone().unwrap_or_default(), bpm: r.bpm, secs: r.length_s, path });
            }
        }
        match page.next {
            Some(nx) if out.len() < n => after = Some(nx),
            _ => break,
        }
    }
    out
}

fn run(args: &[String]) -> Result<(), String> {
    let a = parse(args)?;
    let lib = crate::library::Library::open(&a.library).map_err(|e| e.to_string())?;
    if let Some(nml) = &a.import {
        let mut map = crate::nml::map::PathMap::new();
        for (f, t) in &a.maps {
            map.add(f, t);
        }
        let (done, phase) = (AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let s = crate::import_run::write_import(&lib.handle, &lib.dir, nml, &map, &done, &phase)?;
        println!("import created={} existing={} entries={}", s.created, s.existing, s.entries);
    }
    // the setup guide's copy, with no window: scan the folder, plan it, copy and verify it into <library>\ (layout 1), and add the copies to the library as songs
    if let Some(folder) = &a.setup_folder {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let place = crate::setup_scan::scan_place(folder, 8, &cancel);
        let rows = crate::setup_scan::plan(&a.library, 0, &[place], &cancel, |_| {});
        let st = std::sync::Arc::new(crate::setup_copy::State::new(&rows));
        let handle = std::sync::Arc::new(std::sync::Mutex::new(lib.handle.clone()));
        let env = crate::setup_copy::Env { live: Box::new(|| false), beat: std::time::Duration::from_millis(100), sink: Some(crate::setup_copy::library_sink(handle)) };
        let t = std::time::Instant::now();
        crate::setup_copy::start(rows.clone(), a.library.clone(), st.clone(), env);
        while !st.finished.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let (v, f) = (st.verified.load(std::sync::atomic::Ordering::Relaxed), st.failed.load(std::sync::atomic::Ordering::Relaxed));
        println!("setup planned={} verified={v} failed={f} bytes={} seconds={:.1}", rows.len(), st.bytes_done.load(std::sync::atomic::Ordering::Relaxed), t.elapsed().as_secs_f64());
        for l in st.log.lock().unwrap().iter().filter(|l| l.starts_with("failed")) {
            println!("{l}");
        }
    }
    let total = lib.handle.status().map(|s| s.records).unwrap_or(0);
    println!("library tracks={total}");
    let mut gigs: Vec<GigOut> = Vec::new();
    if let Some(name) = &a.gig {
        let mut st = crate::gigs::Store::open(&a.library)?;
        let blank = crate::gigs::templates().remove(0);
        let id = st.create_from_template(&blank)?;
        st.set_details(id, name, Some("2099-12-06"), "Test venue")?;
        let list = st.add_list(id, 0, "Test list")?;
        let songs = songs_on_disk(&lib.handle, a.gig_tracks);
        st.add_tracks(list, &songs)?;
        let lists: Vec<(usize, Plist)> = st
            .lists(id)?
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                let tracks = l.tracks.iter().map(|t| Track { title: t.title.clone(), artist: t.artist.clone(), secs: t.secs, path: t.path.clone(), uid: Some(t.record), bpm: t.bpm, key: t.key.clone(), ..Default::default() }).collect();
                (i + 1, Plist { name: l.name, times: String::new(), tracks })
            })
            .collect();
        println!("gig id={id} name={name} tracks={}", songs.len());
        gigs.push(GigOut { root: name.clone(), lists });
    }
    if let Some(format) = &a.export {
        let dest = a.dest.clone().ok_or("--dest <dir> is required with --export")?;
        let f = format.as_str();
        if !["traktor", "serato", "rekordbox", "virtualdj", "mixxx", "other"].contains(&f) {
            return Err(format!("unknown format {f}"));
        }
        let (traktor, serato, rekordbox, flat) = (f == "traktor", f == "serato", f == "rekordbox", f == "virtualdj" || f == "mixxx");
        let convert = a.convert.filter(|_| a.copy);
        let done = AtomicU64::new(0);
        let out = crate::app::export_check::run_export(&lib.handle, gigs, Vec::new(), a.all, a.copy, traktor, a.cues, flat, f == "virtualdj", f == "mixxx", serato, rekordbox, convert, vec![dest], &done)?;
        for w in out {
            println!("export folder={} files={} copied={} missing={} cues={} tagged={} tag_skipped={} tag_unsupported={} converted={} convert_failed={}", w.folder.display(), w.files, w.copied, w.missing, w.cues, w.tagged, w.tag_skipped, w.tag_unsupported, w.converted, w.convert_failed);
        }
    }
    Ok(())
}

/// Runs the headless entry; the process exit code.
pub fn main(args: &[String]) -> i32 {
    match run(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_arguments_parse_and_a_bad_one_is_refused() {
        let a = parse(&s(&["--library", "L", "--import", "a.nml", "--map", "C:\\Music=D:\\t", "--gig", "G", "--gig-tracks", "2", "--export", "traktor", "--dest", "O", "--no-copy", "--convert", "mp3"])).unwrap();
        assert_eq!((a.gig_tracks, a.copy, a.cues, a.convert, a.maps.len()), (2, false, true, Some(To::Mp3_320), 1));
        assert!(parse(&s(&["--export", "x"])).is_err(), "no library");
        assert!(parse(&s(&["--library", "L", "--bogus"])).is_err());
        assert!(parse(&s(&["--library", "L", "--convert", "wav"])).is_err());
    }

    #[test]
    fn the_whole_run_imports_makes_a_gig_and_exports_it() {
        let d = std::env::temp_dir().join(format!("crate-headless-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (lib, dest, music) = (d.join("lib"), d.join("out"), d.join("music"));
        std::fs::create_dir_all(&music).unwrap();
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        let r = run(&s(&["--library", lib.to_str().unwrap(), "--import", nml.to_str().unwrap(), "--gig", "Test gig", "--gig-tracks", "2", "--export", "other", "--dest", dest.to_str().unwrap()]));
        assert!(r.is_ok(), "{r:?}");
        // a gig folder with its list, in a new export folder (no files of the fixture exist, so nothing is copied)
        let exp = std::fs::read_dir(&dest).unwrap().flatten().next().unwrap().path();
        assert!(exp.join("Test gig").join("Gig sheet.txt").is_file());
        assert!(run(&s(&["--library", lib.to_str().unwrap(), "--export", "nope", "--dest", dest.to_str().unwrap()])).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
