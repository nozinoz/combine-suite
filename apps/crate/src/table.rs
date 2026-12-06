//! The track table: pages of rows from a source behind the library service's query types (ListQuery / Page / Cursor), so the real service
//! slots in when its query calls land. `Synthetic` is the stand-in: made-up songs only, never anyone's music. The table loads one page at
//! a time and the next as the user scrolls, so it never holds more than has been shown.
pub use combine_library::api::{Column, Dir};
use combine_library::api::{ColumnSet, Cursor, Filter, ListQuery, Page, Row, SortKey, PAGE_DEFAULT};
use std::collections::HashMap;
use std::sync::Mutex;


pub trait TrackSource: Send + Sync {
    fn page(&self, q: &ListQuery) -> Result<Page, String>;
    fn count(&self, f: &Filter) -> Result<u64, String>;
    /// Which of these songs have tags edited in Crate only (the amber mark). A source with no edits says none.
    fn edited(&self, _uids: &[[u8; 16]]) -> HashMap<[u8; 16], Vec<Column>> {
        HashMap::new()
    }
}

/// Every column sorts except the two that are not a sortable value (cue count and comment).
pub fn sort_key(c: Column) -> Option<SortKey> {
    match c {
        Column::Title => Some(SortKey::Title),
        Column::Artist => Some(SortKey::Artist),
        Column::Album => Some(SortKey::Album),
        Column::Bpm => Some(SortKey::Bpm),
        Column::Key => Some(SortKey::Key),
        Column::Rating => Some(SortKey::Rating),
        Column::DateAdded => Some(SortKey::DateAdded),
        Column::Year => Some(SortKey::Year),
        Column::Length => Some(SortKey::Length),
        Column::LastPlayed => Some(SortKey::LastPlayed),
        Column::PlayCount => Some(SortKey::PlayCount),
        Column::Path => Some(SortKey::Path),
        Column::Genre => Some(SortKey::Genre),
        Column::Colour => Some(SortKey::Colour),
        Column::Cues | Column::Comment => None,
    }
}

pub fn title(c: Column) -> &'static str {
    match c {
        Column::Title => "Title",
        Column::Artist => "Artist",
        Column::Album => "Album",
        Column::Bpm => "BPM",
        Column::Key => "Key",
        Column::Rating => "Rating",
        Column::DateAdded => "Added",
        Column::Year => "Year",
        Column::Length => "Time",
        Column::LastPlayed => "Last played",
        Column::PlayCount => "Plays",
        Column::Path => "Path",
        Column::Cues => "Cues",
        Column::Comment => "Comment",
        Column::Genre => "Genre",
        Column::Colour => "Colour",
    }
}

/// The Library board's default List: Title, Artist, BPM, Key, Time, Genre, Rating (the "#" and "Status" columns and the colour tick are drawn by the page).
pub const BOARD_COLUMNS: [Column; 7] = [Column::Title, Column::Artist, Column::Bpm, Column::Key, Column::Length, Column::Genre, Column::Rating];

pub const ALL_COLUMNS: [Column; 16] = [
    Column::Genre,
    Column::Colour,
    Column::Title,
    Column::Artist,
    Column::Album,
    Column::Bpm,
    Column::Key,
    Column::Rating,
    Column::Length,
    Column::Year,
    Column::DateAdded,
    Column::LastPlayed,
    Column::PlayCount,
    Column::Cues,
    Column::Comment,
    Column::Path,
];

pub fn cell(r: &Row, c: Column) -> String {
    let s = |o: &Option<String>| o.clone().unwrap_or_default();
    match c {
        Column::Title => s(&r.title),
        Column::Artist => s(&r.artist),
        Column::Album => s(&r.album),
        Column::Bpm => r.bpm.map(|b| format!("{b:.0}")).unwrap_or_default(),
        Column::Key => crate::keys::show(r.key.as_deref().unwrap_or("")),
        Column::Rating => r.rating.map(|n| "★".repeat(n.clamp(0, 5) as usize)).unwrap_or_default(),
        Column::DateAdded => r.date_added.map(|d| d.to_string()).unwrap_or_default(),
        Column::Year => r.year.map(|y| y.to_string()).unwrap_or_default(),
        Column::Length => r.length_s.map(|l| format!("{}:{:02}", l as u64 / 60, l as u64 % 60)).unwrap_or_default(),
        Column::LastPlayed => r.last_played.map(|d| d.to_string()).unwrap_or_default(),
        Column::PlayCount => r.play_count.map(|n| n.to_string()).unwrap_or_default(),
        Column::Path => s(&r.path),
        Column::Cues => r.cues.map(|n| n.to_string()).unwrap_or_default(),
        Column::Comment => s(&r.comment),
        Column::Genre => s(&r.genre),
        Column::Colour => r.colour.map(|c| c.to_string()).unwrap_or_default(),
    }
}

/// The table's state: what is asked for and what has been loaded so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Playlist(i64),
    Rule(String),
}

pub struct Table {
    pub columns: Vec<Column>,
    pub sort: SortKey,
    pub dir: Dir,
    pub search: String,
    /// tags Alt-clicked in the MyTag panel, as search terms (all of them must hold)
    pub tag_filter: Vec<String>,
    /// the Columns view's choices, as search terms (all of them must hold)
    pub col_terms: Vec<String>,
    /// the tag the MyTag panel's filter box names right now
    pub typed_tag: Option<String>,
    /// what the table is showing: the whole library, one playlist (a folder means all lists under it) or a smart list's rule
    pub scope: Scope,
    pub rows: Vec<Row>,
    /// the shown songs' tags edited in Crate only
    pub edited: HashMap<[u8; 16], Vec<Column>>,
    /// the pages loaded so far: (first row, the cursor the page was asked from, its row count), so one page can be asked again
    pages: Vec<(usize, Option<Cursor>, usize)>,
    pub total: Option<u64>,
    next: Option<Cursor>,
    exhausted: bool,
    pub error: Option<String>,
}

impl Table {
    pub fn new() -> Self {
        Table {
            columns: BOARD_COLUMNS.to_vec(),
            sort: SortKey::Artist,
            dir: Dir::Asc,
            search: String::new(),
            tag_filter: Vec::new(),
            col_terms: Vec::new(),
            typed_tag: None,
            scope: Scope::All,
            rows: Vec::new(),
            edited: HashMap::new(),
            pages: Vec::new(),
            total: None,
            next: None,
            exhausted: false,
            error: None,
        }
    }

    pub fn filter(&self) -> Filter {
        let mut f = filter_for(&self.search).0;
        // the MyTag panel's tags are search terms put after what the search box holds
        let tags: Vec<&str> = self.tag_filter.iter().map(|s| s.as_str()).chain(self.typed_tag.as_deref()).chain(self.col_terms.iter().map(|s| s.as_str())).collect();
        if !tags.is_empty() {
            let typed = f.canonical.take().or(f.text.take()).unwrap_or_default();
            f.canonical = Some(format!("{typed} {}", tags.join(" ")).trim().to_string());
        }
        match &self.scope {
            Scope::All => {}
            Scope::Playlist(id) => f.playlist = Some(*id),
            Scope::Rule(rule) => {
                // a smart list is its rule as search text; what is typed in the box narrows it further
                let typed = f.canonical.take().or(f.text.take()).unwrap_or_default();
                f.canonical = Some(format!("{rule} {typed}").trim().to_string());
            }
        }
        f
    }

    /// Start again from the first page (sort, search or columns changed).
    pub fn reset(&mut self, src: &dyn TrackSource) {
        self.rows.clear();
        self.edited.clear();
        self.pages.clear();
        self.next = None;
        self.exhausted = false;
        self.error = None;
        self.total = src.count(&self.filter()).ok();
        if self.total == Some(0) {
            self.exhausted = true;
        } else {
            self.load_more(src);
        }
    }

    /// Reload after an edit: the same rows as before (as many pages as were shown), so the table does not jump back to the top.
    pub fn reload_keep(&mut self, src: &dyn TrackSource) {
        let n = self.rows.len();
        self.reset(src);
        while self.rows.len() < n && self.has_more() {
            self.load_more(src);
        }
    }

    /// Another window wrote: ask again only for the pages that hold rows `first..last` (the rows on screen) and put the answers in place.
    /// False when the answer does not fit (a row came, went or moved), and the caller then reloads what was shown.
    pub fn refresh_visible(&mut self, src: &dyn TrackSource, first: usize, last: usize) -> bool {
        let mut fresh: Vec<(usize, Vec<Row>)> = Vec::new();
        for (start, after, len) in self.pages.clone() {
            if start >= last || start + len <= first {
                continue;
            }
            let q = ListQuery { sort: self.sort, dir: self.dir, after, limit: Some(PAGE_DEFAULT * 2), filter: self.filter(), columns: ColumnSet(self.fetched_columns()) };
            let Ok(p) = src.page(&q) else { return false };
            let same = p.rows.len() == len && p.rows.iter().zip(&self.rows[start..start + len]).all(|(a, b)| a.uid == b.uid);
            if !same {
                return false;
            }
            fresh.push((start, p.rows));
        }
        for (start, rows) in fresh {
            let uids: Vec<[u8; 16]> = rows.iter().map(|r| r.uid).collect();
            for u in &uids {
                self.edited.remove(u);
            }
            self.edited.extend(src.edited(&uids));
            for (i, r) in rows.into_iter().enumerate() {
                self.rows[start + i] = r;
            }
        }
        self.total = src.count(&self.filter()).ok().or(self.total);
        true
    }

    /// Click on a header: the same column flips the direction, another one sorts ascending.
    pub fn click_header(&mut self, c: Column, src: &dyn TrackSource) {
        if let Some(k) = sort_key(c) {
            if k == self.sort {
                self.dir = if self.dir == Dir::Asc { Dir::Desc } else { Dir::Asc };
            } else {
                self.sort = k;
                self.dir = Dir::Asc;
            }
            self.reset(src);
        }
    }

    /// The next page, when there is one.
    pub fn load_more(&mut self, src: &dyn TrackSource) {
        if self.exhausted {
            return;
        }
        let q = ListQuery { sort: self.sort, dir: self.dir, after: self.next.clone(), limit: Some(PAGE_DEFAULT * 2), filter: self.filter(), columns: ColumnSet(self.fetched_columns()) };
        match src.page(&q) {
            Ok(p) => {
                let uids: Vec<[u8; 16]> = p.rows.iter().map(|r| r.uid).collect();
                self.edited.extend(src.edited(&uids));
                self.pages.push((self.rows.len(), q.after.clone(), p.rows.len()));
                self.rows.extend(p.rows);
                self.exhausted = p.next.is_none();
                self.next = p.next;
            }
            Err(e) => {
                self.error = Some(e);
                self.exhausted = true;
            }
        }
    }

    /// The shown columns, plus the file path (always fetched: the play button needs it, whether or not its column is shown).
    fn fetched_columns(&self) -> Vec<Column> {
        let mut c = self.columns.clone();
        // the file path (play button, Covers view) and what a cover card shows are always fetched
        for need in [Column::Path, Column::Title, Column::Artist, Column::Bpm, Column::Key, Column::Rating, Column::Colour, Column::DateAdded, Column::LastPlayed, Column::Genre, Column::Length, Column::Album, Column::Year, Column::Comment] {
            if !c.contains(&need) {
                c.push(need);
            }
        }
        c
    }

    pub fn has_more(&self) -> bool {
        !self.exhausted
    }
}

/// The library itself, through its paged queries.
pub struct LibrarySource(pub combine_library::LibraryHandle);

impl TrackSource for LibrarySource {
    fn page(&self, q: &ListQuery) -> Result<Page, String> {
        self.0.list_page(q.clone()).map_err(|e| format!("{e:?}"))
    }
    fn count(&self, f: &Filter) -> Result<u64, String> {
        self.0.count(f.clone()).map_err(|e| format!("{e:?}"))
    }
    fn edited(&self, uids: &[[u8; 16]]) -> HashMap<[u8; 16], Vec<Column>> {
        match self.0.status() {
            Ok(st) => crate::edits::edited(&st.library_path, uids).unwrap_or_default(),
            Err(_) => HashMap::new(),
        }
    }
}

/// The search text as the library wants it: structured filters become the canonical text (and chips for the bar), anything else is plain text.
pub fn filter_for(text: &str) -> (Filter, Vec<String>) {
    let t = text.trim();
    if t.is_empty() {
        return (Filter::default(), Vec::new());
    }
    match combine_library::parse_query(t) {
        Ok(p) if !p.chips.is_empty() => (
            Filter { canonical: Some(p.canonical), ..Default::default() },
            p.chips.iter().map(|c| if c.negated { format!("not {}", c.label) } else { c.label.clone() }).collect(),
        ),
        _ => (Filter { text: Some(t.to_string()), ..Default::default() }, Vec::new()),
    }
}

/// What the search box shows under the text: the chips, the canonical text the library will search with, or why the text is not a query.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchView {
    /// (label, negated) in the order typed
    pub chips: Vec<(String, bool)>,
    pub canonical: Option<String>,
    pub error: Option<String>,
}

pub fn search_view(text: &str) -> SearchView {
    let t = text.trim();
    if t.is_empty() {
        return SearchView::default();
    }
    match combine_library::parse_query(t) {
        Ok(p) if !p.chips.is_empty() => SearchView { chips: p.chips.iter().map(|c| (c.label.clone(), c.negated)).collect(), canonical: Some(p.canonical), error: None },
        Ok(_) => SearchView::default(),
        Err(e) => SearchView { error: Some(e.message), ..Default::default() },
    }
}

/// Made-up songs, always the same for the same count. Sorted orders are kept once per (sort, direction).
pub struct Synthetic {
    rows: Vec<Row>,
    order: Mutex<HashMap<(u8, bool), Vec<u32>>>,
}

const WORDS: [&str; 24] = [
    "Night", "Drive", "Velvet", "Echo", "Signal", "Harbor", "Neon", "Ritual", "Slow", "Fire", "Glass", "Pulse", "Summer", "Rain", "Gold", "Static", "Ocean", "Moon", "Dust", "Wire", "Silk", "Rush", "Haze", "Tide",
];
const KEYS: [&str; 12] = ["1m", "2m", "3m", "4m", "5m", "6m", "7m", "8m", "9m", "10m", "11m", "12m"];

impl Synthetic {
    pub fn new(n: usize) -> Self {
        let mut x: u64 = 0x9E3779B97F4A7C15;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let rows = (0..n)
            .map(|i| {
                let (a, b, c) = (next() as usize, next() as usize, next() as usize);
                let mut uid = [0u8; 16];
                uid[..8].copy_from_slice(&(i as u64).to_be_bytes());
                Row {
                    uid,
                    rev: 1,
                    title: Some(format!("{} {} {}", WORDS[a % 24], WORDS[(a / 24) % 24], i)),
                    artist: Some(format!("{} {}", WORDS[b % 24], WORDS[(b / 24) % 24])),
                    album: Some(format!("{} Sessions {}", WORDS[c % 24], c % 40)),
                    bpm: Some(80.0 + (next() % 1000) as f64 / 10.0),
                    key: Some(KEYS[(next() % 12) as usize].to_string()),
                    rating: Some((next() % 6) as i64),
                    date_added: Some(20_200_101 + (next() % 60_000) as i64),
                    year: Some(1995 + (next() % 31) as i64),
                    length_s: Some(120.0 + (next() % 400) as f64),
                    last_played: Some(20_240_101 + (next() % 20_000) as i64),
                    play_count: Some((next() % 50) as i64),
                    path: Some(format!("C:\\CrateLibrary\\Music\\{}\\{} - {}.mp3", WORDS[b % 24], WORDS[b % 24], i)),
                    cues: Some((next() % 9) as u32),
                    comment: Some(format!("c{}", next() % 100)),
                    genre: Some(["House", "Techno", "Afro", "Disco"][(next() % 4) as usize].to_string()),
                    colour: Some((next() % 8) as i64),
                }
            })
            .collect();
        Synthetic { rows, order: Mutex::new(HashMap::new()) }
    }

    fn sort_text(r: &Row, k: SortKey) -> (f64, String) {
        match k {
            SortKey::Title => (0.0, r.title.clone().unwrap_or_default().to_lowercase()),
            SortKey::Artist => (0.0, r.artist.clone().unwrap_or_default().to_lowercase()),
            SortKey::Album => (0.0, r.album.clone().unwrap_or_default().to_lowercase()),
            SortKey::Key => (0.0, r.key.clone().unwrap_or_default()),
            SortKey::Path => (0.0, r.path.clone().unwrap_or_default().to_lowercase()),
            SortKey::Genre => (0.0, r.genre.clone().unwrap_or_default().to_lowercase()),
            SortKey::Colour => (r.colour.unwrap_or(0) as f64, String::new()),
            SortKey::Bpm => (r.bpm.unwrap_or(0.0), String::new()),
            SortKey::Rating => (r.rating.unwrap_or(0) as f64, String::new()),
            SortKey::DateAdded => (r.date_added.unwrap_or(0) as f64, String::new()),
            SortKey::Year => (r.year.unwrap_or(0) as f64, String::new()),
            SortKey::Length => (r.length_s.unwrap_or(0.0), String::new()),
            SortKey::LastPlayed => (r.last_played.unwrap_or(0) as f64, String::new()),
            SortKey::PlayCount => (r.play_count.unwrap_or(0) as f64, String::new()),
        }
    }

    fn matches(r: &Row, f: &Filter) -> bool {
        match f.text.as_deref().or(f.canonical.as_deref()) {
            None => true,
            Some(t) => {
                let t = t.to_lowercase();
                [&r.title, &r.artist, &r.album, &r.comment].iter().any(|s| s.as_deref().map(|s| s.to_lowercase().contains(&t)).unwrap_or(false))
            }
        }
    }

    fn sorted(&self, k: SortKey, d: Dir) -> Vec<u32> {
        let key = (k as u8, d == Dir::Asc);
        let mut m = self.order.lock().unwrap_or_else(|e| e.into_inner());
        m.entry(key)
            .or_insert_with(|| {
                let mut idx: Vec<u32> = (0..self.rows.len() as u32).collect();
                idx.sort_by(|&a, &b| {
                    let (x, y) = (Self::sort_text(&self.rows[a as usize], k), Self::sort_text(&self.rows[b as usize], k));
                    let o = x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(a.cmp(&b));
                    if d == Dir::Asc {
                        o
                    } else {
                        o.reverse()
                    }
                });
                idx
            })
            .clone()
    }
}

impl TrackSource for Synthetic {
    fn page(&self, q: &ListQuery) -> Result<Page, String> {
        let order = self.sorted(q.sort, q.dir);
        // the cursor is where the last row stood in this order (opaque to the table)
        let start = match &q.after {
            Some(c) if c.0.len() == 8 => u64::from_be_bytes(c.0[..8].try_into().unwrap()) as usize,
            Some(_) => return Err("not a cursor of this source".into()),
            None => 0,
        };
        let limit = q.limit.unwrap_or(PAGE_DEFAULT).clamp(1, combine_library::api::PAGE_MAX);
        let mut rows = Vec::with_capacity(limit);
        let mut i = start;
        while i < order.len() && rows.len() < limit {
            let r = &self.rows[order[i] as usize];
            if Self::matches(r, &q.filter) {
                rows.push(r.clone());
            }
            i += 1;
        }
        // is there another match after this page?
        let more = (i..order.len()).any(|j| Self::matches(&self.rows[order[j] as usize], &q.filter));
        Ok(Page { rows, next: more.then(|| Cursor((i as u64).to_be_bytes().to_vec())), total_hint: None })
    }

    fn count(&self, f: &Filter) -> Result<u64, String> {
        Ok(self.rows.iter().filter(|r| Self::matches(r, f)).count() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_follow_the_cursor_without_a_gap_or_a_repeat_in_every_sort() {
        let src = Synthetic::new(1000);
        for k in [SortKey::Title, SortKey::Artist, SortKey::Bpm, SortKey::Key, SortKey::Rating, SortKey::Length] {
            for d in [Dir::Asc, Dir::Desc] {
                let mut t = Table::new();
                (t.sort, t.dir) = (k, d);
                t.reset(&src);
                while t.has_more() {
                    t.load_more(&src);
                }
                assert_eq!(t.rows.len(), 1000, "{k:?} {d:?}");
                let mut ids: Vec<_> = t.rows.iter().map(|r| r.uid).collect();
                ids.sort();
                ids.dedup();
                assert_eq!(ids.len(), 1000, "no repeat");
            }
        }
    }

    #[test]
    fn the_first_page_is_one_page_and_a_header_click_flips_then_changes_the_sort() {
        let src = Synthetic::new(1000);
        let mut t = Table::new();
        t.reset(&src);
        assert_eq!(t.rows.len(), PAGE_DEFAULT * 2, "only the first page is loaded");
        assert_eq!(t.total, Some(1000));
        let first = t.rows[0].uid;
        t.click_header(Column::Artist, &src);
        assert_eq!(t.dir, Dir::Desc);
        assert_ne!(t.rows[0].uid, first);
        t.click_header(Column::Bpm, &src);
        assert_eq!((t.sort, t.dir), (SortKey::Bpm, Dir::Asc));
        assert!(t.rows.windows(2).all(|w| w[0].bpm <= w[1].bpm));
        t.click_header(Column::Comment, &src);
        assert_eq!(t.sort, SortKey::Bpm, "a column that cannot sort leaves it alone");
    }

    #[test]
    fn search_narrows_the_pages_and_the_count_and_clearing_restores_the_full_view() {
        let src = Synthetic::new(2000);
        let mut t = Table::new();
        t.search = "velvet".into();
        t.reset(&src);
        let n = t.total.unwrap();
        assert!(n > 0 && n < 2000);
        while t.has_more() {
            t.load_more(&src);
        }
        assert_eq!(t.rows.len() as u64, n);
        assert!(t.rows.iter().all(|r| [&r.title, &r.artist, &r.album, &r.comment].iter().any(|s| s.as_deref().unwrap_or("").to_lowercase().contains("velvet"))));
        t.search.clear();
        t.reset(&src);
        assert_eq!(t.total, Some(2000));
    }

    #[test]
    fn a_typed_query_round_trips_through_its_canonical_text_and_the_chips_match_the_text() {
        for q in ["bpm:>120", "artist:velvet bpm:120-130", "not genre:house", "key:8m rating:>=4 title:\"night drive\"", "(artist:a or artist:b) year:2020"] {
            let v = search_view(q);
            let canon = v.canonical.clone().unwrap_or_else(|| panic!("{q}: {v:?}"));
            let p = combine_library::parse_query(q).unwrap();
            for c in &p.chips {
                assert!(q.get(c.span.0..c.span.1).is_some(), "{q}: a chip points inside the typed text");
            }
            assert_eq!(v.chips.len(), p.chips.len());
            let again = search_view(&canon);
            assert_eq!(again.canonical.as_deref(), Some(canon.as_str()), "{q}: the canonical text parses back to itself");
            assert_eq!(again.chips, v.chips, "{q}: the same chips from the text and from its canonical form");
            assert_eq!(filter_for(q).0.canonical, Some(canon));
        }
        assert_eq!(search_view("velvet").chips, vec![("velvet".to_string(), false)], "plain words are one words chip");
        assert!(search_view("bpm:>").error.is_some() || search_view("bpm:>").canonical.is_some());
    }

    #[test]
    fn a_bad_cursor_is_an_error_shown_not_a_panic() {
        let src = Synthetic::new(10);
        let q = ListQuery { sort: SortKey::Title, dir: Dir::Asc, after: Some(Cursor(vec![1, 2, 3])), limit: None, filter: Filter::default(), columns: ColumnSet(vec![Column::Title]) };
        assert!(src.page(&q).is_err());
    }

    #[test]
    fn cells_are_text_for_every_column() {
        let src = Synthetic::new(5);
        let p = src.page(&ListQuery { sort: SortKey::Title, dir: Dir::Asc, after: None, limit: None, filter: Filter::default(), columns: ColumnSet(ALL_COLUMNS.to_vec()) }).unwrap();
        for c in ALL_COLUMNS {
            assert!(!cell(&p.rows[0], c).is_empty(), "{c:?}");
        }
    }
}
