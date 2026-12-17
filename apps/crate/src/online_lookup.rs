//! Unified online metadata & album-art lookup (MusicBrainz + Cover Art Archive + Discogs + Beatport + iTunes),
//! supporting both single-track Editor lookups and rate-limited (1 req/s) background Library batch hunts.
//! All apply paths write non-destructively to Crate's SQLite library (`edits`, `grid`) and `art-cache` (`extras`);
//! live audio files are never mutated here.

use combine_library::api::{Field as F, FieldEdit, FieldValue, ImportGrid, Row};
use combine_library::{LibraryHandle, Role};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::table::Column as C;

const USER_AGENT: &str = "CombineCrate/0.4.24 (+https://combine.audio)";

static ACTIVE_DISCOGS_TOKEN: Mutex<Option<String>> = Mutex::new(None);

/// Updates the in-process cached Discogs personal token (loaded from `prefs.txt` or UI).
pub fn set_active_discogs_token(token: Option<&str>) {
    let clean = token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Ok(mut g) = ACTIVE_DISCOGS_TOKEN.lock() {
        *g = clean;
    }
}

/// Reads an optional Discogs personal token from `prefs.txt` inside `lib_dir`.
pub fn load_discogs_token_from_prefs(lib_dir: &Path) -> Option<String> {
    let p = crate::prefs_store::Prefs::load(lib_dir);
    let tok = p.get("discogs_token", "").trim();
    if tok.is_empty() {
        None
    } else {
        Some(tok.to_string())
    }
}

/// Persists an optional Discogs personal token to `prefs.txt` (never touching audio files) and refreshes the active cache.
pub fn save_discogs_token_to_prefs(lib_dir: &Path, token: &str) {
    let trimmed = token.trim();
    let mut p = crate::prefs_store::Prefs::load(lib_dir);
    p.set("discogs_token", trimmed);
    set_active_discogs_token((!trimmed.is_empty()).then_some(trimmed));
}

/// Resolves the Discogs personal token in priority order:
/// explicit argument -> `CRATE_DISCOGS_TOKEN` env var -> `prefs.txt` (`discogs_token`) -> active in-process cache.
pub fn configured_discogs_token(explicit: Option<&str>, lib_dir: Option<&Path>) -> Option<String> {
    if let Some(t) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(t.to_string());
    }
    if let Ok(env_tok) = std::env::var("CRATE_DISCOGS_TOKEN") {
        let t = env_tok.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(dir) = lib_dir {
        if let Some(t) = load_discogs_token_from_prefs(dir) {
            return Some(t);
        }
    }
    ACTIVE_DISCOGS_TOKEN
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|s| !s.trim().is_empty())
}

/// Query inputs extracted from a library track row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnlineTrackQuery {
    pub uid: [u8; 16],
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file_stem: String,
}

impl OnlineTrackQuery {
    /// Builds a query from a library `Row` without touching any audio file on disk.
    pub fn from_row(r: &Row) -> Self {
        let clean = |s: &str| s.replace('"', " ").trim().to_string();
        let file_stem = r
            .path
            .as_deref()
            .and_then(|p| Path::new(p).file_stem())
            .and_then(|s| s.to_str())
            .map(clean)
            .unwrap_or_default();
        Self {
            uid: r.uid,
            title: r.title.as_deref().map(clean).unwrap_or_default(),
            artist: r.artist.as_deref().map(clean).unwrap_or_default(),
            album: r.album.as_deref().map(clean).unwrap_or_default(),
            file_stem,
        }
    }

    /// MusicBrainz Lucene recording query string, or `None` when no searchable text exists.
    pub fn build_mb_query(&self) -> Option<String> {
        if !self.title.is_empty() && !self.artist.is_empty() {
            Some(format!("recording:\"{}\" AND artist:\"{}\"", self.title, self.artist))
        } else if !self.title.is_empty() {
            Some(format!("recording:\"{}\"", self.title))
        } else if !self.file_stem.is_empty() {
            Some(self.file_stem.clone())
        } else {
            None
        }
    }

    /// Plain-text search term suitable for Beatport, Discogs, and iTunes Search API.
    pub fn build_search_query(&self) -> Option<String> {
        if !self.title.is_empty() && !self.artist.is_empty() {
            Some(format!("{} {}", self.artist, self.title))
        } else if !self.title.is_empty() {
            Some(self.title.clone())
        } else if !self.file_stem.is_empty() {
            Some(self.file_stem.clone())
        } else {
            None
        }
    }

    /// Plain-text search term suitable for the iTunes Search API fallback.
    pub fn build_itunes_query(&self) -> Option<String> {
        self.build_search_query()
    }
}

/// One candidate returned by an online metadata/art lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineLookupMatch {
    pub source: String,
    pub score: u32,
    pub fields: BTreeMap<String, String>,
    pub cover_url: Option<String>,
    pub cover_bytes: Option<Vec<u8>>,
}

/// Snapshot of a track's existing metadata in Crate before applying online suggestions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExistingTrackFields {
    pub values: BTreeMap<String, String>,
    pub has_art: bool,
}

impl ExistingTrackFields {
    pub fn from_row(r: &Row, extra: Option<&crate::edits::Extra>, ext_local: &BTreeMap<String, String>) -> Self {
        let mut values = BTreeMap::new();
        let mut insert_if = |k: &str, v: Option<&str>| {
            if let Some(s) = v.map(str::trim).filter(|s| !s.is_empty()) {
                values.insert(k.to_string(), s.to_string());
            }
        };
        insert_if("Title", r.title.as_deref());
        insert_if("Artist", r.artist.as_deref());
        insert_if("Album", r.album.as_deref());
        insert_if("Genre", r.genre.as_deref());
        insert_if("Comment", r.comment.as_deref());
        if let Some(y) = r.year {
            let ys = y.to_string();
            insert_if("Release", Some(&ys));
        }
        insert_if("Key", r.key.as_deref());
        if let Some(bpm) = r.bpm.filter(|b| *b > 0.0) {
            let bs = format!("{bpm:.2}");
            insert_if("BPM", Some(&bs));
        }
        if let Some(ex) = extra {
            insert_if("Remixer", Some(&ex.remixer));
            insert_if("Mix", Some(&ex.mix));
            insert_if("Label", Some(&ex.label));
            insert_if("Catalog no.", Some(&ex.catalog_no));
            insert_if("Producer", Some(&ex.producer));
            insert_if("Track no.", Some(&ex.track_no));
            insert_if("Comment 2", Some(&ex.comment2));
        }
        for (ek, label) in [
            ("composer", "Composer"),
            ("colour", "Colour"),
            ("grouping", "Grouping"),
            ("tags", "Tags"),
        ] {
            insert_if(label, ext_local.get(ek).map(String::as_str));
        }
        let has_art = ext_local
            .get("image")
            .is_some_and(|p| !p.trim().is_empty() && Path::new(p).is_file());
        Self { values, has_art }
    }

    pub fn get(&self, field: &str) -> &str {
        self.values.get(field).map(String::as_str).unwrap_or("")
    }
}

/// Returns `true` when a library row is missing core metadata or cached cover art and is eligible for "Hunt All Unmatched".
pub fn needs_metadata_hunt(r: &Row, has_art: bool) -> bool {
    let blank = |v: Option<&str>| v.map(str::trim).is_none_or(str::is_empty);
    blank(r.album.as_deref()) || blank(r.genre.as_deref()) || r.year.is_none() || !has_art
}

pub fn mb_url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Parses an iTunes Search API JSON response into `OnlineLookupMatch` candidates.
pub fn parse_itunes_response(body: &str) -> Result<Vec<OnlineLookupMatch>, String> {
    let root = MbJson::parse(body).map_err(|e| format!("Invalid JSON from iTunes: {e}"))?;
    let recs = root
        .as_obj()
        .and_then(|o| o.get("results"))
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Unexpected iTunes response format.".to_string())?;
    let mut out = Vec::new();
    for rec in recs.iter().take(3) {
        let Some(obj) = rec.as_obj() else { continue };
        let mut fields = BTreeMap::new();
        if let Some(t) = obj.get("trackName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Title".to_string(), t.to_string());
        }
        if let Some(a) = obj.get("artistName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Artist".to_string(), a.to_string());
        }
        if let Some(al) = obj.get("collectionName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Album".to_string(), al.to_string());
        }
        if let Some(g) = obj.get("primaryGenreName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Genre".to_string(), g.to_string());
        }
        if let Some(d) = obj.get("releaseDate").and_then(|v| v.as_str()).filter(|s| s.len() >= 10) {
            fields.insert("Release".to_string(), d[..10].to_string());
        }
        if let Some(tn) = obj.get("trackNumber").and_then(|v| v.as_f64()).map(|n| n as u64).filter(|n| *n > 0) {
            let tc = obj.get("trackCount").and_then(|v| v.as_f64()).map(|n| n as u64).filter(|n| *n > 0);
            let trk = match tc {
                Some(total) => format!("{tn} / {total}"),
                None => tn.to_string(),
            };
            fields.insert("Track no.".to_string(), trk);
        }
        let cover_url = obj
            .get("artworkUrl100")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|u| u.replace("100x100bb", "600x600bb"));
        if !fields.is_empty() {
            out.push(OnlineLookupMatch {
                source: "iTunes".to_string(),
                score: 85,
                fields,
                cover_url,
                cover_bytes: None,
            });
        }
    }
    Ok(out)
}

fn extract_mix_from_title(title: &str) -> Option<String> {
    let i = title.rfind('(')?;
    let j = title[i..].find(')')?;
    let inner = title[i + 1..i + j].trim();
    let lower = inner.to_lowercase();
    if !inner.is_empty() && (lower.contains("mix") || lower.contains("remix") || lower.contains("edit")) {
        Some(inner.to_string())
    } else {
        None
    }
}

fn norm_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn norm_text(s: &str) -> String {
    norm_tokens(s).join(" ")
}

fn text_similarity(hint: &str, candidate: &str) -> f32 {
    let h = norm_text(hint);
    let c = norm_text(candidate);
    if h.is_empty() || c.is_empty() {
        return 0.0;
    }
    if h == c {
        return 1.0;
    }
    if c.contains(&h) || h.contains(&c) {
        let min_len = h.len().min(c.len()) as f32;
        let max_len = h.len().max(c.len()) as f32;
        return (0.78 + 0.20 * (min_len / max_len)).min(0.98);
    }
    let ht: BTreeSet<String> = norm_tokens(&h).into_iter().collect();
    let ct: BTreeSet<String> = norm_tokens(&c).into_iter().collect();
    if ht.is_empty() || ct.is_empty() {
        return 0.0;
    }
    let inter = ht.intersection(&ct).count() as f32;
    let union = ht.union(&ct).count() as f32;
    (inter / union).clamp(0.0, 0.95)
}

fn score_against_hints(
    artist_hint: &str,
    title_hint: &str,
    found_artist: &str,
    found_title: &str,
    rank_idx: usize,
) -> u32 {
    let has_a = !norm_text(artist_hint).is_empty();
    let has_t = !norm_text(title_hint).is_empty();
    let penalty = (rank_idx as u32).saturating_mul(3);
    if !has_a && !has_t {
        return 84u32.saturating_sub(penalty).max(50);
    }
    let sim = match (has_a, has_t) {
        (true, true) => 0.45 * text_similarity(artist_hint, found_artist) + 0.55 * text_similarity(title_hint, found_title),
        (true, false) => text_similarity(artist_hint, found_artist),
        (false, true) => text_similarity(title_hint, found_title),
        (false, false) => 0.5,
    };
    let raw = (42.0 + sim * 56.0).round() as u32;
    raw.saturating_sub(penalty).clamp(35, 98)
}

fn clean_discogs_artist(raw: &str) -> String {
    let s = raw.trim();
    if let Some(open) = s.rfind(" (") {
        if let Some(rest) = s[open + 2..].strip_suffix(')') {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return s[..open].trim().to_string();
            }
        }
    }
    s.to_string()
}

fn first_str_or_array_item(val: Option<&MbJson>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(s.to_string());
    }
    if let Some(arr) = v.as_arr() {
        for item in arr {
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// Parses a Discogs `/database/search` JSON response into `OnlineLookupMatch` candidates.
pub fn parse_discogs_response(json_str: &str, artist_hint: &str, title_hint: &str) -> Vec<OnlineLookupMatch> {
    let Ok(root) = MbJson::parse(json_str) else {
        return Vec::new();
    };
    let Some(recs) = root.as_obj().and_then(|o| o.get("results")).and_then(|v| v.as_arr()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, rec) in recs.iter().take(5).enumerate() {
        let Some(obj) = rec.as_obj() else { continue };
        let mut fields = BTreeMap::new();
        let mut parsed_artist = String::new();
        let mut parsed_title = String::new();

        if let Some(raw_title) = obj.get("title").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((a, t)) = raw_title.split_once(" - ") {
                parsed_artist = clean_discogs_artist(a);
                parsed_title = t.trim().to_string();
            } else {
                parsed_title = raw_title.to_string();
            }
            if !parsed_artist.is_empty() {
                fields.insert("Artist".to_string(), parsed_artist.clone());
            }
            if !parsed_title.is_empty() {
                fields.insert("Title".to_string(), parsed_title.clone());
                if let Some(mix) = extract_mix_from_title(&parsed_title) {
                    fields.insert("Mix".to_string(), mix);
                }
            }
        }

        if let Some(yv) = obj.get("year") {
            let year_str = yv
                .as_str()
                .map(str::trim)
                .map(str::to_string)
                .or_else(|| yv.as_f64().filter(|n| *n > 0.0).map(|n| format!("{}", n as u64)));
            if let Some(ys) = year_str.filter(|s| !s.is_empty() && s != "0") {
                fields.insert("Release".to_string(), ys);
            }
        }
        if let Some(lbl) = first_str_or_array_item(obj.get("label")) {
            fields.insert("Label".to_string(), lbl);
        }
        if let Some(cat) = obj
            .get("catno")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        {
            fields.insert("Catalog no.".to_string(), cat.to_string());
        }
        if let Some(genre) = first_str_or_array_item(obj.get("style")).or_else(|| first_str_or_array_item(obj.get("genre"))) {
            fields.insert("Genre".to_string(), genre);
        }

        let cover_url = obj
            .get("cover_image")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains("spacer.gif"))
            .or_else(|| {
                obj.get("thumb")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains("spacer.gif"))
            })
            .map(str::to_string);

        if fields.is_empty() {
            continue;
        }
        let score = score_against_hints(artist_hint, title_hint, &parsed_artist, &parsed_title, idx);
        out.push(OnlineLookupMatch {
            source: "Discogs".to_string(),
            score,
            fields,
            cover_url,
            cover_bytes: None,
        });
    }
    out
}

/// Queries Discogs `/database/search` using `ureq`, attaching `Authorization: Discogs token=...` if configured.
/// Gracefully returns an empty `Vec` when offline or on HTTP/network errors.
pub fn query_discogs_blocking(query: &OnlineTrackQuery, token: Option<&str>) -> Vec<OnlineLookupMatch> {
    let Some(q) = query.build_search_query() else {
        return Vec::new();
    };
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let url = format!("https://api.discogs.com/database/search?q={}&per_page=5", mb_url_encode(&q));
    let mut req = agent
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json");
    if let Some(tok) = configured_discogs_token(token, None) {
        req = req.set("Authorization", &format!("Discogs token={tok}"));
    }
    let Ok(resp) = req.call() else {
        return Vec::new();
    };
    let Ok(body) = resp.into_string() else {
        return Vec::new();
    };
    parse_discogs_response(&body, &query.artist, &query.title)
}

fn extract_beatport_json_payload(input: &str) -> Option<MbJson> {
    let trimmed = input.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(v) = MbJson::parse(trimmed) {
            return Some(v);
        }
    }
    if let Some(marker) = input.find("__NEXT_DATA__") {
        let after_marker = &input[marker..];
        if let Some(gt) = after_marker.find('>') {
            let json_start = &after_marker[gt + 1..];
            if let Some(end) = json_start.find("</script>") {
                let raw_json = json_start[..end].trim();
                if let Ok(v) = MbJson::parse(raw_json) {
                    return Some(v);
                }
            }
        }
    }
    let mut rest = input;
    while let Some(pos) = rest.find("<script") {
        let after = &rest[pos..];
        let Some(gt) = after.find('>') else { break };
        let header = &after[..gt];
        let body = &after[gt + 1..];
        let Some(end) = body.find("</script>") else { break };
        if header.contains("application/json") {
            let candidate = body[..end].trim();
            if let Ok(v) = MbJson::parse(candidate) {
                return Some(v);
            }
        }
        rest = &body[end + "</script>".len()..];
    }
    None
}

fn is_beatport_track_obj(obj: &HashMap<String, MbJson>) -> bool {
    let has_name = obj.get("name").and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty());
    has_name
        && (obj.contains_key("artists")
            || obj.contains_key("bpm")
            || obj.contains_key("mix_name")
            || obj.contains_key("key")
            || obj.contains_key("publish_date")
            || obj.contains_key("catalog_number"))
}

fn collect_beatport_tracks<'a>(val: &'a MbJson, out: &mut Vec<&'a HashMap<String, MbJson>>) {
    match val {
        MbJson::Arr(arr) => {
            for item in arr {
                collect_beatport_tracks(item, out);
            }
        }
        MbJson::Obj(obj) => {
            if is_beatport_track_obj(obj) {
                out.push(obj);
                return;
            }
            for key in ["tracks", "results", "data"] {
                if let Some(child) = obj.get(key) {
                    collect_beatport_tracks(child, out);
                }
            }
            for (k, child) in obj {
                if !matches!(k.as_str(), "tracks" | "results" | "data") {
                    collect_beatport_tracks(child, out);
                }
            }
        }
        _ => {}
    }
}

fn format_beatport_bpm(v: &MbJson) -> Option<String> {
    let bpm = v
        .as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))?;
    if !(20.0..=400.0).contains(&bpm) {
        return None;
    }
    if (bpm - bpm.round()).abs() < 0.005 {
        Some(format!("{}", bpm.round() as u32))
    } else {
        let s = format!("{bpm:.2}");
        Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
    }
}

fn format_beatport_key(v: &MbJson) -> Option<String> {
    if let Some(ko) = v.as_obj() {
        if let (Some(num), Some(letter)) = (
            ko.get("camelot_number").and_then(|n| n.as_f64()).map(|n| n as u8),
            ko.get("camelot_letter").and_then(|l| l.as_str()).map(str::trim),
        ) {
            if (1..=12).contains(&num) && !letter.is_empty() {
                return Some(format!("{num}{}", letter.to_ascii_uppercase()));
            }
        }
        if let Some(raw) = ko.get("name").and_then(|n| n.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(if crate::keys::parse(raw).is_some() {
                crate::keys::format(raw, crate::keys::Notation::Camelot)
            } else {
                raw.to_string()
            });
        }
    } else if let Some(raw) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(if crate::keys::parse(raw).is_some() {
            crate::keys::format(raw, crate::keys::Notation::Camelot)
        } else {
            raw.to_string()
        });
    }
    None
}

fn extract_beatport_image_uri(obj: &HashMap<String, MbJson>) -> Option<String> {
    let pick_from_img = |img_val: Option<&MbJson>| -> Option<String> {
        let io = img_val?.as_obj()?;
        let raw = io
            .get("uri")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains("{w}"))
            .or_else(|| {
                io.get("dynamic_uri")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })?;
        Some(raw.replace("{w}x{h}", "500x500").replace("{w}", "500").replace("{h}", "500"))
    };
    pick_from_img(obj.get("image"))
        .or_else(|| pick_from_img(obj.get("release").and_then(|r| r.as_obj()).and_then(|ro| ro.get("image"))))
}

/// Parses a Beatport HTML (`__NEXT_DATA__`) or JSON catalog search payload into `OnlineLookupMatch` candidates.
pub fn parse_beatport_response(html_or_json: &str) -> Vec<OnlineLookupMatch> {
    let Some(root) = extract_beatport_json_payload(html_or_json) else {
        return Vec::new();
    };
    let mut track_objs = Vec::new();
    collect_beatport_tracks(&root, &mut track_objs);

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for obj in track_objs {
        let Some(title) = obj.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let mut fields = BTreeMap::new();
        fields.insert("Title".to_string(), title.to_string());

        let mix = obj
            .get("mix_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(m) = mix {
            fields.insert("Mix".to_string(), m.to_string());
        } else if let Some(m) = extract_mix_from_title(title) {
            fields.insert("Mix".to_string(), m);
        }

        let mut artists = Vec::new();
        if let Some(arr) = obj.get("artists").and_then(|v| v.as_arr()) {
            for a in arr {
                let name = a
                    .as_obj()
                    .and_then(|ao| ao.get("name"))
                    .and_then(|v| v.as_str())
                    .or_else(|| a.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let Some(n) = name {
                    artists.push(n.to_string());
                }
            }
        }
        let artist_joined = artists.join(", ");
        if !artist_joined.is_empty() {
            fields.insert("Artist".to_string(), artist_joined.clone());
        }

        let rel_obj = obj.get("release").and_then(|v| v.as_obj());
        if let Some(album) = rel_obj
            .and_then(|ro| ro.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            fields.insert("Album".to_string(), album.to_string());
        }

        let label = rel_obj
            .and_then(|ro| ro.get("label"))
            .and_then(|v| v.as_obj())
            .and_then(|lo| lo.get("name"))
            .and_then(|v| v.as_str())
            .or_else(|| {
                obj.get("label")
                    .and_then(|v| v.as_obj())
                    .and_then(|lo| lo.get("name"))
                    .and_then(|v| v.as_str())
            })
            .or_else(|| obj.get("label").and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(l) = label {
            fields.insert("Label".to_string(), l.to_string());
        }

        let catno = obj
            .get("catalog_number")
            .and_then(|v| v.as_str())
            .or_else(|| rel_obj.and_then(|ro| ro.get("catalog_number")).and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(c) = catno {
            fields.insert("Catalog no.".to_string(), c.to_string());
        }

        let genre = obj
            .get("genre")
            .and_then(|v| v.as_obj())
            .and_then(|go| go.get("name"))
            .and_then(|v| v.as_str())
            .or_else(|| obj.get("genre").and_then(|v| v.as_str()))
            .or_else(|| {
                obj.get("sub_genre")
                    .and_then(|v| v.as_obj())
                    .and_then(|go| go.get("name"))
                    .and_then(|v| v.as_str())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(g) = genre {
            fields.insert("Genre".to_string(), g.to_string());
        }

        if let Some(bpm_str) = obj.get("bpm").and_then(format_beatport_bpm) {
            fields.insert("BPM".to_string(), bpm_str);
        }
        if let Some(key_str) = obj.get("key").and_then(format_beatport_key) {
            fields.insert("Key".to_string(), key_str);
        }

        let pub_date = obj
            .get("publish_date")
            .or_else(|| obj.get("new_release_date"))
            .or_else(|| obj.get("release_date"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(d) = pub_date {
            let trimmed_date = if d.len() >= 10 { &d[..10] } else { d };
            fields.insert("Release".to_string(), trimmed_date.to_string());
        }

        let dedup_key = (
            title.to_lowercase(),
            mix.unwrap_or("").to_lowercase(),
            artist_joined.to_lowercase(),
        );
        if !seen.insert(dedup_key) {
            continue;
        }

        let cover_url = extract_beatport_image_uri(obj);
        let rank = out.len() as u32;
        out.push(OnlineLookupMatch {
            source: "Beatport".to_string(),
            score: 92u32.saturating_sub(rank * 3).max(76),
            fields,
            cover_url,
            cover_bytes: None,
        });
        if out.len() >= 5 {
            break;
        }
    }
    out
}

/// Queries Beatport's public search page (`https://www.beatport.com/search?q=...`) via `ureq`.
/// Gracefully returns an empty `Vec` when offline or blocked.
pub fn query_beatport_blocking(query: &OnlineTrackQuery) -> Vec<OnlineLookupMatch> {
    let Some(q) = query.build_search_query() else {
        return Vec::new();
    };
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let url = format!("https://www.beatport.com/search?q={}", mb_url_encode(&q));
    let Ok(resp) = agent
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "text/html,application/xhtml+xml,application/json")
        .call()
    else {
        return Vec::new();
    };
    let Ok(body) = resp.into_string() else {
        return Vec::new();
    };
    parse_beatport_response(&body)
}

fn source_priority(source: &str) -> u8 {
    match source {
        "Beatport" => 4,
        "Discogs" => 3,
        "MusicBrainz" => 2,
        "iTunes" => 1,
        _ => 0,
    }
}

fn compatible_track_match(a: &OnlineLookupMatch, b: &OnlineLookupMatch) -> bool {
    let ta = a.fields.get("Title").map(String::as_str).unwrap_or("");
    let tb = b.fields.get("Title").map(String::as_str).unwrap_or("");
    let aa = a.fields.get("Artist").map(String::as_str).unwrap_or("");
    let ab = b.fields.get("Artist").map(String::as_str).unwrap_or("");
    let title_ok = ta.is_empty() || tb.is_empty() || text_similarity(ta, tb) >= 0.55;
    let artist_ok = aa.is_empty() || ab.is_empty() || text_similarity(aa, ab) >= 0.50;
    title_ok && artist_ok
}

/// Ranks, deduplicates, and merges multi-source lookup candidates (MusicBrainz, iTunes, Discogs, Beatport).
/// Higher-scored fields win on conflicts; missing fields (`Label`, `Catalog no.`, `BPM`, `Key`, `Genre`, `Mix`,
/// `Release`, `Album`, `Track no.`, and `Cover art`) on the top match are enriched from compatible donors.
pub fn merge_source_matches(query: &OnlineTrackQuery, candidates: Vec<OnlineLookupMatch>) -> Vec<OnlineLookupMatch> {
    let mut scored: Vec<OnlineLookupMatch> = candidates
        .into_iter()
        .filter(|c| !c.fields.is_empty())
        .map(|mut c| {
            let has_a = !norm_text(&query.artist).is_empty();
            let has_t = !norm_text(&query.title).is_empty();
            if has_a || has_t {
                let fa = c.fields.get("Artist").map(String::as_str).unwrap_or("");
                let ft = c.fields.get("Title").map(String::as_str).unwrap_or("");
                let a_sim = if has_a && !fa.is_empty() { text_similarity(&query.artist, fa) } else { 1.0 };
                let t_sim = if has_t && !ft.is_empty() { text_similarity(&query.title, ft) } else { 1.0 };
                let min_sim = a_sim.min(t_sim);
                if min_sim < 0.45 {
                    let hint_s = score_against_hints(&query.artist, &query.title, fa, ft, 0);
                    c.score = ((c.score as f32 * 0.4) + (hint_s as f32 * 0.6)).round().clamp(15.0, 99.0) as u32;
                }
            }
            c
        })
        .collect();

    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.fields.len().cmp(&a.fields.len()))
            .then_with(|| source_priority(&b.source).cmp(&source_priority(&a.source)))
    });

    let mut deduped: Vec<OnlineLookupMatch> = Vec::new();
    let mut seen_source_keys = BTreeSet::new();
    for c in scored {
        let key = (
            c.source.to_lowercase(),
            norm_text(c.fields.get("Artist").map(String::as_str).unwrap_or("")),
            norm_text(c.fields.get("Title").map(String::as_str).unwrap_or("")),
            norm_text(c.fields.get("Mix").map(String::as_str).unwrap_or("")),
        );
        if seen_source_keys.insert(key) {
            deduped.push(c);
        }
    }

    if deduped.len() > 1 {
        const ENRICH_FIELDS: [&str; 11] = [
            "Label",
            "Catalog no.",
            "BPM",
            "Key",
            "Genre",
            "Mix",
            "Release",
            "Album",
            "Track no.",
            "Producer",
            "Remixer",
        ];
        let donors = deduped[1..].to_vec();
        let top = &mut deduped[0];
        for donor in &donors {
            if !compatible_track_match(top, donor) {
                continue;
            }
            for fname in ENRICH_FIELDS {
                let missing = top.fields.get(fname).is_none_or(|v| v.trim().is_empty());
                if missing {
                    if let Some(val) = donor.fields.get(fname).filter(|v| !v.trim().is_empty()) {
                        top.fields.insert(fname.to_string(), val.clone());
                    }
                }
            }
            if top.cover_url.is_none() {
                top.cover_url = donor.cover_url.clone();
            }
            if top.cover_bytes.is_none() {
                top.cover_bytes = donor.cover_bytes.clone();
            }
        }
    }

    deduped.truncate(6);
    deduped
}

/// Runs multi-source lookup using injected source fetchers (enables deterministic offline tests) and merges results.
pub fn lookup_track_all_sources_with<Fmb, Fit, Fdc, Fbp>(
    query: &OnlineTrackQuery,
    fetch_mb: Fmb,
    fetch_itunes: Fit,
    fetch_discogs: Fdc,
    fetch_beatport: Fbp,
) -> Result<Vec<OnlineLookupMatch>, String>
where
    Fmb: FnOnce(&OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String>,
    Fit: FnOnce(&OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String>,
    Fdc: FnOnce(&OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String>,
    Fbp: FnOnce(&OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String>,
{
    if query.build_mb_query().is_none() && query.build_search_query().is_none() {
        return Err("Add a title, artist, or file name before looking up online.".to_string());
    }

    let mut combined = Vec::new();
    let mut first_err: Option<String> = None;
    let mut any_ok = false;

    for res in [
        fetch_mb(query),
        fetch_discogs(query),
        fetch_beatport(query),
        fetch_itunes(query),
    ] {
        match res {
            Ok(v) => {
                any_ok = true;
                combined.extend(v);
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }

    if combined.is_empty() && !any_ok {
        return Err(first_err.unwrap_or_else(|| "Online lookup failed.".to_string()));
    }
    Ok(merge_source_matches(query, combined))
}

/// Parses a MusicBrainz `/ws/2/recording` JSON response into `OnlineLookupMatch` candidates.
pub fn parse_musicbrainz_response(body: &str) -> Result<Vec<OnlineLookupMatch>, String> {
    let root = MbJson::parse(body).map_err(|e| format!("Invalid JSON from MusicBrainz: {e}"))?;
    let recs = root
        .as_obj()
        .and_then(|o| o.get("recordings"))
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Unexpected MusicBrainz response format.".to_string())?;
    let mut out = Vec::new();
    for rec in recs.iter().take(3) {
        let Some(obj) = rec.as_obj() else { continue };
        let score = obj.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0).round().clamp(0.0, 100.0) as u32;
        let mut fields = BTreeMap::new();
        if let Some(title) = obj.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            fields.insert("Title".to_string(), title.to_string());
            if let Some(mix) = extract_mix_from_title(title) {
                fields.insert("Mix".to_string(), mix);
            }
        }
        if let Some(credits) = obj.get("artist-credit").and_then(|v| v.as_arr()) {
            let mut artist = String::new();
            for cr in credits {
                if let Some(co) = cr.as_obj() {
                    let name = co
                        .get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| co.get("artist").and_then(|a| a.as_obj()).and_then(|ao| ao.get("name")).and_then(|v| v.as_str()));
                    if let Some(n) = name {
                        artist.push_str(n);
                        if let Some(jp) = co.get("joinphrase").and_then(|v| v.as_str()) {
                            artist.push_str(jp);
                        }
                    }
                }
            }
            if !artist.trim().is_empty() {
                fields.insert("Artist".to_string(), artist.trim().to_string());
            }
        }
        let mut cover_url = None;
        if let Some(rels) = obj.get("releases").and_then(|v| v.as_arr()) {
            if let Some(rel) = rels.first().and_then(|r| r.as_obj()) {
                if let Some(rid) = rel.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    cover_url = Some(format!("https://coverartarchive.org/release/{rid}/front-500"));
                }
                if let Some(alb) = rel.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    fields.insert("Album".to_string(), alb.to_string());
                }
                if let Some(date) = rel.get("date").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    fields.insert("Release".to_string(), date.to_string());
                }
                if let Some(li) = rel.get("label-info").and_then(|v| v.as_arr()).and_then(|a| a.first()).and_then(|v| v.as_obj()) {
                    if let Some(lbl) = li.get("label").and_then(|v| v.as_obj()).and_then(|lo| lo.get("name")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                        fields.insert("Label".to_string(), lbl.to_string());
                    }
                    if let Some(cat) = li.get("catalog-number").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                        fields.insert("Catalog no.".to_string(), cat.to_string());
                    }
                }
                if let Some(med) = rel.get("media").and_then(|v| v.as_arr()).and_then(|a| a.first()).and_then(|v| v.as_obj()) {
                    let count = med.get("track-count").and_then(|v| v.as_f64()).map(|n| n as u64);
                    if let Some(num) = med
                        .get("track")
                        .and_then(|v| v.as_arr())
                        .and_then(|a| a.first())
                        .and_then(|v| v.as_obj())
                        .and_then(|to| to.get("number"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        let trk = match count {
                            Some(n) if n > 0 => format!("{num} / {n}"),
                            _ => num.to_string(),
                        };
                        fields.insert("Track no.".to_string(), trk);
                    }
                }
            }
        }
        if let Some(tags) = obj.get("tags").and_then(|v| v.as_arr()) {
            if let Some(tag_name) = tags.first().and_then(|t| t.as_obj()).and_then(|to| to.get("name")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                fields.insert("Genre".to_string(), tag_name.to_string());
            }
        }
        if !fields.is_empty() {
            out.push(OnlineLookupMatch {
                source: "MusicBrainz".to_string(),
                score,
                fields,
                cover_url,
                cover_bytes: None,
            });
        }
    }
    Ok(out)
}

fn query_musicbrainz_blocking(agent: &ureq::Agent, query: &OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String> {
    let mb_q = query
        .build_mb_query()
        .ok_or_else(|| "Add a title, artist, or file name before looking up online.".to_string())?;
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=5",
        mb_url_encode(&mb_q)
    );
    match agent
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .call()
    {
        Ok(resp) => {
            let body = resp
                .into_string()
                .map_err(|e| format!("Could not read MusicBrainz response: {e}"))?;
            parse_musicbrainz_response(&body)
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("MusicBrainz returned HTTP {code}")),
        Err(e) => Err(format!("Online lookup failed: {e}")),
    }
}

fn query_itunes_blocking(agent: &ureq::Agent, query: &OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String> {
    let Some(itunes_q) = query.build_itunes_query() else {
        return Ok(Vec::new());
    };
    let itunes_url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=5",
        mb_url_encode(&itunes_q)
    );
    match agent.get(&itunes_url).set("User-Agent", USER_AGENT).call() {
        Ok(resp) => {
            let body = resp
                .into_string()
                .map_err(|e| format!("Could not read iTunes response: {e}"))?;
            parse_itunes_response(&body)
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("iTunes returned HTTP {code}")),
        Err(e) => Err(format!("iTunes lookup failed: {e}")),
    }
}

/// Blocking multi-source online lookup for one track (MusicBrainz + Cover Art Archive, Discogs, Beatport, iTunes).
pub fn lookup_track_blocking(query: &OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String> {
    if query.build_mb_query().is_none() && query.build_search_query().is_none() {
        return Err("Add a title, artist, or file name before looking up online.".to_string());
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout(Duration::from_secs(10))
        .build();

    let (mb_res, itunes_res, discogs_res, beatport_res) = std::thread::scope(|s| {
        let h_mb = s.spawn(|| query_musicbrainz_blocking(&agent, query));
        let h_it = s.spawn(|| query_itunes_blocking(&agent, query));
        let h_dc = s.spawn(|| query_discogs_blocking(query, None));
        let h_bp = s.spawn(|| query_beatport_blocking(query));
        (
            h_mb.join().unwrap_or_else(|_| Err("MusicBrainz thread panicked".into())),
            h_it.join().unwrap_or_else(|_| Err("iTunes thread panicked".into())),
            h_dc.join().unwrap_or_default(),
            h_bp.join().unwrap_or_default(),
        )
    });

    let mut cands = lookup_track_all_sources_with(
        query,
        |_| mb_res,
        |_| itunes_res,
        |_| if discogs_res.is_empty() { Err("Discogs returned no results".into()) } else { Ok(discogs_res) },
        |_| if beatport_res.is_empty() { Err("Beatport returned no results".into()) } else { Ok(beatport_res) },
    )?;

    for c in cands.iter_mut().take(3) {
        if let Some(ref curl) = c.cover_url {
            if let Ok(resp) = agent.get(curl).set("User-Agent", USER_AGENT).call() {
                let mut buf = Vec::new();
                if std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).is_ok()
                    && !buf.is_empty()
                    && buf.len() <= 8 * 1024 * 1024
                {
                    c.cover_bytes = Some(buf);
                }
            }
        }
    }
    Ok(cands)
}

/// Summary returned after committing non-destructive metadata/art changes to Crate DB + `art-cache`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplySummary {
    pub fields_saved: usize,
    pub db_reloaded: bool,
    pub art_saved_path: Option<String>,
}

/// Applies selected metadata fields (`edits::set` / `edits::set_extra` / `extras::set`) and cover art
/// (`extras::keep_image_bytes`) non-destructively to Crate's DB and `art-cache`.
/// Live audio files are NEVER modified here.
pub fn apply_lookup_match_to_library(
    handle: &LibraryHandle,
    lib_dir: &Path,
    uid: [u8; 16],
    mut rev: i64,
    fields: &[(String, String)],
    cover_bytes: Option<&[u8]>,
) -> Result<ApplySummary, String> {
    let mut summary = ApplySummary::default();

    for (fname, fval) in fields {
        let val = fval.trim();
        if val.is_empty() {
            continue;
        }
        match fname.as_str() {
            "Title" => {
                rev = crate::edits::set(handle, uid, rev, C::Title, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Artist" => {
                rev = crate::edits::set(handle, uid, rev, C::Artist, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Album" => {
                rev = crate::edits::set(handle, uid, rev, C::Album, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Genre" => {
                rev = crate::edits::set(handle, uid, rev, C::Genre, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Comment" => {
                rev = crate::edits::set(handle, uid, rev, C::Comment, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Release" => {
                let y: String = val.chars().take(4).collect();
                if y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) {
                    rev = crate::edits::set(handle, uid, rev, C::Year, &y)?;
                    summary.fields_saved += 1;
                    summary.db_reloaded = true;
                }
            }
            "Remixer" => {
                rev = crate::edits::set_extra(handle, uid, rev, F::Remixer, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Mix" => {
                rev = crate::edits::set_extra(handle, uid, rev, F::Mix, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Label" => {
                rev = crate::edits::set_extra(handle, uid, rev, F::Label, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Catalog no." => {
                rev = crate::edits::set_extra(handle, uid, rev, F::CatalogNo, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Producer" => {
                rev = crate::edits::set_extra(handle, uid, rev, F::Producer, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Track no." => {
                rev = crate::edits::set_extra(handle, uid, rev, F::TrackNo, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Comment 2" => {
                rev = crate::edits::set_extra(handle, uid, rev, F::Comment2, val)?;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "Composer" => {
                crate::extras::set(lib_dir, &uid, "composer", val)?;
                summary.fields_saved += 1;
            }
            "Colour" => {
                crate::extras::set(lib_dir, &uid, "colour", val)?;
                summary.fields_saved += 1;
            }
            "Grouping" => {
                crate::extras::set(lib_dir, &uid, "grouping", val)?;
                summary.fields_saved += 1;
            }
            "Tags" => {
                crate::extras::set(lib_dir, &uid, "tags", val)?;
                summary.fields_saved += 1;
            }
            "Key" => {
                let s = handle
                    .edit_fields(
                        Role::Prep,
                        uid,
                        Some(rev),
                        vec![FieldEdit {
                            field: F::KeyText,
                            value: FieldValue::Text(val.to_string()),
                        }],
                    )
                    .map_err(|e| e.plain)?;
                rev = s.saved.rev;
                summary.fields_saved += 1;
                summary.db_reloaded = true;
            }
            "BPM" => {
                if let Some(bpm) = val.parse::<f64>().ok().filter(|b| (20.0..=400.0).contains(b)) {
                    let existing_grid = handle.get_grid(uid).ok().flatten();
                    let can_write = match &existing_grid {
                        None => Some((0.0, false)),
                        Some(g) if g.kind == "constant" && !g.locked => Some((g.first_ms.unwrap_or(0.0), false)),
                        _ => None,
                    };
                    if let Some((first_ms, locked)) = can_write {
                        let run = handle
                            .begin_import(Role::Prep, crate::grid_edit::EDITOR_RUN, "online lookup bpm")
                            .map_err(|e| e.plain)?;
                        let wrote = handle
                            .set_grid(
                                Role::Prep,
                                run,
                                uid,
                                ImportGrid {
                                    kind: "constant".into(),
                                    bpm,
                                    offset_ms: first_ms,
                                    locked,
                                    anchors: Vec::new(),
                                },
                                false,
                            )
                            .map_err(|e| e.plain)?;
                        let _ = handle.finish_import(Role::Prep, run, "{}");
                        if wrote {
                            summary.fields_saved += 1;
                            summary.db_reloaded = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(bytes) = cover_bytes.filter(|b| !b.is_empty()) {
        let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
        let dest = crate::extras::keep_image_bytes(lib_dir, &uid, ext, bytes)?;
        let p = dest.to_string_lossy().to_string();
        crate::extras::set(lib_dir, &uid, "image", &p)?;
        summary.art_saved_path = Some(p);
    }

    Ok(summary)
}

/// Classification of one proposed field in the batch review modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldMatchKind {
    /// Target field is currently empty in Crate -> safe auto-fill candidate.
    FillEmpty,
    /// Target field already has a different value -> ambiguous/conflict, requires explicit user check.
    AmbiguousConflict,
    /// Target field already matches the online value.
    Identical,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchFieldProposal {
    pub field: String,
    pub current: String,
    pub suggested: String,
    pub kind: FieldMatchKind,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchItemStatus {
    Pending,
    Fetching,
    Matched(Vec<OnlineLookupMatch>),
    NoMatch,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct BatchTrackEntry {
    pub query: OnlineTrackQuery,
    pub existing: ExistingTrackFields,
    pub status: BatchItemStatus,
    pub selected_candidate: usize,
    pub proposals: Vec<BatchFieldProposal>,
    pub apply_art: bool,
    pub applied: bool,
}

impl BatchTrackEntry {
    pub fn new(query: OnlineTrackQuery, existing: ExistingTrackFields) -> Self {
        Self {
            query,
            existing,
            status: BatchItemStatus::Pending,
            selected_candidate: 0,
            proposals: Vec::new(),
            apply_art: false,
            applied: false,
        }
    }

    pub fn recompute_proposals(&mut self) {
        self.proposals.clear();
        self.apply_art = false;
        let BatchItemStatus::Matched(ref cands) = self.status else { return };
        let Some(c) = cands.get(self.selected_candidate) else { return };
        let multi_ambiguous = cands.len() > 1 && c.score < 85;
        for (field, suggested) in &c.fields {
            if suggested.trim().is_empty() {
                continue;
            }
            let current = self.existing.get(field).to_string();
            let identical = if current.is_empty() {
                false
            } else if current.eq_ignore_ascii_case(suggested.trim()) {
                true
            } else if field == "Key" {
                matches!((crate::keys::parse(&current), crate::keys::parse(suggested)), (Some(a), Some(b)) if a == b)
            } else if field == "BPM" {
                matches!((current.parse::<f64>(), suggested.trim().parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 0.05)
            } else {
                false
            };
            let kind = if current.is_empty() {
                FieldMatchKind::FillEmpty
            } else if identical {
                FieldMatchKind::Identical
            } else {
                FieldMatchKind::AmbiguousConflict
            };
            if kind == FieldMatchKind::Identical {
                continue;
            }
            let selected = kind == FieldMatchKind::FillEmpty && !multi_ambiguous;
            self.proposals.push(BatchFieldProposal {
                field: field.clone(),
                current,
                suggested: suggested.clone(),
                kind,
                selected,
            });
        }
        self.apply_art = c.cover_bytes.is_some() && !self.existing.has_art;
    }

    pub fn has_ambiguous(&self) -> bool {
        if let BatchItemStatus::Matched(ref cands) = self.status {
            if cands.len() > 1 && cands.get(self.selected_candidate).is_some_and(|c| c.score < 85) {
                return true;
            }
        }
        self.proposals.iter().any(|p| p.kind == FieldMatchKind::AmbiguousConflict)
    }

    pub fn has_pending_changes(&self) -> bool {
        !self.applied && (self.proposals.iter().any(|p| p.selected) || self.apply_art)
    }

    pub fn select_all_empty(&mut self) {
        for p in &mut self.proposals {
            if p.kind == FieldMatchKind::FillEmpty {
                p.selected = true;
            }
        }
        if let BatchItemStatus::Matched(ref cands) = self.status {
            if cands.get(self.selected_candidate).is_some_and(|c| c.cover_bytes.is_some()) && !self.existing.has_art {
                self.apply_art = true;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BatchQueueState {
    pub items: Vec<BatchTrackEntry>,
    pub running: bool,
    pub cancelled: bool,
    pub done: usize,
    pub matched: usize,
    pub ambiguous: usize,
    pub no_match: usize,
    pub errors: usize,
}

/// Rate-limited (1 req/s by default) background queue for Library batch metadata & art hunting.
pub struct BatchLookupQueue {
    pub state: Arc<Mutex<BatchQueueState>>,
    cancel_flag: Arc<AtomicBool>,
}

impl BatchLookupQueue {
    /// Starts a live background worker (`rate_limit = 1 req/s`) using `lookup_track_blocking`.
    pub fn start(entries: Vec<BatchTrackEntry>, repaint: impl Fn() + Send + Sync + 'static) -> Self {
        Self::start_with_fetcher(entries, Duration::from_secs(1), Arc::new(lookup_track_blocking), Arc::new(repaint))
    }

    /// Starts a worker with a custom fetcher and rate-limit interval (used by offline unit tests).
    pub fn start_with_fetcher(
        entries: Vec<BatchTrackEntry>,
        min_interval: Duration,
        fetcher: Arc<dyn Fn(&OnlineTrackQuery) -> Result<Vec<OnlineLookupMatch>, String> + Send + Sync>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let total = entries.len();
        let state = Arc::new(Mutex::new(BatchQueueState {
            items: entries,
            running: total > 0,
            cancelled: false,
            done: 0,
            matched: 0,
            ambiguous: 0,
            no_match: 0,
            errors: 0,
        }));
        let cancel_flag = Arc::new(AtomicBool::new(false));
        if total == 0 {
            return Self { state, cancel_flag };
        }

        let st_bg = state.clone();
        let cancel_bg = cancel_flag.clone();
        std::thread::spawn(move || {
            let mut last_req: Option<Instant> = None;
            for i in 0..total {
                if cancel_bg.load(Ordering::Relaxed) {
                    let mut g = st_bg.lock().unwrap_or_else(|e| e.into_inner());
                    g.running = false;
                    g.cancelled = true;
                    repaint();
                    return;
                }
                if !min_interval.is_zero() {
                    if let Some(prev) = last_req {
                        let elapsed = prev.elapsed();
                        if elapsed < min_interval {
                            let rem = min_interval - elapsed;
                            let step = Duration::from_millis(50);
                            let mut slept = Duration::ZERO;
                            while slept < rem {
                                if cancel_bg.load(Ordering::Relaxed) {
                                    let mut g = st_bg.lock().unwrap_or_else(|e| e.into_inner());
                                    g.running = false;
                                    g.cancelled = true;
                                    repaint();
                                    return;
                                }
                                let chunk = (rem - slept).min(step);
                                std::thread::sleep(chunk);
                                slept += chunk;
                            }
                        }
                    }
                }
                let query = {
                    let mut g = st_bg.lock().unwrap_or_else(|e| e.into_inner());
                    g.items[i].status = BatchItemStatus::Fetching;
                    repaint();
                    g.items[i].query.clone()
                };
                last_req = Some(Instant::now());
                let res = fetcher(&query);
                let mut g = st_bg.lock().unwrap_or_else(|e| e.into_inner());
                g.done += 1;
                match res {
                    Ok(cands) if cands.is_empty() => {
                        g.items[i].status = BatchItemStatus::NoMatch;
                        g.no_match += 1;
                    }
                    Ok(cands) => {
                        g.items[i].status = BatchItemStatus::Matched(cands);
                        g.items[i].selected_candidate = 0;
                        g.items[i].recompute_proposals();
                        g.matched += 1;
                        if g.items[i].has_ambiguous() {
                            g.ambiguous += 1;
                        }
                    }
                    Err(e) => {
                        g.items[i].status = BatchItemStatus::Error(e);
                        g.errors += 1;
                    }
                }
                repaint();
            }
            let mut g = st_bg.lock().unwrap_or_else(|e| e.into_inner());
            g.running = false;
            repaint();
        });

        Self { state, cancel_flag }
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.state.lock() {
            g.cancelled = true;
            g.running = false;
        }
    }

    /// Creates a deterministic pre-populated offline sample queue for `CRATE_SHOT_LOOKUP_BATCH=1`.
    pub fn sample_for_shot(rows: &[Row]) -> Self {
        let mut entries = Vec::new();
        let sample_specs: [(&str, &str, BTreeMap<String, String>, u32); 3] = [
            (
                "Sample track 01",
                "Artist 01",
                BTreeMap::from([
                    ("Title".into(), "Sample track 01".into()),
                    ("Artist".into(), "Artist 01".into()),
                    ("Album".into(), "Midnight Grooves EP".into()),
                    ("Label".into(), "Crate Records".into()),
                    ("Release".into(), "2024-03-15".into()),
                ]),
                96,
            ),
            (
                "Sample track 02",
                "Artist 02",
                BTreeMap::from([
                    ("Title".into(), "Sample track 02 (Extended)".into()),
                    ("Artist".into(), "Artist 02".into()),
                    ("Album".into(), "Warehouse Sessions".into()),
                    ("Genre".into(), "Tech house".into()),
                    ("Catalog no.".into(), "CRT-012".into()),
                ]),
                82,
            ),
            (
                "Sample track 03",
                "Artist 03",
                BTreeMap::from([
                    ("Title".into(), "Sample track 03".into()),
                    ("Artist".into(), "Artist 03".into()),
                    ("Album".into(), "Sunset Dubs".into()),
                    ("Label".into(), "Deep Signal".into()),
                ]),
                93,
            ),
        ];

        for (idx, (fallback_t, fallback_a, fields, score)) in sample_specs.into_iter().enumerate() {
            let row = rows.get(idx);
            let query = row.map(OnlineTrackQuery::from_row).unwrap_or_else(|| OnlineTrackQuery {
                uid: [idx as u8 + 1; 16],
                title: fallback_t.into(),
                artist: fallback_a.into(),
                ..Default::default()
            });
            let mut existing = row
                .map(|r| ExistingTrackFields::from_row(r, None, &BTreeMap::new()))
                .unwrap_or_default();
            if idx == 1 && !existing.values.contains_key("Genre") {
                existing.values.insert("Genre".into(), "Deep house".into());
            }
            let mut entry = BatchTrackEntry::new(query, existing);
            entry.status = BatchItemStatus::Matched(vec![OnlineLookupMatch {
                source: if idx == 1 { "iTunes".into() } else { "MusicBrainz".into() },
                score,
                fields,
                cover_url: Some("https://coverartarchive.org/release/sample/front-500".into()),
                cover_bytes: Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            }]);
            entry.recompute_proposals();
            entries.push(entry);
        }

        let matched = entries.len();
        let ambiguous = entries.iter().filter(|e| e.has_ambiguous()).count();
        Self {
            state: Arc::new(Mutex::new(BatchQueueState {
                items: entries,
                running: false,
                cancelled: false,
                done: matched,
                matched,
                ambiguous,
                no_match: 0,
                errors: 0,
            })),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Minimal recursive-descent JSON value for parsing MusicBrainz, iTunes, and `grid:before` JSON.
pub(crate) enum MbJson {
    Null,
    #[allow(dead_code)] // JSON parser variant retained for schema completeness
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<MbJson>),
    Obj(std::collections::HashMap<String, MbJson>),
}

impl MbJson {
    pub(crate) fn parse(s: &str) -> Result<MbJson, String> {
        let mut p = MbJsonParser { b: s.as_bytes(), i: 0 };
        p.val()
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self { MbJson::Str(s) => Some(s), _ => None }
    }
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self { MbJson::Num(n) => Some(*n), _ => None }
    }
    pub(crate) fn as_arr(&self) -> Option<&[MbJson]> {
        match self { MbJson::Arr(a) => Some(a), _ => None }
    }
    pub(crate) fn as_obj(&self) -> Option<&std::collections::HashMap<String, MbJson>> {
        match self { MbJson::Obj(o) => Some(o), _ => None }
    }
}

struct MbJsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> MbJsonParser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }
    fn val(&mut self) -> Result<MbJson, String> {
        match self.peek() {
            Some(b'n') => { self.lit(b"null")?; Ok(MbJson::Null) }
            Some(b't') => { self.lit(b"true")?; Ok(MbJson::Bool(true)) }
            Some(b'f') => { self.lit(b"false")?; Ok(MbJson::Bool(false)) }
            Some(b'"') => self.str().map(MbJson::Str),
            Some(b'[') => self.arr(),
            Some(b'{') => self.obj(),
            Some(b'-' | b'0'..=b'9') => self.num(),
            _ => Err("unexpected token".into()),
        }
    }
    fn lit(&mut self, l: &[u8]) -> Result<(), String> {
        if self.b.get(self.i..self.i + l.len()) == Some(l) {
            self.i += l.len();
            Ok(())
        } else {
            Err("invalid literal".into())
        }
    }
    fn str(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut s = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Ok(s);
            }
            if c == b'\\' {
                let esc = *self.b.get(self.i).ok_or("eof in escape")?;
                self.i += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'b' => s.push('\x08'),
                    b'f' => s.push('\x0c'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4).ok_or("eof in u")?).map_err(|_| "bad utf8")?;
                        let code = u16::from_str_radix(hex, 16).map_err(|_| "bad hex")?;
                        self.i += 4;
                        if let Some(ch) = char::from_u32(code as u32) {
                            s.push(ch);
                        }
                    }
                    _ => return Err("unknown escape".into()),
                }
            } else {
                let start = self.i - 1;
                while self.i < self.b.len() && self.b[self.i] >= 0x80 {
                    self.i += 1;
                }
                let chunk = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad utf8")?;
                s.push_str(chunk);
            }
        }
        Err("unterminated string".into())
    }
    fn num(&mut self) -> Result<MbJson, String> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad num")?;
        s.parse::<f64>().map(MbJson::Num).map_err(|_| "bad num".into())
    }
    fn arr(&mut self) -> Result<MbJson, String> {
        self.i += 1;
        let mut out = Vec::new();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(MbJson::Arr(out));
        }
        loop {
            out.push(self.val()?);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => { self.i += 1; return Ok(MbJson::Arr(out)); }
                _ => return Err("expected , or ]".into()),
            }
        }
    }
    fn obj(&mut self) -> Result<MbJson, String> {
        self.i += 1;
        let mut map = std::collections::HashMap::new();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(MbJson::Obj(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err("expected string key".into());
            }
            let k = self.str()?;
            if self.peek() != Some(b':') {
                return Err("expected :".into());
            }
            self.i += 1;
            let v = self.val()?;
            map.insert(k, v);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => { self.i += 1; return Ok(MbJson::Obj(map)); }
                _ => return Err("expected , or }".into()),
            }
        }
    }
}

/// Collects UIDs of rows needing metadata/art hunt (deduplicated).
pub fn collect_unmatched_uids(rows: &[Row], lib_dir: &Path) -> Vec<[u8; 16]> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for r in rows {
        let ext = crate::extras::get(lib_dir, &r.uid);
        let has_art = ext.get("image").is_some_and(|p| !p.trim().is_empty() && Path::new(p).is_file());
        if needs_metadata_hunt(r, has_art) && seen.insert(r.uid) {
            out.push(r.uid);
        }
    }
    out
}

/// Fetches a full metadata `Row` for `uid` from the library handle (read-only).
pub fn fetch_row(h: &LibraryHandle, uid: [u8; 16]) -> Option<Row> {
    use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
    let mut after = None;
    loop {
        let q = ListQuery {
            sort: SortKey::Title,
            dir: Dir::Asc,
            after: after.take(),
            limit: Some(PAGE_MAX),
            filter: Filter::default(),
            columns: ColumnSet(vec![
                Column::Title,
                Column::Artist,
                Column::Album,
                Column::Genre,
                Column::Year,
                Column::Key,
                Column::Bpm,
                Column::Comment,
                Column::Path,
            ]),
        };
        let Ok(page) = h.list_page(q) else { return None };
        if let Some(r) = page.rows.into_iter().find(|r| r.uid == uid) {
            return Some(r);
        }
        match page.next {
            Some(n) => after = Some(n),
            None => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_musicbrainz_recording_response_and_extracts_suggestions() {
        let sample = r#"{
            "recordings": [
                {
                    "id": "rec-1",
                    "score": 97,
                    "title": "Nightcall (Original Mix)",
                    "artist-credit": [
                        { "name": "Kavinsky", "joinphrase": " & " },
                        { "name": "Lovefoxxx" }
                    ],
                    "releases": [
                        {
                            "id": "rel-1",
                            "title": "OutRun",
                            "date": "2013-02-25",
                            "label-info": [
                                {
                                    "catalog-number": "REC-085",
                                    "label": { "name": "Record Makers" }
                                }
                            ],
                            "media": [
                                {
                                    "track-count": 13,
                                    "track": [ { "number": "4" } ]
                                }
                            ]
                        }
                    ],
                    "tags": [ { "count": 5, "name": "synthwave" } ]
                }
            ]
        }"#;
        let candidates = parse_musicbrainz_response(sample).unwrap();
        assert_eq!(candidates.len(), 1);
        let c = &candidates[0];
        assert_eq!(c.source, "MusicBrainz");
        assert_eq!(c.score, 97);
        assert_eq!(c.fields.get("Title").map(String::as_str), Some("Nightcall (Original Mix)"));
        assert_eq!(c.fields.get("Artist").map(String::as_str), Some("Kavinsky & Lovefoxxx"));
        assert_eq!(c.fields.get("Album").map(String::as_str), Some("OutRun"));
        assert_eq!(c.fields.get("Release").map(String::as_str), Some("2013-02-25"));
        assert_eq!(c.fields.get("Label").map(String::as_str), Some("Record Makers"));
        assert_eq!(c.fields.get("Catalog no.").map(String::as_str), Some("REC-085"));
        assert_eq!(c.fields.get("Track no.").map(String::as_str), Some("4 / 13"));
        assert_eq!(c.fields.get("Genre").map(String::as_str), Some("synthwave"));
        assert_eq!(c.fields.get("Mix").map(String::as_str), Some("Original Mix"));
        assert_eq!(c.cover_url.as_deref(), Some("https://coverartarchive.org/release/rel-1/front-500"));
    }

    #[test]
    fn parses_itunes_response_and_upgrades_artwork_url() {
        let sample = r#"{
            "resultCount": 1,
            "results": [
                {
                    "trackName": "Strobe (Club Edit)",
                    "artistName": "deadmau5",
                    "collectionName": "For Lack of a Better Name",
                    "primaryGenreName": "Electronic",
                    "releaseDate": "2009-09-22T07:00:00Z",
                    "trackNumber": 10,
                    "trackCount": 10,
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/100x100bb.jpg"
                }
            ]
        }"#;
        let cands = parse_itunes_response(sample).unwrap();
        assert_eq!(cands.len(), 1);
        let c = &cands[0];
        assert_eq!(c.source, "iTunes");
        assert_eq!(c.score, 85);
        assert_eq!(c.fields.get("Title").map(String::as_str), Some("Strobe (Club Edit)"));
        assert_eq!(c.fields.get("Artist").map(String::as_str), Some("deadmau5"));
        assert_eq!(c.fields.get("Album").map(String::as_str), Some("For Lack of a Better Name"));
        assert_eq!(c.fields.get("Genre").map(String::as_str), Some("Electronic"));
        assert_eq!(c.fields.get("Release").map(String::as_str), Some("2009-09-22"));
        assert_eq!(c.fields.get("Track no.").map(String::as_str), Some("10 / 10"));
        assert_eq!(c.cover_url.as_deref(), Some("https://is1-ssl.mzstatic.com/image/thumb/Music/600x600bb.jpg"));
    }

    #[test]
    fn query_builder_and_needs_metadata_hunt_work_offline() {
        let mut r = Row::default();
        r.uid = [7u8; 16];
        r.title = Some("Nightcall".into());
        r.artist = Some("Kavinsky".into());
        r.album = Some("OutRun".into());
        r.genre = Some("Synthwave".into());
        r.year = Some(2013);
        let q = OnlineTrackQuery::from_row(&r);
        assert_eq!(q.build_mb_query().as_deref(), Some("recording:\"Nightcall\" AND artist:\"Kavinsky\""));
        assert_eq!(q.build_itunes_query().as_deref(), Some("Kavinsky Nightcall"));
        assert!(!needs_metadata_hunt(&r, true));
        assert!(needs_metadata_hunt(&r, false), "missing art triggers hunt");
        r.album = None;
        assert!(needs_metadata_hunt(&r, true), "missing album triggers hunt");
    }

    #[test]
    fn batch_lookup_queue_flags_ambiguous_fields_and_commits_non_destructively() {
        use combine_library::api::ImportRecord;
        use combine_library::Role;

        let dir = std::env::temp_dir().join(format!("crate-online-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let song = dir.join("track.mp3");
        let audio_bytes = b"ID3-untouched-audio-bytes";
        std::fs::write(&song, audio_bytes).unwrap();

        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![ImportRecord {
                    title: "Track One".into(),
                    artist: "Artist A".into(),
                    genre: "House".into(),
                    path: song.display().to_string(),
                    ..Default::default()
                }],
            )
            .unwrap();
        let uid = lib.handle.find_by_path(&song.display().to_string()).unwrap().unwrap();
        let row = fetch_row(&lib.handle, uid).unwrap();
        let existing = ExistingTrackFields::from_row(&row, None, &BTreeMap::new());
        let entry = BatchTrackEntry::new(OnlineTrackQuery::from_row(&row), existing);

        let fake_png = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
        let fake_png_2 = fake_png.clone();
        let q = BatchLookupQueue::start_with_fetcher(
            vec![entry],
            Duration::ZERO,
            Arc::new(move |_| {
                Ok(vec![OnlineLookupMatch {
                    source: "MusicBrainz".into(),
                    score: 95,
                    fields: BTreeMap::from([
                        ("Title".into(), "Track One".into()),
                        ("Artist".into(), "Artist A".into()),
                        ("Album".into(), "Fetched Album".into()),
                        ("Genre".into(), "Deep house".into()), // differs from existing "House" -> ambiguous!
                        ("Release".into(), "2023-06-01".into()),
                    ]),
                    cover_url: Some("https://example.invalid/art.png".into()),
                    cover_bytes: Some(fake_png_2.clone()),
                }])
            }),
            Arc::new(|| {}),
        );

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let st = q.state.lock().unwrap();
            if !st.running {
                break;
            }
            drop(st);
            assert!(Instant::now() < deadline, "batch worker timed out");
            std::thread::sleep(Duration::from_millis(10));
        }

        let st = q.state.lock().unwrap();
        assert_eq!(st.done, 1);
        assert_eq!(st.matched, 1);
        assert_eq!(st.ambiguous, 1);
        let item = &st.items[0];
        let album_prop = item.proposals.iter().find(|p| p.field == "Album").unwrap();
        assert_eq!(album_prop.kind, FieldMatchKind::FillEmpty);
        assert!(album_prop.selected);
        let genre_prop = item.proposals.iter().find(|p| p.field == "Genre").unwrap();
        assert_eq!(genre_prop.kind, FieldMatchKind::AmbiguousConflict);
        assert!(!genre_prop.selected, "ambiguous conflicting field must not auto-apply");
        assert!(item.apply_art);

        // Apply only selected proposals + art non-destructively to DB + art-cache
        let selected_fields: Vec<(String, String)> = item
            .proposals
            .iter()
            .filter(|p| p.selected)
            .map(|p| (p.field.clone(), p.suggested.clone()))
            .collect();
        let BatchItemStatus::Matched(ref cands) = item.status else { panic!("expected matched") };
        let art = item.apply_art.then(|| cands[0].cover_bytes.as_deref()).flatten();
        let summary = apply_lookup_match_to_library(&lib.handle, &lib.dir, uid, row.rev, &selected_fields, art).unwrap();
        assert_eq!(summary.fields_saved, 2); // Album + Release
        assert!(summary.art_saved_path.is_some());

        let updated = fetch_row(&lib.handle, uid).unwrap();
        assert_eq!(updated.album.as_deref(), Some("Fetched Album"));
        assert_eq!(updated.year, Some(2023));
        assert_eq!(updated.genre.as_deref(), Some("House"), "unchecked ambiguous field untouched");
        assert!(crate::extras::get(&lib.dir, &uid).get("image").is_some());
        assert_eq!(std::fs::read(&song).unwrap(), audio_bytes, "audio file strictly untouched");

        drop(st);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_discogs_response_extracts_fields_and_scores_against_hints() {
        let sample = r#"{
            "results": [
                {
                    "title": "Kavinsky (2) - Nightcall (Original Mix)",
                    "year": "2010",
                    "label": ["Record Makers", "Ed Banger"],
                    "catno": "REC-065",
                    "genre": ["Electronic"],
                    "style": ["Synthwave", "Electro"],
                    "cover_image": "https://img.discogs.com/nightcall-cover.jpg"
                },
                {
                    "title": "Other Artist - Unrelated Track",
                    "year": 2005,
                    "label": ["Unknown"],
                    "catno": "none",
                    "genre": ["House"],
                    "cover_image": "https://s.discogs.com/images/spacer.gif",
                    "thumb": "https://img.discogs.com/thumb.jpg"
                }
            ]
        }"#;

        let cands = parse_discogs_response(sample, "Kavinsky", "Nightcall");
        assert_eq!(cands.len(), 2);
        let top = &cands[0];
        assert_eq!(top.source, "Discogs");
        assert!(top.score >= 85, "expected high hint score, got {}", top.score);
        assert_eq!(top.fields.get("Artist").map(String::as_str), Some("Kavinsky"));
        assert_eq!(top.fields.get("Title").map(String::as_str), Some("Nightcall (Original Mix)"));
        assert_eq!(top.fields.get("Mix").map(String::as_str), Some("Original Mix"));
        assert_eq!(top.fields.get("Label").map(String::as_str), Some("Record Makers"));
        assert_eq!(top.fields.get("Catalog no.").map(String::as_str), Some("REC-065"));
        assert_eq!(top.fields.get("Genre").map(String::as_str), Some("Synthwave"));
        assert_eq!(top.fields.get("Release").map(String::as_str), Some("2010"));
        assert_eq!(top.cover_url.as_deref(), Some("https://img.discogs.com/nightcall-cover.jpg"));

        let second = &cands[1];
        assert!(second.score < top.score, "unrelated track should score lower");
        assert!(second.fields.get("Catalog no.").is_none(), "'none' catno should be skipped");
        assert_eq!(second.fields.get("Genre").map(String::as_str), Some("House"));
        assert_eq!(second.cover_url.as_deref(), Some("https://img.discogs.com/thumb.jpg"), "spacer.gif falls back to thumb");

        assert!(parse_discogs_response("not-json", "", "").is_empty());
    }

    #[test]
    fn parses_beatport_next_data_and_json_catalog_payloads() {
        let next_html = r#"<!doctype html><html><head></head><body>
            <script id="__NEXT_DATA__" type="application/json">{
                "props": {
                    "pageProps": {
                        "dehydratedState": {
                            "queries": [
                                {
                                    "state": {
                                        "data": {
                                            "tracks": {
                                                "data": [
                                                    {
                                                        "name": "Strobe",
                                                        "mix_name": "Extended Mix",
                                                        "artists": [{ "name": "deadmau5" }],
                                                        "release": {
                                                            "name": "For Lack of a Better Name",
                                                            "label": { "name": "mau5trap" },
                                                            "image": { "uri": "https://geo-media.beatport.com/image_size/500x500/strobe.jpg" }
                                                        },
                                                        "catalog_number": "MAU5012",
                                                        "genre": { "name": "Progressive House" },
                                                        "bpm": 128,
                                                        "key": { "name": "B Minor" },
                                                        "publish_date": "2009-09-22T00:00:00Z"
                                                    }
                                                ]
                                            }
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            }</script>
        </body></html>"#;

        let cands = parse_beatport_response(next_html);
        assert_eq!(cands.len(), 1);
        let c = &cands[0];
        assert_eq!(c.source, "Beatport");
        assert_eq!(c.fields.get("Title").map(String::as_str), Some("Strobe"));
        assert_eq!(c.fields.get("Artist").map(String::as_str), Some("deadmau5"));
        assert_eq!(c.fields.get("Mix").map(String::as_str), Some("Extended Mix"));
        assert_eq!(c.fields.get("BPM").map(String::as_str), Some("128"));
        assert_eq!(c.fields.get("Key").map(String::as_str), Some("10A")); // B Minor -> Camelot 10A
        assert_eq!(c.fields.get("Label").map(String::as_str), Some("mau5trap"));
        assert_eq!(c.fields.get("Catalog no.").map(String::as_str), Some("MAU5012"));
        assert_eq!(c.fields.get("Release").map(String::as_str), Some("2009-09-22"));
        assert_eq!(c.fields.get("Genre").map(String::as_str), Some("Progressive House"));
        assert_eq!(c.fields.get("Album").map(String::as_str), Some("For Lack of a Better Name"));
        assert_eq!(c.cover_url.as_deref(), Some("https://geo-media.beatport.com/image_size/500x500/strobe.jpg"));

        // Direct JSON payload with dynamic_uri & camelot fields
        let json_payload = r#"{
            "results": [
                {
                    "name": "Midnight City",
                    "mix_name": "Club Edit",
                    "artists": [{ "name": "M83" }],
                    "release": {
                        "name": "Hurry Up, We're Dreaming",
                        "label": { "name": "Naïve" },
                        "catalog_number": "NV-881"
                    },
                    "genre": { "name": "Synthwave" },
                    "bpm": 105.5,
                    "key": { "name": "E Minor", "camelot_number": 9, "camelot_letter": "A" },
                    "publish_date": "2011-10-18",
                    "image": { "dynamic_uri": "https://geo-media.beatport.com/image_size/{w}x{h}/mc.jpg" }
                }
            ]
        }"#;
        let json_cands = parse_beatport_response(json_payload);
        assert_eq!(json_cands.len(), 1);
        let jc = &json_cands[0];
        assert_eq!(jc.fields.get("BPM").map(String::as_str), Some("105.5"));
        assert_eq!(jc.fields.get("Key").map(String::as_str), Some("9A"));
        assert_eq!(jc.fields.get("Catalog no.").map(String::as_str), Some("NV-881"));
        assert_eq!(jc.cover_url.as_deref(), Some("https://geo-media.beatport.com/image_size/500x500/mc.jpg"));
    }

    #[test]
    fn multi_source_merge_prioritizes_higher_scores_and_enriches_missing_fields() {
        let query = OnlineTrackQuery {
            uid: [9u8; 16],
            title: "Nightcall".into(),
            artist: "Kavinsky".into(),
            ..Default::default()
        };

        let merged = lookup_track_all_sources_with(
            &query,
            |_| {
                Ok(vec![OnlineLookupMatch {
                    source: "MusicBrainz".into(),
                    score: 86,
                    fields: BTreeMap::from([
                        ("Title".into(), "Nightcall".into()),
                        ("Artist".into(), "Kavinsky".into()),
                        ("Album".into(), "OutRun".into()),
                        ("Label".into(), "Generic MB Label".into()),
                        ("Track no.".into(), "4 / 13".into()),
                    ]),
                    cover_url: Some("https://coverartarchive.org/release/rel-1/front-500".into()),
                    cover_bytes: None,
                }])
            },
            |_| {
                Ok(vec![OnlineLookupMatch {
                    source: "iTunes".into(),
                    score: 82,
                    fields: BTreeMap::from([
                        ("Title".into(), "Nightcall".into()),
                        ("Artist".into(), "Kavinsky".into()),
                        ("Genre".into(), "Electronic".into()),
                    ]),
                    cover_url: Some("https://itunes.example/600x600bb.jpg".into()),
                    cover_bytes: None,
                }])
            },
            |_| {
                Ok(vec![
                    OnlineLookupMatch {
                        source: "Discogs".into(),
                        score: 91,
                        fields: BTreeMap::from([
                            ("Title".into(), "Nightcall".into()),
                            ("Artist".into(), "Kavinsky".into()),
                            ("Label".into(), "Record Makers".into()),
                            ("Catalog no.".into(), "REC-065".into()),
                            ("Release".into(), "2010".into()),
                        ]),
                        cover_url: Some("https://img.discogs.com/nightcall.jpg".into()),
                        cover_bytes: None,
                    },
                    // Lower-scored duplicate from Discogs should be deduplicated
                    OnlineLookupMatch {
                        source: "Discogs".into(),
                        score: 72,
                        fields: BTreeMap::from([
                            ("Title".into(), "Nightcall".into()),
                            ("Artist".into(), "Kavinsky".into()),
                            ("Label".into(), "Wrong Reissue".into()),
                        ]),
                        cover_url: None,
                        cover_bytes: None,
                    },
                ])
            },
            |_| {
                Ok(vec![OnlineLookupMatch {
                    source: "Beatport".into(),
                    score: 95,
                    fields: BTreeMap::from([
                        ("Title".into(), "Nightcall".into()),
                        ("Artist".into(), "Kavinsky".into()),
                        ("Mix".into(), "Original Mix".into()),
                        ("BPM".into(), "102".into()),
                        ("Key".into(), "8A".into()),
                        ("Genre".into(), "Synthwave".into()),
                        ("Label".into(), "Record Makers".into()),
                    ]),
                    cover_url: None,
                    cover_bytes: None,
                }])
            },
        )
        .unwrap();

        // Duplicate Discogs (score 72) removed -> 4 distinct source candidates remain
        assert_eq!(merged.len(), 4);
        assert_eq!(merged[0].source, "Beatport");
        assert_eq!(merged[1].source, "Discogs");
        assert_eq!(merged[2].source, "MusicBrainz");
        assert_eq!(merged[3].source, "iTunes");

        // Top candidate keeps higher-scored Beatport values & enriches missing Catalog no., Release, Album, Track no., Cover art
        let top = &merged[0];
        assert_eq!(top.fields.get("Label").map(String::as_str), Some("Record Makers"), "higher-scored Label kept");
        assert_eq!(top.fields.get("Genre").map(String::as_str), Some("Synthwave"), "higher-scored Beatport Genre wins over iTunes");
        assert_eq!(top.fields.get("BPM").map(String::as_str), Some("102"));
        assert_eq!(top.fields.get("Key").map(String::as_str), Some("8A"));
        assert_eq!(top.fields.get("Mix").map(String::as_str), Some("Original Mix"));
        assert_eq!(top.fields.get("Catalog no.").map(String::as_str), Some("REC-065"));
        assert_eq!(top.fields.get("Release").map(String::as_str), Some("2010"));
        assert_eq!(top.fields.get("Album").map(String::as_str), Some("OutRun"));
        assert_eq!(top.fields.get("Track no.").map(String::as_str), Some("4 / 13"));
        assert_eq!(top.cover_url.as_deref(), Some("https://img.discogs.com/nightcall.jpg"));
    }

    #[test]
    fn batch_lookup_queue_applies_beatport_discogs_fields_non_destructively_to_scratch_db() {
        use combine_library::api::ImportRecord;
        use combine_library::Role;

        let dir = std::env::temp_dir().join(format!("crate-online-bp-dc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let song = dir.join("nightcall.mp3");
        let audio_bytes = b"MP3-AUDIO-DATA-UNTOUCHED";
        std::fs::write(&song, audio_bytes).unwrap();

        // Save optional Discogs token in scratch prefs.txt and verify helper reads it
        save_discogs_token_to_prefs(&lib.dir, "scratch-token-123");
        assert_eq!(load_discogs_token_from_prefs(&lib.dir).as_deref(), Some("scratch-token-123"));
        set_active_discogs_token(None);

        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![ImportRecord {
                    title: "Nightcall".into(),
                    artist: "Kavinsky".into(),
                    path: song.display().to_string(),
                    ..Default::default()
                }],
            )
            .unwrap();
        let uid = lib.handle.find_by_path(&song.display().to_string()).unwrap().unwrap();
        let row = fetch_row(&lib.handle, uid).unwrap();
        let existing = ExistingTrackFields::from_row(&row, None, &BTreeMap::new());
        let entry = BatchTrackEntry::new(OnlineTrackQuery::from_row(&row), existing);

        let fake_jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        let fake_jpg_2 = fake_jpg.clone();
        let q = BatchLookupQueue::start_with_fetcher(
            vec![entry],
            Duration::ZERO,
            Arc::new(move |qry| {
                let mut cands = merge_source_matches(
                    qry,
                    vec![
                        OnlineLookupMatch {
                            source: "Beatport".into(),
                            score: 94,
                            fields: BTreeMap::from([
                                ("Title".into(), "Nightcall".into()),
                                ("Artist".into(), "Kavinsky".into()),
                                ("Mix".into(), "Original Mix".into()),
                                ("BPM".into(), "102".into()),
                                ("Key".into(), "8A".into()),
                                ("Genre".into(), "Synthwave".into()),
                            ]),
                            cover_url: None,
                            cover_bytes: None,
                        },
                        OnlineLookupMatch {
                            source: "Discogs".into(),
                            score: 90,
                            fields: BTreeMap::from([
                                ("Title".into(), "Nightcall".into()),
                                ("Artist".into(), "Kavinsky".into()),
                                ("Label".into(), "Record Makers".into()),
                                ("Catalog no.".into(), "REC-065".into()),
                                ("Release".into(), "2010".into()),
                            ]),
                            cover_url: Some("https://img.discogs.com/nightcall.jpg".into()),
                            cover_bytes: Some(fake_jpg_2.clone()),
                        },
                    ],
                );
                assert_eq!(cands[0].source, "Beatport");
                Ok(std::mem::take(&mut cands))
            }),
            Arc::new(|| {}),
        );

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let st = q.state.lock().unwrap();
            if !st.running {
                break;
            }
            drop(st);
            assert!(Instant::now() < deadline, "batch worker timed out");
            std::thread::sleep(Duration::from_millis(10));
        }

        let st = q.state.lock().unwrap();
        assert_eq!(st.matched, 1);
        let item = &st.items[0];
        let selected_fields: Vec<(String, String)> = item
            .proposals
            .iter()
            .filter(|p| p.selected)
            .map(|p| (p.field.clone(), p.suggested.clone()))
            .collect();
        let BatchItemStatus::Matched(ref cands) = item.status else { panic!("expected matched") };
        let art = item.apply_art.then(|| cands[0].cover_bytes.as_deref()).flatten();
        let summary = apply_lookup_match_to_library(&lib.handle, &lib.dir, uid, row.rev, &selected_fields, art).unwrap();
        assert!(summary.fields_saved >= 7);
        assert!(summary.art_saved_path.is_some());

        let updated = fetch_row(&lib.handle, uid).unwrap();
        assert_eq!(updated.genre.as_deref(), Some("Synthwave"));
        assert_eq!(updated.year, Some(2010));
        assert_eq!(updated.key.as_deref(), Some("8A"));
        let ex = crate::edits::read_extra(&lib.dir.join(crate::library::DB_NAME), uid).unwrap();
        assert_eq!(ex.mix, "Original Mix");
        assert_eq!(ex.label, "Record Makers");
        assert_eq!(ex.catalog_no, "REC-065");
        let grid = lib.handle.get_grid(uid).unwrap().unwrap();
        assert_eq!(grid.bpm, Some(102.0));
        assert!(crate::extras::get(&lib.dir, &uid).get("image").is_some());
        assert_eq!(std::fs::read(&song).unwrap(), audio_bytes, "audio file strictly untouched");

        drop(st);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_queries_return_empty_gracefully_offline() {
        let empty_q = OnlineTrackQuery::default();
        assert!(query_discogs_blocking(&empty_q, None).is_empty());
        assert!(query_beatport_blocking(&empty_q).is_empty());
    }
}
