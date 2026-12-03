//! HV-286 (1.2): the deck picker's data. Which Harvesta deck each of a controller's four decks drives (user: W2 a Decks column, C1 four
//! drop-downs defaulting A to A ... D to D, unused decks dimmed, N2 the default stays visible and a change is marked).
//!
//! Pure: a row's current assignment in, the text and the new assignment out. Two kinds of controller:
//! - a MIDI mapping: `Mapping::deck_map` (HV-286 data side), the decks its rows use are the "used" ones;
//! - a Traktor Kontrol X1 unit: its two halves drive a PAIR of decks (Preferences > Default Setups); the 1st unit's halves are its
//!   controller decks A and C, the 2nd unit's B and D, so the pair is read from and written to those two slots.

use crate::keyboard::{Mapping, Target};

const LETTERS: [&str; 4] = ["A", "B", "C", "D"];

/// What a table row's picker edits.
#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    /// A MIDI mapping (index in the mappings).
    Map(usize),
    /// An X1 unit: its serial and whether it is the 1st (0) or the 2nd (1) controller.
    X1(String, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub who: Who,
    /// Controller decks A to D this controller has (the others are dimmed).
    pub used: [bool; 4],
    /// The deck each controller deck drives now.
    pub now: [u8; 4],
    /// What it drives by default (A to A, ...; an X1 unit: its own pair).
    pub default: [u8; 4],
}

/// The letters of `decks` joined by "+": "A+C".
fn plus(decks: impl Iterator<Item = u8>) -> String {
    decks.map(|d| LETTERS[(d as usize).min(3)]).collect::<Vec<_>>().join("+")
}

impl Pick {
    fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..4).filter(|&s| self.used[s])
    }
    /// True when a used controller deck drives a deck other than its default.
    pub fn changed(&self) -> bool {
        self.slots().any(|s| self.now[s] != self.default[s])
    }
    /// The decks it drives now ("A+C"), the cell's first line.
    pub fn now_text(&self) -> String {
        plus(self.slots().map(|s| self.now[s]))
    }
    /// The default ("B+D"), shown as "(not B+D)" when something is changed (N2).
    pub fn default_text(&self) -> String {
        plus(self.slots().map(|s| self.default[s]))
    }
    pub fn set(&mut self, slot: usize, deck: u8) {
        if slot < 4 && deck < 4 {
            self.now[slot] = deck;
        }
    }
    pub fn reset(&mut self) {
        self.now = self.default;
    }
    /// An X1 unit's pair of decks (its two used slots, in order); None for a mapping.
    pub fn x1_pair(&self) -> Option<[usize; 2]> {
        let mut s = self.slots();
        match (&self.who, s.next(), s.next()) {
            (Who::X1(..), Some(a), Some(b)) => Some([self.now[a] as usize, self.now[b] as usize]),
            _ => None,
        }
    }
}

/// The picker for a MIDI mapping: its used controller decks are those its rows target. None for a mapping with no deck rows (the
/// keyboard, a mapping of only global controls).
pub fn for_mapping(i: usize, m: &Mapping) -> Option<Pick> {
    let mut used = [false; 4];
    for r in &m.rows {
        if let Target::Deck(d) = r.target {
            used[d.min(3)] = true;
        }
    }
    used.iter().any(|u| *u).then(|| Pick { who: Who::Map(i), used, now: m.deck_map, default: crate::keyboard::DECKS_AS_THEY_ARE })
}

/// The picker for an X1 unit that is the 1st (`idx` 0) or the 2nd (1) controller, with the pair of decks it drives now.
pub fn for_x1(serial: &str, idx: usize, pair: [usize; 2]) -> Option<Pick> {
    let def = crate::x1::UNIT_PAIRS.get(idx)?.1;
    let (mut used, mut now, mut default) = ([false; 4], crate::keyboard::DECKS_AS_THEY_ARE, crate::keyboard::DECKS_AS_THEY_ARE);
    for k in 0..2 {
        used[def[k]] = true;
        now[def[k]] = pair[k].min(3) as u8;
        default[def[k]] = def[k] as u8;
    }
    Some(Pick { who: Who::X1(serial.to_string(), idx), used, now, default })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::{Assign, Ctl};

    fn deck_map_with_rows(decks: &[usize]) -> Mapping {
        let mut m = Mapping::empty("Pad");
        for &d in decks {
            let mut a = Assign::new(Ctl::Volume);
            a.target = Target::Deck(d);
            m.rows.push(a);
        }
        m
    }

    #[test]
    fn a_mapping_offers_the_decks_its_rows_use_and_starts_on_the_default() {
        let mut m = deck_map_with_rows(&[0, 1]);
        let p = for_mapping(3, &m).unwrap();
        assert_eq!((p.used, p.now_text(), p.changed()), ([true, true, false, false], "A+B".to_string(), false));
        m.deck_map = [2, 3, 0, 1];
        let p = for_mapping(3, &m).unwrap();
        assert_eq!((p.now_text(), p.default_text(), p.changed()), ("C+D".to_string(), "A+B".to_string(), true));
        assert!(for_mapping(0, &Mapping::empty("Keyboard")).is_none(), "no deck rows: no picker");
    }

    #[test]
    fn changing_one_deck_marks_the_change_and_reset_clears_it() {
        let mut p = for_mapping(0, &deck_map_with_rows(&[0, 1, 2, 3])).unwrap();
        p.set(1, 0); // controller B now also drives deck A: two sides on one deck is allowed
        assert_eq!((p.now, p.changed(), p.now_text()), ([0, 0, 2, 3], true, "A+A+C+D".to_string()));
        p.set(9, 1);
        p.set(0, 7);
        assert_eq!(p.now, [0, 0, 2, 3], "out of range changes nothing");
        p.reset();
        assert_eq!((p.now, p.changed()), ([0, 1, 2, 3], false));
    }

    #[test]
    fn an_x1_unit_reads_and_writes_its_pair_through_its_own_two_slots() {
        // the 1st unit's halves are controller decks A and C, the 2nd unit's B and D (N2: the default stays visible)
        let p = for_x1("KOQMMTS7", 0, [0, 2]).unwrap();
        assert_eq!((p.used, p.now_text(), p.changed(), p.x1_pair()), ([true, false, true, false], "A+C".to_string(), false, Some([0, 2])));
        let mut q = for_x1("MX0P8RO2", 1, [1, 3]).unwrap();
        assert_eq!((q.used, q.default_text()), ([false, true, false, true], "B+D".to_string()));
        q.set(1, 0);
        q.set(3, 2);
        assert_eq!((q.now_text(), q.default_text(), q.changed(), q.x1_pair()), ("A+C".to_string(), "B+D".to_string(), true, Some([0, 2])));
        assert!(for_x1("X", 2, [0, 1]).is_none(), "only the 1st and 2nd controller have a default pair");
    }
}
