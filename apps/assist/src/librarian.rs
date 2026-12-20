//! Read-only SQLite Crate library analyzer and Camelot set builder.
//!
//! Opens `library.db` strictly with `OpenFlags::SQLITE_OPEN_READ_ONLY` and never
//! modifies any database row or user audio file.

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryAudit {
    pub total_active: usize,
    pub missing_bpm: usize,
    pub missing_key: usize,
    pub missing_genre: usize,
    pub missing_cues: usize,
    pub duplicate_title_artist_groups: usize,
}

impl LibraryAudit {
    pub fn empty() -> Self {
        Self {
            total_active: 0,
            missing_bpm: 0,
            missing_key: 0,
            missing_genre: 0,
            missing_cues: 0,
            duplicate_title_artist_groups: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackSummary {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key_text: String,
    pub genre: String,
    pub cue_count: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GigProposal {
    pub start_key: String,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub tracks: Vec<TrackSummary>,
}

impl GigProposal {
    pub fn empty(start_key: impl Into<String>, min_bpm: f64, max_bpm: f64) -> Self {
        Self {
            start_key: start_key.into(),
            min_bpm,
            max_bpm,
            tracks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CueMarker {
    pub id: i64,
    pub name: String,
    pub pos_ms: f64,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhraseBoundaryCheck {
    pub cue_count: usize,
    pub has_intro: bool,
    pub has_build: bool,
    pub has_drop: bool,
    pub has_breakdown: bool,
    pub has_outro: bool,
    pub missing_phrases: Vec<String>,
    pub phrase_alignment_score: f32,
    pub phrase_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpectralBandProfile {
    pub sub_bass_energy: f32,
    pub bass_energy: f32,
    pub vocal_mid_energy: f32,
    pub high_energy: f32,
    pub vocal_presence: f32,
    pub bass_density: f32,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrequencyBandCompatibility {
    pub vocal_clash_risk: f32,
    pub bass_clash_risk: f32,
    pub vocal_band_score: f32,
    pub bass_band_score: f32,
    pub recommended_eq_strategy: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MashupCurvePoint {
    pub bar: f32,
    pub deck_a_bass: f32,
    pub deck_b_bass: f32,
    pub deck_a_vocal: f32,
    pub deck_b_vocal: f32,
    pub crossfader: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MashupCurvePreset {
    pub preset_id: String,
    pub name: String,
    pub transition_bars: u32,
    pub bass_swap_bar: f32,
    pub vocal_duck_db: f32,
    pub hpf_sweep_hz: f32,
    pub curve_points: Vec<MashupCurvePoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmartTransitionScore {
    pub from_id: i64,
    pub to_id: i64,
    pub from_label: String,
    pub to_label: String,
    pub overall_score: f32,
    pub harmonic_score: f32,
    pub harmonic_relation: String,
    pub bpm_delta: f64,
    pub tempo_score: f32,
    pub band_compat: FrequencyBandCompatibility,
    pub phrase_check_from: PhraseBoundaryCheck,
    pub phrase_check_to: PhraseBoundaryCheck,
    pub mashup_preset: MashupCurvePreset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmartSetTrackEntry {
    pub slot: usize,
    pub track: TrackSummary,
    pub spectral: SpectralBandProfile,
    pub phrase_check: PhraseBoundaryCheck,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmartSetPlan {
    pub start_key: String,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub tracks: Vec<SmartSetTrackEntry>,
    pub transitions: Vec<SmartTransitionScore>,
    pub average_compatibility: f32,
    pub missing_cue_tracks: usize,
    pub phrase_warning_tracks: usize,
}

pub(crate) fn open_ro(db_path: &Path) -> Result<Connection, String> {
    if !db_path.is_file() {
        return Err(format!("Database not found: {}", db_path.display()));
    }
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Failed opening read-only DB {}: {e}", db_path.display()))?;
    conn.execute_batch("PRAGMA query_only = ON;")
        .map_err(|e| format!("Failed setting PRAGMA query_only=ON: {e}"))?;
    Ok(conn)
}

pub(crate) fn table_columns(conn: &Connection, table: &str) -> Vec<String> {
    let sql = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

/// Proves that `open_ro` rejects mutating SQL statements (`SQLITE_OPEN_READ_ONLY` + `query_only=ON`).
pub fn verify_read_only_enforcement(db_path: &Path) -> Result<bool, String> {
    let conn = open_ro(db_path)?;
    let write_blocked = conn
        .execute("CREATE TABLE IF NOT EXISTS _assist_ro_probe (x INTEGER)", [])
        .is_err();
    Ok(write_blocked)
}

/// Inspects `record` + `cue` tables strictly read-only to report metadata & preparation gaps.
pub fn audit_library(db_path: &Path) -> Result<LibraryAudit, String> {
    let conn = open_ro(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.title, r.artist, r.bpm, r.key_text, r.genre,
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')",
        )
        .map_err(|e| format!("Audit query failed: {e}"))?;

    let mut total_active = 0usize;
    let mut missing_bpm = 0usize;
    let mut missing_key = 0usize;
    let mut missing_genre = 0usize;
    let mut missing_cues = 0usize;
    let mut counts: HashMap<(String, String), usize> = HashMap::new();

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<f64>>(2)?,
                row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(|e| format!("Audit iterate failed: {e}"))?;

    for row in rows {
        let (title, artist, bpm, key, genre, cues) =
            row.map_err(|e| format!("Audit row read failed: {e}"))?;
        total_active += 1;
        if bpm.is_none_or(|b| b <= 0.0) {
            missing_bpm += 1;
        }
        if key.trim().is_empty() {
            missing_key += 1;
        }
        if genre.trim().is_empty() {
            missing_genre += 1;
        }
        if cues <= 0 {
            missing_cues += 1;
        }
        let tk = title.trim().to_lowercase();
        let ak = artist.trim().to_lowercase();
        if !tk.is_empty() {
            *counts.entry((ak, tk)).or_insert(0) += 1;
        }
    }

    let duplicate_title_artist_groups = counts.values().filter(|&&c| c > 1).count();
    Ok(LibraryAudit {
        total_active,
        missing_bpm,
        missing_key,
        missing_genre,
        missing_cues,
        duplicate_title_artist_groups,
    })
}

pub fn parse_camelot(k: &str) -> Option<(u8, char)> {
    let s = k.trim().to_ascii_uppercase();
    if s.len() < 2 {
        return None;
    }
    let letter = s.chars().last()?;
    if letter != 'A' && letter != 'B' {
        return None;
    }
    let num: u8 = s[..s.len() - 1].parse().ok()?;
    if (1..=12).contains(&num) {
        Some((num, letter))
    } else {
        None
    }
}

pub fn keys_harmonic_compatible(a: &str, b: &str) -> bool {
    let Some((na, la)) = parse_camelot(a) else {
        return a.trim().eq_ignore_ascii_case(b.trim());
    };
    let Some((nb, lb)) = parse_camelot(b) else {
        return a.trim().eq_ignore_ascii_case(b.trim());
    };
    if na == nb && la == lb {
        return true;
    }
    if na == nb && la != lb {
        return true;
    }
    let prev = if na == 1 { 12 } else { na - 1 };
    let next = if na == 12 { 1 } else { na + 1 };
    la == lb && (nb == prev || nb == next)
}

/// Scores harmonic compatibility on the Camelot wheel (`0.0..=1.0`) with relation label.
pub fn camelot_compatibility_score(a: &str, b: &str) -> (f32, &'static str) {
    let ta = a.trim();
    let tb = b.trim();
    if ta.is_empty() || tb.is_empty() {
        return (0.50, "unknown_key");
    }
    let Some((na, la)) = parse_camelot(ta) else {
        return if ta.eq_ignore_ascii_case(tb) {
            (0.95, "exact_text_match")
        } else {
            (0.45, "non_camelot_mismatch")
        };
    };
    let Some((nb, lb)) = parse_camelot(tb) else {
        return (0.45, "non_camelot_mismatch");
    };
    if na == nb && la == lb {
        return (1.0, "exact_match");
    }
    if na == nb && la != lb {
        return (0.90, "relative_major_minor");
    }
    let prev = if na == 1 { 12 } else { na - 1 };
    let next = if na == 12 { 1 } else { na + 1 };
    if la == lb && nb == next {
        return (0.94, "energy_step_up");
    }
    if la == lb && nb == prev {
        return (0.91, "energy_step_down");
    }
    let plus2 = ((na + 1) % 12) + 1;
    if la == lb && nb == plus2 {
        return (0.72, "energy_boost_plus2");
    }
    if la != lb && (nb == prev || nb == next) {
        return (0.68, "diagonal_modulation");
    }
    (0.24, "harmonic_clash")
}

/// Checks standard DJ phrase boundaries (`Intro`, `Build`, `Drop`, `Breakdown`, `Outro`) & missing cues.
pub fn analyze_phrase_boundaries(cues: &[CueMarker], bpm: Option<f64>) -> PhraseBoundaryCheck {
    let mut has_intro = false;
    let mut has_build = false;
    let mut has_drop = false;
    let mut has_breakdown = false;
    let mut has_outro = false;

    let safe_bpm = bpm.unwrap_or(124.0).clamp(60.0, 220.0);
    let bar_ms = (60_000.0 / safe_bpm) * 4.0;

    for cue in cues {
        let label = cue.name.trim().to_ascii_lowercase();
        let mut matched_named = false;
        if label.contains("intro") || label.contains("start") || label.contains("mix in") {
            has_intro = true;
            matched_named = true;
        }
        if label.contains("build") || label.contains("rise") || label.contains("pre") {
            has_build = true;
            matched_named = true;
        }
        if label.contains("drop") || label.contains("chorus") || label.contains("peak") {
            has_drop = true;
            matched_named = true;
        }
        if label.contains("break") || label.contains("vocal") || label.contains("bridge") {
            has_breakdown = true;
            matched_named = true;
        }
        if label.contains("outro") || label.contains("mix out") || label.contains("end") {
            has_outro = true;
            matched_named = true;
        }
        if !matched_named {
            let bars = cue.pos_ms.max(0.0) / bar_ms;
            if bars < 8.0 {
                has_intro = true;
            } else if bars < 24.0 {
                has_build = true;
            } else if bars < 56.0 {
                has_drop = true;
            } else if bars < 88.0 {
                has_breakdown = true;
            } else {
                has_outro = true;
            }
        }
    }

    let mut missing_phrases = Vec::new();
    if !has_intro {
        missing_phrases.push("Intro".into());
    }
    if !has_build {
        missing_phrases.push("Build".into());
    }
    if !has_drop {
        missing_phrases.push("Drop".into());
    }
    if !has_breakdown {
        missing_phrases.push("Breakdown".into());
    }
    if !has_outro {
        missing_phrases.push("Outro".into());
    }

    let present = 5 - missing_phrases.len();
    let phrase_alignment_score = (present as f32) / 5.0;
    let phrase_ready = !cues.is_empty() && has_intro && (has_drop || has_outro);

    PhraseBoundaryCheck {
        cue_count: cues.len(),
        has_intro,
        has_build,
        has_drop,
        has_breakdown,
        has_outro,
        missing_phrases,
        phrase_alignment_score,
        phrase_ready,
    }
}

/// Derives on-device vocal/mid and bass/sub frequency-band density from metadata + optional DB metrics.
pub fn infer_spectral_profile(
    title: &str,
    _artist: &str,
    genre: &str,
    bpm: Option<f64>,
    comment: &str,
    vocal_override: Option<f32>,
    bass_override: Option<f32>,
) -> SpectralBandProfile {
    let text = format!("{title} {genre} {comment}").to_ascii_lowercase();
    let mut vocal = 0.35f32;
    let mut bass = 0.62f32;
    let mut sub = 0.58f32;
    let mut high = 0.55f32;

    if text.contains("vocal")
        || text.contains("acapella")
        || text.contains("sing")
        || text.contains("pop")
        || text.contains("soul")
        || text.contains("disco")
        || text.contains("garage")
    {
        vocal += 0.45;
    }
    if text.contains("dub")
        || text.contains("instrumental")
        || text.contains("tool")
        || text.contains("minimal")
        || text.contains("drum")
    {
        vocal -= 0.22;
    }
    if text.contains("techno")
        || text.contains("bass")
        || text.contains("sub")
        || text.contains("dnb")
        || text.contains("acid")
        || text.contains("tech house")
    {
        bass += 0.24;
        sub += 0.25;
    }
    if text.contains("ambient") || text.contains("acapella") || text.contains("pad") {
        bass -= 0.35;
        sub -= 0.40;
    }
    if let Some(b) = bpm {
        if b >= 132.0 {
            high += 0.12;
            bass += 0.08;
        } else if b <= 112.0 {
            sub += 0.08;
        }
    }

    let mut source = "on_device_metadata_heuristic".to_string();
    if let Some(v) = vocal_override {
        vocal = v;
        source = "sqlite_spectral_columns".into();
    }
    if let Some(b) = bass_override {
        bass = b;
        sub = (b * 0.94).clamp(0.0, 1.0);
        source = "sqlite_spectral_columns".into();
    }

    SpectralBandProfile {
        sub_bass_energy: sub.clamp(0.05, 1.0),
        bass_energy: bass.clamp(0.05, 1.0),
        vocal_mid_energy: vocal.clamp(0.05, 1.0),
        high_energy: high.clamp(0.05, 1.0),
        vocal_presence: vocal.clamp(0.05, 1.0),
        bass_density: bass.clamp(0.05, 1.0),
        source,
    }
}

/// Scores vocal (300 Hz - 3.5 kHz) and bass (20 - 250 Hz) clash risk for transitioning or mashing up two tracks.
pub fn score_frequency_bands(
    from: &SpectralBandProfile,
    to: &SpectralBandProfile,
) -> FrequencyBandCompatibility {
    let vocal_overlap = (from.vocal_presence * to.vocal_presence).clamp(0.0, 1.0);
    let bass_overlap = (from.bass_density * to.bass_density).clamp(0.0, 1.0);

    // High vocal overlap risks lyric collision unless ducked/stem-muted.
    let vocal_clash_risk = vocal_overlap;
    // Overlapping full basslines require a clean low-EQ swap at the phrase boundary.
    let bass_clash_risk = (bass_overlap * 0.85).clamp(0.0, 1.0);

    let vocal_band_score = (1.0 - vocal_clash_risk * 0.72).clamp(0.15, 1.0);
    let bass_band_score = (1.0 - bass_clash_risk * 0.55).clamp(0.20, 1.0);

    let recommended_eq_strategy = match (vocal_clash_risk > 0.42, bass_clash_risk > 0.45) {
        (true, true) => "stem_vocal_mute_plus_low_swap",
        (true, false) => "vocal_duck_3db_and_mid_carve",
        (false, true) => "phrase_locked_bass_swap_cut_a",
        (false, false) => "smooth_full_spectrum_blend",
    }
    .to_string();

    FrequencyBandCompatibility {
        vocal_clash_risk,
        bass_clash_risk,
        vocal_band_score,
        bass_band_score,
        recommended_eq_strategy,
    }
}

/// Generates an inspectable Mashup/Transition EQ + stem-gain curve preset across 8 bars.
pub fn build_mashup_curve_preset(
    from_id: i64,
    to_id: i64,
    from_label: &str,
    to_label: &str,
    band: &FrequencyBandCompatibility,
    harmonic_score: f32,
) -> MashupCurvePreset {
    let transition_bars = if band.vocal_clash_risk > 0.45 { 16 } else { 8 };
    let bass_swap_bar = (transition_bars as f32) * 0.5;
    let vocal_duck_db = if band.vocal_clash_risk > 0.42 {
        -9.0
    } else if band.vocal_clash_risk > 0.25 {
        -3.5
    } else {
        0.0
    };
    let hpf_sweep_hz = if band.bass_clash_risk > 0.45 {
        320.0
    } else {
        180.0
    };

    let points = vec![
        MashupCurvePoint {
            bar: 0.0,
            deck_a_bass: 1.0,
            deck_b_bass: 0.0,
            deck_a_vocal: 1.0,
            deck_b_vocal: 0.15,
            crossfader: -1.0,
        },
        MashupCurvePoint {
            bar: bass_swap_bar * 0.5,
            deck_a_bass: 0.90,
            deck_b_bass: 0.15,
            deck_a_vocal: if band.vocal_clash_risk > 0.42 { 0.65 } else { 0.90 },
            deck_b_vocal: if band.vocal_clash_risk > 0.42 { 0.35 } else { 0.60 },
            crossfader: -0.45,
        },
        MashupCurvePoint {
            bar: bass_swap_bar,
            deck_a_bass: 0.10,
            deck_b_bass: 0.95,
            deck_a_vocal: if band.vocal_clash_risk > 0.42 { 0.20 } else { 0.55 },
            deck_b_vocal: 0.90,
            crossfader: 0.0,
        },
        MashupCurvePoint {
            bar: transition_bars as f32,
            deck_a_bass: 0.0,
            deck_b_bass: 1.0,
            deck_a_vocal: 0.0,
            deck_b_vocal: 1.0,
            crossfader: 1.0,
        },
    ];

    let name = if harmonic_score >= 0.88 && band.vocal_clash_risk < 0.30 {
        format!("Harmonic Stem Lock ({} → {})", short_tag(from_label), short_tag(to_label))
    } else if band.vocal_clash_risk >= 0.42 {
        format!("Vocal Duck & Bass Swap ({} → {})", short_tag(from_label), short_tag(to_label))
    } else {
        format!("8-Bar Low Swap ({} → {})", short_tag(from_label), short_tag(to_label))
    };

    MashupCurvePreset {
        preset_id: format!("mashup-{from_id}-{to_id}"),
        name,
        transition_bars,
        bass_swap_bar,
        vocal_duck_db,
        hpf_sweep_hz,
        curve_points: points,
    }
}

fn short_tag(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= 18 {
        trimmed.to_string()
    } else {
        format!("{}...", trimmed.chars().take(15).collect::<String>())
    }
}

pub fn score_track_pair(
    from: &TrackSummary,
    from_spec: &SpectralBandProfile,
    from_phrase: &PhraseBoundaryCheck,
    to: &TrackSummary,
    to_spec: &SpectralBandProfile,
    to_phrase: &PhraseBoundaryCheck,
) -> SmartTransitionScore {
    let (harmonic_score, harmonic_relation) =
        camelot_compatibility_score(&from.key_text, &to.key_text);

    let bpm_a = from.bpm.unwrap_or(124.0).max(40.0);
    let bpm_b = to.bpm.unwrap_or(124.0).max(40.0);
    let bpm_delta = (bpm_b - bpm_a).abs();
    let tempo_score = (1.0 - (bpm_delta as f32 / 14.0)).clamp(0.10, 1.0);

    let band_compat = score_frequency_bands(from_spec, to_spec);
    let phrase_factor = 0.5 * (from_phrase.phrase_alignment_score + to_phrase.phrase_alignment_score);

    let overall_score = (harmonic_score * 0.38
        + tempo_score * 0.20
        + band_compat.vocal_band_score * 0.20
        + band_compat.bass_band_score * 0.14
        + phrase_factor * 0.08)
        .clamp(0.0, 1.0);

    let from_label = format!("{} - {}", from.artist, from.title);
    let to_label = format!("{} - {}", to.artist, to.title);
    let mashup_preset = build_mashup_curve_preset(
        from.id,
        to.id,
        &from_label,
        &to_label,
        &band_compat,
        harmonic_score,
    );

    SmartTransitionScore {
        from_id: from.id,
        to_id: to.id,
        from_label,
        to_label,
        overall_score,
        harmonic_score,
        harmonic_relation: harmonic_relation.into(),
        bpm_delta,
        tempo_score,
        band_compat,
        phrase_check_from: from_phrase.clone(),
        phrase_check_to: to_phrase.clone(),
        mashup_preset,
    }
}

pub(crate) fn load_track_cues_ro(conn: &Connection, record_id: i64) -> Vec<CueMarker> {
    let cue_cols = table_columns(conn, "cue");
    if cue_cols.is_empty() {
        return Vec::new();
    }
    let has = |c: &str| cue_cols.iter().any(|x| x == c);
    let pos_expr = if has("pos_ms") {
        "coalesce(pos_ms, 0.0)"
    } else if has("position") {
        "coalesce(position, 0.0)"
    } else {
        "0.0"
    };
    let name_expr = if has("name") {
        "coalesce(name, '')"
    } else if has("label") {
        "coalesce(label, '')"
    } else if has("comment") {
        "coalesce(comment, '')"
    } else {
        "''"
    };
    let kind_expr = if has("kind") {
        "coalesce(kind, 'cue')"
    } else if has("type") {
        "cast(coalesce(type, 'cue') as TEXT)"
    } else {
        "'cue'"
    };
    let sql = format!(
        "SELECT id, {name_expr}, {pos_expr}, {kind_expr}
         FROM cue WHERE record = ?1 ORDER BY {pos_expr} ASC, id ASC"
    );
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([record_id], |row| {
        Ok(CueMarker {
            id: row.get(0)?,
            name: row.get(1)?,
            pos_ms: row.get(2)?,
            kind: row.get(3)?,
        })
    }) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok).collect()
}

struct PlannedCandidate {
    summary: TrackSummary,
    spectral: SpectralBandProfile,
    phrase_check: PhraseBoundaryCheck,
}

fn load_smart_candidates_ro(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
) -> Result<Vec<PlannedCandidate>, String> {
    let conn = open_ro(db_path)?;
    let cols = table_columns(&conn, "record");
    let has = |c: &str| cols.iter().any(|x| x == c);

    let comment_expr = if has("comment") {
        "coalesce(r.comment, '')"
    } else {
        "''"
    };
    let vocal_expr = if has("vocal_density") {
        "r.vocal_density"
    } else if has("vocal_energy") {
        "r.vocal_energy"
    } else {
        "NULL"
    };
    let bass_expr = if has("bass_energy") {
        "r.bass_energy"
    } else if has("low_energy") {
        "r.low_energy"
    } else {
        "NULL"
    };

    let sql = format!(
        "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                coalesce(r.key_text, ''), coalesce(r.genre, ''),
                (SELECT count(*) FROM cue c WHERE c.record = r.id),
                {comment_expr}, {vocal_expr}, {bass_expr}
         FROM record r
         WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')
           AND r.bpm >= ?1 AND r.bpm <= ?2
         ORDER BY r.bpm ASC, r.id ASC"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Smart planner query failed: {e}"))?;
    let raw_rows: Vec<(TrackSummary, String, Option<f32>, Option<f32>)> = stmt
        .query_map([min_bpm, max_bpm], |row| {
            let vocal_opt: Option<f64> = row.get(8)?;
            let bass_opt: Option<f64> = row.get(9)?;
            Ok((
                TrackSummary {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    bpm: row.get(3)?,
                    key_text: row.get(4)?,
                    genre: row.get(5)?,
                    cue_count: row.get(6)?,
                },
                row.get::<_, String>(7)?,
                vocal_opt.map(|v| v as f32),
                bass_opt.map(|v| v as f32),
            ))
        })
        .map_err(|e| format!("Smart planner map failed: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let mut out = Vec::with_capacity(raw_rows.len());
    for (summary, comment, vocal_ov, bass_ov) in raw_rows {
        let cues = load_track_cues_ro(&conn, summary.id);
        let phrase_check = analyze_phrase_boundaries(&cues, summary.bpm);
        let spectral = infer_spectral_profile(
            &summary.title,
            &summary.artist,
            &summary.genre,
            summary.bpm,
            &comment,
            vocal_ov,
            bass_ov,
        );
        out.push(PlannedCandidate {
            summary,
            spectral,
            phrase_check,
        });
    }
    Ok(out)
}

/// Plans an on-device Smart Set optimizing Camelot harmony, BPM arc, vocal/bass compatibility, and phrase readiness.
pub fn plan_smart_set(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<SmartSetPlan, String> {
    let candidates = load_smart_candidates_ro(db_path, min_bpm, max_bpm)?;
    let target_limit = limit.max(1);
    let mut chosen: Vec<PlannedCandidate> = Vec::new();
    let mut used_ids = std::collections::HashSet::new();

    // Pick opener closest to start_key + lowest BPM with best phrase readiness.
    if let Some(opener) = candidates.iter().max_by(|a, b| {
        let (sa, _) = camelot_compatibility_score(start_key, &a.summary.key_text);
        let (sb, _) = camelot_compatibility_score(start_key, &b.summary.key_text);
        let wa = sa * 0.75 + a.phrase_check.phrase_alignment_score * 0.25;
        let wb = sb * 0.75 + b.phrase_check.phrase_alignment_score * 0.25;
        wa.total_cmp(&wb)
    }) {
        used_ids.insert(opener.summary.id);
        chosen.push(PlannedCandidate {
            summary: opener.summary.clone(),
            spectral: opener.spectral.clone(),
            phrase_check: opener.phrase_check.clone(),
        });
    }

    while chosen.len() < target_limit {
        let Some(prev) = chosen.last() else {
            break;
        };
        let next = candidates
            .iter()
            .filter(|c| !used_ids.contains(&c.summary.id))
            .max_by(|a, b| {
                let sa = score_track_pair(
                    &prev.summary,
                    &prev.spectral,
                    &prev.phrase_check,
                    &a.summary,
                    &a.spectral,
                    &a.phrase_check,
                )
                .overall_score;
                let sb = score_track_pair(
                    &prev.summary,
                    &prev.spectral,
                    &prev.phrase_check,
                    &b.summary,
                    &b.spectral,
                    &b.phrase_check,
                )
                .overall_score;
                sa.total_cmp(&sb)
            });
        let Some(picked) = next else {
            break;
        };
        used_ids.insert(picked.summary.id);
        chosen.push(PlannedCandidate {
            summary: picked.summary.clone(),
            spectral: picked.spectral.clone(),
            phrase_check: picked.phrase_check.clone(),
        });
    }

    let mut transitions = Vec::new();
    for pair in chosen.windows(2) {
        transitions.push(score_track_pair(
            &pair[0].summary,
            &pair[0].spectral,
            &pair[0].phrase_check,
            &pair[1].summary,
            &pair[1].spectral,
            &pair[1].phrase_check,
        ));
    }

    let average_compatibility = if transitions.is_empty() {
        1.0
    } else {
        transitions.iter().map(|t| t.overall_score).sum::<f32>() / (transitions.len() as f32)
    };
    let missing_cue_tracks = chosen.iter().filter(|c| c.phrase_check.cue_count == 0).count();
    let phrase_warning_tracks = chosen.iter().filter(|c| !c.phrase_check.phrase_ready).count();

    let tracks = chosen
        .into_iter()
        .enumerate()
        .map(|(idx, c)| SmartSetTrackEntry {
            slot: idx + 1,
            track: c.summary,
            spectral: c.spectral,
            phrase_check: c.phrase_check,
        })
        .collect();

    Ok(SmartSetPlan {
        start_key: start_key.to_string(),
        min_bpm,
        max_bpm,
        tracks,
        transitions,
        average_compatibility,
        missing_cue_tracks,
        phrase_warning_tracks,
    })
}

/// Finds top harmonic + vocal/bass-compatible Mashup pairs across the read-only library.
pub fn plan_mashup_pairs(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    limit: usize,
) -> Result<Vec<SmartTransitionScore>, String> {
    let candidates = load_smart_candidates_ro(db_path, min_bpm, max_bpm)?;
    let mut pairs = Vec::new();
    for i in 0..candidates.len() {
        for j in (i + 1)..candidates.len() {
            let a = &candidates[i];
            let b = &candidates[j];
            let sc = score_track_pair(
                &a.summary,
                &a.spectral,
                &a.phrase_check,
                &b.summary,
                &b.spectral,
                &b.phrase_check,
            );
            pairs.push(sc);
        }
    }
    pairs.sort_by(|x, y| y.overall_score.total_cmp(&x.overall_score));
    pairs.truncate(limit.max(1));
    Ok(pairs)
}

pub fn demo_smart_set_plan() -> SmartSetPlan {
    let (_, set) = demo_audit();
    let candidates: Vec<PlannedCandidate> = set
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let cues = if i == 1 {
                vec![
                    CueMarker { id: 1, name: "Intro".into(), pos_ms: 0.0, kind: "cue".into() },
                    CueMarker { id: 2, name: "Drop".into(), pos_ms: 30_000.0, kind: "cue".into() },
                ]
            } else {
                vec![
                    CueMarker { id: 1, name: "Intro".into(), pos_ms: 0.0, kind: "cue".into() },
                    CueMarker { id: 2, name: "Build".into(), pos_ms: 15_000.0, kind: "cue".into() },
                    CueMarker { id: 3, name: "Drop".into(), pos_ms: 31_000.0, kind: "cue".into() },
                    CueMarker { id: 4, name: "Breakdown".into(), pos_ms: 62_000.0, kind: "cue".into() },
                    CueMarker { id: 5, name: "Outro".into(), pos_ms: 93_000.0, kind: "cue".into() },
                ]
            };
            let comment = if i == 0 { "vocal hook" } else { "dub groove" };
            PlannedCandidate {
                summary: t.clone(),
                spectral: infer_spectral_profile(&t.title, &t.artist, &t.genre, t.bpm, comment, None, None),
                phrase_check: analyze_phrase_boundaries(&cues, t.bpm),
            }
        })
        .collect();

    let mut transitions = Vec::new();
    for pair in candidates.windows(2) {
        transitions.push(score_track_pair(
            &pair[0].summary,
            &pair[0].spectral,
            &pair[0].phrase_check,
            &pair[1].summary,
            &pair[1].spectral,
            &pair[1].phrase_check,
        ));
    }
    let avg = if transitions.is_empty() {
        1.0
    } else {
        transitions.iter().map(|t| t.overall_score).sum::<f32>() / (transitions.len() as f32)
    };
    let tracks = candidates
        .into_iter()
        .enumerate()
        .map(|(idx, c)| SmartSetTrackEntry {
            slot: idx + 1,
            track: c.summary,
            spectral: c.spectral,
            phrase_check: c.phrase_check,
        })
        .collect();

    SmartSetPlan {
        start_key: "8A".into(),
        min_bpm: 122.0,
        max_bpm: 128.0,
        tracks,
        transitions,
        average_compatibility: avg,
        missing_cue_tracks: 0,
        phrase_warning_tracks: 0,
    }
}

/// Builds a smooth Camelot-compatible BPM trajectory set from read-only Crate SQLite records.
pub fn build_camelot_set(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<GigProposal, String> {
    let conn = open_ro(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                    coalesce(r.key_text, ''), coalesce(r.genre, ''),
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')
               AND r.bpm >= ?1 AND r.bpm <= ?2
             ORDER BY r.bpm ASC, r.id ASC",
        )
        .map_err(|e| format!("Set builder query failed: {e}"))?;

    let candidates: Vec<TrackSummary> = stmt
        .query_map([min_bpm, max_bpm], |row| {
            Ok(TrackSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                bpm: row.get(3)?,
                key_text: row.get(4)?,
                genre: row.get(5)?,
                cue_count: row.get(6)?,
            })
        })
        .map_err(|e| format!("Set builder map failed: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let mut chosen = Vec::new();
    let mut used_ids = std::collections::HashSet::new();
    let mut current_key = start_key.trim().to_string();

    while chosen.len() < limit {
        let next = candidates.iter().find(|t| {
            !used_ids.contains(&t.id)
                && (current_key.is_empty()
                    || t.key_text.trim().is_empty()
                    || keys_harmonic_compatible(&current_key, &t.key_text))
        });
        let Some(picked) = next.or_else(|| candidates.iter().find(|t| !used_ids.contains(&t.id)))
        else {
            break;
        };
        used_ids.insert(picked.id);
        if !picked.key_text.trim().is_empty() {
            current_key = picked.key_text.clone();
        }
        chosen.push(picked.clone());
    }

    Ok(GigProposal {
        start_key: start_key.to_string(),
        min_bpm,
        max_bpm,
        tracks: chosen,
    })
}

pub fn search_tracks(db_path: &Path, query: &str, limit: usize) -> Result<Vec<TrackSummary>, String> {
    let conn = open_ro(db_path)?;
    let pattern = format!("%{}%", query.trim());
    let mut stmt = conn
        .prepare(
            "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                    coalesce(r.key_text, ''), coalesce(r.genre, ''),
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')
               AND (r.title LIKE ?1 OR r.artist LIKE ?1 OR r.genre LIKE ?1 OR r.key_text LIKE ?1)
             ORDER BY r.title COLLATE NOCASE ASC
             LIMIT ?2",
        )
        .map_err(|e| format!("Search query failed: {e}"))?;

    let rows = stmt
        .query_map(rusqlite::params![pattern, limit as i64], |row| {
            Ok(TrackSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                bpm: row.get(3)?,
                key_text: row.get(4)?,
                genre: row.get(5)?,
                cue_count: row.get(6)?,
            })
        })
        .map_err(|e| format!("Search map failed: {e}"))?;

    Ok(rows.filter_map(Result::ok).collect())
}

pub fn demo_audit() -> (LibraryAudit, GigProposal) {
    (
        LibraryAudit {
            total_active: 3311,
            missing_bpm: 14,
            missing_key: 28,
            missing_genre: 63,
            missing_cues: 112,
            duplicate_title_artist_groups: 7,
        },
        GigProposal {
            start_key: "8A".into(),
            min_bpm: 122.0,
            max_bpm: 128.0,
            tracks: vec![
                TrackSummary {
                    id: 1,
                    title: "Gabriel (Live Garage Mix)".into(),
                    artist: "Roy Davis Jr.".into(),
                    bpm: Some(122.0),
                    key_text: "8A".into(),
                    genre: "Deep House".into(),
                    cue_count: 4,
                },
                TrackSummary {
                    id: 2,
                    title: "Atmosphere".into(),
                    artist: "Kerri Chandler".into(),
                    bpm: Some(125.0),
                    key_text: "9A".into(),
                    genre: "Deep House".into(),
                    cue_count: 6,
                },
                TrackSummary {
                    id: 3,
                    title: "Raw Silk".into(),
                    artist: "Chris Stussy".into(),
                    bpm: Some(128.0),
                    key_text: "9B".into(),
                    genre: "Minimal / Deep Tech".into(),
                    cue_count: 5,
                },
            ],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_sample_db(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE record (
                id INTEGER PRIMARY KEY,
                title TEXT,
                artist TEXT,
                bpm REAL,
                key_text TEXT,
                genre TEXT,
                state TEXT
             );
             CREATE TABLE cue (
                id INTEGER PRIMARY KEY,
                record INTEGER NOT NULL,
                pos_ms REAL
             );
             INSERT INTO record (id, title, artist, bpm, key_text, genre, state) VALUES
                (1, 'Warmup Groove', 'Artist A', 120.0, '8A', 'House', 'ok'),
                (2, 'Peak Runner', 'Artist B', 124.0, '9A', 'Tech House', 'ok'),
                (3, 'Peak Runner', 'Artist B', 124.0, '9A', '', 'ok'),
                (4, 'No Tempo Track', 'Artist C', NULL, '', '', 'ok'),
                (5, 'Hidden Track', 'Artist D', 128.0, '10A', 'Techno', 'hidden');
             INSERT INTO cue (id, record, pos_ms) VALUES (1, 1, 1000.0);",
        )
        .unwrap();
    }

    #[test]
    fn read_only_audit_and_camelot_set_work_without_mutating_db() {
        let dir = std::env::temp_dir().join(format!("assist-ro-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("library.db");
        create_sample_db(&db);
        let before = std::fs::read(&db).unwrap();

        let audit = audit_library(&db).unwrap();
        assert_eq!(audit.total_active, 4);
        assert_eq!(audit.missing_bpm, 1);
        assert_eq!(audit.missing_key, 1);
        assert_eq!(audit.missing_genre, 2);
        assert_eq!(audit.missing_cues, 3);
        assert_eq!(audit.duplicate_title_artist_groups, 1);

        let set = build_camelot_set(&db, 118.0, 126.0, "8A", 3).unwrap();
        assert_eq!(set.tracks.len(), 3);
        assert_eq!(set.tracks[0].key_text, "8A");
        assert_eq!(set.tracks[1].key_text, "9A");

        assert_eq!(std::fs::read(&db).unwrap(), before, "read-only guarantee");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn smart_set_mashup_planner_scores_camelot_vocal_bass_and_phrases_read_only() {
        let dir = std::env::temp_dir().join(format!("assist-smart-set-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("library.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE record (
                id INTEGER PRIMARY KEY,
                title TEXT,
                artist TEXT,
                bpm REAL,
                key_text TEXT,
                genre TEXT,
                state TEXT,
                comment TEXT,
                vocal_density REAL,
                bass_energy REAL
             );
             CREATE TABLE cue (
                id INTEGER PRIMARY KEY,
                record INTEGER NOT NULL,
                name TEXT,
                pos_ms REAL
             );
             INSERT INTO record VALUES
                (1, 'Vocal Sunrise', 'DJ Alpha', 122.0, '8A', 'Vocal House', 'ok', 'big vocal hook', 0.88, 0.40),
                (2, 'Bassline Dub', 'DJ Beta', 124.0, '9A', 'Minimal Dub', 'ok', 'instrumental sub', 0.15, 0.85),
                (3, 'Second Vocal Anthem', 'DJ Gamma', 124.0, '8B', 'Pop House', 'ok', 'lead vocal', 0.90, 0.82),
                (4, 'Clashing Acid', 'DJ Delta', 126.0, '3A', 'Acid Techno', 'ok', 'hard bass', 0.10, 0.95);
             INSERT INTO cue VALUES
                (1, 1, 'Intro', 0.0),
                (2, 1, 'Build', 15000.0),
                (3, 1, 'Drop', 31000.0),
                (4, 1, 'Breakdown', 62000.0),
                (5, 1, 'Outro', 93000.0),
                (6, 2, 'Intro', 0.0),
                (7, 2, 'Drop', 30000.0);",
        )
        .unwrap();
        drop(conn);
        let before = std::fs::read(&db).unwrap();

        let (exact, rel_exact) = camelot_compatibility_score("8A", "8A");
        assert_eq!(exact, 1.0);
        assert_eq!(rel_exact, "exact_match");
        let (clash, rel_clash) = camelot_compatibility_score("8A", "3A");
        assert!(clash < 0.35 && rel_clash == "harmonic_clash");

        let plan = plan_smart_set(&db, 118.0, 128.0, "8A", 4).unwrap();
        assert_eq!(plan.tracks.len(), 4);
        assert_eq!(plan.tracks[0].track.id, 1);
        // Track 2 (9A, low vocal) complements Track 1 (8A, high vocal) better than Track 3 or Track 4
        assert_eq!(plan.tracks[1].track.id, 2);
        assert!(plan.tracks[0].phrase_check.phrase_ready);
        assert_eq!(plan.tracks[0].phrase_check.missing_phrases.len(), 0);
        // Track 3 and Track 4 have zero cues
        assert_eq!(plan.missing_cue_tracks, 2);
        assert!(plan.phrase_warning_tracks >= 2);
        assert_eq!(plan.transitions.len(), 3);
        assert!(plan.transitions[0].overall_score > plan.transitions[2].overall_score);
        assert!(!plan.transitions[0].mashup_preset.curve_points.is_empty());

        let pairs = plan_mashup_pairs(&db, 118.0, 128.0, 4).unwrap();
        assert!(!pairs.is_empty());
        // Vocal + Vocal/Bass pair (1 + 3) must detect vocal clash risk and recommend ducking/mute
        let vocal_pair = pairs
            .iter()
            .find(|p| (p.from_id == 1 && p.to_id == 3) || (p.from_id == 3 && p.to_id == 1))
            .unwrap();
        assert!(vocal_pair.band_compat.vocal_clash_risk > 0.6);
        assert!(vocal_pair.mashup_preset.vocal_duck_db < -5.0);

        assert_eq!(std::fs::read(&db).unwrap(), before, "read-only guarantee");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
