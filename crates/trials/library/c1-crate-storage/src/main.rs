//! V2-C1 / Crate T1 storage spike: SQLite in WAL mode with a synthetic 100,000-record library.
//! Measures the targets of crate-record.md 1.2, reads while a writer runs (two processes),
//! two writers at once, a killed writer, and reads at the gig app's priority under load.
//!
//! spike <cmd> [args] [--prio idle|below]
//!   gen <db> <n>             make a library of n records
//!   targets <db>             the 1.2 targets, one process, warm
//!   cold <db>                open to a first page (run in a fresh process)
//!   read <db> <secs> <tag>   mixed reads for secs; prints latency percentiles
//!   write <db> <secs> <rows> <gap_ms> <tag>  write batches of rows updates every gap_ms
//!   crashwrite <db>          a long write transaction (to be killed by the caller)
//!   check <db>               integrity check and counts
//!   burn <secs> <threads>    CPU load

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::time::{Duration, Instant};

const WORDS: &[&str] = &[
    "night", "call", "deep", "house", "love", "groove", "city", "light", "dream", "fire", "soul", "dance", "summer",
    "motion", "shadow", "river", "golden", "echo", "velvet", "storm", "midnight", "paradise", "rhythm", "fever", "ocean",
    "signal", "pulse", "neon", "silver", "voices", "heart", "machine", "desert", "garden", "spirit", "zero", "cosmic",
    "hypnotic", "tribal", "electric", "afterglow", "horizon", "tension", "release", "gravity", "orbit", "sunrise",
    "warehouse", "basement", "freedom",
];
const ARTISTS: &[&str] = &[
    "Demuja", "Kerri Chandler", "Solomun", "Dixon", "Ame", "Mano Le Tough", "Peggy Gou", "Folamour", "Moodymann",
    "Floating Points", "Ben UFO", "Palms Trax", "DJ Koze", "Jayda G", "Honey Dijon", "Ross From Friends",
];
const GENRES: &[&str] = &["Deep House", "House", "Techno", "Disco", "Minimal", "Electro", "Breaks", "Afro House", "Downtempo"];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn word(&mut self) -> &'static str {
        WORDS[self.below(WORDS.len())]
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn SetPriorityClass(h: isize, class: u32) -> i32;
}
const IDLE_PRIORITY_CLASS: u32 = 0x40;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;

fn set_prio(p: &str) {
    let c = match p {
        "idle" => IDLE_PRIORITY_CLASS,
        _ => BELOW_NORMAL_PRIORITY_CLASS,
    };
    unsafe {
        SetPriorityClass(GetCurrentProcess(), c);
    }
}

fn open(db: &str, write: bool) -> Connection {
    let flags = if write { OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE } else { OpenFlags::SQLITE_OPEN_READ_ONLY };
    let c = Connection::open_with_flags(db, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX).unwrap();
    c.busy_timeout(Duration::from_millis(5000)).unwrap();
    if write {
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
    }
    c.pragma_update(None, "synchronous", "NORMAL").unwrap();
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    let ck: i64 = std::env::var("SPIKE_CKPT").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
    c.pragma_update(None, "wal_autocheckpoint", ck).unwrap();
    let jsl: i64 = std::env::var("SPIKE_JSL").ok().and_then(|v| v.parse().ok()).unwrap_or(64 << 20);
    c.pragma_update(None, "journal_size_limit", jsl).unwrap();
    if let Ok(m) = std::env::var("SPIKE_MMAP") {
        c.pragma_update(None, "mmap_size", m.parse::<i64>().unwrap()).unwrap();
    }
    c.pragma_update(None, "cache_size", -65536).unwrap(); // 64 MB
    c.pragma_update(None, "mmap_size", 268435456i64).unwrap();
    c
}

const SCHEMA: &str = r#"
PRAGMA application_id = 1129469001;
PRAGMA user_version = 1;
CREATE TABLE record (
  id INTEGER PRIMARY KEY,
  uid BLOB NOT NULL UNIQUE,
  shelf TEXT NOT NULL, storage TEXT NOT NULL, state TEXT NOT NULL,
  quick_id BLOB, audio_hash BLOB,
  format TEXT, duration_frames INTEGER, sample_rate INTEGER, channels INTEGER, bitrate_kbps INTEGER, file_size INTEGER,
  title TEXT, artist TEXT, album TEXT, label TEXT, genre TEXT, remixer TEXT, comment TEXT, year INTEGER,
  rating INTEGER, colour INTEGER, edited_fields TEXT,
  bpm REAL, key_index INTEGER, loudness_lufs REAL, gain_db REAL, analyzed INTEGER,
  tags_read TEXT,
  play_count INTEGER DEFAULT 0, last_played INTEGER,
  created_at INTEGER, modified_at INTEGER, rev INTEGER
);
CREATE TABLE record_path (record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE, path TEXT NOT NULL, volume TEXT, stat_key TEXT, rev INTEGER, modified_at INTEGER);
CREATE INDEX record_path_record ON record_path(record);
CREATE UNIQUE INDEX record_path_path ON record_path(path);
CREATE TABLE cue (id INTEGER PRIMARY KEY, record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE, slot INTEGER, kind TEXT, start_frame INTEGER, end_frame INTEGER, name TEXT, colour INTEGER, rev INTEGER, modified_at INTEGER);
CREATE INDEX cue_record ON cue(record);
CREATE TABLE analysis (record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE, kind TEXT NOT NULL, algorithm TEXT, params TEXT, source TEXT, result TEXT, edited INTEGER, locked INTEGER, made_at INTEGER, rev INTEGER, PRIMARY KEY(record, kind)) WITHOUT ROWID;
CREATE TABLE section (record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE, owner TEXT NOT NULL, version INTEGER, data TEXT, rev INTEGER, modified_at INTEGER, PRIMARY KEY(record, owner)) WITHOUT ROWID;
CREATE INDEX record_title ON record(title COLLATE NOCASE, id);
CREATE INDEX record_artist ON record(artist COLLATE NOCASE, title COLLATE NOCASE, id);
CREATE INDEX record_bpm ON record(bpm, id);
CREATE INDEX record_key ON record(key_index, id);
CREATE INDEX record_genre ON record(genre, id);
CREATE INDEX record_rating ON record(rating, id);
CREATE INDEX record_modified ON record(modified_at, id);
CREATE INDEX record_rev ON record(rev);
CREATE VIRTUAL TABLE record_fts USING fts5(title, artist, album, label, genre, comment, content='record', content_rowid='id', tokenize='trigram');
CREATE TRIGGER record_ai AFTER INSERT ON record BEGIN
  INSERT INTO record_fts(rowid, title, artist, album, label, genre, comment) VALUES (new.id, new.title, new.artist, new.album, new.label, new.genre, new.comment);
END;
CREATE TRIGGER record_ad AFTER DELETE ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, title, artist, album, label, genre, comment) VALUES ('delete', old.id, old.title, old.artist, old.album, old.label, old.genre, old.comment);
END;
CREATE TRIGGER record_au AFTER UPDATE OF title, artist, album, label, genre, comment ON record BEGIN
  INSERT INTO record_fts(record_fts, rowid, title, artist, album, label, genre, comment) VALUES ('delete', old.id, old.title, old.artist, old.album, old.label, old.genre, old.comment);
  INSERT INTO record_fts(rowid, title, artist, album, label, genre, comment) VALUES (new.id, new.title, new.artist, new.album, new.label, new.genre, new.comment);
END;
CREATE TABLE meta (k TEXT PRIMARY KEY, v TEXT);
"#;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn gen(db: &str, n: usize) {
    let _ = std::fs::remove_file(db);
    let _ = std::fs::remove_file(format!("{db}-wal"));
    let _ = std::fs::remove_file(format!("{db}-shm"));
    let mut c = open(db, true);
    c.execute_batch(SCHEMA).unwrap();
    let mut r = Rng(0x9e3779b97f4a7c15);
    let t0 = Instant::now();
    let batch = 1000;
    let mut batch_ms: Vec<f64> = Vec::new();
    let mut id = 0usize;
    while id < n {
        let tb = Instant::now();
        let tx = c.transaction().unwrap();
        {
            let mut ins = tx.prepare_cached("INSERT INTO record (id, uid, shelf, storage, state, quick_id, audio_hash, format, duration_frames, sample_rate, channels, bitrate_kbps, file_size, title, artist, album, label, genre, remixer, comment, year, rating, colour, edited_fields, bpm, key_index, loudness_lufs, gain_db, analyzed, tags_read, created_at, modified_at, rev) VALUES (?1,?2,'tracks','file','ok',?3,?4,'mp3',?5,44100,2,320,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,0,'[]',?16,?17,?18,?19,1,?20,?21,?21,?1)").unwrap();
            let mut path = tx.prepare_cached("INSERT INTO record_path (record, path, volume, stat_key, rev, modified_at) VALUES (?1, ?2, 'C:', ?3, ?1, ?4)").unwrap();
            let mut cue = tx.prepare_cached("INSERT INTO cue (record, slot, kind, start_frame, end_frame, name, colour, rev, modified_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?1,?8)").unwrap();
            let mut an = tx.prepare_cached("INSERT INTO analysis (record, kind, algorithm, params, source, result, edited, locked, made_at, rev) VALUES (?1,?2,'hv2-0.1','{}','computed',?3,0,0,?4,?1)").unwrap();
            let mut sec = tx.prepare_cached("INSERT INTO section (record, owner, version, data, rev, modified_at) VALUES (?1,'trellis',1,?2,?1,?3)").unwrap();
            for _ in 0..batch.min(n - id) {
                id += 1;
                let i = id as i64;
                let mut uid = [0u8; 16];
                uid[..8].copy_from_slice(&r.next().to_le_bytes());
                uid[8..].copy_from_slice(&r.next().to_le_bytes());
                let qh: Vec<u8> = (0..4).flat_map(|_| r.next().to_le_bytes()).collect();
                let ah: Vec<u8> = (0..4).flat_map(|_| r.next().to_le_bytes()).collect();
                let title = format!("{} {} {}", cap(r.word()), r.word(), if r.below(4) == 0 { "(Extended Mix)" } else { "" }).trim().to_string();
                let artist = ARTISTS[r.below(ARTISTS.len())];
                let album = format!("{} {}", cap(r.word()), cap(r.word()));
                let label = format!("{} Records", cap(r.word()));
                let genre = GENRES[r.below(GENRES.len())];
                let remixer = if r.below(3) == 0 { ARTISTS[r.below(ARTISTS.len())] } else { "" };
                let comment = if r.below(2) == 0 { format!("{} {} vibes", r.word(), r.word()) } else { String::new() };
                let frames = 44100 * (180 + r.below(300)) as i64;
                let bpm = 90.0 + r.below(8000) as f64 / 100.0;
                let tags = format!("{{\"id3v2.4\":{{\"TIT2\":\"{title}\",\"TPE1\":\"{artist}\",\"TALB\":\"{album}\",\"TCON\":\"{genre}\",\"TBPM\":\"{:.0}\",\"COMM\":\"{comment}\"}}}}", bpm);
                let t = now_ms() - r.below(1_000_000_000) as i64;
                ins.execute(params![i, &uid[..], qh, ah, frames, frames / 10, title, artist, album, label, genre, remixer, comment, 1990 + r.below(36) as i64, r.below(6) as i64, bpm, r.below(24) as i64, -14.0 + r.below(800) as f64 / 100.0, r.below(600) as f64 / 100.0 - 3.0, tags, t]).unwrap();
                path.execute(params![i, format!("C:\\Users\\dj\\Music\\{}\\{} - {} {}.mp3", genre, artist, title, i), format!("{}:{}", frames / 10, t), t]).unwrap();
                for s in 0..8 {
                    let st = r.below(frames as usize) as i64;
                    cue.execute(params![i, s, if s == 0 { "load" } else { "hotcue" }, st, if s == 7 { st + 44100 * 8 } else { -1 }, format!("Cue {}", s + 1), r.below(16) as i64, t]).unwrap();
                }
                an.execute(params![i, "tempo", format!("{{\"bpm\":{bpm},\"conf\":0.9}}"), t]).unwrap();
                an.execute(params![i, "key", format!("{{\"key\":{},\"conf\":0.8}}", r.below(24)), t]).unwrap();
                an.execute(params![i, "loudness", "{\"lufs\":-9.1,\"peak\":-0.3,\"gain\":-1.2}", t]).unwrap();
                sec.execute(params![i, format!("{{\"takes\":[{{\"at\":{t},\"fx\":[1,2],\"notes\":\"{}\"}}]}}", r.word()), t]).unwrap();
            }
        }
        tx.commit().unwrap();
        batch_ms.push(tb.elapsed().as_secs_f64() * 1e3);
    }
    let secs = t0.elapsed().as_secs_f64();
    let tc = Instant::now();
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); ANALYZE;").unwrap();
    let ck = tc.elapsed().as_secs_f64();
    drop(c);
    let size = std::fs::metadata(db).map(|m| m.len()).unwrap_or(0);
    batch_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("gen n={n} secs={secs:.2} rate={:.0}/s batch1000_ms p50={:.1} p99={:.1} max={:.1} checkpoint+analyze_s={ck:.2} db_MB={:.1}", n as f64 / secs, pct(&batch_ms, 50.0), pct(&batch_ms, 99.0), batch_ms.last().unwrap(), size as f64 / 1e6);
}

fn cap(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((p / 100.0) * (v.len() - 1) as f64).round() as usize;
    v[i.min(v.len() - 1)]
}

fn stats(name: &str, mut v: Vec<f64>) -> String {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    format!("{name}: n={} p50={:.3} p95={:.3} p99={:.3} max={:.3} ms", v.len(), pct(&v, 50.0), pct(&v, 95.0), pct(&v, 99.0), v.last().copied().unwrap_or(0.0))
}

const SORTS: &[(&str, &str)] = &[
    ("title", "title COLLATE NOCASE, id"),
    ("artist", "artist COLLATE NOCASE, title COLLATE NOCASE, id"),
    ("bpm", "bpm, id"),
    ("key", "key_index, id"),
    ("genre", "genre, id"),
    ("rating", "rating, id"),
    ("modified", "modified_at, id"),
];
const ROWS: &str = "id, title, artist, album, genre, bpm, key_index, rating, duration_frames, comment";

fn page_offset(c: &Connection, order: &str, off: i64) -> usize {
    let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record ORDER BY {order} LIMIT 50 OFFSET ?1")).unwrap();
    let rows = s.query_map([off], |r| r.get::<_, i64>(0)).unwrap();
    rows.count()
}

/// Keyset page: the 50 rows after a title (what a list scrolled with a cursor does).
fn page_keyset_title(c: &Connection, after: &str) -> usize {
    let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE title COLLATE NOCASE > ?1 ORDER BY title COLLATE NOCASE, id LIMIT 50")).unwrap();
    s.query_map([after], |r| r.get::<_, i64>(0)).unwrap().count()
}

fn search(c: &Connection, q: &str) -> usize {
    if q.chars().count() >= 3 {
        let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE id IN (SELECT rowid FROM record_fts WHERE record_fts MATCH ?1 LIMIT 500) ORDER BY title COLLATE NOCASE LIMIT 50")).unwrap();
        let fq = format!("\"{}\"", q.replace('"', "\"\""));
        s.query_map([fq], |r| r.get::<_, i64>(0)).unwrap().count()
    } else {
        // trigram needs 3 characters: 1-2 characters fall back to a prefix/contains scan
        let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE title LIKE ?1 OR artist LIKE ?1 ORDER BY title COLLATE NOCASE LIMIT 50")).unwrap();
        s.query_map([format!("%{q}%")], |r| r.get::<_, i64>(0)).unwrap().count()
    }
}

/// Search: every match sorted by title, first 50 (the exact result order).
fn search_full(c: &Connection, q: &str) -> usize {
    let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE id IN (SELECT rowid FROM record_fts WHERE record_fts MATCH ?1) ORDER BY title COLLATE NOCASE, id LIMIT 50")).unwrap();
    s.query_map([format!("\"{q}\"")], |r| r.get::<_, i64>(0)).unwrap().count()
}

/// 1-2 characters: a title or artist prefix through the indexes (no table scan).
fn search_prefix(c: &Connection, q: &str) -> usize {
    // an index range (the LIKE prefix optimisation needs NOCASE on the column itself)
    let hi = format!("{q}\u{10ffff}");
    let mut s = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE title COLLATE NOCASE >= ?1 AND title COLLATE NOCASE < ?2 ORDER BY title COLLATE NOCASE, id LIMIT 50")).unwrap();
    let n = s.query_map([q, hi.as_str()], |r| r.get::<_, i64>(0)).unwrap().count();
    let mut a = c.prepare_cached(&format!("SELECT {ROWS} FROM record WHERE artist COLLATE NOCASE >= ?1 AND artist COLLATE NOCASE < ?2 ORDER BY artist COLLATE NOCASE, title COLLATE NOCASE, id LIMIT 50")).unwrap();
    n + a.query_map([q, hi.as_str()], |r| r.get::<_, i64>(0)).unwrap().count()
}

/// Search counting every match (the "N results" line), FTS only.
fn search_count(c: &Connection, q: &str) -> i64 {
    let mut s = c.prepare_cached("SELECT count(*) FROM record_fts WHERE record_fts MATCH ?1").unwrap();
    s.query_row([format!("\"{q}\"")], |r| r.get(0)).unwrap()
}

/// One record's whole data for a deck.
fn load_record(c: &Connection, id: i64) -> usize {
    let mut n = 0;
    let mut a = c.prepare_cached("SELECT * FROM record WHERE id = ?1").unwrap();
    n += a.query_map([id], |r| r.get::<_, i64>(0)).unwrap().count();
    let mut b = c.prepare_cached("SELECT path FROM record_path WHERE record = ?1").unwrap();
    n += b.query_map([id], |r| r.get::<_, String>(0)).unwrap().count();
    let mut d = c.prepare_cached("SELECT slot, kind, start_frame, end_frame, name, colour FROM cue WHERE record = ?1 ORDER BY slot").unwrap();
    n += d.query_map([id], |r| r.get::<_, i64>(0)).unwrap().count();
    let mut e = c.prepare_cached("SELECT kind, result FROM analysis WHERE record = ?1").unwrap();
    n += e.query_map([id], |r| r.get::<_, String>(0)).unwrap().count();
    let mut f = c.prepare_cached("SELECT owner, data FROM section WHERE record = ?1").unwrap();
    n += f.query_map([id], |r| r.get::<_, String>(0)).unwrap().count();
    n
}

fn count(c: &Connection) -> i64 {
    c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap()
}

fn typed(r: &mut Rng) -> Vec<String> {
    // what a user types: a word, one character at a time
    let w = match r.below(3) {
        0 => r.word().to_string(),
        1 => ARTISTS[r.below(ARTISTS.len())].to_lowercase(),
        _ => GENRES[r.below(GENRES.len())].to_lowercase(),
    };
    (1..=w.chars().count().min(8)).map(|k| w.chars().take(k).collect()).collect()
}

fn targets(db: &str) {
    let c = open(db, false);
    let n = count(&c);
    let mut r = Rng(42);
    // warm the cache once
    let _ = page_offset(&c, SORTS[0].1, 0);
    for (name, order) in SORTS {
        let mut first = Vec::new();
        let mut deep = Vec::new();
        for _ in 0..200 {
            let t = Instant::now();
            page_offset(&c, order, 0);
            first.push(t.elapsed().as_secs_f64() * 1e3);
            let off = r.below(n as usize - 50) as i64;
            let t = Instant::now();
            page_offset(&c, order, off);
            deep.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!("{}", stats(&format!("page50 sort={name} first"), first));
        println!("{}", stats(&format!("page50 sort={name} offset-random"), deep));
    }
    let mut ks = Vec::new();
    for _ in 0..500 {
        let after = format!("{} ", cap(r.word()));
        let t = Instant::now();
        page_keyset_title(&c, &after);
        ks.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("{}", stats("page50 sort=title keyset", ks));
    let (mut s12, mut s3p, mut cnt) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..300 {
        for q in typed(&mut r) {
            let t = Instant::now();
            search(&c, &q);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            if q.chars().count() < 3 { s12.push(ms) } else { s3p.push(ms) }
            if q.chars().count() >= 3 {
                let t = Instant::now();
                search_count(&c, &q);
                cnt.push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
    }
    println!("{}", stats("search 1-2 chars (LIKE contains, table scan)", s12));
    let (mut pf, mut full) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        for q in typed(&mut r) {
            let t = Instant::now();
            if q.chars().count() < 3 {
                search_prefix(&c, &q);
                pf.push(t.elapsed().as_secs_f64() * 1e3);
            } else {
                search_full(&c, &q);
                full.push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
    }
    println!("{}", stats("search 1-2 chars (prefix through title and artist indexes)", pf));
    println!("{}", stats("search 3+ chars (FTS5 trigram, ALL matches sorted by title, 50)", full));
    println!("{}", stats("search 3+ chars (FTS5 trigram, 50 rows by title)", s3p));
    println!("{}", stats("search 3+ chars count(*) of all matches", cnt));
    let mut lr = Vec::new();
    for _ in 0..2000 {
        let id = 1 + r.below(n as usize) as i64;
        let t = Instant::now();
        load_record(&c, id);
        lr.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("{}", stats("load one record (record, path, 8 cues, 3 analysis, section)", lr));
}

fn cold(db: &str) {
    let t = Instant::now();
    let c = open(db, false);
    let to = t.elapsed().as_secs_f64() * 1e3;
    let n = count(&c);
    let tc = t.elapsed().as_secs_f64() * 1e3;
    page_offset(&c, SORTS[0].1, 0);
    let tp = t.elapsed().as_secs_f64() * 1e3;
    println!("cold open_ms={to:.2} count_ms={tc:.2} first_page_ms={tp:.2} records={n}");
}

fn read(db: &str, secs: f64, tag: &str) {
    let c = open(db, false);
    let n = count(&c) as usize;
    let mut r = Rng(7 + std::process::id() as u64);
    let start = Instant::now();
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let (mut pg, mut se, mut lr) = (Vec::new(), Vec::new(), Vec::new());
    while Instant::now() < end {
        let (name, order) = SORTS[r.below(SORTS.len())];
        let _ = name;
        let t = Instant::now();
        page_offset(&c, order, 0);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        if ms > 50.0 {
            eprintln!("[{tag}] slow page {ms:.0} ms at {:.1} s", start.elapsed().as_secs_f64());
        }
        pg.push(ms);
        for q in typed(&mut r).into_iter().filter(|q| q.chars().count() >= 3) {
            let t = Instant::now();
            search(&c, &q);
            se.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let t = Instant::now();
        load_record(&c, 1 + r.below(n) as i64);
        lr.push(t.elapsed().as_secs_f64() * 1e3);
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("[{tag}] {}", stats("read page50 first", pg));
    println!("[{tag}] {}", stats("read search 3+", se));
    println!("[{tag}] {}", stats("read load record", lr));
}

fn write(db: &str, secs: f64, rows: usize, gap_ms: u64, tag: &str) {
    let mut c = open(db, true);
    let n = count(&c) as usize;
    let mut r = Rng(99 + std::process::id() as u64);
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let (mut work, mut wait, mut commit) = (Vec::new(), Vec::new(), Vec::new());
    let mut batches = 0;
    let mut busy = 0;
    let mut rev: i64 = c.query_row("SELECT max(rev) FROM record", [], |x| x.get(0)).unwrap();
    while Instant::now() < end {
        let t0 = Instant::now();
        // BEGIN IMMEDIATE: take the write lock up front (waits up to busy_timeout)
        let tx = match c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate) {
            Ok(t) => t,
            Err(_) => {
                busy += 1;
                continue;
            }
        };
        let got = t0.elapsed().as_secs_f64() * 1e3;
        {
            let mut up = tx.prepare_cached("UPDATE record SET rating = ?2, comment = ?3, modified_at = ?4, rev = ?5 WHERE id = ?1").unwrap();
            let mut cu = tx.prepare_cached("UPDATE cue SET start_frame = ?2, rev = ?3 WHERE record = ?1 AND slot = 1").unwrap();
            let mut an = tx.prepare_cached("INSERT OR REPLACE INTO analysis (record, kind, algorithm, params, source, result, edited, locked, made_at, rev) VALUES (?1,'energy','hv2-0.1','{}','computed',?2,0,0,?3,?4)").unwrap();
            for _ in 0..rows {
                rev += 1;
                let id = 1 + r.below(n) as i64;
                if std::env::var("SPIKE_NOFTS").is_ok() {
                    tx.execute("UPDATE record SET rating = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1", params![id, r.below(6) as i64, now_ms(), rev]).unwrap();
                } else {
                    up.execute(params![id, r.below(6) as i64, format!("{} {} edit", r.word(), r.word()), now_ms(), rev]).unwrap();
                }
                cu.execute(params![id, r.below(10_000_000) as i64, rev]).unwrap();
                an.execute(params![id, format!("{{\"energy\":[{},{},{}]}}", r.below(9), r.below(9), r.below(9)), now_ms(), rev]).unwrap();
            }
        }
        let tc = Instant::now();
        tx.commit().unwrap();
        let cms = tc.elapsed().as_secs_f64() * 1e3;
        if cms > 50.0 {
            eprintln!("[{tag}] slow commit {cms:.0} ms at {:.1} s", (Instant::now() + Duration::from_secs_f64(secs) - end).as_secs_f64());
        }
        commit.push(cms);
        batches += 1;
        wait.push(got);
        work.push(t0.elapsed().as_secs_f64() * 1e3 - got);
        std::thread::sleep(Duration::from_millis(gap_ms));
    }
    let wal = std::fs::metadata(format!("{db}-wal")).map(|m| m.len()).unwrap_or(0);
    println!("[{tag}] write batches={batches} rows_each={rows} busy_failures={busy} wal_MB_end={:.1}", wal as f64 / 1e6);
    println!("[{tag}] {}", stats("write lock wait", wait));
    println!("[{tag}] {}", stats("write batch work", work));
    println!("[{tag}] {}", stats("write commit (incl. auto checkpoint)", commit));
}

fn crashwrite(db: &str) {
    let mut c = open(db, true);
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).unwrap();
    println!("in transaction");
    let mut i: i64 = 0;
    loop {
        i += 1;
        tx.execute("UPDATE record SET comment = 'half written' WHERE id = ?1", [1 + i % 100_000]).unwrap();
        if i % 20_000 == 0 {
            println!("updated {i}");
        }
    }
}

fn check(db: &str) {
    let t = Instant::now();
    let c = open(db, true);
    let open_ms = t.elapsed().as_secs_f64() * 1e3;
    let ic: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0)).unwrap();
    let qc_ms = t.elapsed().as_secs_f64() * 1e3 - open_ms;
    let half: i64 = c.query_row("SELECT count(*) FROM record WHERE comment = 'half written'", [], |r| r.get(0)).unwrap();
    let fts: Option<String> = c.query_row("INSERT INTO record_fts(record_fts, rank) VALUES ('integrity-check', 1)", [], |_| Ok(String::new())).optional().unwrap_or(None);
    let _ = fts;
    println!("check open_ms={open_ms:.1} quick_check={ic} quick_check_ms={qc_ms:.0} records={} half_written_rows={half}", count(&c));
}

/// A checkpointer of its own: PASSIVE every `every_ms` (never waits for readers or the writer).
fn ckpt(db: &str, secs: f64, every_ms: u64, tag: &str) {
    let c = open(db, true);
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut t_ms = Vec::new();
    let mut maxwal = 0u64;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(every_ms));
        maxwal = maxwal.max(std::fs::metadata(format!("{db}-wal")).map(|m| m.len()).unwrap_or(0));
        let t = Instant::now();
        let _: (i64, i64, i64) = c.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        t_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("[{tag}] checkpointer every {every_ms} ms, wal file max {:.1} MB", maxwal as f64 / 1e6);
    println!("[{tag}] {}", stats("passive checkpoint", t_ms));
}

fn burn(secs: f64, threads: usize) {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let hs: Vec<_> = (0..threads)
        .map(|k| {
            std::thread::spawn(move || {
                let mut x = k as u64 + 1;
                while Instant::now() < end {
                    for _ in 0..100_000 {
                        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    }
                }
                x
            })
        })
        .collect();
    let s: u64 = hs.into_iter().map(|h| h.join().unwrap()).fold(0, |a, b| a ^ b);
    println!("burn done {s}");
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let mut prio = "below".to_string();
    if let Some(i) = a.iter().position(|x| x == "--prio") {
        prio = a[i + 1].clone();
        a.drain(i..i + 2);
    }
    set_prio(&prio);
    let f = |i: usize| a[i].clone();
    match a[0].as_str() {
        "gen" => gen(&f(1), f(2).parse().unwrap()),
        "targets" => targets(&f(1)),
        "cold" => cold(&f(1)),
        "read" => read(&f(1), f(2).parse().unwrap(), &f(3)),
        "write" => write(&f(1), f(2).parse().unwrap(), f(3).parse().unwrap(), f(4).parse().unwrap(), &f(5)),
        "crashwrite" => crashwrite(&f(1)),
        "check" => check(&f(1)),
        "reset" => {
            let c = open(&f(1), true);
            c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
            println!("reset: wal {} bytes", std::fs::metadata(format!("{}-wal", f(1))).map(|m| m.len()).unwrap_or(0));
        }
        "ckpt" => ckpt(&f(1), f(2).parse().unwrap(), f(3).parse().unwrap(), &f(4)),
        "burn" => burn(f(1).parse().unwrap(), f(2).parse().unwrap()),
        x => panic!("unknown command {x}"),
    }
}
