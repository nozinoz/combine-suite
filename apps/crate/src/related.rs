//! Related tracks: how well another song of the library fits a given one for mixing, from the library's own tempo and key (no audio similarity is claimed).
//! The percent is half key and half tempo: the same key, or one next to it on the wheel (same mode, or the relative key), mixes; a tempo within half a
//! percent is perfect and falls away to nothing at 8 %. Half and double time count a little less. Used by the Mashup page (partners suggested) and Organise.
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, Row, SortKey};

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub uid: [u8; 16],
    pub title: String,
    pub artist: String,
    pub key: String,
    pub bpm: f64,
    pub percent: u32,
}

/// 0..1: how well two keys mix, on the Camelot wheel: the same key, the relative key (same number), and the next numbers either way.
fn key_score(a: &str, b: &str) -> Option<f64> {
    let ((ap, am), (bp, bm)) = (crate::keys::parse(a)?, crate::keys::parse(b)?);
    let (an, bn) = (crate::keys::camelot(ap, am) as i32, crate::keys::camelot(bp, bm) as i32);
    let d = (an - bn).rem_euclid(12);
    let d = d.min(12 - d);
    Some(match (d, am == bm) {
        (0, true) => 1.0,
        (0, false) => 0.9,
        (1, true) => 0.85,
        (2, true) => 0.5,
        (1, false) => 0.35,
        _ => 0.0,
    })
}

/// 0..1: how well two tempos mix (a tempo ratio near 1, or near 2 or 1/2 with a small penalty).
fn tempo_score(a: f64, b: f64) -> f64 {
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    let one = |r: f64| {
        let d = (r - 1.0).abs();
        if d <= 0.005 {
            1.0
        } else {
            (1.0 - (d - 0.005) / 0.075).clamp(0.0, 1.0)
        }
    };
    one(b / a).max(0.9 * one(b / (a * 2.0))).max(0.9 * one(b / (a / 2.0)))
}

/// The percent match of a song with a given tempo and key; None when the song has no tempo or no readable key.
pub fn percent(bpm_a: f64, key_a: &str, bpm_b: f64, key_b: &str) -> Option<u32> {
    if bpm_a <= 0.0 || bpm_b <= 0.0 {
        return None;
    }
    let k = key_score(key_a, key_b)?;
    Some((100.0 * (0.55 * k + 0.45 * tempo_score(bpm_a, bpm_b))).round() as u32)
}

/// The best `n` matches among `rows` for a song (not the song itself), best first.
pub fn suggest(rows: &[Row], skip: &[u8; 16], bpm: f64, key: &str, n: usize) -> Vec<Match> {
    let mut v: Vec<Match> = rows
        .iter()
        .filter(|r| &r.uid != skip)
        .filter_map(|r| {
            let (b, k) = (r.bpm?, r.key.clone()?);
            let p = percent(bpm, key, b, &k)?;
            Some(Match { uid: r.uid, title: r.title.clone().unwrap_or_default(), artist: r.artist.clone().unwrap_or_default(), key: k, bpm: b, percent: p })
        })
        .collect();
    v.sort_by(|a, b| b.percent.cmp(&a.percent).then(a.title.cmp(&b.title)));
    v.truncate(n);
    v
}

/// The library's songs with the columns the match needs (read only; up to 20,000 songs).
pub fn library_rows(h: &combine_library::LibraryHandle) -> Vec<Row> {
    let q = ListQuery {
        sort: SortKey::Title,
        dir: Dir::Asc,
        after: None,
        limit: Some(20_000),
        filter: Filter::default(),
        columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Length, Column::Key, Column::Bpm, Column::Path, Column::Colour]),
    };
    h.list_page(q).map(|p| p.rows).unwrap_or_default()
}

thread_local! {
    static CACHE: std::cell::RefCell<Option<(std::time::Instant, std::sync::Arc<Vec<Row>>)>> = const { std::cell::RefCell::new(None) };
}

/// The library's songs for the match, read again every 30 seconds (or after `forget`), not every frame.
pub fn cached_rows(h: &combine_library::LibraryHandle) -> std::sync::Arc<Vec<Row>> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|(at, _)| at.elapsed() > std::time::Duration::from_secs(30)) {
            *c = Some((std::time::Instant::now(), std::sync::Arc::new(library_rows(h))));
        }
        c.as_ref().map(|(_, r)| r.clone()).unwrap_or_default()
    })
}

/// The next `cached_rows` reads the library again (after a change to a song).
pub fn forget() {
    CACHE.with(|c| *c.borrow_mut() = None);
}

/// A text search of the library (title or artist), up to `limit` songs.
pub fn search(h: &combine_library::LibraryHandle, text: &str, limit: usize) -> Vec<Row> {
    let q = ListQuery {
        sort: SortKey::Title,
        dir: Dir::Asc,
        after: None,
        limit: Some(limit),
        filter: Filter { text: Some(text.to_string()).filter(|t| !t.trim().is_empty()), ..Default::default() },
        columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Length, Column::Key, Column::Bpm, Column::Path, Column::Colour]),
    };
    h.list_page(q).map(|p| p.rows).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_key_and_tempo_is_a_full_match_and_far_keys_and_tempos_are_not() {
        assert_eq!(percent(124.0, "8A", 124.0, "8A"), Some(100));
        let near = percent(124.0, "8A", 126.0, "9A").unwrap();
        assert!(near > 80 && near < 100, "{near}");
        assert!(percent(124.0, "8A", 140.0, "3B").unwrap() < 20);
        assert_eq!(percent(0.0, "8A", 124.0, "8A"), None);
        assert_eq!(percent(124.0, "8A", 124.0, "no key"), None);
        let half = percent(124.0, "8A", 62.0, "8A").unwrap();
        assert!(half > 90 && half < 100, "half time counts a little less: {half}");
    }

    #[test]
    fn the_best_matches_come_first_and_the_song_itself_is_left_out() {
        let row = |n: u8, bpm: f64, key: &str| Row { uid: [n; 16], rev: 0, title: Some(format!("t{n}")), artist: None, album: None, bpm: Some(bpm), key: Some(key.into()), rating: None, date_added: None, year: None, length_s: None, last_played: None, play_count: None, path: None, cues: None, comment: None, genre: None, colour: None };
        let rows = vec![row(1, 124.0, "8A"), row(2, 140.0, "2B"), row(3, 125.0, "8A"), row(4, 124.0, "9A")];
        let s = suggest(&rows, &[1; 16], 124.0, "8A", 3);
        assert_eq!(s.iter().map(|m| m.uid[0]).collect::<Vec<_>>(), vec![3, 4, 2]);
    }
}
