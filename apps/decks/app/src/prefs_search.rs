//! HV-172: the Preferences search box. Plain words and synonyms find settings across all pages: "latency" and "buffer" find
//! Buffer Size, "headphones" finds the Monitor / cue output. The index is what the pages draw (`prefs_tidy::Item`, collected
//! from the row labels); the synonym list below is kept with it, so a new setting is found by its own label at once and by
//! its plain-word names once a group lists them.

use crate::prefs_tidy::Item;
use crate::ui_settings::PAGES;

/// Words that mean the same thing to a person looking for a setting. A query word matches an item if the word, or any other
/// word of its group, is in the item's label, its check box texts, its panel title or its page name.
const GROUPS: &[&[&str]] = &[
    &["latency", "buffer", "delay", "lag", "samples", "processing", "asio"],
    &["headphones", "headphone", "phones", "monitor", "cue", "cans", "preview"],
    &["volume", "level", "gain", "loudness", "trim"],
    &["mic", "microphone", "aux", "input", "line"],
    &["record", "recording", "recorder", "capture"],
    &["colour", "color", "theme", "skin", "look", "appearance", "dark", "booth"],
    &["font", "text", "size", "zoom", "scale", "bigger", "smaller"],
    &["update", "updates", "upgrade", "version", "release"],
    &["sync", "tempo", "bpm", "clock", "master", "follow", "grid", "beatgrid"],
    &["key", "keylock", "pitch", "tune", "transpose", "harmonic"],
    &["midi", "controller", "controllers", "mapping", "mappings", "x1", "hardware", "device", "devices"],
    &["eq", "equaliser", "equalizer", "filter", "bass", "treble", "tone", "hi", "mid", "lo"],
    &["limiter", "maximizer", "clip", "clipping", "headroom", "loud"],
    &["crossfader", "fader", "curve", "scratch"],
    &["loop", "loops", "looping"],
    &["analyze", "analyse", "analysis", "scan", "detect", "detection"],
    &["stem", "stems", "separate", "separation", "vocal", "acapella"],
    &["file", "files", "folder", "folders", "library", "music", "path", "import"],
    &["power", "battery", "sleep", "performance", "cpu", "heat", "djpower"],
    &["effects", "effect", "fx", "reverb", "delay", "echo"],
    &["output", "outputs", "speakers", "master", "main", "routing"],
    &["deck", "decks", "layout", "size", "waveform", "wave"],
    &["language", "translation"],
    &["usage", "data", "tracking", "privacy", "telemetry", "analytics"],
];

/// A found setting: the index of its item, and how well it matched (higher first).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub item: usize,
    pub score: u32,
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn group_mates(w: &str) -> Vec<&'static str> {
    let mut v = Vec::new();
    for g in GROUPS {
        if g.contains(&w) {
            v.extend(g.iter().copied().filter(|x| *x != w));
        }
    }
    v
}

/// How well `w` (a query word) matches the text parts: 3 label, 2 check box texts, 1 panel or page; 0 no match.
fn word_score(w: &str, label: &str, extra: &str, rest: &str) -> u32 {
    if label.contains(w) {
        3
    } else if extra.contains(w) {
        2
    } else if rest.contains(w) {
        1
    } else {
        0
    }
}

/// The items that match every word of `query` (each word itself, or by a synonym), best first. An empty query finds nothing.
pub fn search(query: &str, items: &[Item]) -> Vec<Hit> {
    let q = words(query);
    if q.is_empty() {
        return Vec::new();
    }
    let mates: Vec<Vec<&str>> = q.iter().map(|w| group_mates(w)).collect();
    let mut hits = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let (label, extra) = (it.label.to_lowercase(), it.extra.to_lowercase());
        let rest = format!("{} {}", it.panel.to_lowercase(), PAGES.get(it.page).copied().unwrap_or("").to_lowercase());
        let mut total = 0;
        let mut all = true;
        for (w, m) in q.iter().zip(&mates) {
            let direct = word_score(w, &label, &extra, &rest);
            // a synonym counts for less than the word itself
            let syn = m.iter().map(|s| word_score(s, &label, &extra, &rest)).max().unwrap_or(0);
            let s = if direct > 0 { direct * 2 } else { syn };
            if s == 0 {
                all = false;
                break;
            }
            total += s;
        }
        if all {
            hits.push(Hit { item: i, score: total });
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.item.cmp(&b.item)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(page: usize, panel: &str, label: &str, extra: &str) -> Item {
        Item { page, panel_key: format!("{}/{panel}", PAGES[page]), panel: panel.into(), label: label.into(), extra: extra.into() }
    }

    fn sample() -> Vec<Item> {
        vec![
            item(0, "Latency", "Buffer Size", ""),
            item(0, "Sound Card", "Audio Device", ""),
            item(1, "Headphones", "Monitor Output", ""),
            item(1, "Master Output", "Master", ""),
            item(12, "Updates", "Check for updates", "Check at start"),
            item(10, "Crossfader", "Curve", ""),
        ]
    }

    #[test]
    fn plain_words_find_the_setting_by_its_synonyms() {
        let it = sample();
        let name = |q: &str| search(q, &it).first().map(|h| it[h.item].label.clone()).unwrap_or_default();
        assert_eq!(name("latency"), "Buffer Size");
        assert_eq!(name("buffer"), "Buffer Size");
        assert_eq!(name("lag"), "Buffer Size");
        assert_eq!(name("headphones"), "Monitor Output");
        assert_eq!(name("cue"), "Monitor Output");
        assert_eq!(name("upgrade"), "Check for updates");
        assert_eq!(name("scratch"), "Curve");
    }

    #[test]
    fn every_word_must_match_and_an_empty_query_finds_nothing() {
        let it = sample();
        assert!(search("", &it).is_empty());
        assert!(search("   ", &it).is_empty());
        assert!(search("buffer headphones", &it).is_empty());
        assert!(search("zzzz", &it).is_empty());
        assert_eq!(search("buffer size", &it).len(), 1);
    }

    #[test]
    fn the_label_itself_ranks_above_a_synonym_and_above_the_page_name() {
        let it = vec![item(0, "Latency", "Delay Compensation", ""), item(0, "Latency", "Buffer Size", "")];
        // "buffer" is in the second label; "delay" is in the first label and a synonym of buffer's group
        let h = search("buffer", &it);
        assert_eq!(it[h[0].item].label, "Buffer Size");
        assert_eq!(h.len(), 2, "the synonym also finds the other");
    }

    #[test]
    fn a_page_name_finds_every_setting_on_the_page() {
        let it = sample();
        let h = search("audio setup", &it);
        assert!(h.iter().any(|x| it[x.item].label == "Buffer Size"));
    }
}
