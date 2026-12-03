//! Track deck transport: CUE, CUP, Flux, Reverse, hotcues and the cue list, loops, the MOVE and
//! GRID pages, SNAP and QUANT. Rules and manual line numbers: MECHANICS.md, "Decks and transport
//! (manual)".

use crate::engine::{DEFAULT_LOOP_IDX, Deck, Engine, HOTCUES, KEY_SHIFT_MAX, LOOP_SIZES, QJump};
use crate::grid::{CuePoint, CueType, Grid};

/// Move modes of the MOVE page (manual 1398).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MoveMode {
    BeatJump,
    Loop,
    LoopIn,
    LoopOut,
}
pub const MOVE_MODES: [MoveMode; 4] = [MoveMode::BeatJump, MoveMode::Loop, MoveMode::LoopIn, MoveMode::LoopOut];
impl MoveMode {
    pub fn name(self) -> &'static str {
        match self {
            MoveMode::BeatJump => "BeatJump",
            MoveMode::Loop => "Loop",
            MoveMode::LoopIn => "Loop In",
            MoveMode::LoopOut => "Loop Out",
        }
    }
}

/// Move Size: the beat sizes 1/32..32 (LOOP_SIZES index), LOOP (the current loop's size),
/// FINE and the even finer xFNE (manual 1399-1405, 2769-2774).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MoveSize {
    Beats(usize),
    Loop,
    Fine,
    XFine,
}
/// FINE and xFNE step sizes in beats (**estimated**; the manual only says "fine" / "even finer").
pub const FINE_BEATS: f64 = 1.0 / 64.0;
pub const XFINE_BEATS: f64 = 1.0 / 512.0;
/// Move Grid Marker BWD / FWD step (**estimated**).
/// HV-294: tempo range of a "good grid".
pub const GOOD_GRID_BPM: (f64, f64) = (60.0, 200.0);
pub const GRID_MOVE_SECS: f64 = 0.001;
/// A cue this close to the playhead counts as "here" for Prev / Next Cue (**estimated**).
const CUE_TOL_SECS: f64 = 0.010;

impl Deck {
    fn end(&self) -> f64 {
        self.track.as_ref().map(|t| t.frames as f64 - 1.0).unwrap_or(0.0).max(0.0)
    }
    pub fn sr(&self) -> f64 {
        self.track.as_ref().map(|t| t.sr as f64).unwrap_or(44100.0)
    }
    fn clamp(&self, p: f64) -> f64 {
        p.clamp(0.0, self.end())
    }
    fn touch(&mut self) {
        self.edits += 1;
    }
    /// SNAP: cue points and loops are set to the closest beat (manual 742-743).
    pub fn snapped(&self, p: f64) -> f64 {
        if self.snap && !self.analysing && self.track.is_some() { self.clamp(self.grid.nearest_beat(p)) } else { p }
    }
    /// QUANT: on a playing deck a jump lands on the same beat phase the playhead has now, so the
    /// beat goes on without a skip (manual 762-765).
    pub fn quantized(&self, target: f64) -> f64 {
        if !self.quant || !self.playing || self.track.is_none() || self.analysing {
            return target;
        }
        let bt = self.grid.beats(target);
        let bp = self.grid.beats(self.pos);
        let mut d = (bp - bt).rem_euclid(1.0);
        if d > 0.5 {
            d -= 1.0;
        }
        // a target right at the start (or end) of the track: the nearest place with this phase
        // that is still inside it, not the clamped edge, which would lose the phase (and with it
        // the sync of the deck)
        let mut b = bt + d;
        let end = self.end();
        if self.grid.pos_of_beat(b) < 0.0 {
            b += 1.0;
        } else if self.grid.pos_of_beat(b) > end {
            b -= 1.0;
        }
        self.clamp(self.grid.pos_of_beat(b))
    }
    /// HV-099: QUANT on a playing deck. The jump waits for the next place where the playhead has
    /// the target's beat phase (with SNAP that is the next beat), and the audio thread makes it
    /// there on the exact frame (`Deck::advance`): the target is heard on the grid and the deck
    /// stays in phase. Otherwise (QUANT off, stopped, reverse) the jump is made at once.
    /// `set_loop`: a loop cue's loop, set when the jump is made.
    fn jump(&mut self, target: f64, set_loop: Option<(f64, f64)>) {
        let target = self.clamp(target);
        self.qjump = None;
        if self.quant && self.playing && !self.reverse && self.track.is_some() {
            match self.fire_pos(target) {
                Some(fire) => {
                    let (loop_in, loop_out) = set_loop.unwrap_or((0.0, 0.0));
                    self.qjump = Some(QJump { fire, target, set_loop: set_loop.is_some(), loop_in, loop_out });
                    return;
                }
                // a loop shorter than the wait: the jump keeps the phase at once (as before)
                None => self.pos = self.quantized(target),
            }
        } else {
            self.pos = target;
        }
        match set_loop {
            Some((a, b)) => {
                self.loop_in = a;
                self.loop_out = b;
                self.loop_on = true;
            }
            None => self.leave_loop_if_outside(),
        }
    }
    /// Where a QUANT jump to `target` fires: the first place at or after the playhead with the
    /// target's beat phase. None when the playhead cannot get there (an active loop wraps first,
    /// or the track ends).
    pub fn fire_pos(&self, target: f64) -> Option<f64> {
        let tf = self.grid.beats(target).rem_euclid(1.0);
        let bp = self.grid.beats(self.pos);
        let fire = self.grid.pos_of_beat((bp - tf).ceil() + tf);
        let looping = self.loop_on && self.loop_out > self.loop_in && self.pos < self.loop_out;
        if (looping && fire > self.loop_out + 1e-6) || fire > self.end() {
            return None;
        }
        Some(fire.max(self.pos))
    }
    /// HV-099: where a song with a known grid starts: its Cue Point if one is set, else the
    /// first grid beat in the track (never between two beats), with SNAP.
    pub fn place_on_grid(&mut self) {
        if self.track.is_none() {
            return;
        }
        // HV-144(b): a streamed song whose analysis has not landed has a neutral grid: nothing is placed on it (the analysis lands
        // and places it, `land_on_streamed_decks`)
        if self.analysing {
            return;
        }
        if !self.snap {
            // HV-166 (user, 2026-11-17): with SNAP off the song loads at its first sound itself, not on a beat (a
            // song that sounds from its first moments, a cue of its own or a hot cue are left as they are)
            if self.first_sound_cue && self.cue <= 0.0 && !self.cues.iter().any(|c| c.hotcue.is_some()) {
                if let Some(fs) = self.track.as_ref().and_then(|t| t.first_sound_frame()).filter(|&f| f as f64 >= 0.05 * self.sr()) {
                    self.cue = self.clamp(fs as f64);
                    self.pos = self.cue;
                }
            }
            return;
        }
        if self.cue <= 0.0 {
            let b = self.grid.beats(0.0).ceil();
            self.cue = self.clamp(self.grid.pos_of_beat(b));
            // HV-166: past the silence at the start: the beat nearest the first sound (a track with a hot cue of
            // its own is left as it is)
            if self.first_sound_cue && !self.cues.iter().any(|c| c.hotcue.is_some()) {
                if let Some(fs) = self.track.as_ref().and_then(|t| t.first_sound_frame()) {
                    let nb = self.grid.nearest_beat(fs as f64);
                    if nb > self.cue {
                        self.cue = self.clamp(nb);
                    }
                }
            }
        }
        self.pos = self.cue;
    }
    fn leave_loop_if_outside(&mut self) {
        if self.loop_on && (self.pos < self.loop_in || self.pos >= self.loop_out) {
            self.loop_on = false;
            self.resync = true;
        }
    }

    // ---- Flux (manual 2290-2310)

    fn flux_engage(&mut self) {
        if self.flux_pos.is_none() {
            self.flux_pos = Some(self.pos);
        }
    }
    fn flux_reason(&self) -> bool {
        // HV-099: a loop cue waiting for QUANT holds Flux as its loop will
        self.reverse || (self.flux && (self.loop_on || self.jump_hold || self.qjump.is_some_and(|q| q.set_loop)))
    }
    /// The action that engaged Flux has ended: continue where the track would have been.
    fn flux_release(&mut self) {
        if !self.flux_reason() {
            if let Some(f) = self.flux_pos.take() {
                // a jump still waiting is called off with the hand that made it
                self.qjump = None;
                self.pos = self.clamp(f);
                self.resync = true;
            }
        }
    }
    pub fn set_flux(&mut self, on: bool) {
        self.flux = on;
        if !on && !self.reverse {
            self.flux_pos = None;
        }
    }

    // ---- transport buttons (manual 1127-1134)

    /// A Remix Deck sample trigger: it also starts the deck (Auto-Enable Deck Play on Sample Trigger). A deck a Large Loop Deck covers triggers nothing.
    pub fn remix_trigger(&mut self, s: usize, c: usize) {
        if self.covered {
            self.start_refused = true;
            return;
        }
        self.rmx.trigger(s, c);
        self.playing = true;
    }

    /// The deck stands at the end of its track and the engine stops a track there (Preferences > Transport: stop at end).
    pub fn at_end_and_stops(&self) -> bool {
        self.stop_at_end && self.flux_pos.is_none() && self.track.as_ref().is_some_and(|t| self.pos >= t.frames as f64 - 1.0)
    }

    pub fn toggle_play(&mut self) {
        if self.covered {
            // HV-156: a deck a Large Loop Deck covers cannot start (the flag stays false in this copy too)
            self.start_refused = true;
            return;
        }
        crate::stabtrace::ui("PLAY", self);
        if self.track.is_none() {
            return;
        }
        if self.hold.take().is_some() || self.cup_held {
            // Play while a cue preview is held: keep playing
            self.cup_held = false;
            self.playing = true;
            return;
        }
        // a press at the very end of a track that stops there does nothing (by design): the screen tells the user
        if !self.playing && self.at_end_and_stops() {
            self.end_refused = true;
        }
        self.playing = !self.playing;
        self.press = crate::playdiag::source();
        if !self.playing {
            self.qjump = None;
        }
    }
    /// CUE pressed. Playing: back to the Floating Cue Point and pause. Paused: a new Floating
    /// Cue Point at the playhead (closest beat with SNAP); while held the deck plays from it.
    pub fn cue_down(&mut self) {
        if self.covered {
            // HV-156: a deck a Large Loop Deck covers cannot start (the flag stays false in this copy too)
            self.start_refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        self.qjump = None;
        // a track that has finished (the deck stopped at its end): CUE takes the deck to its cue point (the start when none is set) and
        // it stays paused until PLAY is pressed; no new cue point is made at the end (the user, 25 Nov)
        if !self.playing && self.hold.is_none() && self.at_end_and_stops() {
            self.pos = self.cue;
            self.flux_pos = None;
            self.jump_hold = false;
            return;
        }
        if self.playing && self.hold.is_none() {
            self.playing = false;
            self.pos = self.cue;
            self.flux_pos = None;
            self.jump_hold = false;
            return;
        }
        self.cue = self.snapped(self.pos);
        self.pos = self.cue;
        self.hold = Some(self.cue);
        self.playing = true;
        self.stab_unsent = self.linked;
        self.stab_release_pending = false;
        crate::stabtrace::ui("CUE down (stab)", self);
    }
    /// CUE released: a held preview returns to the cue point and pauses. A release in the same user interface frame as
    /// its press waits for the next one (`release_stab_if_due`), so the press reaches the audio thread and the stab
    /// sounds, however short.
    pub fn cue_up(&mut self) {
        crate::stabtrace::ui("CUE up", self);
        if self.stab_unsent && self.hold.is_some() {
            self.stab_release_pending = true;
            return;
        }
        if let Some(p) = self.hold.take() {
            self.playing = false;
            self.pos = p;
        }
    }
    /// Every frame: a release that waited for its press to be sent is made now.
    pub fn release_stab_if_due(&mut self) {
        if !self.stab_release_pending || self.stab_unsent {
            return;
        }
        self.stab_release_pending = false;
        crate::stabtrace::ui("release made (frame after the press)", self);
        if let Some(p) = self.hold.take() {
            self.playing = false;
            self.pos = p;
        }
    }
    /// CUP: jump to the Floating Cue Point and play, at once (Instant) or when released
    /// (On Release) (manual 1130, 6879-6882).
    pub fn cup_down(&mut self) {
        if self.covered {
            // HV-156: a deck a Large Loop Deck covers cannot start (the flag stays false in this copy too)
            self.start_refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        self.hold = None;
        self.flux_pos = None;
        self.jump_hold = false;
        if self.playing && !self.cup_release {
            // HV-099: QUANT waits for the grid; the deck plays on
            self.jump(self.cue, None);
            return;
        }
        self.qjump = None;
        self.pos = self.clamp(self.cue);
        self.leave_loop_if_outside();
        if self.cup_release {
            self.playing = false;
            self.cup_held = true;
        } else {
            self.playing = true;
        }
    }
    pub fn cup_up(&mut self) {
        if self.covered {
            // HV-156: a deck a Large Loop Deck covers cannot start (the flag stays false in this copy too)
            self.start_refused = true;
            return;
        }
        if self.cup_held {
            self.cup_held = false;
            self.playing = true;
        }
    }
    /// Reverse held: plays backwards with Flux engaged; released, playback goes on where the
    /// track would have been.
    pub fn reverse_down(&mut self) {
        if self.track.is_none() {
            return;
        }
        self.flux_engage();
        self.qjump = None;
        self.reverse = true;
    }
    pub fn reverse_up(&mut self) {
        if self.reverse {
            self.reverse = false;
            self.flux_release();
        }
    }
    /// Jump to Track Start (button at the stripe).
    pub fn jump_to_start(&mut self) {
        if self.track.is_none() {
            return;
        }
        self.pos = 0.0;
        self.flux_pos = None;
        self.leave_loop_if_outside();
    }
    /// Click in the stripe: honours SNAP and QUANT (manual 2486-2487).
    pub fn seek_to(&mut self, target: f64) {
        if self.track.is_none() {
            return;
        }
        let t = self.snapped(target);
        self.flux_pos = None;
        self.jump_hold = false;
        if self.playing {
            self.jump(t, None);
        } else {
            self.pos = self.clamp(t);
            self.leave_loop_if_outside();
        }
    }
    pub fn seek_fraction(&mut self, f: f64) {
        let fr = self.end();
        self.seek_to(f.clamp(0.0, 1.0) * fr);
    }
    /// Vinyl mouse mode: a hand on the record stops it; released, it plays again.
    pub fn scratch_begin(&mut self) {
        if self.scratch.is_none() {
            self.qjump = None;
            self.scratch = Some(self.playing);
            self.playing = false;
            self.flux_pos = None;
        }
    }
    pub fn scratch_end(&mut self) {
        if let Some(p) = self.scratch.take() {
            self.playing = p;
        }
    }

    // ---- key lock (manual 2320-2441)

    /// Key Lock on resets a transposition made before it was turned off (manual 2429-2440).
    pub fn toggle_keylock(&mut self) {
        self.keylock = !self.keylock;
        if self.keylock {
            // back to the original key; the mixer's Key knob goes to the centre (manual 2439)
            self.key_shift = 0;
            self.key_fine = 0.0;
        }
    }
    /// HV-129 Key Match: lock the key and shift it by `shift` semitones, with the fine offset. The shift
    /// comes from `keymatch::match_shift`; it is applied as `key_semitone` applies one.
    /// `fine` is the target's pitch offset in semitones (-0.5..=0.5), copied (HV-129, user decision).
    pub fn set_key_match(&mut self, shift: i32, fine: f64) {
        self.keylock = true;
        self.key_fine = fine.clamp(-0.5, 0.5);
        self.key_shift = shift.clamp(-KEY_SHIFT_MAX, KEY_SHIFT_MAX);
    }
    /// Semitone up / down next to the Key Lock button (locks the key first).
    pub fn key_semitone(&mut self, k: i32) {
        if !self.keylock {
            self.keylock = true;
            self.key_shift = 0;
            self.key_fine = 0.0;
        }
        self.key_shift = (self.key_shift + k).clamp(-KEY_SHIFT_MAX, KEY_SHIFT_MAX);
    }

    // ---- hotcues and the cue list (manual 1370-1384, 2252-2289, 2551-2633)

    pub fn hotcue_index(&self, slot: usize) -> Option<usize> {
        self.cues.iter().position(|c| c.hotcue == Some(slot))
    }
    pub fn first_free_hotcue(&self) -> Option<usize> {
        (0..HOTCUES).find(|&h| self.hotcue_index(h).is_none())
    }
    fn loop_markers(&self) -> bool {
        self.loop_out > self.loop_in
    }
    /// A cue for the playhead: the active loop as a Loop In point, else a Cue (closest beat with SNAP).
    fn cue_here(&self) -> CuePoint {
        if self.loop_on && self.loop_markers() {
            CuePoint::new(CueType::Loop, self.loop_in, self.loop_out - self.loop_in)
        } else {
            CuePoint::new(CueType::Cue, self.snapped(self.pos), 0.0)
        }
    }
    fn add_cue(&mut self, c: CuePoint) -> usize {
        self.cues.push(c);
        self.touch();
        self.cues.len() - 1
    }
    /// Hotcue pressed. Empty: stores a cue (or the active loop) on it. Stored: playing, jumps
    /// there and plays on (momentary in Flux mode); stopped, plays from it while held.
    pub fn hotcue_down(&mut self, slot: usize) {
        if self.covered {
            // HV-156: a deck a Large Loop Deck covers cannot start (the flag stays false in this copy too)
            self.start_refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        let Some(i) = self.hotcue_index(slot) else {
            let mut c = self.cue_here();
            c.hotcue = Some(slot);
            let i = self.add_cue(c);
            self.sel_cue = Some(i);
            self.sel_grid = None;
            return;
        };
        self.sel_cue = Some(i);
        self.sel_grid = None;
        let c = self.cues[i].clone();
        self.jump_to_cue(&c, true);
    }
    pub fn hotcue_up(&mut self, _slot: usize) {
        crate::stabtrace::ui("HOTCUE up", self);
        if self.stab_unsent && self.hold.is_some() {
            self.stab_release_pending = true;
            return;
        }
        if let Some(p) = self.hold.take() {
            self.playing = false;
            self.pos = p;
            return;
        }
        if self.jump_hold {
            self.jump_hold = false;
            self.flux_release();
        }
    }
    fn jump_to_cue(&mut self, c: &CuePoint, momentary: bool) {
        let playing = self.playing && self.hold.is_none();
        let is_loop = c.kind == CueType::Loop && c.len > 0.0;
        if playing && self.flux && (momentary || is_loop) {
            self.flux_engage();
            self.jump_hold = momentary;
        }
        if playing {
            // HV-099: with QUANT the jump waits for the grid, and sets the loop when it is made
            self.cue = c.pos;
            self.jump(c.pos, is_loop.then_some((c.pos, c.pos + c.len)));
            return;
        }
        self.qjump = None;
        self.pos = self.clamp(c.pos);
        if momentary {
            self.hold = Some(self.pos);
            self.playing = true;
            self.stab_unsent = self.linked;
            self.stab_release_pending = false;
        }
        self.cue = c.pos;
        if is_loop {
            self.loop_in = c.pos;
            self.loop_out = c.pos + c.len;
            self.loop_on = true;
        } else {
            self.leave_loop_if_outside();
        }
    }
    /// STORE: the Floating Cue Point (or the active loop) into the cue list, mapped to the next
    /// free hotcue.
    pub fn store_cue(&mut self) -> Option<usize> {
        self.track.as_ref()?;
        let mut c = if self.loop_on && self.loop_markers() {
            CuePoint::new(CueType::Loop, self.loop_in, self.loop_out - self.loop_in)
        } else {
            CuePoint::new(CueType::Cue, self.cue, 0.0)
        };
        if let Some(i) = self.cues.iter().position(|x| x.kind == c.kind && (x.pos - c.pos).abs() < 1.0 && (x.len - c.len).abs() < 1.0) {
            if self.cues[i].hotcue.is_none() {
                self.cues[i].hotcue = self.first_free_hotcue();
                self.touch();
            }
            self.sel_cue = Some(i);
            return Some(i);
        }
        c.hotcue = self.first_free_hotcue();
        let i = self.add_cue(c);
        self.sel_cue = Some(i);
        self.sel_grid = None;
        Some(i)
    }
    pub fn delete_cue(&mut self, i: usize) {
        if i >= self.cues.len() {
            return;
        }
        self.cues.remove(i);
        self.sel_cue = match self.sel_cue {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            s => s,
        };
        self.touch();
    }
    /// MAP: put cue i on hotcue `slot`; the button it was on becomes empty.
    pub fn map_hotcue(&mut self, i: usize, slot: usize) {
        if i >= self.cues.len() || slot >= HOTCUES {
            return;
        }
        for c in self.cues.iter_mut() {
            if c.hotcue == Some(slot) {
                c.hotcue = None;
            }
        }
        self.cues[i].hotcue = Some(slot);
        self.touch();
    }
    /// Cue Type menu. Loop makes a Loop In point of the current loop size; Grid turns the cue
    /// into a grid marker.
    pub fn set_cue_type(&mut self, i: usize, t: CueType) {
        if i >= self.cues.len() {
            return;
        }
        match t {
            CueType::Grid => {
                if self.grid_locked {
                    return;
                }
                let p = self.cues[i].pos;
                let z = self.grid.add_marker(p);
                self.grid_user = true;
                self.delete_cue(i);
                self.sel_grid = Some(z);
            }
            CueType::Loop => {
                if self.cues[i].len <= 0.0 {
                    self.cues[i].len = LOOP_SIZES[self.loop_idx] * self.grid.beat_len_at(self.cues[i].pos);
                }
                self.cues[i].kind = t;
            }
            _ => {
                self.cues[i].kind = t;
                self.cues[i].len = 0.0;
            }
        }
        self.touch();
    }
    pub fn rename_cue(&mut self, i: usize, name: &str) {
        if let Some(c) = self.cues.get_mut(i) {
            c.name = name.to_string();
            self.touch();
        }
    }
    /// Choosing a cue in the Cue List jumps to it (manual 2589-2597).
    pub fn select_cue(&mut self, i: usize) {
        if i >= self.cues.len() {
            return;
        }
        self.sel_cue = Some(i);
        self.sel_grid = None;
        let c = self.cues[i].clone();
        self.jump_to_cue(&c, false);
    }
    pub fn select_grid_marker(&mut self, z: usize) {
        if z >= self.grid.markers.len() {
            return;
        }
        self.sel_grid = Some(z);
        self.sel_cue = None;
        let p = self.grid.markers[z].pos;
        if self.playing {
            self.jump(p, None);
        } else {
            self.pos = self.clamp(p);
            self.leave_loop_if_outside();
        }
    }
    fn sorted_cues(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.cues.len()).collect();
        v.sort_by(|&a, &b| self.cues[a].pos.total_cmp(&self.cues[b].pos));
        v
    }
    pub fn next_cue(&mut self) {
        let tol = CUE_TOL_SECS * self.sr();
        if let Some(i) = self.sorted_cues().into_iter().find(|&i| self.cues[i].pos > self.pos + tol) {
            self.select_cue(i);
        }
    }
    pub fn prev_cue(&mut self) {
        let tol = CUE_TOL_SECS * self.sr();
        if let Some(i) = self.sorted_cues().into_iter().rev().find(|&i| self.cues[i].pos < self.pos - tol) {
            self.select_cue(i);
        }
    }
    /// Move Cue BWD / FWD (CUE page, manual 2568-2575).
    pub fn move_cue(&mut self, i: usize, d: f64) {
        let end = self.end();
        if let Some(c) = self.cues.get_mut(i) {
            c.pos = (c.pos + d).clamp(0.0, end);
            self.touch();
        }
    }

    // ---- loops (manual 1150-1175, 2667-2775)

    /// Start an auto loop of the selected size at the playhead (from the closest beat with SNAP).
    pub fn start_auto_loop(&mut self) {
        if self.analysing {
            self.refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        let bl = self.beat_len();
        let start = if self.snap {
            let mut s = self.nearest_beat(self.pos);
            if s > self.pos + 0.25 * bl {
                s -= bl;
            }
            s.max(0.0)
        } else {
            self.pos
        };
        // an auto loop does not engage Flux: switched off, playback goes on from the loop (1.F13)
        self.loop_in = start;
        self.loop_out = start + LOOP_SIZES[self.loop_idx] * self.grid.beat_len_at(start);
        self.loop_on = true;
    }
    /// A click on a loop size: starts a loop of that size at once (ACTIVE lights green); on an
    /// active loop it changes the size, and the size that is already looping switches the loop
    /// off, playing on from where it is (HV-018: the user's requirement, over Traktor 4.4.1
    /// keeping the loop on, review 1.F6).
    pub fn loop_size_click(&mut self, idx: usize) {
        if self.analysing {
            self.refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        let idx = idx.min(LOOP_SIZES.len() - 1);
        if self.loop_on {
            if idx == self.loop_idx {
                self.loop_off();
            } else {
                self.set_loop_idx(idx);
            }
        } else {
            self.loop_idx = idx;
            self.start_auto_loop();
        }
    }
    /// Backward Loop Size Select + Set: a loop of that size ending at the playhead (manual 6016-6018).
    pub fn backward_loop(&mut self, idx: usize) {
        if self.analysing {
            self.refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        self.loop_idx = idx.min(LOOP_SIZES.len() - 1);
        let end = self.snapped(self.pos);
        let len = LOOP_SIZES[self.loop_idx] * self.grid.beat_len_at(end);
        self.loop_in = (end - len).max(0.0);
        self.loop_out = end.max(self.loop_in + 1.0);
        self.loop_on = true;
        if self.pos >= self.loop_out {
            self.pos -= self.loop_out - self.loop_in;
        }
    }
    /// Loop off; the loop markers stay where they are (manual 2720-2724).
    pub fn loop_off(&mut self) {
        if self.loop_on {
            self.loop_on = false;
            self.resync = true;
            self.flux_release();
        }
    }
    /// ACTIVE: off when a loop runs; otherwise the loop around or next after the playhead
    /// (stored loops and the last loop's markers), or a new auto loop (manual 2702-2703).
    pub fn toggle_loop(&mut self) {
        if self.track.is_none() {
            return;
        }
        if self.loop_on {
            self.loop_off();
            return;
        }
        let mut cands: Vec<(f64, f64)> = self.cues.iter().filter(|c| c.kind == CueType::Loop && c.len > 0.0).map(|c| (c.pos, c.pos + c.len)).collect();
        if self.loop_markers() {
            cands.push((self.loop_in, self.loop_out));
        }
        let p = self.pos;
        let around = cands.iter().copied().filter(|&(a, b)| a <= p && p < b).min_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)));
        let ahead = cands.iter().copied().filter(|&(a, _)| a > p).min_by(|x, y| x.0.total_cmp(&y.0));
        match around.or(ahead) {
            Some((a, b)) => {
                self.loop_in = a;
                self.loop_out = b;
                self.loop_on = true;
            }
            None => self.start_auto_loop(),
        }
    }
    /// Step the loop size `k` places (negative: smaller), stopping at 1/32 and at 64 (HV-067).
    pub fn loop_size_step(&mut self, k: i64) {
        if self.analysing {
            self.refused = true;
            return;
        }
        let i = (self.loop_idx as i64 + k).clamp(0, LOOP_SIZES.len() as i64 - 1);
        self.set_loop_idx(i as usize);
    }
    pub fn set_loop_idx(&mut self, idx: usize) {
        if self.analysing {
            self.refused = true;
            return;
        }
        self.loop_idx = idx.min(LOOP_SIZES.len() - 1);
        if self.loop_on {
            self.loop_out = self.loop_in + LOOP_SIZES[self.loop_idx] * self.grid.beat_len_at(self.loop_in);
            if self.pos >= self.loop_out {
                self.pos = self.loop_in + (self.pos - self.loop_in) % (self.loop_out - self.loop_in);
            }
        }
    }
    /// Loop IN: a Loop In point here, which is also the Floating Cue Point (closest beat with SNAP).
    pub fn loop_in_press(&mut self) {
        if self.track.is_none() {
            return;
        }
        let p = self.snapped(self.pos);
        self.cue = p;
        if self.loop_on {
            self.loop_on = false;
            self.resync = true;
        }
        self.loop_in = p;
        self.loop_out = p;
    }
    /// Loop OUT: the loop runs from the Loop In point (or the active loop's start) to here.
    pub fn loop_out_press(&mut self) {
        if self.track.is_none() {
            return;
        }
        let start = if self.loop_on { self.loop_in } else { self.cue };
        let p = self.snapped(self.pos);
        let min = LOOP_SIZES[0] * self.beat_len();
        if p < start + min * 0.5 {
            return;
        }
        if self.flux {
            self.flux_engage();
        }
        self.loop_in = start;
        self.loop_out = p;
        self.loop_on = true;
        if self.pos >= self.loop_out {
            self.pos -= self.loop_out - self.loop_in;
        }
    }
    /// Beat jump by `beats` along the grid; an active loop moves with the playhead.
    pub fn beat_jump(&mut self, beats: f64) {
        if self.analysing {
            self.refused = true;
            return;
        }
        if self.track.is_none() {
            return;
        }
        // HV-099: a jump replaces one waiting for QUANT; a stopped deck with SNAP jumps from its
        // nearest beat, so it lands on the grid (a playing one keeps its phase)
        self.qjump = None;
        let b = self.grid.beats(self.pos);
        let from = if self.snap && !self.playing { b.round() } else { b };
        let np = self.clamp(self.grid.pos_of_beat(from + beats));
        let d = np - self.pos;
        self.pos = np;
        if self.loop_on {
            self.loop_in += d;
            self.loop_out += d;
        }
    }
    /// HV-294: a touch on a waveform in Snap (cue) mode on a playing deck. The deck never stops and keeps
    /// its speed. With a grid it lands on a phrase (`TOUCH_PHRASE_BEATS`): the same place in its phrase as
    /// the playing master (`master_beat`) or, without one, the nearest phrase start. Without a grid it
    /// moves in whole `step` beats (1/2/4/8/16). The move is a plain `jump`, so QUANT is honoured and
    /// the audio thread does the work.
    /// HV-294 "good grid": the analysis is done (a neutral grid is not one), there is a grid marker and the tempo at
    /// the playhead is a plausible song tempo (`GOOD_GRID_BPM`; a half- or double-time grid is not one).
    pub fn good_grid(&self) -> bool {
        !self.analysing && !self.grid.markers.is_empty() && {
            let b = self.grid.bpm_at(self.pos);
            (GOOD_GRID_BPM.0..=GOOD_GRID_BPM.1).contains(&b)
        }
    }
    pub fn touch_jump(&mut self, frame: f64, master_beat: Option<f64>, step: f64, phrase: f64) {
        if self.analysing || self.track.is_none() {
            return;
        }
        let tb = self.grid.beats(self.clamp(frame));
        let target = if !self.good_grid() {
            let now = self.grid.beats(self.pos);
            now + step * ((tb - now) / step).round()
        } else {
            let m = master_beat.unwrap_or(0.0);
            m + phrase * ((tb - m) / phrase).round()
        };
        self.jump(self.grid.pos_of_beat(target), None);
    }
    /// A held beat jump: momentary in Flux mode.
    pub fn beat_jump_down(&mut self, beats: f64) {
        if self.analysing {
            self.refused = true;
            return;
        }
        if self.flux && self.playing {
            self.flux_engage();
            self.jump_hold = true;
        }
        self.beat_jump(beats);
    }
    pub fn beat_jump_up(&mut self) {
        if self.jump_hold {
            self.jump_hold = false;
            self.flux_release();
        }
    }
    /// Step of a Move Size in beats.
    pub fn move_beats(&self, size: MoveSize) -> f64 {
        match size {
            MoveSize::Beats(i) => LOOP_SIZES[i.min(LOOP_SIZES.len() - 1)],
            MoveSize::Fine => FINE_BEATS,
            MoveSize::XFine => XFINE_BEATS,
            MoveSize::Loop => {
                if self.loop_markers() {
                    (self.loop_out - self.loop_in) / self.grid.beat_len_at(self.loop_in)
                } else {
                    LOOP_SIZES[self.loop_idx]
                }
            }
        }
    }
    /// MOVE page BWD (-1) / FWD (+1) (manual 1398-1405, 2740-2774).
    pub fn move_by(&mut self, mode: MoveMode, size: MoveSize, dir: f64) {
        if self.track.is_none() {
            return;
        }
        let beats = self.move_beats(size) * dir;
        let d = beats * self.beat_len();
        let min = LOOP_SIZES[0] * self.beat_len();
        let end = self.end();
        match mode {
            MoveMode::BeatJump => self.beat_jump(beats),
            MoveMode::Loop => {
                if self.loop_markers() {
                    let len = self.loop_out - self.loop_in;
                    let a = (self.loop_in + d).clamp(0.0, (end - len).max(0.0));
                    let dd = a - self.loop_in;
                    self.loop_in = a;
                    self.loop_out = a + len;
                    if self.loop_on {
                        self.pos = self.clamp(self.pos + dd);
                    }
                }
            }
            MoveMode::LoopIn => {
                if self.loop_markers() {
                    self.loop_in = (self.loop_in + d).clamp(0.0, self.loop_out - min);
                    if self.loop_on && self.pos < self.loop_in {
                        self.pos = self.loop_in;
                    }
                }
            }
            MoveMode::LoopOut => {
                if self.loop_markers() {
                    self.loop_out = (self.loop_out + d).clamp(self.loop_in + min, end.max(self.loop_in + min));
                    if self.loop_on && self.pos >= self.loop_out {
                        self.pos = self.loop_in + (self.pos - self.loop_in) % (self.loop_out - self.loop_in);
                    }
                }
            }
        }
    }

    // ---- GRID page (manual 1407-1451, 3507-3612)

    /// A hand edit of the grid (HV-169): marks it as the user's, so analysis never replaces it.
    fn grid_touched(&mut self) {
        self.grid_user = true;
        self.touch();
    }
    fn grid_editable(&self) -> bool {
        self.track.is_some() && !self.grid_locked
    }
    /// Tempo zone being edited: the one starting at the marker on or left of the playhead.
    pub fn grid_zone(&self) -> usize {
        self.grid.zone(self.pos)
    }
    pub fn grid_set_marker(&mut self) {
        if self.grid_editable() {
            let z = self.grid.add_marker(self.pos);
            self.sel_grid = Some(z);
            self.grid_touched();
        }
    }
    /// Deletes the Grid Marker on or to the left of the playhead.
    pub fn grid_delete_marker(&mut self) {
        if !self.grid_editable() || self.grid.markers.is_empty() {
            return;
        }
        let z = self.grid.zone(self.pos);
        if self.grid.markers[z].pos <= self.pos + 1.0 {
            self.grid.delete_marker(z);
            self.sel_grid = None;
            self.grid_touched();
        }
    }
    pub fn grid_prev(&mut self) {
        let tol = 0.001 * self.sr();
        if let Some(z) = (0..self.grid.markers.len()).rev().find(|&z| self.grid.markers[z].pos < self.pos - tol) {
            self.select_grid_marker(z);
        }
    }
    pub fn grid_next(&mut self) {
        let tol = 0.001 * self.sr();
        if let Some(z) = (0..self.grid.markers.len()).find(|&z| self.grid.markers[z].pos > self.pos + tol) {
            self.select_grid_marker(z);
        }
    }
    /// Move Grid Marker BWD (-1) / FWD (+1).
    pub fn grid_move(&mut self, dir: f64) {
        if self.grid_editable() && !self.grid.markers.is_empty() {
            let z = self.grid_zone();
            self.grid.move_marker(z, dir * GRID_MOVE_SECS * self.sr());
            self.grid_touched();
        }
    }
    /// BPM Decrease / Increase: one beat line less / more in the current zone (right-click: 4).
    pub fn grid_bpm_step(&mut self, k: f64) {
        if self.grid_editable() {
            let z = self.grid_zone();
            self.grid.step_beats(z, k);
            self.grid_touched();
        }
    }
    pub fn grid_set_bpm(&mut self, bpm: f64) {
        if self.grid_editable() && bpm > 0.0 {
            let z = self.grid_zone();
            self.grid.set_bpm(z, bpm);
            self.grid_touched();
        }
    }
    /// Move Grid Left (-1) / Right (+1) (HV-069): the whole grid one beat, tempo and phase kept.
    pub fn grid_move_beat(&mut self, dir: f64) {
        if self.grid_editable() && self.grid.shift_beats(dir) {
            self.grid_touched();
        }
    }
    /// Set Downbeat (HV-069): the grid beat nearest the playhead becomes beat 1 of a bar.
    pub fn grid_set_downbeat(&mut self) {
        if self.grid_editable() && self.grid.set_downbeat(self.pos) {
            self.grid_touched();
        }
    }
    /// x2, /2 and x2/3 (HV-069): the zone keeps its marker, so a one-marker grid keeps its anchor.
    pub fn grid_scale(&mut self, f: f64) {
        let b = self.grid.zone_bpm(self.grid_zone());
        self.grid_set_bpm(b * f);
    }
    /// Reset BPM: the analysed tempo for the current zone, markers stay.
    pub fn grid_reset_bpm(&mut self) {
        if let Some(b) = self.track.as_ref().map(|t| t.auto_bpm) {
            self.grid_set_bpm(b);
        }
    }
    /// Reset GRID: back to the analysis (one marker), manual markers removed.
    pub fn grid_reset(&mut self) {
        if !self.grid_editable() {
            return;
        }
        if let Some(t) = self.track.clone() {
            self.grid = Grid::single(t.auto_grid, t.auto_bpm, t.sr as f64, t.frames as f64);
            self.sel_grid = None;
            self.grid_user = false;
            self.touch();
        }
    }
    pub fn toggle_grid_lock(&mut self) {
        if self.track.is_some() {
            self.grid_locked = !self.grid_locked;
            self.touch();
        }
    }
    /// What the collection keeps of the deck's edits, into the track's entry: cue points and
    /// grid markers in seconds, tempo and anchor from the first marker, the Analysis Lock.
    pub fn store_edits(&self, e: &mut crate::library::Entry) {
        let Some(t) = self.track.as_ref() else { return };
        let k = 1.0 / t.sr as f64;
        e.cues = self.cues.iter().map(|c| c.scaled(k)).collect();
        e.grid_markers = self.grid.secs();
        if let Some(m) = self.grid.markers.first() {
            e.bpm = Some(m.bpm);
            e.grid_secs = Some(m.pos * k);
        }
        e.bpm_locked = self.grid_locked;
        e.grid_user = self.grid_user;
    }

    // ---- resetting (Preferences > Loading > Resetting Controls)

    /// Reset all deck controls when loading track. SYNC is kept (HV-033: once on, it stays on
    /// for every next track until the user switches it off).
    pub fn reset_controls(&mut self) {
        self.tempo = 0.0;
        self.bend = 0.0;
        self.keylock = false;
        self.key_shift = 0;
        self.key_fine = 0.0;
        self.flux = false;
        self.flux_pos = None;
        self.reverse = false;
        self.loop_idx = DEFAULT_LOOP_IDX;
        self.beat_tick = false;
    }
    /// Reset all mixer controls when loading track.
    pub fn reset_mixer(&mut self) {
        self.gain = 0.5;
        self.eq = [0.5; 3];
        self.kill = [false; 3];
        self.eq_midlow = 0.5;
        self.kill_midlow = false;
        self.pan = 0.5;
        self.filter = 0.5;
        self.volume = 1.0;
        self.fx = [false; crate::fx::NUNITS];
        self.mfx_on = false;
        self.mfx_sel = 0;
    }
}

impl Engine {
    /// Duplicate Deck: track, playback position and play state, cues, grid, loop and tempo
    /// copied from deck `from` to deck `to` (manual 6729-6732, 6409-6416).
    pub fn duplicate(&mut self, from: usize, to: usize) {
        if from == to || self.decks[from].track.is_none() {
            return;
        }
        let s = &self.decks[from];
        let (track, lib, pos, playing, cue) = (s.track.clone(), s.lib_idx, s.pos, s.playing, s.cue);
        let (grid, lock, cues, user) = (s.grid.clone(), s.grid_locked, s.cues.clone(), s.grid_user);
        let (lon, lin, lout, lidx) = (s.loop_on, s.loop_in, s.loop_out, s.loop_idx);
        let (tempo, range, kl, ks, kf) = (s.tempo, s.range, s.keylock, s.key_shift, s.key_fine);
        let d = &mut self.decks[to];
        d.track = track;
        d.lib_idx = lib;
        d.pos = pos;
        d.playing = playing;
        d.cue = cue;
        d.grid = grid;
        d.grid_locked = lock;
        d.grid_user = user;
        d.cues = cues;
        d.sel_cue = None;
        d.sel_grid = None;
        d.loop_on = lon;
        d.loop_in = lin;
        d.loop_out = lout;
        d.loop_idx = lidx;
        d.tempo = tempo;
        d.range = range;
        d.keylock = kl;
        d.key_shift = ks;
        d.key_fine = kf;
        d.flux_pos = None;
        d.hold = None;
        d.ended = false;
        // the copy starts at the same place in the music, so it plays in step
        d.was_playing = playing;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::engine::XfSide;
    use crate::track::{Track, WAVE_HOP};

    const SR: f64 = 44100.0;
    const BL: f64 = 22050.0; // one beat at 120 BPM

    /// A plain test track: `secs` long at `bpm`, grid from frame 0, key 10m (C minor).
    fn synth(secs: f64, bpm: f64) -> Arc<Track> {
        let frames = (secs * SR) as usize;
        Arc::new(Track {
            title: "t".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: vec![0.1; frames * 2],
            frames,
            bpm,
            grid_offset: 0.0,
            auto_bpm: bpm,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: Some(12),
        })
    }
    fn engine() -> Engine {
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(synth(120.0, 120.0), Some(0));
        e.decks[1].load(synth(120.0, 120.0), Some(1));
        e.push_switches();
        e
    }
    /// Render `secs` of audio in 10 ms blocks.
    fn run(e: &mut Engine, secs: f64) {
        let blocks = (secs * 100.0).round() as usize;
        let mut buf = vec![0.0f32; 2 * 441];
        for _ in 0..blocks {
            e.render(&mut buf, 2);
        }
    }

    #[test]
    fn flux_resumes_where_the_track_would_have_been() {
        let mut e = engine();
        let d = &mut e.decks[0];
        d.pos = 10.0 * BL;
        d.playing = true;
        d.set_flux(true);
        // a stored loop played from its hotcue engages Flux; switching it off resumes on the timeline
        let mut lc = CuePoint::new(CueType::Loop, 30.0 * BL, BL);
        lc.hotcue = Some(1);
        d.cues.push(lc);
        let start = d.pos;
        d.hotcue_down(1);
        d.hotcue_up(1);
        // HV-099: with QUANT the loop is set when the jump is made, on the grid (here at once:
        // the playhead is on a beat)
        assert!(d.qjump.is_some_and(|q| q.set_loop) && d.flux_pos.is_some(), "a loop hotcue engages Flux");
        run(&mut e, 2.0);
        let d = &mut e.decks[0];
        assert!(d.loop_on && d.pos >= d.loop_in && d.pos < d.loop_out, "looping");
        let f = d.flux_pos.unwrap();
        assert!((f - (start + 2.0 * SR)).abs() < 1.0, "flux timeline {f}");
        d.loop_off();
        assert!((d.pos - (start + 2.0 * SR)).abs() < 1.0, "resumed at {}", d.pos);
        assert!(d.flux_pos.is_none());
        // a hotcue in Flux mode is momentary: back on the timeline when released
        let mut c = CuePoint::new(CueType::Cue, 4.0 * BL, 0.0);
        c.hotcue = Some(0);
        d.cues.push(c);
        let before = d.pos;
        d.hotcue_down(0);
        // HV-099: QUANT makes the jump on the next beat (here the playhead is on one)
        assert!(d.qjump.is_some_and(|q| q.target == 4.0 * BL && q.fire == d.pos));
        run(&mut e, 0.5);
        assert!(e.decks[0].pos < 6.0 * BL, "jumped");
        e.decks[0].hotcue_up(0);
        assert!((e.decks[0].pos - (before + 0.5 * SR)).abs() < 1.0, "hotcue release at {}", e.decks[0].pos);
    }

    #[test]
    fn an_auto_loop_does_not_engage_flux() {
        // 1.F13: FLX on, a 4-beat auto loop for a while, then off: playback goes on from the
        // loop, with no jump to a flux timeline
        let mut e = engine();
        let d = &mut e.decks[0];
        d.pos = 10.0 * BL;
        d.playing = true;
        d.set_flux(true);
        d.loop_size_click(7); // 4 beats
        assert!(d.loop_on && d.flux_pos.is_none(), "an auto loop takes no flux timeline");
        run(&mut e, 10.0);
        let d = &mut e.decks[0];
        assert!(d.flux_pos.is_none());
        assert!(d.pos >= d.loop_in && d.pos < d.loop_out, "looping at {}", d.pos);
        let at = d.pos;
        d.loop_off();
        assert!(!d.loop_on && d.flux_pos.is_none());
        assert_eq!(d.pos, at, "no jump when the loop goes off");
        // the loop button, a backward loop and a stored loop picked by ACTIVE behave the same
        d.toggle_loop();
        assert!(d.loop_on && d.flux_pos.is_none());
        d.toggle_loop();
        d.backward_loop(6);
        assert!(d.loop_on && d.flux_pos.is_none());
        d.loop_off();
        d.cues.push(CuePoint::new(CueType::Loop, 40.0 * BL, 4.0 * BL));
        d.pos = 30.0 * BL;
        d.toggle_loop();
        assert!(d.loop_on && d.loop_in == 40.0 * BL && d.flux_pos.is_none());
        d.loop_off();
        // a held beat jump and REV still do
        d.pos = 50.0 * BL;
        d.beat_jump_down(4.0);
        assert!(d.flux_pos.is_some(), "a held beat jump engages Flux");
        d.beat_jump_up();
        assert!(d.flux_pos.is_none());
        d.reverse_down();
        assert!(d.flux_pos.is_some(), "REV engages Flux");
        d.reverse_up();
        assert!(d.flux_pos.is_none());
    }

    #[test]
    fn reverse_plays_backwards_then_flux_returns() {
        let mut e = engine();
        e.decks[0].pos = 20.0 * SR;
        e.decks[0].playing = true;
        e.decks[0].reverse_down();
        run(&mut e, 1.0);
        let d = &e.decks[0];
        assert!((d.pos - 19.0 * SR).abs() < 1.0, "reverse pos {}", d.pos);
        assert!((d.flux_pos.unwrap() - 21.0 * SR).abs() < 1.0);
        e.decks[0].reverse_up();
        assert!((e.decks[0].pos - 21.0 * SR).abs() < 1.0, "after reverse {}", e.decks[0].pos);
        assert!(!e.decks[0].reverse);
    }

    #[test]
    fn cue_hold_preview_and_cup() {
        let mut e = engine();
        e.snap = false;
        e.push_switches();
        let d = &mut e.decks[0];
        d.pos = 5.3 * SR;
        // paused: CUE sets the floating cue here and plays while held
        d.cue_down();
        assert!(d.playing && (d.cue - 5.3 * SR).abs() < 1e-6);
        run(&mut e, 0.5);
        assert!(e.decks[0].pos > 5.7 * SR);
        e.decks[0].cue_up();
        assert!(!e.decks[0].playing && (e.decks[0].pos - 5.3 * SR).abs() < 1e-6);
        // playing: CUE jumps back to the cue point and stops
        e.decks[0].playing = true;
        run(&mut e, 0.3);
        e.decks[0].cue_down();
        e.decks[0].cue_up();
        assert!(!e.decks[0].playing && (e.decks[0].pos - 5.3 * SR).abs() < 1e-6);
        // a stopped hotcue plays while held and returns on release
        let mut c = CuePoint::new(CueType::Cue, 30.0 * SR, 0.0);
        c.hotcue = Some(2);
        e.decks[0].cues.push(c);
        e.decks[0].hotcue_down(2);
        run(&mut e, 0.2);
        assert!(e.decks[0].playing && e.decks[0].pos > 30.1 * SR);
        e.decks[0].hotcue_up(2);
        assert!(!e.decks[0].playing && (e.decks[0].pos - 30.0 * SR).abs() < 1e-6);
        // CUP Instant: jump to the cue and play at once
        e.decks[0].cue = 5.3 * SR;
        e.decks[0].pos = 50.0 * SR;
        e.decks[0].cup_down();
        assert!(e.decks[0].playing && (e.decks[0].pos - 5.3 * SR).abs() < 1e-6);
        e.decks[0].cup_up();
        // CUP On Release: waits at the cue until released
        e.cup_release = true;
        e.push_switches();
        e.decks[0].playing = false;
        e.decks[0].pos = 50.0 * SR;
        e.decks[0].cup_down();
        assert!(!e.decks[0].playing && (e.decks[0].pos - 5.3 * SR).abs() < 1e-6);
        e.decks[0].cup_up();
        assert!(e.decks[0].playing);
    }

    #[test]
    fn snap_and_quantize() {
        let mut e = engine();
        e.snap = true;
        e.quant = true;
        e.push_switches();
        let d = &mut e.decks[0];
        // SNAP: a hotcue set 0.3 beat after beat 6 lands on beat 6
        d.pos = 6.3 * BL;
        d.hotcue_down(0);
        assert!((d.cues[0].pos - 6.0 * BL).abs() < 1e-6, "snapped {}", d.cues[0].pos / BL);
        d.hotcue_up(0);
        // QUANT (HV-099): playing at phase 0.25, a jump to the cue at beat 6 waits for beat 14,
        // then lands on beat 6 exactly: the cue is heard on the grid and the phase is kept
        d.pos = 13.25 * BL;
        d.playing = true;
        d.hotcue_down(0);
        let q = d.qjump.expect("the jump waits for the grid");
        assert_eq!((q.fire, q.target, d.pos), (14.0 * BL, 6.0 * BL, 13.25 * BL));
        d.hotcue_up(0);
        run(&mut e, 0.4);
        let d = &mut e.decks[0];
        // 0.4 s is 0.8 beat: 0.75 to beat 14, then 0.05 past beat 6
        assert!(d.qjump.is_none() && (d.pos / BL - 6.05).abs() < 1e-9, "jumped to {}", d.pos / BL);
        // stripe clicks honour SNAP and QUANT too
        d.pos = 20.5 * BL;
        d.seek_to(40.1 * BL);
        let q = d.qjump.unwrap();
        assert_eq!((q.fire, q.target, d.pos), (21.0 * BL, 40.0 * BL, 20.5 * BL));
        // without them, cues and jumps go exactly where asked
        e.snap = false;
        e.quant = false;
        e.push_switches();
        let d = &mut e.decks[0];
        d.pos = 9.3 * BL;
        d.hotcue_down(1);
        assert!((d.cues[1].pos / BL - 9.3).abs() < 1e-6);
        d.hotcue_up(1);
        d.pos = 13.25 * BL;
        d.hotcue_down(0);
        assert!((d.pos / BL - 6.0).abs() < 1e-6);
    }

    #[test]
    fn sync_and_phase_follow_the_tempo_zone_at_the_playhead() {
        let mut e = engine();
        e.decks[0].pos = 10.25 * BL;
        e.decks[0].playing = true;
        // deck B: 120 BPM for 16 beats, then a tempo zone at 128 BPM
        let d = &mut e.decks[1];
        let z = d.grid.add_marker(16.0 * BL);
        d.grid.set_bpm(z, 128.0);
        let bl2 = 60.0 * SR / 128.0;
        d.pos = 16.0 * BL + 3.6 * bl2;
        assert!((d.track_bpm().unwrap() - 128.0).abs() < 1e-9);
        assert!((d.phase() - 0.6).abs() < 1e-6, "zone phase {}", d.phase());
        run(&mut e, 0.05);
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        run(&mut e, 0.5);
        let (a, b) = (&e.decks[0], &e.decks[1]);
        assert!((a.bpm().unwrap() - b.bpm().unwrap()).abs() < 0.01, "bpm {} vs {}", a.bpm().unwrap(), b.bpm().unwrap());
        let mut dp = (a.phase() - b.phase()).abs();
        if dp > 0.5 {
            dp = 1.0 - dp;
        }
        assert!(dp < 0.01, "phase gap {dp}");
    }

    #[test]
    fn grid_page_bpm_step_tap_and_lock() {
        let mut e = engine();
        let d = &mut e.decks[0];
        d.pos = 3.0 * BL;
        d.grid_set_marker(); // second marker at beat 3 (on a beat already)
        d.pos = 1.0 * BL;
        d.grid_bpm_step(1.0); // zone 0 had 3 beats: now 4
        assert!((d.grid.zone_beat_count(0) - 4.0).abs() < 1e-9);
        assert!((d.grid.zone_bpm(0) - 160.0).abs() < 1e-9);
        d.grid_bpm_step(-1.0);
        assert!((d.grid.zone_bpm(0) - 120.0).abs() < 1e-9);
        // TAP: the BPM after the fourth tap
        assert!(crate::grid::tap_bpm(&[0.0, 0.48, 0.96]).is_none());
        let b = crate::grid::tap_bpm(&[0.0, 0.48, 0.96, 1.44]).unwrap();
        d.pos = 10.0 * BL;
        d.grid_set_bpm(b);
        assert!((d.grid.zone_bpm(1) - 125.0).abs() < 1e-9);
        // Analysis Lock blocks every grid change
        d.toggle_grid_lock();
        d.grid_set_marker();
        d.grid_bpm_step(1.0);
        assert_eq!(d.grid.markers.len(), 2);
        assert!((d.grid.zone_bpm(1) - 125.0).abs() < 1e-9);
        d.toggle_grid_lock();
        d.grid_reset();
        assert_eq!(d.grid.markers.len(), 1);
        assert!((d.grid.zone_bpm(0) - 120.0).abs() < 1e-9);
    }

    /// HV-177: every hand edit of the grid marks it as the user's; Reset GRID and a new load clear it;
    /// the deck stores the flag in the collection entry.
    #[test]
    fn hv177_every_hand_edit_marks_the_grid_as_the_users() {
        let edits: [(&str, fn(&mut crate::engine::Deck)); 9] = [
            ("set marker", |d| d.grid_set_marker()),
            ("delete marker", |d| d.grid_delete_marker()),
            ("move marker", |d| d.grid_move(1.0)),
            ("bpm step", |d| d.grid_bpm_step(1.0)),
            ("set bpm (tap)", |d| d.grid_set_bpm(121.0)),
            ("move grid by a beat", |d| d.grid_move_beat(1.0)),
            ("set downbeat", |d| {
                d.pos = 5.2 * BL;
                d.grid_set_downbeat()
            }),
            ("x2", |d| d.grid_scale(2.0)),
            ("cue to grid marker", |d| {
                d.pos = 3.0 * BL;
                d.store_cue();
                let i = d.cues.len() - 1;
                d.set_cue_type(i, CueType::Grid)
            }),
        ];
        for (what, f) in edits {
            let mut e = engine();
            let d = &mut e.decks[0];
            d.pos = 2.0 * BL;
            assert!(!d.grid_user, "{what}: a fresh load is not the user's");
            f(d);
            assert!(d.grid_user, "{what} did not mark the grid");
            let mut entry = crate::library::Entry::default();
            d.store_edits(&mut entry);
            assert!(entry.grid_user, "{what}: not stored");
            d.grid_reset();
            assert!(!d.grid_user, "{what}: Reset GRID keeps the mark");
        }
        // a locked grid refuses the edit, so nothing is marked
        let mut e = engine();
        let d = &mut e.decks[0];
        d.toggle_grid_lock();
        d.grid_move_beat(1.0);
        assert!(!d.grid_user);
    }

    /// HV-177 (and HV-169 acceptance 3): a song with a hand-set intro cue and a hand-edited early grid,
    /// re-analysed automatically, keeps both exactly; loading it again gives the same grid.
    #[test]
    fn hv177_hand_set_intro_cue_and_early_grid_survive_reanalysis() {
        let mut e = engine();
        let d = &mut e.decks[0];
        d.pos = 1.3 * BL; // early in the song
        d.grid_set_downbeat();
        d.grid_move(1.0);
        d.pos = 0.5 * BL;
        d.store_cue(); // the intro cue
        let mut entry = crate::library::Entry { analyzed: true, key: Some(1), ..Default::default() };
        d.store_edits(&mut entry);
        assert!(!entry.cues.is_empty() && entry.grid_user);
        let mut back = crate::library::parse_entry_line(&crate::library::entry_line(&entry)).unwrap();
        let det = crate::track::Detected { bpm: 128.0, grid_offset: 1234.0, key: Some(5) };
        crate::browser_logic::apply_reanalysis(&mut back, &det, Some(SR as u32));
        let r = crate::library::AnalysisResult { bpm: 128.0, grid_secs: 0.03, key: Some(5), seconds: 60.0, gain_db: 0.0, stripe: Vec::new() };
        crate::library::store_analysis_fields(&mut back, &r, &crate::library::AnalyzeOpts::all());
        assert_eq!((back.bpm, back.grid_secs, &back.grid_markers), (entry.bpm, entry.grid_secs, &entry.grid_markers), "grid changed");
        assert_eq!(crate::grid::cues_text(&back.cues), crate::grid::cues_text(&entry.cues), "cue changed");
        let g = Grid::from_secs(&back.grid_markers, SR, d.grid.end, 120.0);
        for (a, b) in g.markers.iter().zip(&d.grid.markers) {
            assert!((a.pos - b.pos).abs() < 1e-3 && (a.bpm - b.bpm).abs() < 1e-5, "reloaded grid differs");
        }
    }

    #[test]
    fn grid_page_move_by_beat_downbeat_and_multipliers() {
        // HV-069: Move Grid Left / Right, Set Downbeat and x1/2, x2, x2/3 on the deck
        let mut e = engine();
        let d = &mut e.decks[0];
        let end = d.grid.end;
        d.grid = Grid::single(2.0 * BL + 500.0, 120.0, SR, end);
        let p = 7.3 * BL + 500.0;
        let (b0, ph0) = (d.grid.beats(p), d.grid.phase(p));
        let n = d.edits;
        d.grid_move_beat(1.0);
        assert!((d.grid.markers[0].pos - (3.0 * BL + 500.0)).abs() < 1e-6);
        assert!((d.grid.beats(p) - (b0 - 1.0)).abs() < 1e-9 && (d.grid.phase(p) - ph0).abs() < 1e-9);
        assert!((d.grid.zone_bpm(0) - 120.0).abs() < 1e-12);
        assert_eq!(crate::grid::beats_text(d.grid.beats(3.0 * BL + 500.0), 4), "  1.1.1");
        d.grid_move_beat(-1.0);
        assert!((d.grid.markers[0].pos - (2.0 * BL + 500.0)).abs() < 1e-6);
        assert_eq!(d.edits, n + 2, "each move is an edit to save");
        // Set Downbeat: the beat nearest the playhead is the bar's 1
        d.pos = 9.9 * BL + 500.0;
        d.grid_set_downbeat();
        assert!((d.grid.markers[0].pos - (10.0 * BL + 500.0)).abs() < 1e-6);
        assert_eq!(crate::grid::beats_text(d.grid.beats(10.0 * BL + 500.0), 4), "  1.1.1");
        // the multipliers rescale around the anchor
        let a = d.grid.markers[0].pos;
        for (f, bpm) in [(0.5, 60.0), (2.0, 120.0), (2.0 / 3.0, 80.0), (2.0, 160.0)] {
            d.grid_scale(f);
            assert!((d.grid.markers[0].pos - a).abs() < 1e-9, "x{f} moved the anchor");
            assert!((d.grid.zone_bpm(0) - bpm).abs() < 1e-9, "x{f}: {}", d.grid.zone_bpm(0));
        }
        // a locked grid refuses all of them
        d.grid_scale(0.75);
        d.toggle_grid_lock();
        let (g, n) = (d.grid.clone(), d.edits);
        d.grid_move_beat(1.0);
        d.grid_move_beat(-1.0);
        d.pos = 30.4 * BL;
        d.grid_set_downbeat();
        d.grid_scale(2.0 / 3.0);
        d.grid_scale(0.5);
        d.grid_scale(2.0);
        assert_eq!(d.grid, g);
        assert_eq!(d.edits, n);
    }

    #[test]
    fn a_moved_grid_is_saved_in_the_collection_entry() {
        // HV-069: the edit goes into Harvesta's own collection line (gridm=), nothing else
        let mut e = engine();
        let d = &mut e.decks[0];
        d.grid_move_beat(1.0);
        d.grid_scale(2.0 / 3.0);
        let mut en = crate::library::Entry { title: "x".into(), ..Default::default() };
        d.store_edits(&mut en);
        let line = crate::library::entry_line(&en);
        assert!(line.contains("gridm=0.500000@80.000000"), "{line}");
        let back = crate::library::parse_entry_line(&line).unwrap();
        assert_eq!(back.grid_markers.len(), 1);
        assert!((back.grid_markers[0].0 - 0.5).abs() < 1e-6 && (back.grid_markers[0].1 - 80.0).abs() < 1e-6);
        assert_eq!(back.bpm.map(|b| (b * 1000.0).round()), Some(80000.0));
        assert!((back.grid_secs.unwrap() - 0.5).abs() < 1e-6);
        assert!(!back.bpm_locked);
        // the stored grid comes back on the deck as it was
        let g = Grid::from_secs(&back.grid_markers, SR, d.grid.end, 120.0);
        assert!((g.beats(20.0 * SR) - d.grid.beats(20.0 * SR)).abs() < 1e-4);
    }

    #[test]
    fn cues_and_grid_survive_the_collection_file() {
        let mut e = engine();
        let d = &mut e.decks[0];
        d.cue = 8.0 * BL;
        d.store_cue();
        d.set_cue_type(0, CueType::FadeOut);
        d.rename_cue(0, "Out; here, now");
        d.pos = 32.0 * BL;
        d.grid_set_marker();
        d.grid.set_bpm(1, 124.0);
        let k = 1.0 / d.sr();
        let mut en = crate::library::Entry { title: "x".into(), ..Default::default() };
        en.cues = d.cues.iter().map(|c| c.scaled(k)).collect();
        en.grid_markers = d.grid.secs();
        let back = crate::library::parse_entry_line(&crate::library::entry_line(&en)).unwrap();
        assert_eq!(back.cues.len(), 1);
        assert_eq!(back.cues[0].kind, CueType::FadeOut);
        assert_eq!(back.cues[0].name, "Out; here, now");
        assert_eq!(back.cues[0].hotcue, Some(0));
        assert!((back.cues[0].pos * SR - 8.0 * BL).abs() < 0.1);
        let g = Grid::from_secs(&back.grid_markers, SR, d.grid.end, 120.0);
        assert_eq!(g.markers.len(), 2);
        assert!((g.zone_bpm(1) - 124.0).abs() < 1e-4);
        assert!((g.beats(40.0 * BL) - d.grid.beats(40.0 * BL)).abs() < 1e-4);
    }

    #[test]
    fn fade_out_marker_starts_the_other_deck_at_its_fade_in() {
        let mut e = engine();
        e.fade_markers = true;
        e.decks[0].cues.push(CuePoint::new(CueType::FadeOut, 10.0 * SR, 0.0));
        e.decks[1].cues.push(CuePoint::new(CueType::FadeIn, 4.0 * SR, 0.0));
        e.decks[0].pos = 9.9 * SR;
        e.decks[0].playing = true;
        assert_eq!((e.decks[0].xf_side, e.decks[1].xf_side), (XfSide::Left, XfSide::Right));
        run(&mut e, 0.05);
        assert!(!e.decks[1].playing, "too early");
        run(&mut e, 0.1);
        assert!(e.decks[1].playing, "deck B did not start");
        assert!(e.decks[1].pos >= 4.0 * SR && e.decks[1].pos < 4.1 * SR, "B at {}", e.decks[1].pos / SR);
        assert_eq!(e.fade_started, Some((0, 1)));
        assert_eq!(e.xf_target, Some(1.0));
        // switched off: nothing happens
        let mut e = engine();
        e.decks[0].cues.push(CuePoint::new(CueType::FadeOut, 10.0 * SR, 0.0));
        e.decks[1].cues.push(CuePoint::new(CueType::FadeIn, 4.0 * SR, 0.0));
        e.decks[0].pos = 9.9 * SR;
        e.decks[0].playing = true;
        run(&mut e, 0.2);
        assert!(!e.decks[1].playing);
    }

    #[test]
    fn key_lock_transpose_and_scratch_mode() {
        let mut e = engine();
        let d = &mut e.decks[0];
        assert!(!d.keylock, "key lock is off by default (Status.Key Lock = 0)");
        d.toggle_keylock();
        assert!(d.keylock);
        d.key_semitone(1);
        assert_eq!(d.key_shift, 1);
        // 10m one semitone up is 5m (manual 2380)
        let k = crate::grid::transpose_key(12, d.key_shift);
        assert_eq!(crate::track::open_key_number(k), (5, true));
        assert!((d.pitch_semitones() - 1.0).abs() < 1e-9);
        // Key Lock off: the pitch follows the tempo; on again: the transposition is reset
        d.toggle_keylock();
        d.tempo = 0.5; // +4 % with the 8 % range
        assert!((d.pitch_semitones() - 12.0 * 1.04f64.log2()).abs() < 1e-9);
        let (rk, cents) = crate::grid::resulting_key(12, d.pitch_semitones());
        assert_eq!((rk, cents), (13, -32));
        d.toggle_keylock();
        assert_eq!(d.key_shift, 0);
        // Key Lock Mode Scratch: off below -30 % or above +50 %
        e.keylock_scratch = true;
        e.push_switches();
        let d = &mut e.decks[0];
        d.range = 100.0;
        d.tempo = -0.4;
        assert!(!d.keylock_active(d.speed()));
        d.tempo = -0.2;
        assert!(d.keylock_active(d.speed()));
        d.tempo = 0.6;
        assert!(!d.keylock_active(d.speed()));
    }

    #[test]
    fn autogain_ticked_sets_the_loaded_decks_gain() {
        // HV-016 M4: ticking Enable Autogain sets loaded decks to their analysed gain at once
        let mut e = engine();
        e.decks[0].auto_gain_db = Some(-6.0);
        e.decks[0].gain = 0.9;
        e.decks[1].auto_gain_db = None;
        e.decks[1].gain = 0.8;
        e.decks[2].auto_gain_db = Some(3.0); // no track on deck C
        e.decks[2].gain = 0.6;
        crate::mixer::autogain_loaded(&mut e.decks);
        assert_eq!(e.decks[0].gain, crate::mixer::gain_knob_for_db(-6.0));
        assert_eq!((e.decks[1].gain, e.decks[2].gain), (0.8, 0.6), "no analysed gain or no track: unchanged");
    }

    #[test]
    fn loop_size_click_starts_a_loop_and_active_brings_back_stored_loops() {
        let mut e = engine();
        let d = &mut e.decks[0];
        d.pos = 12.0 * BL;
        d.loop_size_click(6); // 2 beats
        assert!(d.loop_on);
        assert!((d.loop_out - d.loop_in - 2.0 * BL).abs() < 1e-6);
        assert_eq!(d.loop_in, 12.0 * BL);
        // another size changes the running loop
        d.loop_size_click(7);
        assert!(d.loop_on && (d.loop_out - d.loop_in - 4.0 * BL).abs() < 1e-6);
        // the size that is looping, pressed again, switches the loop off where the playhead is (HV-018)
        let at = d.pos;
        d.loop_size_click(7);
        assert!(!d.loop_on && d.pos == at, "loop off, no jump");
        // and a size starts a new loop again
        d.loop_size_click(8);
        assert!(d.loop_on && (d.loop_out - d.loop_in - 8.0 * BL).abs() < 1e-6);
        d.toggle_loop();
        assert!(!d.loop_on && d.loop_out > d.loop_in, "the markers stay");
        // ACTIVE: the next stored loop ahead of the playhead
        d.cues.push(CuePoint::new(CueType::Loop, 40.0 * BL, 4.0 * BL));
        d.pos = 20.0 * BL;
        d.toggle_loop();
        assert!(d.loop_on && d.loop_in == 40.0 * BL && d.loop_out == 44.0 * BL);
        d.toggle_loop();
        // backward loop: ends at the playhead
        d.pos = 60.0 * BL;
        d.backward_loop(7);
        assert!(d.loop_on && d.loop_out == 60.0 * BL && d.loop_in == 56.0 * BL);
        // MOVE page: Loop mode moves the loop and the playhead with it
        let p = d.pos;
        d.move_by(MoveMode::Loop, MoveSize::Beats(5), 1.0);
        assert_eq!((d.loop_in, d.loop_out), (57.0 * BL, 61.0 * BL));
        assert!((d.pos - (p + BL)).abs() < 1e-6);
        d.move_by(MoveMode::LoopOut, MoveSize::Beats(5), -1.0);
        assert_eq!(d.loop_out, 60.0 * BL);
        // Loops Auto-Detect Size: a short track loops as a whole when loaded
        d.load(synth(6.0, 120.0), None);
        assert!(d.loop_on && d.loop_in == 0.0);
        d.load(synth(30.0, 120.0), None);
        assert!(!d.loop_on);
    }

    #[test]
    fn store_map_and_duplicate() {
        let mut e = engine();
        e.snap = false;
        e.push_switches();
        let d = &mut e.decks[0];
        d.cue = 3.0 * SR;
        assert_eq!(d.store_cue(), Some(0));
        assert_eq!(d.cues[0].hotcue, Some(0));
        d.cue = 7.0 * SR;
        d.store_cue();
        assert_eq!(d.cues[1].hotcue, Some(1));
        // MAP the second cue onto hotcue 5: hotcue 2 is empty now
        d.map_hotcue(1, 4);
        assert_eq!(d.hotcue_index(1), None);
        assert_eq!(d.hotcue_index(4), Some(1));
        d.pos = 33.0 * SR;
        d.playing = true;
        e.duplicate(0, 2);
        let c = &e.decks[2];
        assert!(c.playing && c.pos == 33.0 * SR && c.cues.len() == 2 && c.lib_idx == Some(0));
    }
    // ---- HV-099: cues, loops and jumps on the grid

    /// A click on every beat from beat `from` on (none before it), the grid `offset` frames in.
    fn click_track(secs: f64, bpm: f64, offset: f64, from: f64) -> Arc<Track> {
        let frames = (secs * SR) as usize;
        let beat = 60.0 / bpm * SR;
        let mut data = vec![0.0f32; frames * 2];
        let mut k = from;
        loop {
            let at = offset + k * beat;
            if at + 900.0 >= frames as f64 {
                break;
            }
            // starts on the frame after the beat line (a click is heard from its first frame)
            let i0 = at.ceil() as usize;
            for i in i0..i0 + 880 {
                let t = (i as f64 - at) / SR;
                let v = (0.4 * (2.0 * std::f64::consts::PI * 880.0 * t).sin()) as f32;
                data[2 * i] = v;
                data[2 * i + 1] = v;
            }
            k += 1.0;
        }
        Arc::new(Track {
            title: "clicks".into(),
            artist: "a".into(),
            sr: SR as u32,
            data,
            frames,
            bpm,
            grid_offset: offset,
            auto_bpm: bpm,
            auto_grid: offset,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: None,
        })
    }

    fn off_grid(d: &Deck, p: f64) -> f64 {
        p - d.grid.pos_of_beat(d.grid.beats(p).round())
    }

    /// A small deterministic random sequence for the press positions.
    fn lcg(s: &mut u64) -> f64 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 11) as f64 / (1u64 << 53) as f64
    }

    #[test]
    fn hv099_cue_hotcue_and_loop_points_land_on_the_grid_within_a_sample() {
        for (bpm, offset) in [(120.0, 0.0), (123.7, 5371.3), (128.0, 812.0), (174.0, 13.75), (93.3, 20000.4)] {
            let mut e = Engine::new(SR as f32);
            e.snap = true;
            e.quant = true;
            e.decks[0].load(click_track(240.0, bpm, offset, 0.0), Some(0));
            e.push_switches();
            let mut seed = 7u64;
            for k in 0..20 {
                let d = &mut e.decks[0];
                let bl = d.grid.beat_len_at(0.0);
                // anywhere from a tenth of a beat early to a tenth late of a beat line (a hand)
                let b = 16.0 + 4.0 * k as f64 + (lcg(&mut seed) - 0.5) * 0.2 + if k % 2 == 0 { 0.0 } else { 0.45 * (lcg(&mut seed) - 0.5) };
                d.pos = d.grid.pos_of_beat(b);
                d.playing = k % 3 != 0;
                // hotcue on a playing or stopped deck
                d.hotcue_down(k % 8);
                d.hotcue_up(k % 8);
                let i = d.hotcue_index(k % 8).unwrap();
                assert!(off_grid(d, d.cues[i].pos).abs() < 1.0, "{bpm} BPM hotcue {} samples off", off_grid(d, d.cues[i].pos));
                d.delete_cue(i);
                // auto loop: in and out on beats, the loop around or just ahead of the playhead
                d.start_auto_loop();
                assert!(off_grid(d, d.loop_in).abs() < 1.0 && off_grid(d, d.loop_out).abs() < 1.0, "{bpm} BPM loop {} {}", off_grid(d, d.loop_in), off_grid(d, d.loop_out));
                assert!(d.loop_in <= d.pos + 0.25 * bl + 1.0);
                d.loop_off();
                // loop in / out, and a backward loop
                d.loop_in_press();
                assert!(off_grid(d, d.loop_in).abs() < 1.0 && off_grid(d, d.cue).abs() < 1.0);
                d.pos += 2.0 * bl;
                d.loop_out_press();
                assert!(d.loop_on && off_grid(d, d.loop_out).abs() < 1.0, "{bpm} BPM loop out {}", off_grid(d, d.loop_out));
                d.loop_off();
                d.backward_loop(5);
                assert!(off_grid(d, d.loop_in).abs() < 1.0 && off_grid(d, d.loop_out).abs() < 1.0);
                d.loop_off();
                // the Floating Cue Point on a stopped deck
                d.playing = false;
                d.pos = d.grid.pos_of_beat(b + 0.3);
                d.cue_down();
                d.cue_up();
                assert!(off_grid(d, d.cue).abs() < 1.0, "{bpm} BPM cue {}", off_grid(d, d.cue));
            }
        }
    }

    /// Press a hotcue at phase `ph` past a beat and render: the jump is made on the next beat,
    /// lands on the cue exactly, and the beat phase goes on as if nothing had happened.
    fn quantized_jump_case(bpm: f64, offset: f64, tempo: f32, keylock: bool, ph: f64) -> (f64, f64, Vec<[f32; 2]>, usize) {
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.quant = true;
        // clicks only from beat 64: before the jump the deck is silent, so the first sound is the cue
        e.decks[0].load(click_track(120.0, bpm, offset, 64.0), Some(0));
        e.push_switches();
        let d = &mut e.decks[0];
        d.range = 100.0;
        d.tempo = tempo / 100.0;
        d.keylock = keylock;
        let mut c = CuePoint::new(CueType::Cue, d.grid.pos_of_beat(64.0), 0.0);
        c.hotcue = Some(0);
        d.cues.push(c);
        d.pos = d.grid.pos_of_beat(20.0 + ph);
        d.playing = true;
        let p0 = d.pos;
        d.hotcue_down(0);
        d.hotcue_up(0);
        let q = d.qjump.expect("waits");
        assert!((q.fire - d.grid.pos_of_beat(21.0)).abs() < 1e-6 && (q.target - d.grid.pos_of_beat(64.0)).abs() < 1e-6);
        let step = d.speed();
        // the output frame where the old stream reaches beat 21
        let fire_at = ((q.fire - p0) / step).ceil() as usize - 1;
        let (mut buf, mut dry, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..100 {
            d.render_frames(&mut buf, &mut dry, 441, SR);
            out.extend_from_slice(&buf);
        }
        // where the playhead is against where an uninterrupted deck would be, in beats past the cue
        let frames = 100.0 * 441.0;
        let want = d.grid.beats(q.target) + (d.grid.beats(p0 + frames * step) - 21.0);
        (d.grid.beats(d.pos), want, out, fire_at)
    }

    #[test]
    fn hv099_a_quantized_hotcue_waits_for_the_beat_and_lands_on_the_cue() {
        for (bpm, offset) in [(120.0, 0.0), (123.7, 5371.3), (128.0, 812.0), (174.0, 13.75)] {
            for tempo in [0.0f32, 4.0, -8.0] {
                for ph in [0.1, 0.5, 0.93] {
                    let (got, want, out, fire_at) = quantized_jump_case(bpm, offset, tempo, false, ph);
                    let bl = 60.0 * SR / bpm;
                    assert!(((got - want) * bl).abs() < 1.0, "{bpm} BPM {tempo:+} % phase {ph}: {} samples off", (got - want) * bl);
                    // the first sound is the cue's click, on the output frame of the beat
                    let first = out.iter().position(|x| x[0].abs() > 0.02).unwrap();
                    assert!((first as i64 - fire_at as i64).abs() <= 2, "{bpm} BPM {tempo:+} % phase {ph}: heard at {first}, beat at {fire_at}");
                }
            }
        }
    }

    #[test]
    fn hv099_with_key_lock_the_cue_is_heard_on_the_beat_too() {
        let mut worst = 0i64;
        for (bpm, offset) in [(120.0, 0.0), (128.0, 812.0)] {
            for tempo in [4.0f32, -8.0] {
                for ph in [0.2, 0.7] {
                    let (got, want, out, fire_at) = quantized_jump_case(bpm, offset, tempo, true, ph);
                    assert!(((got - want) * 60.0 * SR / bpm).abs() < 1.0);
                    let first = out.iter().position(|x| x[0].abs() > 0.02).unwrap();
                    let d = first as i64 - fire_at as i64;
                    worst = worst.max(d.abs());
                    // the stretcher starts over at the jump: within 1 ms of the beat
                    assert!(d.abs() <= 44, "key lock {bpm} BPM {tempo:+} % phase {ph}: heard {d} frames from the beat");
                }
            }
        }
        eprintln!("HV-099 key lock: worst {worst} frames between the beat and the first sound");
    }

    #[test]
    fn hv099_a_synced_deck_stays_in_phase_through_a_quantized_jump() {
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.quant = true;
        e.decks[0].load(click_track(120.0, 124.0, 0.0, 0.0), Some(0));
        e.decks[1].load(click_track(120.0, 128.0, 3000.0, 0.0), Some(1));
        e.push_switches();
        e.master_deck = Some(0);
        e.decks[0].playing = true;
        e.decks[1].pos = e.decks[1].grid.pos_of_beat(8.37);
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        run(&mut e, 2.0);
        assert!(crate::rt::tests::phase_gap(&e, 0, 1) < 1e-3, "synced: {}", crate::rt::tests::phase_gap(&e, 0, 1));
        let d = &mut e.decks[1];
        let mut c = CuePoint::new(CueType::Cue, d.grid.pos_of_beat(96.0), 0.0);
        c.hotcue = Some(2);
        d.cues.push(c);
        d.hotcue_down(2);
        d.hotcue_up(2);
        assert!(d.qjump.is_some());
        run(&mut e, 1.0);
        assert!(e.decks[1].qjump.is_none() && e.decks[1].pos > e.decks[1].grid.pos_of_beat(96.0));
        assert!(crate::rt::tests::phase_gap(&e, 0, 1) < 1e-3, "after the jump: {}", crate::rt::tests::phase_gap(&e, 0, 1));
        // not synced either: the deck's own phase goes on
        e.decks[1].sync = false;
        let ph = e.decks[1].phase();
        let d = &mut e.decks[1];
        let mut c = CuePoint::new(CueType::Cue, d.grid.pos_of_beat(40.0), 0.0);
        c.hotcue = Some(3);
        d.cues.push(c);
        d.hotcue_down(3);
        d.hotcue_up(3);
        let gap0 = crate::rt::tests::phase_gap(&e, 0, 1);
        run(&mut e, 1.0);
        assert!((crate::rt::tests::phase_gap(&e, 0, 1) - gap0).abs() < 1e-3 && ph >= 0.0);
    }

    #[test]
    fn hv294_a_touch_on_a_playing_deck_jumps_to_a_phrase_and_plays_on() {
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(click_track(240.0, 123.7, 5371.3, 0.0), Some(0));
        let d = &mut e.decks[0];
        d.playing = true;
        d.quant = false; // QUANT waits for the audio thread (tested with HV-099); here the jump is immediate
        d.pos = d.grid.pos_of_beat(10.0);
        // no master: nearest phrase start (beat 32), still playing, speed untouched
        let tempo = d.tempo;
        d.touch_jump(d.grid.pos_of_beat(40.0), None, 4.0, 32.0);
        assert!(d.playing && d.tempo == tempo);
        assert!((d.grid.beats(d.pos) - 32.0).abs() < 1e-6, "{}", d.grid.beats(d.pos));
        // master 5.5 beats into its phrase: the touch lands 5.5 beats into the nearest phrase
        d.touch_jump(d.grid.pos_of_beat(70.0), Some(37.5), 4.0, 32.0);
        assert!((d.grid.beats(d.pos) - 69.5).abs() < 1e-6, "{}", d.grid.beats(d.pos));
        // 16-beat phrases: beat 40 is nearest the phrase start 48
        d.pos = d.grid.pos_of_beat(10.0);
        d.touch_jump(d.grid.pos_of_beat(40.0), None, 4.0, 16.0);
        assert!((d.grid.beats(d.pos) - 48.0).abs() < 1e-6, "{}", d.grid.beats(d.pos));
        // a good grid: analysed, a marker, a song tempo
        assert!(d.good_grid());
        d.analysing = true;
        assert!(!d.good_grid(), "a neutral grid under analysis");
        d.analysing = false;
        let m = d.grid.markers[0].clone();
        d.grid.markers[0].bpm = 45.0;
        assert!(!d.good_grid(), "half-time tempo");
        d.grid.markers[0].bpm = 260.0;
        assert!(!d.good_grid(), "double-time tempo");
        d.grid.markers[0] = m;
        // no grid: whole steps of the chosen size from where it plays
        d.grid.markers.clear();
        assert!(!d.good_grid());
        d.pos = d.grid.pos_of_beat(10.0);
        d.touch_jump(d.grid.pos_of_beat(27.0), None, 8.0, 32.0);
        assert!((d.grid.beats(d.pos) - 26.0).abs() < 1e-6, "{}", d.grid.beats(d.pos));
    }

    #[test]
    fn hv099_beat_jumps_move_whole_beats_and_a_stopped_deck_lands_on_the_grid() {
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.decks[0].load(click_track(240.0, 123.7, 5371.3, 0.0), Some(0));
        e.push_switches();
        let d = &mut e.decks[0];
        // stopped between two beats: the jump lands on a beat
        d.pos = d.grid.pos_of_beat(10.37);
        d.beat_jump(4.0);
        assert!(off_grid(d, d.pos).abs() < 1.0 && (d.grid.beats(d.pos) - 14.0).abs() < 1e-6);
        d.beat_jump(-1.0);
        assert!((d.grid.beats(d.pos) - 13.0).abs() < 1e-6);
        // playing: whole beats, the phase kept (it is the deck's sync)
        d.pos = d.grid.pos_of_beat(10.37);
        d.playing = true;
        d.beat_jump(-8.0);
        assert!((d.grid.beats(d.pos) - 2.37).abs() < 1e-9);
        // SNAP off: exactly where asked
        e.snap = false;
        e.push_switches();
        let d = &mut e.decks[0];
        d.playing = false;
        d.pos = d.grid.pos_of_beat(10.37);
        d.beat_jump(4.0);
        assert!((d.grid.beats(d.pos) - 14.37).abs() < 1e-9);
    }

    #[test]
    fn hv099_a_loaded_song_starts_on_its_first_grid_beat() {
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.push_switches();
        // the first grid marker 0.3 beat in: the song starts there, not at frame 0
        let bl = 60.0 * SR / 126.0;
        e.decks[0].load(click_track(60.0, 126.0, 0.3 * bl, 0.0), Some(0));
        e.decks[0].place_on_grid();
        let d = &e.decks[0];
        assert!((d.pos - 0.3 * bl).abs() < 1e-9 && d.cue == d.pos);
        // a grid with its marker late in the song: the first beat in the track, before the marker
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(click_track(60.0, 126.0, 10.25 * bl, 0.0), Some(0));
        e.decks[0].place_on_grid();
        let d = &e.decks[0];
        assert!((d.pos - 0.25 * bl).abs() < 1e-6 && off_grid(d, d.pos).abs() < 1.0, "{}", d.pos / bl);
        // a stored Cue Point wins; SNAP off leaves the song at its start
        let d = &mut e.decks[0];
        d.cue = 12345.0;
        d.place_on_grid();
        assert_eq!(d.pos, 12345.0);
        let mut e = Engine::new(SR as f32);
        e.snap = false;
        e.push_switches();
        e.decks[0].load(click_track(60.0, 126.0, 0.3 * bl, 0.0), Some(0));
        e.decks[0].place_on_grid();
        assert_eq!(e.decks[0].pos, 0.0);
    }

    /// HV-166: a song with silence before its first beat loads cued on that beat; a stored cue, a hot cue or
    /// the setting off leave it as it was.
    #[test]
    fn hv166_a_song_with_dead_air_loads_on_its_first_beat() {
        let bl = 60.0 * SR / 126.0;
        // clicks from beat 8 on, the grid line of beat 0 at the file start (8 beats of dead air, ~3.8 s)
        let load = |first_sound_cue: bool, hot: bool, cue: f64| {
            let mut e = Engine::new(SR as f32);
            e.snap = true;
            e.push_switches();
            e.decks[0].load(click_track(60.0, 126.0, 0.0, 8.0), Some(0));
            if hot {
                let mut c = CuePoint::new(CueType::Cue, 20.0 * bl, 0.0);
                c.hotcue = Some(0);
                e.decks[0].cues.push(c);
            }
            e.decks[0].cue = cue;
            e.decks[0].first_sound_cue = first_sound_cue;
            e.decks[0].place_on_grid();
            (e.decks[0].pos, e.decks[0].cue)
        };
        let (pos, cue) = load(true, false, 0.0);
        assert!((pos - 8.0 * bl).abs() < 2.0 && cue == pos, "on beat 8, got {}", pos / bl);
        // the setting off: the first grid beat, the file start
        let (pos, _) = load(false, false, 0.0);
        assert!(pos.abs() < 1e-6, "{}", pos / bl);
        // a stored Cue Point wins
        let (pos, _) = load(true, false, 5.0 * bl);
        assert!((pos - 5.0 * bl).abs() < 1e-6);
        // a song with a hot cue is left at its first grid beat
        let (pos, _) = load(true, true, 0.0);
        assert!(pos.abs() < 1e-6);
        // HV-166 Q2: with SNAP off a song with dead air loads at its first sound itself, not on a beat
        let mut e = Engine::new(SR as f32);
        e.snap = false;
        e.push_switches();
        e.decks[0].load(click_track(60.0, 126.0, 0.0, 8.0), Some(0));
        e.decks[0].first_sound_cue = true;
        e.decks[0].place_on_grid();
        let fs = e.decks[0].track.as_ref().unwrap().first_sound_frame().unwrap() as f64;
        assert!(fs > 7.5 * bl && (e.decks[0].pos - fs).abs() < 1e-6 && e.decks[0].cue == e.decks[0].pos, "{} {}", e.decks[0].pos, fs);
        // the setting off, or sound from the first moments: the file start
        let mut e = Engine::new(SR as f32);
        e.snap = false;
        e.push_switches();
        e.decks[0].load(click_track(60.0, 126.0, 0.0, 8.0), Some(0));
        e.decks[0].place_on_grid();
        assert_eq!(e.decks[0].pos, 0.0);
        let mut e = Engine::new(SR as f32);
        e.snap = false;
        e.push_switches();
        e.decks[0].load(click_track(60.0, 126.0, 0.0, 0.0), Some(0));
        e.decks[0].first_sound_cue = true;
        e.decks[0].place_on_grid();
        assert_eq!(e.decks[0].pos, 0.0);
        // sound at once: unchanged
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.push_switches();
        e.decks[0].load(click_track(60.0, 126.0, 0.0, 0.0), Some(0));
        e.decks[0].first_sound_cue = true;
        e.decks[0].place_on_grid();
        assert!(e.decks[0].pos.abs() < 1e-6);
    }

    #[test]
    fn hv099_a_waiting_jump_goes_on_pause_and_falls_back_in_a_short_loop() {
        let mut e = Engine::new(SR as f32);
        e.snap = true;
        e.quant = true;
        e.decks[0].load(click_track(60.0, 120.0, 0.0, 0.0), Some(0));
        e.push_switches();
        let d = &mut e.decks[0];
        let mut c = CuePoint::new(CueType::Cue, 40.0 * BL, 0.0);
        c.hotcue = Some(0);
        d.cues.push(c);
        d.pos = 10.5 * BL;
        d.playing = true;
        d.hotcue_down(0);
        assert!(d.qjump.is_some());
        d.toggle_play();
        assert!(d.qjump.is_none() && !d.playing, "pause drops it");
        // in a half-beat loop the next beat never comes: the phase-keeping jump at once
        d.toggle_play();
        d.loop_in = 10.0 * BL;
        d.loop_out = 10.5 * BL;
        d.loop_on = true;
        d.pos = 10.2 * BL;
        d.hotcue_down(0);
        assert!(d.qjump.is_none() && (d.pos / BL - 40.2).abs() < 1e-6, "{}", d.pos / BL);
    }
    /// HV-144(b): a jump to a place that is not in memory is held back, the song plays on, and the jump lands when the reader
    /// has the place; nothing is silent in between.
    #[test]
    fn a_cold_jump_in_a_streamed_song_waits_for_the_reader_and_lands_with_no_underrun() {
        use crate::stream::{StreamBuf, SynthSource};
        let frames = (20.0 * 60.0 * SR) as u64;
        let sb = Arc::new(StreamBuf::start(SynthSource { frames, sr: SR as u32, decode_x: 200.0, decoded: Arc::new(std::sync::atomic::AtomicU64::new(0)) }));
        let t = Arc::new(Track {
            title: "long".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: Vec::new(),
            frames: frames as usize,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: Some(sb.clone()),
            wave: Vec::new(),
            key: None,
        });
        let mut e = engine();
        e.decks[0].load(t, Some(0));
        // (the loader waits for the start of the song to be there before it hands the track over)
        while !sb.ready(0) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 441];
        for _ in 0..50 {
            e.render(&mut buf, 2);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let before = e.decks[0].pos;
        let target = 15.0 * 60.0 * SR;
        e.decks[0].pos = target;
        e.render(&mut buf, 2);
        // held back: the playhead went on from where it was, not to the far place
        assert!(e.decks[0].pos < before + 2.0 * SR, "the jump waited: {} from {before}", e.decks[0].pos);
        let mut landed = false;
        for _ in 0..400 {
            e.render(&mut buf, 2);
            std::thread::sleep(std::time::Duration::from_millis(10));
            if e.decks[0].pos > target - SR {
                landed = true;
                break;
            }
        }
        assert!(landed, "the jump landed once the place was read");
        assert_eq!(sb.underruns(), 0, "no frame was missing on the way");
    }


    /// HV-144(b): while a streamed song's analysis runs its grid is a neutral one: SYNC, QUANT, SNAP, beat jumps and beat loops
    /// do nothing (and say so), and a SYNC that was on does not act.
    #[test]
    fn an_analysing_deck_keeps_sync_quant_snap_and_the_beat_tools_off() {
        let mut e = engine();
        e.decks[0].playing = true;
        e.decks[1].playing = true;
        e.decks[1].analysing = true;
        e.decks[1].sync = true;
        e.master_deck = Some(0);
        let before = (e.decks[1].pos, e.decks[1].tempo);
        run(&mut e, 1.0);
        // no tempo or phase follow: the deck plays on at its own speed from where it was
        assert!((e.decks[1].speed() - 1.0).abs() < 1e-9, "no tempo follow: {}", e.decks[1].speed());
        let _ = before;
        // QUANT and SNAP do nothing
        e.decks[1].quant = true;
        e.decks[1].snap = true;
        let p = e.decks[1].pos + 12345.0;
        assert_eq!(e.decks[1].quantized(p), p);
        assert_eq!(e.decks[1].snapped(p), p);
        // beat jumps and beat loops: refused
        let pos = e.decks[1].pos;
        e.decks[1].beat_jump(4.0);
        assert!(e.decks[1].refused && e.decks[1].pos == pos);
        e.decks[1].refused = false;
        e.decks[1].loop_size_click(3);
        assert!(e.decks[1].refused && !e.decks[1].loop_on);
        // when the analysis lands they work again
        e.decks[1].analysing = false;
        e.decks[1].refused = false;
        e.decks[1].beat_jump(4.0);
        assert!(!e.decks[1].refused && e.decks[1].pos != pos);
    }



    /// HV-144(b): an analysis (the Analyze dialog's, grid in seconds) lands on the deck that holds the song streamed: the "Analysing"
    /// state ends, the key and the grid arrive, and a grid the user edited, or a BPM Lock, is kept.
    #[test]
    fn an_analysis_lands_on_the_streamed_deck_unless_the_user_edited_the_grid() {
        use crate::stream::{StreamBuf, SynthSource};
        let frames = (15.0 * 60.0 * SR) as u64;
        let mk = || {
            let sb = Arc::new(StreamBuf::start(SynthSource { frames, sr: SR as u32, decode_x: 0.0, decoded: Arc::new(std::sync::atomic::AtomicU64::new(0)) }));
            Arc::new(Track { title: "long".into(), artist: "a".into(), sr: SR as u32, data: Vec::new(), frames: frames as usize, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: Some(sb), wave: Vec::new(), key: None })
        };
        let det = crate::track::Detected { bpm: 128.0, grid_offset: 0.25, key: Some(7) };
        for (edits, locked) in [(0u64, false), (3, false), (0, true)] {
            let mut e = engine();
            e.decks[0].load(mk(), Some(5));
            e.decks[0].analysing = true;
            e.decks[0].edits = edits;
            let before = e.decks[0].grid.clone();
            crate::app::land_on_streamed_decks(&mut e, 5, std::path::Path::new("nothing-saved.mp3"), &det, 0, locked, None, false);
            assert!(!e.decks[0].analysing && e.decks[0].analysed_key == Some(7), "edits {edits} locked {locked}: the state ends and the key arrives");
            if edits == 0 && !locked {
                assert!((e.decks[0].grid.bpm_at(0.0) - 128.0).abs() < 1e-6 && (e.decks[0].grid.pos_of_beat(0.0) - 0.25 * SR).abs() < 1.0, "the grid arrives");
            } else {
                assert!(e.decks[0].grid == before, "edits {edits} locked {locked}: the grid is kept");
            }
        }
        // a deck holding another song is left alone
        let mut e = engine();
        e.decks[0].load(mk(), Some(6));
        e.decks[0].analysing = true;
        crate::app::land_on_streamed_decks(&mut e, 5, std::path::Path::new("x.mp3"), &det, 0, false, None, false);
        assert!(e.decks[0].analysing);
    }


    /// HV-144(b): a streamed song's auto gain, found by the background analysis, is applied only where nobody hears it (V1+ REQ): a
    /// stopped deck at once; Internal mixing, playing off air (fader down): the knob glides a step a frame; playing on air, or any
    /// playing deck in External mixing: "Auto gain ready", applied at the next stop or by a click on the note (a glide); Autogain off:
    /// the knob stays; a locked entry: nothing.
    #[test]
    fn the_landed_auto_gain_is_applied_only_where_nobody_hears_it() {
        use crate::stream::{StreamBuf, SynthSource};
        let frames = (15.0 * 60.0 * SR) as u64;
        let mk = || {
            let sb = Arc::new(StreamBuf::start(SynthSource { frames, sr: SR as u32, decode_x: 0.0, decoded: Arc::new(std::sync::atomic::AtomicU64::new(0)) }));
            Arc::new(Track { title: "long".into(), artist: "a".into(), sr: SR as u32, data: Vec::new(), frames: frames as usize, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: Some(sb), wave: Vec::new(), key: None })
        };
        let det = crate::track::Detected { bpm: 124.0, grid_offset: 0.0, key: Some(3) };
        let target = crate::mixer::gain_knob_for_db(-9.0);
        let rig = |playing: bool, volume: f32, external: bool| {
            let mut e = engine();
            e.decks[0].load(mk(), Some(5));
            e.decks[0].analysing = true;
            e.decks[0].playing = playing;
            e.decks[0].volume = volume;
            if external {
                e.mixing = crate::outputs::MixingMode::External;
            }
            e
        };
        let land = |e: &mut Engine, locked: bool, autogain: bool| crate::app::land_on_streamed_decks(e, 5, std::path::Path::new("nothing.mp3"), &det, 0, locked, Some(-9.0), autogain);
        // Traktor's rule: a gain found after the load waits for the song's NEXT LOAD, whatever the deck is doing (stopped, off air, on air):
        // the knob never moves by itself, the note says it is ready, the entry holds the gain for the next load
        for (playing, volume) in [(false, 1.0f32), (true, 0.0), (true, 1.0)] {
            let mut e = rig(playing, volume, false);
            let start = e.decks[0].gain;
            assert_eq!(land(&mut e, false, true), 1, "playing {playing} volume {volume}");
            for _ in 0..3000 {
                e.decks[0].step_gain_ramp(1.0 / 60.0);
            }
            assert!(e.decks[0].gain == start && e.decks[0].gain_ready == Some(-9.0) && e.decks[0].auto_gain_db == Some(-9.0), "waits ({playing}, {volume})");
            // a stop does not apply it either
            e.decks[0].playing = false;
            e.decks[0].step_gain_ramp(1.0 / 60.0);
            assert!(e.decks[0].gain == start && e.decks[0].gain_ready == Some(-9.0), "not applied at a stop");
        }
        // External, playing: ready, whatever the fader (the hardware mixer is out of sight)
        let mut e = rig(true, 0.0, true);
        let start = e.decks[0].gain;
        assert_eq!(land(&mut e, false, true), 1);
        assert!(e.decks[0].gain == start && e.decks[0].gain_ready == Some(-9.0));
        // a click on the note: the glide starts (what wave.rs does), never a jump
        let g = e.decks[0].gain_ready.take().unwrap();
        e.decks[0].gain_target = Some(crate::mixer::gain_knob_for_db(g));
        e.decks[0].step_gain_ramp(1.0 / 60.0);
        assert!((e.decks[0].gain - start).abs() <= 0.0026 && e.decks[0].gain_target.is_some());
        // a new load drops a waiting gain
        let mut e = rig(true, 1.0, false);
        land(&mut e, false, true);
        e.decks[0].load(mk(), Some(6));
        assert!(e.decks[0].gain_ready.is_none());
        // Autogain off: the deck knows the gain, the knob stays; a locked entry takes nothing
        let mut e = rig(false, 1.0, false);
        let start = e.decks[0].gain;
        land(&mut e, false, false);
        assert!(e.decks[0].gain == start && e.decks[0].auto_gain_db == Some(-9.0) && e.decks[0].gain_ready.is_none());
        let mut e = rig(false, 1.0, false);
        land(&mut e, true, true);
        assert!(e.decks[0].auto_gain_db.is_none());
    }

}

#[cfg(test)]
mod end_notice_tests {
    use crate::engine::Engine;
    use std::sync::Arc;

    fn track(secs: f64) -> Arc<crate::track::Track> {
        let frames = (secs * 44100.0) as usize;
        Arc::new(crate::track::Track {
            title: "t".into(),
            artist: String::new(),
            sr: 44100,
            data: vec![0.1; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None,
            wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: None,
        })
    }

    /// A PLAY press at the end of the track, where the engine stops it, raises the notice flag.
    #[test]
    fn a_play_press_at_the_end_raises_the_notice() {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(track(10.0), Some(0));
        e.decks[0].stop_at_end = true;
        e.decks[0].pos = e.decks[0].track.as_ref().unwrap().frames as f64 - 1.0;
        assert!(e.decks[0].at_end_and_stops());
        e.decks[0].toggle_play();
        assert!(e.decks[0].end_refused, "the press at the end must be said");
    }

    /// A press anywhere else, with stop at end off, on a flux deck, or while playing, says nothing.
    #[test]
    fn a_press_elsewhere_says_nothing() {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(track(10.0), Some(0));
        e.decks[0].stop_at_end = true;
        e.decks[0].pos = 44100.0 * 5.0;
        e.decks[0].toggle_play();
        assert!(!e.decks[0].end_refused, "mid-track");
        e.decks[0].playing = false;
        e.decks[0].pos = e.decks[0].track.as_ref().unwrap().frames as f64 - 1.0;
        e.decks[0].stop_at_end = false;
        e.decks[0].toggle_play();
        assert!(!e.decks[0].end_refused, "stop at end is off: the deck plays on from the end like any other");
        // a press that stops a playing deck at the end is a stop, not a refused start
        e.decks[0].stop_at_end = true;
        e.decks[0].playing = true;
        e.decks[0].toggle_play();
        assert!(!e.decks[0].end_refused, "stopping");
        // no track: nothing
        let mut empty = Engine::new(44100.0);
        empty.decks[1].toggle_play();
        assert!(!empty.decks[1].end_refused);
    }

    fn at_end(cue: f64) -> Engine {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(track(10.0), Some(0));
        e.decks[0].stop_at_end = true;
        e.decks[0].cue = cue;
        e.decks[0].pos = e.decks[0].track.as_ref().unwrap().frames as f64 - 1.0;
        e.decks[0].playing = false;
        e
    }

    /// The user (25 Nov): "once a track is finished, play does nothing. hitting cue should take you to a cue point and stay paused until
    /// play is pressed." Every CUE route (keyboard, the screen button, a controller, a command) runs Deck::cue_down.
    #[test]
    fn cue_on_a_deck_stopped_at_its_end_goes_to_the_cue_point_and_stays_paused() {
        let mut e = at_end(44100.0 * 3.0);
        e.decks[0].cue_down();
        let d = &e.decks[0];
        assert_eq!(d.pos, 44100.0 * 3.0, "the playhead is at the cue point");
        assert_eq!(d.cue, 44100.0 * 3.0, "no new cue point at the end");
        assert!(!d.playing && d.hold.is_none(), "paused, no preview");
        let mut e = at_end(44100.0 * 3.0);
        e.decks[0].cue_down();
        e.decks[0].cue_up(); // held and let go: nothing more happens
        assert!(!e.decks[0].playing && e.decks[0].pos == 44100.0 * 3.0);
        // PLAY then plays from the cue point
        e.decks[0].toggle_play();
        assert!(e.decks[0].playing && !e.decks[0].end_refused);
    }

    /// No cue point set: the Floating Cue Point of a loaded track is its start.
    #[test]
    fn with_no_cue_point_cue_at_the_end_goes_to_the_start_of_the_track() {
        let mut e = at_end(0.0);
        e.decks[0].cue_down();
        assert_eq!((e.decks[0].pos, e.decks[0].cue, e.decks[0].playing), (0.0, 0.0, false));
    }

    /// Everywhere else CUE does what it did: a paused deck sets the cue point and previews while held; a playing deck returns to the cue.
    #[test]
    fn cue_elsewhere_is_unchanged() {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(track(10.0), Some(0));
        e.decks[0].snap = false;
        e.decks[0].pos = 44100.0 * 5.0;
        e.decks[0].cue_down();
        assert_eq!(e.decks[0].cue, 44100.0 * 5.0, "a paused deck sets the cue point at the playhead");
        assert!(e.decks[0].playing && e.decks[0].hold.is_some(), "and previews while held");
        e.decks[0].cue_up();
        assert!(!e.decks[0].playing && e.decks[0].pos == 44100.0 * 5.0);
        e.decks[0].pos = 44100.0 * 8.0;
        e.decks[0].playing = true;
        e.decks[0].cue_down();
        assert!(!e.decks[0].playing && e.decks[0].pos == 44100.0 * 5.0, "a playing deck returns to the cue point");
        // stop at end off: the end is just a position, CUE sets the cue point there as ever
        let mut e = at_end(44100.0 * 3.0);
        e.decks[0].stop_at_end = false;
        e.decks[0].snap = false;
        e.decks[0].cue_down();
        assert!(e.decks[0].hold.is_some(), "stop at end off: the old behaviour");
    }
}
