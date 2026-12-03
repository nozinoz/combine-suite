//! HV-144 (a): very long tracks must not fill the laptop's memory. A deck decodes a whole track into RAM
//! as 32-bit float (a 50-minute stereo file at 48 kHz is about 1.2 GB; a song is 60 to 100 MB), so three
//! decks of 30 to 50 minute recordings reached 3.57 GB on the Yoga (16 Nov). When what the decks hold would
//! pass `MAX_SHARE` of the computer's RAM, a load says so (the load still happens), and the pre-gig check
//! flags a playlist whose long tracks would do the same. (Streaming long tracks from disk is HV-144 (b), 1.1.)

/// The share of the computer's RAM the decks may hold before a notice.
pub const MAX_SHARE: f64 = 0.60;

/// A track's decoded size in bytes: 32-bit float stereo.
pub fn track_bytes(frames: usize) -> u64 {
    frames as u64 * 2 * 4
}

/// The bytes of a track of `secs` seconds at 48 kHz, for a track not loaded yet (the pre-gig check).
pub fn bytes_for_secs(secs: f64) -> u64 {
    track_bytes((secs.max(0.0) * 48_000.0) as usize)
}

fn gb(b: u64) -> f64 {
    b as f64 / 1e9
}

/// The words of the load notice when `held` bytes on the decks (the new track included) are over `MAX_SHARE` of
/// `total` bytes of RAM; None when it is fine or the RAM is not known.
pub fn load_notice(held: u64, total: Option<u64>) -> Option<String> {
    let total = total.filter(|t| *t > 0)?;
    let share = held as f64 / total as f64;
    (share > MAX_SHARE).then(|| format!("Memory: decks hold {:.1} GB ({:.0} % of {:.0} GB).{SHORT_TAIL}", gb(held), share * 100.0, gb(total)))
}

/// The end of the short load notice (short enough for the status bar at about 1000 px with the deck-load prefix).
const SHORT_TAIL: &str = " Very long tracks use a lot.";

/// The status bar's hover text for a message: the same words, with the example the short notice leaves out.
pub fn hover_text(message: &str) -> String {
    message.replace(SHORT_TAIL, " Very long tracks use a lot (a 50-minute recording takes about 1.2 GB).")
}

/// The pre-gig check's words for a set: its four longest tracks (four decks) if they were all loaded. `tracks`:
/// (title, seconds). None when it is fine or the RAM is not known.
pub fn set_notice(tracks: &[(String, f64)], total: Option<u64>) -> Option<(String, Vec<String>)> {
    let total = total.filter(|t| *t > 0)?;
    let mut by: Vec<&(String, f64)> = tracks.iter().collect();
    by.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let four: Vec<&(String, f64)> = by.into_iter().take(4).collect();
    let held: u64 = four.iter().map(|t| bytes_for_secs(t.1)).sum();
    let share = held as f64 / total as f64;
    if share <= MAX_SHARE {
        return None;
    }
    let names: Vec<String> = four.iter().filter(|t| t.1 > 15.0 * 60.0).map(|t| format!("{} ({:.0} min)", t.0, t.1 / 60.0)).collect();
    Some((format!("Loaded on all the decks at once, the list's longest tracks would hold about {:.1} GB, {:.0} % of this computer's {:.0} GB of RAM.", gb(held), share * 100.0, gb(total)), names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_load_over_60_percent_of_a_small_machine_gets_a_notice() {
        // a simulated 4 GB laptop: 3 GB held is 75 %; 2 GB is 50 %
        let four_gb = Some(4_000_000_000u64);
        let n = load_notice(3_000_000_000, four_gb).unwrap();
        assert!(n.contains("3.0 GB") && n.contains("75 %") && n.contains("4 GB"), "{n}");
        assert!(load_notice(2_000_000_000, four_gb).is_none());
        // an 8 GB machine with the same 3 GB: 38 %, no notice; the RAM unknown: no notice
        assert!(load_notice(3_000_000_000, Some(8_000_000_000)).is_none());
        assert!(load_notice(9_000_000_000, None).is_none());
        // the figures: a 50-minute stereo track at 48 kHz is about 2.3 GB as 32-bit float x2? (3000 s x 48000 x 8 bytes)
        assert_eq!(bytes_for_secs(3000.0), 1_152_000_000);
        assert_eq!(track_bytes(48_000), 384_000);
    }

    #[test]
    fn the_pre_gig_check_flags_a_set_whose_long_tracks_would_fill_the_machine() {
        let song = |n: &str| (n.to_string(), 420.0);
        let rec = |n: &str, m: f64| (n.to_string(), m * 60.0);
        let ok: Vec<_> = (0..40).map(|i| song(&format!("s{i}"))).collect();
        assert!(set_notice(&ok, Some(8_000_000_000)).is_none(), "songs only: 4 x 160 MB");
        let mut bad = ok.clone();
        bad.extend([rec("Mix A", 50.0), rec("Mix B", 45.0), rec("Mix C", 40.0)]);
        // 50+45+40 min and one song: 1.15 + 1.04 + 0.92 + 0.16 GB = 3.3 GB: over 60 % of a 4 GB machine, under it of 8 GB
        let (text, names) = set_notice(&bad, Some(4_000_000_000)).unwrap();
        assert!(text.contains("all the decks") && text.contains("4 GB"), "{text}");
        assert_eq!(names, vec!["Mix A (50 min)".to_string(), "Mix B (45 min)".to_string(), "Mix C (40 min)".to_string()]);
        assert!(set_notice(&bad, Some(8_000_000_000)).is_none());
        assert!(set_notice(&bad, None).is_none());
    }
}
