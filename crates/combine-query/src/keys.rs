//! Musical keys: Crate's key_index (0..11 major C..B, 12..23 minor C..B, as Harvesta 1), and the
//! names a user types: Camelot ("8A"), Open Key ("1m", "1d"), or musical ("Am", "C#m", "Db", "F# minor").
//! Harmonic neighbours (`~key:`) on the Camelot wheel: the same key, one step either way with the
//! same letter, and the relative major or minor (same number, other letter). The exact rule other
//! apps use is not documented (IR-036); this is the common one.

/// Camelot number (1..12) and letter ('B' major, 'A' minor) of a key_index.
pub fn camelot(k: u8) -> (u8, char) {
    // major C, Db, D, Eb, E, F, F#, G, Ab, A, Bb, B
    const MAJ: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
    // minor Cm, C#m, Dm, Ebm, Em, Fm, F#m, Gm, G#m, Am, Bbm, Bm
    const MIN: [u8; 12] = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
    if k < 12 { (MAJ[k as usize], 'B') } else { (MIN[(k - 12) as usize % 12], 'A') }
}

pub fn from_camelot(n: u8, letter: char) -> Option<u8> {
    (0..24u8).find(|&k| camelot(k) == (n, letter.to_ascii_uppercase()))
}

/// A key as the user types it.
pub fn parse_key(s: &str) -> Option<u8> {
    let t = s.trim();
    let l = t.to_ascii_lowercase();
    // Camelot: 1A..12B
    if let Some(last) = l.chars().last() {
        let num: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !num.is_empty() && num.len() + 1 == l.len() {
            let n: u8 = num.parse().ok()?;
            if !(1..=12).contains(&n) {
                return None;
            }
            return match last {
                'a' => from_camelot(n, 'A'),
                'b' => from_camelot(n, 'B'),
                // Open Key: 1d = C major (Camelot 8B), 1m = A minor (8A)
                'd' => from_camelot((n + 6) % 12 + 1, 'B'),
                'm' => from_camelot((n + 6) % 12 + 1, 'A'),
                _ => None,
            };
        }
    }
    // musical
    let minor = l.ends_with("minor") || l.ends_with("min") || (l.ends_with('m') && !l.ends_with("maj")) ;
    let root = l.trim_end_matches("minor").trim_end_matches("major").trim_end_matches("min").trim_end_matches("maj").trim().trim_end_matches('m');
    let mut it = root.chars();
    let base = match it.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let acc: i32 = match it.as_str() {
        "" => 0,
        "#" | "♯" => 1,
        "b" | "♭" => -1,
        _ => return None,
    };
    let pc = ((base + acc).rem_euclid(12)) as u8;
    Some(if minor { 12 + pc } else { pc })
}

/// The harmonic neighbours of a key (itself included): 4 keys.
pub fn harmonic(k: u8) -> Vec<u8> {
    let (n, l) = camelot(k);
    let up = n % 12 + 1;
    let down = (n + 10) % 12 + 1;
    let other = if l == 'A' { 'B' } else { 'A' };
    [(n, l), (up, l), (down, l), (n, other)].iter().filter_map(|&(n, l)| from_camelot(n, l)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_one_key() {
        assert_eq!(parse_key("8A"), Some(21), "Am");
        assert_eq!(parse_key("8B"), Some(0), "C");
        assert_eq!(parse_key("Am"), Some(21));
        assert_eq!(parse_key("1m"), Some(21), "Open Key 1m = A minor");
        assert_eq!(parse_key("1d"), Some(0), "Open Key 1d = C major");
        assert_eq!(parse_key("C#m"), Some(13));
        assert_eq!(parse_key("Db"), Some(1));
        assert_eq!(parse_key("F# minor"), Some(18));
        assert_eq!(parse_key("13A"), None);
        assert_eq!(parse_key("H"), None);
        // every key round-trips through Camelot
        for k in 0..24u8 {
            let (n, l) = camelot(k);
            assert_eq!(parse_key(&format!("{n}{l}")), Some(k));
        }
    }

    #[test]
    fn harmonic_neighbours() {
        // 8A (Am): 8A, 9A (Em), 7A (Dm), 8B (C)
        let mut h = harmonic(21);
        h.sort();
        let mut want = vec![21, 16, 14, 0];
        want.sort();
        assert_eq!(h, want);
        // 12B wraps to 1B
        let e = parse_key("12B").unwrap();
        assert!(harmonic(e).contains(&parse_key("1B").unwrap()));
    }
}
