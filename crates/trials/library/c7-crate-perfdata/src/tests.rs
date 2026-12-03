use crate::blobs::Blobs;
use crate::cp1::{self, Mp3Head};
use crate::grid::{Anchor, Grid};
use crate::offset;
use crate::profile::{Profile, Timeline};
use crate::store::{self, CueIn};
use crate::units::{self, Rounding, Unit};
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("c7-tests").join(format!("{name}-{}", crate_schema::now_ms()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("library.db")
}

fn lib(name: &str) -> (Connection, Blobs) {
    let db = tmp(name);
    let l = crate_schema::open(&db).unwrap();
    (l.conn, Blobs::beside(&db))
}

fn add_record(c: &Connection, sr: Option<u32>) -> i64 {
    let rev = crate_schema::next_rev(c).unwrap();
    let t = crate_schema::now_ms();
    c.execute(
        "INSERT INTO record(uid, title, sample_rate, created_at, modified_at, rev, first_imported) VALUES (?1, 'Song', ?2, ?3, ?3, ?4, ?3)",
        params![&crate_schema::new_uid()[..], sr, t, rev],
    )
    .unwrap();
    c.last_insert_rowid()
}

fn profiles() -> BTreeMap<String, Profile> {
    Profile::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles")).unwrap()
}

#[derive(Clone, Copy)]
enum Crc {
    Good,
    Bad,
    Zero,
}

enum Tag<'a> {
    None,
    InfoOnly,
    Lame(&'a [u8; 9], u16, u16, Crc),
}

/// The head of a synthetic MP3: one frame header (128 kbit/s stereo), and a tag frame as asked.
fn mp3_bytes(mpeg1: bool, sr_idx: u8, tag: Tag) -> Vec<u8> {
    let mut b = vec![0u8; 700];
    b[0] = 0xff;
    b[1] = if mpeg1 { 0xfb } else { 0xf3 };
    b[2] = 0x90 | (sr_idx << 2);
    b[3] = 0x00;
    let side = if mpeg1 { 32 } else { 17 };
    let x = 4 + side;
    match tag {
        Tag::None => {}
        Tag::InfoOnly | Tag::Lame(..) => {
            b[x..x + 4].copy_from_slice(b"Info");
            b[x + 4..x + 8].copy_from_slice(&0x0fu32.to_be_bytes());
        }
    }
    if let Tag::Lame(enc, delay, pad, crc) = tag {
        let l = x + 8 + 112;
        b[l..l + 9].copy_from_slice(enc);
        b[l + 21] = (delay >> 4) as u8;
        b[l + 22] = (((delay & 0x0f) as u8) << 4) | ((pad >> 8) as u8 & 0x0f);
        b[l + 23] = pad as u8;
        let v = match crc {
            Crc::Good => crate_identity::crc16_lame(&b[0..l + 34]),
            Crc::Bad => crate_identity::crc16_lame(&b[0..l + 34]) ^ 0x1234,
            Crc::Zero => 0,
        };
        b[l + 34..l + 36].copy_from_slice(&v.to_be_bytes());
    }
    b
}

fn head(b: &[u8]) -> Mp3Head {
    cp1::mp3_head(b).unwrap()
}

#[test]
fn units_round_trip_and_round_as_the_app_does() {
    for sr in [44100u32, 48000] {
        for f in [0i64, 1, 441, 12_345, 9_876_543, 158_760_000] {
            for (u, r) in [(Unit::Ms, Rounding::Float64), (Unit::Seconds, Rounding::Float64), (Unit::Samples, Rounding::Integer), (Unit::SamplesStereoDoubled, Rounding::Integer)] {
                let t = units::from_frames(u, r, f, sr, None).unwrap();
                assert_eq!(units::to_frames(u, &t, sr, None).unwrap(), f, "{u:?} {t} at {sr}");
            }
            // lossy ones stay within their rounding
            let ms = units::from_frames(Unit::Ms, Rounding::WholeMs, f, sr, None).unwrap();
            assert!(!ms.contains('.'));
            assert!((units::to_frames(Unit::Ms, &ms, sr, None).unwrap() - f).abs() as f64 <= 0.5 * sr as f64 / 1000.0 + 1.0);
            let r150 = units::from_frames(Unit::Frames150, Rounding::Integer, f, sr, None).unwrap();
            assert!((units::to_frames(Unit::Frames150, &r150, sr, None).unwrap() - f).abs() as f64 <= sr as f64 / 300.0 + 1.0);
            let f32s = units::from_frames(Unit::Float32Seconds, Rounding::Float32, f, sr, None).unwrap();
            assert!((units::to_frames(Unit::Float32Seconds, &f32s, sr, None).unwrap() - f).abs() <= 1 + f / 4_000_000);
        }
    }
    assert_eq!(units::fmt6(1234.5), "1234.5");
    assert_eq!(units::fmt6(-0.0000001), "0");
    assert_eq!(units::to_frames(Unit::Ms, " 1000 ", 44100, None).unwrap(), 44100);
    assert!(units::to_frames(Unit::Ms, "NaN", 44100, None).is_err());
    assert!(units::to_frames(Unit::Beats, "4", 44100, None).is_err());
    let g = Grid::constant(1000, 120.0);
    assert_eq!(units::to_frames(Unit::Beats, "4", 44100, Some(&g)).unwrap(), 1000 + 88200);
    assert_eq!(units::from_frames(Unit::Beats, Rounding::Float64, 1000 + 22050, 44100, Some(&g)).unwrap(), "1");
}

#[test]
fn mp3_heads_classes_and_the_offset_of_each_timeline() {
    let lame = mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good));
    let bad = mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Bad));
    let zero = mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Zero));
    let lavc_bad = mp3_bytes(true, 1, Tag::Lame(b"Lavc61.19", 576, 1584, Crc::Bad));
    let l39 = mp3_bytes(true, 0, Tag::Lame(b"L3.99r\0\0\0", 576, 1584, Crc::Good));
    let info = mp3_bytes(true, 0, Tag::InfoOnly);
    let none = mp3_bytes(true, 0, Tag::None);
    let m2 = mp3_bytes(false, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good));
    let (h_lame, h_bad, h_zero, h_lavc, h_39, h_info, h_none, h_m2) = (head(&lame), head(&bad), head(&zero), head(&lavc_bad), head(&l39), head(&info), head(&none), head(&m2));
    // classes (C5's classifier with the CRC rule fixed here: MPEG 2 LAME is class b)
    assert_eq!([h_lame.class, h_bad.class, h_zero.class, h_lavc.class, h_info.class, h_none.class, h_m2.class], [Some('b'), Some('c'), Some('c'), Some('c'), Some('c'), Some('a'), Some('b')]);
    assert_eq!((h_lame.sr, h_lavc.sr, h_m2.sr, h_m2.frame_len), (44100, 48000, 22050, 576));
    // cp1 trusts every LAME/Lavc/Lavf delay whatever the CRC; not L3.9; nothing without a tag
    for h in [&h_lame, &h_bad, &h_zero, &h_lavc, &h_m2] {
        assert_eq!(cp1::plain_to_cp1(h), 1105);
        assert_eq!(cp1::end_trim(h), 1584 - 529);
    }
    for h in [&h_39, &h_info, &h_none] {
        assert_eq!(cp1::plain_to_cp1(h), 0);
    }
    // symphonia's gapless mode checks a LAME tag's CRC (0 passes), never a Lavc one
    assert!(cp1::symphonia_trusts(&h_lame) && cp1::symphonia_trusts(&h_zero) && cp1::symphonia_trusts(&h_lavc));
    assert!(!cp1::symphonia_trusts(&h_bad));
    // the profiles' offsets (app frames - cp1 frames)
    let p = profiles();
    let t = &p["traktor-4"];
    assert_eq!(t.timeline, Timeline::AllFrames);
    assert_eq!([t.offset(Some(&h_lame)), t.offset(Some(&h_bad)), t.offset(Some(&h_m2)), t.offset(Some(&h_info)), t.offset(Some(&h_none)), t.offset(None)], [2257, 2257, 1681, 1152, 0, 0]);
    let g = &p["harvesta1-gapless"];
    assert_eq!([g.offset(Some(&h_lame)), g.offset(Some(&h_bad)), g.offset(Some(&h_none))], [0, 1105, 0]);
    assert_eq!(p["harvesta1"].offset(Some(&h_lame)), 2257);
    let s = &p["serato-published"];
    assert_eq!([s.offset(Some(&h_lame)), s.offset(Some(&h_none))], [-1152, 0]);
    assert_eq!(p["rekordbox-xml"].offset(Some(&h_lame)), 0);
}

#[test]
fn every_profile_file_loads() {
    let p = profiles();
    assert_eq!(p.keys().cloned().collect::<Vec<_>>(), ["combine", "harvesta1", "harvesta1-gapless", "mixxx", "rekordbox-xml", "serato-published", "traktor-4", "virtualdj"]);
    assert_eq!(p["traktor-4"].hot_cues, Some(8));
    assert_eq!(p["combine"].hot_cues, None);
    assert_eq!(p["virtualdj"].slot_base, 1);
    assert_eq!(p["traktor-4"].confidence, "measured");
    assert_eq!(p["rekordbox-xml"].confidence, "unverified");
    assert!(Profile::parse("id = x\napp = y\nunit = furlongs\nrounding = float64\nslot_base = 0\ntimeline = cp1\nconfidence = measured").is_err());
    assert!(Profile::parse("id = x\napp = y\nunit = ms\nrounding = float64\nslot_base = 0\ntimeline = cp1\nconfidence = guessed").is_err());
}

/// The measured fixtures (bin/cp1_measure.rs), when they are there.
#[test]
fn the_cp1_decode_starts_and_ends_where_the_measurement_says() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("results").join("cp1-fixtures");
    if !dir.join("src-44100.wav").exists() {
        eprintln!("no fixtures: run cp1_measure first");
        return;
    }
    let mut n = 0;
    for sr in [44100u32, 48000, 22050] {
        let src = cp1::decode(&dir.join(format!("src-{sr}.wav")), true).unwrap().left();
        let at = (sr as f64 * 1.5) as usize;
        let len = (sr as f64 * 0.02) as usize;
        for (name, lag_want, len_exact) in [("cbr", 0, true), ("vbr", 0, true), ("cbr-lame", 0, true), ("cbr-lame-badcrc", 0, true), ("cbr-lame-crc0", 0, true), ("cbr-lavc-badcrc", 0, true), ("cbr-lame-delay+100", -100, false), ("notag", 1105, false), ("cbr-info-nolame", 1105, false)] {
            let d = cp1::decode_cp1(&dir.join(format!("{sr}-{name}.mp3"))).unwrap();
            let got = d.left();
            assert_eq!(cp1::lag(&src, &got, at, len, 3000).0, lag_want, "{sr} {name}");
            if len_exact {
                assert_eq!(got.len(), src.len(), "{sr} {name}: length");
            }
            n += 1;
        }
    }
    assert_eq!(n, 27);
}

fn traktor_song(c: &Connection, sr: u32, bytes: &[u8]) -> i64 {
    let r = add_record(c, Some(sr));
    store::set_mp3_facts(c, r, &head(bytes)).unwrap();
    r
}

#[test]
fn a_traktor_cue_comes_back_exactly_and_an_edited_one_converts() {
    let (c, b) = lib("traktor");
    let p = profiles();
    let t = &p["traktor-4"];
    let song = traktor_song(&c, 44100, &mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good)));
    // the facts survive the trip through the record
    let h = store::mp3_facts(&c, song).unwrap().unwrap();
    assert_eq!((h.class, cp1::plain_to_cp1(&h), h.tag_frame), (Some('b'), 1105, true));
    let run = store::new_import_run(&c, t, "4.4.1", "collection.nml").unwrap();
    let raw = br#"<CUE_V2 NAME="Drop" DISPL_ORDER="0" TYPE="0" START="61234.567891" LEN="0.000000" REPEATS="-1" HOTCUE="2"></CUE_V2>"#;
    let uid = store::import_cue(&c, &b, run, song, t, &CueIn { kind: "hot", bank: None, source_slot: Some(2), start: "61234.567891", end: None, name: "Drop", source_type: Some("0"), raw }).unwrap();
    let q = store::cues(&c, song).unwrap();
    assert_eq!(q[0].pos_frames, Some((61234.567891f64 * 44.1).round() as i64 - 2257));
    assert_eq!(q[0].slot, Some(2));
    // back to Traktor unedited: the text as read and the raw element
    let out = store::export_cue(&c, &b, &uid, t).unwrap();
    assert_eq!((out.start.as_str(), out.slot, out.from_origin), ("61234.567891", Some(2), true));
    assert_eq!(out.raw.as_deref(), Some(&raw[..]));
    // to Combine's own form: cp1 frames
    let cb = store::export_cue(&c, &b, &uid, &p["combine"]).unwrap();
    assert_eq!(cb.start, q[0].pos_frames.unwrap().to_string());
    // edited: converted from the cp1 value with Traktor's offset and six decimals
    store::move_cue(&c, &uid, q[0].pos_frames.unwrap() + 441, None).unwrap();
    let e: i64 = c.query_row("SELECT edited_since FROM origin WHERE target LIKE 'cue:%'", [], |r| r.get(0)).unwrap();
    assert_eq!(e, 1);
    let out = store::export_cue(&c, &b, &uid, t).unwrap();
    assert!(!out.from_origin);
    let want = (q[0].pos_frames.unwrap() + 441 + 2257) as f64 * 1000.0 / 44100.0;
    assert_eq!(out.start, units::fmt6(want));
    assert!((out.start.parse::<f64>().unwrap() - 61244.567891).abs() < 0.0114);
    // moved back: unedited again, the kept text is written
    store::move_cue(&c, &uid, q[0].pos_frames.unwrap(), None).unwrap();
    assert!(store::export_cue(&c, &b, &uid, t).unwrap().from_origin);
}

#[test]
fn origins_keep_each_apps_text_exactly() {
    let (c, b) = lib("origins");
    let p = profiles();
    let song = traktor_song(&c, 48000, &mp3_bytes(true, 1, Tag::Lame(b"LAME3.100", 576, 1000, Crc::Good)));
    for (id, start, end) in [("rekordbox-xml", "12.345", Some("16.345")), ("serato-published", "12345", None), ("mixxx", "1185024", None), ("harvesta1", "12.345678", Some("14.345678")), ("virtualdj", "12.3456789012", None)] {
        let pr = &p[id];
        let run = store::new_import_run(&c, pr, "x", "src").unwrap();
        let uid = store::import_cue(&c, &b, run, song, pr, &CueIn { kind: "cue", bank: None, source_slot: Some(pr.slot_base), start, end, name: id, source_type: None, raw: id.as_bytes() }).unwrap();
        let out = store::export_cue(&c, &b, &uid, pr).unwrap();
        assert_eq!((out.start.as_str(), out.end.as_deref(), out.slot, out.from_origin), (start, end, Some(pr.slot_base), true), "{id}");
        // the cp1 value is the app's value less this file's offset
        let pos = store::cues(&c, song).unwrap().into_iter().find(|q| q.uid == uid).unwrap().pos_frames.unwrap();
        assert_eq!(pos, units::to_frames(pr.unit, start, 48000, None).unwrap() - pr.offset(Some(&head(&mp3_bytes(true, 1, Tag::Lame(b"LAME3.100", 576, 1000, Crc::Good))))), "{id}");
        // the slot is counted from 0 in the record
        let slot: i64 = c.query_row("SELECT slot FROM cue WHERE uid = ?1", [&uid], |r| r.get(0)).unwrap();
        assert_eq!(slot, 0);
        // to another app: converted, with that app's rounding
        let as_serato = store::export_cue(&c, &b, &uid, &p["serato-published"]).unwrap();
        if id != "serato-published" {
            assert!(!as_serato.from_origin && !as_serato.start.contains('.'), "{id}: {}", as_serato.start);
        }
    }
    // Serato's whole ms, read from Traktor's float ms: within half a millisecond plus the offset
    let t = &p["traktor-4"];
    let run = store::new_import_run(&c, t, "4.4.1", "nml").unwrap();
    let uid = store::import_cue(&c, &b, run, song, t, &CueIn { kind: "cue", bank: None, source_slot: None, start: "1000.25", end: None, name: "", source_type: None, raw: b"" }).unwrap();
    let s = store::export_cue(&c, &b, &uid, &p["serato-published"]).unwrap();
    // Traktor 1000.25 ms is cp1 at 1000.25 - 2257/48 ms; Serato is one frame (24 ms) earlier still
    let want = 1000.25 - 2257.0 / 48.0 - 24.0;
    assert!((s.start.parse::<f64>().unwrap() - want).abs() <= 0.5, "{}", s.start);
}

#[test]
fn a_grid_packs_counts_beats_and_never_moves_the_cues() {
    let (c, b) = lib("grid");
    let sr = 44100.0;
    // a per-beat grid of 10,000 anchors with a slow drift
    let mut anchors = Vec::new();
    let mut f = 1234.0f64;
    for k in 0..10_000 {
        let bpm = 124.0 + (k as f64 / 1000.0).sin() * 0.5;
        anchors.push(Anchor { frame: f.round() as i64, beat: k - 4, bpm, beat_in_bar: ((k.rem_euclid(4)) + 1) as u8 });
        f += 60.0 * sr / bpm;
    }
    let g = Grid { anchors };
    let packed = g.pack();
    assert_eq!(packed.len(), 8 + 21 * 10_000);
    assert_eq!(Grid::unpack(&packed).unwrap(), g);
    assert!(Grid::unpack(&packed[..packed.len() - 1]).is_err());
    for beat in [-4.0, -1.5, 0.0, 17.25, 9_990.75] {
        assert!((g.beat_at(g.frame_at(beat, sr), sr) - beat).abs() < 1e-6, "{beat}");
    }
    let song = add_record(&c, Some(44100));
    let run = store::new_import_run(&c, &profiles()["combine"], "1", "x").unwrap();
    let uid = store::import_cue(&c, &b, run, song, &profiles()["combine"], &CueIn { kind: "hot", bank: None, source_slot: Some(0), start: "88200", end: None, name: "", source_type: None, raw: b"" }).unwrap();
    assert_eq!(store::set_grid(&c, &b, song, &g, "analysis").unwrap(), 1);
    let (back, rev) = store::grid(&c, &b, song).unwrap().unwrap();
    assert_eq!((back, rev), (g.clone(), 1));
    assert_eq!(store::set_grid(&c, &b, song, &Grid::constant(500, 128.0), "user").unwrap(), 2);
    assert_eq!(store::grid(&c, &b, song).unwrap().unwrap().0, Grid::constant(500, 128.0));
    // the cue stays where it was
    assert_eq!(store::cues(&c, song).unwrap()[0].pos_frames, Some(88200));
    assert!(store::export_cue(&c, &b, &uid, &profiles()["combine"]).unwrap().from_origin);
    // a Traktor grid comes back exactly, and converts once edited
    let t = &profiles()["traktor-4"];
    let s2 = traktor_song(&c, 44100, &mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good)));
    let run = store::new_import_run(&c, t, "4.4.1", "nml").unwrap();
    store::import_grid(&c, &b, run, s2, t, "51.186", "124.000002", b"<CUE_V2 TYPE=\"4\" START=\"51.186\"/>").unwrap();
    assert_eq!(store::export_grid(&c, &b, s2, t).unwrap(), ("51.186".into(), "124.000002".into(), true));
    assert_eq!(store::grid(&c, &b, s2).unwrap().unwrap().0.anchors[0].frame, (51.186f64 * 44.1).round() as i64 - 2257);
    store::set_grid(&c, &b, s2, &Grid::constant(100, 124.000002), "user").unwrap();
    assert_eq!(store::export_grid(&c, &b, s2, t).unwrap(), (units::fmt6(2357.0 * 1000.0 / 44100.0), "124.000002".into(), false));
}

#[test]
fn the_offset_tool_previews_applies_and_undoes() {
    let (c, b) = lib("offset");
    let p = profiles();
    let t = &p["traktor-4"];
    let song = traktor_song(&c, 44100, &mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good)));
    let run = store::new_import_run(&c, t, "4.4.1", "nml").unwrap();
    let hot = store::import_cue(&c, &b, run, song, t, &CueIn { kind: "hot", bank: None, source_slot: Some(0), start: "10000", end: None, name: "", source_type: None, raw: b"a" }).unwrap();
    let lp = store::import_cue(&c, &b, run, song, t, &CueIn { kind: "loop", bank: None, source_slot: Some(1), start: "20000", end: Some("21935.483871"), name: "", source_type: None, raw: b"b" }).unwrap();
    store::import_grid(&c, &b, run, song, t, "51.186", "124", b"g").unwrap();
    let before = store::cues(&c, song).unwrap();
    let grid_before = store::grid(&c, &b, song).unwrap().unwrap();
    assert_eq!((offset::step_frames(44100, 10.0), offset::step_frames(44100, -1.0), offset::step_frames(48000, 1.0)), (441, -44, 48));
    // the preview lists every change and writes nothing
    let pv = offset::preview(&c, &b, song, 441).unwrap();
    assert_eq!(pv.changes.len(), 4);
    assert!((pv.delta_ms - 10.0).abs() < 1e-9);
    assert!(pv.changes.iter().all(|ch| ch.new - ch.old == 441));
    assert_eq!(store::cues(&c, song).unwrap(), before);
    // apply: cues, loop end and grid move together; the grid's revision goes up; all edited
    offset::apply(&c, &b, song, 441).unwrap();
    let after = store::cues(&c, song).unwrap();
    for (x, y) in before.iter().zip(&after) {
        assert_eq!(y.pos_frames.unwrap() - x.pos_frames.unwrap(), 441);
    }
    assert_eq!(after.iter().find(|q| q.uid == lp).unwrap().end_frames.unwrap() - before.iter().find(|q| q.uid == lp).unwrap().end_frames.unwrap(), 441);
    let (g, rev) = store::grid(&c, &b, song).unwrap().unwrap();
    assert_eq!((g.anchors[0].frame - grid_before.0.anchors[0].frame, rev), (441, grid_before.1 + 1));
    let edited: i64 = c.query_row("SELECT sum(edited_since) FROM origin WHERE record = ?1", [song], |r| r.get(0)).unwrap();
    assert_eq!(edited, 4);
    let out = store::export_cue(&c, &b, &hot, t).unwrap();
    assert_eq!((out.start.as_str(), out.from_origin), ("10010", false));
    // undo: the opposite shift; unedited again and the kept text goes back out
    offset::apply(&c, &b, song, -441).unwrap();
    assert_eq!(store::cues(&c, song).unwrap(), before);
    let edited: i64 = c.query_row("SELECT sum(edited_since) FROM origin WHERE record = ?1", [song], |r| r.get(0)).unwrap();
    assert_eq!(edited, 0);
    assert_eq!(store::export_cue(&c, &b, &hot, t).unwrap().start, "10000");
    assert_eq!(store::export_grid(&c, &b, song, t).unwrap().2, true);
}

#[test]
fn one_offset_for_a_whole_import() {
    let (c, b) = lib("import-offset");
    let p = profiles();
    let t = &p["traktor-4"];
    let bytes = mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good));
    let s44 = traktor_song(&c, 44100, &bytes);
    let s48 = add_record(&c, Some(48000));
    let other = traktor_song(&c, 44100, &bytes);
    let run = store::new_import_run(&c, t, "4.4.1", "a.nml").unwrap();
    let run2 = store::new_import_run(&c, t, "4.4.1", "b.nml").unwrap();
    for s in [s44, s48] {
        store::import_cue(&c, &b, run, s, t, &CueIn { kind: "hot", bank: None, source_slot: Some(0), start: "5000", end: None, name: "", source_type: None, raw: b"" }).unwrap();
    }
    store::import_cue(&c, &b, run2, other, t, &CueIn { kind: "hot", bank: None, source_slot: Some(0), start: "5000", end: None, name: "", source_type: None, raw: b"" }).unwrap();
    let pos = |s| store::cues(&c, s).unwrap()[0].pos_frames.unwrap();
    let (a, b48, o) = (pos(s44), pos(s48), pos(other));
    let done = offset::apply_to_import(&c, &b, run, -10.0).unwrap();
    assert_eq!(done.len(), 2);
    assert_eq!((pos(s44) - a, pos(s48) - b48, pos(other) - o), (-441, -480, 0));
}

#[test]
fn cues_of_a_missing_file_wait_for_it() {
    let (c, b) = lib("pending");
    let p = profiles();
    let t = &p["traktor-4"];
    let song = add_record(&c, None);
    let run = store::new_import_run(&c, t, "4.4.1", "nml").unwrap();
    let uid = store::import_cue(&c, &b, run, song, t, &CueIn { kind: "hot", bank: None, source_slot: Some(3), start: "7000.5", end: Some("9000.5"), name: "", source_type: None, raw: b"r" }).unwrap();
    let q = &store::cues(&c, song).unwrap()[0];
    assert!(q.pending && q.pos_frames.is_none());
    // back to Traktor still works, from the kept text; anything else must wait
    assert_eq!(store::export_cue(&c, &b, &uid, t).unwrap().start, "7000.5");
    assert!(store::export_cue(&c, &b, &uid, &p["serato-published"]).is_err());
    assert!(offset::preview(&c, &b, song, 10).is_err());
    // the file is found: converted with its own offset
    let h = head(&mp3_bytes(true, 0, Tag::Lame(b"LAME3.100", 576, 1584, Crc::Good)));
    assert_eq!(store::resolve_pending(&c, song, 44100, Some(&h), &p).unwrap(), 1);
    let q = &store::cues(&c, song).unwrap()[0];
    assert_eq!((q.pending, q.pos_frames, q.end_frames), (false, Some((7000.5f64 * 44.1).round() as i64 - 2257), Some((9000.5f64 * 44.1).round() as i64 - 2257)));
    let off: i64 = c.query_row("SELECT mp3_offset_frames FROM origin WHERE target LIKE 'cue:%'", [], |r| r.get(0)).unwrap();
    assert_eq!(off, 2257);
    assert!(store::export_cue(&c, &b, &uid, t).unwrap().from_origin);
}

#[test]
fn blobs_are_kept_once_and_checked() {
    let db = tmp("blobs");
    let l = crate_schema::open(&db).unwrap();
    let b = Blobs::beside(&db);
    let h1 = b.put(&l.conn, "raw_import", b"hello").unwrap();
    let h2 = b.put(&l.conn, "raw_import", b"hello").unwrap();
    assert_eq!(h1, h2);
    let n: i64 = l.conn.query_row("SELECT count(*) FROM blob", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    assert_eq!(b.get(&h1).unwrap(), b"hello");
    let x = crate_schema::hex(&h1);
    std::fs::write(b.dir.join(&x[..2]).join(&x), b"jello").unwrap();
    assert!(b.get(&h1).unwrap_err().contains("damaged"));
    assert!(b.get(&[0u8; 32]).is_err());
}
