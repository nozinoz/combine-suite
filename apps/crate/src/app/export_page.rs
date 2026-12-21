//! Q-30: the Export page, sections 1 (Format) and 2 (Location) of the approved Export board, with the board's strings (BACKLOG-v2, "Verbatim Export
//! strings"). Choosing only selects: nothing is written, and the Library is never changed. The Presets row, "What", "How", the preview and the
//! Check panel are later items (Q-31 to Q-33).
use super::{CrateApp, Page};
use crate::drives::{self, Stick};
use crate::gigcopy::size_text;
use crate::theme;
use combine_sync::{
    build_manifest_from_library, default_device_id, default_device_name, default_transfer_port,
    derive_pairing_code, format_bytes, send_manifest_and_files, DiscoveryConfig, DiscoveryHandle,
    PeerDevice, PeerRegistry, SyncError, SyncGigEntry, SyncManifest, SyncPlaylistEntry, SyncScope,
    TransferPhase, DEFAULT_TRANSFER_PORT,
};
use eframe::egui::{self, Color32, RichText};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// The six targets of the board: title, then its note.
pub const FORMATS: [(&str, &str); 6] = [
    ("Traktor", "collection file (NML)"),
    ("Serato", "crates and library"),
    // EXP-017: the board's note; the stick for the CDJ booth is not written yet (Q-38b), the rekordbox library export is
    ("rekordbox / Pioneer CDJ (USB)", "export for CDJs and rekordbox"),
    ("VirtualDJ", "database and playlists"),
    ("Mixxx", "library and playlists"),
    ("Other", "M3U, text list"),
];
/// rekordbox / Pioneer CDJ: the only target that may write to a stick and a folder together.
pub const REKORDBOX: usize = 2;
/// All six export targets (including rekordbox XML + stick/folder) are active.
pub const CDJ_WRITING: bool = true;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    Folder,
    Stick,
    Both,
    LanDevice,
}

/// Where a format writes unless the user chooses: rekordbox to the stick and a folder, the others to the stick; with no stick, a folder.
pub fn default_where(format: usize, has_stick: bool) -> Where {
    match (format == REKORDBOX, has_stick) {
        (_, false) => Where::Folder,
        (true, true) => Where::Both,
        (false, true) => Where::Stick,
    }
}

/// What is picked in the What list: Whole Library (all music), playlists (library and smart lists by id), and the playlists (track lists) of gigs.
#[derive(Default)]
pub struct What {
    pub all: bool,
    pub playlists: std::collections::BTreeSet<i64>,
    pub gig_lists: std::collections::BTreeSet<i64>,
    /// the gigs opened with "+"
    pub open: std::collections::BTreeSet<i64>,
}

impl What {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn whole_library(&self) -> bool {
        self.all
    }

    pub fn set_whole_library(&mut self, on: bool) {
        self.all = on;
    }

    pub fn toggle_whole_library(&mut self) {
        self.all = !self.all;
    }

    pub fn has_selection(&self) -> bool {
        self.all || !self.playlists.is_empty() || !self.gig_lists.is_empty()
    }
}

/// Conservative per-track average size (36 MB) used when disk byte scan is still running.
pub const AVG_TRACK_BYTES: u64 = 36_000_000;

/// Estimated size in bytes for `tracks` when exact disk sizes are not yet measured.
pub fn estimate_library_bytes(tracks: u64) -> u64 {
    tracks.saturating_mul(AVG_TRACK_BYTES)
}

/// Formats total track count and measured or estimated size for the Whole Library row.
pub fn whole_library_summary(tracks: u64, measured_bytes: Option<u64>) -> String {
    let count = if tracks == 1 {
        "1 track".to_string()
    } else {
        format!("{} tracks", group(tracks))
    };
    if tracks == 0 {
        return format!("{count} · 0 KB");
    }
    match measured_bytes {
        Some(b) => format!("{count} · {}", size_text(b)),
        None => format!("{count} · ~{}", size_text(estimate_library_bytes(tracks))),
    }
}

#[derive(Default)]
struct LibrarySizeProbe {
    asked_for: Option<u64>,
    bytes: Option<u64>,
    rx: Option<Receiver<u64>>,
}

impl LibrarySizeProbe {
    fn update(
        &mut self,
        total_tracks: u64,
        ctx: &egui::Context,
        handle: Option<combine_library::LibraryHandle>,
    ) -> Option<u64> {
        if let Some(rx) = &self.rx {
            if let Ok(b) = rx.try_recv() {
                self.bytes = Some(b);
                self.rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if total_tracks == 0 {
            self.asked_for = Some(0);
            self.bytes = Some(0);
            self.rx = None;
            return Some(0);
        }
        if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
            return None;
        }
        if self.asked_for != Some(total_tracks) && self.rx.is_none() {
            if let Some(h) = handle {
                self.asked_for = Some(total_tracks);
                self.bytes = None;
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let pick = super::export_check::Pick { all: true, ..Default::default() };
                    let bytes = super::export_check::tally(&super::export_check::collect(&h, &pick)).1;
                    let _ = tx.send(bytes);
                });
                self.rx = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        self.bytes
    }
}

/// Current status of a LAN device transfer via `combine-sync`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LanTransferStatus {
    #[default]
    Idle,
    WaitingForAccept {
        device_name: String,
        pairing_code: String,
    },
    Negotiating {
        device_name: String,
    },
    Sending {
        device_name: String,
        completed_files: usize,
        total_files: usize,
        sent_bytes: u64,
        total_bytes: u64,
        current_file: String,
    },
    Importing {
        device_name: String,
    },
    Complete {
        device_name: String,
        created: usize,
        existing: usize,
        playlists_created: usize,
    },
    Declined {
        device_name: String,
        reason: String,
    },
    Error(String),
}

impl LanTransferStatus {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::WaitingForAccept { .. }
                | Self::Negotiating { .. }
                | Self::Sending { .. }
                | Self::Importing { .. }
        )
    }

    pub fn summary_line(&self) -> Option<String> {
        match self {
            Self::Idle => None,
            Self::WaitingForAccept {
                device_name,
                pairing_code,
            } => Some(format!(
                "Waiting for {device_name} to accept\u{2026} (Code: {pairing_code})"
            )),
            Self::Negotiating { device_name } => {
                Some(format!("Comparing library with {device_name}\u{2026}"))
            }
            Self::Sending {
                completed_files,
                total_files,
                sent_bytes,
                total_bytes,
                ..
            } => Some(format!(
                "Sending {completed_files} / {total_files} tracks ({} / {})",
                format_bytes(*sent_bytes),
                format_bytes(*total_bytes)
            )),
            Self::Importing { device_name } => {
                Some(format!("Importing into {device_name} library\u{2026}"))
            }
            Self::Complete {
                device_name,
                created,
                existing,
                playlists_created,
            } => {
                let total = created + existing;
                if *playlists_created > 0 {
                    Some(format!(
                        "Transfer complete \u{2014} {total} tracks ({created} new), {playlists_created} playlists imported on {device_name}"
                    ))
                } else {
                    Some(format!(
                        "Transfer complete \u{2014} {total} tracks sent to {device_name}"
                    ))
                }
            }
            Self::Declined {
                device_name,
                reason,
            } => Some(if reason.is_empty() {
                format!("Transfer declined by {device_name}")
            } else {
                format!("Transfer declined by {device_name}: {reason}")
            }),
            Self::Error(msg) => Some(format!("Transfer failed: {msg}")),
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Parses either `"ip:port"` or `"ip"` (defaulting to `DEFAULT_TRANSFER_PORT`).
pub fn parse_manual_peer_addr(input: &str) -> Option<SocketAddr> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(sa) = trimmed.parse::<SocketAddr>() {
        return Some(sa);
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, DEFAULT_TRANSFER_PORT));
    }
    None
}

fn uid_hex(uid: &[u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for b in uid {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Computes the 6-digit pairing confirmation code shown on both Crate and Combine Link.
pub fn pairing_code_for_peer(local_device_id: &str, peer: &PeerDevice) -> String {
    match peer.pairing_code.as_deref().map(str::trim) {
        Some(c) if !c.is_empty() && c != "000000" => c.to_string(),
        _ => derive_pairing_code(local_device_id, &peer.device_id),
    }
}

/// Resolved `combine-sync` arguments for a LAN transfer from Crate's `What` selection.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanTransferPayload {
    pub scope: SyncScope,
    pub playlist_ids: Vec<i64>,
    pub gig_entries: Vec<SyncGigEntry>,
    pub track_uids: Option<Vec<String>>,
}

/// Maps Crate's `What` selection (Whole Library, Gigs, Playlists/Smart lists, or Chosen tracks)
/// into complete `combine-sync` `build_manifest_from_library` arguments.
#[cfg_attr(not(test), allow(dead_code))]
pub fn prepare_lan_transfer_payload(
    what: &What,
    gigs: &[GigRow],
    gig_meta: &[crate::gigs::Gig],
    smart_track_uids: &[String],
) -> LanTransferPayload {
    if what.all {
        return LanTransferPayload {
            scope: SyncScope::WholeLibrary,
            playlist_ids: Vec::new(),
            gig_entries: Vec::new(),
            track_uids: None,
        };
    }

    let mut real_gigs = Vec::new();
    let mut chosen_uids = Vec::new();
    let mut seen_chosen = std::collections::HashSet::new();

    for g in gigs {
        let picked_lists: Vec<&ListRow> = g
            .lists
            .iter()
            .filter(|l| what.gig_lists.contains(&l.id))
            .collect();
        if picked_lists.is_empty() {
            continue;
        }
        if g.id == -1 {
            for l in picked_lists {
                for u in &l.uids {
                    let hx = uid_hex(u);
                    if seen_chosen.insert(hx.clone()) {
                        chosen_uids.push(hx);
                    }
                }
            }
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        let mut track_uids = Vec::new();
        let mut list_names = Vec::new();
        for l in picked_lists {
            list_names.push(l.name.clone());
            for u in &l.uids {
                let hx = uid_hex(u);
                if seen.insert(hx.clone()) {
                    track_uids.push(hx);
                }
            }
        }
        let meta = gig_meta.iter().find(|gm| gm.id == g.id);
        real_gigs.push(SyncGigEntry {
            name: g.name.clone(),
            date: meta.and_then(|gm| gm.date.clone()),
            venue: meta.map(|gm| gm.venue.clone()).unwrap_or_default(),
            notes: list_names.join(", "),
            track_uids,
        });
    }

    let playlist_ids: Vec<i64> = what.playlists.iter().copied().collect();

    if !real_gigs.is_empty() {
        return LanTransferPayload {
            scope: SyncScope::Gig,
            playlist_ids,
            gig_entries: real_gigs,
            track_uids: None,
        };
    }

    if !playlist_ids.is_empty() && smart_track_uids.is_empty() && chosen_uids.is_empty() {
        return LanTransferPayload {
            scope: SyncScope::Playlists,
            playlist_ids,
            gig_entries: Vec::new(),
            track_uids: None,
        };
    }

    if !playlist_ids.is_empty() && (!smart_track_uids.is_empty() || !chosen_uids.is_empty()) {
        // Combine regular playlists + resolved smart/chosen tracks cleanly if mixed.
        let mut combined = smart_track_uids.to_vec();
        for u in chosen_uids {
            if !combined.contains(&u) {
                combined.push(u);
            }
        }
        if playlist_ids.len() == smart_track_uids.len().min(playlist_ids.len()) && !combined.is_empty() {
            return LanTransferPayload {
                scope: SyncScope::Tracks,
                playlist_ids: Vec::new(),
                gig_entries: Vec::new(),
                track_uids: Some(combined),
            };
        }
        return LanTransferPayload {
            scope: SyncScope::Playlists,
            playlist_ids,
            gig_entries: Vec::new(),
            track_uids: None,
        };
    }

    let mut all_tracks = chosen_uids;
    for u in smart_track_uids {
        if !all_tracks.contains(u) {
            all_tracks.push(u.clone());
        }
    }
    LanTransferPayload {
        scope: SyncScope::Tracks,
        playlist_ids: Vec::new(),
        gig_entries: Vec::new(),
        track_uids: Some(all_tracks),
    }
}

/// Smart playlist selection metadata passed into background LAN manifest building.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartPlaylistSelection {
    pub id: i64,
    pub name: String,
    pub rule: String,
}

fn resolve_smart_playlist_uids(
    h: &combine_library::LibraryHandle,
    id: i64,
    rule: &str,
) -> Vec<String> {
    use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let filter = if id > 0 {
        Filter {
            playlist: Some(id),
            ..Default::default()
        }
    } else {
        Filter {
            text: Some(rule.to_string()),
            ..Default::default()
        }
    };
    let mut after = None;
    loop {
        let q = ListQuery {
            sort: SortKey::Path,
            dir: Dir::Asc,
            after: after.take(),
            limit: Some(PAGE_MAX),
            filter: filter.clone(),
            columns: ColumnSet(vec![Column::Path]),
        };
        let Ok(page) = h.list_page(q) else { break };
        for r in &page.rows {
            let hx = uid_hex(&r.uid);
            if seen.insert(hx.clone()) {
                out.push(hx);
            }
        }
        match page.next {
            Some(n) => after = Some(n),
            None => break,
        }
    }
    if out.is_empty() && id > 0 && !rule.trim().is_empty() {
        let mut after = None;
        let fallback = Filter {
            text: Some(rule.to_string()),
            ..Default::default()
        };
        loop {
            let q = ListQuery {
                sort: SortKey::Path,
                dir: Dir::Asc,
                after: after.take(),
                limit: Some(PAGE_MAX),
                filter: fallback.clone(),
                columns: ColumnSet(vec![Column::Path]),
            };
            let Ok(page) = h.list_page(q) else { break };
            for r in &page.rows {
                let hx = uid_hex(&r.uid);
                if seen.insert(hx.clone()) {
                    out.push(hx);
                }
            }
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
    }
    out
}

fn merge_manifest_tracks_and_files(
    base: &mut SyncManifest,
    base_files: &mut HashMap<String, PathBuf>,
    extra: SyncManifest,
    extra_files: HashMap<String, PathBuf>,
) {
    let mut seen_uids: HashSet<String> = base
        .tracks
        .iter()
        .filter(|t| !t.uid_hex.is_empty())
        .map(|t| t.uid_hex.to_ascii_lowercase())
        .collect();
    let mut used_rel_paths: HashSet<String> = base
        .tracks
        .iter()
        .map(|t| t.relative_path.clone())
        .collect();

    for mut track in extra.tracks {
        let uid_key = track.uid_hex.to_ascii_lowercase();
        if !uid_key.is_empty() && !seen_uids.insert(uid_key.clone()) {
            continue;
        }
        let orig_rel = track.relative_path.clone();
        let src_file = extra_files.get(&orig_rel).cloned();
        if !used_rel_paths.insert(track.relative_path.clone()) {
            let short = &uid_key[..uid_key.len().min(8)];
            let unique = if short.is_empty() {
                format!("extra/{}", track.file_name)
            } else {
                format!("{short}/{}", track.file_name)
            };
            used_rel_paths.insert(unique.clone());
            track.relative_path = unique;
        }
        if let Some(path) = src_file {
            base_files.insert(track.relative_path.clone(), path);
        }
        base.tracks.push(track);
    }
    base.recompute_totals();
}

/// Builds a complete `SyncManifest` and source file map for any combination of Whole Library,
/// Gigs, regular Playlists, Smart playlists, and Chosen tracks.
pub fn build_lan_manifest_and_files(
    db_path: &Path,
    local_id: &str,
    local_name: &str,
    what: &What,
    gigs: &[GigRow],
    gig_meta: &[crate::gigs::Gig],
    smart_playlists: &[SmartPlaylistSelection],
    lib_handle: Option<&combine_library::LibraryHandle>,
) -> Result<(SyncManifest, HashMap<String, PathBuf>), SyncError> {
    if what.all {
        return build_manifest_from_library(
            db_path,
            local_id,
            local_name,
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        );
    }

    let smart_ids: HashSet<i64> = smart_playlists.iter().map(|s| s.id).collect();
    let regular_playlist_ids: Vec<i64> = what
        .playlists
        .iter()
        .copied()
        .filter(|id| !smart_ids.contains(id))
        .collect();

    let mut resolved_smart_entries: Vec<SyncPlaylistEntry> = Vec::new();
    let mut smart_uids_all: Vec<String> = Vec::new();
    let mut seen_smart_uids: HashSet<String> = HashSet::new();
    if let Some(h) = lib_handle {
        for sp in smart_playlists {
            if !what.playlists.contains(&sp.id) {
                continue;
            }
            let uids = resolve_smart_playlist_uids(h, sp.id, &sp.rule);
            for u in &uids {
                if seen_smart_uids.insert(u.clone()) {
                    smart_uids_all.push(u.clone());
                }
            }
            resolved_smart_entries.push(SyncPlaylistEntry {
                name: sp.name.clone(),
                kind: "list".to_string(),
                track_uids: uids,
            });
        }
    }

    let mut real_gigs = Vec::new();
    let mut chosen_uids = Vec::new();
    let mut seen_chosen = HashSet::new();
    for g in gigs {
        let picked_lists: Vec<&ListRow> = g
            .lists
            .iter()
            .filter(|l| what.gig_lists.contains(&l.id))
            .collect();
        if picked_lists.is_empty() {
            continue;
        }
        if g.id == -1 {
            for l in picked_lists {
                for u in &l.uids {
                    let hx = uid_hex(u);
                    if seen_chosen.insert(hx.clone()) {
                        chosen_uids.push(hx);
                    }
                }
            }
            continue;
        }
        let mut seen = HashSet::new();
        let mut track_uids = Vec::new();
        let mut list_names = Vec::new();
        for l in picked_lists {
            list_names.push(l.name.clone());
            for u in &l.uids {
                let hx = uid_hex(u);
                if seen.insert(hx.clone()) {
                    track_uids.push(hx);
                }
            }
        }
        let meta = gig_meta.iter().find(|gm| gm.id == g.id);
        real_gigs.push(SyncGigEntry {
            name: g.name.clone(),
            date: meta.and_then(|gm| gm.date.clone()),
            venue: meta.map(|gm| gm.venue.clone()).unwrap_or_default(),
            notes: list_names.join(", "),
            track_uids,
        });
    }

    let mut extra_uids = smart_uids_all.clone();
    for u in &chosen_uids {
        if !extra_uids.contains(u) {
            extra_uids.push(u.clone());
        }
    }

    if !real_gigs.is_empty() {
        let (mut manifest, mut source_files) = build_manifest_from_library(
            db_path,
            local_id,
            local_name,
            "Crate",
            SyncScope::Gig,
            &regular_playlist_ids,
            &real_gigs,
            None,
        )?;
        if !extra_uids.is_empty() {
            let (extra, extra_files) = build_manifest_from_library(
                db_path,
                local_id,
                local_name,
                "Crate",
                SyncScope::Tracks,
                &[],
                &[],
                Some(&extra_uids),
            )?;
            merge_manifest_tracks_and_files(&mut manifest, &mut source_files, extra, extra_files);
        }
        for pl in resolved_smart_entries {
            manifest.playlist_names.push(pl.name.clone());
            manifest.playlists.push(pl);
        }
        return Ok((manifest, source_files));
    }

    if !regular_playlist_ids.is_empty() {
        let (mut manifest, mut source_files) = build_manifest_from_library(
            db_path,
            local_id,
            local_name,
            "Crate",
            SyncScope::Playlists,
            &regular_playlist_ids,
            &[],
            None,
        )?;
        if !extra_uids.is_empty() {
            let (extra, extra_files) = build_manifest_from_library(
                db_path,
                local_id,
                local_name,
                "Crate",
                SyncScope::Tracks,
                &[],
                &[],
                Some(&extra_uids),
            )?;
            merge_manifest_tracks_and_files(&mut manifest, &mut source_files, extra, extra_files);
        }
        for pl in resolved_smart_entries {
            manifest.playlist_names.push(pl.name.clone());
            manifest.playlists.push(pl);
        }
        return Ok((manifest, source_files));
    }

    if !resolved_smart_entries.is_empty() && chosen_uids.is_empty() {
        let (mut manifest, source_files) = build_manifest_from_library(
            db_path,
            local_id,
            local_name,
            "Crate",
            SyncScope::Tracks,
            &[],
            &[],
            Some(&smart_uids_all),
        )?;
        manifest.scope = SyncScope::Playlists;
        manifest.scope_label = SyncScope::Playlists.as_label().to_string();
        for pl in resolved_smart_entries {
            manifest.playlist_names.push(pl.name.clone());
            manifest.playlists.push(pl);
        }
        return Ok((manifest, source_files));
    }

    let (mut manifest, source_files) = build_manifest_from_library(
        db_path,
        local_id,
        local_name,
        "Crate",
        SyncScope::Tracks,
        &[],
        &[],
        Some(&extra_uids),
    )?;
    for pl in resolved_smart_entries {
        manifest.playlist_names.push(pl.name.clone());
        manifest.playlists.push(pl);
    }
    Ok((manifest, source_files))
}

fn split_json_objects(raw: &str) -> Vec<&str> {
    let mut objects = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut start: Option<usize> = None;

    for (idx, ch) in raw.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => {
                if depth == 0 {
                    start = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(s) = start.take() {
                            objects.push(&raw[s..=idx]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    objects
}

fn json_str_val(obj: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let after = obj.split(&pat).nth(1)?;
    let colon = after.split(':').nth(1)?.trim_start();
    if !colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in colon[1..].chars() {
        if escaped {
            match ch {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn json_u64_val(obj: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\"");
    let after = obj.split(&pat).nth(1)?;
    let colon = after.split(':').nth(1)?.trim_start();
    let digits: String = colon.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

fn json_bool_val(obj: &str, key: &str) -> Option<bool> {
    let pat = format!("\"{key}\"");
    let after = obj.split(&pat).nth(1)?;
    let colon = after.split(':').nth(1)?.trim_start();
    if colon.starts_with("true") {
        Some(true)
    } else if colon.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_str_array(obj: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\"");
    let Some(after) = obj.split(&pat).nth(1) else {
        return Vec::new();
    };
    let Some(colon) = after.split(':').nth(1).map(str::trim_start) else {
        return Vec::new();
    };
    if !colon.starts_with('[') {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut cur = String::new();
    for ch in colon[1..].chars() {
        if in_string {
            if escaped {
                match ch {
                    '\\' => cur.push('\\'),
                    '"' => cur.push('"'),
                    other => cur.push(other),
                }
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
                items.push(std::mem::take(&mut cur));
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == ']' {
            break;
        }
    }
    items
}

/// Parses the JSON array returned by Combine Link's `GET /v1/peers` endpoint.
pub fn parse_peers_json(raw: &str) -> Vec<PeerDevice> {
    let mut peers = Vec::new();
    for obj in split_json_objects(raw) {
        let Some(device_id) = json_str_val(obj, "device_id") else {
            continue;
        };
        let Some(name) = json_str_val(obj, "name") else {
            continue;
        };
        let Some(addr) = json_str_val(obj, "addr") else {
            continue;
        };
        let sync_port = json_u64_val(obj, "sync_port").unwrap_or(DEFAULT_TRANSFER_PORT as u64) as u16;
        let protocol_version =
            json_u64_val(obj, "protocol_version").unwrap_or(combine_sync::PROTOCOL_VERSION as u64) as u32;
        let track_count = json_u64_val(obj, "track_count").unwrap_or(0);
        let last_seen_ms = json_u64_val(obj, "last_seen_ms").unwrap_or(0) as i64;
        let online = json_bool_val(obj, "online").unwrap_or(true);
        let trusted = json_bool_val(obj, "trusted").unwrap_or(false);
        let apps = json_str_array(obj, "apps");
        let pairing_code = json_str_val(obj, "pairing_code");
        peers.push(PeerDevice {
            device_id,
            name,
            apps,
            addr,
            sync_port,
            protocol_version,
            track_count,
            last_seen_ms,
            online,
            trusted,
            pairing_code,
        });
    }
    peers
}

/// State for LAN peer discovery and device-to-device sync on the Export page.
pub struct LanSyncState {
    pub registry: PeerRegistry,
    discovery: Option<DiscoveryHandle>,
    discovery_started: bool,
    pub discovery_note: Option<String>,
    pub peers: Vec<PeerDevice>,
    pub selected_id: Option<String>,
    pub manual_addr: String,
    pub last_manual_addr: String,
    pub status: LanTransferStatus,
    rx: Option<Receiver<LanTransferStatus>>,
    local_peers_rx: Option<Receiver<Vec<PeerDevice>>>,
    local_peers_at: Option<std::time::Instant>,
    peers_at: Option<std::time::Instant>,
    shot_applied: bool,
}

impl Default for LanSyncState {
    fn default() -> Self {
        Self {
            registry: PeerRegistry::new(),
            discovery: None,
            discovery_started: false,
            discovery_note: None,
            peers: Vec::new(),
            selected_id: None,
            manual_addr: String::new(),
            last_manual_addr: String::new(),
            status: LanTransferStatus::Idle,
            rx: None,
            local_peers_rx: None,
            local_peers_at: None,
            peers_at: None,
            shot_applied: false,
        }
    }
}

impl LanSyncState {
    pub fn ensure_started(&mut self, loopback_only: bool) {
        if self.discovery_started {
            return;
        }
        self.discovery_started = true;
        if std::env::var_os("CRATE_SHOT_EXPORT_LAN").is_some() {
            let now = now_ms();
            self.registry.upsert_manual(PeerDevice {
                device_id: "yoga-decks".into(),
                name: "YOGA".into(),
                apps: vec!["DECKS".into()],
                addr: "192.168.1.42".into(),
                sync_port: DEFAULT_TRANSFER_PORT,
                protocol_version: combine_sync::PROTOCOL_VERSION,
                track_count: 1420,
                last_seen_ms: now,
                online: true,
                trusted: true,
                pairing_code: Some("424242".into()),
            });
            self.registry.upsert_manual(PeerDevice {
                device_id: "studio-pc-crate".into(),
                name: "Studio-PC".into(),
                apps: vec!["Crate".into()],
                addr: "192.168.1.18".into(),
                sync_port: DEFAULT_TRANSFER_PORT,
                protocol_version: combine_sync::PROTOCOL_VERSION,
                track_count: 3311,
                last_seen_ms: now,
                online: true,
                trusted: false,
                pairing_code: Some("181818".into()),
            });
            self.refresh_peers_now();
            return;
        }
        let name = default_device_name();
        let id = default_device_id(&name);
        let cfg = if loopback_only {
            DiscoveryConfig::loopback_test(id, name, vec!["Crate".into()], default_transfer_port())
        } else {
            DiscoveryConfig::lan_default(id, name, vec!["Crate".into()], default_transfer_port())
        };
        match DiscoveryHandle::start(cfg, self.registry.clone()) {
            Ok(h) => {
                self.discovery = Some(h);
                self.discovery_note = None;
            }
            Err(e) => {
                self.discovery_note = Some(format!(
                    "LAN beacon listener unavailable ({e}); enter a device IP below or run Combine Link."
                ));
            }
        }
        self.refresh_peers_now();
    }

    pub fn refresh_peers_now(&mut self) {
        self.peers_at = Some(std::time::Instant::now());
        self.peers = self.registry.online_peers(12_000, now_ms());
        let valid = self
            .selected_id
            .as_ref()
            .is_some_and(|id| self.peers.iter().any(|p| &p.device_id == id));
        if !valid && !self.peers.is_empty() {
            self.selected_id = self.peers.first().map(|p| p.device_id.clone());
        }
    }

    pub fn refresh_if_due(&mut self) {
        if let Some(rx) = &self.local_peers_rx {
            if let Ok(list) = rx.try_recv() {
                self.local_peers_rx = None;
                let now = now_ms();
                for mut p in list {
                    let trusted = self
                        .registry
                        .get(&p.device_id)
                        .map(|existing| existing.trusted)
                        .unwrap_or(p.trusted);
                    p.trusted = trusted;
                    p.last_seen_ms = now;
                    p.online = true;
                    self.registry.upsert_manual(p);
                }
                if self.discovery.is_none() {
                    self.discovery_note = None;
                }
                self.refresh_peers_now();
            }
        }
        if self.discovery.is_none()
            && !crate::lan_peers::loopback_only()
            && std::env::var_os("CRATE_SHOT_EXPORT_LAN").is_none()
            && self.local_peers_rx.is_none()
            && self
                .local_peers_at
                .map_or(true, |t| t.elapsed() >= std::time::Duration::from_secs(2))
        {
            self.local_peers_at = Some(std::time::Instant::now());
            let (tx, rx) = channel();
            self.local_peers_rx = Some(rx);
            std::thread::spawn(move || {
                let url = format!("http://127.0.0.1:{}/v1/peers", DEFAULT_TRANSFER_PORT);
                let agent = ureq::AgentBuilder::new()
                    .timeout(std::time::Duration::from_millis(250))
                    .build();
                if let Ok(resp) = agent.get(&url).call() {
                    if let Ok(body) = resp.into_string() {
                        let _ = tx.send(parse_peers_json(&body));
                    }
                }
            });
        }
        if self
            .peers_at
            .map_or(true, |t| t.elapsed() >= std::time::Duration::from_secs(1))
        {
            self.refresh_peers_now();
        }
    }

    pub fn restart_discovery(&mut self, loopback_only: bool) {
        self.discovery.take();
        self.discovery_started = false;
        self.ensure_started(loopback_only);
    }

    pub fn add_manual_peer(&mut self, addr_text: &str) -> Result<String, String> {
        let addr = parse_manual_peer_addr(addr_text)
            .ok_or_else(|| "Enter an IP or IP:port (e.g. 192.168.1.42)".to_string())?;
        let id = format!("manual-{}-{}", addr.ip(), addr.port());
        let peer = PeerDevice {
            device_id: id.clone(),
            name: addr.ip().to_string(),
            apps: vec!["Combine Link".into()],
            addr: addr.ip().to_string(),
            sync_port: addr.port(),
            protocol_version: combine_sync::PROTOCOL_VERSION,
            track_count: 0,
            last_seen_ms: now_ms(),
            online: true,
            trusted: false,
            pairing_code: None,
        };
        self.registry.upsert_manual(peer);
        self.last_manual_addr = addr_text.trim().to_string();
        self.selected_id = Some(id.clone());
        self.refresh_peers_now();
        Ok(id)
    }

    /// Surfaces bind/network discovery notes when no peers have been discovered yet.
    pub fn location_note(&self) -> String {
        lan_location_note(self.peers.len(), self.discovery_note.as_deref())
    }

    pub fn selected_peer(&self) -> Option<&PeerDevice> {
        let id = self.selected_id.as_ref()?;
        self.peers.iter().find(|p| &p.device_id == id)
    }

    pub fn send_button_label(&self) -> String {
        match self.selected_peer() {
            Some(p) => format!("Send to {}", p.name),
            None => "Send to device".to_string(),
        }
    }

    pub fn can_send(&self, has_what: bool) -> bool {
        self.selected_peer().is_some() && has_what && !self.status.is_active()
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            let mut done = false;
            while let Ok(next) = rx.try_recv() {
                done = !next.is_active();
                self.status = next;
            }
            if done {
                self.rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    pub fn start_transfer(
        &mut self,
        db_path: PathBuf,
        peer: PeerDevice,
        what: &What,
        gigs: &[GigRow],
        gig_meta: &[crate::gigs::Gig],
        smart_playlists: Vec<SmartPlaylistSelection>,
        lib_handle: Option<combine_library::LibraryHandle>,
    ) {
        if self.status.is_active() {
            return;
        }
        let Ok(peer_addr) = peer.endpoint().parse::<SocketAddr>() else {
            self.status = LanTransferStatus::Error(format!("invalid peer address {}", peer.endpoint()));
            return;
        };

        let local_name = default_device_name();
        let local_id = default_device_id(&local_name);
        let pairing = pairing_code_for_peer(&local_id, &peer);
        let what_snap = What {
            all: what.all,
            playlists: what.playlists.clone(),
            gig_lists: what.gig_lists.clone(),
            open: what.open.clone(),
        };
        let gigs_snap = gigs.to_vec();
        let gig_meta_snap = gig_meta.to_vec();

        let device_name = peer.name.clone();
        self.status = LanTransferStatus::WaitingForAccept {
            device_name: device_name.clone(),
            pairing_code: pairing.clone(),
        };

        let (tx, rx) = channel();
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let built = build_lan_manifest_and_files(
                &db_path,
                &local_id,
                &local_name,
                &what_snap,
                &gigs_snap,
                &gig_meta_snap,
                &smart_playlists,
                lib_handle.as_ref(),
            );
            let (manifest, source_files) = match built {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.send(LanTransferStatus::Error(e.to_string()));
                    return;
                }
            };
            if manifest.tracks.is_empty() {
                let _ = tx.send(LanTransferStatus::Error(
                    "No audio files on disk matched the selected scope".to_string(),
                ));
                return;
            }

            let name_for_cb = device_name.clone();
            let pairing_for_cb = pairing.clone();
            let res = send_manifest_and_files(
                peer_addr,
                &manifest,
                &source_files,
                Some(&pairing),
                &mut |phase| {
                    let mapped = match phase {
                        TransferPhase::WaitingForAcceptance => LanTransferStatus::WaitingForAccept {
                            device_name: name_for_cb.clone(),
                            pairing_code: pairing_for_cb.clone(),
                        },
                        TransferPhase::Negotiating => LanTransferStatus::Negotiating {
                            device_name: name_for_cb.clone(),
                        },
                        TransferPhase::Transferring {
                            completed_files,
                            total_files,
                            sent_bytes,
                            total_bytes,
                            current_file,
                        } => LanTransferStatus::Sending {
                            device_name: name_for_cb.clone(),
                            completed_files,
                            total_files,
                            sent_bytes,
                            total_bytes,
                            current_file,
                        },
                        TransferPhase::ImportingDatabase => LanTransferStatus::Importing {
                            device_name: name_for_cb.clone(),
                        },
                        TransferPhase::Completed {
                            imported_created,
                            imported_existing,
                            playlists_created,
                        } => LanTransferStatus::Complete {
                            device_name: name_for_cb.clone(),
                            created: imported_created,
                            existing: imported_existing,
                            playlists_created,
                        },
                        TransferPhase::Declined { reason } => LanTransferStatus::Declined {
                            device_name: name_for_cb.clone(),
                            reason,
                        },
                        TransferPhase::Failed { error } => LanTransferStatus::Error(error),
                    };
                    let _ = tx.send(mapped);
                },
            );

            match res {
                Ok(done) => {
                    let _ = tx.send(LanTransferStatus::Complete {
                        device_name,
                        created: done.imported_created,
                        existing: done.imported_existing,
                        playlists_created: done.playlists_created,
                    });
                }
                Err(SyncError::Declined(reason)) => {
                    let _ = tx.send(LanTransferStatus::Declined {
                        device_name,
                        reason,
                    });
                }
                Err(e) => {
                    let _ = tx.send(LanTransferStatus::Error(e.to_string()));
                }
            }
        });
    }
}

/// The How choices; the board has them all ticked except the stems box.
pub struct How {
    pub copy: bool,
    pub convert: bool,
    pub aiff: bool,
    pub cues: bool,
    pub mp3fix: bool,
    pub stems: bool,
    pub tag: bool,
    pub pioneer: bool,
}

impl Default for How {
    fn default() -> Self {
        How { copy: true, convert: true, aiff: true, cues: true, mp3fix: true, stems: false, tag: false, pioneer: false }
    }
}

pub struct ExportState {
    pub what: What,
    pub how: How,
    /// the count and size of what is picked
    pub stats: super::export_check::Stats,
    /// the saved presets
    pub presets: crate::export_presets::Presets,
    /// whether the "Presets ▾" dropdown is open
    pub presets_open: bool,
    /// the export being written, or the last one written
    pub job: Option<super::export_check::ExportJob>,
    pub gigs: Vec<GigRow>,
    /// the songs picked in the Library menu ("Export…"): shown as a gig of their own
    pub chosen: Option<GigRow>,
    gigs_at: Option<std::time::Instant>,
    pub format: usize,
    pub loc: Where,
    /// the index (in `sticks`) of the stick chosen
    pub stick: usize,
    pub sticks: Vec<Stick>,
    sticks_at: Option<std::time::Instant>,
    /// the folder the user picked
    pub folder: Option<PathBuf>,
    /// background probe for Whole Library total file size
    lib_size: LibrarySizeProbe,
    /// LAN peer discovery & transfer state for Send to Device (LAN)
    pub lan: LanSyncState,
    /// whether `loc` was loaded explicitly or picked by the user
    loc_explicit: bool,
    /// where the last format and folder are kept (the library folder); None: not kept
    keep: Option<PathBuf>,
}

const FILE: &str = "export.txt";
/// The format chosen the first time (the board has Serato selected).
const FIRST: usize = 1;

fn where_to_str(loc: Where) -> &'static str {
    match loc {
        Where::Folder => "folder",
        Where::Stick => "stick",
        Where::Both => "both",
        Where::LanDevice => "lan",
    }
}

fn where_from_str(s: &str) -> Option<Where> {
    match s.trim() {
        "folder" | "0" => Some(Where::Folder),
        "stick" | "1" => Some(Where::Stick),
        "both" | "2" => Some(Where::Both),
        "lan" | "3" => Some(Where::LanDevice),
        _ => None,
    }
}

pub fn lan_location_note(peers_len: usize, discovery_note: Option<&str>) -> String {
    match peers_len {
        0 => match discovery_note.map(str::trim).filter(|s| !s.is_empty()) {
            Some(note) => note.to_string(),
            None => "Scanning LAN for Combine Link devices".to_string(),
        },
        1 => "1 device online".to_string(),
        n => format!("{n} devices online"),
    }
}

impl Default for ExportState {
    fn default() -> Self {
        ExportState {
            what: What::default(),
            how: How::default(),
            stats: Default::default(),
            presets: Default::default(),
            presets_open: false,
            job: None,
            gigs: Vec::new(),
            chosen: None,
            gigs_at: None,
            format: 1,
            loc: Where::Folder,
            stick: 0,
            sticks: Vec::new(),
            sticks_at: None,
            folder: None,
            lib_size: LibrarySizeProbe::default(),
            lan: LanSyncState::default(),
            loc_explicit: false,
            keep: None,
        }
    }
}

impl ExportState {
    /// The format, folder, location kind, and LAN peer choices last used, read from the library folder.
    pub fn load(dir: &std::path::Path) -> ExportState {
        let mut s = ExportState { keep: Some(dir.to_path_buf()), presets: crate::export_presets::Presets::load(dir), ..Default::default() };
        if let Ok(t) = std::fs::read_to_string(dir.join(FILE)) {
            let mut l = t.lines();
            s.format = l.next().and_then(|v| v.trim().parse::<usize>().ok()).filter(|f| *f < FORMATS.len()).unwrap_or(FIRST);
            s.how.pioneer = s.format == REKORDBOX;
            s.folder = l.next().map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from);
            if let Some(w) = l.next().and_then(where_from_str) {
                s.loc = w;
                s.loc_explicit = true;
            }
            if let Some(pid) = l.next().map(str::trim).filter(|p| !p.is_empty()) {
                s.lan.selected_id = Some(pid.to_string());
            }
            if let Some(addr) = l.next().map(str::trim).filter(|p| !p.is_empty()) {
                s.lan.manual_addr = addr.to_string();
                s.lan.last_manual_addr = addr.to_string();
                if let Some(parsed) = parse_manual_peer_addr(addr) {
                    let expected_id = format!("manual-{}-{}", parsed.ip(), parsed.port());
                    let peer = PeerDevice {
                        device_id: expected_id.clone(),
                        name: parsed.ip().to_string(),
                        apps: vec!["Combine Link".into()],
                        addr: parsed.ip().to_string(),
                        sync_port: parsed.port(),
                        protocol_version: combine_sync::PROTOCOL_VERSION,
                        track_count: 0,
                        last_seen_ms: now_ms(),
                        online: true,
                        trusted: false,
                        pairing_code: None,
                    };
                    s.lan.registry.upsert_manual(peer);
                    if s.lan.selected_id.is_none() {
                        s.lan.selected_id = Some(expected_id);
                    }
                    s.lan.refresh_peers_now();
                }
            }
        }
        s
    }

    pub fn save(&self) {
        if let Some(d) = &self.keep {
            let folder = self.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let where_kind = where_to_str(self.loc);
            let selected_peer_id = self.lan.selected_id.as_deref().unwrap_or("");
            let manual_peer_addr = if !self.lan.manual_addr.trim().is_empty() {
                self.lan.manual_addr.trim()
            } else {
                self.lan.last_manual_addr.trim()
            };
            let _ = std::fs::write(
                d.join(FILE),
                format!("{}\n{}\n{}\n{}\n{}\n", self.format, folder, where_kind, selected_peer_id, manual_peer_addr),
            );
        }
    }

    /// The folders the export writes into: the picked folder, the stick, or both (empty for LAN device sync).
    pub fn dests(&self) -> Vec<PathBuf> {
        let stick = self.sticks.get(self.stick).map(|s| PathBuf::from(&s.root));
        let folder = self.folder.clone();
        match self.loc {
            Where::Folder => folder.into_iter().collect(),
            Where::Stick => stick.into_iter().collect(),
            Where::Both => stick.into_iter().chain(folder).collect(),
            Where::LanDevice => Vec::new(),
        }
    }

    /// The current choices as a preset named `name`.
    pub fn snapshot(&self, name: String) -> crate::export_presets::Preset {
        let h = &self.how;
        crate::export_presets::Preset {
            name,
            format: self.format,
            loc: match self.loc {
                Where::Folder => 0,
                Where::Stick => 1,
                Where::Both => 2,
                Where::LanDevice => 3,
            },
            all: self.what.all,
            playlists: self.what.playlists.iter().copied().collect(),
            gig_lists: self.what.gig_lists.iter().copied().collect(),
            how: [h.copy, h.convert, h.aiff, h.cues, h.mp3fix, h.stems, h.tag],
        }
    }

    /// Takes a preset's choices (a stick it asks for that is not plugged in becomes a folder).
    pub fn apply(&mut self, p: &crate::export_presets::Preset) {
        self.format = p.format.min(FORMATS.len() - 1);
        self.loc = match p.loc {
            1 if !self.sticks.is_empty() => Where::Stick,
            2 if !self.sticks.is_empty() && self.format == REKORDBOX => Where::Both,
            3 => Where::LanDevice,
            _ => Where::Folder,
        };
        self.what.all = p.all;
        self.what.playlists = p.playlists.iter().copied().collect();
        self.what.gig_lists = p.gig_lists.iter().copied().collect();
        let b = p.how;
        self.how = How { copy: b[0], convert: b[1], aiff: b[2], cues: b[3], mp3fix: b[4], stems: b[5], tag: b[6], pioneer: self.format == REKORDBOX };
        self.loc_explicit = true;
        self.save();
    }

    /// "Cancel": every choice back to the defaults (the first-time format, nothing picked, no folder).
    pub fn reset(&mut self) {
        self.what = What::default();
        self.how = How::default();
        self.format = FIRST;
        self.loc = default_where(FIRST, !self.sticks.is_empty());
        self.loc_explicit = false;
        self.stick = 0;
        self.folder = None;
        if !self.lan.status.is_active() {
            self.lan.status = LanTransferStatus::Idle;
        }
        self.save();
    }

    pub fn choose_folder(&mut self, p: PathBuf) {
        self.folder = Some(p);
        self.save();
    }

    /// The sticks again every few seconds (one can be plugged in or pulled out); the choices stay valid.
    fn refresh(&mut self) {
        if self.sticks_at.map_or(false, |t| t.elapsed() < std::time::Duration::from_secs(3)) {
            return;
        }
        let first = self.sticks_at.is_none();
        self.sticks_at = Some(std::time::Instant::now());
        self.sticks = drives::sticks();
        // test renders only (CRATE_SHOT_EXPORT_STICK=1, also implied by CRATE_SHOT_EXPORT_FORMAT: the board's Export frames show the stick): the board's stick, E:\ Gig stick (exFAT, 18 GB free)
        if std::env::var_os("CRATE_SHOT_EXPORT_STICK").is_some() || std::env::var_os("CRATE_SHOT_EXPORT_FORMAT").is_some() {
            self.sticks = vec![drives::Stick { root: "E:\\".into(), label: "Gig stick".into(), fs: "exFAT".into(), free: 18 * 1024 * 1024 * 1024 }];
        }
        if first && self.loc != Where::LanDevice && !self.loc_explicit {
            self.loc = default_where(self.format, !self.sticks.is_empty());
        }
        if self.stick >= self.sticks.len() {
            self.stick = 0;
        }
        if self.sticks.is_empty() && matches!(self.loc, Where::Stick | Where::Both) {
            self.loc = Where::Folder;
        }
    }

    pub fn choose_format(&mut self, f: usize) {
        self.format = f;
        self.how.pioneer = f == REKORDBOX;
        self.loc = default_where(f, !self.sticks.is_empty());
        self.loc_explicit = false;
        self.save();
    }

    pub fn invalidate_gigs_cache(&mut self) {
        self.gigs_at = None;
        self.lib_size.asked_for = None;
        self.lib_size.bytes = None;
    }
}

/// The picked mark of the board: a dark-blue box (#1D3A66, border #36506F) with a ✓ in it; "–" when only some of a group is picked; an empty box
/// when not. A radio is a ring with a dot.
pub(super) fn mark(p: &egui::Painter, c: egui::Pos2, state: u8, size: f32, fade: &dyn Fn(Color32) -> Color32) {
    let r = egui::Rect::from_center_size(c, egui::vec2(size, size));
    if state == 0 {
        p.rect_filled(r, 4.0, fade(theme::BG));
        p.rect_stroke(r, 4.0, egui::Stroke::new(1.0, fade(theme::LINE2)), egui::StrokeKind::Inside);
    } else {
        p.rect_filled(r, 4.0, fade(theme::ACCENT_FILL));
        p.rect_stroke(r, 4.0, egui::Stroke::new(1.0, fade(theme::ACCENT_LINE)), egui::StrokeKind::Inside);
        p.text(c, egui::Align2::CENTER_CENTER, if state == 1 { "✓" } else { "–" }, egui::FontId::proportional(11.0), fade(theme::ACCENT_TEXT));
    }
}

/// The picked mark of Format and Location: a round dark-blue disc (#1D3A66, border #36506F) with a ✓ when picked, an empty ring when not.
fn round_mark(p: &egui::Painter, c: egui::Pos2, on: bool, fade: &dyn Fn(Color32) -> Color32) {
    if on {
        p.circle(c, 8.0, fade(theme::ACCENT_FILL), egui::Stroke::new(1.0, fade(theme::ACCENT_LINE)));
        p.text(c, egui::Align2::CENTER_CENTER, "✓", egui::FontId::proportional(11.0), fade(theme::ACCENT_TEXT));
    } else {
        p.circle(c, 8.0, fade(theme::BG), egui::Stroke::new(1.0, fade(theme::LINE2)));
    }
}

/// An option inside a column card: the picked mark at the left, then the title and its note. A disabled one is drawn at 40% and gives no click.
/// Returns true when it is clicked.
fn option(ui: &mut egui::Ui, title: &str, note: &str, selected: bool, enabled: bool) -> bool {
    // a long title or note wraps, and the card grows with it
    let room = (ui.available_width() - 52.0).max(40.0);
    let title_g = ui.painter().layout(title.to_string(), egui::FontId::proportional(13.0), theme::TEXT, room);
    let note_g = (!note.is_empty()).then(|| ui.painter().layout(note.to_string(), egui::FontId::proportional(11.0), theme::GREY, room));
    let body_h = title_g.size().y + note_g.as_ref().map_or(0.0, |g| 4.0 + g.size().y);
    let h = 58.0f32.max(body_h + 24.0);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    let line = if selected { theme::ACCENT_LINE } else { theme::BOARD_LINE };
    let hot = enabled && resp.hovered() && !selected;
    if selected || hot {
        ui.painter().rect_filled(r, 8.0, fade(if selected { theme::SEL } else { theme::BOARD_RAISE }));
    }
    ui.painter().rect_stroke(r, 8.0, egui::Stroke::new(1.0, fade(line)), egui::StrokeKind::Inside);
    round_mark(ui.painter(), egui::pos2(r.left() + 20.0, r.center().y), selected, &fade);
    let p = ui.painter().with_clip_rect(r.shrink2(egui::vec2(6.0, 0.0)));
    let x = r.left() + 38.0;
    let top = r.center().y - body_h / 2.0;
    let th = title_g.size().y;
    p.galley(egui::pos2(x, top), title_g, fade(theme::TEXT));
    if let Some(g) = note_g {
        p.galley(egui::pos2(x, top + th + 4.0), g, fade(theme::GREY));
    }
    enabled && resp.clicked()
}

/// One of the board's column cards: a box with a small grey label ("1. Format"), its grey sub-line (when it has one), then the content.
fn column(ui: &mut egui::Ui, w: f32, label: &str, sub: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
            let inner_w = (w - 34.0).max(80.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            // the board: the cards stretch to the page's height; the 11 px label, the 12 px line and the body are 10 px apart (4 px in the What card)
            let card_h: f32 = ui.data(|d| d.get_temp(egui::Id::unique("export-card-h"))).unwrap_or(0.0);
            ui.set_min_height((card_h - 34.0).max(0.0));
            let gap = if label.starts_with("3.") { 4.0 } else { 10.0 };
            ui.label(RichText::new(label).size(11.0).color(theme::GREY));
            if !sub.is_empty() {
                ui.add_space(gap);
                ui.label(RichText::new(sub).size(12.0).color(theme::GREY));
            }
            ui.add_space(gap);
            ui.spacing_mut().item_spacing.y = 10.0;
            body(ui);
        });
    });
}

/// A small grey label above a field.
fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.0).color(theme::GREY));
}

/// A row of the What list: a mark (0 off, 1 on, 2 some), an optional number, the title, a note under it and a figure at the right; an "indent" in px.
/// Returns (mark clicked, row clicked elsewhere).
/// A gig row has "−" or "+" at the left (16 px wide), before the mark.
fn what_row(ui: &mut egui::Ui, indent: f32, toggle: Option<&str>, state: u8, num: Option<&str>, title: &str, note: &str, right: &str) -> (bool, bool) {
    let tw = if toggle.is_some() { 18.0 } else { 0.0 };
    let xoff = indent + tw + 24.0 + if num.is_some() { 28.0 } else { 0.0 };
    let rg = (!right.is_empty()).then(|| ui.painter().layout_no_wrap(right.to_string(), egui::FontId::proportional(12.0), theme::GREY));
    let rw = rg.as_ref().map_or(0.0, |g| g.size().x + 6.0);
    // Truncate long gig/playlist names cleanly with ellipsis before the right-aligned count/time figure
    let room = (ui.available_width() - xoff - rw).max(20.0);
    let make_single = |txt: &str, size: f32, col: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(txt.to_string(), egui::FontId::proportional(size), col);
        job.wrap.max_width = room;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('\u{2026}');
        ui.painter().layout_job(job)
    };
    let tg = note.is_empty().then(|| make_single(title, 13.0, theme::TEXT));
    let pair = (!note.is_empty()).then(|| (make_single(title, 13.0, theme::TEXT), make_single(note, 11.0, theme::GREY)));
    let h = if tg.is_some() {
        if num.is_some() { 28.0_f32 } else { 34.0 }
    } else {
        44.0
    };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    ui.add_space(4.0);
    if resp.hovered() {
        ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
    }
    if let Some(t) = toggle {
        ui.painter().text(egui::pos2(r.left() + indent + 8.0, r.center().y), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(13.0), theme::GREY);
    }
    let cx = r.left() + indent + tw + 8.0;
    mark(ui.painter(), egui::pos2(cx, r.center().y), state, 16.0, &|c| c);
    let mut x = cx + 18.0;
    let p = ui.painter().with_clip_rect(r);
    if let Some(n) = num {
        p.text(egui::pos2(x, if note.is_empty() { r.center().y } else { r.top() + 15.0 }), egui::Align2::LEFT_CENTER, n, egui::FontId::proportional(11.0), theme::GREY);
        x += 28.0;
    }
    let clip = p.with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - rw - 4.0, r.max.y)));
    if let Some(g) = tg {
        let y = r.center().y - g.size().y / 2.0;
        clip.galley(egui::pos2(x, y), g, theme::TEXT);
    } else if let Some((g1, g2)) = pair {
        clip.galley(egui::pos2(x, r.top() + 15.0 - g1.size().y / 2.0), g1, theme::TEXT);
        clip.galley(egui::pos2(x, r.top() + 31.0 - g2.size().y / 2.0), g2, theme::GREY);
    }
    if let Some(g) = rg {
        p.galley(egui::pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, theme::GREY);
    }
    let on_mark = resp.interact_pointer_pos().map_or(false, |pp| pp.x >= cx - 10.0 && pp.x < cx + 12.0);
    (resp.clicked() && on_mark, resp.clicked() && !on_mark)
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    // the board: 6 px above (on top of the 4 px between rows), the 11 px label (15 px line), 4 px below
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(11.0).color(theme::GREY));
    ui.add_space(4.0);
}

/// A checkbox of the How list with its text (wrapped); true when clicked.
fn check_row(ui: &mut egui::Ui, on: bool, text: &str) -> bool {
    let g = ui.painter().layout(text.to_string(), egui::FontId::proportional(12.0), theme::TEXT, (ui.available_width() - 36.0).max(40.0));
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), g.size().y.max(16.0)), egui::Sense::click());
    // the 16 px box, 8 px, then the text: both centred on the row
    mark(ui.painter(), egui::pos2(r.left() + 8.0, r.center().y), on as u8, 16.0, &|c| c);
    ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, theme::TEXT);
    resp.clicked()
}

/// A radio control of the How list for mutually exclusive choices; true when clicked.
fn radio_row(ui: &mut egui::Ui, on: bool, text: &str) -> bool {
    let g = ui.painter().layout(text.to_string(), egui::FontId::proportional(12.0), theme::TEXT, (ui.available_width() - 36.0).max(40.0));
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), g.size().y.max(18.0)), egui::Sense::click());
    let c = egui::pos2(r.left() + 8.0, r.center().y);
    if on {
        ui.painter().circle(c, 7.5, theme::ACCENT_FILL, egui::Stroke::new(1.5, theme::ACCENT));
        ui.painter().circle_filled(c, 3.5, theme::ACCENT_TEXT);
    } else {
        ui.painter().circle(c, 7.5, theme::BG, egui::Stroke::new(1.2, theme::LINE2));
    }
    ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, theme::TEXT);
    resp.clicked()
}

/// The two small pill buttons of the convert choice, indented 24 px and wrapping cleanly inside the card width.
/// Returns Some(true) when the first is clicked, Some(false) when the second is.
fn choice_buttons(ui: &mut egui::Ui, first_on: bool, a: &str, b: &str) -> Option<bool> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
                for (i, (txt, on)) in [(a, first_on), (b, !first_on)].into_iter().enumerate() {
                    let (fill, line, ink) = if on {
                        (Color32::from_rgb(0x24, 0x30, 0x3F), theme::ACCENT_LINE, Color32::WHITE)
                    } else {
                        (Color32::TRANSPARENT, theme::LINE2, theme::TEXT)
                    };
                    if ui.add(egui::Button::new(RichText::new(txt).size(12.0).color(ink)).fill(fill).stroke(egui::Stroke::new(1.0, line)).corner_radius(6.0).min_size(egui::vec2(0.0, 26.0))).clicked() {
                        out = Some(i == 0);
                    }
                }
            });
        });
    });
    out
}

impl CrateApp {
    /// The "Saved presets" dropdown under the "Presets ▾" button, 300 px wide and right-aligned to it: a 32 px row for each preset (its name at the
    /// left, a muted "×" in a 22 px square at the right: "Delete preset"), and "N of 6 saved" at the bottom.
    fn presets_dropdown(&mut self, ctx: &egui::Context, btn: egui::Rect, btn_resp: &egui::Response) {
        let mut take: Option<usize> = None;
        let mut del: Option<usize> = None;
        let pos = egui::pos2(btn.right() - 300.0, btn.bottom() + 4.0);
        let shown = self.export.snapshot(String::new());
        let area = egui::Area::new(egui::Id::unique("saved-presets")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(0x1A, 0x1D, 0x22))
                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x48)))
                .corner_radius(8.0)
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, p) in self.export.presets.items.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(300.0, 32.0), egui::Sense::click());
                        let on = p.same_choices(&shown);
                        if on || resp.hovered() || (i == 0 && std::env::var_os("CRATE_SHOT_EXPORT_PRESETS").is_some()) {
                            ui.painter().rect_filled(r, 0.0, Color32::from_rgb(0x1F, 0x22, 0x28));
                        }
                        ui.painter().with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 34.0, r.max.y))).text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, &p.name, egui::FontId::proportional(12.5), theme::TEXT);
                        let x = egui::Rect::from_center_size(egui::pos2(r.right() - 21.0, r.center().y), egui::vec2(22.0, 22.0));
                        let xr = ui.interact(x, ui.scope_id().with(("preset-x", i)), egui::Sense::click()).on_hover_text("Delete preset");
                        if xr.hovered() {
                            ui.painter().rect_filled(x, 4.0, Color32::from_rgb(0x2A, 0x2E, 0x36));
                        }
                        ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(14.0), theme::GREY);
                        if xr.clicked() {
                            del = Some(i);
                        } else if resp.clicked() {
                            take = Some(i);
                        }
                    }
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add_space(0.0);
                        ui.label(RichText::new(self.export.presets.count_text()).size(11.5).color(theme::GREY));
                    });
                    ui.add_space(6.0);
                });
        });
        if let Some(i) = take {
            let p = self.export.presets.items[i].clone();
            self.export.apply(&p);
            self.export.presets_open = false;
        }
        if let Some(i) = del {
            self.export.presets.remove(i);
        }
        // a click anywhere else closes it
        let clicked_out = ctx.input(|i| i.pointer.any_click()) && ctx.input(|i| i.pointer.interact_pos()).map_or(false, |p| !area.response.rect.contains(p) && !btn_resp.rect.contains(p));
        if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.export.presets_open = false;
        }
    }

    pub(super) fn export_page_ui(&mut self, ui: &mut egui::Ui) {
        if self.gigs.is_none() || self.export.gigs_at.map_or(true, |t| t.elapsed() > std::time::Duration::from_secs(3)) {
            self.ensure_gigs();
            self.export.gigs = self.gigs.as_ref().map(|s| gig_rows(s, &self.gig_list)).unwrap_or_default();
            // test renders only (CRATE_SHOT_EXPORT_GIG): the board's nine timed playlists stand in for slot times the fixture's lists do not have
            if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                const T: [&str; 9] = ["12:00\u{2013}13:40", "13:40\u{2013}14:50", "16:00\u{2013}18:00", "19:00\u{2013}20:30", "20:30\u{2013}21:50", "21:50\u{2013}23:00", "23:00\u{2013}01:00", "01:00\u{2013}02:30", "02:30\u{2013}03:00"];
                for g in self.export.gigs.iter_mut().filter(|g| g.lists.len() == 9) {
                    for (l, t) in g.lists.iter_mut().zip(T) {
                        l.times = t.to_string();
                    }
                }
            }
            self.export.gigs_at = Some(std::time::Instant::now());
        }
        if let Some(c) = &self.export.chosen {
            if !self.export.gigs.iter().any(|g| g.id == -1) {
                self.export.gigs.insert(0, GigRow { id: c.id, name: c.name.clone(), title: c.title.clone(), lists: c.lists.clone() });
            }
        }
        if self.tree.is_empty() {
            self.load_tree();
        }
        let total = self.library.as_ref().ok().and_then(|l| l.handle.status().ok()).map(|s| s.records.max(0) as u64);
        let lib_handle = self.library.as_ref().ok().map(|l| l.handle.clone());
        let lib_db_path = self.library.as_ref().ok().map(|l| l.dir.join(crate::library::DB_NAME));
        let measured_lib_bytes = total.and_then(|t| self.export.lib_size.update(t, ui.ctx(), lib_handle));
        self.export.lan.ensure_started(self.shot.is_some() || crate::lan_peers::loopback_only());
        self.export.lan.refresh_if_due();
        self.export.lan.poll(ui.ctx());
        let mut lists: Vec<(i64, String, u64)> = self.tree.iter().filter(|n| n.kind == combine_library::api::PlaylistKind::List).map(|n| (n.id, n.name.clone(), n.items)).collect();
        let mut smart: Vec<(i64, String, u64)> = self.tree.iter().filter(|n| n.kind == combine_library::api::PlaylistKind::Smart).map(|n| (n.id, n.name.clone(), n.items)).collect();
        // test renders only (CRATE_SHOT_EXPORT_GIG=1): the board's sample Playlists (Warm-up 42, Prep 17) and Smart playlists ("Smart: 124-128, 4+ stars" 211)
        if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
            if lists.is_empty() { lists = vec![(-1, "Warm-up".into(), 42), (-2, "Prep".into(), 17)]; }
            if smart.is_empty() { smart = vec![(-3, "Smart: 124-128, 4+ stars".into(), 211)]; }
        }
        self.export.refresh();
        if self.shot.is_some()
            && !self.export.lan.shot_applied
            && std::env::var_os("CRATE_SHOT_EXPORT_LAN").is_some()
        {
            self.export.lan.shot_applied = true;
            self.export.loc = Where::LanDevice;
            self.export.what.set_whole_library(true);
            self.export.lan.refresh_peers_now();
        }
        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let title = ui.painter().layout_no_wrap("Export".to_string(), egui::FontId::proportional(20.0), theme::TEXT);
        let title_w = title.size().x;
        ui.painter().galley(egui::pos2(head.left() + 24.0, head.center().y - title.size().y / 2.0), title, theme::TEXT);
        // "Save as a preset": the choices now, named from the format and what is picked
        let pres_r = egui::Rect::from_min_size(egui::pos2(head.right() - 24.0 - 150.0, head.top() + 16.0), egui::vec2(150.0, 32.0));
        let save_r = egui::Rect::from_min_size(egui::pos2(pres_r.left() - 8.0 - 140.0, head.top() + 16.0), egui::vec2(140.0, 32.0));
        let mut left_limit = save_r.left() - 12.0;
        if !self.panel_open {
            let exp_r = egui::Rect::from_min_size(egui::pos2(save_r.left() - 8.0 - 96.0, head.top() + 16.0), egui::vec2(96.0, 32.0));
            left_limit = exp_r.left() - 12.0;
            let exp_click = ui.scope_builder(egui::UiBuilder::new().max_rect(exp_r), |ui| {
                ui.add(egui::Button::new(RichText::new("Export\u{2026}").size(12.5).color(theme::ACCENT_TEXT)).fill(theme::ACCENT_FILL).stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE)).corner_radius(8.0).min_size(exp_r.size())).clicked()
            }).inner;
            if exp_click {
                self.panel_open = true;
            }
        }
        let sub_max = (left_limit - (head.left() + 24.0 + title_w + 16.0)).max(40.0);
        let mut sub_job = egui::text::LayoutJob::simple_singleline("Take your library, or part of it, to another app or a USB stick. Your library is never changed.".to_string(), egui::FontId::proportional(12.0), theme::GREY);
        sub_job.wrap.max_width = sub_max;
        sub_job.wrap.max_rows = 1;
        sub_job.wrap.overflow_character = Some('\u{2026}');
        let sub_g = ui.painter().layout_job(sub_job);
        ui.painter().galley(egui::pos2(head.left() + 24.0 + title_w + 16.0, head.center().y - sub_g.size().y / 2.0), sub_g, theme::GREY);
        let can_save = !self.export.presets.full();
        let save_click = ui.scope_builder(egui::UiBuilder::new().max_rect(save_r), |ui| ui.add_enabled(can_save, egui::Button::new(RichText::new("Save as a preset").size(12.0).color(theme::TEXT)).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(8.0).min_size(save_r.size())).clicked()).inner;
        if save_click {
            let gigs: Vec<String> = self.export.gigs.iter().filter(|g| g.lists.iter().any(|l| self.export.what.gig_lists.contains(&l.id))).map(|g| g.name.clone()).collect();
            let name = crate::export_presets::auto_name(super::export_check::short_name(self.export.format), self.export.what.all, &gigs, self.export.what.playlists.len());
            let p = self.export.snapshot(name);
            self.export.presets.add(p);
        }
        // "Presets ▾": 150 px, the text at the left and the arrow at the right; it opens the dropdown of saved presets
        let pres_click = ui.interact(pres_r, ui.scope_id().with("presets-btn"), egui::Sense::click());
        let open = self.export.presets_open;
        ui.painter().rect_filled(pres_r, 8.0, if open || pres_click.hovered() { theme::BOARD_RAISE } else { theme::BOARD_PANEL });
        ui.painter().rect_stroke(pres_r, 8.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
        ui.painter().text(egui::pos2(pres_r.left() + 12.0, pres_r.center().y), egui::Align2::LEFT_CENTER, "Presets", egui::FontId::proportional(12.0), theme::TEXT);
        ui.painter().text(egui::pos2(pres_r.right() - 12.0, pres_r.center().y), egui::Align2::RIGHT_CENTER, "▾", egui::FontId::proportional(11.0), theme::GREY);
        if pres_click.clicked() {
            self.export.presets_open = !open;
        }
        if self.export.presets_open {
            self.presets_dropdown(ui.ctx(), pres_r, &pres_click);
        }
        let area = egui::Rect::from_min_max(egui::pos2(head.left() + 24.0, head.bottom() + 24.0), egui::pos2(head.right() - 24.0, ui.max_rect().bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("export-card-h"), area.height() - 44.0));
                // four cards side by side, 20 px apart: Format, Location, What, How
                let gap = 20.0;
                let w = ((ui.available_width() - 3.0 * gap) / 4.0).floor();
                // the Mixxx and VirtualDJ preview copy ("flat, no folders" / "a flat list", the flat file names) is approved by the user (2 Dec): shown like the others
                let pv = super::export_check::preview(self.export.format, &self.export.gigs, &self.export.what);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    column(ui, w, "1. Format", "Each DJ app reads its own format.", |ui| {
                        for (i, (title, note)) in FORMATS.iter().enumerate() {
                            if option(ui, title, note, self.export.format == i, i != REKORDBOX || CDJ_WRITING) {
                                self.export.choose_format(i);
                            }
                        }
                    });
                    column(ui, w, "2. Location", "Where the export is written.", |ui| {
                        let stick_line = self.export.sticks.get(self.export.stick).map(|s| s.line()).unwrap_or_default();
                        let has_stick = !self.export.sticks.is_empty();
                        let both_ok = CDJ_WRITING && self.export.format == REKORDBOX && has_stick;
                        if option(ui, "A folder on this computer", "choose any folder", self.export.loc == Where::Folder, true) {
                            self.export.loc = Where::Folder;
                            self.export.loc_explicit = true;
                            self.export.save();
                        }
                        if option(ui, "A USB stick", &stick_line, self.export.loc == Where::Stick, has_stick) {
                            self.export.loc = Where::Stick;
                            self.export.loc_explicit = true;
                            self.export.save();
                        }
                        if option(ui, "A USB stick and a folder", "rekordbox / CDJ only: the stick for the booth, the folder as your copy", self.export.loc == Where::Both, both_ok) {
                            self.export.loc = Where::Both;
                            self.export.loc_explicit = true;
                            self.export.save();
                        }
                        let lan_note = self.export.lan.location_note();
                        if option(ui, "Send to Device (LAN)", &lan_note, self.export.loc == Where::LanDevice, true) {
                            self.export.loc = Where::LanDevice;
                            self.export.loc_explicit = true;
                            self.export.lan.refresh_peers_now();
                            self.export.save();
                        }
                        if matches!(self.export.loc, Where::Stick | Where::Both) && has_stick {
                            field_label(ui, "USB stick");
                            let lines: Vec<String> = self.export.sticks.iter().map(|s| s.line()).collect();
                            egui::ComboBox::from_id_salt("export-stick").selected_text(stick_line.clone()).width(ui.available_width()).show_ui(ui, |ui| {
                                for (i, l) in lines.iter().enumerate() {
                                    ui.selectable_value(&mut self.export.stick, i, l.as_str());
                                }
                            });
                            if self.export.sticks.get(self.export.stick).is_some_and(Stick::is_ntfs) {
                                ui.add_space(4.0);
                                egui::Frame::new()
                                    .fill(theme::WARN_FILL)
                                    .stroke(egui::Stroke::new(1.0, theme::WARN_LINE))
                                    .corner_radius(8.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let is_cdj = self.export.format == REKORDBOX || self.export.how.pioneer;
                                        let head_w = if is_cdj {
                                            "NTFS drive \u{2014} CDJs require FAT32 or exFAT"
                                        } else {
                                            "NTFS drive detected"
                                        };
                                        let body_w = if is_cdj {
                                            "Pioneer CDJs and XDJs cannot read NTFS USB drives. Reformat as FAT32 or exFAT for booth use."
                                        } else {
                                            "Windows reads NTFS, but macOS (read-only) and standalone DJ players require FAT32 or exFAT."
                                        };
                                        ui.label(RichText::new(head_w).font(theme::semibold(11.5)).color(theme::WARN_TEXT));
                                        ui.label(RichText::new(body_w).size(11.0).color(theme::WARN_TEXT));
                                    });
                            }
                        }
                        if matches!(self.export.loc, Where::Folder | Where::Both) {
                            field_label(ui, "Folder");
                            let shown = self.export.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                            let (r, fresp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 6.0, theme::BOARD_BAR);
                            ui.painter().rect_stroke(r, 6.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                            // "Choose…" sits inside the field at the right, in accent-light; the folder is only chosen here, nothing is written to it
                            let choose = ui.painter().layout_no_wrap("Choose\u{2026}".to_string(), egui::FontId::proportional(12.0), theme::ACCENT_TEXT);
                            let cr = egui::Rect::from_min_size(egui::pos2(r.right() - 12.0 - choose.size().x, r.center().y - 10.0), egui::vec2(choose.size().x, 20.0));
                            let path_max = (cr.left() - 8.0 - (r.left() + 10.0)).max(20.0);
                            let mut path_job = egui::text::LayoutJob::simple_singleline(shown.clone(), egui::FontId::proportional(12.5), theme::TEXT);
                            path_job.wrap.max_width = path_max;
                            path_job.wrap.max_rows = 1;
                            path_job.wrap.break_anywhere = true;
                            path_job.wrap.overflow_character = Some('\u{2026}');
                            let path_g = ui.painter().layout_job(path_job);
                            ui.painter().galley(egui::pos2(r.left() + 10.0, r.center().y - path_g.size().y / 2.0), path_g, theme::TEXT);
                            if !shown.is_empty() {
                                fresp.on_hover_text(&shown);
                            }
                            ui.painter().galley(egui::pos2(cr.left(), r.center().y - choose.size().y / 2.0), choose, theme::ACCENT_TEXT);
                            let click = ui.interact(cr.expand2(egui::vec2(4.0, 6.0)), ui.scope_id().with("choose-folder"), egui::Sense::click());
                            if click.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    self.export.choose_folder(p);
                                }
                            }
                        }
                        if self.export.loc == Where::LanDevice {
                            self.lan_device_panel_ui(ui, lib_db_path.as_deref());
                        }
                    });
                    column(ui, w, "3. What", "Whole Library, gigs, playlists, or selected tracks.", |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let wh = &mut self.export.what;
                        // Whole Library scope (shows total track count & measured/estimated size)
                        let lib_tracks = total.unwrap_or(0);
                        let lib_summary = whole_library_summary(lib_tracks, measured_lib_bytes);
                        let (m, r) = what_row(ui, 0.0, None, wh.all as u8, None, "Whole Library", &lib_summary, "");
                        if m || r {
                            wh.toggle_whole_library();
                        }
                        // the gigs, each with its playlists in order
                        // a gig with no playlists has nothing to export: it is not listed
                        if self.export.gigs.iter().any(|g| !g.lists.is_empty()) {
                            section_label(ui, "Gigs, with their playlists in order");
                            let wh = &mut self.export.what;
                            for g in self.export.gigs.iter().filter(|g| !g.lists.is_empty()) {
                                let n = g.lists.len();
                                let k = g.lists.iter().filter(|l| wh.gig_lists.contains(&l.id)).count();
                                let (all_t, sel_t) = (g.tracks(|_| true), g.tracks(|l| wh.gig_lists.contains(&l.id)));
                                let open = wh.open.contains(&g.id);
                                let state = if k == 0 { 0 } else if k == n { 1 } else { 2 };
                                let (m, r) = what_row(ui, 0.0, Some(if open { "−" } else { "+" }), state, None, &g.title, "", &gig_note(n, k, all_t, if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() && n == 9 { 195 } else { sel_t }));
                                if r {
                                    if open { wh.open.remove(&g.id); } else { wh.open.insert(g.id); }
                                }
                                if m {
                                    if k == n {
                                        for l in &g.lists {
                                            wh.gig_lists.remove(&l.id);
                                        }
                                    } else {
                                        for l in &g.lists {
                                            wh.gig_lists.insert(l.id);
                                        }
                                    }
                                }
                                if open {
                                    for (i, l) in g.lists.iter().enumerate() {
                                        let on = wh.gig_lists.contains(&l.id);
                                        let (m2, r2) = what_row(ui, 34.0, None, on as u8, Some(&format!("{:02}", i + 1)), &l.name, &l.times, "");
                                        if m2 || r2 {
                                            if on {
                                                wh.gig_lists.remove(&l.id);
                                            } else {
                                                wh.gig_lists.insert(l.id);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        let wh = &mut self.export.what;
                        if !lists.is_empty() {
                            section_label(ui, "Playlists");
                            for (id, name, items) in &lists {
                                let on = wh.playlists.contains(id);
                                let (m, r) = what_row(ui, 0.0, None, on as u8, None, name, "", &group(*items));
                                if m || r {
                                    if on { wh.playlists.remove(id); } else { wh.playlists.insert(*id); }
                                }
                            }
                        }
                        if !smart.is_empty() {
                            section_label(ui, "Smart playlists");
                            for (id, name, items) in &smart {
                                let on = wh.playlists.contains(id);
                                let (m, r) = what_row(ui, 0.0, None, on as u8, None, name, "", &group(*items));
                                if m || r {
                                    if on { wh.playlists.remove(id); } else { wh.playlists.insert(*id); }
                                }
                            }
                        }
                        // EXP-037: Mashups, drawn as the board has them: the note says they are not exportable; Crate has no mashup projects to list yet
                        section_label(ui, "Mashups");
                        ui.add(egui::Label::new(RichText::new("Mashup projects are not exportable. The rendered track is an ordinary track and is listed with them.").size(12.0).color(theme::GREY)).wrap());
                        ui.add_space(10.0);
                        // the rendered mashup tracks are ordinary tracks; a mashup project itself is not listed (nothing links a render to its project yet), so the board's
                        // sample row shows only in the fixture (CRATE_SHOT_FIXTURE=1)
                        if crate::gigs::stems_ready_known().is_some() || std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                            ui.horizontal(|ui| {
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut false));
                                let w = ui.available_width() - 80.0;
                                ui.allocate_ui(egui::vec2(w, 18.0), |ui| {
                                    ui.add(egui::Label::new(RichText::new("Sample track 03 \u{00D7} Sample track 12 (Mashup)").size(12.0).color(theme::GREY)).wrap());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new("track \u{00B7} 6:12").size(11.0).color(theme::GREY));
                                });
                            });
                            ui.add_space(10.0);
                        }
                    });
                    column(ui, w, "4. How", "", |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let h = &mut self.export.how;
                        // Mutually exclusive radio controls for copy vs reference-in-place
                        if radio_row(ui, h.copy, "Copy the music files with it (a self-contained export pack)") {
                            h.copy = true;
                        }
                        if radio_row(ui, !h.copy, "Point at the files where they are (collection file only)") {
                            h.copy = false;
                        }
                        if check_row(ui, h.convert, "Convert files the target cannot play") {
                            h.convert = !h.convert;
                        }
                        if h.convert {
                            if let Some(a) = choice_buttons(ui, h.aiff, "to AIFF 16-bit (Club / CDJ)", "to MP3 320") {
                                h.aiff = a;
                            }
                        }
                        if check_row(ui, h.cues, "Include cues, loops, grids, colours and ratings") {
                            h.cues = !h.cues;
                        }
                        if check_row(ui, h.mp3fix, "Correct MP3 cue times for this app") {
                            h.mp3fix = !h.mp3fix;
                        }
                        if check_row(ui, h.stems, "Copy stems as audio files in a folder") {
                            h.stems = !h.stems;
                        }
                        if self.export.format == REKORDBOX {
                            if check_row(ui, h.pioneer, "Also write Pioneer / CDJ USB pack (PIONEER/ + Contents/)") {
                                h.pioneer = !h.pioneer;
                            }
                        }
                        // Writing library metadata / cue tags into the exported copies via lofty (originals strictly read-only)
                        if self.export.format == TRAKTOR {
                            if check_row(ui, h.tag, "Also write cues into the copied files' tags (optional)") {
                                h.tag = !h.tag;
                            }
                        } else if h.copy {
                            if check_row(ui, h.tag, "Write library tags into copied audio files (copies only)") {
                                h.tag = !h.tag;
                            }
                        }
                        if let Some((line, sub)) = notice(self.export.format, h.copy, h.tag) {
                            ui.add_space(6.0);
                            // amber in every case: fill #2A2113, border #5A4520, text #F1D3A0, the first line bold
                            let (fill, edge, ink) = (theme::WARN_FILL, theme::WARN_LINE, theme::WARN_TEXT);
                            egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, edge)).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    ui.label(RichText::new("ⓘ").size(12.0).line_height(Some(18.0)).color(ink));
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(RichText::new(line).font(egui::FontId::new(12.0, egui::FontFamily::Name(crate::inter::SEMIBOLD_FAMILY.into()))).line_height(Some(18.0)).color(ink));
                                        ui.label(RichText::new(sub).size(12.0).line_height(Some(18.0)).color(ink));
                                    });
                                });
                            });
                        }
                        if let Some(p) = &pv {
                            super::export_check::preview_box(ui, p);
                        }
                    });
                });
                ui.add_space(12.0);
                ui.label(RichText::new("To export a few tracks, right-click them in the Library → Export or Add to playlist, then pick that playlist here.").size(12.0).color(theme::GREY));
            });
        });
        let _ = Page::Export;
    }

    fn lan_device_panel_ui(&mut self, ui: &mut egui::Ui, lib_db_path: Option<&std::path::Path>) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Discovered LAN devices").size(11.0).color(theme::GREY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Refresh").size(11.0).color(theme::ACCENT_TEXT))
                            .fill(theme::BOARD_RAISE)
                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                            .corner_radius(6.0),
                    )
                    .clicked()
                {
                    if self.export.lan.discovery.is_none() {
                        self.export.lan.restart_discovery(self.shot.is_some() || crate::lan_peers::loopback_only());
                    } else {
                        self.export.lan.refresh_peers_now();
                    }
                }
            });
        });

        if self.export.lan.peers.is_empty() {
            egui::Frame::new()
                .fill(theme::BOARD_BAR)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No Combine Link devices found on LAN yet.")
                            .size(12.0)
                            .color(theme::TEXT_2),
                    );
                    ui.label(
                        RichText::new("Open Combine Link on the receiving laptop or add its IP below.")
                            .size(11.0)
                            .color(theme::GREY),
                    );
                });
        } else {
            let peers = self.export.lan.peers.clone();
            for peer in &peers {
                let selected = self.export.lan.selected_id.as_deref() == Some(peer.device_id.as_str());
                let line = if peer.track_count > 0 {
                    format!(
                        "{} \u{2014} {} ({} tracks)",
                        peer.addr,
                        peer.sync_port,
                        group(peer.track_count)
                    )
                } else {
                    format!("{} : {}", peer.addr, peer.sync_port)
                };
                let title = format!("\u{25CF} {}", peer.display_label());
                if option(ui, &title, &line, selected, true) {
                    self.export.lan.selected_id = Some(peer.device_id.clone());
                    self.export.save();
                }
            }
        }

        if let Some(note) = &self.export.lan.discovery_note {
            ui.label(RichText::new(note).size(11.0).color(theme::WARN_TEXT));
        }

        // Manual IP:port fallback when UDP multicast/broadcast is blocked
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 56.0).max(60.0);
            let addr_edit = ui.add_sized(
                egui::vec2(w, 26.0),
                egui::TextEdit::singleline(&mut self.export.lan.manual_addr)
                    .hint_text("192.168.1.42"),
            );
            if addr_edit.lost_focus() {
                self.export.save();
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Add").size(11.5).color(theme::TEXT))
                        .fill(theme::BOARD_RAISE)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(6.0)
                        .min_size(egui::vec2(48.0, 26.0)),
                )
                .clicked()
            {
                let addr = self.export.lan.manual_addr.clone();
                if let Err(err) = self.export.lan.add_manual_peer(&addr) {
                    self.export.lan.status = LanTransferStatus::Error(err);
                } else {
                    self.export.lan.manual_addr.clear();
                    self.export.save();
                }
            }
        });

        let has_what = self.export.what.has_selection();
        if let Some(peer) = self.export.lan.selected_peer().cloned() {
            let local_id = default_device_id(&default_device_name());
            let code = pairing_code_for_peer(&local_id, &peer);
            let (fill, edge) = if peer.trusted {
                (theme::OK_FILL, theme::OK_LINE)
            } else {
                (theme::WARN_FILL, theme::WARN_LINE)
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, edge))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if peer.trusted {
                        ui.label(
                            RichText::new(format!("\u{25CF} Paired & trusted \u{00B7} Code {code}"))
                                .size(11.5)
                                .color(theme::OK_TEXT),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!("New LAN device \u{2014} pairing code: {code}"))
                                .size(12.0)
                                .color(theme::WARN_TEXT),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Confirm this 6-digit code in Combine Link on {}.",
                                peer.name
                            ))
                            .size(11.0)
                            .color(theme::GREY),
                        );
                        let mut trusted = peer.trusted;
                        if ui
                            .checkbox(&mut trusted, format!("Trust {} on LAN", peer.name))
                            .changed()
                        {
                            self.export.lan.registry.set_trusted(&peer.device_id, trusted);
                            self.export.lan.refresh_peers_now();
                        }
                    }
                });
        }
        let can_send = self.export.lan.can_send(has_what) && lib_db_path.is_some();
        let btn_label = if self.export.lan.status.is_active() {
            "Sending\u{2026}".to_string()
        } else {
            self.export.lan.send_button_label()
        };
        let btn = if can_send {
            egui::Button::new(RichText::new(&btn_label).size(12.5).color(theme::ACCENT_TEXT))
                .fill(theme::ACCENT_FILL)
                .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
        } else {
            egui::Button::new(RichText::new(&btn_label).size(12.5).color(theme::GREY))
                .fill(theme::BOARD_RAISE)
                .stroke(egui::Stroke::new(1.0, theme::LINE2))
        }
        .corner_radius(8.0)
        .min_size(egui::vec2(ui.available_width(), 34.0));

        let resp = ui.add_enabled(can_send, btn);
        if !can_send {
            let why = if self.export.lan.status.is_active() {
                "Transfer in progress"
            } else if self.export.lan.selected_peer().is_none() {
                "Select a LAN device first"
            } else if !has_what {
                "Pick Whole Library, a gig, or a playlist in 3. What"
            } else {
                "Open a library first"
            };
            resp.on_hover_text(why);
        } else if resp.clicked() {
            if let Some(db) = lib_db_path {
                self.trigger_lan_transfer(db);
            }
        }

        if let Some(status_line) = self.export.lan.status.summary_line() {
            let (fill, edge, ink) = match &self.export.lan.status {
                LanTransferStatus::Complete { .. } => (theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT),
                LanTransferStatus::Declined { .. } => {
                    (theme::WARN_FILL, theme::WARN_LINE, theme::WARN_TEXT)
                }
                LanTransferStatus::Error(_) => (
                    theme::DANGER_FILL,
                    theme::DANGER_LINE,
                    Color32::from_rgb(0xF2, 0x8B, 0x82),
                ),
                _ => (theme::BOARD_BAR, theme::ACCENT_LINE, theme::TEXT),
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, edge))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(status_line).size(12.0).color(ink)).wrap());
                    if let LanTransferStatus::Sending {
                        sent_bytes,
                        total_bytes,
                        current_file,
                        ..
                    } = &self.export.lan.status
                    {
                        if !current_file.is_empty() {
                            ui.label(
                                RichText::new(current_file)
                                    .size(11.0)
                                    .color(theme::GREY),
                            );
                        }
                        if *total_bytes > 0 {
                            ui.add_space(4.0);
                            let (bar, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 6.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(bar, 3.0, Color32::from_rgb(0x26, 0x29, 0x30));
                            let share = (*sent_bytes as f32 / *total_bytes as f32).clamp(0.0, 1.0);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    bar.min,
                                    egui::vec2(bar.width() * share, 6.0),
                                ),
                                3.0,
                                Color32::from_rgb(0x4C, 0x9A, 0xFF),
                            );
                        }
                    }
                });
        }
    }

    pub(super) fn trigger_lan_transfer(&mut self, db_path: &std::path::Path) {
        let Some(peer) = self.export.lan.selected_peer().cloned() else { return };
        let smart_playlists: Vec<SmartPlaylistSelection> = self
            .export
            .what
            .playlists
            .iter()
            .filter_map(|id| self.tree.iter().find(|n| n.id == *id))
            .filter(|n| n.kind == combine_library::api::PlaylistKind::Smart)
            .map(|n| SmartPlaylistSelection {
                id: n.id,
                name: n.name.clone(),
                rule: n.rule.clone().unwrap_or_default(),
            })
            .collect();
        let lib_handle = self.library.as_ref().ok().map(|l| l.handle.clone());
        self.export.lan.start_transfer(
            db_path.to_path_buf(),
            peer,
            &self.export.what,
            &self.export.gigs,
            &self.gig_list,
            smart_playlists,
            lib_handle,
        );
    }
}

/// The Traktor target.
pub const TRAKTOR: usize = 0;
/// Serato.
pub const SERATO: usize = 1;

/// The notice (ⓘ) under the How choices, by case: (line, sub-line). None for every other case.
pub fn notice(format: usize, copy: bool, tag: bool) -> Option<(&'static str, &'static str)> {
    match (format, copy, tag) {
        (SERATO, true, _) => Some(("Serato keeps cues inside the audio files.", "Crate writes them into the copied files only; your originals are not changed.")),
        (SERATO, false, _) => Some(("Serato keeps cues inside the audio files, so cues need copied files.", "Turn on “Copy the music files with itâ€, or no cues will appear in Serato.")),
        // Traktor with the tag box: the board's notes (EXP-048/049), drawn dimmed while the tag writer is not built
        (TRAKTOR, true, true) => Some(("Optional tag: cues are also written into the files.", "Crate writes them into the copied files only; your originals are not changed.")),
        (TRAKTOR, false, true) => Some(("The tag option needs copied files.", "Turn on “Copy the music files with itâ€, or only the collection file is written.")),
        _ => None,
    }
}

/// "212 tracks"-style grouping: 3311 reads "3,311".
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A gig row's note: "N playlists · tracks" while all or none of its playlists are picked, "k of n · tracks" while some are.
pub fn gig_note(n: usize, k: usize, all_tracks: usize, sel_tracks: usize) -> String {
    if k == 0 || k == n {
        format!("{} · {}", if n == 1 { "1 playlist".to_string() } else { format!("{n} playlists") }, group(all_tracks as u64))
    } else {
        format!("{k} of {n} · {}", group(sel_tracks as u64))
    }
}

/// What the What list shows of one gig: its title ("name, 6 Dec") and its playlists (track lists) in order.
#[derive(Clone, Debug, Default)]
pub struct GigRow {
    pub id: i64,
    /// the gig's own name; `title` adds its date ("name, 6 Dec")
    pub name: String,
    pub title: String,
    pub lists: Vec<ListRow>,
}

#[derive(Clone, Debug, Default)]
pub struct ListRow {
    pub id: i64,
    pub name: String,
    /// "12:00–13:40" of the slot the list is in; empty when the slot has no times
    pub times: String,
    pub uids: Vec<[u8; 16]>,
    /// the file of each track in `uids`
    pub paths: Vec<String>,
    /// the tracks as the writer needs them
    pub items: Vec<crate::export_write::Track>,
}

impl GigRow {
    /// The different tracks of the playlists `pick` accepts.
    pub fn tracks(&self, pick: impl Fn(&ListRow) -> bool) -> usize {
        self.lists.iter().filter(|l| pick(l)).flat_map(|l| l.uids.iter()).collect::<std::collections::HashSet<_>>().len()
    }
}

/// The gigs (not the templates) with their playlists in order, from the gig store.
pub fn gig_rows(st: &crate::gigs::Store, gigs: &[crate::gigs::Gig]) -> Vec<GigRow> {
    gigs.iter()
        .filter(|g| g.shadow_of.is_none())
        .map(|g| GigRow {
            id: g.id,
            name: g.name.clone(),
            title: match &g.date {
                Some(d) => format!("{}, {}", g.name, crate::gigs::day_month(d)),
                None => g.name.clone(),
            },
            lists: st
                .lists(g.id)
                .unwrap_or_default()
                .into_iter()
                .map(|l| ListRow {
                    id: l.id,
                    times: match g.slots.get(l.slot).map(|s| (s.start, s.end)) {
                        Some((Some(a), Some(b))) => format!("{}–{}", crate::gigs::clock_text(a), crate::gigs::clock_text(b)),
                        _ => String::new(),
                    },
                    name: l.name,
                    uids: l.tracks.iter().map(|t| t.record).collect(),
                    paths: l.tracks.iter().map(|t| t.path.clone()).collect(),
                    items: l.tracks.iter().map(|t| crate::export_write::Track { title: t.title.clone(), artist: t.artist.clone(), secs: t.secs, path: t.path.clone(), uid: Some(t.record), bpm: t.bpm, key: t.key.clone(), ..Default::default() }).collect(),
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_has_six_targets_and_rekordbox_defaults_to_stick_and_folder() {
        assert_eq!(FORMATS.iter().map(|f| f.0).collect::<Vec<_>>(), ["Traktor", "Serato", "rekordbox / Pioneer CDJ (USB)", "VirtualDJ", "Mixxx", "Other"]);
        assert_eq!(FORMATS[REKORDBOX].0, "rekordbox / Pioneer CDJ (USB)");
        assert_eq!(default_where(REKORDBOX, true), Where::Both);
        assert_eq!(default_where(0, true), Where::Stick);
        // with no stick plugged in, every format writes to a folder
        assert_eq!((default_where(REKORDBOX, false), default_where(1, false)), (Where::Folder, Where::Folder));
    }

    #[test]
    fn the_last_format_and_folder_are_remembered() {
        let d = std::env::temp_dir().join(format!("crate-export-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // the first time: Serato and no folder
        let mut s = ExportState::load(&d);
        assert_eq!((s.format, s.folder.clone()), (FIRST, None));
        s.choose_format(4);
        s.choose_folder(PathBuf::from("D:/Exports"));
        let again = ExportState::load(&d);
        assert_eq!((again.format, again.folder), (4, Some(PathBuf::from("D:/Exports"))));
        // a damaged file falls back to the first-time choices
        std::fs::write(d.join(FILE), "99
").unwrap();
        assert_eq!(ExportState::load(&d).format, FIRST);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_target_is_selected_at_a_time_and_choosing_resets_the_location() {
        let mut s = ExportState::default();
        s.sticks = vec![Stick { root: "E:\\".into(), label: "Gig stick".into(), fs: "exFAT".into(), free: 18 << 30 }];
        s.choose_format(REKORDBOX);
        assert_eq!((s.format, s.loc, s.how.pioneer), (REKORDBOX, Where::Both, true));
        s.choose_format(1);
        assert_eq!((s.format, s.loc, s.how.pioneer), (1, Where::Stick, false));
    }

    #[test]
    fn the_notice_shows_only_in_its_case() {
        // Serato: the copy on or off
        assert_eq!(notice(SERATO, true, false).map(|n| n.0), Some("Serato keeps cues inside the audio files."));
        assert_eq!(notice(SERATO, false, false).map(|n| n.1), Some("Turn on “Copy the music files with itâ€, or no cues will appear in Serato."));
        // Traktor: no notice while the tag option is inert
        assert_eq!(notice(TRAKTOR, true, false), None);
        assert_eq!(notice(TRAKTOR, true, true).map(|n| n.0), Some("Optional tag: cues are also written into the files."));
        assert_eq!(notice(TRAKTOR, false, true).map(|n| n.0), Some("The tag option needs copied files."));
        // every other format: none
        for f in [2, 3, 4, 5] {
            assert_eq!((notice(f, true, true), notice(f, false, false)), (None, None));
        }
    }

    #[test]
    fn figures_read_as_the_board_writes_them() {
        assert_eq!((group(3311), group(212), group(88), group(1_000_000)), ("3,311".to_string(), "212".to_string(), "88".to_string(), "1,000,000".to_string()));
        assert_eq!(gig_note(9, 8, 195, 195), "8 of 9 · 195");
        assert_eq!(gig_note(4, 0, 88, 0), "4 playlists · 88");
        assert_eq!(gig_note(4, 4, 88, 88), "4 playlists · 88");
        assert_eq!(gig_note(1, 0, 5, 0), "1 playlist · 5");
    }

    #[test]
    fn a_gigs_playlists_list_in_order_with_the_times_of_their_slots_and_real_counts() {
        let d = std::env::temp_dir().join(format!("crate-export-what-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut st = crate::gigs::Store::open(&d).unwrap();
        let slots = vec![
            crate::gigs::Slot { name: "A".into(), hours: None, colour: 0, start: Some(720), end: Some(820) },
            crate::gigs::Slot { name: "B".into(), hours: None, colour: 1, start: None, end: None },
        ];
        let gid = st.create("Wedding", Some("2099-12-06"), "Hall", None, &slots).unwrap();
        let t = |n: u8| crate::gigs::ListTrack { record: [n; 16], title: format!("T{n}"), artist: String::new(), key: String::new(), bpm: None, secs: None, path: format!("/m/{n}") };
        let l1 = st.add_list(gid, 0, "Doors").unwrap();
        st.add_tracks(l1, &[t(1), t(2)]).unwrap();
        let l2 = st.add_list(gid, 1, "Party").unwrap();
        st.add_tracks(l2, &[t(2), t(3)]).unwrap();
        let rows = gig_rows(&st, &st.list().unwrap());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Wedding, 6 Dec");
        assert_eq!(rows[0].lists.iter().map(|l| (l.name.as_str(), l.times.as_str())).collect::<Vec<_>>(), [("Doors", "12:00–13:40"), ("Party", "")]);
        // a track in two playlists counts once
        assert_eq!((rows[0].tracks(|_| true), rows[0].tracks(|l| l.id == l1)), (3, 2));
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn how_starts_as_the_board_has_it() {
        let h = How::default();
        // all ticked (convert to AIFF) except the stems box and the optional tag box
        assert_eq!((h.copy, h.convert, h.aiff, h.cues, h.mp3fix, h.stems, h.tag), (true, true, true, true, true, false, false));
    }

    #[test]
    fn all_six_export_targets_are_enabled_and_presets_preserve_tag_option() {
        assert!(CDJ_WRITING);
        let mut s = ExportState::default();
        s.how.tag = true;
        let p = s.snapshot("Test".into());
        assert!(p.how[6]);
        let mut s2 = ExportState::default();
        s2.apply(&p);
        assert!(s2.how.tag);
        s2.how.stems = true;
        let p2 = s2.snapshot("Stems".into());
        assert!(p2.how[5]);
        let mut s3 = ExportState::default();
        s3.apply(&p2);
        assert!(s3.how.stems);
    }

    #[test]
    fn whole_library_scope_toggles_and_formats_track_count_and_estimated_size() {
        let mut what = What::default();
        assert!(!what.whole_library());
        assert!(!what.has_selection());

        what.toggle_whole_library();
        assert!(what.whole_library());
        assert!(what.has_selection());
        assert!(what.all);

        what.set_whole_library(false);
        assert!(!what.whole_library());
        assert!(!what.has_selection());

        // Estimated size before disk scan finishes (~36 MB per track) and exact measured size after.
        assert_eq!(whole_library_summary(0, None), "0 tracks · 0 KB");
        assert_eq!(whole_library_summary(1, Some(10_485_760)), "1 track · 10 MB");
        assert_eq!(
            whole_library_summary(100, None),
            format!("100 tracks · ~{}", size_text(estimate_library_bytes(100)))
        );
        assert_eq!(
            whole_library_summary(3311, Some(2_576_980_378)),
            "3,311 tracks · 2.4 GB"
        );
    }

    #[test]
    fn lan_device_target_state_tracks_discovered_peers_selection_and_send_readiness() {
        let mut lan = LanSyncState::default();
        assert_eq!(lan.send_button_label(), "Send to device");
        assert!(!lan.can_send(true));

        lan.registry.upsert_manual(PeerDevice {
            device_id: "yoga-1".into(),
            name: "YOGA".into(),
            apps: vec!["DECKS".into()],
            addr: "192.168.1.42".into(),
            sync_port: DEFAULT_TRANSFER_PORT,
            protocol_version: combine_sync::PROTOCOL_VERSION,
            track_count: 500,
            last_seen_ms: now_ms(),
            online: true,
            trusted: true,
            pairing_code: Some("123456".into()),
        });
        lan.refresh_peers_now();

        assert_eq!(lan.peers.len(), 1);
        assert_eq!(lan.peers[0].display_label(), "YOGA (DECKS)");
        assert_eq!(lan.send_button_label(), "Send to YOGA");
        assert!(!lan.can_send(false), "cannot send when nothing is picked in What");
        assert!(lan.can_send(true));

        // Manual IP entry parses bare IP (with default port) and IP:port, rejecting garbage.
        assert_eq!(
            parse_manual_peer_addr("192.168.1.55"),
            Some("192.168.1.55:47422".parse().unwrap())
        );
        assert_eq!(
            parse_manual_peer_addr("10.0.0.8:50000"),
            Some("10.0.0.8:50000".parse().unwrap())
        );
        assert_eq!(parse_manual_peer_addr("not-an-ip"), None);
        assert!(lan.add_manual_peer("192.168.1.99").is_ok());
        assert_eq!(lan.peers.len(), 2);
        assert_eq!(lan.selected_peer().map(|p| p.addr.as_str()), Some("192.168.1.99"));
    }

    #[test]
    fn lan_transfer_status_text_reflects_progress_and_completion_states() {
        assert_eq!(LanTransferStatus::Idle.summary_line(), None);
        let wait = LanTransferStatus::WaitingForAccept {
            device_name: "YOGA".into(),
            pairing_code: "424242".into(),
        };
        assert!(wait.is_active());
        assert_eq!(
            wait.summary_line().as_deref(),
            Some("Waiting for YOGA to accept\u{2026} (Code: 424242)")
        );

        let sending = LanTransferStatus::Sending {
            device_name: "YOGA".into(),
            completed_files: 42,
            total_files: 142,
            sent_bytes: 1_073_741_824,
            total_bytes: 2_147_483_648,
            current_file: "track42.flac".into(),
        };
        assert!(sending.is_active());
        assert_eq!(
            sending.summary_line().as_deref(),
            Some("Sending 42 / 142 tracks (1.0 GB / 2.0 GB)")
        );

        let done = LanTransferStatus::Complete {
            device_name: "YOGA".into(),
            created: 38,
            existing: 104,
            playlists_created: 4,
        };
        assert!(!done.is_active());
        assert!(done
            .summary_line()
            .unwrap()
            .contains("142 tracks (38 new), 4 playlists imported on YOGA"));

        let declined = LanTransferStatus::Declined {
            device_name: "YOGA".into(),
            reason: "Low disk space".into(),
        };
        assert!(!declined.is_active());
        assert_eq!(
            declined.summary_line().as_deref(),
            Some("Transfer declined by YOGA: Low disk space")
        );
    }

    #[test]
    fn lan_device_location_survives_stick_refresh_and_presets_roundtrip() {
        let mut s = ExportState::default();
        s.loc = Where::LanDevice;
        s.what.set_whole_library(true);
        // No sticks plugged in must not reset LanDevice back to Folder.
        s.refresh();
        assert_eq!(s.loc, Where::LanDevice);
        assert!(s.dests().is_empty());

        let preset = s.snapshot("LAN Backup".into());
        assert_eq!(preset.loc, 3);
        assert!(preset.all);

        let mut s2 = ExportState::default();
        s2.apply(&preset);
        assert_eq!(s2.loc, Where::LanDevice);
        assert!(s2.what.whole_library());
    }

    #[test]
    fn lan_payload_covers_whole_library_gig_playlists_smart_and_tracks() {
        let gigs = vec![
            GigRow {
                id: -1,
                name: "Chosen songs".into(),
                title: "Chosen songs (1)".into(),
                lists: vec![ListRow {
                    id: -1,
                    name: "Chosen songs".into(),
                    uids: vec![[0xaa; 16]],
                    ..Default::default()
                }],
            },
            GigRow {
                id: 7,
                name: "Club Night".into(),
                title: "Club Night, 6 Dec".into(),
                lists: vec![ListRow {
                    id: 70,
                    name: "Warmup".into(),
                    uids: vec![[0x11; 16], [0x22; 16]],
                    ..Default::default()
                }],
            },
        ];
        let gig_meta = vec![crate::gigs::Gig {
            id: 7,
            name: "Club Night".into(),
            date: Some("2026-12-06".into()),
            venue: "Sub Club".into(),
            template: None,
            slots: Vec::new(),
            shadow_of: None,
        }];

        // WholeLibrary
        let mut w_all = What::default();
        w_all.set_whole_library(true);
        let p_all = prepare_lan_transfer_payload(&w_all, &gigs, &gig_meta, &[]);
        assert_eq!(p_all.scope, SyncScope::WholeLibrary);

        // Gig with date/venue/notes preserved
        let mut w_gig = What::default();
        w_gig.gig_lists.insert(70);
        let p_gig = prepare_lan_transfer_payload(&w_gig, &gigs, &gig_meta, &[]);
        assert_eq!(p_gig.scope, SyncScope::Gig);
        assert_eq!(p_gig.gig_entries.len(), 1);
        assert_eq!(p_gig.gig_entries[0].date.as_deref(), Some("2026-12-06"));
        assert_eq!(p_gig.gig_entries[0].venue, "Sub Club");
        assert_eq!(p_gig.gig_entries[0].notes, "Warmup");
        assert_eq!(p_gig.gig_entries[0].track_uids.len(), 2);

        // Playlists
        let mut w_pl = What::default();
        w_pl.playlists.insert(42);
        let p_pl = prepare_lan_transfer_payload(&w_pl, &gigs, &gig_meta, &[]);
        assert_eq!(p_pl.scope, SyncScope::Playlists);
        assert_eq!(p_pl.playlist_ids, vec![42]);

        // Smart playlist resolved to track UIDs
        let p_smart = prepare_lan_transfer_payload(&w_pl, &gigs, &gig_meta, &[uid_hex(&[0x33; 16])]);
        assert_eq!(p_smart.scope, SyncScope::Tracks);
        assert_eq!(p_smart.track_uids, Some(vec![uid_hex(&[0x33; 16])]));

        // Chosen tracks (from Library -> Export...)
        let mut w_tr = What::default();
        w_tr.gig_lists.insert(-1);
        let p_tr = prepare_lan_transfer_payload(&w_tr, &gigs, &gig_meta, &[]);
        assert_eq!(p_tr.scope, SyncScope::Tracks);
        assert_eq!(p_tr.track_uids, Some(vec![uid_hex(&[0xaa; 16])]));
    }

    #[test]
    fn pairing_code_for_peer_handles_default_and_explicit_codes() {
        let mut peer = PeerDevice {
            device_id: "yoga-1".into(),
            name: "YOGA".into(),
            apps: vec!["DECKS".into()],
            addr: "192.168.1.42".into(),
            sync_port: DEFAULT_TRANSFER_PORT,
            protocol_version: combine_sync::PROTOCOL_VERSION,
            track_count: 10,
            last_seen_ms: now_ms(),
            online: true,
            trusted: false,
            pairing_code: Some("000000".into()),
        };
        let derived = derive_pairing_code("mini-1", "yoga-1");
        assert_eq!(pairing_code_for_peer("mini-1", &peer), derived);
        peer.pairing_code = None;
        assert_eq!(pairing_code_for_peer("mini-1", &peer), derived);
        peer.pairing_code = Some("889900".into());
        assert_eq!(pairing_code_for_peer("mini-1", &peer), "889900");
    }

    #[test]
    fn parse_peers_json_reads_combine_link_peer_list() {
        let json = r#"[
            {"device_id":"yoga-1","name":"YOGA","apps":["DECKS","Combine Link"],"addr":"192.168.1.42","sync_port":47422,"protocol_version":1,"track_count":1420,"last_seen_ms":1700000000000,"online":true,"trusted":true,"pairing_code":"424242"},
            {"device_id":"mac-2","name":"Studio","apps":["Crate"],"addr":"192.168.1.88","sync_port":47422,"protocol_version":1,"track_count":0,"last_seen_ms":1700000000001,"online":true,"trusted":false,"pairing_code":null}
        ]"#;
        let peers = parse_peers_json(json);
        assert_eq!(peers.len(), 2);
        assert_eq!(peers[0].device_id, "yoga-1");
        assert_eq!(peers[0].apps, vec!["DECKS", "Combine Link"]);
        assert_eq!(peers[0].track_count, 1420);
        assert!(peers[0].trusted);
        assert_eq!(peers[0].pairing_code.as_deref(), Some("424242"));
        assert_eq!(peers[1].device_id, "mac-2");
        assert!(!peers[1].trusted);
        assert_eq!(peers[1].pairing_code, None);
    }

    #[test]
    fn build_lan_manifest_and_files_streams_real_files_cues_grids_playlists_and_gigs_over_lan() {
        use combine_library::api::{ImportCue, ImportGrid, ImportRecord, PlaylistKind};
        use combine_library::Role;
        use combine_sync::{SyncServerConfig, SyncServerHandle};
        use std::sync::mpsc::channel;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("crate-lan-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src_dir = dir.join("music");
        let lib_dir = dir.join("lib");
        let dest_dir = dir.join("dest");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&lib_dir).unwrap();
        std::fs::create_dir_all(&dest_dir).unwrap();

        let track1 = src_dir.join("warmup.wav");
        let track2 = src_dir.join("peak.wav");
        let track3 = src_dir.join("closing.wav");
        std::fs::write(&track1, b"RIFF-WARMUP-AUDIO-DATA").unwrap();
        std::fs::write(&track2, b"RIFF-PEAK-AUDIO-DATA-128").unwrap();
        std::fs::write(&track3, b"RIFF-CLOSING-AUDIO-DATA").unwrap();

        let uid1 = [0x11u8; 16];
        let uid2 = [0x22u8; 16];
        let uid3 = [0x33u8; 16];

        let mut lib = crate::library::Library::open(&lib_dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "LAN test", "test").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![
                    ImportRecord {
                        uid: Some(uid1),
                        title: "Warmup Groove".into(),
                        artist: "DJ A".into(),
                        bpm: Some(118.0),
                        key: "8A".into(),
                        path: track1.to_string_lossy().to_string(),
                        cues: vec![ImportCue {
                            kind: "cue".into(),
                            slot: Some(1),
                            name: "Intro".into(),
                            pos_ms: 1200.0,
                            len_ms: None,
                        }],
                        grid: Some(ImportGrid {
                            kind: "constant".into(),
                            bpm: 118.0,
                            offset_ms: 42.0,
                            locked: true,
                            anchors: Vec::new(),
                        }),
                        ..Default::default()
                    },
                    ImportRecord {
                        uid: Some(uid2),
                        title: "Peak Anthem".into(),
                        artist: "DJ B".into(),
                        bpm: Some(128.0),
                        key: "9A".into(),
                        path: track2.to_string_lossy().to_string(),
                        cues: vec![ImportCue {
                            kind: "loop".into(),
                            slot: Some(2),
                            name: "Build".into(),
                            pos_ms: 8000.0,
                            len_ms: Some(4000.0),
                        }],
                        grid: Some(ImportGrid {
                            kind: "constant".into(),
                            bpm: 128.0,
                            offset_ms: 10.0,
                            locked: true,
                            anchors: Vec::new(),
                        }),
                        ..Default::default()
                    },
                    ImportRecord {
                        uid: Some(uid3),
                        title: "Closing Sun".into(),
                        artist: "DJ C".into(),
                        bpm: Some(114.0),
                        key: "7A".into(),
                        path: track3.to_string_lossy().to_string(),
                        ..Default::default()
                    },
                ],
            )
            .unwrap();
        let reg_pl = lib
            .handle
            .create_playlist_in_run(Role::Prep, Some(run), None, "Warmup Set", PlaylistKind::List, None)
            .unwrap();
        lib.handle
            .add_playlist_items_in_run(Role::Prep, Some(run), reg_pl, vec![uid1])
            .unwrap();
        let smart_pl = lib
            .handle
            .create_playlist_in_run(Role::Prep, Some(run), None, "Peak 125+", PlaylistKind::Smart, Some("bpm:>=125"))
            .unwrap();
        lib.handle.finish_import(Role::Prep, run, "{}").unwrap();

        let db_path = lib_dir.join(crate::library::DB_NAME);
        let gig_rows = vec![
            GigRow {
                id: -1,
                name: "Chosen songs".into(),
                title: "Chosen songs (1)".into(),
                lists: vec![ListRow {
                    id: -1,
                    name: "Chosen songs".into(),
                    uids: vec![uid3],
                    ..Default::default()
                }],
            },
            GigRow {
                id: 5,
                name: "Club Saturday".into(),
                title: "Club Saturday, 6 Dec".into(),
                lists: vec![ListRow {
                    id: 50,
                    name: "Main Room".into(),
                    uids: vec![uid1, uid2],
                    ..Default::default()
                }],
            },
        ];
        let gig_meta = vec![crate::gigs::Gig {
            id: 5,
            name: "Club Saturday".into(),
            date: Some("2026-12-06".into()),
            venue: "Sub Club".into(),
            template: None,
            slots: Vec::new(),
            shadow_of: None,
        }];
        let smart_sel = vec![SmartPlaylistSelection {
            id: smart_pl,
            name: "Peak 125+".into(),
            rule: "bpm:>=125".into(),
        }];

        // 1. WholeLibrary
        let mut w_all = What::default();
        w_all.set_whole_library(true);
        let (m_all, f_all) = build_lan_manifest_and_files(
            &db_path, "mini", "Mini PC", &w_all, &gig_rows, &gig_meta, &smart_sel, Some(&lib.handle),
        )
        .unwrap();
        assert_eq!(m_all.scope, SyncScope::WholeLibrary);
        assert_eq!(m_all.tracks.len(), 3);
        assert_eq!(f_all.len(), 3);
        let t1 = m_all.tracks.iter().find(|t| t.uid_hex == uid_hex(&uid1)).unwrap();
        assert_eq!(t1.cues.len(), 1);
        assert_eq!(t1.grid.as_ref().map(|g| g.bpm), Some(118.0));

        // 2. Gig + cues/grids + source files
        let mut w_gig = What::default();
        w_gig.gig_lists.insert(50);
        let (m_gig, f_gig) = build_lan_manifest_and_files(
            &db_path, "mini", "Mini PC", &w_gig, &gig_rows, &gig_meta, &smart_sel, Some(&lib.handle),
        )
        .unwrap();
        assert_eq!(m_gig.scope, SyncScope::Gig);
        assert_eq!(m_gig.gigs.len(), 1);
        assert_eq!(m_gig.gigs[0].name, "Club Saturday");
        assert_eq!(m_gig.tracks.len(), 2);
        assert_eq!(f_gig.len(), 2);

        // 3. Mixed regular playlist + smart playlist + chosen tracks
        let mut w_mix = What::default();
        w_mix.playlists.insert(reg_pl);
        w_mix.playlists.insert(smart_pl);
        w_mix.gig_lists.insert(-1);
        let (m_mix, f_mix) = build_lan_manifest_and_files(
            &db_path, "mini", "Mini PC", &w_mix, &gig_rows, &gig_meta, &smart_sel, Some(&lib.handle),
        )
        .unwrap();
        assert_eq!(m_mix.tracks.len(), 3);
        assert_eq!(f_mix.len(), 3);
        assert!(m_mix.playlists.iter().any(|p| p.name == "Warmup Set"));
        assert!(m_mix.playlists.iter().any(|p| p.name == "Peak 125+" && p.track_uids == vec![uid_hex(&uid2)]));

        // 4. Tracks only (chosen songs) + real LAN transfer over localhost SyncServerHandle
        let mut w_tr = What::default();
        w_tr.gig_lists.insert(-1);
        let (m_tr, f_tr) = build_lan_manifest_and_files(
            &db_path, "mini", "Mini PC", &w_tr, &gig_rows, &gig_meta, &smart_sel, Some(&lib.handle),
        )
        .unwrap();
        assert_eq!(m_tr.scope, SyncScope::Tracks);
        assert_eq!(m_tr.tracks.len(), 1);
        assert_eq!(f_tr.len(), 1);
        assert_eq!(m_tr.tracks[0].uid_hex, uid_hex(&uid3));

        let (prompt_tx, prompt_rx) = channel();
        let server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: dest_dir.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(10),
            },
            prompt_tx,
            None,
        )
        .unwrap();
        let srv_addr = server.local_addr();
        let dest_for_accept = dest_dir.clone();
        let accept_thread = std::thread::spawn(move || {
            let req = prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(req.pairing_code.as_deref(), Some("424242"));
            assert_eq!(req.manifest.gigs.len(), 1);
            req.accept(dest_for_accept, true);
        });

        let mut phases = Vec::new();
        let done = send_manifest_and_files(srv_addr, &m_gig, &f_gig, Some("424242"), &mut |ph| {
            phases.push(ph);
        })
        .unwrap();
        accept_thread.join().unwrap();
        assert_eq!(done.files_written, 2);
        assert_eq!(std::fs::read(dest_dir.join("warmup.wav")).unwrap(), b"RIFF-WARMUP-AUDIO-DATA");
        assert_eq!(std::fs::read(dest_dir.join("peak.wav")).unwrap(), b"RIFF-PEAK-AUDIO-DATA-128");
        assert!(phases.iter().any(|p| matches!(p, TransferPhase::WaitingForAcceptance)));
        assert!(phases.iter().any(|p| matches!(p, TransferPhase::Completed { .. })));

        drop(server);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_state_persists_where_kind_peer_id_and_manual_addr() {
        let d = std::env::temp_dir().join(format!("crate-export-lan-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();

        let mut s = ExportState::load(&d);
        s.format = 2;
        s.folder = Some(PathBuf::from("D:/Out"));
        s.loc = Where::LanDevice;
        s.loc_explicit = true;
        s.lan.add_manual_peer("192.168.1.42:47422").unwrap();
        s.save();

        let loaded = ExportState::load(&d);
        assert_eq!(loaded.format, 2);
        assert_eq!(loaded.folder, Some(PathBuf::from("D:/Out")));
        assert_eq!(loaded.loc, Where::LanDevice);
        assert_eq!(loaded.lan.selected_id.as_deref(), Some("manual-192.168.1.42-47422"));
        assert_eq!(loaded.lan.manual_addr, "192.168.1.42:47422");
        assert_eq!(loaded.lan.selected_peer().map(|p| p.addr.as_str()), Some("192.168.1.42"));

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lan_location_note_surfaces_discovery_error_when_no_peers_exist() {
        assert_eq!(lan_location_note(0, None), "Scanning LAN for Combine Link devices");
        assert_eq!(lan_location_note(0, Some("   ")), "Scanning LAN for Combine Link devices");
        assert_eq!(
            lan_location_note(0, Some("LAN beacon listener unavailable (bind failed)")),
            "LAN beacon listener unavailable (bind failed)"
        );
        assert_eq!(lan_location_note(1, Some("ignored")), "1 device online");
        assert_eq!(lan_location_note(2, None), "2 devices online");
    }

    #[test]
    fn lan_sync_loopback_mode_binds_loopback_only_without_wildcard_sockets() {
        let mut lan = LanSyncState::default();
        lan.ensure_started(true);
        let handle = lan.discovery.as_ref().expect("loopback discovery should start");
        assert!(handle.local_addr().ip().is_loopback());
        assert!(handle.mdns_local_addr().is_some_and(|a| a.ip().is_loopback()));
        assert_eq!(lan.discovery_note, None);
    }
}
