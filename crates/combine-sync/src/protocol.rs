use serde::{Deserialize, Serialize};
use std::fmt;

/// Current wire protocol version for Combine Sync LAN transfers.
pub const PROTOCOL_VERSION: u32 = 1;
/// mDNS / DNS-SD service type advertised by Combine Link and Crate.
pub const SERVICE_TYPE: &str = "_combine-sync._tcp.local.";
/// Default UDP discovery beacon port (distinct from legacy `lan_peers` 47420).
pub const DEFAULT_DISCOVERY_PORT: u16 = 47421;
/// Default TCP/HTTP transfer server port.
pub const DEFAULT_TRANSFER_PORT: u16 = 47422;
/// Default multicast group for LAN discovery beacons.
pub const DEFAULT_MULTICAST_ADDR: [u8; 4] = [239, 255, 42, 99];

/// Scope of a library or gig export sent over Combine Sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyncScope {
    #[default]
    WholeLibrary,
    Gig,
    Playlists,
    Tracks,
}

impl SyncScope {
    pub fn as_label(self) -> &'static str {
        match self {
            SyncScope::WholeLibrary => "Whole Library",
            SyncScope::Gig => "Gig",
            SyncScope::Playlists => "Playlists",
            SyncScope::Tracks => "Tracks",
        }
    }
}

/// Cue point or loop attached to a synced track.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncCueEntry {
    pub kind: String,
    pub slot: Option<i64>,
    pub name: String,
    pub pos_ms: f64,
    pub len_ms: Option<f64>,
}

/// Beatgrid summary and optional variable-grid anchors attached to a synced track.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncGridEntry {
    pub kind: String,
    pub bpm: f64,
    pub offset_ms: f64,
    pub locked: bool,
    pub anchors: Vec<(i64, f64)>,
}

/// Metadata and content-identity record for a single track in a [`SyncManifest`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncTrackEntry {
    /// Lowercase 32-char hex Crate UID (if known).
    pub uid_hex: String,
    /// Normalized relative path inside the receiver's destination folder (forward slashes).
    pub relative_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub mtime_ms: i64,
    /// Lowercase hex SHA-256 of the audio file payload.
    pub sha256: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub label: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub rating: Option<i64>,
    pub year: Option<i64>,
    pub duration_s: Option<f64>,
    pub comment: String,
    pub cues: Vec<SyncCueEntry>,
    pub grid: Option<SyncGridEntry>,
    /// Optional cached artwork relative path and SHA-256.
    pub artwork_rel_path: Option<String>,
    pub artwork_sha256: Option<String>,
    pub artwork_bytes: u64,
}

/// Playlist or crate structure included in a [`SyncManifest`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncPlaylistEntry {
    pub name: String,
    /// `"list"`, `"folder"`, or `"smart"`.
    pub kind: String,
    /// Ordered list of `SyncTrackEntry::uid_hex` values belonging to this playlist.
    pub track_uids: Vec<String>,
}

/// Hierarchical playlist tree node (`folder`, `list`, or `smart`) with parent link and smart rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncPlaylistNode {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    /// `"list"`, `"folder"`, or `"smart"`.
    pub kind: String,
    pub sort_order: i64,
    pub is_prep: bool,
    pub rule: Option<String>,
    pub track_uids: Vec<String>,
}

/// Gig summary included in a [`SyncManifest`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncGigEntry {
    pub name: String,
    pub date: Option<String>,
    pub venue: String,
    pub notes: String,
    pub track_uids: Vec<String>,
}

/// Manifest sent during the initial handshake before any audio payload is transferred.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncManifest {
    pub protocol_version: u32,
    pub transfer_id: String,
    pub sender_device_id: String,
    pub sender_name: String,
    pub sender_app: String,
    pub scope: SyncScope,
    pub scope_label: String,
    pub gig_names: Vec<String>,
    pub playlist_names: Vec<String>,
    pub tracks: Vec<SyncTrackEntry>,
    pub playlists: Vec<SyncPlaylistEntry>,
    pub playlist_tree: Vec<SyncPlaylistNode>,
    pub gigs: Vec<SyncGigEntry>,
    pub total_bytes: u64,
    pub created_at_ms: i64,
}

impl Default for SyncManifest {
    fn default() -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            transfer_id: String::new(),
            sender_device_id: String::new(),
            sender_name: String::new(),
            sender_app: String::new(),
            scope: SyncScope::WholeLibrary,
            scope_label: SyncScope::WholeLibrary.as_label().to_string(),
            gig_names: Vec::new(),
            playlist_names: Vec::new(),
            tracks: Vec::new(),
            playlists: Vec::new(),
            playlist_tree: Vec::new(),
            gigs: Vec::new(),
            total_bytes: 0,
            created_at_ms: 0,
        }
    }
}

impl SyncManifest {
    /// Creates an empty manifest with current timestamp and protocol version.
    pub fn new(
        sender_device_id: impl Into<String>,
        sender_name: impl Into<String>,
        sender_app: impl Into<String>,
        scope: SyncScope,
    ) -> Self {
        let now = now_ms();
        Self {
            protocol_version: PROTOCOL_VERSION,
            transfer_id: format!("tx-{now}-{}", rand_suffix()),
            sender_device_id: sender_device_id.into(),
            sender_name: sender_name.into(),
            sender_app: sender_app.into(),
            scope,
            scope_label: scope.as_label().to_string(),
            gig_names: Vec::new(),
            playlist_names: Vec::new(),
            tracks: Vec::new(),
            playlists: Vec::new(),
            playlist_tree: Vec::new(),
            gigs: Vec::new(),
            total_bytes: 0,
            created_at_ms: now,
        }
    }

    /// Recomputes `total_bytes` from all tracks and unique optional artwork assets.
    pub fn recompute_totals(&mut self) {
        let mut seen_art = std::collections::HashSet::new();
        let mut total = 0u64;
        for t in &self.tracks {
            total = total.saturating_add(t.size_bytes);
            if let Some(art_rel) = &t.artwork_rel_path {
                if seen_art.insert(art_rel.as_str()) {
                    total = total.saturating_add(t.artwork_bytes);
                }
            } else {
                total = total.saturating_add(t.artwork_bytes);
            }
        }
        self.total_bytes = total;
    }

    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    /// Human-readable scope description for receiver confirmation dialogs.
    pub fn summary_text(&self) -> String {
        if !self.scope_label.trim().is_empty() && self.scope_label != self.scope.as_label() {
            return self.scope_label.clone();
        }
        match self.scope {
            SyncScope::WholeLibrary => "Whole Library".to_string(),
            SyncScope::Gig => {
                let gig_part = match self.gig_names.as_slice() {
                    [] => "1 Gig".to_string(),
                    [one] => format!("1 Gig (\"{one}\")"),
                    many => format!("{} Gigs", many.len()),
                };
                if self.playlist_names.is_empty() {
                    gig_part
                } else {
                    format!("{gig_part} + {} Playlists", self.playlist_names.len())
                }
            }
            SyncScope::Playlists => match self.playlist_names.len() {
                0 => "Playlists".to_string(),
                1 => format!("Playlist \"{}\"", self.playlist_names[0]),
                n => format!("{n} Playlists"),
            },
            SyncScope::Tracks => format!("{} Tracks", self.tracks.len()),
        }
    }
}

/// Discovered LAN peer running Combine Link, Crate, or DECKS.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeerDevice {
    pub device_id: String,
    pub name: String,
    pub apps: Vec<String>,
    pub addr: String,
    pub sync_port: u16,
    pub protocol_version: u32,
    pub track_count: u64,
    pub last_seen_ms: i64,
    pub online: bool,
    pub trusted: bool,
    pub pairing_code: Option<String>,
}

impl PeerDevice {
    /// Formats e.g. `"YOGA (DECKS)"` or `"Mini PC (Crate, DECKS)"`.
    pub fn display_label(&self) -> String {
        if self.apps.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.apps.join(", "))
        }
    }

    pub fn endpoint(&self) -> String {
        format!("{}:{}", self.addr, self.sync_port)
    }
}

/// Outcome of comparing an incoming [`SyncManifest`] against local files and SQLite library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeltaReport {
    pub total_tracks: usize,
    pub missing_tracks: Vec<SyncTrackEntry>,
    pub present_tracks: Vec<SyncTrackEntry>,
    pub missing_bytes: u64,
    pub total_bytes: u64,
    pub missing_artwork_paths: Vec<String>,
    pub missing_artwork_bytes: u64,
    pub total_artwork_bytes: u64,
}

impl DeltaReport {
    pub fn missing_count(&self) -> usize {
        self.missing_tracks.len()
    }

    pub fn present_count(&self) -> usize {
        self.present_tracks.len()
    }

    pub fn missing_artwork_count(&self) -> usize {
        self.missing_artwork_paths.len()
    }

    pub fn missing_paths(&self) -> Vec<String> {
        self.missing_tracks
            .iter()
            .map(|t| t.relative_path.clone())
            .collect()
    }
}

/// Progress updates reported by the sender during a transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferPhase {
    WaitingForAcceptance,
    Negotiating,
    Transferring {
        completed_files: usize,
        total_files: usize,
        sent_bytes: u64,
        total_bytes: u64,
        current_file: String,
    },
    ImportingDatabase,
    Completed {
        imported_created: usize,
        imported_existing: usize,
        playlists_created: usize,
    },
    Declined {
        reason: String,
    },
    Failed {
        error: String,
    },
}

/// Summary row returned when browsing a remote device's library read-only (`NB-010`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryBrowseTrack {
    pub uid_hex: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub duration_s: Option<f64>,
    pub rating: Option<i64>,
    pub file_name: String,
    pub size_bytes: u64,
}

/// Summary playlist/folder row returned by `GET /v1/library/browse`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryBrowsePlaylist {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub kind: String,
    pub track_count: usize,
}

/// Read-only remote library catalog returned by `GET /v1/library/browse`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryBrowseResponse {
    pub available: bool,
    pub device_name: String,
    pub total_tracks: u64,
    pub total_matched: usize,
    pub playlists: Vec<LibraryBrowsePlaylist>,
    pub tracks: Vec<LibraryBrowseTrack>,
    pub error: Option<String>,
}

/// Request sent to `POST /v1/library/offer` when a Crate peer wants to pull tracks or playlists.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryPullOfferRequest {
    pub requester_device_id: String,
    pub requester_name: String,
    pub scope: SyncScope,
    pub playlist_ids: Vec<i64>,
    pub track_uids: Vec<String>,
}

/// Response returned by `POST /v1/library/offer` pointing to `/v1/offer/<offer_id>/manifest`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryPullOfferResponse {
    pub accepted: bool,
    pub offer_id: String,
    pub track_count: usize,
    pub total_bytes: u64,
    pub reason: Option<String>,
}

/// Errors produced by `combine-sync`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    Io(String),
    Protocol(String),
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    InvalidPath(String),
    Declined(String),
    Database(String),
    Timeout(String),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::Io(e) => write!(f, "I/O error: {e}"),
            SyncError::Protocol(e) => write!(f, "protocol error: {e}"),
            SyncError::HashMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "SHA-256 mismatch for '{path}': expected {expected}, got {actual}"
            ),
            SyncError::SizeMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "size mismatch for '{path}': expected {expected} bytes, got {actual}"
            ),
            SyncError::InvalidPath(p) => write!(f, "unsafe or invalid relative path: '{p}'"),
            SyncError::Declined(r) => write!(f, "transfer declined: {r}"),
            SyncError::Database(e) => write!(f, "database error: {e}"),
            SyncError::Timeout(e) => write!(f, "timeout: {e}"),
        }
    }
}

impl std::error::Error for SyncError {}

impl From<std::io::Error> for SyncError {
    fn from(value: std::io::Error) -> Self {
        SyncError::Io(value.to_string())
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn rand_suffix() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_i64(now_ms());
    h.write_u32(std::process::id());
    (h.finish() & 0xffff_ffff) as u32
}

/// Formats a byte count concisely (e.g. `"2.4 GB"`, `"48.2 MB"`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

// ---------------------------------------------------------------------------
// Two-Way Crate Sync & Clash Resolution (`V3-010`, L12 / L16)
// ---------------------------------------------------------------------------

/// Conflict resolution policy for bidirectional Crate metadata sync (`V3-010`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyncDeltaPolicy {
    #[default]
    LastWriteWins,
    MasterWins,
    KeepBoth,
    FlagManual,
}

impl From<combine_api::crate_sync::SyncConflictPolicy> for SyncDeltaPolicy {
    fn from(value: combine_api::crate_sync::SyncConflictPolicy) -> Self {
        match value {
            combine_api::crate_sync::SyncConflictPolicy::LastWriteWins => Self::LastWriteWins,
            combine_api::crate_sync::SyncConflictPolicy::MasterWins => Self::MasterWins,
            combine_api::crate_sync::SyncConflictPolicy::KeepBoth => Self::KeepBoth,
        }
    }
}

impl From<SyncDeltaPolicy> for combine_api::crate_sync::SyncConflictPolicy {
    fn from(value: SyncDeltaPolicy) -> Self {
        match value {
            SyncDeltaPolicy::LastWriteWins => Self::LastWriteWins,
            SyncDeltaPolicy::MasterWins => Self::MasterWins,
            SyncDeltaPolicy::KeepBoth | SyncDeltaPolicy::FlagManual => Self::KeepBoth,
        }
    }
}

/// Origin metadata attached to every Crate field/cue edit (`L16`: user, machine, time).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncEditOrigin {
    pub user: String,
    pub machine_id: String,
    pub machine_name: String,
    pub updated_at_ms: i64,
}

/// Track fields eligible for per-field two-way merge and clash detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncFieldId {
    Title,
    Artist,
    Album,
    Genre,
    Label,
    Bpm,
    Key,
    Rating,
    Year,
    Comment,
    Grid,
}

impl SyncFieldId {
    pub const ALL: [SyncFieldId; 11] = [
        SyncFieldId::Title,
        SyncFieldId::Artist,
        SyncFieldId::Album,
        SyncFieldId::Genre,
        SyncFieldId::Label,
        SyncFieldId::Bpm,
        SyncFieldId::Key,
        SyncFieldId::Rating,
        SyncFieldId::Year,
        SyncFieldId::Comment,
        SyncFieldId::Grid,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SyncFieldId::Title => "title",
            SyncFieldId::Artist => "artist",
            SyncFieldId::Album => "album",
            SyncFieldId::Genre => "genre",
            SyncFieldId::Label => "label",
            SyncFieldId::Bpm => "bpm",
            SyncFieldId::Key => "key_text",
            SyncFieldId::Rating => "rating",
            SyncFieldId::Year => "year",
            SyncFieldId::Comment => "comment",
            SyncFieldId::Grid => "grid",
        }
    }

    pub fn from_column_name(col: &str) -> Option<Self> {
        match col.trim().to_ascii_lowercase().as_str() {
            "title" => Some(Self::Title),
            "artist" => Some(Self::Artist),
            "album" => Some(Self::Album),
            "genre" => Some(Self::Genre),
            "label" => Some(Self::Label),
            "bpm" => Some(Self::Bpm),
            "key" | "key_text" => Some(Self::Key),
            "rating" => Some(Self::Rating),
            "year" => Some(Self::Year),
            "comment" => Some(Self::Comment),
            "grid" => Some(Self::Grid),
            _ => None,
        }
    }
}

/// Typed field value carried in a [`SyncFieldPatch`] or [`SyncConflict`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "val")]
pub enum SyncFieldValue {
    Text(String),
    OptFloat(Option<f64>),
    OptInt(Option<i64>),
    Grid(Option<SyncGridEntry>),
}

impl SyncFieldValue {
    pub fn values_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::OptInt(a), Self::OptInt(b)) => a == b,
            (Self::OptFloat(a), Self::OptFloat(b)) => match (a, b) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-4,
                (None, None) => true,
                _ => false,
            },
            (Self::Grid(a), Self::Grid(b)) => match (a, b) {
                (None, None) => true,
                (Some(ga), Some(gb)) => {
                    ga.kind == gb.kind
                        && (ga.bpm - gb.bpm).abs() < 1e-4
                        && (ga.offset_ms - gb.offset_ms).abs() < 0.5
                        && ga.locked == gb.locked
                        && ga.anchors.len() == gb.anchors.len()
                }
                _ => false,
            },
            _ => false,
        }
    }
}

/// Timestamped field-level edit carrying optional pre-edit base value for 3-way merge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncFieldPatch {
    pub field: SyncFieldId,
    pub value: SyncFieldValue,
    pub base_value: Option<SyncFieldValue>,
    pub origin: SyncEditOrigin,
}

impl Default for SyncFieldPatch {
    fn default() -> Self {
        Self {
            field: SyncFieldId::Title,
            value: SyncFieldValue::Text(String::new()),
            base_value: None,
            origin: SyncEditOrigin::default(),
        }
    }
}

/// Timestamped delta for a single track matched by content SHA-256 + UID (`L12`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncTrackDelta {
    /// Stable 32-char hex Crate UID (`L12`).
    pub uid_hex: String,
    /// Lowercase hex SHA-256 of audio payload (`L12`).
    pub sha256: String,
    /// Informational track label (`Artist - Title` or filename; never used for matching).
    pub label: String,
    pub field_patches: Vec<SyncFieldPatch>,
    pub cues: Vec<SyncCueEntry>,
    pub origin: SyncEditOrigin,
}

/// Bidirectional timestamped library delta exchanged between two Crate/Link peers (`V3-010`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncDelta {
    pub delta_id: String,
    pub protocol_version: u32,
    pub sender_device_id: String,
    pub sender_name: String,
    pub sender_user: String,
    pub sender_is_master: bool,
    pub policy: SyncDeltaPolicy,
    pub since_rev: i64,
    pub to_rev: i64,
    pub created_at_ms: i64,
    pub tracks: Vec<SyncTrackDelta>,
}

impl SyncDelta {
    pub fn new(
        sender_device_id: impl Into<String>,
        sender_name: impl Into<String>,
        sender_user: impl Into<String>,
        policy: SyncDeltaPolicy,
    ) -> Self {
        let now = now_ms();
        Self {
            delta_id: format!("delta-{now}-{}", rand_suffix()),
            protocol_version: PROTOCOL_VERSION,
            sender_device_id: sender_device_id.into(),
            sender_name: sender_name.into(),
            sender_user: sender_user.into(),
            sender_is_master: false,
            policy,
            since_rev: 0,
            to_rev: 0,
            created_at_ms: now,
            tracks: Vec::new(),
        }
    }
}

/// Explicit same-field clash record produced when two peers concurrently edit the same field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConflict {
    pub conflict_id: String,
    pub uid_hex: String,
    pub sha256: String,
    pub track_label: String,
    pub field: SyncFieldId,
    pub local_value: SyncFieldValue,
    pub local_origin: SyncEditOrigin,
    pub remote_value: SyncFieldValue,
    pub remote_origin: SyncEditOrigin,
    pub resolved_to: Option<SyncFieldValue>,
    pub resolution_note: String,
    pub detected_at_ms: i64,
}

impl Default for SyncConflict {
    fn default() -> Self {
        Self {
            conflict_id: String::new(),
            uid_hex: String::new(),
            sha256: String::new(),
            track_label: String::new(),
            field: SyncFieldId::Title,
            local_value: SyncFieldValue::Text(String::new()),
            local_origin: SyncEditOrigin::default(),
            remote_value: SyncFieldValue::Text(String::new()),
            remote_origin: SyncEditOrigin::default(),
            resolved_to: None,
            resolution_note: String::new(),
            detected_at_ms: 0,
        }
    }
}

/// Summary returned after applying an incoming [`SyncDelta`] to a Crate SQLite DB.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncDeltaMergeReport {
    pub delta_id: String,
    pub tracks_matched_by_sha256: usize,
    pub tracks_matched_by_uid: usize,
    pub tracks_unmatched: usize,
    pub fields_merged: usize,
    pub cues_merged: usize,
    pub conflicts: Vec<SyncConflict>,
    pub db_rev: i64,
}

/// Response returned by `POST /v1/sync/delta` containing both merge results and counter-delta.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncDeltaExchangeResponse {
    pub accepted: bool,
    pub reason: Option<String>,
    pub report: SyncDeltaMergeReport,
    pub counter_delta: Option<SyncDelta>,
}
