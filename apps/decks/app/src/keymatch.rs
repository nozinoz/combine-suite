//! HV-129 Key Match: one press sets a deck's key shift so its song fits the key of the deck that is playing.
//!
//! Everything a research finding could change is in this file: `match_shift` (the target rule and the shift
//! limit) and `reference_deck` (which deck is the reference). The engine only applies the number (`Deck::set_key_match`).

use crate::engine::KEY_SHIFT_MAX;
use crate::grid::transpose_key;

/// The most a Key Match shifts a song, in semitones (the key lock's own range; the rule below never needs more than 6).
pub const MATCH_LIMIT: i32 = KEY_SHIFT_MAX;

/// THE RULE: the shift (semitones) that takes a song in key `own` to the key `target` or to one of its harmonic
/// neighbours, whichever needs the smallest shift; both keys 0..23 (0-11 C to B major, 12-23 C to B minor). A shift
/// never changes the mode, so a target in the other mode counts as its relative key (A minor is C major: a minor
/// target is 3 semitones above its relative major). The neighbours are the target's fifth up and fifth down (7
/// semitones either way: one step round the wheel of keys). Per candidate the shortest way round the octave, the
/// tritone going down; among candidates the smallest |shift|, a tie going to the exact key, then to the downward
/// shift. Never more than 2 semitones either way.
pub fn match_shift(own: u8, target: u8) -> i32 {
    let (own_minor, target_minor) = (own >= 12, target >= 12);
    let mut t = (target % 12) as i32;
    if own_minor && !target_minor {
        t = (t - 3).rem_euclid(12); // the target's relative minor
    } else if !own_minor && target_minor {
        t = (t + 3).rem_euclid(12); // the target's relative major
    }
    let to = |t: i32| {
        let mut s = (t - (own % 12) as i32).rem_euclid(12);
        if s > 6 {
            s -= 12;
        }
        if s == 6 {
            s = -6;
        }
        s
    };
    // (|shift|, rank, shift): the exact key ranks first, then the downward neighbour
    let mut best = (to(t).abs(), 0, to(t));
    for (rank, n) in [(1, (t - 7).rem_euclid(12)), (2, (t + 7).rem_euclid(12))] {
        let s = to(n);
        let c = (s.abs(), if s < 0 { rank } else { rank + 2 }, s);
        if (c.0, c.1) < (best.0, best.1) {
            best = c;
        }
    }
    best.2.clamp(-MATCH_LIMIT, MATCH_LIMIT)
}

/// The key a deck is heard in: the song's key moved by the key lock's shift (and fine offset), or, with key lock off,
/// by the pitch change of its speed (12 semitones per octave of speed).
pub fn heard_key(key: u8, keylock: bool, shift: i32, fine: f64, speed: f64) -> u8 {
    heard(key, keylock, shift, fine, speed).0
}

/// The key a deck is heard in and how far its pitch is from that key, in semitones (-0.5..=0.5: 0.3 = 30 cents sharp).
/// Key Match copies that offset as well as the key (user decision, 2026-11-17).
pub fn heard(key: u8, keylock: bool, shift: i32, fine: f64, speed: f64) -> (u8, f64) {
    let semis = if keylock { shift as f64 + fine } else { 12.0 * speed.max(1e-3).log2() };
    let n = semis.round();
    (transpose_key(key, n as i32), semis - n)
}

/// Levels closer than this count as equal (the meters are never exactly equal).
const LEVEL_TIE: f32 = 0.02;

/// THE REFERENCE: the deck whose key the pressed deck `d` fits: the tempo master when it plays (and is not `d`), else
/// the loudest of the other playing decks, the one that started playing most recently when their levels are equal.
/// Only decks with a known key count. `playing`, `known`, `level` and `started` (a counter, larger = started later)
/// are per deck.
pub fn reference_deck<const N: usize>(d: usize, master: Option<usize>, playing: [bool; N], known: [bool; N], level: [f32; N], started: [u64; N]) -> Option<usize> {
    let ok = |i: usize| i != d && playing[i] && known[i];
    if let Some(m) = master.filter(|&m| m < N && ok(m)) {
        return Some(m);
    }
    (0..N).filter(|&i| ok(i)).max_by(|&a, &b| {
        if (level[a] - level[b]).abs() <= LEVEL_TIE { started[a].cmp(&started[b]) } else { level[a].total_cmp(&level[b]) }
    })
}

/// Why a press did nothing, in words for the status line.
pub fn refusal(own_known: bool, anyone_playing: bool) -> &'static str {
    if !own_known {
        "Key Match: this song's key is not known yet."
    } else if !anyone_playing {
        "Key Match: no other deck is playing."
    } else {
        "Key Match: the playing deck's key is not known."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shift_is_the_smallest_to_the_target_or_a_fifth_neighbour_and_never_changes_the_mode() {
        // all 24 x 24 keys: applying the shift lands on the target's key, its fifth up or its fifth down (the target in
        // the song's own mode: a relative key when the modes differ), by the smallest shift of the three
        for own in 0..24u8 {
            for target in 0..24u8 {
                let s = match_shift(own, target);
                assert!((-2..=2).contains(&s), "{own}->{target}: {s}");
                let got = transpose_key(own, s);
                assert_eq!(got / 12, own / 12, "the mode is kept");
                // the target as a tonic of the song's mode
                let t = if (own >= 12) == (target >= 12) { target % 12 } else if own >= 12 { (target % 12 + 9) % 12 } else { (target % 12 + 3) % 12 };
                let fifth_apart = (got % 12 + 12 - t) % 12;
                assert!([0, 5, 7].contains(&fifth_apart), "{own}->{target}: landed {got}, target tonic {t}");
                // nothing smaller reaches the target or a neighbour
                let near = |x: i32| [0, 5, 7].contains(&(((own % 12) as i32 + x - t as i32).rem_euclid(12)));
                for x in -2..=2 {
                    if near(x) {
                        assert!(s.abs() <= x.abs(), "{own}->{target}: {s} but {x} also fits");
                    }
                }
            }
        }
        assert_eq!(match_shift(0, 0), 0);
        assert_eq!(match_shift(0, 2), 2);
        assert_eq!(match_shift(0, 10), -2);
        assert_eq!(match_shift(0, 3), -2, "D sharp is 3 away, its fifth up (A sharp) only 2");
        assert_eq!(match_shift(0, 6), -1, "F sharp is a tritone away: its fifth neighbours are 1 away, the downward one wins");
        assert_eq!(match_shift(0, 12 + 9), 0, "C major under A minor: already fits");
        assert_eq!(match_shift(12 + 9, 0), 0, "A minor under C major");
        assert_eq!(match_shift(0, 12 + 11), 2, "C major under B minor (= D major): +2");
        assert_eq!(match_shift(0, 7), 0, "G: C is its fifth neighbour already");
    }

    #[test]
    fn the_heard_pitch_carries_the_cents_off_the_key() {
        let (k, c) = heard(0, true, 2, 0.3, 1.0);
        assert_eq!(k, 2);
        assert!((c - 0.3).abs() < 1e-9);
        let (k, c) = heard(0, true, 2, -0.4, 1.0);
        assert_eq!(k, 2);
        assert!((c + 0.4).abs() < 1e-9);
        // unlocked at 3 % faster: 51 cents, which rounds to the next key up and 49 cents flat of it
        let (k, c) = heard(0, false, 0, 0.0, 1.03);
        assert_eq!(k, 1);
        assert!((c + 0.49).abs() < 0.01, "{c}");
        assert_eq!(heard(0, true, 0, 0.0, 1.0), (0, 0.0));
    }

    #[test]
    fn the_heard_key_follows_the_key_lock_or_the_speed() {
        assert_eq!(heard_key(0, true, 2, 0.0, 1.3), 2, "locked: the shift, not the speed");
        assert_eq!(heard_key(0, true, 1, 0.4, 1.0), 1, "fine offsets round");
        assert_eq!(heard_key(0, false, 5, 0.0, 1.0), 0, "unlocked, at speed 1: the song's own key");
        assert_eq!(heard_key(0, false, 0, 0.0, 2f64.powf(2.0 / 12.0)), 2, "unlocked, two semitones faster");
        assert_eq!(heard_key(12 + 9, true, -1, 0.0, 1.0), 12 + 8, "the mode is kept");
    }

    #[test]
    fn the_reference_is_the_playing_master_else_the_loudest_other_deck() {
        let (p, k, l, s) = ([true, true, true, false], [true; 4], [0.1, 0.5, 0.9, 0.0], [1, 2, 3, 0]);
        assert_eq!(reference_deck(0, Some(1), p, k, l, s), Some(1), "the master");
        assert_eq!(reference_deck(1, Some(1), p, k, l, s), Some(2), "the master is the pressed deck: the loudest other");
        assert_eq!(reference_deck(0, None, p, k, l, s), Some(2), "Master Clock: the loudest");
        assert_eq!(reference_deck(0, Some(3), p, k, l, s), Some(2), "a stopped master does not count");
        assert_eq!(reference_deck(0, Some(1), p, [true, false, true, true], l, s), Some(2), "a master without a key does not count");
        assert_eq!(reference_deck(0, None, [true, false, false, false], k, l, s), None);
        // equal levels: the deck that started playing last
        assert_eq!(reference_deck(0, None, p, k, [0.5, 0.50, 0.51, 0.0], [1, 2, 3, 0]), Some(2));
        assert_eq!(reference_deck(0, None, p, k, [0.5, 0.51, 0.50, 0.0], [1, 9, 3, 0]), Some(1), "level within the tie band: the later start");
        assert_eq!(reference_deck(0, None, p, k, [0.5, 0.9, 0.2, 0.0], [1, 2, 9, 0]), Some(1), "clearly louder beats a later start");
    }
}
