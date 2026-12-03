//! Public request/response types of the library service for the Crate UI (DEV5 codes against
//! these). Types only: no behaviour yet. Owned plain structs, no rusqlite types. Paging is
//! forward keyset only; the caller keeps its own cursors (no `before`).

/// A song's stable id.
pub type Uid = [u8; 16];

/// Indexed sort columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Title,
    Artist,
    Album,
    Bpm,
    Key,
    Rating,
    DateAdded,
    Year,
    Length,
    LastPlayed,
    PlayCount,
    Path,
    Genre,
    Colour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Asc,
    Desc,
}

/// Opaque to the caller: hand back `Page::next` unchanged. Order is (sort value, uid).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor(pub Vec<u8>);

/// Columns a page carries; only the shown ones are fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Title,
    Artist,
    Album,
    Bpm,
    Key,
    Rating,
    DateAdded,
    Year,
    Length,
    LastPlayed,
    PlayCount,
    Path,
    Cues,
    Comment,
    Genre,
    Colour,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnSet(pub Vec<Column>);

/// One search chip as the query bar shows it (what C6 yields).
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub label: String,
    pub negated: bool,
    /// byte range in the typed text
    pub span: (usize, usize),
}

/// Result of `parse_query`: `expr` is the compiled-ready form (C6 grammar), `canonical` its text.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedQuery {
    pub canonical: String,
    pub chips: Vec<Chip>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseFailure {
    pub message: String,
    pub span: (usize, usize),
}

/// Text of 3+ characters searches the trigram index, shorter text is "contains". `canonical`
/// (from `parse_query`) wins when set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub text: Option<String>,
    pub canonical: Option<String>,
    /// restrict to one playlist (a folder means everything under it)
    pub playlist: Option<i64>,
    /// which songs: the default shows neither hidden nor removed ones
    pub visibility: Visibility,
}

/// Which songs a list, count or search covers (record.state): `Visible` is every song that is
/// neither `hidden` nor `removed`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
    Removed,
    All,
}

pub const PAGE_DEFAULT: usize = 50;
pub const PAGE_MAX: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct ListQuery {
    pub sort: SortKey,
    pub dir: Dir,
    pub after: Option<Cursor>,
    /// 50 if None; clamped to `PAGE_MAX`
    pub limit: Option<usize>,
    pub filter: Filter,
    pub columns: ColumnSet,
}

/// One row; a field is None when its column was not asked for or the song has no value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub uid: Uid,
    pub rev: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub rating: Option<i64>,
    pub date_added: Option<i64>,
    pub year: Option<i64>,
    pub length_s: Option<f64>,
    pub last_played: Option<i64>,
    pub play_count: Option<i64>,
    pub path: Option<String>,
    pub cues: Option<u32>,
    pub comment: Option<String>,
    pub genre: Option<String>,
    pub colour: Option<i64>,
}

/// One value of a field with the number of songs that have it (None: the field is empty).
#[derive(Clone, Debug, PartialEq)]
pub struct ValueCount {
    pub value: Option<String>,
    pub count: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub rows: Vec<Row>,
    /// None on the last page
    pub next: Option<Cursor>,
    pub total_hint: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistKind {
    List,
    Folder,
    Smart,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistNode {
    pub id: i64,
    pub parent: Option<i64>,
    pub name: String,
    pub kind: PlaylistKind,
    pub is_prep: bool,
    /// Smart lists: the rule in C6 text.
    pub rule: Option<String>,
    pub items: u64,
    pub position: i64,
}

/// A cue as an import carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportCue {
    /// 'cue' | 'load' | 'fadein' | 'fadeout' | 'loop' | 'grid' ... (free text)
    pub kind: String,
    /// hotcue slot, None for memory cues
    pub slot: Option<i64>,
    pub name: String,
    /// START as the source wrote it, in milliseconds (never recomputed)
    pub pos_ms: f64,
    pub len_ms: Option<f64>,
}

/// What `add_cues` does with the cues a song already has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CueMode {
    /// the song's cues are kept in its history (bank "history": not hot or memory cues any more) and the given cues take their place
    Replace,
    /// the given cues are added as a set of their own (bank "set:<name>"); the song's own cues are untouched
    SecondSet(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportGrid {
    /// "constant" | "variable"
    pub kind: String,
    pub bpm: f64,
    /// grid start as the source wrote it, in milliseconds
    pub offset_ms: f64,
    /// the source marked the tempo as locked
    pub locked: bool,
    /// variable grids: (frame, bpm) anchors
    pub anchors: Vec<(i64, f64)>,
}

/// A whole imported song (replaces the thin `NewRecord` for imports).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportRecord {
    pub uid: Option<Uid>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub label: String,
    pub remixer: String,
    pub producer: String,
    pub mix: String,
    pub catalog_no: String,
    /// album-level release name
    pub release_name: String,
    pub lyrics: String,
    pub comment2: String,
    pub track_no: Option<i64>,
    pub release_date: String,
    pub key_index: Option<i64>,
    pub play_count: i64,
    /// ms since the epoch
    pub last_played: Option<i64>,
    /// ms since the epoch; None = now
    pub first_imported: Option<i64>,
    pub bitrate_kbps: Option<i64>,
    pub comment: String,
    pub key: String,
    pub bpm: Option<f64>,
    pub rating: Option<i64>,
    pub year: Option<i64>,
    pub length_s: Option<f64>,
    /// path as the source app wrote it
    pub original_path: String,
    /// path mapped to this machine
    pub path: String,
    /// the mapped path was not checked on disk
    pub unverified: bool,
    /// cue and grid positions are not checked against the audio (an MP3, say): converted to
    /// frames and flagged unverified at first load
    pub positions_unverified: bool,
    /// "facts as read": (field name, value as the source wrote it), kept in `origin` rows
    pub facts: Vec<(String, String)>,
    /// raw source entry (e.g. the NML ENTRY bytes), kept so nothing is lost
    pub raw: Vec<u8>,
    pub cues: Vec<ImportCue>,
    pub grid: Option<ImportGrid>,
}

/// A cue as the library holds it (read side). An imported cue is `pending` with no frames until
/// `convert_pending`; the milliseconds from the source stay in `pos_ms` / `len_ms` for good.
#[derive(Clone, Debug, PartialEq)]
pub struct CueView {
    pub kind: String,
    pub slot: Option<i64>,
    pub name: String,
    pub pos_frames: Option<i64>,
    pub end_frames: Option<i64>,
    pub pending: bool,
    pub pos_ms: Option<f64>,
    pub len_ms: Option<f64>,
    pub unverified: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridView {
    pub kind: String,
    pub bpm: Option<f64>,
    pub first_frame: Option<i64>,
    pub first_ms: Option<f64>,
    pub pending: bool,
    pub unverified: bool,
    pub locked: bool,
    pub anchor_count: i64,
}

// ---- edits (0.0.2 item 1) ----------------------------------------------------------------------

/// A field of a song the user may edit. The first group are the song's tag fields (the file's own
/// tag stays as read; the edit is recorded in `edited_fields` so Crate can mark it "edited in
/// Crate only" and revert it); the second group is the user's own data on the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Title,
    Artist,
    Album,
    Label,
    Genre,
    Remixer,
    Producer,
    Mix,
    CatalogNo,
    ReleaseName,
    Lyrics,
    Comment,
    KeyText,
    TrackNo,
    ReleaseDate,
    Year,
    // user data
    Rating,
    Colour,
    ColourRgb,
    Comment2,
    GainTrimDb,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldEdit {
    pub field: Field,
    pub value: FieldValue,
}

/// What `edit_fields` did: the write, and the values the fields had before (apply them with another
/// `edit_fields` to undo).
#[derive(Clone, Debug, PartialEq)]
pub struct EditSaved {
    pub saved: super::Saved,
    pub previous: Vec<FieldEdit>,
}

// ---- tags ----------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct TagView {
    pub id: i64,
    pub name: String,
    pub colour_rgb: Option<i64>,
    /// visible songs that carry it
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TagGroupView {
    pub id: i64,
    pub name: String,
    /// a song can carry only one tag of an exclusive group
    pub exclusive: bool,
    pub tags: Vec<TagView>,
}

/// One tag of one song.
#[derive(Clone, Debug, PartialEq)]
pub struct TagRef {
    pub group: i64,
    pub group_name: String,
    pub tag: i64,
    pub name: String,
}

// ---- import runs ---------------------------------------------------------------------------------

/// One import run, for the undo list. `undo_state` is `none` (no undo data), `available`, `used`
/// (already undone) or `expired` (only the last runs keep their undo rows; the backup stays listed).
#[derive(Clone, Debug, PartialEq)]
pub struct ImportRunView {
    pub id: i64,
    pub uid: Uid,
    pub source_app: String,
    pub label: Option<String>,
    pub started: i64,
    /// None while the run is unfinished
    pub finished: Option<i64>,
    /// the report the run was finished with (json)
    pub report_json: Option<String>,
    pub undo_state: String,
    pub backup_id: Option<String>,
    /// undo rows still held for the run
    pub undo_rows: i64,
}
