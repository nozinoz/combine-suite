use super::*;
use crate::compile::{compile, run, CompileError, Ctx, PlaylistRef};
use rusqlite::{params, Connection};
use std::collections::HashMap;

const NOW: i64 = 1_794_600_000_000; // 2026-11-14
const DAY: i64 = 86_400_000;

#[derive(Clone, Debug, Default)]
struct Rec {
    id: i64,
    title: String,
    artist: String,
    album: String,
    label: String,
    genre: Option<String>,
    comment: Option<String>,
    remixer: Option<String>,
    bpm: Option<f64>,
    key: Option<u8>,
    rating: i64,
    plays: i64,
    year: Option<i64>,
    secs: f64,
    added: i64,
    played: Option<i64>,
    analyzed: bool,
    missing: bool,
    locked: bool,
    constant: bool,
    stems: bool,
    trellis: bool,
    hotcues: usize,
    cues: usize,
    path: String,
    tags: Vec<(String, String)>,
    lists: Vec<i64>,
}

const WORDS: &[&str] = &["night", "call", "deep", "house", "love", "groove", "city", "light", "dream", "soul", "dance", "summer", "café", "o'brien", "50%", "a_b", "Édith", "ÜBER"];
const ARTISTS: &[&str] = &["Demuja", "Kerri Chandler", "Moodymann", "Dixon", "Peggy Gou", "DJ Koze", "Floating Points", "Ben UFO"];
const GENRES: &[&str] = &["Deep House", "House", "Techno", "Disco", "Minimal", "Electro"];

struct Rng(u64);
impl Rng {
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % k as u64) as usize
    }
}

/// A library: records, playlists (ids 1..), tags. Playlists: 1 list "Saturday", 2 folder "Gigs"
/// holding 3 list "Friday" and 4 folder "Old" holding 5 list "2025", 6 smart "Fast" (bpm:>128),
/// 7 smart "Fast and deep" (crate:Fast genre:deep), 8 smart "Loop A" -> 9 smart "Loop B" -> 8.
fn library(n: usize) -> (Connection, Vec<Rec>, HashMap<String, PlaylistRef>) {
    let c = Connection::open_in_memory().unwrap();
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    c.execute_batch(include_str!("schema_v1.sql")).unwrap();
    compile::register(&c).unwrap();
    let mut r = Rng(0x2545F4914F6CDD1D);
    let mut recs = Vec::new();
    for i in 1..=n as i64 {
        let w = |r: &mut Rng| WORDS[r.n(WORDS.len())].to_string();
        let rec = Rec {
            id: i,
            title: format!("{} {} {}", w(&mut r), w(&mut r), if r.n(4) == 0 { "(Extended Mix)" } else { "" }).trim().to_string(),
            artist: ARTISTS[r.n(ARTISTS.len())].to_string(),
            album: format!("{} {}", w(&mut r), w(&mut r)),
            label: format!("{} Records", w(&mut r)),
            genre: if r.n(8) == 0 { None } else { Some(GENRES[r.n(GENRES.len())].to_string()) },
            comment: if r.n(3) == 0 { Some(format!("{} vibes", w(&mut r))) } else { None },
            remixer: if r.n(5) == 0 { Some(ARTISTS[r.n(ARTISTS.len())].to_string()) } else { None },
            bpm: if r.n(10) == 0 { None } else { Some(60.0 + r.n(12000) as f64 / 100.0) },
            key: if r.n(10) == 0 { None } else { Some(r.n(24) as u8) },
            rating: r.n(6) as i64,
            plays: r.n(30) as i64,
            year: if r.n(6) == 0 { None } else { Some(1990 + r.n(36) as i64) },
            secs: 150.0 + r.n(450) as f64,
            added: NOW - r.n(800) as i64 * DAY - r.n(DAY as usize) as i64,
            played: if r.n(3) == 0 { None } else { Some(NOW - r.n(400) as i64 * DAY) },
            analyzed: r.n(5) != 0,
            missing: r.n(20) == 0,
            locked: r.n(4) == 0,
            constant: r.n(3) != 0,
            stems: r.n(6) == 0,
            trellis: r.n(7) == 0,
            hotcues: r.n(5),
            cues: 0,
            path: format!("Music\\{}\\{}.mp3", ARTISTS[r.n(ARTISTS.len())], i),
            tags: Vec::new(),
            lists: Vec::new(),
        };
        recs.push(rec);
    }
    for rec in recs.iter_mut() {
        rec.cues = rec.hotcues + 1; // plus a load cue
        c.execute(
            "INSERT INTO record(id, uid, title, artist, album, label, genre, comment, remixer, bpm, key_index, rating, play_count, year, duration_frames, sample_rate, first_imported, last_played, analyzed, state, created_at, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 44100, ?16, ?17, ?18, ?19, 0, 0, 1)",
            params![rec.id, rec.id.to_be_bytes().to_vec(), rec.title, rec.artist, rec.album, rec.label, rec.genre, rec.comment, rec.remixer, rec.bpm, rec.key, rec.rating, rec.plays, rec.year, (rec.secs * 44100.0) as i64, rec.added, rec.played, rec.analyzed as i64, if rec.missing { "missing" } else { "ok" }],
        )
        .unwrap();
        c.execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, 0, 1)", params![rec.id, rec.path]).unwrap();
        for k in 0..rec.hotcues {
            c.execute("INSERT INTO cue(uid, record, kind, slot, pos_frames, modified_at, rev) VALUES (?1, ?2, 'hot', ?3, 100, 0, 1)", params![format!("{}-{k}", rec.id).into_bytes(), rec.id, k as i64]).unwrap();
        }
        c.execute("INSERT INTO cue(uid, record, kind, pos_frames, modified_at, rev) VALUES (?1, ?2, 'load', 0, 0, 1)", params![format!("{}-load", rec.id).into_bytes(), rec.id]).unwrap();
        c.execute("INSERT INTO grid(record, kind, bpm, locked, modified_at, rev) VALUES (?1, ?2, ?3, ?4, 0, 1)", params![rec.id, if rec.constant { "constant" } else { "variable" }, rec.bpm, rec.locked as i64]).unwrap();
        if rec.stems {
            c.execute("INSERT INTO stem_cache(record, mode, model_version, folder, made_at, rev) VALUES (?1, 'standard', 'm1', 'x', 0, 1)", [rec.id]).unwrap();
        }
        if rec.trellis {
            c.execute("INSERT INTO section(record, owner, section_version, schema_id, payload, modified_at, rev) VALUES (?1, 'trellis', 1, 't/1', '{}', 0, 1)", [rec.id]).unwrap();
        }
    }
    // tags: Mood/Happy, Mood/Dark, Energy/Peak
    c.execute_batch("INSERT INTO tag_group(id, name, exclusive, modified_at, rev) VALUES (1, 'Mood', 1, 0, 1), (2, 'Energy', 0, 0, 1);
        INSERT INTO tag(id, tag_group, name, modified_at, rev) VALUES (1, 1, 'Happy', 0, 1), (2, 1, 'Dark', 0, 1), (3, 2, 'Peak', 0, 1);").unwrap();
    for rec in recs.iter_mut() {
        for (tid, g, t) in [(1, "Mood", "Happy"), (2, "Mood", "Dark"), (3, "Energy", "Peak")] {
            if (rec.id + tid) % 4 == 0 {
                c.execute("INSERT INTO record_tag(record, tag, added_at, rev) VALUES (?1, ?2, 0, 1)", params![rec.id, tid]).unwrap();
                rec.tags.push((g.into(), t.into()));
            }
        }
    }
    // playlists
    let pl = [
        (1, None, "Saturday", "list", None),
        (2, None, "Gigs", "folder", None),
        (3, Some(2), "Friday", "list", None),
        (4, Some(2), "Old", "folder", None),
        (5, Some(4), "2025", "list", None),
        (6, None, "Fast", "smart", Some("bpm:>128")),
        (7, None, "Fast and deep", "smart", Some("crate:Fast genre:deep")),
        (8, None, "Loop A", "smart", Some("crate:\"Loop B\"")),
        (9, None, "Loop B", "smart", Some("title:night OR crate:\"Loop A\"")),
    ];
    let mut refs = HashMap::new();
    for (id, parent, name, kind, rule) in pl {
        c.execute("INSERT INTO playlist(id, uid, parent, name, kind, rule, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 1)", params![id, vec![id as u8], parent, name, kind, rule]).unwrap();
        refs.insert(name.to_lowercase(), PlaylistRef { id, name: name.into(), kind: kind.into(), rule: rule.map(String::from) });
    }
    for rec in recs.iter_mut() {
        for (pid, m) in [(1, 3), (3, 5), (5, 7)] {
            if rec.id % m == 0 {
                c.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, ?2, ?3, 0, 1)", params![pid, rec.id * 10, rec.id]).unwrap();
                rec.lists.push(pid);
            }
        }
    }
    (c, recs, refs)
}

// ---- the reference evaluator (the oracle) -------------------------------------------------

fn lc(s: &str) -> String {
    s.to_lowercase()
}

fn text_of<'a>(r: &'a Rec, f: &str) -> Option<&'a str> {
    match f {
        "title" => Some(&r.title),
        "artist" => Some(&r.artist),
        "album" => Some(&r.album),
        "label" => Some(&r.label),
        "genre" => r.genre.as_deref(),
        "comment" => r.comment.as_deref(),
        "remixer" => r.remixer.as_deref(),
        "file" => Some(&r.path),
        _ => None,
    }
}

fn num_of(r: &Rec, f: &str) -> Option<f64> {
    match f {
        "bpm" => r.bpm,
        "rating" => Some(r.rating as f64),
        "plays" => Some(r.plays as f64),
        "year" => r.year.map(|y| y as f64),
        "duration" => Some(r.secs),
        "cues" => Some(r.cues as f64),
        "added" => Some(r.added as f64),
        "played" => r.played.map(|p| p as f64),
        "key" => r.key.map(|k| k as f64),
        _ => None,
    }
}

fn eval(e: &Expr, r: &Rec, refs: &HashMap<String, PlaylistRef>, stack: &mut Vec<String>) -> bool {
    match e {
        Expr::All(v) => v.iter().all(|x| eval(x, r, refs, stack)),
        Expr::Any(v) => v.iter().any(|x| eval(x, r, refs, stack)),
        Expr::Not(x) => !eval(x, r, refs, stack),
        Expr::Rule(rule) => {
            let f = rule.field;
            let t = text_of(r, f).map(lc);
            let x = num_of(r, f);
            match &rule.op {
                Op::Words(w) | Op::Phrase(w) => [Some(r.title.as_str()), Some(r.artist.as_str()), Some(r.album.as_str()), Some(r.label.as_str()), r.genre.as_deref(), r.comment.as_deref(), r.remixer.as_deref()].iter().flatten().any(|s| lc(s).contains(&lc(w))),
                Op::Contains(v) => t.is_some_and(|s| s.contains(&lc(v))),
                Op::Is(v) => t.is_some_and(|s| s == lc(v)),
                Op::StartsWith(v) => t.is_some_and(|s| s.starts_with(&lc(v))),
                Op::EndsWith(v) => t.is_some_and(|s| s.ends_with(&lc(v))),
                Op::InSet(v) => t.is_some_and(|s| v.iter().any(|x| lc(x) == s)),
                Op::Empty => if text_of(r, f).is_some() || ["genre", "comment", "remixer"].contains(&f) { t.as_deref().unwrap_or("").is_empty() } else { x.is_none() },
                Op::Num(c, v) => x.is_some_and(|x| match c {
                    Cmp::Eq if f == "bpm" || f == "duration" => x >= v.floor() && x < v.floor() + 1.0,
                    Cmp::Eq => x == *v,
                    Cmp::Lt => x < *v,
                    Cmp::Le => x <= *v,
                    Cmp::Gt => x > *v,
                    Cmp::Ge => x >= *v,
                }),
                Op::Range(a, b) => x.is_some_and(|x| x >= *a && x <= *b),
                Op::NumSet(v) => x.is_some_and(|x| v.contains(&x)),
                Op::TempoNear(b) => r.bpm.is_some_and(|x| [1.0, 2.0, 0.5].iter().any(|m| x >= b * m * (1.0 - compile::TEMPO_WINDOW) && x <= b * m * (1.0 + compile::TEMPO_WINDOW))),
                Op::Key(k) => r.key == Some(*k),
                Op::KeyHarmonic(k) => r.key.is_some_and(|x| keys::harmonic(*k).contains(&x)),
                Op::InLast(d) => x.is_some_and(|x| x >= (NOW - (d * DAY as f64) as i64) as f64),
                Op::Before(t0) => x.is_some_and(|x| x < *t0 as f64),
                Op::After(t0) => x.is_some_and(|x| x >= (*t0 + DAY) as f64),
                Op::Yes(b) => {
                    let v = match f {
                        "analyzed" => r.analyzed,
                        "missing" => r.missing,
                        "locked" => r.locked,
                        "constant" => r.constant,
                        "stems" => r.stems,
                        "trellis" => r.trellis,
                        "hotcue" => r.hotcues > 0,
                        _ => false,
                    };
                    v == *b
                }
                Op::HasTag(v) => match v.split_once('/') {
                    Some((g, t)) => r.tags.iter().any(|(a, b)| lc(a) == lc(g) && lc(b) == lc(t)),
                    None => r.tags.iter().any(|(_, b)| lc(b) == lc(v)),
                },
                Op::InPlaylist(name) => {
                    let p = &refs[&lc(name)];
                    match p.kind.as_str() {
                        "list" => r.lists.contains(&p.id),
                        "folder" => {
                            // 2 Gigs = {3, 5}; 4 Old = {5}
                            let under: &[i64] = if p.id == 2 { &[3, 5] } else { &[5] };
                            r.lists.iter().any(|l| under.contains(l))
                        }
                        _ => {
                            let (e, _) = parse(p.rule.as_deref().unwrap()).unwrap();
                            stack.push(p.name.clone());
                            let v = eval(&e, r, refs, stack);
                            stack.pop();
                            v
                        }
                    }
                }
            }
        }
    }
}

fn check(q: &str, c: &Connection, recs: &[Rec], refs: &HashMap<String, PlaylistRef>) -> usize {
    let (e, _) = parse(q).unwrap_or_else(|e| panic!("parse \"{q}\": {e:?}"));
    let look = |n: &str| refs.get(&lc(n)).cloned();
    let sql = compile(&e, &Ctx { now_ms: NOW, playlist: &look }, None).unwrap_or_else(|e| panic!("compile \"{q}\": {e:?}"));
    let got = run(c, &sql).unwrap_or_else(|e| panic!("run \"{q}\": {e}\n{}", sql.cond));
    let want: Vec<i64> = recs.iter().filter(|r| eval(&e, r, refs, &mut vec![])).map(|r| r.id).collect();
    assert_eq!(got, want, "\"{q}\": SQL {} rows, reference {} rows\n{}", got.len(), want.len(), sql.cond);
    // and its canonical text means the same
    let t = to_text(&e);
    let (e2, _) = parse(&t).unwrap_or_else(|er| panic!("canonical \"{t}\" of \"{q}\" does not parse: {er:?}"));
    assert_eq!(e2, e, "canonical text \"{t}\" of \"{q}\"");
    got.len()
}

// ---- tests --------------------------------------------------------------------------------

#[test]
fn every_operator_gives_the_same_rows_as_the_reference() {
    let (c, recs, refs) = library(600);
    let queries = [
        "deep", "night call", "\"deep house\"", "ni", "café", "o'brien", "50%", "a_b", "CAFÉ", "édith", "über", "album:CAFÉ", "title:^édith", "title:=ÉDITH", "album:über,café",
        "artist:kerri", "artist:=Moodymann", "artist:=moodymann", "title:^night", "title:Mix$",
        "genre:\"\"", "-genre:\"\"", "genre:house", "-genre:house", "genre:techno,disco", "comment:vibes",
        "bpm:124", "bpm:120-126", "bpm:>128", "bpm:<=90", "bpm:\"\"", "~bpm:100", "~bpm:174",
        "duration:5:00-7:30", "duration:>400", "rating:5", "rating:4,5", "plays:>=20", "year:1990-1999", "cues:>3",
        "key:8A", "key:Am", "key:1m", "~key:8A", "~key:12B", "key:\"\"",
        "added:30d", "added:2w", "played:6m", "played:\"\"", "added:>2026-01-01", "played:<2026-06-01",
        "analyzed:yes", "analyzed:no", "missing:yes", "locked:yes", "constant:no", "stems:yes", "trellis:yes", "hotcue:no",
        "file:demuja", "tag:Happy", "tag:Mood/Dark", "-tag:Peak", "crate:Saturday", "crate:Gigs", "crate:Old", "crate:Fast", "crate:\"Fast and deep\"",
        "deep OR techno", "genre:house bpm:120-126 OR genre:techno bpm:>130", "(genre:house OR genre:disco) -comment:\"\" rating:>=3",
        "-(genre:house OR missing:yes) ~key:8A", "crate:Saturday -crate:Friday", "((artist:dixon OR artist:koze) (bpm:118-124 OR ~bpm:61))",
    ];
    let mut total = 0;
    for q in queries {
        total += check(q, &c, &recs, &refs);
    }
    assert!(total > 1000, "the queries select real rows: {total}");
}

#[test]
fn random_nested_trees_match_the_reference_and_round_trip() {
    let (c, recs, refs) = library(300);
    let atoms = ["deep", "genre:house", "-genre:\"\"", "bpm:>120", "~bpm:124", "key:8A", "~key:5B", "rating:>=3", "added:90d", "stems:yes", "tag:Happy", "crate:Saturday", "artist:=Dixon", "title:^love", "plays:5-15", "missing:no", "duration:<240"];
    let mut r = Rng(99);
    fn tree(r: &mut Rng, atoms: &[&str], d: usize) -> String {
        if d == 0 || r.n(3) == 0 {
            let a = atoms[r.n(atoms.len())];
            return if r.n(5) == 0 { format!("-{a}") } else { a.to_string() };
        }
        let k = 2 + r.n(3);
        let parts: Vec<String> = (0..k).map(|_| tree(r, atoms, d - 1)).collect();
        let joined = if r.n(2) == 0 { parts.join(" ") } else { parts.join(" OR ") };
        if r.n(6) == 0 { format!("-({joined})") } else { format!("({joined})") }
    }
    for _ in 0..300 {
        let q = tree(&mut r, &atoms, 4);
        check(&q, &c, &recs, &refs);
    }
}

#[test]
fn field_matches_fold_unicode_case_like_word_search() {
    let (c, recs, refs) = library(600);
    // the same songs for a field search whatever the case of é and ü
    let a = check("album:CAFÉ", &c, &recs, &refs);
    let b = check("album:café", &c, &recs, &refs);
    assert!(a > 0 && a == b, "{a} {b}");
    assert_eq!(check("album:ÜBER", &c, &recs, &refs), check("album:über", &c, &recs, &refs));
    assert_eq!(check("CAFÉ", &c, &recs, &refs), check("album:café OR title:café OR label:café OR comment:café OR genre:café OR artist:café OR remixer:café", &c, &recs, &refs));
    // SQLite's own lower() would not have found them: it folds only A-Z
    let plain: i64 = c.query_row("SELECT count(*) FROM record WHERE lower(album) LIKE '%café%'", [], |r| r.get(0)).unwrap();
    let upper: i64 = c.query_row("SELECT count(*) FROM record WHERE lower(album) LIKE lower('%CAFÉ%')", [], |r| r.get(0)).unwrap();
    assert!(upper < plain, "the reason for ulower(): {upper} < {plain}");
}

#[test]
fn values_are_bound_never_pasted() {
    let (c, recs, refs) = library(50);
    // an injection attempt is just text that matches nothing
    let q = "title:\"'); DROP TABLE record; --\"";
    assert_eq!(check(q, &c, &recs, &refs), 0);
    let n: i64 = c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 50, "the table is still there");
    let (e, _) = parse(q).unwrap();
    let look = |n: &str| refs.get(&lc(n)).cloned();
    let sql = compile(&e, &Ctx { now_ms: NOW, playlist: &look }, None).unwrap();
    assert!(!sql.cond.contains("DROP"), "the value is not in the SQL text: {}", sql.cond);
}

#[test]
fn smart_lists_that_name_each_other_in_a_circle_are_refused() {
    let (_, _, refs) = library(10);
    let look = |n: &str| refs.get(&lc(n)).cloned();
    let (e, _) = parse("crate:\"Loop A\"").unwrap();
    match compile(&e, &Ctx { now_ms: NOW, playlist: &look }, None) {
        Err(CompileError::Cycle(chain)) => assert_eq!(chain, vec!["Loop A", "Loop B", "Loop A"]),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("a cycle compiled"),
    }
    // a smart list naming itself, checked from its own name
    let (e, _) = parse("crate:Fast bpm:>100").unwrap();
    assert!(matches!(compile(&e, &Ctx { now_ms: NOW, playlist: &look }, Some("Fast")), Err(CompileError::Cycle(_))));
    let (e, _) = parse("crate:Nowhere").unwrap();
    assert_eq!(compile(&e, &Ctx { now_ms: NOW, playlist: &look }, None).err(), Some(CompileError::NoSuchPlaylist("Nowhere".into())));
}

#[test]
fn the_parser_says_what_is_wrong() {
    for (q, why) in [
        ("title:\"night", "quote"),
        ("key:H", "not a key"),
        ("~title:x", "~ works on"),
        ("bpm:fast", "takes a number"),
        ("added:yesterday", "takes 30d"),
        ("analyzed:maybe", "yes or no"),
        ("(deep", "not closed"),
        ("deep)", "with no ("),
        ("deep OR", "nothing on one side"),
        ("((((((((( deep )))))))))", "nest at most 8"),
        ("title:", "needs a value"),
    ] {
        let e = parse(q).err().unwrap_or_else(|| panic!("\"{q}\" parsed"));
        assert!(e.why.contains(why), "\"{q}\": {}", e.why);
    }
    // eight levels are fine
    assert!(parse("(((((((( deep ))))))))").is_ok());
    // a word with a colon that names no field is a word
    assert_eq!(parse("12:30").unwrap().0, Expr::Rule(Rule { field: "", op: Op::Words("12:30".into()) }));
    assert_eq!(parse("").unwrap().0, Expr::All(vec![]), "empty text: everything");
}

#[test]
fn chips_cover_each_part_of_the_text() {
    let s = "deep house -genre:techno ~bpm:124 key:Am";
    let (_, chips) = parse(s).unwrap();
    let parts: Vec<(&str, &str, bool)> = chips.iter().map(|c| (&s[c.start..c.end], c.label.as_str(), c.negated)).collect();
    assert_eq!(parts, vec![("deep", "deep", false), ("house", "house", false), ("-genre:techno", "genre:techno", true), ("~bpm:124", "~bpm:124", false), ("key:Am", "key:8A", false)]);
}

#[test]
fn harvesta_1_smartlists_map_with_no_loss_except_session_state() {
    let (c, recs, refs) = library(400);
    let rules: &[(&str, &str, &str)] = &[
        ("BPM", "is in range", "120-126"),
        ("Genre", "contains", "house"),
        ("Rating", "is greater than", "2"),
        ("Artist", "does not contain", "dixon"),
        ("Title", "starts with", "love"),
        ("Analyzed status", "yes", ""),
        ("File Availability", "yes", ""),
        ("Import Date", "in the last (days)", "365"),
        ("Last Played Date", "is before", "2026-06-01"),
        ("Time", "is less than", "6:00"),
        ("Play Count", "is", "5"),
        ("Key", "is", "8A"),
        ("Genre", "is not", "Techno"),
        ("Played This Session", "yes", ""),
    ];
    let (e, text, bad) = v1::smartlist(true, rules);
    assert_eq!(bad.len(), 1, "only the session-state rule: {bad:?}");
    assert_eq!(bad[0].why, "session state, not library data");
    let (back, _) = parse(&text).unwrap();
    assert_eq!(back, e, "the stored text means the same");
    // each rule on its own selects what the reference says
    for (f, op, v) in &rules[..13] {
        let one = v1::rule(f, op, v).unwrap();
        check(&to_text(&one), &c, &recs, &refs);
    }
    // the flat any-list
    let (_, any_text, _) = v1::smartlist(false, &rules[..3]);
    check(&any_text, &c, &recs, &refs);
    // every v1 field maps (or says why not)
    let fields = ["Analysis Lock", "Analyzed status", "Artist", "BPM", "Bitrate", "Catalog No.", "Color", "Comment", "Comment2", "Content Type", "File Availability", "File Name", "File Path", "Genre", "Import Date", "Key", "Key Text", "Label", "Last Played Date", "Lyrics", "Media Source", "Mix", "Play Count", "Played This Session", "Producer", "Rating", "Release", "Release Date", "Remixer", "Time", "Title"];
    assert_eq!(fields.len(), 31);
    let unmapped: Vec<&str> = fields.iter().copied().filter(|f| v1::field_of(f).is_none()).collect();
    assert_eq!(unmapped, vec!["Media Source", "Played This Session"]);
}

#[test]
fn speed_on_a_bigger_library() {
    let (c, _, refs) = library(20_000);
    let look = |n: &str| refs.get(&lc(n)).cloned();
    for q in ["deep", "genre:house bpm:120-126", "~bpm:124 ~key:8A rating:>=3", "(genre:house OR genre:disco) -missing:yes added:1y", "crate:\"Fast and deep\" tag:Happy", "title:^love OR artist:=dixon"] {
        let (e, _) = parse(q).unwrap();
        let sql = compile(&e, &Ctx { now_ms: NOW, playlist: &look }, None).unwrap();
        let t = std::time::Instant::now();
        let n = run(&c, &sql).unwrap().len();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        println!("{q}: {n} rows in {ms:.1} ms (20,000 songs)");
        assert!(ms < 500.0);
    }
}
