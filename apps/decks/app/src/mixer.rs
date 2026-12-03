pub use combine_engine::mixer::*;

/// Mixer settings applied when a track goes onto a deck: Preferences > Loading > Reset all mixer
/// controls, then Enable Autogain sets the gain knob to the track's analysed gain (manual
/// 2084-2091, 7094-7095; Mixer.Intern.Autogain = 1, sub_140c04fe0).
pub fn on_load(deck: &mut crate::engine::Deck, autogain: bool, gain_db: Option<f32>, reset: bool) {
    if reset {
        deck.reset_mixer();
    }
    deck.auto_gain_db = gain_db;
    if autogain {
        if let Some(g) = gain_db {
            deck.gain = gain_knob_for_db(g);
        }
    }
}

/// Enable Autogain ticked with tracks already loaded: their gain knobs go to the analysed gain
/// at once, as a load would (HV-016 M4). Unticking leaves the knobs where they are.
pub fn autogain_loaded(decks: &mut [crate::engine::Deck]) {
    for d in decks.iter_mut().filter(|d| d.track.is_some()) {
        if let Some(g) = d.auto_gain_db {
            d.gain = gain_knob_for_db(g);
        }
    }
}
