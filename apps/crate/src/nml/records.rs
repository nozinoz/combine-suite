//! A Traktor track as the library's import record. Cue and grid positions go in exactly as Traktor wrote them (milliseconds, never
//! recomputed: the library turns them into frames when the file is first loaded and its real sample rate is known). Traktor's gain values
//! stay inside the raw entry only (ruling 27 Nov); nothing is converted with an assumed sample rate.
use super::reader::NmlTrack;
use combine_library::api::{ImportCue, ImportGrid, ImportRecord};

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "2026-10-19" as milliseconds since the epoch (midnight UTC); None when it is not a date.
pub fn date_ms(s: &str) -> Option<i64> {
    let p: Vec<i64> = s.trim().split('-').filter_map(|x| x.parse().ok()).collect();
    match p.as_slice() {
        [y, m, d] if (1..=12).contains(m) && (1..=31).contains(d) && *y > 1900 => Some(days_from_civil(*y, *m, *d) * 86_400_000),
        _ => None,
    }
}

fn kind_name(t: i64) -> &'static str {
    match t {
        0 => "cue",
        1 => "fadein",
        2 => "fadeout",
        3 => "load",
        4 => "grid",
        5 => "loop",
        _ => "cue",
    }
}

fn attr<'a>(t: &'a NmlTrack, k: &str) -> &'a str {
    t.attrs.get(k).map(|s| s.as_str()).unwrap_or("")
}

/// The Traktor attributes whose values were normalised into record columns: the as-read text is kept so the original is traceable. Everything
/// else stays in the raw entry only. `all` (tests only) is the earlier, wider set kept for the size comparison.
pub fn facts_of(t: &NmlTrack, all: bool) -> Vec<(String, String)> {
    const MAPPED: [&str; 21] = [
        "ENTRY.TITLE", "ENTRY.ARTIST", "ALBUM.TITLE", "ALBUM.TRACK", "INFO.GENRE", "INFO.LABEL", "INFO.COMMENT", "INFO.COMMENT2", "INFO.REMIXER", "INFO.PRODUCER", "INFO.MIX",
        "INFO.CATALOG_NO", "INFO.KEY_LYRICS", "INFO.KEY", "INFO.RANKING", "INFO.PLAYTIME_FLOAT", "INFO.RELEASE_DATE", "INFO.IMPORT_DATE", "INFO.LAST_PLAYED", "INFO.PLAYCOUNT", "TEMPO.BPM",
    ];
    t.attrs
        .iter()
        .filter(|(k, v)| {
            if all {
                (k.starts_with("INFO.") || k.starts_with("TEMPO.") || k.starts_with("MUSICAL_KEY.") || k.starts_with("ALBUM.") || *k == "ENTRY.TITLE" || *k == "ENTRY.ARTIST") && v.len() <= 256
            } else {
                (MAPPED.contains(&k.as_str()) || *k == "MUSICAL_KEY.VALUE" || *k == "INFO.BITRATE") && !v.is_empty() && v.len() <= 256
            }
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// `path` is the path on this machine (after the drive mapping); `found` is whether a file is there now (a metadata check by the caller).
pub fn to_import_record(t: &NmlTrack, path: &str, found: bool) -> ImportRecord {
    let cues: Vec<ImportCue> = t
        .cues
        .iter()
        .map(|c| ImportCue {
            kind: kind_name(c.kind).to_string(),
            slot: (0..8).contains(&c.hotcue).then_some(c.hotcue),
            name: c.name.clone(),
            pos_ms: c.start_ms,
            len_ms: (c.len_ms > 0.0).then_some(c.len_ms),
        })
        .collect();
    // Traktor's grid is its TYPE 4 marker(s) plus the track's BPM: one marker is a constant grid, several are kept as a variable one
    let markers: Vec<f64> = t.cues.iter().filter(|c| c.kind == 4).map(|c| c.start_ms).collect();
    let grid = match (t.bpm, markers.first()) {
        (Some(bpm), Some(&first)) => {
            let distinct = markers.iter().any(|m| (m - first).abs() > 1e-6);
            Some(ImportGrid { kind: if distinct { "variable" } else { "constant" }.to_string(), bpm, offset_ms: first, locked: t.bpm_locked, anchors: Vec::new() })
        }
        _ => None,
    };
    ImportRecord {
        uid: None,
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        genre: t.genre.clone(),
        label: t.label.clone(),
        remixer: t.remixer.clone(),
        producer: t.producer.clone(),
        mix: attr(t, "INFO.MIX").to_string(),
        catalog_no: attr(t, "INFO.CATALOG_NO").to_string(),
        release_name: String::new(),
        lyrics: t.lyrics.clone(),
        comment2: attr(t, "INFO.COMMENT2").to_string(),
        track_no: attr(t, "ALBUM.TRACK").trim().parse().ok(),
        release_date: t.release_date.clone(),
        key_index: t.musical_key.map(|k| k as i64),
        play_count: t.play_count as i64,
        last_played: date_ms(&t.last_played),
        first_imported: date_ms(&t.import_date),
        bitrate_kbps: (t.bitrate > 0).then_some(t.bitrate as i64),
        comment: t.comment.clone(),
        key: t.key_text.clone(),
        bpm: t.bpm,
        rating: Some(t.stars as i64),
        year: t.release_date.get(..4).and_then(|y| y.parse().ok()).filter(|y: &i64| *y > 1900),
        length_s: t.seconds,
        original_path: t.traktor_path.clone(),
        path: path.to_string(),
        unverified: !found,
        // MP3 offsets and Traktor's own units are not checked yet (calibration export pending): positions stay flagged until they are
        positions_unverified: true,
        raw: t.raw.clone(),
        // as read: only the values that were turned into the library's own columns (the rest of the entry is in `raw`)
        facts: facts_of(t, false),
        cues,
        grid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::reader::read_nml;

    #[test]
    fn dates_become_epoch_milliseconds() {
        assert_eq!(date_ms("1970-01-02"), Some(86_400_000));
        assert_eq!(date_ms("2026-10-19"), Some(1_792_368_000_000));
        assert_eq!(date_ms("2000-02-29"), Some(951_782_400_000));
        assert_eq!(date_ms(""), None);
        assert_eq!(date_ms("2026-13-01"), None);
    }

    #[test]
    fn a_track_maps_with_its_positions_in_milliseconds_exactly_as_traktor_wrote_them() {
        let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml")).unwrap();
        let mut first = None;
        read_nml(&bytes[..], |t| {
            first.get_or_insert(t);
        });
        let t = first.unwrap();
        let r = to_import_record(&t, r"D:\Music\a.mp3", false);
        assert_eq!(r.title, t.title);
        assert_eq!(r.original_path, t.traktor_path);
        assert_eq!(r.path, r"D:\Music\a.mp3");
        assert!(r.unverified && r.positions_unverified);
        assert_eq!(r.cues.len(), t.cues.len());
        for (c, n) in r.cues.iter().zip(&t.cues) {
            assert_eq!(c.pos_ms, n.start_ms, "never recomputed");
        }
        let g = r.grid.expect("a grid from the TYPE 4 marker");
        assert_eq!((g.kind.as_str(), g.offset_ms), ("constant", 53.595707));
        assert_eq!(g.bpm, t.bpm.unwrap());
        assert!(r.raw.starts_with(b"<ENTRY"), "the raw entry goes with it");
        assert_eq!(r.key_index, t.musical_key.map(|k| k as i64));
        assert_eq!(r.rating, Some(t.stars as i64));
    }
}
