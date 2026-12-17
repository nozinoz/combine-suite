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

fn snap_to_phrase_beat(ms: f64, beat_ms: Option<f64>, first_beat_ms: f64, secs_ms: f64) -> f64 {
    let clamped = ms.clamp(0.0, secs_ms);
    let Some(b) = beat_ms.filter(|x| *x > 50.0 && *x < 5000.0) else {
        return clamped;
    };
    let phrase_ms = b * 16.0; // 4-bar snap for phrase transitions
    let steps = ((clamped - first_beat_ms) / phrase_ms).round();
    (first_beat_ms + steps * phrase_ms).clamp(0.0, secs_ms)
}

/// Converts 6-band overview bins (`[[f32; 6]]`) into 90 normalized energy bars and runs `detect_sections_and_ghost_cues`.
pub fn detect_sections_from_wave(
    wave: &[[f32; 6]],
    secs_ms: f64,
    beat_ms: Option<f64>,
    first_beat_ms: f64,
) -> (Vec<PhraseSection>, Vec<GhostCue>) {
    if wave.is_empty() || secs_ms <= 1000.0 {
        return (Vec::new(), Vec::new());
    }
    let bins = 90usize.min(wave.len());
    let mut energies = Vec::with_capacity(bins);
    let mut peak = 1e-6f32;
    for b in 0..bins {
        let a = b * wave.len() / bins;
        let z = ((b + 1) * wave.len() / bins).max(a + 1).min(wave.len());
        let avg = wave[a..z]
            .iter()
            .map(|c| c[3].abs().max(c[0].abs() + c[1].abs() + c[2].abs()))
            .sum::<f32>()
            / (z - a) as f32;
        if avg > peak {
            peak = avg;
        }
        energies.push(avg);
    }
    let bars: Vec<u8> = energies
        .into_iter()
        .map(|e| ((e / peak) * 255.0).clamp(0.0, 255.0) as u8)
        .collect();
    detect_sections_and_ghost_cues(&bars, secs_ms, beat_ms, first_beat_ms)
}

/// Derives contiguous chronological phrase sections (`NB-012`) and candidate ghost markers (`NB-014`)
/// from normalized waveform energy bars (`0..=255`).
pub fn detect_sections_and_ghost_cues(
    bars: &[u8],
    secs_ms: f64,
    beat_ms: Option<f64>,
    first_beat_ms: f64,
) -> (Vec<PhraseSection>, Vec<GhostCue>) {
    if secs_ms <= 1000.0 || bars.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let n = bars.len();
    let avg_region = |from_frac: f64, to_frac: f64| -> f64 {
        let a = ((from_frac * n as f64).floor() as usize).min(n - 1);
        let b = ((to_frac * n as f64).ceil() as usize).clamp(a + 1, n);
        let sum: u64 = bars[a..b].iter().map(|&v| v as u64).sum();
        sum as f64 / (b - a) as f64
    };

    // Find peak energy window around first half and second half for Drop placement.
    let mid = n / 2;
    let peak_bar = |lo: usize, hi: usize| -> usize {
        if lo >= hi || hi > n {
            return lo.min(n - 1);
        }
        bars[lo..hi]
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| *v)
            .map(|(idx, _)| lo + idx)
            .unwrap_or(lo)
    };
    let bar_to_ms = |idx: usize| (idx as f64 / n as f64) * secs_ms;

    let mut cut_intro = bar_to_ms((n as f64 * 0.14) as usize);
    let p1 = peak_bar((n as f64 * 0.22) as usize, (mid + n / 8).min(n));
    let mut cut_build1 = (bar_to_ms(p1) - secs_ms * 0.08).max(cut_intro + secs_ms * 0.05);
    let mut cut_drop1 = bar_to_ms(p1).max(cut_build1 + secs_ms * 0.06);

    // Look for lowest energy dip between drop1 and outro for Breakdown.
    let brk_lo = ((cut_drop1 / secs_ms * n as f64).ceil() as usize + 2).min(n - 1);
    let brk_hi = (n as f64 * 0.78) as usize;
    let brk_idx = if brk_lo < brk_hi {
        bars[brk_lo..brk_hi]
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| *v)
            .map(|(i, _)| brk_lo + i)
            .unwrap_or(brk_lo)
    } else {
        brk_lo
    };
    let mut cut_brk = bar_to_ms(brk_idx).clamp(cut_drop1 + secs_ms * 0.08, secs_ms * 0.74);
    let mut cut_outro = bar_to_ms((n as f64 * 0.86) as usize).max(cut_brk + secs_ms * 0.10);

    // Snap cuts to 4-bar boundaries cleanly while preserving chronological order.
    cut_intro = snap_to_phrase_beat(cut_intro, beat_ms, first_beat_ms, secs_ms);
    cut_build1 = snap_to_phrase_beat(cut_build1, beat_ms, first_beat_ms, secs_ms).max(cut_intro + 2000.0);
    cut_drop1 = snap_to_phrase_beat(cut_drop1, beat_ms, first_beat_ms, secs_ms).max(cut_build1 + 2000.0);
    cut_brk = snap_to_phrase_beat(cut_brk, beat_ms, first_beat_ms, secs_ms).max(cut_drop1 + 2000.0);
    cut_outro = snap_to_phrase_beat(cut_outro, beat_ms, first_beat_ms, secs_ms).clamp(cut_brk + 2000.0, secs_ms);

    let early_is_quiet = avg_region(0.0, 0.15) < avg_region(0.25, 0.50);
    let second_kind = if early_is_quiet {
        SectionKind::Verse
    } else {
        SectionKind::Build
    };

    let sections = vec![
        PhraseSection {
            kind: SectionKind::Intro,
            start_ms: 0.0,
            end_ms: cut_intro.min(secs_ms),
        },
        PhraseSection {
            kind: second_kind,
            start_ms: cut_intro.min(secs_ms),
            end_ms: cut_build1.min(secs_ms),
        },
        PhraseSection {
            kind: SectionKind::Build,
            start_ms: cut_build1.min(secs_ms),
            end_ms: cut_drop1.min(secs_ms),
        },
        PhraseSection {
            kind: SectionKind::Drop,
            start_ms: cut_drop1.min(secs_ms),
            end_ms: cut_brk.min(secs_ms),
        },
        PhraseSection {
            kind: SectionKind::Breakdown,
            start_ms: cut_brk.min(secs_ms),
            end_ms: cut_outro.min(secs_ms),
        },
        PhraseSection {
            kind: SectionKind::Outro,
            start_ms: cut_outro.min(secs_ms),
            end_ms: secs_ms,
        },
    ]
    .into_iter()
    .filter(|s| s.end_ms > s.start_ms + 500.0)
    .collect::<Vec<_>>();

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
