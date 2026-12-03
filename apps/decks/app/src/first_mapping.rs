//! HV-284 (1.2, controller roadmap phase 3): the first mapping of a recognised controller, and where it came from.
//!
//! Two sources, as the user's roadmap says: Harvesta's LIBRARY (a ready-made mapping for the model, `rig::KNOWN`) or LEARNED live
//! (the guided set-up). Either way the mapping is only a first try: the user remaps it, and `Source` says in plain words which kind
//! it is, so nothing is presented as final. The source is kept in the mapping's own comment (already how both kinds are marked), so
//! it is saved with the mapping and read back from it; nothing new is stored.

use crate::keyboard::Mapping;

/// Where a mapping came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A ready-made mapping from Harvesta's library of controllers.
    Library,
    /// Learned from the user's own controller by the guided set-up.
    Learned,
    /// Written from the community mapping for Mixxx (facts only): never official, not checked on hardware.
    Community,
}

impl Source {
    /// The words the user sees.
    pub fn label(self) -> &'static str {
        match self {
            Source::Library => "ready-made mapping from Harvesta's library",
            Source::Learned => "learned from your controller",
            Source::Community => "from community mapping (Mixxx), not checked on hardware",
        }
    }
}

/// The source a mapping states in its comment (None: made by hand, imported, or the keyboard).
pub fn source_of(m: &Mapping) -> Option<Source> {
    let c = m.comment.trim_start();
    if c.starts_with(crate::community_maps::COMMUNITY) {
        Some(Source::Community)
    } else if c.starts_with("Ready-made") {
        Some(Source::Library)
    } else if c.starts_with("Guided set-up") {
        Some(Source::Learned)
    } else {
        None
    }
}

/// The library's first mapping for the MIDI port `input` (and its output port), if the controller is recognised AND the library
/// has a mapping for it. Nothing is opened or sent to the controller.
pub fn from_library(input: &str, output: Option<&str>) -> Option<Mapping> {
    let build = crate::controller_check::known(input)?.mapping?;
    Some(build(Some(input), output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::{Device, Mapping};
    use crate::midi::Port;

    #[test]
    fn a_recognised_controller_with_a_library_mapping_gets_it_on_its_own_ports_and_it_says_where_it_came_from() {
        let m = from_library("Mixtrack Pro FX", Some("Mixtrack Pro FX")).expect("in the library");
        assert_eq!(source_of(&m), Some(Source::Library));
        assert!(matches!(&m.device, Device::Midi { input: Port::Name(i), output: Port::Name(o) } if i == "Mixtrack Pro FX" && o == "Mixtrack Pro FX"));
        assert!(!m.rows.is_empty(), "a first mapping the user can use at once");
        // a port name that only contains the model's name is recognised too (Windows adds prefixes and numbers)
        assert!(from_library("MIDIIN2 (Mixtrack Pro FX)", None).is_some());
    }

    #[test]
    fn a_controller_without_a_library_mapping_or_not_recognised_gets_none_so_it_is_learned() {
        assert!(from_library("Some Unknown Box", None).is_none());
        // recognised and listed by the curated list but with no mapping of its own: learned, not guessed
        assert!(from_library("MIDIIN2 (Reloop Mixon 4)", None).is_none());
    }

    #[test]
    fn the_guided_set_up_mapping_says_it_was_learned_and_a_hand_made_one_says_nothing() {
        let learned = crate::rig::guided_mapping("Mystery Pad", None, &vec![None; crate::rig::GUIDE.len()]);
        assert_eq!(source_of(&learned), Some(Source::Learned));
        assert_eq!(source_of(&Mapping::default_keyboard()), None);
        let mut hand = Mapping::empty("Mine");
        hand.comment = "my own".into();
        assert_eq!(source_of(&hand), None);
        assert_ne!(Source::Library.label(), Source::Learned.label());
    }
}
