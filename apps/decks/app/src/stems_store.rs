//! HV-146: stems only on request, and what they cost on disk.
//!
//! Pure functions for the texts and numbers the app shows: the estimate before a list request ("40
//! songs, about 2.5 GB"), the warning before the whole-library option is switched on, the storage
//! display (Preferences and the pre-gig check) and the store's size. Nothing here starts a job.
//!
//! Sizes: about 16 MB per minute of song for the 16-bit FLAC stems, about 1 MB per minute for Compact
//! stems (HV-145) (user's figures, 17 Nov 2026).

use std::path::{Path, PathBuf};

/// Megabytes per minute of song in the stems store (four 16-bit FLAC stems / Compact masks).
pub const FLAC_MB_PER_MIN: f64 = 16.0;
pub const COMPACT_MB_PER_MIN: f64 = 1.0;
/// Separation speed on the Yoga with the decks idle: about one song length per song length (HV-142).
pub const SECONDS_PER_SONG_SECOND: f64 = 1.0;

/// The estimated size of the stems of songs lasting `total_secs` in all.
pub fn estimate_bytes(total_secs: f64, compact: bool) -> u64 {
    let per_min = if compact { COMPACT_MB_PER_MIN } else { FLAC_MB_PER_MIN };
    (total_secs.max(0.0) / 60.0 * per_min * 1_000_000.0) as u64
}

/// "640 MB", "2.5 GB" (decimal, as disks are sold).
pub fn size_words(bytes: u64) -> String {
    let (mb, gb) = (bytes as f64 / 1e6, bytes as f64 / 1e9);
    if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{mb:.0} MB")
    }
}

/// "3 hours 20 minutes", "45 minutes", "about 1 minute".
pub fn time_words(secs: f64) -> String {
    let m = (secs / 60.0).round().max(1.0) as u64;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} minute{}", if m == 1 { "" } else { "s" }),
        (h, 0) => format!("{h} hour{}", if h == 1 { "" } else { "s" }),
        (h, m) => format!("{h} hour{} {m} minute{}", if h == 1 { "" } else { "s" }, if m == 1 { "" } else { "s" }),
    }
}

/// Before a list request (a selection, a playlist) starts: how many songs and about how much space.
pub fn request_text(songs: usize, total_secs: f64, compact: bool) -> String {
    format!("{songs} song{}, about {}", if songs == 1 { "" } else { "s" }, size_words(estimate_bytes(total_secs, compact)))
}

/// The question of the confirm dialog for a list request.
pub fn request_question(songs: usize, total_secs: f64, compact: bool) -> String {
    format!(
        "Make stems for {}? This takes about {} on this computer (the processor is busy while it runs) and uses disk space in Harvesta's own folder; the songs are not touched.",
        request_text(songs, total_secs, compact),
        time_words(total_secs * SECONDS_PER_SONG_SECOND)
    )
}

/// The banner when "Make stems for the whole library" is switched on (the user's words, 17 Nov 2026), with
/// the time and processor cost the rule asks for.
pub fn library_warning(library_bytes: u64, songs: usize, total_secs: f64, compact: bool) -> String {
    let stems = estimate_bytes(total_secs, compact);
    format!(
        "Did you know selecting this will take your {} library to {} with the stems as well? It makes stems for all {songs} songs, one at a time, while no deck plays: about {} of work with the processor busy. Turn it on?",
        size_words(library_bytes),
        size_words(library_bytes + stems),
        time_words(total_secs * SECONDS_PER_SONG_SECOND)
    )
}

/// HV-173: the question before compact stems are made again as 16-bit FLAC (a library-wide heavy job: it says its
/// time and disk cost first and starts only on a yes).
pub fn upgrade_question(songs: usize, total_secs: f64) -> String {
    let grow = estimate_bytes(total_secs, false).saturating_sub(estimate_bytes(total_secs, true));
    format!(
        "Make the compact stems of {songs} song{} again as 16-bit FLAC? Each song is made again from its music file, one at a time and only while no deck plays: about {} of work with the processor busy. The stems grow from about 1 MB to about 16 MB a minute: about {} more on the disk. The compact stems stay until the new ones are checked; the songs are not touched.",
        if songs == 1 { "" } else { "s" },
        time_words(total_secs * SECONDS_PER_SONG_SECOND),
        size_words(grow)
    )
}

/// What is in the stems store.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoreInfo {
    pub dir: PathBuf,
    /// songs with stems (a song made in both modes counts once)
    pub songs: usize,
    pub bytes: u64,
    /// HV-142 (3): the stem engine's compiled-model cache (ov_cache.rs); 0 when there is none
    pub engine_cache: u64,
    /// HV-173: compact entries an upgrade could redo (their song is still where it was), and the seconds they last
    pub compact: (usize, f64),
}

impl StoreInfo {
    pub fn average(&self) -> u64 {
        if self.songs == 0 { 0 } else { self.bytes / self.songs as u64 }
    }
}

fn dir_bytes(p: &Path) -> u64 {
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.metadata().map(|m| if m.is_dir() { dir_bytes(&e.path()) } else { m.len() }).unwrap_or(0)).sum()).unwrap_or(0)
}

/// Read the store: one folder per song and mode (`<key>-<mode>`, holding `stems.txt`); half-made folders
/// without it are not songs but their bytes still count (they are on the disk).
pub fn info(store: &Path) -> StoreInfo {
    let mut keys = std::collections::HashSet::new();
    let mut bytes = 0;
    if let Ok(rd) = std::fs::read_dir(store) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                bytes += dir_bytes(&p);
                if p.join("stems.txt").is_file() {
                    let name = e.file_name().to_string_lossy().to_string();
                    keys.insert(name.strip_suffix("-standard").or_else(|| name.strip_suffix("-vocal-model")).unwrap_or(&name).to_string());
                }
            } else {
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    let engine_cache = crate::stems::ov_cache_dir().map(|r| crate::ov_cache::size(&r)).unwrap_or(0);
    let c = crate::stems::compact_entries(store);
    let compact = (c.len(), c.iter().map(|e| e.frames as f64 / 44_100.0).sum());
    StoreInfo { dir: store.to_path_buf(), songs: keys.len(), bytes, engine_cache, compact }
}

/// The lines of the storage display (Preferences > Analyze Options): total, average, free space.
pub fn storage_lines(i: &StoreInfo, free: Option<u64>) -> Vec<String> {
    let mut v = vec![if i.songs == 0 { "No stems are stored.".to_string() } else { format!("Stems stored: {} song{}, {} in all, about {} each.", i.songs, if i.songs == 1 { "" } else { "s" }, size_words(i.bytes), size_words(i.average())) }];
    if let Some(f) = free {
        v.push(format!("Free space on this drive: {}.", size_words(f)));
    }
    if i.engine_cache > 0 {
        v.push(format!("Stem engine cache: {} (kept so the next stems start fast; rebuilt by itself if cleared).", size_words(i.engine_cache)));
    }
    v
}

/// The pre-gig check's line: the same facts in one sentence.
pub fn pregig_detail(i: &StoreInfo, free: Option<u64>) -> String {
    let free = free.map(|f| format!("; {} free on this drive", size_words(f))).unwrap_or_default();
    let free = if i.engine_cache > 0 { format!("{free}; stem engine cache {}", size_words(i.engine_cache)) } else { free };
    if i.songs == 0 { format!("no stems are stored{free}") } else { format!("{} song{} with stems, {}{free}", i.songs, if i.songs == 1 { "" } else { "s" }, size_words(i.bytes)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_users_figures_and_read_plainly() {
        // 40 songs of 6 minutes: 240 minutes x 16 MB = 3.84 GB; compact 240 MB
        assert_eq!(estimate_bytes(40.0 * 360.0, false), 3_840_000_000);
        assert_eq!(estimate_bytes(40.0 * 360.0, true), 240_000_000);
        assert_eq!(request_text(40, 40.0 * 360.0, false), "40 songs, about 3.8 GB");
        assert_eq!(request_text(1, 360.0, true), "1 song, about 6 MB");
        assert_eq!(size_words(999_000_000), "999 MB");
        assert_eq!(size_words(2_500_000_000), "2.5 GB");
        assert_eq!(size_words(630_000_000_000), "630 GB");
        assert_eq!(time_words(30.0), "1 minute");
        assert_eq!(time_words(45.0 * 60.0), "45 minutes");
        assert_eq!(time_words(3.0 * 3600.0), "3 hours");
        assert_eq!(time_words(3.0 * 3600.0 + 20.0 * 60.0), "3 hours 20 minutes");
        assert_eq!(estimate_bytes(-5.0, false), 0);
    }

    #[test]
    fn the_library_warning_uses_the_users_words_and_states_time_and_disk() {
        // the user's example: 10,000 songs, 630 GB of stems on a library of about 100 GB of 320 kbps files
        let secs = 10_000.0 * 240.0;
        let w = library_warning(100_000_000_000, 10_000, secs, false);
        assert!(w.starts_with("Did you know selecting this will take your 100 GB library to "), "{w}");
        assert!(w.contains("with the stems as well?"), "{w}");
        assert!(w.contains("10000 songs") && w.contains("hours") && w.contains("processor busy"), "{w}");
        let q = request_question(40, 40.0 * 240.0, false);
        assert!(q.starts_with("Make stems for 40 songs, about 2.6 GB?"), "{q}");
        assert!(q.contains("2 hours 40 minutes"), "{q}");
    }

    /// HV-173: the upgrade question names the song count, the time and the disk growth; the library's compact
    /// choice is off by default.
    #[test]
    fn the_upgrade_question_shows_its_cost_and_the_library_is_not_compact_by_default() {
        // 100 songs of 4 minutes: 400 minutes of work, 400 x 15 MB = 6 GB more
        let q = upgrade_question(100, 100.0 * 240.0);
        assert!(q.starts_with("Make the compact stems of 100 songs again as 16-bit FLAC?"), "{q}");
        assert!(q.contains("6.0 GB more") && q.contains("6 hours 40 minutes") && q.contains("only while no deck plays"), "{q}");
        assert!(upgrade_question(1, 240.0).contains("of 1 song again"));
        assert!(!crate::app::Prefs::default().stems_library_compact);
    }

    /// HV-146: a new install makes no stems by itself; a "Make stems for the whole library" saved off stays off.
    #[test]
    fn library_wide_stems_are_off_by_default() {
        assert!(!crate::app::Prefs::default().stems_library);
    }

    #[test]
    fn the_store_is_read_for_the_storage_display() {
        let d = std::env::temp_dir().join(format!("hv_stemstore_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut empty = info(&d);
        empty.engine_cache = 0; // the real engine cache is the machine's, not the test's
        assert_eq!((empty.songs, empty.bytes), (0, 0));
        assert_eq!(storage_lines(&empty, Some(5_000_000_000)), vec!["No stems are stored.".to_string(), "Free space on this drive: 5.0 GB.".to_string()]);
        // song A in both modes (counts once), song B in one, and a half-made folder without stems.txt
        for (name, with_txt) in [("aaaa-standard", true), ("aaaa-vocal-model", true), ("bbbb-standard", true), ("cccc-standard", false)] {
            let p = d.join(name);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("drums.flac"), vec![0u8; 1_000_000]).unwrap();
            if with_txt {
                std::fs::write(p.join("stems.txt"), "x").unwrap();
            }
        }
        let i = info(&d);
        assert_eq!(i.songs, 2, "a song made in both modes counts once; a folder without stems.txt is no song");
        assert_eq!(i.bytes, 4_000_000 + 3, "all four folders count on the disk");
        assert!(storage_lines(&i, None)[0].contains("Stems stored:"));
        assert!(pregig_detail(&i, Some(2_000_000_000)).contains("2.0 GB free"));
        // HV-142 (3): the stem engine cache is a second line and a clause in the pre-gig detail
        let mut j = i.clone();
        j.engine_cache = 300_000_000;
        assert!(storage_lines(&j, None).iter().any(|l| l.starts_with("Stem engine cache: 300 MB")), "{:?}", storage_lines(&j, None));
        assert!(pregig_detail(&j, None).contains("stem engine cache 300 MB"));
        j.engine_cache = 0;
        assert!(!storage_lines(&j, None).iter().any(|l| l.contains("engine cache")));
        assert_eq!(pregig_detail(&empty, None), "no stems are stored");
        let _ = std::fs::remove_dir_all(&d);
    }
}
