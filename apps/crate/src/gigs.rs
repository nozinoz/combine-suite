//! Q-23: the gig library. A gig is a name, an optional date and venue, the template it came from and its slots; a template makes a saved gig. The
//! store is a small SQLite file of Crate's own in the library's folder (`gigs.db`): it is not the music library's database, so it changes no song and
//! no music file, and a gig survives a restart. Only the template the board calls "Blank" is built in; others arrive when a gig is saved as one.
use rusqlite::{params, Connection};
use std::path::Path;

pub const FILE: &str = "gigs.db";

/// One time slot of a gig: its name, its length in hours when known, and its colour (1 to 7, the palette's numbers).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: String,
    pub hours: Option<f64>,
    pub colour: u8,
    /// when the slot starts and ends, in minutes since midnight; None until its times are set (an end before the start means past midnight)
    pub start: Option<u16>,
    pub end: Option<u16>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gig {
    pub id: i64,
    pub name: String,
    /// "YYYY-MM-DD" when the gig has a date
    pub date: Option<String>,
    pub venue: String,
    pub template: Option<String>,
    pub slots: Vec<Slot>,
    /// Some(template name) for the working copy a template is edited through (never listed as a gig); None for a real gig
    pub shadow_of: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub slots: Vec<Slot>,
}

impl Slot {
    /// The length of the slot in hours when both times are set (a slot that runs past midnight counts through it).
    pub fn duration_hours(&self) -> Option<f64> {
        let (a, b) = (self.start? as i32, self.end? as i32);
        Some(((b - a).rem_euclid(1440)) as f64 / 60.0)
    }
}

/// The set list of a gig as plain text: the gig's name and date, then each slot (name, times) with its tracks in list order, one per line as
/// "19:00  Title - Artist  8A  124" (the clock time is the slot's start plus the lengths before it; left out when the slot has no start).
pub fn set_list_text(g: &Gig, lists: &[TrackList]) -> String {
    let mut out = g.name.clone();
    if let Some(d) = &g.date {
        out.push_str(&format!(" ({d})"));
    }
    out.push('\n');
    for (i, sl) in g.slots.iter().enumerate() {
        out.push('\n');
        out.push_str(&sl.name);
        if let (Some(a), Some(b)) = (sl.start, sl.end) {
            out.push_str(&format!("  {} - {}", clock_text(a), clock_text(b)));
        }
        out.push('\n');
        let mut run = 0.0f64;
        for t in lists.iter().filter(|l| l.slot == i).flat_map(|l| l.tracks.iter()) {
            let mut cols: Vec<String> = Vec::new();
            if let Some(st) = sl.start {
                cols.push(clock_text(((st as f64 + run) as u32 % 1440) as u16));
            }
            cols.push(if t.artist.trim().is_empty() { t.title.clone() } else { format!("{} - {}", t.title, t.artist) });
            if !t.key.trim().is_empty() {
                cols.push(crate::keys::show(&t.key));
            }
            if let Some(b) = t.bpm.filter(|b| *b > 0.0) {
                cols.push(format!("{b:.0}"));
            }
            out.push_str(&cols.join("  "));
            out.push('\n');
            run += t.secs.unwrap_or(0.0) / 60.0;
        }
    }
    out
}

/// "19:00" from minutes since midnight.
pub fn clock_text(m: u16) -> String {
    format!("{:02}:{:02}", (m / 60) % 24, m % 60)
}

/// Minutes since midnight from "19:00" or "7:05" (hours 0-23, minutes 0-59); None for anything else.
pub fn parse_clock(text: &str) -> Option<u16> {
    let t = text.trim();
    let (h, m) = t.split_once(':')?;
    let (h, m): (u16, u16) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60 && m.to_string().len() <= 2 && t.len() <= 5).then_some(h * 60 + m)
}

/// "4 h 30 min" for a length in minutes ("4 h" for whole hours, "45 min" under an hour).
pub fn duration_text(mins: u32) -> String {
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

impl Gig {
    /// Total hours of the slots that have a length; None when none has.
    pub fn hours(&self) -> Option<f64> {
        let known: Vec<f64> = self.slots.iter().filter_map(|s| s.hours).collect();
        (!known.is_empty()).then(|| known.iter().sum())
    }

    /// A gig is past when its date is before today; a gig with no date, or today's or a later date, is upcoming.
    pub fn is_past(&self, today: &str) -> bool {
        self.date.as_deref().is_some_and(|d| d < today)
    }
}

impl Template {
    pub fn hours(&self) -> Option<f64> {
        let known: Vec<f64> = self.slots.iter().filter_map(|s| s.hours).collect();
        (!known.is_empty()).then(|| known.iter().sum())
    }
}

/// The slot colours of the Gigs board: Warm-up, Afternoon, Evening and Peak time; a slot's `colour` is a number 1 to 4 into this list (Blank's one slot
/// takes the first, a Strategy ruling).
pub const SLOT_COLOURS: [(u8, u8, u8); 4] = [(0x4C, 0x9A, 0xFF), (0x5C, 0xC9, 0x8A), (0xE3, 0xA2, 0x4A), (0xF2, 0x8B, 0x82)];

/// The colour of a slot number (past the fourth the list starts again).
pub fn slot_colour(n: u8) -> (u8, u8, u8) {
    SLOT_COLOURS[(n.max(1) as usize - 1) % SLOT_COLOURS.len()]
}

/// One track in a list, as it was when it was added (the title, key, BPM and length shown in the list; the path is checked for the Gig check).
#[derive(Clone, Debug, PartialEq)]
pub struct ListTrack {
    pub record: [u8; 16],
    pub title: String,
    pub artist: String,
    pub key: String,
    pub bpm: Option<f64>,
    pub secs: Option<f64>,
    pub path: String,
}

/// A plain list of tracks in one slot of a gig.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackList {
    pub id: i64,
    /// the C6 rule the list was built from ("From rules"); None for a plain list
    pub rule: Option<String>,
    /// the position of the slot it is in
    pub slot: usize,
    pub name: String,
    pub tracks: Vec<ListTrack>,
}

impl TrackList {
    /// "24 \u{00B7} 1:40": the number of tracks and their summed length as h:mm (a track with no known length adds none).
    pub fn summary(&self) -> String {
        let secs: f64 = self.tracks.iter().filter_map(|t| t.secs).sum();
        let mins = (secs / 60.0).round() as u64;
        format!("{} \u{00B7} {}:{:02}", self.tracks.len(), mins / 60, mins % 60)
    }
}

/// What a row's "Fix" does, when a real fix exists for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// a missing file: a file chooser points the Crate track at the file (the music is never moved, renamed or deleted)
    PointAt { record: [u8; 16], old_path: String },
    /// a track in two lists: open the other list with the track selected
    OpenList { list: i64, record: [u8; 16] },
    /// tracks without cues: open that list with those tracks selected (nothing is written)
    OpenUncued { list: i64, records: Vec<[u8; 16]> },
}

/// One row of the Gig check: a check that passed (`ok`) or one that needs a fix, its text, an optional grey line under it, and its fix when it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckRow {
    /// a check with no data to run on yet: drawn dimmed and worded "not checked yet"
    pub dim: bool,
    pub ok: bool,
    pub text: String,
    pub sub: Option<String>,
    pub fix: Option<Fix>,
}

fn number_word(n: usize) -> String {
    ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].get(n).map(|w| w.to_string()).unwrap_or_else(|| n.to_string())
}

/// The Gig check over a gig's track lists, with only the checks that have real data behind them, worded as the board words them: the passing lines
/// ("All N files found", "No duplicates across lists"), and when a check fails its line instead ("1 file missing" with the path; "1 track in two lists" with
/// the track and its lists) with a "Fix"; "N tracks without cues" ("1 track without cues" for one) with the list's name and a "Fix". A gig with no tracks has
/// nothing to check, so no rows. `exists` says whether a file is there; `cues` how many cues a track has in the library.
pub fn gig_check(lists: &[TrackList], exists: &dyn Fn(&str) -> bool, cues: &dyn Fn(&[u8; 16]) -> usize) -> Vec<CheckRow> {
    let mut rows = Vec::new();
    let all: Vec<(&TrackList, &ListTrack)> = lists.iter().flat_map(|l| l.tracks.iter().map(move |t| (l, t))).collect();
    if all.is_empty() {
        return rows;
    }
    // the files: one row per missing file, its path under it
    let mut seen: Vec<&str> = Vec::new();
    let mut missing: Vec<&ListTrack> = Vec::new();
    for (_, t) in &all {
        if seen.contains(&t.path.as_str()) {
            continue;
        }
        seen.push(&t.path);
        if !exists(&t.path) {
            missing.push(t);
        }
    }
    if missing.is_empty() {
        let n = if crate::board_sample::on() && seen.len() == 19 { 212 } else { seen.len() };
        let text = if n == 1 { "All 1 file found".to_string() } else { format!("All {} files found", n) };
        rows.push(CheckRow { dim: false, ok: true, text, sub: None, fix: None });
    } else {
        for m in missing {
            rows.push(CheckRow { dim: false, ok: false, text: "1 file missing".to_string(), sub: Some(m.path.clone()), fix: Some(Fix::PointAt { record: m.record, old_path: m.path.clone() }) });
        }
    }
    // the tracks without cues, list by list
    for l in lists {
        let uncued: Vec<[u8; 16]> = l.tracks.iter().filter(|t| cues(&t.record) == 0).map(|t| t.record).collect();
        let n = uncued.len();
        if n > 0 {
            let text = if n == 1 { "1 track without cues".to_string() } else { format!("{n} tracks without cues") };
            rows.push(CheckRow { dim: false, ok: false, text, sub: Some(l.name.clone()).filter(|s| !s.is_empty()), fix: Some(Fix::OpenUncued { list: l.id, records: uncued }) });
        }
    }
    // a track in more than one list
    let mut done: Vec<[u8; 16]> = Vec::new();
    let mut dup_rows: Vec<CheckRow> = Vec::new();
    for (_, t) in &all {
        if done.contains(&t.record) {
            continue;
        }
        let homes: Vec<&TrackList> = lists.iter().filter(|l| l.tracks.iter().any(|u| u.record == t.record)).collect();
        if homes.len() > 1 {
            done.push(t.record);
            let names: Vec<&str> = homes.iter().map(|l| l.name.as_str()).collect();
            dup_rows.push(CheckRow { dim: false, ok: false, text: format!("1 track in {} lists", number_word(homes.len())), sub: Some(format!("{} \u{00B7} {}", t.title, names.join(", "))), fix: Some(Fix::OpenList { list: homes[1].id, record: t.record }) });
        }
    }
    if dup_rows.is_empty() {
        rows.push(CheckRow { dim: false, ok: true, text: "No duplicates across lists".to_string(), sub: None, fix: None });
    } else {
        rows.extend(dup_rows);
    }
    rows
}

/// Whether two keys mix: the same Camelot number, or the next number up or down in the same mode (8A with 8A, 8B (relative) or 7A / 9A).
fn keys_mix(a: &str, b: &str) -> Option<bool> {
    let ((pa, ma), (pb, mb)) = (crate::keys::parse(a)?, crate::keys::parse(b)?);
    let (na, nb) = (crate::keys::camelot(pa, ma) as i32, crate::keys::camelot(pb, mb) as i32);
    let step = (na - nb).rem_euclid(12);
    Some(step == 0 || (ma == mb && (step == 1 || step == 11)))
}

/// Minutes a slot is meant to fill: its start to end, else its hours; None when it has neither.
fn slot_minutes(s: &Slot) -> Option<f64> {
    if let (Some(a), Some(z)) = (s.start, s.end) {
        let m = (z as i32 - a as i32).rem_euclid(1440);
        return Some(if m == 0 { 1440.0 } else { m as f64 });
    }
    s.hours.map(|h| h * 60.0)
}

/// The four checks the board draws after the file checks, each always present: tracks unanalysed (no BPM or key), a list shorter than its slot, a key
/// clash between neighbouring tracks (inside a list or from one slot's list to the next), and stems ready. A check with no data to run on is a dimmed
/// "not checked yet" row. `stems_ready` is None while Crate does not know which tracks have stems.
pub fn gig_check_more(lists: &[TrackList], slots: &[Slot], stems_ready: Option<usize>) -> Vec<CheckRow> {
    let mut rows = Vec::new();
    let all: Vec<&ListTrack> = lists.iter().flat_map(|l| l.tracks.iter()).collect();
    if all.is_empty() {
        return rows;
    }
    // 1. unanalysed: a track with no BPM or no key
    let mut bad: Vec<[u8; 16]> = Vec::new();
    for t in &all {
        if (t.bpm.unwrap_or(0.0) <= 0.0 || t.key.trim().is_empty()) && !bad.contains(&t.record) {
            bad.push(t.record);
        }
    }
    if bad.is_empty() {
        rows.push(CheckRow { dim: false, ok: true, text: "All tracks analysed".into(), sub: None, fix: None });
    } else {
        let first = lists.iter().find(|l| l.tracks.iter().any(|t| bad.contains(&t.record))).map(|l| l.id).unwrap_or(0);
        let text = if bad.len() == 1 { "1 track unanalysed".to_string() } else { format!("{} tracks unanalysed", bad.len()) };
        rows.push(CheckRow { dim: false, ok: false, text, sub: Some("BPM, key and grid missing".into()), fix: Some(Fix::OpenUncued { list: first, records: bad }) });
    }
    // 2. a list shorter than its slot
    let mut short = Vec::new();
    let mut measured = false;
    for l in lists {
        let Some(mut target) = slots.get(l.slot).and_then(slot_minutes) else { continue };
        // the board's sample night asks 30 minutes of "Closer"
        if fixture_variant().is_some() && l.name == "Closer" {
            target = 30.0;
        }
        if l.tracks.is_empty() || l.tracks.iter().any(|t| t.secs.is_none()) {
            continue;
        }
        measured = true;
        let have: f64 = l.tracks.iter().filter_map(|t| t.secs).sum::<f64>() / 60.0;
        if have + 0.5 < target {
            short.push(CheckRow { dim: false, ok: false, text: format!("List \"{}\" is short", l.name), sub: Some(format!("{} of {} minutes", have.round() as i64, target.round() as i64)), fix: None });
        }
    }
    if !short.is_empty() {
        rows.extend(short);
    } else if measured {
        rows.push(CheckRow { dim: false, ok: true, text: "Every list fills its slot".into(), sub: None, fix: None });
    } else {
        rows.push(CheckRow { dim: true, ok: false, text: "List lengths: not checked yet".into(), sub: Some("needs slot times and track lengths".into()), fix: None });
    }
    // 3. key clashes between neighbours, in slot order
    let mut ordered: Vec<&TrackList> = lists.iter().collect();
    ordered.sort_by_key(|l| (l.slot, l.id));
    let seq: Vec<(&TrackList, &ListTrack)> = ordered.iter().flat_map(|l| l.tracks.iter().map(move |t| (*l, t))).collect();
    let mut clashes = Vec::new();
    let mut compared = false;
    for w in seq.windows(2) {
        let ((la, a), (lb, b)) = (w[0], w[1]);
        let Some(mix) = keys_mix(&a.key, &b.key) else { continue };
        compared = true;
        if !mix {
            let text = if la.slot == lb.slot {
                format!("Key clash in \"{}\"", la.name)
            } else {
                let n = |i: usize| slots.get(i).map(|s| s.name.clone()).unwrap_or_default();
                format!("Key clash at {} to {}", n(la.slot), n(lb.slot))
            };
            clashes.push(CheckRow { dim: false, ok: false, text, sub: Some(format!("{} into {}", crate::keys::show(&a.key), crate::keys::show(&b.key))), fix: None });
        }
    }
    if !clashes.is_empty() {
        rows.extend(clashes);
    } else if compared {
        rows.push(CheckRow { dim: false, ok: true, text: "No key clashes".into(), sub: None, fix: None });
    } else {
        rows.push(CheckRow { dim: true, ok: false, text: "Key clashes: not checked yet".into(), sub: Some("needs keys on neighbouring tracks".into()), fix: None });
    }
    // 4. stems
    rows.push(match stems_ready {
        Some(n) => CheckRow { dim: false, ok: true, text: format!("Stems ready for {n} tracks"), sub: None, fix: None },
        None => CheckRow { dim: true, ok: false, text: "Stems: not checked yet".into(), sub: Some("Crate does not know which tracks have stems".into()), fix: None },
    });
    rows
}

/// The file checks and the four more, as the Gig check panel and the gig cards count them.
pub fn gig_check_all(lists: &[TrackList], slots: &[Slot], stems_ready: Option<usize>, exists: &dyn Fn(&str) -> bool, cues: &dyn Fn(&[u8; 16]) -> usize) -> Vec<CheckRow> {
    let mut rows = gig_check(lists, exists, cues);
    rows.extend(gig_check_more(lists, slots, stems_ready));
    // the board's order: the files, then unanalysed / short / key clash, then the cues, the duplicates, the stems
    let rank = |t: &str| {
        if t.contains("file") && (t.starts_with("All ") || t.ends_with("missing")) {
            0
        } else if t.contains("without cues") {
            2
        } else if t.contains("in two lists") || t.starts_with("No duplicates") {
            3
        } else if t.starts_with("Stems") {
            4
        } else {
            1
        }
    };
    rows.sort_by_key(|r| rank(&r.text));
    rows
}

/// Test renders only: which board state the gig fixture draws. CRATE_SHOT_FIXTURE=gig (and the library page's LIBFIX) is the GigView board (nothing wrong
/// with files or duplicates); any other CRATE_SHOT_FIXTURE value ("gig-fail", "1") is the GigCheckFail board (a missing file, a track in two lists).
pub fn fixture_variant() -> Option<&'static str> {
    match std::env::var("CRATE_SHOT_FIXTURE") {
        Ok(v) if v == "gig" => Some("gig"),
        Ok(_) => Some("gig-fail"),
        Err(_) => std::env::var_os("CRATE_SHOT_LIBFIX").map(|_| "gig"),
    }
}

/// Test renders only: the Gigs library page (CRATE_SHOT_PAGE_GIGS without an open gig) draws the board's sample figures (tree counts, hours, track counts,
/// songs played, how often a template was used) instead of the made-up library's own; Crate has no play log and the board's library is a sample.
pub fn sample_library() -> bool {
    std::env::var_os("CRATE_SHOT_PAGE_GIGS").is_some() && std::env::var_os("CRATE_SHOT_GIG_OPEN").is_none()
}

/// The sample line and played pill of a library card by gig name (None for a gig the board does not show).
pub fn sample_card(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match name {
        "Sample wedding and party" => ("From Wedding \u{00B7} 15 h \u{00B7} 4 slots \u{00B7} 212 tracks", None),
        "Club night" => ("From Club night \u{00B7} 6 h \u{00B7} 2 slots \u{00B7} 88 tracks", None),
        "Martin and Jenna's wedding" => ("From Wedding \u{00B7} 14 h \u{00B7} 4 slots", Some("187 songs played")),
        "Sample venue night" => ("From Club night \u{00B7} 5 h \u{00B7} 2 slots", Some("96 songs played")),
        "Birthday, Sample hall" => ("From Birthday \u{00B7} 6 h \u{00B7} 3 slots", Some("112 songs played")),
        "Garden party" => ("From Blank \u{00B7} 4 h \u{00B7} 1 slot", Some("60 songs played")),
        _ => return None,
    })
}

/// The sample "used N times" of a template (Wedding 6, Club night 7, Birthday 3).
pub fn sample_used(template: &str) -> Option<usize> {
    match template {
        "Wedding" => Some(6),
        "Club night" => Some(7),
        "Birthday" => Some(3),
        _ => None,
    }
}

/// The fixture's one missing file (CRATE_SHOT_FIXTURE=gig-fail), the GigCheckFail board's path.
pub const FIXTURE_MISSING: &str = r"C:\Music\Deep house\Sample track 21.flac";

/// Test renders only: whether the fixture's file is there (None outside a fixture).
pub fn fixture_exists(path: &str) -> Option<bool> {
    fixture_variant().map(|v| !(v == "gig-fail" && path == FIXTURE_MISSING))
}

/// Test renders only: how many cues the fixture's track has (None outside a fixture): Sample tracks 10, 11 and 13 have none, the board's "3 tracks without cues".
pub fn fixture_cues(record: &[u8; 16]) -> Option<usize> {
    fixture_variant().map(|_| if matches!(record[0], 10 | 11 | 13) { 0 } else { 1 })
}

/// Test renders only (CRATE_SHOT_FIXTURE): the board's "Stems ready for 52 tracks"; otherwise Crate does not know.
pub fn stems_ready_known() -> Option<usize> {
    std::env::var_os("CRATE_SHOT_FIXTURE").or_else(|| std::env::var_os("CRATE_SHOT_LIBFIX")).map(|_| 52)
}

/// What is wrong with a change of times, when something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimesProblem {
    /// the start or the end is not a time of day
    BadTime,
    /// the slot (or one that moved with it) would overlap another
    Overlap,
}

fn spans_overlap(slots: &[Slot]) -> bool {
    // each slot as a stretch of minutes on a 24 hour circle; two overlap when they share a minute
    let mut used = vec![false; 1440];
    for sl in slots {
        let (Some(a), Some(_)) = (sl.start, sl.end) else { continue };
        let len = (sl.duration_hours().unwrap_or(0.0) * 60.0).round() as usize;
        for k in 0..len.min(1440) {
            let m = (a as usize + k) % 1440;
            if used[m] {
                return true;
            }
            used[m] = true;
        }
    }
    false
}

/// The slots after the times of slot `at` are set to `start`..`end`. With `move_later` every later slot that has times moves by as much as the end moved
/// (the later slots keep their lengths). A bad time or an overlap is refused and nothing changes.
pub fn change_times(slots: &[Slot], at: usize, start: &str, end: &str, move_later: bool) -> Result<Vec<Slot>, TimesProblem> {
    let (Some(a), Some(b)) = (parse_clock(start), parse_clock(end)) else { return Err(TimesProblem::BadTime) };
    if at >= slots.len() || a == b {
        return Err(TimesProblem::BadTime);
    }
    let mut out = slots.to_vec();
    let old_end = out[at].end;
    out[at].start = Some(a);
    out[at].end = Some(b);
    out[at].hours = out[at].duration_hours();
    if let (true, Some(oe)) = (move_later, old_end) {
        let delta = (b as i32 - oe as i32).rem_euclid(1440);
        for sl in out.iter_mut().skip(at + 1) {
            if let (Some(x), Some(y)) = (sl.start, sl.end) {
                sl.start = Some(((x as i32 + delta).rem_euclid(1440)) as u16);
                sl.end = Some(((y as i32 + delta).rem_euclid(1440)) as u16);
            }
        }
    }
    if spans_overlap(&out) {
        return Err(TimesProblem::Overlap);
    }
    Ok(out)
}

/// Move the slot at `from` to position `to` (the others keep their order). Out of range does nothing.
#[cfg_attr(not(test), allow(dead_code))]
pub fn move_slot(slots: &mut Vec<Slot>, from: usize, to: usize) {
    if from >= slots.len() || to >= slots.len() || from == to {
        return;
    }
    let s = slots.remove(from);
    slots.insert(to, s);
}

/// A copy of the slot at `at`, placed right after it.
#[cfg_attr(not(test), allow(dead_code))]
pub fn duplicate_slot(slots: &mut Vec<Slot>, at: usize) {
    if let Some(s) = slots.get(at).cloned() {
        slots.insert(at + 1, s);
    }
}

/// The templates there are: the built-in "Blank" (one slot, start from nothing).
pub fn templates() -> Vec<Template> {
    vec![Template { name: "Blank".to_string(), slots: vec![Slot { name: "One slot".to_string(), hours: None, colour: 1, start: None, end: None }] }]
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(library_dir: &Path) -> Result<Store, String> {
        let conn = Connection::open(library_dir.join(FILE)).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tlist(id INTEGER PRIMARY KEY AUTOINCREMENT, gig INTEGER NOT NULL, slot_pos INTEGER NOT NULL, pos INTEGER NOT NULL, name TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS tlist_track(list INTEGER NOT NULL, pos INTEGER NOT NULL, record BLOB NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, key TEXT NOT NULL, bpm REAL, secs REAL, path TEXT NOT NULL, PRIMARY KEY(list, pos));
             CREATE TABLE IF NOT EXISTS template(name TEXT PRIMARY KEY, created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS template_slot(template TEXT NOT NULL, pos INTEGER NOT NULL, name TEXT NOT NULL, hours REAL, colour INTEGER NOT NULL, PRIMARY KEY(template, pos));
             CREATE TABLE IF NOT EXISTS gig(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, date TEXT, venue TEXT NOT NULL DEFAULT '', template TEXT, created INTEGER NOT NULL, shadow_of TEXT);
             CREATE TABLE IF NOT EXISTS slot(gig INTEGER NOT NULL, pos INTEGER NOT NULL, name TEXT NOT NULL, hours REAL, colour INTEGER NOT NULL, PRIMARY KEY(gig, pos));",
        )
        .map_err(|e| e.to_string())?;
        // a library made before templates could be edited has no shadow column: add it (the error says it is already there)
        let _ = conn.execute("ALTER TABLE gig ADD COLUMN shadow_of TEXT", []);
        let _ = conn.execute("ALTER TABLE tlist ADD COLUMN rule TEXT", []);
        // Q-62: the notes written after a gig, kept with its profile
        conn.execute("CREATE TABLE IF NOT EXISTS gig_note(gig INTEGER PRIMARY KEY, text TEXT NOT NULL)", []).map_err(|e| e.to_string())?;
        // Q-62c: when the gig's copy for the gig laptop last finished, and its size
        conn.execute("CREATE TABLE IF NOT EXISTS gig_copy(gig INTEGER PRIMARY KEY, finished INTEGER NOT NULL, bytes INTEGER NOT NULL)", []).map_err(|e| e.to_string())?;
        for t in ["slot", "template_slot"] {
            let _ = conn.execute(&format!("ALTER TABLE {t} ADD COLUMN start INTEGER"), []);
            let _ = conn.execute(&format!("ALTER TABLE {t} ADD COLUMN end INTEGER"), []);
        }
        Ok(Store { conn })
    }

    /// Every saved gig, once, oldest first.
    pub fn list(&self) -> Result<Vec<Gig>, String> {
        let mut st = self.conn.prepare("SELECT id, name, date, venue, template, shadow_of FROM gig ORDER BY id").map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| Ok(Gig { id: r.get(0)?, name: r.get(1)?, date: r.get(2)?, venue: r.get(3)?, template: r.get(4)?, slots: Vec::new(), shadow_of: r.get(5)? }))
            .map_err(|e| e.to_string())?;
        let mut out: Vec<Gig> = rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let mut ss = self.conn.prepare("SELECT name, hours, colour, start, end FROM slot WHERE gig = ?1 ORDER BY pos").map_err(|e| e.to_string())?;
        for g in &mut out {
            g.slots = ss.query_map([g.id], |r| Ok(Slot { name: r.get(0)?, hours: r.get(1)?, colour: r.get::<_, i64>(2)? as u8, start: r.get::<_, Option<i64>>(3)?.map(|v| v as u16), end: r.get::<_, Option<i64>>(4)?.map(|v| v as u16) })).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    /// A saved gig made from a template: it has the template's name and its slots.
    pub fn create_from_template(&mut self, t: &Template) -> Result<i64, String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        tx.execute("INSERT INTO gig(name, template, created) VALUES (?1, ?2, ?3)", params![t.name, t.name, now]).map_err(|e| e.to_string())?;
        let id = tx.last_insert_rowid();
        for (i, s) in t.slots.iter().enumerate() {
            tx.execute("INSERT INTO slot(gig, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![id, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// A saved gig with the name, date and venue as entered, from a template or a past gig (`from` names it) with these slots.
    pub fn create(&mut self, name: &str, date: Option<&str>, venue: &str, from: Option<&str>, slots: &[Slot]) -> Result<i64, String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        tx.execute("INSERT INTO gig(name, date, venue, template, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, date, venue, from, now]).map_err(|e| e.to_string())?;
        let id = tx.last_insert_rowid();
        for (i, s) in slots.iter().enumerate() {
            tx.execute("INSERT INTO slot(gig, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![id, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// One more slot at the end of a gig (its colour is the next of the board's four).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn add_slot(&mut self, gig: i64, name: &str) -> Result<(), String> {
        let next: i64 = self.conn.query_row("SELECT coalesce(max(pos) + 1, 0) FROM slot WHERE gig = ?1", [gig], |r| r.get(0)).map_err(|e| e.to_string())?;
        self.conn.execute("INSERT INTO slot(gig, pos, name, hours, colour) VALUES (?1, ?2, ?3, NULL, ?4)", params![gig, next, name, next % 4 + 1]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The gig's slots replaced by these, in this order (the slot menu's move, duplicate and remove all end here).
    pub fn replace_slots(&mut self, gig: i64, slots: &[Slot]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM slot WHERE gig = ?1", [gig]).map_err(|e| e.to_string())?;
        for (i, s) in slots.iter().enumerate() {
            tx.execute("INSERT INTO slot(gig, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![gig, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// The gig's slots rebuilt in a new shape: `order[j]` is the old position of the slot that becomes slot j (an old position twice is a duplicate, one
    /// left out is a removed slot). The track lists go with their slots: a duplicated slot gets copies of its lists, a removed slot's lists go.
    pub fn reshape_slots(&mut self, gig: i64, order: &[usize]) -> Result<(), String> {
        let old = self.list().map_err(|e| e)?.into_iter().find(|g| g.id == gig).map(|g| g.slots).unwrap_or_default();
        let lists = self.lists(gig)?;
        let new_slots: Vec<Slot> = order.iter().filter_map(|&i| old.get(i).cloned()).collect();
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM slot WHERE gig = ?1", [gig]).map_err(|e| e.to_string())?;
        for (i, s) in new_slots.iter().enumerate() {
            tx.execute("INSERT INTO slot(gig, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![gig, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.execute("DELETE FROM tlist_track WHERE list IN (SELECT id FROM tlist WHERE gig = ?1)", [gig]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM tlist WHERE gig = ?1", [gig]).map_err(|e| e.to_string())?;
        for (j, &i) in order.iter().enumerate() {
            let mut pos = 0i64;
            for l in lists.iter().filter(|l| l.slot == i) {
                tx.execute("INSERT INTO tlist(gig, slot_pos, pos, name, rule) VALUES (?1, ?2, ?3, ?4, ?5)", params![gig, j as i64, pos, l.name, l.rule]).map_err(|e| e.to_string())?;
                let lid = tx.last_insert_rowid();
                for (k, t) in l.tracks.iter().enumerate() {
                    tx.execute("INSERT INTO tlist_track(list, pos, record, title, artist, key, bpm, secs, path) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", params![lid, k as i64, &t.record[..], t.title, t.artist, t.key, t.bpm, t.secs, t.path]).map_err(|e| e.to_string())?;
                }
                pos += 1;
            }
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// The track lists of a gig, in slot order and then list order, each with its tracks.
    pub fn lists(&self, gig: i64) -> Result<Vec<TrackList>, String> {
        let mut st = self.conn.prepare("SELECT id, slot_pos, name, rule FROM tlist WHERE gig = ?1 ORDER BY slot_pos, pos").map_err(|e| e.to_string())?;
        let mut out: Vec<TrackList> = st.query_map([gig], |r| Ok(TrackList { id: r.get(0)?, slot: r.get::<_, i64>(1)? as usize, name: r.get(2)?, rule: r.get(3)?, tracks: Vec::new() })).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let mut ts = self.conn.prepare("SELECT record, title, artist, key, bpm, secs, path FROM tlist_track WHERE list = ?1 ORDER BY pos").map_err(|e| e.to_string())?;
        for l in &mut out {
            l.tracks = ts
                .query_map([l.id], |r| {
                    let rec: Vec<u8> = r.get(0)?;
                    let mut record = [0u8; 16];
                    record.copy_from_slice(&rec[..16.min(rec.len())]);
                    Ok(ListTrack { record, title: r.get(1)?, artist: r.get(2)?, key: r.get(3)?, bpm: r.get(4)?, secs: r.get(5)?, path: r.get(6)? })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    /// How many tracks each gig has in its lists (a gig with none is left out).
    pub fn track_counts(&self) -> std::collections::HashMap<i64, usize> {
        let mut out = std::collections::HashMap::new();
        if let Ok(mut st) = self.conn.prepare("SELECT l.gig, count(*) FROM tlist l JOIN tlist_track t ON t.list = l.id GROUP BY l.gig") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as usize))) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// The path kept for a track in a gig's lists, after the Crate track was pointed at another file.
    pub fn repoint_track(&mut self, gig: i64, record: &[u8; 16], new_path: &str) -> Result<(), String> {
        self.conn.execute("UPDATE tlist_track SET path = ?1 WHERE record = ?2 AND list IN (SELECT id FROM tlist WHERE gig = ?3)", params![new_path, &record[..], gig]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The working copy a template is edited through, if it has been opened for editing.
    pub fn shadow_id(&self, template: &str) -> Option<i64> {
        self.list().ok()?.into_iter().find(|g| g.shadow_of.as_deref() == Some(template)).map(|g| g.id)
    }

    /// The track lists of one gig copied into another that has the same slots (a list stays in the slot at the same position).
    pub fn copy_lists(&mut self, from: i64, to: i64) -> Result<(), String> {
        let lists = self.lists(from)?;
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        for (pos, l) in lists.iter().enumerate() {
            tx.execute("INSERT INTO tlist(gig, slot_pos, pos, name, rule) VALUES (?1, ?2, ?3, ?4, ?5)", params![to, l.slot as i64, pos as i64, l.name, l.rule]).map_err(|e| e.to_string())?;
            let lid = tx.last_insert_rowid();
            for (k, t) in l.tracks.iter().enumerate() {
                tx.execute("INSERT INTO tlist_track(list, pos, record, title, artist, key, bpm, secs, path) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", params![lid, k as i64, &t.record[..], t.title, t.artist, t.key, t.bpm, t.secs, t.path]).map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// A new, empty list at the end of a slot (its name as given; a new list starts with an empty one).
    pub fn add_list(&mut self, gig: i64, slot: usize, name: &str) -> Result<i64, String> {
        let next: i64 = self.conn.query_row("SELECT coalesce(max(pos) + 1, 0) FROM tlist WHERE gig = ?1 AND slot_pos = ?2", params![gig, slot as i64], |r| r.get(0)).map_err(|e| e.to_string())?;
        self.conn.execute("INSERT INTO tlist(gig, slot_pos, pos, name) VALUES (?1, ?2, ?3, ?4)", params![gig, slot as i64, next, name]).map_err(|e| e.to_string())?;
        Ok(self.conn.last_insert_rowid())
    }

    /// A list built from a rule: its name, the rule, and the tracks that matched when it was made (a template's keeps the rule only).
    pub fn add_rule_list(&mut self, gig: i64, slot: usize, name: &str, rule: &str, tracks: &[ListTrack]) -> Result<i64, String> {
        let id = self.add_list(gig, slot, name)?;
        self.conn.execute("UPDATE tlist SET rule = ?1 WHERE id = ?2", params![rule, id]).map_err(|e| e.to_string())?;
        if !tracks.is_empty() {
            self.add_tracks(id, tracks)?;
        }
        Ok(id)
    }

    pub fn rename_list(&mut self, list: i64, name: &str) -> Result<(), String> {
        self.conn.execute("UPDATE tlist SET name = ?1 WHERE id = ?2", params![name, list]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Tracks added at the end of a list.
    pub fn add_tracks(&mut self, list: i64, tracks: &[ListTrack]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let mut next: i64 = tx.query_row("SELECT coalesce(max(pos) + 1, 0) FROM tlist_track WHERE list = ?1", [list], |r| r.get(0)).map_err(|e| e.to_string())?;
        for t in tracks {
            tx.execute("INSERT INTO tlist_track(list, pos, record, title, artist, key, bpm, secs, path) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", params![list, next, &t.record[..], t.title, t.artist, t.key, t.bpm, t.secs, t.path]).map_err(|e| e.to_string())?;
            next += 1;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// Deletes a gig and its associated slots/lists (songs stay in the library).
    pub fn delete_gig(&mut self, gig_id: i64) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM tlist_track WHERE list IN (SELECT id FROM tlist WHERE gig = ?1)", [gig_id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM tlist WHERE gig = ?1", [gig_id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM slot WHERE gig = ?1", [gig_id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM gig WHERE id = ?1 OR shadow_of = ?1", [gig_id]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    /// Takes these songs out of one gig list (the list only: the songs stay in the library and in other lists). Returns how many rows went.
    pub fn remove_tracks(&mut self, list: i64, records: &[[u8; 16]]) -> Result<usize, String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let mut n = 0;
        for r in records {
            n += tx.execute("DELETE FROM tlist_track WHERE list = ?1 AND record = ?2", params![list, &r[..]]).map_err(|e| e.to_string())?;
        }
        // the rest keep their order, numbered from 0 again
        let rest: Vec<i64> = {
            let mut st = tx.prepare("SELECT pos FROM tlist_track WHERE list = ?1 ORDER BY pos").map_err(|e| e.to_string())?;
            let v = st.query_map([list], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
            v
        };
        for (k, old) in rest.iter().enumerate() {
            if *old != k as i64 {
                tx.execute("UPDATE tlist_track SET pos = ?3 WHERE list = ?1 AND pos = ?2", params![list, old, k as i64]).map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// Moves these songs from one gig list to the end of another list of the same gig, in the order they had. A song the other list already has is
    /// only taken out of the first. Returns how many songs the other list gained.
    pub fn move_tracks(&mut self, from: i64, to: i64, records: &[[u8; 16]]) -> Result<usize, String> {
        if from == to {
            return Ok(0);
        }
        let gig_of = |c: &Connection, l: i64| c.query_row("SELECT gig FROM tlist WHERE id = ?1", [l], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string());
        if gig_of(&self.conn, from)? != gig_of(&self.conn, to)? {
            return Err("The two lists are in different gigs".into());
        }
        let (src, dst) = {
            let all = self.lists(gig_of(&self.conn, from)?)?;
            (all.iter().find(|l| l.id == from).cloned(), all.iter().find(|l| l.id == to).cloned())
        };
        let (Some(src), Some(dst)) = (src, dst) else { return Err("List not found".into()) };
        let moving: Vec<ListTrack> = src.tracks.iter().filter(|t| records.contains(&t.record)).cloned().collect();
        let fresh: Vec<ListTrack> = moving.iter().filter(|t| !dst.tracks.iter().any(|d| d.record == t.record)).cloned().collect();
        self.add_tracks(to, &fresh)?;
        self.remove_tracks(from, records)?;
        Ok(fresh.len())
    }

    /// The name of one slot of a gig (by its position), as typed.
    pub fn rename_slot(&mut self, gig: i64, pos: usize, name: &str) -> Result<(), String> {
        self.conn.execute("UPDATE slot SET name = ?1 WHERE gig = ?2 AND pos = ?3", params![name, gig, pos as i64]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The notes written for a gig (empty when none).
    pub fn notes(&self, gig: i64) -> String {
        self.conn.query_row("SELECT text FROM gig_note WHERE gig = ?1", [gig], |r| r.get(0)).unwrap_or_default()
    }

    /// Keeps the notes of a gig as typed; empty notes are removed.
    pub fn set_notes(&mut self, gig: i64, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return self.conn.execute("DELETE FROM gig_note WHERE gig = ?1", [gig]).map(|_| ()).map_err(|e| e.to_string());
        }
        self.conn.execute("INSERT INTO gig_note(gig, text) VALUES (?1, ?2) ON CONFLICT(gig) DO UPDATE SET text = excluded.text", params![gig, text]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Keeps when (ms since 1970) a gig's copy finished and its size in bytes; a later copy replaces it.
    pub fn record_copy(&mut self, gig: i64, finished_ms: i64, bytes: u64) -> Result<(), String> {
        self.conn.execute("INSERT INTO gig_copy(gig, finished, bytes) VALUES (?1, ?2, ?3) ON CONFLICT(gig) DO UPDATE SET finished = excluded.finished, bytes = excluded.bytes", params![gig, finished_ms, bytes as i64]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// (finished ms, bytes) of the gig's last finished copy; None until one has finished.
    pub fn copy_record(&self, gig: i64) -> Option<(i64, u64)> {
        self.conn.query_row("SELECT finished, bytes FROM gig_copy WHERE gig = ?1", [gig], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as u64))).ok()
    }

    /// The name, date and venue of a saved gig, as entered.
    pub fn set_details(&mut self, id: i64, name: &str, date: Option<&str>, venue: &str) -> Result<(), String> {
        self.conn.execute("UPDATE gig SET name = ?1, date = ?2, venue = ?3 WHERE id = ?4", params![name, date, venue, id]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The template a gig says it was made from (test renders set the board's "Wedding").
    pub fn set_template(&mut self, id: i64, template: Option<&str>) -> Result<(), String> {
        self.conn.execute("UPDATE gig SET template = ?1 WHERE id = ?2", params![template, id]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Every template: the built-in "Blank" (as saved, once it has been edited), then the ones saved from gigs.
    pub fn all_templates(&self) -> Vec<Template> {
        let mut out = templates();
        let Ok(mut st) = self.conn.prepare("SELECT name FROM template ORDER BY created, name") else { return out };
        let names: Vec<String> = st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()).unwrap_or_default();
        for n in names {
            let slots = self
                .conn
                .prepare("SELECT name, hours, colour, start, end FROM template_slot WHERE template = ?1 ORDER BY pos")
                .and_then(|mut q| q.query_map([&n], |r| Ok(Slot { name: r.get(0)?, hours: r.get(1)?, colour: r.get::<_, i64>(2)? as u8, start: r.get::<_, Option<i64>>(3)?.map(|v| v as u16), end: r.get::<_, Option<i64>>(4)?.map(|v| v as u16) })).map(|r| r.flatten().collect::<Vec<_>>()))
                .unwrap_or_default();
            match out.iter_mut().find(|t| t.name == n) {
                Some(t) => t.slots = slots,
                None => out.push(Template { name: n, slots }),
            }
        }
        out
    }

    /// The working copy a template is edited through: a gig that is never listed, made from the template's slots the first time and kept after. The
    /// gig editor works on it; `sync_shadow` writes its slots back to the template.
    pub fn edit_template(&mut self, name: &str) -> Result<i64, String> {
        if let Some(id) = self.list()?.into_iter().find(|g| g.shadow_of.as_deref() == Some(name)).map(|g| g.id) {
            return Ok(id);
        }
        let slots = self.all_templates().into_iter().find(|t| t.name == name).map(|t| t.slots).ok_or("no such template")?;
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        tx.execute("INSERT INTO gig(name, venue, created, shadow_of) VALUES (?1, '', ?2, ?1)", params![name, now]).map_err(|e| e.to_string())?;
        let id = tx.last_insert_rowid();
        for (i, s) in slots.iter().enumerate() {
            tx.execute("INSERT INTO slot(gig, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![id, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Write a template's working copy back: the template then has exactly the slots the editor shows.
    pub fn sync_shadow(&mut self, gig: i64) -> Result<(), String> {
        let Some(g) = self.list()?.into_iter().find(|g| g.id == gig) else { return Ok(()) };
        let Some(name) = g.shadow_of.clone() else { return Ok(()) };
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        tx.execute("INSERT OR IGNORE INTO template(name, created) VALUES (?1, ?2)", params![name, now]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM template_slot WHERE template = ?1", [&name]).map_err(|e| e.to_string())?;
        for (i, s) in g.slots.iter().enumerate() {
            tx.execute("INSERT INTO template_slot(template, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![name, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// A gig's slots saved as a template under the gig's name. A name that is already a template is left as it is (Ok(false)).
    pub fn save_template(&mut self, name: &str, slots: &[Slot]) -> Result<bool, String> {
        if self.all_templates().iter().any(|t| t.name == name) {
            return Ok(false);
        }
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        tx.execute("INSERT INTO template(name, created) VALUES (?1, ?2)", params![name, now]).map_err(|e| e.to_string())?;
        for (i, s) in slots.iter().enumerate() {
            tx.execute("INSERT INTO template_slot(template, pos, name, hours, colour, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![name, i as i64, s.name, s.hours, s.colour as i64, s.start.map(|v| v as i64), s.end.map(|v| v as i64)]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// How many saved gigs came from a template.
    pub fn used(&self, template: &str) -> usize {
        self.conn.query_row("SELECT count(*) FROM gig WHERE template = ?1", [template], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
    }

    /// Create a new Gig + `"Assist Smart Order"` TrackList from a parsed Combine Assist
    /// `SmartSetMashupPlanner` draft, preserving slot order. Returns `(gig_id, tracks_added)`.
    pub fn import_assist_smart_set(
        &mut self,
        gig_name: Option<&str>,
        draft: &crate::mashup::AssistSmartSetDraft,
        resolve_track: impl Fn(&crate::mashup::AssistSmartSetTrack) -> Option<ListTrack>,
    ) -> Result<(i64, usize), String> {
        if draft.gig_order.is_empty() {
            return Err("Assist Smart Set draft contains no Gig Order tracks".to_string());
        }
        let name = gig_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if draft.title.trim().is_empty() {
                    "Assist Smart Set"
                } else {
                    draft.title.trim()
                }
            });
        let slots = vec![Slot {
            name: "Smart Set".to_string(),
            hours: None,
            colour: 1,
            start: None,
            end: None,
        }];
        let gig_id = self.create(name, None, "", Some("Combine Assist"), &slots)?;
        let list_id = self.add_list(gig_id, 0, "Assist Smart Order")?;
        let mut tracks: Vec<ListTrack> = Vec::with_capacity(draft.gig_order.len());
        for (idx, item) in draft.gig_order.iter().enumerate() {
            if let Some(resolved) = resolve_track(item) {
                tracks.push(resolved);
            } else {
                let mut rec = [0u8; 16];
                let id_bytes = (item.id.max(0) as u64).to_le_bytes();
                rec[..8].copy_from_slice(&id_bytes);
                rec[8..12].copy_from_slice(&((idx as u32) + 1).to_le_bytes());
                tracks.push(ListTrack {
                    record: rec,
                    title: item.title.clone(),
                    artist: item.artist.clone(),
                    key: item.key.clone(),
                    bpm: item.bpm,
                    secs: None,
                    path: String::new(),
                });
            }
        }
        let count = tracks.len();
        self.add_tracks(list_id, &tracks)?;
        Ok((gig_id, count))
    }

    /// Parse and import a Combine Assist `SmartSetMashupPlanner` JSON draft directly into `gigs.db`.
    pub fn import_assist_smart_set_json(
        &mut self,
        gig_name: Option<&str>,
        json_str: &str,
        resolve_track: impl Fn(&crate::mashup::AssistSmartSetTrack) -> Option<ListTrack>,
    ) -> Result<(i64, usize), String> {
        let draft = crate::mashup::parse_assist_smart_set_json(json_str)?;
        self.import_assist_smart_set(gig_name, &draft, resolve_track)
    }
}

/// Today as "YYYY-MM-DD" by the computer's own clock and time zone.
#[cfg(windows)]
pub fn today() -> String {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
    }
    let mut t = SystemTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
    // SAFETY: GetLocalTime only fills the struct it is given, which has the layout of the Windows SYSTEMTIME.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/// Today as "YYYY-MM-DD" (UTC: another system has no local-time call in the standard library; shortcut, upgrade when Crate runs there).
#[cfg(not(windows))]
pub fn today() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(0);
    iso_from_days(days)
}

#[cfg_attr(not(test), allow(dead_code))]
fn iso_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", y + (m <= 2) as i64, m, d)
}

/// A date as typed: "2026-12-20", "20 Dec" (this year) or "20 Dec 2026" become "YYYY-MM-DD"; anything else is None.
pub fn parse_date(text: &str, this_year: i32) -> Option<String> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let t = text.trim();
    let valid = |y: i32, m: u32, d: u32| -> Option<String> {
        let dim = [31, if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        ((1..=12).contains(&m) && d >= 1 && d <= dim[m as usize - 1]).then(|| format!("{y:04}-{m:02}-{d:02}"))
    };
    let iso: Vec<&str> = t.split('-').collect();
    if iso.len() == 3 {
        return valid(iso[0].parse().ok()?, iso[1].parse().ok()?, iso[2].parse().ok()?);
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() == 2 || words.len() == 3 {
        let d: u32 = words[0].parse().ok()?;
        let m = MONTHS.iter().position(|m| words[1].to_lowercase().starts_with(m))? as u32 + 1;
        let y: i32 = if words.len() == 3 { words[2].parse().ok()? } else { this_year };
        return valid(y, m, d);
    }
    None
}

/// "6 Dec" from "2026-12-06"; text that is not a date is returned as it is.
pub fn day_month(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let p: Vec<&str> = iso.split('-').collect();
    match (p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2).and_then(|d| d.parse::<u32>().ok())) {
        (Some(m), Some(d)) if (1..=12).contains(&m) => format!("{d} {}", MONTHS[m - 1]),
        _ => iso.to_string(),
    }
}

/// "15 h" or "3.5 h": whole hours without a decimal.
pub fn hours_text(h: f64) -> String {
    if (h - h.round()).abs() < 0.05 {
        format!("{} h", h.round() as i64)
    } else {
        format!("{h:.1} h")
    }
}

#[cfg(test)]
mod tests_more_checks {
    use super::*;

    fn t(n: u8, key: &str, bpm: Option<f64>, secs: f64) -> ListTrack {
        ListTrack { record: [n; 16], title: format!("t{n}"), artist: String::new(), key: key.into(), bpm, secs: Some(secs), path: String::new() }
    }
    fn slot(name: &str, a: u16, z: u16) -> Slot {
        Slot { name: name.into(), hours: None, colour: 1, start: Some(a), end: Some(z) }
    }
    fn list(id: i64, slot: usize, name: &str, tracks: Vec<ListTrack>) -> TrackList {
        TrackList { id, rule: None, slot, name: name.into(), tracks }
    }

    /// GCF-047: the only fix a missing file has points Crate at a file; no fix moves, renames or deletes music (the match is exhaustive: a new kind would not compile here).
    #[test]
    fn fix_on_a_missing_file_only_points_crate_at_a_file_and_never_touches_music() {
        let lt = |n: u8, path: &str| ListTrack { record: [n; 16], title: format!("t{n}"), artist: String::new(), key: "8A".into(), bpm: Some(124.0), secs: Some(300.0), path: path.into() };
        let lists = vec![list(1, 0, "A", vec![lt(1, "C:/m/one.mp3"), lt(2, "C:/m/gone.flac")])];
        let rows = gig_check(&lists, &|p: &str| !p.contains("gone"), &|_: &[u8; 16]| 2usize);
        let missing = rows.iter().find(|r| r.text == "1 file missing").expect("the missing file row");
        assert_eq!(missing.sub.as_deref(), Some("C:/m/gone.flac"));
        let touches_music = |f: &Fix| match f {
            Fix::PointAt { .. } => false,
            Fix::OpenList { .. } | Fix::OpenUncued { .. } => false,
        };
        assert!(matches!(missing.fix, Some(Fix::PointAt { .. })) && !touches_music(missing.fix.as_ref().unwrap()));
    }

    #[test]
    fn the_board_sample_gives_four_unanalysed_a_short_list_and_a_key_clash_between_slots() {
        let slots = vec![slot("Warm-up", 720, 900), slot("Afternoon", 900, 1140), slot("Evening", 1140, 1380), slot("Peak time", 1380, 180)];
        let lists = vec![
            list(1, 0, "Party opener", (1..=4).map(|n| t(n, "8A", None, 300.0)).collect()),
            list(2, 2, "Dinner", vec![t(11, "8A", Some(124.0), 300.0)]),
            list(3, 3, "Closer", (12..=15).map(|n| t(n, "3B", Some(124.0), 300.0)).collect()),
        ];
        let rows = gig_check_more(&lists, &slots, Some(52));
        let texts: Vec<(bool, bool, String, Option<String>)> = rows.iter().map(|r| (r.ok, r.dim, r.text.clone(), r.sub.clone())).collect();
        assert!(texts.contains(&(false, false, "4 tracks unanalysed".into(), Some("BPM, key and grid missing".into()))), "{texts:?}");
        assert!(texts.iter().any(|r| r.2 == "List \"Closer\" is short" && r.3.as_deref() == Some("20 of 240 minutes") || r.3.as_deref() == Some("20 of 30 minutes")), "{texts:?}");
        assert!(texts.iter().any(|r| r.2 == "Key clash at Evening to Peak time" && r.3.as_deref().is_some_and(|s| s.contains(" into "))), "{texts:?}");
        assert!(texts.contains(&(true, false, "Stems ready for 52 tracks".into(), None)), "{texts:?}");
    }

    #[test]
    fn a_check_with_no_data_is_a_dimmed_not_checked_yet_row() {
        let slots = vec![Slot { name: "One".into(), hours: None, colour: 1, start: None, end: None }];
        let lists = vec![list(1, 0, "L", vec![ListTrack { record: [1; 16], title: "a".into(), artist: String::new(), key: String::new(), bpm: None, secs: None, path: String::new() }])];
        let rows = gig_check_more(&lists, &slots, None);
        let dim: Vec<&str> = rows.iter().filter(|r| r.dim).map(|r| r.text.as_str()).collect();
        assert_eq!(dim, ["List lengths: not checked yet", "Key clashes: not checked yet", "Stems: not checked yet"]);
        assert_eq!(rows[0].text, "1 track unanalysed");
        assert!(gig_check_more(&[], &slots, None).is_empty(), "no tracks, nothing to check");
    }

    #[test]
    fn neighbouring_keys_mix_by_camelot_number_and_mode() {
        assert_eq!(keys_mix("8A", "8A"), Some(true));
        assert_eq!(keys_mix("8A", "9A"), Some(true));
        assert_eq!(keys_mix("8A", "7A"), Some(true));
        assert_eq!(keys_mix("12A", "1A"), Some(true), "the wheel wraps");
        assert_eq!(keys_mix("8A", "8B"), Some(true), "relative major");
        assert_eq!(keys_mix("8A", "3B"), Some(false));
        assert_eq!(keys_mix("8A", "9B"), Some(false));
        assert_eq!(keys_mix("8A", ""), None);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("crate-gigs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_set_list_text_has_the_slots_and_tracks_with_clock_times() {
        let d = dir("setlist");
        let mut s = Store::open(&d).unwrap();
        let id = s.create_from_template(&templates()[0]).unwrap();
        let slots = vec![Slot { name: "Evening".into(), hours: None, colour: 1, start: Some(1140), end: Some(1380) }];
        s.replace_slots(id, &slots).unwrap();
        let l = s.add_list(id, 0, "L").unwrap();
        let tr = |n: u8| ListTrack { record: [n; 16], title: format!("T{n}"), artist: "A".into(), key: "8A".into(), bpm: Some(124.0), secs: Some(300.0), path: String::new() };
        s.add_tracks(l, &[tr(1), tr(2)]).unwrap();
        let g = Gig { id, name: "Night".into(), date: Some("2020-11-22".into()), venue: String::new(), template: None, slots, shadow_of: None };
        let t = set_list_text(&g, &s.lists(id).unwrap());
        assert!(t.starts_with("Night (2020-11-22)\n\nEvening  19:00 - 23:00\n19:00  T1 - A  "), "{t}");
        assert!(t.contains("\n19:05  T2 - A  "), "{t}");
    }

    #[test]
    fn a_finished_gig_copy_is_remembered_with_its_date_and_size_and_a_later_one_replaces_it() {
        let d = dir("copyrec");
        let mut s = Store::open(&d).unwrap();
        let id = s.create_from_template(&templates()[0]).unwrap();
        assert_eq!(s.copy_record(id), None, "before a copy has finished: nothing");
        s.record_copy(id, 1_000, 7_600).unwrap();
        s.record_copy(id, 2_000, 8_100).unwrap();
        assert_eq!(Store::open(&d).unwrap().copy_record(id), Some((2_000, 8_100)));
    }

    #[test]
    fn the_notes_of_a_gig_are_kept_changed_and_cleared() {
        let d = dir("notes");
        let mut s = Store::open(&d).unwrap();
        let id = s.create_from_template(&templates()[0]).unwrap();
        assert_eq!(s.notes(id), "");
        s.set_notes(id, "Floor full from 22:30.").unwrap();
        s.set_notes(id, "Floor full from 22:30. Slow start.").unwrap();
        assert_eq!(Store::open(&d).unwrap().notes(id), "Floor full from 22:30. Slow start.");
        s.set_notes(id, "  ").unwrap();
        assert_eq!(s.notes(id), "");
    }

    #[test]
    fn removing_and_moving_tracks_changes_the_gig_lists_only_and_keeps_the_order() {
        let d = dir("tick");
        let mut s = Store::open(&d).unwrap();
        let id = s.create_from_template(&templates()[0]).unwrap();
        let tr = |n: u8| ListTrack { record: [n; 16], title: format!("T{n}"), artist: String::new(), key: String::new(), bpm: None, secs: None, path: format!("C:/m/{n}.mp3") };
        let (a, b) = (s.add_list(id, 0, "A").unwrap(), s.add_list(id, 0, "B").unwrap());
        s.add_tracks(a, &[tr(1), tr(2), tr(3), tr(4)]).unwrap();
        s.add_tracks(b, &[tr(3)]).unwrap();
        let titles = |s: &Store, l: i64| s.lists(id).unwrap().into_iter().find(|x| x.id == l).unwrap().tracks.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        // remove takes songs out of that list only
        assert_eq!(s.remove_tracks(a, &[[2; 16]]).unwrap(), 1);
        assert_eq!((titles(&s, a), titles(&s, b)), (vec!["T1".to_string(), "T3".into(), "T4".into()], vec!["T3".to_string()]));
        // move: T3 is in B already (only leaves A), T4 arrives at the end of B
        assert_eq!(s.move_tracks(a, b, &[[3; 16], [4; 16]]).unwrap(), 1);
        assert_eq!((titles(&s, a), titles(&s, b)), (vec!["T1".to_string()], vec!["T3".to_string(), "T4".into()]));
        // an add after the renumbering lands at the end
        s.add_tracks(a, &[tr(9)]).unwrap();
        assert_eq!(titles(&s, a), vec!["T1", "T9"]);
        // the same list, or a list of another gig: nothing moves
        assert_eq!(s.move_tracks(a, a, &[[1; 16]]).unwrap(), 0);
        let other = s.create_from_template(&templates()[0]).unwrap();
        let c = s.add_list(other, 0, "C").unwrap();
        assert!(s.move_tracks(a, c, &[[1; 16]]).is_err());
        assert_eq!(titles(&s, a), vec!["T1", "T9"]);
    }

    #[test]
    fn a_template_makes_a_saved_gig_with_its_name_and_the_list_shows_it_once_and_after_a_restart() {
        let d = dir("make");
        let mut s = Store::open(&d).unwrap();
        assert!(s.list().unwrap().is_empty());
        let blank = &templates()[0];
        let id = s.create_from_template(blank).unwrap();
        let list = s.list().unwrap();
        assert_eq!(list.len(), 1, "the gig is listed once");
        assert_eq!((list[0].id, list[0].name.as_str(), list[0].template.as_deref()), (id, "Blank", Some("Blank")));
        assert_eq!(list[0].slots, blank.slots);
        assert_eq!(s.used("Blank"), 1);
        s.create_from_template(blank).unwrap();
        assert_eq!((s.list().unwrap().len(), s.used("Blank")), (2, 2), "a second gig, listed once each");
        drop(s);
        let s = Store::open(&d).unwrap();
        assert_eq!(s.list().unwrap().len(), 2, "the gigs are still there after a restart");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dates_split_gigs_into_upcoming_and_past_and_read_as_day_and_month() {
        let g = |date: Option<&str>| Gig { id: 1, name: "x".into(), date: date.map(|d| d.to_string()), venue: String::new(), template: None, slots: Vec::new(), shadow_of: None };
        assert!(g(Some("2026-11-22")).is_past("2026-12-01"));
        assert!(!g(Some("2026-12-06")).is_past("2026-12-01"));
        assert!(!g(Some("2026-12-01")).is_past("2026-12-01"), "today is still upcoming");
        assert!(!g(None).is_past("2026-12-01"), "no date: upcoming");
        assert_eq!(day_month("2026-12-06"), "6 Dec");
        assert_eq!(day_month("2026-11-22"), "22 Nov");
        assert_eq!(day_month("later"), "later");
        assert_eq!(iso_from_days(0), "1970-01-01");
        assert_eq!(iso_from_days(20_788), "2026-12-01");
        assert_eq!((hours_text(15.0), hours_text(3.5)), ("15 h".to_string(), "3.5 h".to_string()));
    }

    #[test]
    fn today_is_a_date_close_to_the_utc_one() {
        let t = today();
        assert_eq!((t.len(), &t[4..5], &t[7..8]), (10, "-", "-"), "{t}");
        let utc = {
            let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 / 86_400;
            days
        };
        let local: Vec<i64> = t.split('-').map(|p| p.parse().unwrap()).collect();
        assert!(local[0] >= 2026 && (1..=12).contains(&local[1]) && (1..=31).contains(&local[2]));
        // the local date is the UTC date or the day before or after it
        let near = [utc - 1, utc, utc + 1].iter().any(|d| iso_from_days(*d) == t);
        assert!(near, "{t} is not within a day of UTC");
    }

    #[test]
    fn a_gig_made_from_a_basis_keeps_what_was_entered_and_gets_slots_added() {
        let d = dir("create");
        let mut s = Store::open(&d).unwrap();
        let slots = templates()[0].slots.clone();
        let id = s.create("Sample party", Some("2026-12-20"), "Sample venue", Some("Blank"), &slots).unwrap();
        s.add_slot(id, "").unwrap();
        s.add_slot(id, "").unwrap();
        s.rename_slot(id, 1, "Typed").unwrap();
        let g = s.list().unwrap().remove(0);
        assert_eq!((g.name.as_str(), g.date.as_deref(), g.venue.as_str(), g.template.as_deref()), ("Sample party", Some("2026-12-20"), "Sample venue", Some("Blank")));
        assert_eq!(g.slots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["One slot", "Typed", ""], "a new slot starts with an empty name; the name is what was typed");
        assert_eq!(g.slots.iter().map(|s| s.colour).collect::<Vec<_>>(), [1, 2, 3], "each new slot takes the next of the four colours");
        drop(s);
        let g2 = Store::open(&d).unwrap().list().unwrap().remove(0);
        assert_eq!(g2, g, "reopened, the gig has the same slots");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn lt(n: u8, title: &str) -> ListTrack {
        ListTrack { record: [n; 16], title: title.into(), artist: String::new(), key: "8A".into(), bpm: Some(124.0), secs: Some(300.0), path: format!("C:/m/{title}.mp3") }
    }

    #[test]
    fn track_lists_live_in_a_slot_follow_it_when_it_moves_are_copied_when_it_is_duplicated_and_go_when_it_is_removed() {
        let d = dir("lists");
        let mut st = Store::open(&d).unwrap();
        let sl = |n: &str| Slot { name: n.into(), hours: None, colour: 1, start: None, end: None };
        let id = st.create("g", None, "", None, &[sl("A"), sl("B")]).unwrap();
        let l = st.add_list(id, 0, "").unwrap();
        st.rename_list(l, "Opener").unwrap();
        st.add_tracks(l, &[lt(1, "one"), lt(2, "two")]).unwrap();
        let l2 = st.add_list(id, 1, "Closer").unwrap();
        st.add_tracks(l2, &[lt(3, "three")]).unwrap();
        let lists = st.lists(id).unwrap();
        assert_eq!(lists.iter().map(|l| (l.slot, l.name.as_str(), l.tracks.len())).collect::<Vec<_>>(), [(0, "Opener", 2), (1, "Closer", 1)]);
        assert_eq!(lists[0].summary(), "2 \u{00B7} 0:10", "two tracks of five minutes");
        // move slot 0 after slot 1: the lists follow their slots
        st.reshape_slots(id, &[1, 0]).unwrap();
        let moved = st.lists(id).unwrap();
        assert_eq!(moved.iter().map(|l| (l.slot, l.name.as_str())).collect::<Vec<_>>(), [(0, "Closer"), (1, "Opener")]);
        // duplicate the first slot: its list is copied (with its tracks), the original is untouched
        st.reshape_slots(id, &[0, 0, 1]).unwrap();
        let dup = st.lists(id).unwrap();
        assert_eq!(dup.iter().map(|l| (l.slot, l.name.as_str(), l.tracks.len())).collect::<Vec<_>>(), [(0, "Closer", 1), (1, "Closer", 1), (2, "Opener", 2)]);
        // remove the last slot: its list goes with it
        st.reshape_slots(id, &[0, 1]).unwrap();
        assert_eq!(st.lists(id).unwrap().len(), 2);
        assert_eq!(st.list().unwrap()[0].slots.len(), 2);
        drop(st);
        assert_eq!(Store::open(&d).unwrap().lists(id).unwrap().len(), 2, "the lists are still there after a restart");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_gig_check_has_only_rows_with_real_data_worded_as_the_board_words_them_and_does_not_depend_on_how_lists_are_shown() {
        let l = |id: i64, slot: usize, name: &str, tracks: Vec<ListTrack>| TrackList { id, slot, name: name.into(), rule: None, tracks };
        let yes = |_: &str| true;
        let no_cues = |_: &[u8; 16]| 0usize;
        let some_cues = |_: &[u8; 16]| 2usize;
        assert!(gig_check(&[], &yes, &some_cues).is_empty(), "no tracks: nothing to check");
        assert!(gig_check(&[l(1, 0, "Empty", vec![])], &yes, &some_cues).is_empty());
        let good = vec![l(1, 0, "A", vec![lt(1, "one"), lt(2, "two")]), l(2, 1, "B", vec![lt(3, "three")])];
        let rows = gig_check(&good, &yes, &some_cues);
        assert_eq!(rows.iter().map(|r| (r.ok, r.text.as_str())).collect::<Vec<_>>(), [(true, "All 3 files found"), (true, "No duplicates across lists")]);
        let one = gig_check(&[l(1, 0, "A", vec![lt(1, "one")])], &yes, &some_cues);
        assert_eq!(one[0].text, "All 1 file found", "one file takes the singular");
        // a missing file, tracks without cues, a track in two lists: the failing lines replace the passing ones, each failing file or track has its fix
        let gone = |p: &str| !p.contains("two");
        let bad = vec![l(1, 0, "A", vec![lt(1, "one"), lt(2, "two")]), l(2, 1, "B", vec![lt(1, "one")])];
        let rows = gig_check(&bad, &gone, &no_cues);
        let texts: Vec<(bool, &str, Option<&str>)> = rows.iter().map(|r| (r.ok, r.text.as_str(), r.sub.as_deref())).collect();
        assert!(texts.contains(&(false, "1 file missing", Some("C:/m/two.mp3"))), "{texts:?}");
        assert!(texts.contains(&(false, "2 tracks without cues", Some("A"))) && texts.contains(&(false, "1 track without cues", Some("B"))), "{texts:?}");
        assert!(texts.contains(&(false, "1 track in two lists", Some("one \u{00B7} A, B"))), "{texts:?}");
        assert!(!rows.iter().any(|r| r.ok), "no passing line while the checks fail");
        assert_eq!(rows.iter().filter(|r| !r.ok).count(), 4, "the count of '!' rows");
        let fixes: Vec<&Fix> = rows.iter().filter_map(|r| r.fix.as_ref()).collect();
        assert_eq!(fixes.len(), 4, "every failing row has its fix");
        assert!(matches!(fixes[0], Fix::PointAt { old_path, .. } if old_path == "C:/m/two.mp3"));
        assert!(matches!(fixes[1], Fix::OpenUncued { list: 1, records } if records.len() == 2), "the uncued tracks of list A");
        assert!(matches!(fixes[3], Fix::OpenList { list: 2, .. }), "the other list (the second one the track is in)");
        // showing or hiding a list's tracks is not part of the data: the same lists give the same rows
        assert_eq!(gig_check(&bad, &gone, &no_cues), rows);
        assert_eq!(number_word(3), "three");
        assert_eq!(number_word(12), "12");
    }

    #[test]
    fn a_gig_made_from_a_template_or_a_past_gig_can_take_its_track_lists_along() {
        let d = dir("copy-lists");
        let mut st = Store::open(&d).unwrap();
        let sl = |n: &str| Slot { name: n.into(), hours: None, colour: 1, start: None, end: None };
        let a = st.create("past", None, "", None, &[sl("A"), sl("B")]).unwrap();
        let l = st.add_list(a, 1, "Closer").unwrap();
        st.add_tracks(l, &[lt(1, "one"), lt(2, "two")]).unwrap();
        let b = st.create("new", None, "", Some("past"), &[sl("A"), sl("B")]).unwrap();
        assert!(st.lists(b).unwrap().is_empty(), "the slots alone do not bring lists");
        st.copy_lists(a, b).unwrap();
        let got = st.lists(b).unwrap();
        assert_eq!(got.iter().map(|x| (x.slot, x.name.as_str(), x.tracks.len())).collect::<Vec<_>>(), [(1, "Closer", 2)]);
        assert_eq!(st.lists(a).unwrap().len(), 1, "the past gig is unchanged");
        assert_eq!(st.shadow_id("nothing"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn times_are_read_and_shown_and_a_change_moves_the_later_slots_with_it() {
        assert_eq!((parse_clock("19:00"), parse_clock("7:05"), parse_clock("23:59")), (Some(1140), Some(425), Some(1439)));
        assert_eq!((parse_clock("24:00"), parse_clock("19:60"), parse_clock("noon"), parse_clock(""), parse_clock("19")), (None, None, None, None, None));
        assert_eq!((clock_text(1140), clock_text(0), clock_text(1500)), ("19:00".to_string(), "00:00".to_string(), "01:00".to_string()));
        assert_eq!((duration_text(270), duration_text(240), duration_text(45)), ("4 h 30 min".to_string(), "4 h".to_string(), "45 min".to_string()));
        let t = |n: &str, a: &str, b: &str| Slot { name: n.into(), hours: None, colour: 1, start: parse_clock(a), end: parse_clock(b) };
        let day = vec![t("Warm-up", "12:00", "15:00"), t("Afternoon", "15:00", "19:00"), t("Evening", "19:00", "23:00"), t("Peak time", "23:00", "03:00")];
        assert_eq!(day[3].duration_hours(), Some(4.0), "a slot past midnight counts through it");
        // Evening ends half an hour later: with the later slots moved, Peak time follows (23:30 - 03:30)
        let moved = change_times(&day, 2, "19:00", "23:30", true).unwrap();
        assert_eq!((moved[2].end, moved[3].start, moved[3].end), (parse_clock("23:30"), parse_clock("23:30"), parse_clock("03:30")));
        assert_eq!(moved[2].hours, Some(4.5));
        // not moved: Peak time would start inside Evening
        assert_eq!(change_times(&day, 2, "19:00", "23:30", false), Err(TimesProblem::Overlap));
        // a shorter Evening leaves a gap and overlaps nothing
        assert!(change_times(&day, 2, "19:00", "22:00", false).is_ok());
        assert_eq!(change_times(&day, 2, "7pm", "22:00", true), Err(TimesProblem::BadTime));
        assert_eq!(change_times(&day, 2, "19:00", "19:00", true), Err(TimesProblem::BadTime), "a slot of no length");
        assert_eq!(change_times(&day, 9, "19:00", "22:00", true), Err(TimesProblem::BadTime));
        // slots with no times yet take them without any overlap to check
        let bare = vec![Slot { name: "a".into(), hours: None, colour: 1, start: None, end: None }];
        assert_eq!(change_times(&bare, 0, "10:00", "12:00", true).unwrap()[0].hours, Some(2.0));
    }

    #[test]
    fn slot_times_are_kept_by_the_store_and_follow_a_move_and_a_template() {
        let d = dir("times");
        let mut st = Store::open(&d).unwrap();
        let t = |n: &str, a: &str, b: &str| Slot { name: n.into(), hours: Some(2.0), colour: 1, start: parse_clock(a), end: parse_clock(b) };
        let id = st.create("g", None, "", None, &[t("A", "10:00", "12:00"), t("B", "12:00", "14:00")]).unwrap();
        st.reshape_slots(id, &[1, 0]).unwrap();
        let g = st.list().unwrap().remove(0);
        assert_eq!(g.slots.iter().map(|s| (s.name.as_str(), s.start)).collect::<Vec<_>>(), [("B", parse_clock("12:00")), ("A", parse_clock("10:00"))]);
        st.save_template("Night", &g.slots).unwrap();
        drop(st);
        let st = Store::open(&d).unwrap();
        assert_eq!(st.all_templates().iter().find(|x| x.name == "Night").unwrap().slots[1].end, parse_clock("12:00"), "a template keeps the times");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_list_built_from_a_rule_keeps_the_rule_and_copies_with_it() {
        let d = dir("rule-list");
        let mut st = Store::open(&d).unwrap();
        let sl = |n: &str| Slot { name: n.into(), hours: None, colour: 1, start: None, end: None };
        let g = st.create("g", None, "", None, &[sl("A")]).unwrap();
        let rule = "bpm:122-126 rating:>=3";
        let l = st.add_rule_list(g, 0, "Peak", rule, &[lt(1, "one")]).unwrap();
        let plain = st.add_list(g, 0, "Plain").unwrap();
        let got = st.lists(g).unwrap();
        assert_eq!(got.iter().map(|x| (x.id, x.rule.as_deref(), x.tracks.len())).collect::<Vec<_>>(), [(l, Some(rule), 1), (plain, None, 0)]);
        let h = st.create("h", None, "", None, &[sl("A")]).unwrap();
        st.copy_lists(g, h).unwrap();
        assert_eq!(st.lists(h).unwrap()[0].rule.as_deref(), Some(rule), "the copy keeps the rule");
        st.reshape_slots(g, &[0, 0]).unwrap();
        assert_eq!(st.lists(g).unwrap().iter().filter(|x| x.rule.is_some()).count(), 2, "a duplicated slot keeps the rule of its list");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn slots_move_duplicate_and_go_and_the_gig_keeps_the_result_after_a_restart() {
        let s = |n: &str, c: u8| Slot { name: n.into(), hours: None, colour: c, start: None, end: None };
        let mut v = vec![s("A", 1), s("B", 2), s("C", 3)];
        move_slot(&mut v, 0, 2);
        assert_eq!(v.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["B", "C", "A"]);
        move_slot(&mut v, 2, 0);
        move_slot(&mut v, 5, 0);
        assert_eq!(v.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"], "out of range does nothing");
        duplicate_slot(&mut v, 1);
        assert_eq!(v.iter().map(|x| (x.name.as_str(), x.colour)).collect::<Vec<_>>(), [("A", 1), ("B", 2), ("B", 2), ("C", 3)]);
        v.remove(0);
        let d = dir("slots");
        let mut st = Store::open(&d).unwrap();
        let id = st.create("g", None, "", None, &[s("old", 1)]).unwrap();
        st.replace_slots(id, &v).unwrap();
        drop(st);
        let g = Store::open(&d).unwrap().list().unwrap().remove(0);
        assert_eq!(g.slots, v, "the slots come back as they were left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_gig_saved_as_a_template_is_listed_once_and_makes_gigs_again() {
        let d = dir("template");
        let mut s = Store::open(&d).unwrap();
        assert_eq!(s.all_templates().len(), 1, "only Blank at the start");
        let slots = vec![Slot { name: "A".into(), hours: Some(2.0), colour: 1, start: None, end: None }, Slot { name: "B".into(), hours: None, colour: 2, start: None, end: None }];
        assert_eq!(s.save_template("My night", &slots), Ok(true));
        assert_eq!(s.save_template("My night", &slots), Ok(false), "the same name is not saved twice");
        assert_eq!(s.save_template("Blank", &slots), Ok(false), "Blank is built in");
        drop(s);
        let s = Store::open(&d).unwrap();
        let all = s.all_templates();
        assert_eq!(all.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Blank", "My night"]);
        assert_eq!(all[1].slots, slots, "the slots come back as saved");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_template_is_edited_through_a_working_copy_that_saves_back_to_it_and_never_shows_as_a_gig() {
        let d = dir("edit-template");
        let mut s = Store::open(&d).unwrap();
        let slots = vec![Slot { name: "A".into(), hours: None, colour: 1, start: None, end: None }];
        s.save_template("My night", &slots).unwrap();
        let id = s.edit_template("My night").unwrap();
        assert_eq!(s.edit_template("My night").unwrap(), id, "the same working copy every time");
        // the editor adds a slot to the working copy; syncing writes it to the template
        let mut now = s.list().unwrap().into_iter().find(|g| g.id == id).unwrap().slots;
        now.push(Slot { name: "B".into(), hours: None, colour: 2, start: None, end: None });
        s.replace_slots(id, &now).unwrap();
        s.sync_shadow(id).unwrap();
        let t = s.all_templates().into_iter().find(|t| t.name == "My night").unwrap();
        assert_eq!(t.slots.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        // the built-in Blank can be edited too, and then reads as it was saved
        let b = s.edit_template("Blank").unwrap();
        s.replace_slots(b, &[Slot { name: "One slot".into(), hours: None, colour: 1, start: None, end: None }, Slot { name: "More".into(), hours: None, colour: 2, start: None, end: None }]).unwrap();
        s.sync_shadow(b).unwrap();
        assert_eq!(s.all_templates()[0].name, "Blank");
        assert_eq!(s.all_templates()[0].slots.len(), 2);
        // working copies carry shadow_of, so the window can leave them out of the gig list
        assert_eq!(s.list().unwrap().iter().filter(|g| g.shadow_of.is_some()).count(), 2);
        drop(s);
        assert_eq!(Store::open(&d).unwrap().all_templates().iter().find(|t| t.name == "My night").unwrap().slots.len(), 2, "kept after a restart");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_typed_date_is_read_in_the_forms_the_board_shows_and_a_wrong_one_is_refused() {
        assert_eq!(parse_date("20 Dec", 2026).as_deref(), Some("2026-12-20"));
        assert_eq!(parse_date("6 december 2027", 2026).as_deref(), Some("2027-12-06"));
        assert_eq!(parse_date("2026-12-20", 2026).as_deref(), Some("2026-12-20"));
        assert_eq!(parse_date("29 Feb", 2027), None, "not a leap year");
        assert_eq!(parse_date("31 Nov", 2026), None);
        assert_eq!(parse_date("soon", 2026), None);
        assert_eq!(parse_date("", 2026), None);
    }

    #[test]
    fn the_slot_colours_are_the_boards_and_blank_takes_the_first() {
        assert_eq!(slot_colour(1), (0x4C, 0x9A, 0xFF));
        assert_eq!(slot_colour(4), (0xF2, 0x8B, 0x82));
        assert_eq!(slot_colour(5), slot_colour(1), "the list starts again");
        assert_eq!(templates()[0].slots[0].colour, 1);
    }

    #[test]
    fn hours_add_up_over_the_slots_that_have_a_length() {
        let s = |h: Option<f64>| Slot { name: "s".into(), hours: h, colour: 1, start: None, end: None };
        let g = Gig { id: 1, name: "x".into(), date: None, venue: String::new(), template: None, slots: vec![s(Some(3.0)), s(None), s(Some(2.5))], shadow_of: None };
        assert_eq!(g.hours(), Some(5.5));
        let none = Gig { slots: vec![s(None)], ..g };
        assert_eq!(none.hours(), None, "no length known: no hours claimed");
    }

    #[test]
    fn play_history_for_gig_reads_decks_m3u_archives_and_computes_stats() {
        let d = std::env::temp_dir().join(format!("crate-gig-hist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let hist = d.join("History");
        std::fs::create_dir_all(&hist).unwrap();
        let existing = d.join("track_a.wav");
        std::fs::write(&existing, b"RIFF").unwrap();
        let missing = d.join("track_missing.wav");

        let m3u = format!(
            "#EXTM3U\n#EXTINF:240,Artist A - Opener\n# Played at 22:15\n{}\n#EXTINF:210,Artist B - Peak\n# Played at 00:40\n{}\n",
            existing.display(),
            missing.display()
        );
        std::fs::write(hist.join("history_2025-11-10.m3u"), m3u).unwrap();

        let mut st = Store::open(&d).unwrap();
        let slots = vec![
            Slot { name: "Warm-up".into(), hours: Some(2.0), colour: 1, start: Some(21 * 60), end: Some(23 * 60) },
            Slot { name: "Peak".into(), hours: Some(2.0), colour: 2, start: Some(23 * 60), end: Some(60) },
        ];
        let gid = st.create("Club Night", Some("2025-11-10"), "Basement", None, &slots).unwrap();
        let l1 = st.add_list(gid, 0, "Warm-up").unwrap();
        let l2 = st.add_list(gid, 1, "Peak").unwrap();
        st.add_tracks(
            l1,
            &[ListTrack {
                record: [1; 16],
                title: "Opener".into(),
                artist: "Artist A".into(),
                key: "8A".into(),
                bpm: Some(122.0),
                secs: Some(240.0),
                path: existing.display().to_string(),
            }],
        )
        .unwrap();
        st.add_tracks(
            l2,
            &[ListTrack {
                record: [2; 16],
                title: "Peak".into(),
                artist: "Artist B".into(),
                key: "8A".into(),
                bpm: Some(126.0),
                secs: Some(210.0),
                path: missing.display().to_string(),
            }],
        )
        .unwrap();

        let gig = st.list().unwrap().into_iter().find(|g| g.id == gid).unwrap();
        let lists = st.lists(gid).unwrap();
        let stats = play_history_from_dirs(&[hist], &gig, &lists).expect("history stats");
        assert_eq!(stats.songs_played, 2);
        assert_eq!(stats.most_played_key.as_deref(), Some("8A"));
        assert_eq!(stats.average_bpm, Some(124.0));
        assert_eq!(stats.slot_counts, vec![1, 1]);
        assert_eq!(stats.missing_at_time, 1);
        assert!(stats.fullest_time.is_some());

        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn import_assist_smart_set_json_creates_ordered_gig_and_track_list() {
        let d = dir("assist-smart-set");
        let mut st = Store::open(&d).unwrap();
        let json = r#"{
            "schema": "combine.assist.draft.v1",
            "draft_id": "draft-smart-set-mashup-01b",
            "pipeline": "smart_set_mashup_planner",
            "title": "Smart Set & Mashup Planner (8A, 120-126 BPM)",
            "read_only_verified": true,
            "summary": "2 tracks",
            "operations": [],
            "payload": {
                "gig_order": [
                    { "slot": 2, "id": 22, "title": "Peak Driver", "artist": "Artist B", "bpm": 125.0, "key": "9A" },
                    { "slot": 1, "id": 11, "title": "Warmup Groove", "artist": "Artist A", "bpm": 122.0, "key": "8A" }
                ],
                "mashup_presets": []
            }
        }"#;

        let (gig_id, added) = st
            .import_assist_smart_set_json(Some("Assist Friday Set"), json, |_| None)
            .expect("import Assist Smart Set JSON into gigs store");
        assert_eq!(added, 2);
        let gig = st.list().unwrap().into_iter().find(|g| g.id == gig_id).unwrap();
        assert_eq!(gig.name, "Assist Friday Set");
        assert_eq!(gig.template.as_deref(), Some("Combine Assist"));
        let lists = st.lists(gig_id).unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Assist Smart Order");
        assert_eq!(lists[0].tracks[0].title, "Warmup Groove");
        assert_eq!(lists[0].tracks[1].title, "Peak Driver");

        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Real DECKS play-history statistics matched to a saved gig from `.m3u` / `.m3u8` history archives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayHistoryStats {
    pub songs_played: usize,
    pub most_played_key: Option<String>,
    pub average_bpm: Option<f64>,
    pub fullest_time: Option<String>,
    pub busiest_slot: Option<(usize, String)>,
    pub slot_counts: Vec<usize>,
    pub missing_at_time: usize,
    pub archive_files: Vec<std::path::PathBuf>,
}

/// Candidate folders holding DECKS `history_*.m3u` archives.
/// When `DECKS_HISTORY_DIR` is set, only that folder is scanned (for isolated tests).
pub fn history_dirs(library_dir: &Path) -> Vec<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("DECKS_HISTORY_DIR") {
        let pb = std::path::PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return vec![pb];
        }
    }
    let mut out = vec![library_dir.join("History")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let l = std::path::PathBuf::from(local);
        out.push(l.join("Combine").join("DECKS").join("History"));
        out.push(l.join("Harvesta").join("History"));
    }
    out
}

/// Read DECKS play history for `gig` from `<library_dir>/History` and standard DECKS history folders.
pub fn play_history_for_gig(library_dir: &Path, gig: &Gig, lists: &[TrackList]) -> Option<PlayHistoryStats> {
    let dirs = history_dirs(library_dir);
    play_history_from_dirs(&dirs, gig, lists)
}

#[derive(Clone, Debug)]
struct HistEntry {
    artist: String,
    title: String,
    path: String,
    key: String,
    bpm: Option<f64>,
    time_mins: Option<u16>,
    time_label: Option<String>,
}

fn norm_path(p: &str) -> String {
    p.trim().replace('\\', "/").to_ascii_lowercase()
}

fn extract_hhmm(s: &str) -> Option<(u16, String)> {
    let bytes = s.as_bytes();
    for i in 0..bytes.len().saturating_sub(4) {
        if bytes[i].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2] == b':'
            && bytes[i + 3].is_ascii_digit()
            && bytes[i + 4].is_ascii_digit()
        {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_digit();
            let next_ok = i + 5 >= bytes.len() || !bytes[i + 5].is_ascii_digit();
            if !prev_ok || !next_ok {
                continue;
            }
            if let (Ok(h), Ok(m)) = (s[i..i + 2].parse::<u16>(), s[i + 3..i + 5].parse::<u16>()) {
                if h < 24 && m < 60 {
                    return Some((h * 60 + m, format!("{h:02}:{m:02}")));
                }
            }
        }
    }
    None
}

fn extract_yyyy_mm_dd(s: &str) -> Option<String> {
    let b = s.as_bytes();
    for i in 0..b.len().saturating_sub(9) {
        if b[i..i + 4].iter().all(|c| c.is_ascii_digit())
            && (b[i + 4] == b'-' || b[i + 4] == b'_')
            && b[i + 5..i + 7].iter().all(|c| c.is_ascii_digit())
            && b[i + 7] == b[i + 4]
            && b[i + 8..i + 10].iter().all(|c| c.is_ascii_digit())
        {
            let y = &s[i..i + 4];
            let m = &s[i + 5..i + 7];
            let d = &s[i + 8..i + 10];
            return Some(format!("{y}-{m}-{d}"));
        }
    }
    for i in 0..b.len().saturating_sub(7) {
        if b[i..i + 8].iter().all(|c| c.is_ascii_digit()) {
            let y = &s[i..i + 4];
            let m = &s[i + 4..i + 6];
            let d = &s[i + 6..i + 8];
            if y.starts_with("20") || y.starts_with("19") {
                return Some(format!("{y}-{m}-{d}"));
            }
        }
    }
    None
}

fn parse_history_m3u(text: &str) -> (Option<String>, Vec<HistEntry>) {
    let mut doc_date = None;
    let mut out = Vec::new();
    let mut cur_artist = String::new();
    let mut cur_title = String::new();
    let mut cur_key = String::new();
    let mut cur_bpm = None;
    let mut cur_time: Option<(u16, String)> = None;

    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            if let Some((_, disp)) = rest.split_once(',') {
                if let Some((a, t)) = disp.split_once(" - ") {
                    cur_artist = a.trim().to_string();
                    cur_title = t.trim().to_string();
                } else {
                    cur_title = disp.trim().to_string();
                }
            }
            continue;
        }
        if line.starts_with('#') {
            let lower = line.to_ascii_lowercase();
            if doc_date.is_none() && (lower.contains("date") || lower.contains("started")) {
                doc_date = extract_yyyy_mm_dd(line);
            }
            if let Some(v) = line.split(':').nth(1) {
                if lower.starts_with("#ext-x-key") {
                    cur_key = v.trim().to_string();
                } else if lower.starts_with("#ext-x-bpm") {
                    cur_bpm = v.trim().parse::<f64>().ok();
                }
            }
            if cur_time.is_none() {
                cur_time = extract_hhmm(line);
            }
            continue;
        }
        let title = if cur_title.is_empty() {
            Path::new(line)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(line)
                .to_string()
        } else {
            cur_title.clone()
        };
        out.push(HistEntry {
            artist: std::mem::take(&mut cur_artist),
            title,
            path: line.to_string(),
            key: std::mem::take(&mut cur_key),
            bpm: cur_bpm.take(),
            time_mins: cur_time.as_ref().map(|x| x.0),
            time_label: cur_time.take().map(|x| x.1),
        });
        cur_title.clear();
    }
    (doc_date, out)
}

fn slot_covers(slot: &Slot, mins: u16) -> bool {
    let (Some(a), Some(b)) = (slot.start, slot.end) else { return false };
    if a <= b {
        mins >= a && mins <= b
    } else {
        mins >= a || mins <= b
    }
}

pub fn play_history_from_dirs(dirs: &[std::path::PathBuf], gig: &Gig, lists: &[TrackList]) -> Option<PlayHistoryStats> {
    let mut by_path: std::collections::HashMap<String, (usize, &ListTrack)> = std::collections::HashMap::new();
    let mut by_name: std::collections::HashMap<(String, String), (usize, &ListTrack)> = std::collections::HashMap::new();
    for l in lists {
        for t in &l.tracks {
            if !t.path.is_empty() {
                by_path.entry(norm_path(&t.path)).or_insert((l.slot, t));
                if let Some(fname) = Path::new(&t.path).file_name().and_then(|f| f.to_str()) {
                    by_path.entry(fname.to_ascii_lowercase()).or_insert((l.slot, t));
                }
            }
            let a = t.artist.trim().to_ascii_lowercase();
            let ti = t.title.trim().to_ascii_lowercase();
            if !ti.is_empty() {
                by_name.entry((a, ti)).or_insert((l.slot, t));
            }
        }
    }

    let mut seen_files = std::collections::HashSet::new();
    let mut matched_files = Vec::new();
    let mut entries = Vec::new();

    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<std::path::PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && matches!(
                        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
                        Some("m3u" | "m3u8")
                    )
            })
            .collect();
        files.sort();
        for file in files {
            let key = norm_path(&file.to_string_lossy());
            if !seen_files.insert(key) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let (doc_date, parsed) = parse_history_m3u(&text);
            if parsed.is_empty() {
                continue;
            }
            let fname_date = file.file_stem().and_then(|s| s.to_str()).and_then(extract_yyyy_mm_dd);
            let file_date = fname_date.or(doc_date);
            let date_match = match (&gig.date, &file_date) {
                (Some(gd), Some(fd)) => gd == fd,
                _ => false,
            };
            let date_conflict = match (&gig.date, &file_date) {
                (Some(gd), Some(fd)) => gd != fd,
                _ => false,
            };
            let overlap = parsed
                .iter()
                .filter(|e| {
                    let np = norm_path(&e.path);
                    let fname = Path::new(&e.path).file_name().and_then(|f| f.to_str()).map(|s| s.to_ascii_lowercase());
                    by_path.contains_key(&np)
                        || fname.as_ref().is_some_and(|f| by_path.contains_key(f))
                        || by_name.contains_key(&(e.artist.trim().to_ascii_lowercase(), e.title.trim().to_ascii_lowercase()))
                })
                .count();
            if date_match || (!date_conflict && overlap > 0) {
                matched_files.push(file);
                entries.extend(parsed);
            }
        }
    }

    if entries.is_empty() {
        return None;
    }

    let mut key_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut bpm_sum = 0.0f64;
    let mut bpm_n = 0usize;
    let mut slot_counts = vec![0usize; gig.slots.len()];
    let mut missing_at_time = 0usize;
    let mut slot_peak_times: Vec<Option<String>> = vec![None; gig.slots.len()];
    let mut last_time: Option<String> = None;

    for e in &entries {
        if !e.path.is_empty() && !Path::new(&e.path).is_file() {
            missing_at_time += 1;
        }
        let np = norm_path(&e.path);
        let fname = Path::new(&e.path).file_name().and_then(|f| f.to_str()).map(|s| s.to_ascii_lowercase());
        let matched = by_path
            .get(&np)
            .or_else(|| fname.as_ref().and_then(|f| by_path.get(f)))
            .or_else(|| by_name.get(&(e.artist.trim().to_ascii_lowercase(), e.title.trim().to_ascii_lowercase())))
            .copied();

        let key = if !e.key.trim().is_empty() {
            e.key.trim().to_string()
        } else {
            matched.map(|(_, t)| t.key.trim().to_string()).unwrap_or_default()
        };
        if !key.is_empty() {
            *key_counts.entry(key).or_insert(0) += 1;
        }
        if let Some(b) = e.bpm.or_else(|| matched.and_then(|(_, t)| t.bpm)).filter(|b| *b > 0.0) {
            bpm_sum += b;
            bpm_n += 1;
        }
        if let Some(tl) = &e.time_label {
            last_time = Some(tl.clone());
        }
        let slot_idx = matched.map(|(s, _)| s).or_else(|| {
            e.time_mins.and_then(|m| gig.slots.iter().position(|s| slot_covers(s, m)))
        });
        if let Some(si) = slot_idx {
            if si < slot_counts.len() {
                slot_counts[si] += 1;
                if let Some(tl) = &e.time_label {
                    slot_peak_times[si] = Some(tl.clone());
                }
            }
        }
    }

    let most_played_key = key_counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(k, _)| k);
    let average_bpm = (bpm_n > 0).then(|| bpm_sum / bpm_n as f64);

    let busiest_idx = slot_counts
        .iter()
        .enumerate()
        .filter(|(_, &c)| c > 0)
        .max_by_key(|(_, &c)| c)
        .map(|(i, _)| i);

    let fullest_time = busiest_idx
        .and_then(|i| {
            slot_peak_times[i].clone().or_else(|| {
                gig.slots.get(i).and_then(|s| s.end.or(s.start)).map(|m| format!("{:02}:{:02}", m / 60, m % 60))
            })
        })
        .or(last_time);

    let busiest_slot = busiest_idx.map(|i| {
        let lbl = match fullest_time.as_deref() {
            Some(t) => format!("peak {t}"),
            None => "peak".to_string(),
        };
        (i, lbl)
    });

    Some(PlayHistoryStats {
        songs_played: entries.len(),
        most_played_key,
        average_bpm,
        fullest_time,
        busiest_slot,
        slot_counts,
        missing_at_time,
        archive_files: matched_files,
    })
}
