//! NB-012..NB-014: 6-section phrase strip (`Intro`, `Verse`, `Build`, `Drop`, `Breakdown`, `Outro`)
//! and candidate Ghost auto-cues derived from overview bar energy contours + beatgrid boundaries.
//! User hotcues are never overwritten (`Fill empty slots` only places into free slots `0..8`).

use crate::cue_edit::CueRow;
use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKind {
    Intro,
    Verse,
    Build,
    Drop,
    Breakdown,
    Outro,
}

impl SectionKind {
    #[cfg_attr(not(test), allow(dead_code))]
    pub const ALL: [SectionKind; 6] = [
        SectionKind::Intro,
        SectionKind::Verse,
        SectionKind::Build,
        SectionKind::Drop,
        SectionKind::Breakdown,
        SectionKind::Outro,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SectionKind::Intro => "Intro",
            SectionKind::Verse => "Verse",
            SectionKind::Build => "Build",
            SectionKind::Drop => "Drop",
            SectionKind::Breakdown => "Breakdown",
            SectionKind::Outro => "Outro",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            SectionKind::Intro => "IN",
            SectionKind::Verse => "V",
            SectionKind::Build => "BLD",
            SectionKind::Drop => "DRP",
            SectionKind::Breakdown => "BRK",
            SectionKind::Outro => "OUT",
        }
    }

    pub const fn color(self) -> Color32 {
        match self {
            SectionKind::Intro => Color32::from_rgb(0x4E, 0x7A, 0xA8),
            SectionKind::Verse => Color32::from_rgb(0x3B, 0x8F, 0x7A),
            SectionKind::Build => Color32::from_rgb(0xC9, 0x8D, 0x3A),
            SectionKind::Drop => Color32::from_rgb(0xD9, 0x56, 0x56),
            SectionKind::Breakdown => Color32::from_rgb(0x88, 0x67, 0xC4),
            SectionKind::Outro => Color32::from_rgb(0x5B, 0x62, 0x70),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhraseSection {
    pub kind: SectionKind,
    pub start_ms: f64,
    pub end_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GhostCue {
    pub name: String,
    pub kind: SectionKind,
    pub pos_ms: f64,
    pub accepted: bool,
}

fn map_phrase_kind(k: crate::analysis::PhraseKind) -> SectionKind {
    match k {
        crate::analysis::PhraseKind::Intro => SectionKind::Intro,
        crate::analysis::PhraseKind::Build => SectionKind::Build,
        crate::analysis::PhraseKind::Drop => SectionKind::Drop,
        crate::analysis::PhraseKind::Breakdown => SectionKind::Breakdown,
        crate::analysis::PhraseKind::Outro => SectionKind::Outro,
    }
}

fn markers_to_sections_and_ghosts(
    markers: Vec<crate::analysis::PhraseMarker>,
    insert_verse: bool,
) -> (Vec<PhraseSection>, Vec<GhostCue>) {
    let mut sections: Vec<PhraseSection> = Vec::with_capacity(markers.len() + 1);
    for m in markers {
        if insert_verse && m.kind == crate::analysis::PhraseKind::Build && m.end_ms - m.start_ms > 6000.0 {
            let mid = (m.start_ms + m.end_ms) * 0.5;
            sections.push(PhraseSection { kind: SectionKind::Verse, start_ms: m.start_ms, end_ms: mid });
            sections.push(PhraseSection { kind: SectionKind::Build, start_ms: mid, end_ms: m.end_ms });
        } else {
            sections.push(PhraseSection { kind: map_phrase_kind(m.kind), start_ms: m.start_ms, end_ms: m.end_ms });
        }
    }
    let ghosts = sections
        .iter()
        .map(|s| GhostCue {
            name: s.kind.label().to_string(),
            kind: s.kind,
            pos_ms: s.start_ms,
            accepted: false,
        })
        .collect();
    (sections, ghosts)
}

/// Converts 6-band overview bins (`[[f32; 6]]`) into phrase sections (`NB-012`) and ghost markers (`NB-014`)
/// backed by `crate::analysis::detect_phrases`.
pub fn detect_sections_from_wave(
    wave: &[[f32; 6]],
    secs_ms: f64,
    beat_ms: Option<f64>,
    first_beat_ms: f64,
) -> (Vec<PhraseSection>, Vec<GhostCue>) {
    if wave.is_empty() || secs_ms <= 2000.0 {
        return (Vec::new(), Vec::new());
    }
    let bpm = beat_ms.filter(|b| *b > 50.0 && *b < 5000.0).map(|b| 60_000.0 / b);
    let markers = crate::analysis::detect_phrases(wave, secs_ms, bpm, Some(first_beat_ms));
    let early_n = (wave.len() as f64 * 0.25).ceil() as usize;
    let mid_n = (wave.len() as f64 * 0.50).ceil() as usize;
    let early_e: f32 = wave[..early_n.max(1)].iter().map(|c| c[5].abs()).sum::<f32>() / early_n.max(1) as f32;
    let mid_e: f32 = wave[early_n.min(wave.len() - 1)..mid_n.max(early_n + 1).min(wave.len())]
        .iter()
        .map(|c| c[5].abs())
        .sum::<f32>()
        / (mid_n.saturating_sub(early_n)).max(1) as f32;
    markers_to_sections_and_ghosts(markers, early_e < mid_e)
}

/// Derives contiguous chronological phrase sections (`NB-012`) and candidate ghost markers (`NB-014`)
/// from normalized waveform energy bars (`0..=255`).
pub fn detect_sections_and_ghost_cues(
    bars: &[u8],
    secs_ms: f64,
    beat_ms: Option<f64>,
    first_beat_ms: f64,
) -> (Vec<PhraseSection>, Vec<GhostCue>) {
    if secs_ms <= 2000.0 || bars.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let bpm = beat_ms.filter(|b| *b > 50.0 && *b < 5000.0).map(|b| 60_000.0 / b);
    let markers = crate::analysis::detect_phrases_from_bars(bars, secs_ms, bpm, Some(first_beat_ms));
    let n = bars.len();
    let avg_region = |from_frac: f64, to_frac: f64| -> f64 {
        let a = ((from_frac * n as f64).floor() as usize).min(n - 1);
        let b = ((to_frac * n as f64).ceil() as usize).clamp(a + 1, n);
        bars[a..b].iter().map(|&v| v as u64).sum::<u64>() as f64 / (b - a) as f64
    };
    markers_to_sections_and_ghosts(markers, avg_region(0.0, 0.15) < avg_region(0.25, 0.50))
}

/// Returns unused hot cue slots in `0..8`, never modifying or replacing existing user cues (`NB-014`).
pub fn free_hot_cue_slots(existing: &[CueRow]) -> Vec<i64> {
    (0..8i64)
        .filter(|s| !existing.iter().any(|c| c.slot == Some(*s)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_section_variants_and_chronological_ghost_cues() {
        assert_eq!(SectionKind::ALL.len(), 6);
        let mut bars = vec![40u8; 90];
        for i in 22..45 {
            bars[i] = 220;
        }
        for i in 45..62 {
            bars[i] = 65;
        }
        for i in 62..78 {
            bars[i] = 190;
        }
        let (sections, ghosts) = detect_sections_and_ghost_cues(&bars, 240_000.0, Some(500.0), 0.0);
        assert!(!sections.is_empty());
        assert_eq!(sections.first().unwrap().kind, SectionKind::Intro);
        assert!(sections.windows(2).all(|w| w[0].end_ms <= w[1].start_ms + 0.01));
        assert!(ghosts.iter().all(|g| !g.accepted));
        assert_eq!(ghosts.len(), sections.len());
    }

    #[test]
    fn fill_empty_slots_never_overwrites_existing_cues() {
        let existing = vec![
            CueRow {
                id: 1,
                kind: "cue".into(),
                slot: Some(0),
                name: "User Start".into(),
                pos_ms: 0.0,
                end_ms: None,
                colour: None,
            },
            CueRow {
                id: 2,
                kind: "cue".into(),
                slot: Some(3),
                name: "User Drop".into(),
                pos_ms: 60_000.0,
                end_ms: None,
                colour: None,
            },
        ];
        assert_eq!(free_hot_cue_slots(&existing), vec![1, 2, 4, 5, 6, 7]);
    }
}
