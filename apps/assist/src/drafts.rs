//! Autonomous Studio & Gig Co-Pilot draft generator pipelines (`V2-094` / `V2-095`).
//!
//! All pipelines open `library.db` strictly via `librarian::open_ro` (`SQLITE_OPEN_READ_ONLY`
//! + `PRAGMA query_only = ON`) and emit reviewable JSON diff drafts without mutating any DB or audio.

use crate::librarian::{self, keys_harmonic_compatible, TrackSummary};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

pub const ASSIST_DRAFT_SCHEMA: &str = "combine.assist.draft.v1";
pub const ASSIST_BUNDLE_SCHEMA: &str = "combine.assist.bundle.v1";
const TICKS_PER_BEAT: i64 = 960;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftPipelineKind {
    SetArcBuilder,
    SmartSetMashupPlanner,
    ForensicsTriage,
    TrellisLaneGenerator,
    MissingTrackDiagnostics,
}

impl DraftPipelineKind {
    pub const ALL: [Self; 5] = [
        Self::SetArcBuilder,
        Self::SmartSetMashupPlanner,
        Self::ForensicsTriage,
        Self::TrellisLaneGenerator,
        Self::MissingTrackDiagnostics,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SetArcBuilder => "Set Arc Builder",
            Self::SmartSetMashupPlanner => "Smart Set & Mashup",
            Self::ForensicsTriage => "Forensics & Ghost-Cues",
            Self::TrellisLaneGenerator => "Trellis Automation",
            Self::MissingTrackDiagnostics => "Missing-Track Diagnostics",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftOpDecision {
    #[default]
    Pending,
    Accepted,
    Rejected,
}

impl DraftOpDecision {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Accepted => "Accepted",
            Self::Rejected => "Rejected",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDiffEntry {
    pub field: String,
    pub current: String,
    pub proposed: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftDiffOp {
    pub op_id: String,
    pub target_table: String,
    pub target_id: i64,
    pub track_label: String,
    pub action: String,
    pub before: Value,
    pub after: Value,
    pub confidence: f32,
    pub rationale: String,
    #[serde(default)]
    pub decision: DraftOpDecision,
}

impl DraftDiffOp {
    /// Human-readable action badge for the UI (without raw snake_case dev names).
    pub fn action_display_label(&self) -> &'static str {
        match self.action.as_str() {
            "propose_set_slot" => "Set Slot",
            "propose_gig_order_slot" => "Gig Order",
            "propose_mashup_curve_preset" => "Mashup Curve",
            "flag_phrase_boundary_gap" => "Phrase Cue Check",
            "propose_ghost_cues_fill_empty" => "Fill Ghost Cues",
            "flag_spectral_forensics" => "Spectral Triage",
            "propose_trellis_lane" => "Automation Lane",
            "diagnose_missing_track" => "Missing File",
            "diagnose_incomplete_metadata" => "Metadata Gap",
            _ => "Proposal",
        }
    }

    /// Human-readable target subtitle for the UI (without raw SQLite table names).
    pub fn target_display_label(&self) -> String {
        let kind = match self.target_table.as_str() {
            "gig_item" => "Set Slot",
            "cue" => "Cue Track",
            "record" => "Library Track",
            "trellis_lane" => "Automation Lane",
            "mashup_preset" => "Mashup Pair",
            _ => "Item",
        };
        format!("{kind} #{}", self.target_id)
    }

    /// Toggles `target` decision (`Accepted` or `Rejected`), returning to `Pending` if already selected.
    pub fn toggle_decision(&mut self, target: DraftOpDecision) -> DraftOpDecision {
        self.decision = if self.decision == target {
            DraftOpDecision::Pending
        } else {
            target
        };
        self.decision
    }

    /// Extracts human-readable `Field | Current -> Proposed` rows from `before` and `after`.
    pub fn field_diffs(&self) -> Vec<FieldDiffEntry> {
        if let Value::Object(after_map) = &self.after {
            let mut rows = Vec::new();
            for (field, proposed_val) in after_map {
                let current = match self.before.get(field) {
                    Some(v) => format_diff_value(v),
                    None => "—".to_string(),
                };
                let proposed = format_diff_value(proposed_val);
                if current == proposed {
                    continue;
                }
                rows.push(FieldDiffEntry {
                    field: field.clone(),
                    current,
                    proposed,
                });
            }
            if !rows.is_empty() {
                return rows;
            }
        }
        vec![FieldDiffEntry {
            field: self.action.clone(),
            current: format_diff_value(&self.before),
            proposed: format_diff_value(&self.after),
        }]
    }
}

fn format_diff_value(val: &Value) -> String {
    match val {
        Value::Null => "—".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if n.is_i64() || n.is_u64() {
                    n.to_string()
                } else {
                    format!("{f:.1}")
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => {
            if s.is_empty() {
                "—".to_string()
            } else {
                s.clone()
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                "[]".to_string()
            } else if arr.iter().all(|v| v.is_string()) {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            } else if arr.iter().all(|v| v.is_object()) {
                let names: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string))
                    .collect();
                if !names.is_empty() {
                    format!("{} items ({})", arr.len(), names.join(", "))
                } else {
                    format!("{} items", arr.len())
                }
            } else {
                format!(
                    "[{}]",
                    arr.iter()
                        .map(format_diff_value)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{k}={}", format_diff_value(v)))
                .collect();
            parts.join(", ")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewableDiffDraft {
    pub schema: String,
    pub draft_id: String,
    pub pipeline: DraftPipelineKind,
    pub title: String,
    pub read_only_verified: bool,
    pub summary: String,
    pub operations: Vec<DraftDiffOp>,
    pub payload: Value,
}

impl ReviewableDiffDraft {
    pub fn toggle_op_decision(&mut self, op_id: &str, target: DraftOpDecision) -> Option<DraftOpDecision> {
        self.operations
            .iter_mut()
            .find(|op| op.op_id == op_id)
            .map(|op| op.toggle_decision(target))
    }

    pub fn set_all_decisions(&mut self, decision: DraftOpDecision) {
        for op in &mut self.operations {
            op.decision = decision;
        }
    }

    pub fn decision_counts(&self) -> (usize, usize, usize) {
        let mut accepted = 0;
        let mut rejected = 0;
        let mut pending = 0;
        for op in &self.operations {
            match op.decision {
                DraftOpDecision::Accepted => accepted += 1,
                DraftOpDecision::Rejected => rejected += 1,
                DraftOpDecision::Pending => pending += 1,
            }
        }
        (accepted, rejected, pending)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistDraftBundle {
    pub schema: String,
    pub db_path: String,
    pub read_only_enforced: bool,
    pub drafts: Vec<ReviewableDiffDraft>,
}

impl AssistDraftBundle {
    pub fn empty() -> Self {
        Self {
            schema: ASSIST_BUNDLE_SCHEMA.into(),
            db_path: String::new(),
            read_only_enforced: false,
            drafts: Vec::new(),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialize Assist draft bundle failed: {e}"))
    }

    pub fn accepted_summary_json(&self) -> Result<String, String> {
        let accepted_drafts: Vec<Value> = self
            .drafts
            .iter()
            .filter_map(|d| {
                let ops: Vec<&DraftDiffOp> = d
                    .operations
                    .iter()
                    .filter(|op| op.decision == DraftOpDecision::Accepted)
                    .collect();
                if ops.is_empty() {
                    None
                } else {
                    Some(json!({
                        "draft_id": d.draft_id,
                        "pipeline": d.pipeline,
                        "title": d.title,
                        "accepted_operations": ops,
                    }))
                }
            })
            .collect();
        serde_json::to_string_pretty(&json!({
            "schema": "combine.assist.accepted.v1",
            "db_path": self.db_path,
            "read_only_enforced": self.read_only_enforced,
            "accepted_drafts": accepted_drafts,
        }))
        .map_err(|e| format!("Serialize accepted drafts failed: {e}"))
    }
}

#[derive(Clone, Debug)]
struct ExtendedTrackRow {
    summary: TrackSummary,
    path: String,
    state: String,
    bitrate_kbps: Option<i64>,
    sample_rate: Option<i64>,
    lossless: Option<bool>,
    fake_lossless: Option<bool>,
    clipping_events: Option<i64>,
}

fn load_extended_tracks(db_path: &Path) -> Result<(bool, Vec<ExtendedTrackRow>), String> {
    let ro_ok = librarian::verify_read_only_enforcement(db_path)?;
    if !ro_ok {
        return Err("SQLITE_OPEN_READ_ONLY enforcement check failed".into());
    }
    let conn = librarian::open_ro(db_path)?;
    let cols = librarian::table_columns(&conn, "record");
    let has = |c: &str| cols.iter().any(|x| x == c);

    let path_expr = if has("path") {
        "coalesce(r.path, '')"
    } else if has("file_path") {
        "coalesce(r.file_path, '')"
    } else if has("location") {
        "coalesce(r.location, '')"
    } else {
        "''"
    };
    let bitrate_expr = if has("bitrate") {
        "r.bitrate"
    } else if has("bitrate_kbps") {
        "r.bitrate_kbps"
    } else {
        "NULL"
    };
    let sr_expr = if has("sample_rate") {
        "r.sample_rate"
    } else {
        "NULL"
    };
    let lossless_expr = if has("lossless") {
        "r.lossless"
    } else {
        "NULL"
    };
    let fake_expr = if has("fake_lossless") {
        "r.fake_lossless"
    } else {
        "NULL"
    };
    let clip_expr = if has("clipping_events") {
        "r.clipping_events"
    } else {
        "NULL"
    };

    let sql = format!(
        "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                coalesce(r.key_text, ''), coalesce(r.genre, ''),
                (SELECT count(*) FROM cue c WHERE c.record = r.id),
                {path_expr}, coalesce(r.state, 'ok'),
                {bitrate_expr}, {sr_expr}, {lossless_expr}, {fake_expr}, {clip_expr}
         FROM record r
         ORDER BY r.id ASC"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Extended track query failed: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            let lossless_int: Option<i64> = row.get(11)?;
            let fake_int: Option<i64> = row.get(12)?;
            Ok(ExtendedTrackRow {
                summary: TrackSummary {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    bpm: row.get(3)?,
                    key_text: row.get(4)?,
                    genre: row.get(5)?,
                    cue_count: row.get(6)?,
                },
                path: row.get(7)?,
                state: row.get(8)?,
                bitrate_kbps: row.get(9)?,
                sample_rate: row.get(10)?,
                lossless: lossless_int.map(|v| v != 0),
                fake_lossless: fake_int.map(|v| v != 0),
                clipping_events: row.get(13)?,
            })
        })
        .map_err(|e| format!("Extended track map failed: {e}"))?;

    Ok((ro_ok, rows.filter_map(Result::ok).collect()))
}

fn phase_label(idx: usize, total: usize, prev_bpm: Option<f64>, cur_bpm: Option<f64>) -> &'static str {
    if total <= 1 {
        return "Peak";
    }
    if total == 2 {
        return if idx == 0 { "Warmup" } else { "Peak" };
    }
    if total == 3 {
        return match idx {
            0 => "Warmup",
            1 => "Build",
            _ => match (prev_bpm, cur_bpm) {
                (Some(p), Some(c)) if c + 0.25 < p => "Cooldown",
                _ => "Peak",
            },
        };
    }
    let frac = idx as f32 / (total - 1) as f32;
    if frac < 0.25 {
        "Warmup"
    } else if frac < 0.55 {
        "Build"
    } else if frac < 0.82 {
        "Peak"
    } else {
        match (prev_bpm, cur_bpm) {
            (Some(p), Some(c)) if c + 0.25 < p => "Cooldown",
            _ => "Peak",
        }
    }
}

pub fn field_display_label(field: &str) -> String {
    match field {
        "slot" => "Slot".into(),
        "energy_phase" => "Phase".into(),
        "bpm" => "BPM".into(),
        "key" => "Key".into(),
        "harmonic_from_prev" => "Harmonic".into(),
        "gig_order" => "Gig Order".into(),
        "vocal_presence" => "Vocal".into(),
        "bass_density" => "Bass".into(),
        "compatibility" => "Compat".into(),
        "eq_strategy" => "EQ Plan".into(),
        "phrase_ready" => "Phrases".into(),
        "cue_count" => "Cues".into(),
        "missing_phrases" => "Missing".into(),
        "mashup_preset" => "Preset".into(),
        "transition_bars" => "Bars".into(),
        "bass_swap_bar" => "Bass Swap".into(),
        "vocal_duck_db" => "Vocal Duck".into(),
        "hpf_sweep_hz" => "HPF Hz".into(),
        "overall_score" => "Score".into(),
        "vocal_clash_risk" => "Vocal Clash".into(),
        "bass_clash_risk" => "Bass Clash".into(),
        "triage_status" => "Status".into(),
        "recommended_action" => "Action".into(),
        "suggested_action" => "Action".into(),
        "diagnostic" => "Diagnostic".into(),
        "rule" => "Rule".into(),
        "slots" => "Slots".into(),
        "flags" => "Flags".into(),
        "deck" => "Deck".into(),
        "element" => "Lane".into(),
        "mode" => "Mode".into(),
        "ticks" => "Ticks".into(),
        other => other.replace('_', " "),
    }
}

/// 1. Camelot & Energy Set Arc Builder draft pipeline.
pub fn generate_set_arc_draft(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<ReviewableDiffDraft, String> {
    let ro_ok = librarian::verify_read_only_enforcement(db_path)?;
    let set = librarian::build_camelot_set(db_path, min_bpm, max_bpm, start_key, limit.max(1))?;
    let total = set.tracks.len();
    let mut ops = Vec::with_capacity(total);
    let mut arc_slots = Vec::with_capacity(total);

    for (idx, t) in set.tracks.iter().enumerate() {
        let prev_bpm = idx.checked_sub(1).and_then(|p| set.tracks.get(p)).and_then(|p| p.bpm);
        let phase = phase_label(idx, total, prev_bpm, t.bpm);
        let prev_key = idx
            .checked_sub(1)
            .and_then(|p| set.tracks.get(p))
            .map(|p| p.key_text.as_str())
            .unwrap_or(start_key);
        let harmonic = if t.key_text.trim().is_empty() || prev_key.trim().is_empty() {
            true
        } else {
            keys_harmonic_compatible(prev_key, &t.key_text)
        };
        let conf = if harmonic { 0.94 } else { 0.68 };
        let label = format!("{} - {}", t.artist, t.title);
        ops.push(DraftDiffOp {
            op_id: format!("arc-slot-{:02}", idx + 1),
            target_table: "gig_item".into(),
            target_id: t.id,
            track_label: label.clone(),
            action: "propose_set_slot".into(),
            before: json!({ "slot": null, "energy_phase": null }),
            after: json!({
                "slot": idx + 1,
                "energy_phase": phase,
                "bpm": t.bpm,
                "key": t.key_text,
                "harmonic_from_prev": harmonic,
            }),
            confidence: conf,
            rationale: format!(
                "{phase} phase slot #{} ({:.1} BPM, key {}, harmonic={harmonic})",
                idx + 1,
                t.bpm.unwrap_or(0.0),
                if t.key_text.is_empty() { "—" } else { &t.key_text }
            ),
            decision: DraftOpDecision::Pending,
        });
        arc_slots.push(json!({
            "slot": idx + 1,
            "id": t.id,
            "title": t.title,
            "artist": t.artist,
            "bpm": t.bpm,
            "key": t.key_text,
            "phase": phase,
            "harmonic": harmonic,
        }));
    }

    let summary_arc = if total <= 3 {
        "Warmup → Build → Peak"
    } else {
        "Warmup → Build → Peak → Cooldown"
    };
    Ok(ReviewableDiffDraft {
        schema: ASSIST_DRAFT_SCHEMA.into(),
        draft_id: "draft-set-arc-01".into(),
        pipeline: DraftPipelineKind::SetArcBuilder,
        title: format!("Camelot Energy Set Arc ({start_key}, {min_bpm:.0}-{max_bpm:.0} BPM)"),
        read_only_verified: ro_ok,
        summary: format!(
            "{} tracks ordered across {summary_arc} arc from {start_key}",
            total
        ),
        operations: ops,
        payload: json!({
            "start_key": set.start_key,
            "min_bpm": set.min_bpm,
            "max_bpm": set.max_bpm,
            "arc_slots": arc_slots,
        }),
    })
}

/// 2. Ghost-Cue & Spectral Forensics Triage draft pipeline (Fill-Empty-Slots non-overwrite rule).
pub fn generate_forensics_triage_draft(db_path: &Path) -> Result<ReviewableDiffDraft, String> {
    let (ro_ok, rows) = load_extended_tracks(db_path)?;
    let mut ops = Vec::new();
    let mut ghost_cue_count = 0usize;
    let mut forensics_flags = 0usize;

    for row in &rows {
        if matches!(row.state.as_str(), "hidden" | "removed") {
            continue;
        }
        let label = format!("{} - {}", row.summary.artist, row.summary.title);

        if row.summary.cue_count == 0 {
            ghost_cue_count += 1;
            let bpm = row.summary.bpm.unwrap_or(124.0).max(60.0);
            let bar_ms = (60_000.0 / bpm) * 4.0;
            ops.push(DraftDiffOp {
                op_id: format!("ghost-cue-{}", row.summary.id),
                target_table: "cue".into(),
                target_id: row.summary.id,
                track_label: label.clone(),
                action: "propose_ghost_cues_fill_empty".into(),
                before: json!({ "cue_count": 0, "slots": [] }),
                after: json!({
                    "rule": "fill_empty_slots_only",
                    "slots": [
                        { "slot": 1, "name": "Intro", "pos_ms": 0.0 },
                        { "slot": 2, "name": "Build", "pos_ms": (bar_ms * 16.0).round() },
                        { "slot": 3, "name": "Drop", "pos_ms": (bar_ms * 32.0).round() },
                        { "slot": 4, "name": "Breakdown", "pos_ms": (bar_ms * 64.0).round() },
                        { "slot": 5, "name": "Outro", "pos_ms": (bar_ms * 96.0).round() },
                    ]
                }),
                confidence: 0.86,
                rationale: format!("Track has 0 cues; proposing 5 phrase Ghost-Cues at {bpm:.1} BPM (never overwrites existing cues)"),
                decision: DraftOpDecision::Pending,
            });
        }

        let mut issues = Vec::new();
        if row.fake_lossless == Some(true) {
            issues.push("fake_lossless_transcode");
        }
        if let Some(br) = row.bitrate_kbps {
            if br > 0 && br < 192 && row.lossless != Some(true) {
                issues.push("low_bitrate_under_192kbps");
            }
        }
        if let Some(sr) = row.sample_rate {
            if sr > 0 && sr < 44_100 {
                issues.push("low_sample_rate_under_44_1khz");
            }
        }
        if let Some(clips) = row.clipping_events {
            if clips > 0 {
                issues.push("intersample_clipping");
            }
        }
        if row.summary.bpm.is_none_or(|b| b <= 0.0) {
            issues.push("missing_bpm");
        }
        if row.summary.key_text.trim().is_empty() {
            issues.push("missing_key");
        }

        if !issues.is_empty() {
            forensics_flags += 1;
            ops.push(DraftDiffOp {
                op_id: format!("forensics-{}", row.summary.id),
                target_table: "record".into(),
                target_id: row.summary.id,
                track_label: label,
                action: "flag_spectral_forensics".into(),
                before: json!({
                    "bpm": row.summary.bpm,
                    "key": row.summary.key_text,
                    "bitrate_kbps": row.bitrate_kbps,
                    "fake_lossless": row.fake_lossless,
                    "clipping_events": row.clipping_events,
                }),
                after: json!({
                    "triage_status": "needs_review",
                    "flags": issues,
                    "recommended_action": "re-analyze spectral quality & metadata in Crate",
                }),
                confidence: 0.91,
                rationale: format!("Forensics flags: {}", issues.join(", ")),
                decision: DraftOpDecision::Pending,
            });
        }
    }

    Ok(ReviewableDiffDraft {
        schema: ASSIST_DRAFT_SCHEMA.into(),
        draft_id: "draft-forensics-02".into(),
        pipeline: DraftPipelineKind::ForensicsTriage,
        title: "Ghost-Cue & Spectral Forensics Triage".into(),
        read_only_verified: ro_ok,
        summary: format!(
            "{ghost_cue_count} Ghost-Cue fill proposals + {forensics_flags} spectral/metadata forensics triage flags"
        ),
        operations: ops,
        payload: json!({
            "ghost_cue_proposals": ghost_cue_count,
            "forensics_flags": forensics_flags,
        }),
    })
}

/// 3. Trellis BeatTick Automation Lane Generator draft pipeline.
pub fn generate_trellis_lane_draft(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<ReviewableDiffDraft, String> {
    let ro_ok = librarian::verify_read_only_enforcement(db_path)?;
    let set = librarian::build_camelot_set(db_path, min_bpm, max_bpm, start_key, limit.max(1))?;
    let avg_bpm = if set.tracks.is_empty() {
        124.0
    } else {
        let sum: f64 = set.tracks.iter().filter_map(|t| t.bpm).sum();
        let cnt = set.tracks.iter().filter_map(|t| t.bpm).count().max(1) as f64;
        if sum > 0.0 { sum / cnt } else { 124.0 }
    };

    let mut lanes = Vec::new();
    let mut ops = Vec::new();
    let transition_count = set.tracks.len().saturating_sub(1).max(1);

    for i in 0..transition_count {
        let deck = (i % 2) as u8;
        let base_beat = (i as i64) * 32;
        let start_tick = base_beat * TICKS_PER_BEAT;
        let mid_tick = (base_beat + 4) * TICKS_PER_BEAT;
        let end_tick = (base_beat + 8) * TICKS_PER_BEAT;

        let to_anchor = |t: i64| -> u64 {
            ((t as f64 / TICKS_PER_BEAT as f64) * (60.0 / avg_bpm.max(1.0)) * 48_000.0).round()
                as u64
        };

        let lane_json = json!({
            "id": i + 1,
            "deck": deck,
            "element": "Filter",
            "mode": "overlay",
            "events": [
                { "tick": start_tick, "audio_frame_anchor": to_anchor(start_tick), "value": 0.50, "shape": "Linear" },
                { "tick": mid_tick, "audio_frame_anchor": to_anchor(mid_tick), "value": 0.24, "shape": "Linear" },
                { "tick": end_tick, "audio_frame_anchor": to_anchor(end_tick), "value": 0.50, "shape": "Step" },
            ]
        });
        let label = set
            .tracks
            .get(i)
            .map(|t| format!("{} → next (Deck {})", t.title, (b'A' + deck) as char))
            .unwrap_or_else(|| format!("Transition {} (Deck {})", i + 1, (b'A' + deck) as char));

        ops.push(DraftDiffOp {
            op_id: format!("trellis-lane-{:02}", i + 1),
            target_table: "trellis_lane".into(),
            target_id: (i + 1) as i64,
            track_label: label,
            action: "propose_trellis_lane".into(),
            before: json!(null),
            after: lane_json.clone(),
            confidence: 0.89,
            rationale: format!(
                "8-beat BeatTick FilterSweep overlay at beat {}..{} ({avg_bpm:.1} BPM)",
                base_beat,
                base_beat + 8
            ),
            decision: DraftOpDecision::Pending,
        });
        lanes.push(lane_json);
    }

    let trellis_project = json!({
        "name": format!("Assist Draft Set Lanes ({start_key})"),
        "bpm": avg_bpm,
        "bars": (transition_count as u32) * 8,
        "lanes": lanes,
    });

    Ok(ReviewableDiffDraft {
        schema: ASSIST_DRAFT_SCHEMA.into(),
        draft_id: "draft-trellis-03".into(),
        pipeline: DraftPipelineKind::TrellisLaneGenerator,
        title: "Trellis BeatTick Automation Lanes".into(),
        read_only_verified: ro_ok,
        summary: format!(
            "Generated {} BeatTick overlay filter-sweep lanes @ {:.1} BPM",
            ops.len(),
            avg_bpm
        ),
        operations: ops,
        payload: trellis_project,
    })
}

/// 4. Missing-Track Diagnostics draft pipeline.
pub fn generate_missing_track_diagnostics_draft(
    db_path: &Path,
) -> Result<ReviewableDiffDraft, String> {
    let (ro_ok, rows) = load_extended_tracks(db_path)?;
    let mut ops = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut missing_files = 0usize;
    let mut metadata_stubs = 0usize;

    for row in &rows {
        let label = if row.summary.title.trim().is_empty() {
            format!("Record #{}", row.summary.id)
        } else {
            format!("{} - {}", row.summary.artist, row.summary.title)
        };
        let p = row.path.trim();
        let file_missing = !p.is_empty() && !Path::new(p).is_file();
        let dup_path = !p.is_empty() && !seen_paths.insert(p.to_ascii_lowercase());
        let bad_state = matches!(row.state.as_str(), "missing" | "broken");
        let missing_meta =
            row.summary.title.trim().is_empty() || row.summary.artist.trim().is_empty();

        if file_missing || bad_state || dup_path {
            missing_files += 1;
            ops.push(DraftDiffOp {
                op_id: format!("diag-missing-{}", row.summary.id),
                target_table: "record".into(),
                target_id: row.summary.id,
                track_label: label,
                action: "diagnose_missing_track".into(),
                before: json!({
                    "path": row.path,
                    "state": row.state,
                }),
                after: json!({
                    "diagnostic": if file_missing { "file_not_found_on_disk" } else if dup_path { "duplicate_file_path" } else { "state_flagged_missing" },
                    "suggested_action": "relink_audio_file_or_mark_hidden",
                    "mutated_source_audio": false,
                }),
                confidence: 0.96,
                rationale: if file_missing {
                    format!("Audio path not found on disk: {p}")
                } else if dup_path {
                    format!("Duplicate library path detected: {p}")
                } else {
                    format!("Record state is '{}'", row.state)
                },
                decision: DraftOpDecision::Pending,
            });
        } else if missing_meta {
            metadata_stubs += 1;
            ops.push(DraftDiffOp {
                op_id: format!("diag-meta-{}", row.summary.id),
                target_table: "record".into(),
                target_id: row.summary.id,
                track_label: label,
                action: "diagnose_incomplete_metadata".into(),
                before: json!({
                    "title": row.summary.title,
                    "artist": row.summary.artist,
                }),
                after: json!({
                    "diagnostic": "missing_title_or_artist",
                    "suggested_action": "run_crate_tag_inspect",
                }),
                confidence: 0.88,
                rationale: "Track is missing title or artist metadata".into(),
                decision: DraftOpDecision::Pending,
            });
        }
    }

    Ok(ReviewableDiffDraft {
        schema: ASSIST_DRAFT_SCHEMA.into(),
        draft_id: "draft-missing-tracks-04".into(),
        pipeline: DraftPipelineKind::MissingTrackDiagnostics,
        title: "Missing-Track & Broken-Path Diagnostics".into(),
        read_only_verified: ro_ok,
        summary: format!(
            "{missing_files} missing/broken path diagnostics + {metadata_stubs} incomplete metadata stubs"
        ),
        operations: ops,
        payload: json!({
            "missing_or_broken": missing_files,
            "metadata_stubs": metadata_stubs,
        }),
    })
}

/// 1b. On-device Smart Set & Mashup Planner (Camelot + vocal/bass bands + phrase boundary check).
pub fn generate_smart_set_mashup_draft(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<ReviewableDiffDraft, String> {
    let ro_ok = librarian::verify_read_only_enforcement(db_path)?;
    let plan = librarian::plan_smart_set(db_path, min_bpm, max_bpm, start_key, limit.max(2))?;
    let pairs = librarian::plan_mashup_pairs(db_path, min_bpm, max_bpm, 4)?;
    let mut ops = Vec::new();
    let mut gig_order = Vec::new();
    let mut mashup_presets = Vec::new();

    for (idx, entry) in plan.tracks.iter().enumerate() {
        let t = &entry.track;
        let label = format!("{} - {}", t.artist, t.title);
        let transition_score = if idx == 0 {
            1.0
        } else {
            plan.transitions
                .get(idx - 1)
                .map(|tr| tr.overall_score)
                .unwrap_or(0.5)
        };
        let eq_hint = if idx == 0 {
            "opener_full_spectrum".to_string()
        } else {
            plan.transitions
                .get(idx - 1)
                .map(|tr| tr.band_compat.recommended_eq_strategy.clone())
                .unwrap_or_else(|| "smooth_full_spectrum_blend".into())
        };
        ops.push(DraftDiffOp {
            op_id: format!("smart-gig-{:02}", entry.slot),
            target_table: "gig_item".into(),
            target_id: t.id,
            track_label: label.clone(),
            action: "propose_gig_order_slot".into(),
            before: json!({
                "gig_order": null,
                "cue_count": entry.phrase_check.cue_count,
                "phrase_ready": entry.phrase_check.phrase_ready,
            }),
            after: json!({
                "gig_order": entry.slot,
                "bpm": t.bpm,
                "key": t.key_text,
                "vocal_presence": format!("{:.0}%", entry.spectral.vocal_presence * 100.0),
                "bass_density": format!("{:.0}%", entry.spectral.bass_density * 100.0),
                "compatibility": format!("{:.0}%", transition_score * 100.0),
                "eq_strategy": eq_hint,
                "phrase_ready": entry.phrase_check.phrase_ready,
            }),
            confidence: transition_score.clamp(0.4, 0.99),
            rationale: format!(
                "Gig Order #{}: {} @ {:.1} BPM ({}) · compat {:.0}% · {} cues",
                entry.slot,
                t.key_text,
                t.bpm.unwrap_or(0.0),
                eq_hint,
                transition_score * 100.0,
                entry.phrase_check.cue_count
            ),
            decision: DraftOpDecision::Pending,
        });

        gig_order.push(json!({
            "slot": entry.slot,
            "id": t.id,
            "title": t.title,
            "artist": t.artist,
            "bpm": t.bpm,
            "key": t.key_text,
            "vocal_presence": entry.spectral.vocal_presence,
            "bass_density": entry.spectral.bass_density,
            "phrase_ready": entry.phrase_check.phrase_ready,
            "missing_phrases": entry.phrase_check.missing_phrases,
        }));

        if !entry.phrase_check.phrase_ready || entry.phrase_check.cue_count == 0 {
            ops.push(DraftDiffOp {
                op_id: format!("smart-phrase-{}", t.id),
                target_table: "cue".into(),
                target_id: t.id,
                track_label: label,
                action: "flag_phrase_boundary_gap".into(),
                before: json!({
                    "cue_count": entry.phrase_check.cue_count,
                    "missing_phrases": entry.phrase_check.missing_phrases,
                }),
                after: json!({
                    "phrase_check": "needs_phrase_cues",
                    "missing_phrases": entry.phrase_check.missing_phrases,
                    "suggested_rule": "fill_empty_phrase_slots",
                }),
                confidence: 0.93,
                rationale: format!(
                    "Track has {} cues; missing phrase boundaries: {}",
                    entry.phrase_check.cue_count,
                    entry.phrase_check.missing_phrases.join(", ")
                ),
                decision: DraftOpDecision::Pending,
            });
        }
    }

    for (idx, tr) in plan.transitions.iter().chain(pairs.iter().take(2)).enumerate() {
        let preset = &tr.mashup_preset;
        ops.push(DraftDiffOp {
            op_id: format!("smart-mashup-{:02}-{}", idx + 1, preset.preset_id),
            target_table: "mashup_preset".into(),
            target_id: tr.from_id,
            track_label: format!("{} → {}", tr.from_label, tr.to_label),
            action: "propose_mashup_curve_preset".into(),
            before: json!({
                "mashup_preset": null,
                "harmonic_relation": tr.harmonic_relation,
                "vocal_clash_risk": format!("{:.0}%", tr.band_compat.vocal_clash_risk * 100.0),
                "bass_clash_risk": format!("{:.0}%", tr.band_compat.bass_clash_risk * 100.0),
            }),
            after: json!({
                "mashup_preset": preset.name,
                "transition_bars": preset.transition_bars,
                "bass_swap_bar": preset.bass_swap_bar,
                "vocal_duck_db": preset.vocal_duck_db,
                "hpf_sweep_hz": preset.hpf_sweep_hz,
                "eq_strategy": tr.band_compat.recommended_eq_strategy,
                "overall_score": format!("{:.0}%", tr.overall_score * 100.0),
            }),
            confidence: tr.overall_score.clamp(0.4, 0.99),
            rationale: format!(
                "{} ({:.0}% harmonic, vocal clash {:.0}%, bass clash {:.0}%)",
                tr.band_compat.recommended_eq_strategy,
                tr.harmonic_score * 100.0,
                tr.band_compat.vocal_clash_risk * 100.0,
                tr.band_compat.bass_clash_risk * 100.0,
            ),
            decision: DraftOpDecision::Pending,
        });
        mashup_presets.push(json!(preset));
    }

    Ok(ReviewableDiffDraft {
        schema: ASSIST_DRAFT_SCHEMA.into(),
        draft_id: "draft-smart-set-mashup-01b".into(),
        pipeline: DraftPipelineKind::SmartSetMashupPlanner,
        title: format!("Smart Set & Mashup Planner ({start_key}, {min_bpm:.0}-{max_bpm:.0} BPM)"),
        read_only_verified: ro_ok,
        summary: format!(
            "{} Gig Order tracks · avg compat {:.0}% · {} missing-cue tracks · {} Mashup curve presets",
            plan.tracks.len(),
            plan.average_compatibility * 100.0,
            plan.missing_cue_tracks,
            mashup_presets.len()
        ),
        operations: ops,
        payload: json!({
            "gig_order": gig_order,
            "mashup_presets": mashup_presets,
            "transitions": plan.transitions,
            "missing_cue_tracks": plan.missing_cue_tracks,
            "phrase_warning_tracks": plan.phrase_warning_tracks,
        }),
    })
}

pub fn generate_all_drafts(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<AssistDraftBundle, String> {
    let ro_ok = librarian::verify_read_only_enforcement(db_path)?;
    let drafts = vec![
        generate_set_arc_draft(db_path, min_bpm, max_bpm, start_key, limit)?,
        generate_smart_set_mashup_draft(db_path, min_bpm, max_bpm, start_key, limit)?,
        generate_forensics_triage_draft(db_path)?,
        generate_trellis_lane_draft(db_path, min_bpm, max_bpm, start_key, limit)?,
        generate_missing_track_diagnostics_draft(db_path)?,
    ];
    Ok(AssistDraftBundle {
        schema: ASSIST_BUNDLE_SCHEMA.into(),
        db_path: db_path.display().to_string(),
        read_only_enforced: ro_ok,
        drafts,
    })
}

pub fn demo_draft_bundle() -> AssistDraftBundle {
    let (_audit, set) = librarian::demo_audit();
    let arc_ops: Vec<DraftDiffOp> = set
        .tracks
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            let prev_bpm = idx
                .checked_sub(1)
                .and_then(|p| set.tracks.get(p))
                .and_then(|p| p.bpm);
            let phase = phase_label(idx, set.tracks.len(), prev_bpm, t.bpm);
            DraftDiffOp {
                op_id: format!("arc-slot-{:02}", idx + 1),
                target_table: "gig_item".into(),
                target_id: t.id,
                track_label: format!("{} - {}", t.artist, t.title),
                action: "propose_set_slot".into(),
                before: json!({ "slot": null }),
                after: json!({
                    "slot": idx + 1,
                    "energy_phase": phase,
                    "bpm": t.bpm,
                    "key": t.key_text,
                }),
                confidence: 0.94,
                rationale: format!(
                    "{phase} phase slot #{} ({:.1} BPM, {})",
                    idx + 1,
                    t.bpm.unwrap_or(0.0),
                    t.key_text
                ),
                decision: DraftOpDecision::Pending,
            }
        })
        .collect();

    let forensics_ops = vec![
        DraftDiffOp {
            op_id: "ghost-cue-104".into(),
            target_table: "cue".into(),
            target_id: 104,
            track_label: "Chris Stussy - All Night Long".into(),
            action: "propose_ghost_cues_fill_empty".into(),
            before: json!({ "cue_count": 0 }),
            after: json!({ "rule": "fill_empty_slots_only", "slots": ["Intro", "Build", "Drop", "Breakdown", "Outro"] }),
            confidence: 0.87,
            rationale: "0 cues detected; Fill-Empty-Slots Ghost-Cue preview ready".into(),
            decision: DraftOpDecision::Pending,
        },
        DraftDiffOp {
            op_id: "forensics-108".into(),
            target_table: "record".into(),
            target_id: 108,
            track_label: "Bootleg Edit - Club Dub".into(),
            action: "flag_spectral_forensics".into(),
            before: json!({ "bitrate_kbps": 128, "fake_lossless": true }),
            after: json!({ "triage_status": "needs_review", "flags": ["fake_lossless_transcode", "low_bitrate_under_192kbps"] }),
            confidence: 0.93,
            rationale: "Spectral cutoff at 16 kHz inside lossless container".into(),
            decision: DraftOpDecision::Pending,
        },
    ];

    let trellis_ops = vec![DraftDiffOp {
        op_id: "trellis-lane-01".into(),
        target_table: "trellis_lane".into(),
        target_id: 1,
        track_label: "Roy Davis Jr. → Kerri Chandler (Deck A)".into(),
        action: "propose_trellis_lane".into(),
        before: json!(null),
        after: json!({ "deck": 0, "element": "Filter", "mode": "overlay", "ticks": [0, 3840, 7680] }),
        confidence: 0.89,
        rationale: "8-beat BeatTick FilterSweep transition curve (124.0 BPM)".into(),
        decision: DraftOpDecision::Pending,
    }];

    let missing_ops = vec![DraftDiffOp {
        op_id: "diag-missing-212".into(),
        target_table: "record".into(),
        target_id: 212,
        track_label: "Vault Unreleased - Test Dub".into(),
        action: "diagnose_missing_track".into(),
        before: json!({ "path": "D:\\ExternalUSB\\Vault\\TestDub.flac", "state": "ok" }),
        after: json!({ "diagnostic": "file_not_found_on_disk", "suggested_action": "relink_audio_file_or_mark_hidden" }),
        confidence: 0.96,
        rationale: "Audio path missing on disk; read-only diagnostic emitted".into(),
        decision: DraftOpDecision::Pending,
    }];

    let smart_plan = librarian::demo_smart_set_plan();
    let mut smart_ops = Vec::new();
    for entry in &smart_plan.tracks {
        let t = &entry.track;
        smart_ops.push(DraftDiffOp {
            op_id: format!("smart-gig-{:02}", entry.slot),
            target_table: "gig_item".into(),
            target_id: t.id,
            track_label: format!("{} - {}", t.artist, t.title),
            action: "propose_gig_order_slot".into(),
            before: json!({
                "gig_order": null,
                "cue_count": entry.phrase_check.cue_count,
                "phrase_ready": entry.phrase_check.phrase_ready,
            }),
            after: json!({
                "gig_order": entry.slot,
                "bpm": t.bpm,
                "key": t.key_text,
                "vocal_presence": format!("{:.0}%", entry.spectral.vocal_presence * 100.0),
                "bass_density": format!("{:.0}%", entry.spectral.bass_density * 100.0),
                "phrase_ready": entry.phrase_check.phrase_ready,
            }),
            confidence: 0.92,
            rationale: format!(
                "Smart Gig Order #{} ({:.1} BPM, {}, vocal {:.0}%, bass {:.0}%)",
                entry.slot,
                t.bpm.unwrap_or(0.0),
                t.key_text,
                entry.spectral.vocal_presence * 100.0,
                entry.spectral.bass_density * 100.0,
            ),
            decision: DraftOpDecision::Pending,
        });
    }
    for (idx, tr) in smart_plan.transitions.iter().enumerate() {
        smart_ops.push(DraftDiffOp {
            op_id: format!("smart-mashup-{:02}-{}", idx + 1, tr.mashup_preset.preset_id),
            target_table: "mashup_preset".into(),
            target_id: tr.from_id,
            track_label: format!("{} → {}", tr.from_label, tr.to_label),
            action: "propose_mashup_curve_preset".into(),
            before: json!({
                "mashup_preset": null,
                "vocal_clash_risk": format!("{:.0}%", tr.band_compat.vocal_clash_risk * 100.0),
                "bass_clash_risk": format!("{:.0}%", tr.band_compat.bass_clash_risk * 100.0),
            }),
            after: json!({
                "mashup_preset": tr.mashup_preset.name,
                "transition_bars": tr.mashup_preset.transition_bars,
                "bass_swap_bar": tr.mashup_preset.bass_swap_bar,
                "vocal_duck_db": tr.mashup_preset.vocal_duck_db,
                "eq_strategy": tr.band_compat.recommended_eq_strategy,
                "overall_score": format!("{:.0}%", tr.overall_score * 100.0),
            }),
            confidence: tr.overall_score,
            rationale: format!(
                "Camelot {} ({:.0}%) + {}",
                tr.harmonic_relation,
                tr.harmonic_score * 100.0,
                tr.band_compat.recommended_eq_strategy
            ),
            decision: DraftOpDecision::Pending,
        });
    }

    AssistDraftBundle {
        schema: ASSIST_BUNDLE_SCHEMA.into(),
        db_path: "demo://library.db".into(),
        read_only_enforced: true,
        drafts: vec![
            ReviewableDiffDraft {
                schema: ASSIST_DRAFT_SCHEMA.into(),
                draft_id: "draft-set-arc-01".into(),
                pipeline: DraftPipelineKind::SetArcBuilder,
                title: "Camelot Energy Set Arc (8A, 122-128 BPM)".into(),
                read_only_verified: true,
                summary: "3 tracks ordered across Warmup (122 BPM) → Build (125 BPM) → Peak (128 BPM) from 8A".into(),
                operations: arc_ops,
                payload: json!({ "start_key": "8A" }),
            },
            ReviewableDiffDraft {
                schema: ASSIST_DRAFT_SCHEMA.into(),
                draft_id: "draft-smart-set-mashup-01b".into(),
                pipeline: DraftPipelineKind::SmartSetMashupPlanner,
                title: "Smart Set & Mashup Planner (8A, 120-126 BPM)".into(),
                read_only_verified: true,
                summary: format!(
                    "{} Gig Order slots · avg compat {:.0}% · {} Mashup curve presets",
                    smart_plan.tracks.len(),
                    smart_plan.average_compatibility * 100.0,
                    smart_plan.transitions.len()
                ),
                operations: smart_ops,
                payload: json!(smart_plan),
            },
            ReviewableDiffDraft {
                schema: ASSIST_DRAFT_SCHEMA.into(),
                draft_id: "draft-forensics-02".into(),
                pipeline: DraftPipelineKind::ForensicsTriage,
                title: "Ghost-Cue & Spectral Forensics Triage".into(),
                read_only_verified: true,
                summary: "1 Ghost-Cue fill proposal + 1 spectral forensics triage flag".into(),
                operations: forensics_ops,
                payload: json!({ "ghost_cue_proposals": 1, "forensics_flags": 1 }),
            },
            ReviewableDiffDraft {
                schema: ASSIST_DRAFT_SCHEMA.into(),
                draft_id: "draft-trellis-03".into(),
                pipeline: DraftPipelineKind::TrellisLaneGenerator,
                title: "Trellis BeatTick Automation Lanes".into(),
                read_only_verified: true,
                summary: "1 BeatTick overlay filter-sweep lane @ 124.0 BPM".into(),
                operations: trellis_ops,
                payload: json!({ "bpm": 124.0 }),
            },
            ReviewableDiffDraft {
                schema: ASSIST_DRAFT_SCHEMA.into(),
                draft_id: "draft-missing-tracks-04".into(),
                pipeline: DraftPipelineKind::MissingTrackDiagnostics,
                title: "Missing-Track & Broken-Path Diagnostics".into(),
                read_only_verified: true,
                summary: "1 missing file diagnostic emitted without DB mutation".into(),
                operations: missing_ops,
                payload: json!({ "missing_or_broken": 1 }),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn create_rich_scratch_db(dir: &Path) -> std::path::PathBuf {
        let db = dir.join("library.db");
        let existing_wav = dir.join("existing_track.wav");
        std::fs::write(&existing_wav, b"RIFF0000WAVE").unwrap();
        let missing_wav = dir.join("does_not_exist.flac");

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
                path TEXT,
                bitrate INTEGER,
                lossless INTEGER,
                fake_lossless INTEGER,
                clipping_events INTEGER
             );
             CREATE TABLE cue (
                id INTEGER PRIMARY KEY,
                record INTEGER NOT NULL,
                pos_ms REAL
             );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO record VALUES (1, 'Warmup Groove', 'Artist A', 120.0, '8A', 'House', 'ok', ?1, 1411, 1, 0, 0)",
            [existing_wav.to_string_lossy().as_ref()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO record VALUES (2, 'Peak Runner', 'Artist B', 124.0, '9A', 'Tech House', 'ok', ?1, 128, 0, 1, 3)",
            [missing_wav.to_string_lossy().as_ref()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO record VALUES (3, 'Cooldown Dub', 'Artist C', 126.0, '9B', 'Minimal', 'ok', ?1, 320, 0, 0, 0)",
            [existing_wav.to_string_lossy().as_ref()],
        )
        .unwrap();
        conn.execute("INSERT INTO cue VALUES (1, 1, 1000.0)", [])
            .unwrap();
        db
    }

    #[test]
    fn read_only_enforcement_blocks_sql_writes_and_all_four_draft_pipelines_leave_db_untouched() {
        let dir = std::env::temp_dir().join(format!("assist-drafts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = create_rich_scratch_db(&dir);
        let before = std::fs::read(&db).unwrap();

        // 1. Direct proof that SQLITE_OPEN_READ_ONLY + query_only=ON blocks writes
        assert!(librarian::verify_read_only_enforcement(&db).unwrap());
        let ro_conn = librarian::open_ro(&db).unwrap();
        assert!(ro_conn
            .execute("INSERT INTO record (id, title) VALUES (999, 'Mutate')", [])
            .is_err());
        assert!(ro_conn
            .execute("UPDATE record SET title = 'Hacked' WHERE id = 1", [])
            .is_err());
        drop(ro_conn);

        // 2. Run all 5 draft generator pipelines
        let bundle = generate_all_drafts(&db, 118.0, 128.0, "8A", 8).unwrap();
        assert_eq!(bundle.schema, ASSIST_BUNDLE_SCHEMA);
        assert!(bundle.read_only_enforced);
        assert_eq!(bundle.drafts.len(), 5);

        let arc = &bundle.drafts[0];
        assert_eq!(arc.pipeline, DraftPipelineKind::SetArcBuilder);
        assert_eq!(arc.operations.len(), 3);

        let smart = &bundle.drafts[1];
        assert_eq!(smart.pipeline, DraftPipelineKind::SmartSetMashupPlanner);
        assert!(smart
            .operations
            .iter()
            .any(|o| o.action == "propose_gig_order_slot"));
        assert!(smart
            .operations
            .iter()
            .any(|o| o.action == "propose_mashup_curve_preset"));
        assert!(smart
            .operations
            .iter()
            .any(|o| o.action == "flag_phrase_boundary_gap"));

        let triage = &bundle.drafts[2];
        assert_eq!(triage.pipeline, DraftPipelineKind::ForensicsTriage);
        assert!(triage
            .operations
            .iter()
            .any(|o| o.action == "propose_ghost_cues_fill_empty" && o.target_id == 2));
        assert!(triage
            .operations
            .iter()
            .any(|o| o.action == "flag_spectral_forensics" && o.target_id == 2));

        let trellis = &bundle.drafts[3];
        assert_eq!(trellis.pipeline, DraftPipelineKind::TrellisLaneGenerator);
        assert!(!trellis.operations.is_empty());

        let missing = &bundle.drafts[4];
        assert_eq!(missing.pipeline, DraftPipelineKind::MissingTrackDiagnostics);
        assert!(missing
            .operations
            .iter()
            .any(|o| o.action == "diagnose_missing_track" && o.target_id == 2));

        let json = bundle.to_json_pretty().unwrap();
        assert!(json.contains(ASSIST_DRAFT_SCHEMA));
        assert_eq!(
            std::fs::read(&db).unwrap(),
            before,
            "library.db must remain byte-for-byte unchanged"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn field_diffs_and_accept_reject_decisions_work_across_demo_drafts() {
        let mut bundle = demo_draft_bundle();
        for draft in &bundle.drafts {
            assert!(!draft.operations.is_empty());
            for op in &draft.operations {
                let diffs = op.field_diffs();
                assert!(!diffs.is_empty(), "op {} should yield field diffs", op.op_id);
                assert_eq!(op.decision, DraftOpDecision::Pending);
            }
        }

        let arc = &mut bundle.drafts[0];
        let total = arc.operations.len();
        assert_eq!(arc.decision_counts(), (0, 0, total));

        let first_id = arc.operations[0].op_id.clone();
        assert_eq!(
            arc.toggle_op_decision(&first_id, DraftOpDecision::Accepted),
            Some(DraftOpDecision::Accepted)
        );
        assert_eq!(arc.decision_counts(), (1, 0, total - 1));

        // Clicking Accept again toggles back to Pending
        assert_eq!(
            arc.toggle_op_decision(&first_id, DraftOpDecision::Accepted),
            Some(DraftOpDecision::Pending)
        );
        assert_eq!(arc.decision_counts(), (0, 0, total));

        // Rejecting updates counts and roundtrips via serde
        assert_eq!(
            arc.toggle_op_decision(&first_id, DraftOpDecision::Rejected),
            Some(DraftOpDecision::Rejected)
        );
        assert_eq!(arc.decision_counts(), (0, 1, total - 1));

        let json = bundle.to_json_pretty().unwrap();
        let roundtrip: AssistDraftBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.drafts[0].operations[0].decision, DraftOpDecision::Rejected);

        // Verify Smart Set & Mashup Planner Accept/Reject + accepted-only export
        let smart = &mut bundle.drafts[1];
        let mashup_id = smart
            .operations
            .iter()
            .find(|o| o.action == "propose_mashup_curve_preset")
            .unwrap()
            .op_id
            .clone();
        assert_eq!(
            smart.toggle_op_decision(&mashup_id, DraftOpDecision::Accepted),
            Some(DraftOpDecision::Accepted)
        );
        let accepted_json = bundle.accepted_summary_json().unwrap();
        assert!(accepted_json.contains("combine.assist.accepted.v1"));
        assert!(accepted_json.contains(&mashup_id));
    }

    #[test]
    fn demo_set_arc_follows_ascending_warmup_build_peak_bpm() {
        let bundle = demo_draft_bundle();
        let arc = &bundle.drafts[0];
        assert_eq!(arc.operations.len(), 3);
        let phases: Vec<&str> = arc
            .operations
            .iter()
            .filter_map(|op| op.after.get("energy_phase").and_then(|v| v.as_str()))
            .collect();
        let bpms: Vec<f64> = arc
            .operations
            .iter()
            .filter_map(|op| op.after.get("bpm").and_then(|v| v.as_f64()))
            .collect();
        assert_eq!(phases, vec!["Warmup", "Build", "Peak"]);
        assert_eq!(bpms, vec![122.0, 125.0, 128.0]);
    }
}
