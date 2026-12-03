//! Q-22: how a song's key is shown. The library keeps the key as it came in; the setting (Camelot by default, Open Key, or Musical) only changes
//! the text that is drawn, never what is stored. The choice is a small text file in the library's own folder, so it survives a restart.
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

pub const FILE: &str = "key-notation.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Notation {
    #[default]
    Camelot,
    OpenKey,
    Musical,
}

pub const ALL: [Notation; 3] = [Notation::Camelot, Notation::OpenKey, Notation::Musical];

impl Notation {
    /// The name in the drop-down ("Camelot" carries its "(default)").
    pub fn title(self) -> &'static str {
        match self {
            Notation::Camelot => "Camelot (default)",
            Notation::OpenKey => "Open Key",
            Notation::Musical => "Musical",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Notation::Camelot => "camelot",
            Notation::OpenKey => "openkey",
            Notation::Musical => "musical",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(n: Notation) {
    CURRENT.store(n as u8, Ordering::Relaxed);
}

pub fn current() -> Notation {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Notation::OpenKey,
        2 => Notation::Musical,
        _ => Notation::Camelot,
    }
}

/// The notation a library was left with (Camelot when none was saved, or the file cannot be read).
pub fn load(library_dir: &Path) -> Notation {
    let t = std::fs::read_to_string(library_dir.join(FILE)).unwrap_or_default();
    ALL.iter().copied().find(|n| n.word() == t.trim()).unwrap_or_default()
}

pub fn save(library_dir: &Path, n: Notation) -> Result<(), String> {
    std::fs::write(library_dir.join(FILE), n.word()).map_err(|e| e.to_string())
}

/// Pitch class of the tonic: C = 0 ... B = 11.
const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Camelot number of each pitch class as a major key (the minor key on the same number is its relative minor, three semitones down).
const CAMELOT_MAJOR: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];

/// Read a key written in any of the three notations: (tonic pitch class, minor).
/// The Camelot number (1 to 12) of a key given as a pitch class (0 is C) and its mode.
pub fn camelot(pc: u8, minor: bool) -> u8 {
    if minor {
        CAMELOT_MAJOR[((pc + 3) % 12) as usize]
    } else {
        CAMELOT_MAJOR[pc as usize]
    }
}

pub fn parse(raw: &str) -> Option<(u8, bool)> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    // Camelot "8A" / Open Key "1m", "1d": a number then one letter
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let n: u8 = digits.parse().ok()?;
        let rest = &t[digits.len()..];
        if !(1..=12).contains(&n) || rest.chars().count() != 1 {
            return None;
        }
        let (camelot, minor) = match rest.chars().next()? {
            'A' | 'a' => (n, true),
            'B' | 'b' => (n, false),
            // Open Key is Camelot turned by seven numbers: 1d is C major (8B), 1m is A minor (8A)
            'M' | 'm' => ((n + 6) % 12 + 1, true),
            'D' | 'd' => ((n + 6) % 12 + 1, false),
            _ => return None,
        };
        let pc = (0..12u8).find(|&p| if minor { CAMELOT_MAJOR[((p + 3) % 12) as usize] == camelot } else { CAMELOT_MAJOR[p as usize] == camelot })?;
        return Some((pc, minor));
    }
    // Musical "Am", "F#m", "Bbm", "C", "Db", "A minor"
    let mut chars = t.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let base: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (shift, rest) = match rest.chars().next() {
        Some('#') | Some('\u{266F}') => (1, &rest[rest.chars().next()?.len_utf8()..]),
        Some('b') | Some('\u{266D}') => (-1, &rest[rest.chars().next()?.len_utf8()..]),
        _ => (0, rest.as_str()),
    };
    let tail = rest.trim().to_lowercase();
    let minor = match tail.as_str() {
        "" | "maj" | "major" => false,
        "m" | "min" | "minor" => true,
        _ => return None,
    };
    Some((((base + shift).rem_euclid(12)) as u8, minor))
}

/// The same key in a chosen notation; text that is not a key is returned as it is.
pub fn format(raw: &str, n: Notation) -> String {
    let Some((pc, minor)) = parse(raw) else { return raw.to_string() };
    let camelot = if minor { CAMELOT_MAJOR[((pc + 3) % 12) as usize] } else { CAMELOT_MAJOR[pc as usize] };
    match n {
        Notation::Camelot => format!("{camelot}{}", if minor { 'A' } else { 'B' }),
        Notation::OpenKey => format!("{}{}", (camelot + 4) % 12 + 1, if minor { 'm' } else { 'd' }),
        Notation::Musical => format!("{}{}", SHARPS[pc as usize], if minor { "m" } else { "" }),
    }
}

/// A key as the setting says to show it.
pub fn show(raw: &str) -> String {
    format(raw, current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_example_reads_the_same_in_each_notation() {
        for raw in ["8A", "1m", "Am"] {
            assert_eq!(format(raw, Notation::Camelot), "8A", "{raw}");
            assert_eq!(format(raw, Notation::OpenKey), "1m", "{raw}");
            assert_eq!(format(raw, Notation::Musical), "Am", "{raw}");
        }
    }

    #[test]
    fn all_twenty_four_keys_go_round_in_every_notation() {
        for pc in 0..12u8 {
            for minor in [false, true] {
                let musical = format!("{}{}", SHARPS[pc as usize], if minor { "m" } else { "" });
                assert_eq!(parse(&musical), Some((pc, minor)));
                for n in ALL {
                    let shown = format(&musical, n);
                    assert_eq!(parse(&shown), Some((pc, minor)), "{musical} as {n:?} is {shown}");
                }
            }
        }
        // the Camelot wheel: C major is 8B, G major 9B, A minor 8A, E minor 9A, F# minor 11A, Eb major 5B
        for (raw, want) in [("C", "8B"), ("G", "9B"), ("Am", "8A"), ("Em", "9A"), ("F#m", "11A"), ("Eb", "5B"), ("Bbm", "3A"), ("Dm", "7A")] {
            assert_eq!(format(raw, Notation::Camelot), want, "{raw}");
        }
        // Open Key: C major is 1d, A minor 1m, E minor 2m, G major 2d
        for (raw, want) in [("C", "1d"), ("Am", "1m"), ("Em", "2m"), ("G", "2d"), ("Dm", "12m")] {
            assert_eq!(format(raw, Notation::OpenKey), want, "{raw}");
        }
    }

    #[test]
    fn flats_sharps_and_odd_text_are_handled_and_never_lost() {
        assert_eq!(format("Db", Notation::Musical), "C#");
        assert_eq!(format("C#m", Notation::Camelot), "12A");
        assert_eq!(format("Bb", Notation::Camelot), "6B");
        assert_eq!(format("B", Notation::Camelot), "1B");
        assert_eq!(format("A minor", Notation::Camelot), "8A");
        assert_eq!(format("not a key", Notation::Camelot), "not a key", "text that is not a key is shown as it is");
        assert_eq!(format("", Notation::OpenKey), "");
        assert_eq!(format("13A", Notation::Musical), "13A");
    }

    #[test]
    fn the_choice_is_kept_per_library_and_defaults_to_camelot() {
        let d = std::env::temp_dir().join(format!("crate-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(load(&d), Notation::Camelot);
        for n in ALL {
            save(&d, n).unwrap();
            assert_eq!(load(&d), n);
        }
        std::fs::write(d.join(FILE), "nonsense").unwrap();
        assert_eq!(load(&d), Notation::Camelot);
        let _ = std::fs::remove_dir_all(&d);
    }
}
