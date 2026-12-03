//! The dry-run diff (write path, sub-slice 1): synthetic libraries in temp dirs, no music files.

use combine_adapters::diff::{diff, playlist_uid, Action, ImportDiff};
use combine_adapters::matcher::{plan, LibView};
use combine_adapters::rekordbox_xml::{self, Collection};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("combine-adapters-diff-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Lib {
    conn: Connection,
    db: PathBuf,
    n: u64,
}

fn new_lib(name: &str) -> Lib {
    let dir = tmp_dir(name);
    let db = dir.join("crate.db");
    let l = crate_schema::open(&db).unwrap();
    Lib { conn: l.conn, db, n: 0 }
}

impl Lib {
    /// A record whose path is `path` (absolute, no root); `set` is extra `UPDATE record SET ...` text.
    fn rec(&mut self, path: &str, set: &str) -> i64 {
        self.n += 1;
        let mut u = [0u8; 16];
        u[..8].copy_from_slice(&self.n.to_le_bytes());
        self.conn
            .execute("INSERT INTO record(uid, created_at, modified_at, rev) VALUES (?1, 0, 0, 1)", params![&u[..]])
            .unwrap();
        let id = self.conn.last_insert_rowid();
        self.conn
            .execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, 0, 1)", params![id, path])
            .unwrap();
        if !set.is_empty() {
            self.conn.execute_batch(&format!("UPDATE record SET {set} WHERE id = {id}")).unwrap();
        }
        id
    }
    fn cue(&mut self, rec: i64, kind: &str, slot: Option<i64>, pos: i64, end: Option<i64>, locked: bool) {
        self.n += 1;
        let mut u = [0u8; 16];
        u[..8].copy_from_slice(&(1000 + self.n).to_le_bytes());
        self.conn
            .execute(
                "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, locked, modified_at, rev) VALUES (?1, ?2, ?3, 'hot', ?4, ?5, ?6, ?7, 0, 1)",
                params![&u[..], rec, kind, slot, pos, end, locked as i64],
            )
            .unwrap();
    }
    fn grid(&mut self, rec: i64, kind: &str, bpm: f64, first: i64, locked: bool) {
        self.conn
            .execute("INSERT INTO grid(record, kind, bpm, first_frame, locked, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, 0, 1)", params![rec, kind, bpm, first, locked as i64])
            .unwrap();
    }
}

fn uri(p: &str) -> String {
    format!("file://localhost/{}", p.replace('\\', "/").replace(' ', "%20"))
}

fn run(l: &Lib, xml: &str) -> (Collection, ImportDiff) {
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let view = LibView::from_conn(&l.conn).unwrap();
    let p = plan(&col, &view);
    let d = diff(&col, &p, &l.db).unwrap();
    (col, d)
}

fn wrap(tracks: &str, playlists: &str) -> String {
    format!("<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7\"/><COLLECTION Entries=\"9\">{tracks}</COLLECTION><PLAYLISTS><NODE Type=\"0\" Name=\"ROOT\" Count=\"1\">{playlists}</NODE></PLAYLISTS></DJ_PLAYLISTS>")
}

#[test]
fn the_diff_writes_nothing_and_records_the_library_rev() {
    let mut l = new_lib("ro");
    l.rec("D:\\Music\\a.mp3", "title='Old'");
    let rev = crate_schema::next_rev(&l.conn).unwrap();
    let db = l.db.clone();
    let xml = wrap(&format!("<TRACK TrackID=\"1\" Name=\"New\" Genre=\"House\" Location=\"{}\"/>", uri("D:\\Music\\a.mp3")), "");
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let view = LibView::from_conn(&l.conn).unwrap();
    let p = plan(&col, &view);
    drop(view);
    drop(l);
    let before = std::fs::read(&db).unwrap();
    let mt = std::fs::metadata(&db).unwrap().modified().unwrap();
    let d = diff(&col, &p, &db).unwrap();
    assert_eq!(d.library_rev, rev);
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert_eq!(std::fs::metadata(&db).unwrap().modified().unwrap(), mt);
    assert!(!d.tracks.is_empty());
    assert!(d.to_text().contains("dry run, nothing written"));
}

#[test]
fn field_rules_fill_keep_edited_and_the_higher_play_count() {
    let mut l = new_lib("fields");
    l.rec(
        "D:\\Music\\a.mp3",
        "title='Old', genre='House', label='L1', edited_fields='[\"label\",\"remixer\"]', rating=2, play_count=5, bpm=120.0, key_text=NULL",
    );
    let xml = wrap(
        &format!(
            "<TRACK TrackID=\"1\" Name=\"New\" Artist=\"Art\" Genre=\"House\" Label=\"L2\" Remixer=\"Rmx\" Comments=\"\" Year=\"2020\" TrackNumber=\"3\" AverageBpm=\"128.00\" Rating=\"204\" PlayCount=\"3\" Tonality=\"8A\" Location=\"{}\"/>",
            uri("D:\\Music\\a.mp3")
        ),
        "",
    );
    let (_, d) = run(&l, &xml);
    let t = &d.tracks[0];
    let act = |f: &str| t.fields.iter().find(|x| x.field == f).map(|x| x.action);
    assert_eq!(act("title"), Some(Action::KeepOurs), "both have a value: ours stays");
    assert_eq!(act("artist"), Some(Action::Fill));
    assert_eq!(act("genre"), None, "equal values are counted, not listed");
    assert_eq!(act("label"), Some(Action::SkipEdited));
    assert_eq!(act("remixer"), Some(Action::SkipEdited), "edited to empty: still the user's");
    assert_eq!(act("comment"), None, "nothing to bring");
    assert_eq!(act("year"), Some(Action::Fill));
    assert_eq!(act("track_no"), Some(Action::Fill));
    assert_eq!(act("key_text"), Some(Action::Fill));
    assert_eq!(act("bpm"), Some(Action::KeepOurs));
    assert_eq!(act("rating"), Some(Action::KeepOurs), "2 stars ours, 4 theirs");
    assert_eq!(act("play_count"), Some(Action::OursHigher));
    assert!(!Action::OursHigher.is_conflict());
    assert!(Action::KeepOurs.is_conflict() && Action::SkipEdited.is_conflict());
    assert_eq!(d.totals.fields.get(Action::Equal), 1);
}

#[test]
fn rating_play_count_and_bpm_fill_when_ours_is_empty_or_lower() {
    let mut l = new_lib("fill");
    l.rec("D:\\Music\\a.mp3", "play_count=1");
    let xml = wrap(&format!("<TRACK TrackID=\"1\" AverageBpm=\"124.50\" Rating=\"255\" PlayCount=\"4\" Location=\"{}\"/>", uri("D:\\Music\\a.mp3")), "");
    let (_, d) = run(&l, &xml);
    let f = &d.tracks[0].fields;
    let get = |n: &str| f.iter().find(|x| x.field == n).unwrap();
    assert_eq!(get("rating").action, Action::Fill);
    assert_eq!(get("rating").theirs, "5");
    assert_eq!(get("play_count").action, Action::Fill);
    assert_eq!(get("bpm").action, Action::Fill);
}

#[test]
fn cue_rules() {
    let mut l = new_lib("cues");
    let r = l.rec("D:\\Music\\a.mp3", "sample_rate=44100");
    // 44100 Hz: 5 ms = 221 frames
    let p = |s: f64| (s * 44100.0).round() as i64;
    l.cue(r, "hot", Some(0), p(14.520) + 100, None, false); // ~2 ms off: equal
    l.cue(r, "hot", Some(1), p(23.485) + 13_000, None, false); // ~295 ms off: conflict, ours stays
    l.cue(r, "hot", Some(2), p(35.899) + 13_000, None, true); // locked
    l.cue(r, "cue", None, p(5.0) + 50, None, false); // memory cue already there
    let marks = "<POSITION_MARK Name=\"\" Type=\"0\" Start=\"14.520\" Num=\"0\" Red=\"255\" Green=\"55\" Blue=\"111\"/>\
        <POSITION_MARK Name=\"\" Type=\"0\" Start=\"23.485\" Num=\"1\" Red=\"1\" Green=\"2\" Blue=\"3\"/>\
        <POSITION_MARK Name=\"\" Type=\"0\" Start=\"35.899\" Num=\"2\" Red=\"1\" Green=\"2\" Blue=\"3\"/>\
        <POSITION_MARK Name=\"new\" Type=\"0\" Start=\"40.000\" Num=\"3\" Red=\"9\" Green=\"8\" Blue=\"7\"/>\
        <POSITION_MARK Name=\"\" Type=\"0\" Start=\"5.000\" Num=\"-1\"/>\
        <POSITION_MARK Name=\"\" Type=\"0\" Start=\"6.000\" Num=\"-1\"/>\
        <POSITION_MARK Name=\"\" Type=\"4\" Start=\"29.003\" End=\"31.761\" Num=\"-1\" Red=\"255\" Green=\"140\" Blue=\"0\"/>\
        <POSITION_MARK Name=\"\" Type=\"1\" Start=\"0.500\" Num=\"-1\"/>";
    let xml = wrap(&format!("<TRACK TrackID=\"1\" Kind=\"MP3 File\" Location=\"{}\">{marks}</TRACK>", uri("D:\\Music\\a.mp3")), "");
    let (_, d) = run(&l, &xml);
    let t = &d.tracks[0];
    let find = |kind: &str, slot: Option<i64>| t.cues.iter().find(|c| c.kind == kind && c.slot == slot);
    assert!(find("hot", Some(0)).is_none(), "within 5 ms: equal, only counted");
    assert_eq!(find("hot", Some(1)).unwrap().action, Action::KeepOurs);
    assert_eq!(find("hot", Some(2)).unwrap().action, Action::SkipLocked);
    let n = find("hot", Some(3)).unwrap();
    assert_eq!(n.action, Action::Add);
    assert_eq!(n.rgb, Some((9, 8, 7)));
    assert_eq!(n.name, "new");
    assert_eq!(n.theirs_frames, Some(p(40.0)));
    let mem: Vec<_> = t.cues.iter().filter(|c| c.kind == "cue").collect();
    assert_eq!(mem.len(), 1, "the memory cue at 5.0 s is already there; the one at 6.0 s is added");
    assert_eq!(mem[0].action, Action::Add);
    let lp = find("loop", None).unwrap();
    assert_eq!(lp.action, Action::Add);
    assert_eq!(lp.theirs_end_frames, Some(p(31.761)));
    assert_eq!(find("fade_in", None).unwrap().action, Action::Add);
    assert!(t.cues.iter().all(|c| c.mp3_unverified), "an MP3: offsets not applied, flagged");
    assert!(d.to_text().contains("MP3 offset is not measured"));
    assert_eq!(d.totals.cues.get(Action::Equal), 2);
}

#[test]
fn a_cue_without_a_known_sample_rate_is_pending() {
    let mut l = new_lib("pending");
    l.rec("D:\\Music\\a.mp3", "");
    let xml = wrap(&format!("<TRACK TrackID=\"1\" Location=\"{}\"><POSITION_MARK Name=\"\" Type=\"0\" Start=\"1.0\" Num=\"0\"/></TRACK>", uri("D:\\Music\\a.mp3")), "");
    let (_, d) = run(&l, &xml);
    assert_eq!(d.tracks[0].cues[0].theirs_frames, None);
    assert!(d.to_text().contains("pending"));
}

#[test]
fn grid_rules() {
    let mut l = new_lib("grid");
    let sr = "sample_rate=44100";
    let a = l.rec("D:\\Music\\a.mp3", sr); // no grid: add
    let b = l.rec("D:\\Music\\b.mp3", sr); // same grid
    let c = l.rec("D:\\Music\\c.mp3", sr); // different bpm
    let e = l.rec("D:\\Music\\e.mp3", sr); // different and locked
    let _m = l.rec("D:\\Music\\m.mp3", sr); // multi tempo
    let first = (0.025f64 * 44100.0).round() as i64;
    l.grid(b, "constant", 128.0, first, false);
    l.grid(c, "constant", 120.0, first, false);
    l.grid(e, "constant", 120.0, first, true);
    let _ = a;
    let one = |id: u32, f: &str, bpm: &str| {
        format!("<TRACK TrackID=\"{id}\" Location=\"{}\"><TEMPO Inizio=\"0.025\" Bpm=\"{bpm}\" Metro=\"4/4\" Battito=\"1\"/></TRACK>", uri(f))
    };
    let multi = format!(
        "<TRACK TrackID=\"5\" Location=\"{}\"><TEMPO Inizio=\"0.025\" Bpm=\"128\" Metro=\"4/4\" Battito=\"1\"/><TEMPO Inizio=\"30\" Bpm=\"130\" Metro=\"4/4\" Battito=\"1\"/></TRACK>",
        uri("D:\\Music\\m.mp3")
    );
    let xml = wrap(&format!("{}{}{}{}{multi}", one(1, "D:\\Music\\a.mp3", "128.00"), one(2, "D:\\Music\\b.mp3", "128.00"), one(3, "D:\\Music\\c.mp3", "128.00"), one(4, "D:\\Music\\e.mp3", "128.00")), "");
    let (_, d) = run(&l, &xml);
    let g = |id: &str| d.tracks.iter().find(|t| t.track_id == id).and_then(|t| t.grid.as_ref()).map(|g| g.action);
    assert_eq!(g("1"), Some(Action::Add));
    assert_eq!(g("2"), None, "same grid: equal, counted only");
    assert_eq!(g("3"), Some(Action::KeepOurs));
    assert_eq!(g("4"), Some(Action::SkipLocked));
    assert_eq!(g("5"), Some(Action::Add), "multi-tempo: a variable grid with an anchors blob");
    assert_eq!(d.totals.grids.get(Action::Equal), 1);
}

#[test]
fn playlists_folders_unmatched_repeats_and_the_stable_id() {
    let mut l = new_lib("pl");
    let r1 = l.rec("D:\\Music\\a.mp3", "");
    let _r2 = l.rec("D:\\Music\\b.mp3", "");
    // the list already exists with track 1 in it
    let uid = playlist_uid("rekordbox-xml", &["F".to_string(), "L".to_string()]);
    l.conn.execute("INSERT INTO playlist(uid, name, kind, modified_at, rev) VALUES (?1, 'L', 'list', 0, 1)", params![&uid[..]]).unwrap();
    let pid = l.conn.last_insert_rowid();
    l.conn.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, 1024, ?2, 0, 1)", params![pid, r1]).unwrap();
    let tracks = format!(
        "<TRACK TrackID=\"1\" Location=\"{}\"/><TRACK TrackID=\"2\" Location=\"{}\"/><TRACK TrackID=\"3\" Location=\"{}\"/>",
        uri("D:\\Music\\a.mp3"),
        uri("D:\\Music\\b.mp3"),
        uri("D:\\Music\\not-in-library.mp3")
    );
    let pls = "<NODE Name=\"F\" Type=\"0\" Count=\"2\">\
        <NODE Name=\"L\" Type=\"1\" KeyType=\"0\" Entries=\"6\"><TRACK Key=\"1\"/><TRACK Key=\"2\"/><TRACK Key=\"1\"/><TRACK Key=\"3\"/><TRACK Key=\"99\"/></NODE>\
        <NODE Name=\"Untitled Intelligent List\" Type=\"1\" KeyType=\"0\" Entries=\"1\"><TRACK Key=\"2\"/></NODE>\
        </NODE>";
    let xml = wrap(&tracks, pls);
    let (_, d) = run(&l, &xml);
    assert_eq!(d.playlists.len(), 3, "folder, list, intelligent list");
    let folder = &d.playlists[0];
    assert!(folder.folder && !folder.exists);
    let list = d.playlists.iter().find(|p| p.path == vec!["F".to_string(), "L".to_string()]).unwrap();
    assert!(list.exists);
    assert_eq!(list.uid, uid, "the same node always gets the same id");
    assert_eq!(list.items_present, 1);
    assert_eq!(list.items_add, 1);
    assert_eq!(list.repeated_entries, 1);
    assert_eq!(list.items_unmatched, vec!["3".to_string(), "99".to_string()]);
    let smart = d.playlists.iter().find(|p| p.path.last().map(String::as_str) == Some("Untitled Intelligent List")).unwrap();
    assert!(!smart.exists);
    assert!(smart.note.as_deref().unwrap().contains("static list"));
    // a second diff of the same input gives the same ids
    let (_, d2) = run(&l, &xml);
    assert_eq!(d2.playlists.iter().map(|p| p.uid).collect::<Vec<_>>(), d.playlists.iter().map(|p| p.uid).collect::<Vec<_>>());
}

#[test]
fn new_and_ambiguous_tracks_are_listed_and_planned_nothing_for() {
    let mut l = new_lib("newamb");
    l.rec("D:\\Music\\a\\same.mp3", "duration_frames=8820000, sample_rate=44100");
    l.rec("D:\\Music\\b\\same.mp3", "duration_frames=8820000, sample_rate=44100");
    let xml = wrap(
        &format!(
            "<TRACK TrackID=\"1\" TotalTime=\"200\" Name=\"x\" Location=\"{}\"><POSITION_MARK Name=\"\" Type=\"0\" Start=\"1.0\" Num=\"0\"/></TRACK><TRACK TrackID=\"2\" Name=\"y\" Location=\"{}\"/>",
            uri("D:\\Elsewhere\\same.mp3"),
            uri("D:\\Elsewhere\\brand-new.mp3")
        ),
        "",
    );
    let (_, d) = run(&l, &xml);
    assert_eq!(d.ambiguous_tracks.len(), 1);
    assert_eq!(d.ambiguous_tracks[0].0, "1");
    assert_eq!(d.new_tracks, vec!["2".to_string()]);
    assert!(d.tracks.is_empty(), "nothing planned for ambiguous or new tracks");
}

/// The window export against a library built from it: the real cue/loop/tempo/playlist shapes.
/// COMBINE_RBXML_WINDOW must be set; skipped otherwise.
#[test]
fn the_window_export_diffs_as_recorded() {
    let Ok(p) = std::env::var("COMBINE_RBXML_WINDOW") else {
        eprintln!("skipped: COMBINE_RBXML_WINDOW not set");
        return;
    };
    let col = rekordbox_xml::read_file(Path::new(&p)).unwrap();
    let mut l = new_lib("window");
    for t in &col.tracks {
        l.rec(t.location.as_deref().unwrap(), "sample_rate=44100");
    }
    let view = LibView::from_conn(&l.conn).unwrap();
    let pl = plan(&col, &view);
    let d = diff(&col, &pl, &l.db).unwrap();
    eprintln!("{}", d.to_text());
    assert_eq!(d.totals.tracks_matched, 270);
    assert!(d.new_tracks.is_empty() && d.ambiguous_tracks.is_empty());
    let one_tempo = col.tracks.iter().filter(|t| t.tempo.len() == 1).count();
    let multi = col.tracks.iter().filter(|t| t.tempo.len() > 1).count();
    assert_eq!(multi, 62);
    assert_eq!(d.totals.grids.get(Action::RawKeptNotApplied), 0);
    assert_eq!(d.totals.grids.get(Action::Add), one_tempo + multi, "62 of them variable grids");
    assert_eq!(d.totals.cues.get(Action::Add), 40, "every mark of the five tracks with cues");
    let hot = d.tracks.iter().flat_map(|t| &t.cues).filter(|c| c.kind == "hot").count();
    let lp = d.tracks.iter().flat_map(|t| &t.cues).filter(|c| c.kind == "loop").count();
    assert_eq!((hot, lp), (25, 15));
    assert_eq!(d.playlists.len(), 3);
    let p1 = d.playlists.iter().find(|p| p.items_add == 4).unwrap();
    assert!(p1.note.is_some());
    assert!(d.playlists.iter().any(|p| p.items_add == 25));
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}
