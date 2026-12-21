use super::*;

impl Engine {
    /// Master Clock tempo now (with the bend buttons).
    pub fn clock_tempo(&self) -> f64 {
        self.clock_bpm * (1.0 + self.clock_bend as f64 * BEND_AMOUNT as f64 * self.bend_sens as f64 / 100.0)
    }
    /// Tempo of the tempo master (deck, or the Master Clock).
    pub fn master_bpm(&self) -> f64 {
        match self.master_deck {
            Some(m) => self.decks[m].bpm().unwrap_or(self.clock_bpm),
            None => self.clock_tempo(),
        }
    }
    /// HV-294: the playing tempo master's grid beat, when it is another deck than `d` (touch jump, setting B).
    pub fn master_beats_for(&self, d: usize) -> Option<f64> {
        self.master_deck.filter(|&m| m != d && self.decks[m].playing && self.decks[m].track.is_some()).map(|m| self.decks[m].beats())
    }
    /// Beat phase 0..1 of the tempo master.
    /// What the app's deck housekeeping does every frame for stabs (`Deck::release_stab_if_due`), for the tests that
    /// drive a mirror engine without the app.
    #[cfg(test)]
    pub fn deck_release_for_test(&mut self) {
        for d in self.decks.iter_mut() {
            d.release_stab_if_due();
        }
    }
    pub fn master_phase(&self) -> f64 {
        match self.master_deck {
            Some(m) => self.decks[m].phase(),
            None => self.fx_clock.rem_euclid(1.0),
        }
    }
    /// Set the Master Clock tempo (display entry, TAP, Tempo Up / Down). With a deck as tempo
    /// master, the deck's tempo is moved to it (**estimated**), so the clock keeps following it.
    pub fn set_clock_bpm(&mut self, bpm: f64) {
        let bpm = bpm.clamp(CLOCK_MIN_BPM, CLOCK_MAX_BPM);
        self.clock_bpm = bpm;
        if let Some(m) = self.master_deck {
            let d = &mut self.decks[m];
            if let Some(tb) = d.track_bpm() {
                d.tempo = (((bpm / tb - 1.0) * 100.0 / d.range as f64) as f32).clamp(-1.0, 1.0);
            }
        }
    }
    /// The Master Control panel's MASTER button: the Master Clock becomes tempo master (AUTO off).
    pub fn clock_as_master(&mut self) {
        self.auto_master = false;
        self.master_deck = None;
    }
    /// HV-089: SYNC pressed on the deck that is tempo master (it went on, or off when it was
    /// already lit): the Master Clock takes over at the deck's tempo, with its beat where the
    /// deck's is (the effects' clock already runs on the master deck's beat grid), so nothing
    /// jumps; the deck turns from MASTER to SYNC and follows the clock; the clock holds the tempo
    /// (AUTO off, as the clock's own MASTER button does) until it is changed or a deck's MASTER
    /// is pressed. From the screen, the X1, the keyboard and MIDI alike (all set the deck's SYNC).
    pub(crate) fn sync_hands_to_clock(&mut self) {
        if !self.sync_to_clock {
            return;
        }
        let Some(m) = self.master_deck else { return };
        let d = &self.decks[m];
        if d.sync == d.sync_prev || d.track.is_none() {
            return;
        }
        if let Some(b) = d.bpm().filter(|b| *b > 1.0) {
            self.clock_bpm = b.clamp(CLOCK_MIN_BPM * 0.5, CLOCK_MAX_BPM * 2.0);
        }
        if let Some(m0) = self.master_deck.filter(|&m| self.decks[m].playing) {
            self.fx_clock = self.decks[m0].beats();
        }
        self.master_deck = None;
        self.auto_master = false;
        let d = &mut self.decks[m];
        d.sync = true;
        // not a fresh press for the alignment below: the deck is already where the clock is
        d.sync_prev = true;
    }

    /// A deck's MASTER button. With AUTO on, a stopped deck is ignored: Traktor shows no change
    /// and the deck does not become master (1.F3). AUTO off takes any loaded deck. A lit SYNC
    /// stays lit (HV-033): the master follows nobody, and the deck follows again when another
    /// deck is master.
    pub fn set_master_deck(&mut self, d: usize) {
        if self.decks[d].track.is_some() && (!self.auto_master || self.decks[d].playing) {
            self.master_deck = Some(d);
        }
    }
    /// A deck is heard on the main output: its channel fader is up and the crossfader lets it
    /// through ("on-air", manual 1702-1704).
    pub fn on_air(&self, i: usize) -> bool {
        // External mixing: the channel faders and crossfader are on the hardware mixer, out of
        // sight, so a deck counts as heard (Traktor syncs normally with Only On-Air Decks can be
        // Tempo Master on in External mode). The internal ones are bypassed and say nothing.
        if self.mixing == MixingMode::External {
            return true;
        }
        let d = &self.decks[i];
        let (gl, gr) = Self::xf_gains(self.xfader, self.xf_curve);
        let xg = match d.xf_side {
            XfSide::Left => gl,
            XfSide::Right => gr,
            XfSide::Thru => 1.0,
        };
        d.volume > 0.01 && xg > 0.01
    }

    /// The limiter of the mixing mode in use (the Internal or the External Mixing Mode section of
    /// the Mixer page): its Enabled switch and its type. The LIMITER / BOOST label under MAIN and
    /// the Maximizer page act on this one (manual 747-750, 2102-2105, 7163-7167).
    pub fn active_limiter(&mut self) -> (&mut bool, LimiterType) {
        if self.mixing == MixingMode::External {
            (&mut self.ext.limiter, self.ext.limiter_type)
        } else {
            (&mut self.limiter_on, self.limiter_type)
        }
    }
    /// The Maximizer runs in the mixing mode in use (selected as the type and Enabled).
    pub fn maximizer_active(&mut self) -> bool {
        let (on, t) = self.active_limiter();
        *on && t == LimiterType::Maximizer
    }
    /// Select the Maximizer and enable it in the mixing mode in use.
    pub fn use_maximizer(&mut self) {
        if self.mixing == MixingMode::External {
            self.ext.limiter_type = LimiterType::Maximizer;
            self.ext.limiter = true;
        } else {
            self.limiter_type = LimiterType::Maximizer;
            self.limiter_on = true;
        }
    }

    /// Copy the master switches and transport preferences onto the decks (each block, and by
    /// the user interface before it calls deck actions).
    pub fn push_switches(&mut self) {
        let (snap, quant, cup, stop, ks, ad) = (self.snap, self.quant, self.cup_release, self.stop_at_end, self.keylock_scratch, self.autodetect_secs);
        for d in self.decks.iter_mut() {
            d.snap = snap;
            d.quant = quant;
            d.cup_release = cup;
            d.stop_at_end = stop;
            d.keylock_scratch = ks;
            d.autodetect_secs = ad;
        }
    }

    /// Change the output sample rate (when another sound card is chosen).
    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.out_sr).abs() > 0.5 {
            self.out_sr = sr;
            self.fx.set_rate(sr);
            for d in self.decks.iter_mut() {
                d.mfx = fx::MixerFxProc::new(sr);
                if d.kl.is_some() {
                    d.kl = Some(Box::new(Keylock::new(sr)));
                }
                // no stream runs here: the stem stretchers are made again for the new rate
                if let Some(p) = d.stem_pack.take() {
                    d.stem_pack = Some(StemPack::new(p.stems.clone(), sr));
                }
            }
        }
    }

    /// Make the key lock stretchers (they allocate). Called where the engine is made, off the audio
    /// thread (rt::pair), and by the tests; a deck without one plays plain resampled sound.
    pub fn pool_prepare(&mut self) {
        if self.pool.is_none() {
            self.pool = crate::workpool::Pool::new(crate::workpool::Pool::default_workers()).map(std::sync::Arc::new);
        }
    }

    pub fn stretch_prepare(&mut self) {
        let sr = self.out_sr;
        for d in self.decks.iter_mut() {
            if d.kl.is_none() {
                d.kl = Some(Box::new(Keylock::new(sr)));
            }
        }
    }

    /// Allocate effect instances for the channels assigned to the FX units, for an engine used
    /// on one thread (the tests). The app's audio engine gets them from rt::Link instead.
    #[cfg(test)]
    pub fn fx_prepare(&mut self) {
        let mut a = [[false; fx::NUNITS]; NDECKS];
        for d in 0..NDECKS {
            a[d] = self.decks[d].fx;
        }
        self.fx.prepare(a);
    }

    /// Memory the engine keeps for rendering (block buffers, loop recorder, effect instances),
    /// for the long-run test.
    #[cfg(test)]
    pub fn footprint(&self) -> usize {
        let bufs: usize = self.deck_buf.iter().map(|b| b.capacity()).sum();
        let procs = (0..fx::NUNITS)
            .flat_map(|u| (0..NDECKS).flat_map(move |d| (0..3).map(move |s| (u, d, s))))
            .filter(|&(u, d, s)| self.fx.units[u].proc_kind(d, s).is_some())
            .count();
        bufs * 8 + self.looprec.capacity() * 24 + procs
    }

    /// Crossfader gains (left, right). Estimated curve, see MECHANICS.md.
    pub fn xf_gains(pos: f32, curve: f32) -> (f32, f32) {
        let x = (pos.clamp(-1.0, 1.0) + 1.0) * 0.5;
        let w = 1.0 - 0.96 * curve.clamp(0.0, 1.0);
        let l = (PI * 0.5 * ((1.0 - x) / w).clamp(0.0, 1.0)).sin();
        let r = (PI * 0.5 * (x / w).clamp(0.0, 1.0)).sin();
        (l, r)
    }

    pub fn start_auto_fade(&mut self, to_right: bool) {
        self.xf_target = Some(if to_right { 1.0 } else { -1.0 });
    }

    /// Automatic Tempo Master Assignment (AUTO, manual 1686-1694): a deck that starts playing
    /// becomes the tempo master when the current master is not playing; when the master deck
    /// stops or ends, a playing synced deck takes over; when none is left, the Master Clock does.
    /// With Only On-Air Decks can be Tempo Master, only decks heard on the main output count.
    /// AUTO off: the master stays as chosen (a deck that is unloaded hands over to the clock).
    pub fn update_master(&mut self) {
        let q: [bool; NDECKS] = std::array::from_fn(|i| {
            let d = &self.decks[i];
            d.playing && d.track.is_some() && !(self.mute_cd && i >= 2) && (!self.on_air_master || self.on_air(i))
        });
        let prev = self.qualified_prev;
        self.qualified_prev = q;
        if !self.auto_master {
            if let Some(m) = self.master_deck {
                if self.decks[m].track.is_none() {
                    self.master_deck = None;
                }
            }
            return;
        }
        if let Some(m) = self.master_deck {
            if q[m] {
                return;
            }
        }
        let cur = self.master_deck;
        // a deck that becomes the tempo master by AUTO has nothing to follow and plays on at its
        // tempo. Its SYNC stays lit (HV-033, the user's requirement; Traktor puts it out), so
        // the next track loaded onto it follows the master of that time.
        if let Some(s) = (0..NDECKS).find(|&i| q[i] && self.decks[i].sync && Some(i) != cur) {
            self.master_deck = Some(s);
            return;
        }
        if let Some(s) = (0..NDECKS).find(|&i| q[i] && !prev[i]) {
            // HV-230: while Loop Deck loops play, a deck that starts without SYNC does not take the tempo master from the Master Clock: it plays
            // at its own tempo and every loop stays as it is (a master change re-times all of them, one key lock stretcher each). SYNC on, or
            // the MASTER button (`set_master_deck`), behave as before; with no loop playing the rule above is unchanged.
            if !self.decks[s].sync && self.loops_active() {
                self.loops_kept_clock = self.loops_kept_clock.wrapping_add(1);
                self.master_deck = None;
                return;
            }
            self.master_deck = Some(s);
            return;
        }
        self.master_deck = None;
    }

    /// HV-230: a Loop Deck loop is playing, or on its way to play (armed or recording).
    pub fn loops_active(&self) -> bool {
        self.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| matches!(l.rec.state, looprec::State::Armed | looprec::State::Recording) || (l.rec.state == looprec::State::Ready && l.rec.playing)))
    }

    // ---- Sync (manual: Tempo Master, Sync Modes) ------------------------------------------
    //
    // A deck with SYNC on follows the tempo master, a playing deck or the Master Clock.
    //  * Tempo: the deck's speed is set to master BPM / track BPM every block. The fader holds an
    //    f32 inside its range; `Deck::trim` carries the exact f64 value (and whatever lies beyond
    //    the range), so the rate is right to the last digit.
    //  * Phase (BeatSync): the beat phase of the deck is compared with the master's every block and
    //    the deck's rate is nudged to pull it in (a few tenths of a percent for a millisecond of
    //    error: a first-order loop), so there are no jumps and no pitch to hear with key lock.
    //    Only a press of SYNC, a deck starting to play, leaving a loop, or an error beyond a
    //    fraction of a beat (a jump the player made) moves the playhead.
    //  * TempoSync follows the tempo only; the phase is aligned when SYNC is pressed.

    /// Does the tempo master have a beat to follow? (A deck needs a track; the clock always does.)
    pub(crate) fn master_ready(&self) -> bool {
        self.master_deck.is_none_or(|m| self.decks[m].track.is_some())
    }

    /// Match deck `i` to the tempo master (a deck or the Master Clock); with `phase`, also line up
    /// its beats.
    pub fn sync_deck(&mut self, i: usize, phase: bool) {
        if self.master_deck == Some(i) || self.decks[i].track.is_none() || !self.master_ready() {
            return;
        }
        self.follow_tempo(i, false);
        // pressing SYNC aligns the phase in both modes (manual, Preferences > Transport > Sync Mode)
        if phase && self.phase_moves(i) {
            self.align_phase(i);
        }
    }

    /// Set deck `i`'s speed to the master's tempo exactly. With `ignore_bend` (BeatSync) the bend
    /// buttons do nothing: the phase belongs to the beat grid, not to the hand.
    pub(crate) fn follow_tempo(&mut self, i: usize, ignore_bend: bool) -> Option<()> {
        let mbpm = self.master_bpm();
        let d = &mut self.decks[i];
        let need = mbpm / d.track_bpm()?; // speed this deck needs
        // the fader's own position is kept, to come back to when SYNC ends on a stopped deck
        d.fader_tempo.get_or_insert(d.tempo);
        d.tempo = (((need - 1.0) * 100.0 / d.range as f64) as f32).clamp(-1.0, 1.0);
        let base = d.fader_speed() + if ignore_bend { d.bend as f64 } else { 0.0 };
        d.trim = if base > 1e-6 { need / base - 1.0 } else { 0.0 };
        Some(())
    }

    /// SYNC is off on deck `i`, or deck `i` is the tempo master: a stopped deck goes back to the
    /// tempo fader's own position (Traktor); a playing deck keeps the tempo it was synced to, and
    /// so does the tempo master, SYNC lit or not (the Master Clock follows its tempo, and its
    /// fader is the user's again).
    pub(crate) fn release_fader(&mut self, i: usize) {
        let master = self.master_deck == Some(i);
        let d = &mut self.decks[i];
        if d.sync && !master {
            return; // still on, only waiting (no track, or no master to follow yet)
        }
        if let Some(t) = d.fader_tempo.take() {
            if !d.playing && !master {
                d.tempo = t;
            }
        }
    }

    /// Move deck `i` to the nearest place where its beats fall on the master's.
    pub(crate) fn align_phase(&mut self, i: usize) {
        let target = self.master_phase();
        let d = &mut self.decks[i];
        // phase from the grid zone at the playhead (multi-marker beatgrids, manual 1735-1738)
        let diff = wrap_half(target - d.grid.phase(d.pos - d.latency));
        let bl = d.beat_len();
        let mut np = d.pos + diff * bl;
        // at the very start of a song move forward one beat instead of before the start
        while np < 0.0 && bl > 0.0 {
            np += bl;
        }
        // HV-168: inside an active loop the lined-up place is wrapped into it (a whole number of beats, as the loop is
        // played), so a cue inside a loop stays inside it
        if d.loop_on && d.loop_out > d.loop_in && d.pos >= d.loop_in && d.pos < d.loop_out && (np < d.loop_in || np >= d.loop_out) {
            np = d.loop_in + (np - d.loop_in).rem_euclid(d.loop_out - d.loop_in);
        }
        d.pos = np;
    }

    /// HV-168: phase may be moved on deck `i`: not while the deck, or the deck that is the tempo master, loops less
    /// than one beat (a fraction-of-a-beat loop has no steady beat to line up to: Traktor keeps its beat, Mixxx turns
    /// its trim off).
    pub(crate) fn phase_moves(&self, i: usize) -> bool {
        let short = |d: &Deck| d.loop_on && d.loop_out > d.loop_in && d.loop_out - d.loop_in < d.beat_len() - 1e-6;
        !short(&self.decks[i]) && self.master_deck.is_none_or(|m| m == i || !short(&self.decks[m]))
    }

    /// The master has a beat phase that moves: a playing deck, or the Master Clock.
    pub(crate) fn master_runs(&self) -> bool {
        self.master_deck.is_none_or(|m| self.decks[m].playing)
    }

    /// One block of following the master for deck `i` (tempo, and in BeatSync the phase).
    pub(crate) fn lock_deck(&mut self, i: usize) {
        let phase_lock = self.beat_sync;
        if self.follow_tempo(i, phase_lock).is_none() {
            return;
        }
        // HV-185 SYNC landing: the tempo ramps from the speed before the landing to the master's, whatever the gap, at the rate a
        // full 6 % Glide uses (6 % in `PHASE_LOCK_SECS`); it never steps
        let base_trim = self.decks[i].trim;
        if self.decks[i].landing {
            let need = self.master_bpm() / self.decks[i].track_bpm().unwrap_or(f64::NAN);
            if let Some(s0) = self.decks[i].land_s0.take() {
                self.decks[i].land_c = if need.is_finite() && need > 0.0 { s0 / need - 1.0 } else { 0.0 };
            }
            let step = GLIDE_MAX / PHASE_LOCK_SECS * self.block_secs;
            let c = self.decks[i].land_c;
            self.decks[i].land_c = c - c.clamp(-step, step);
            // the speed is the match times (1 + what is left to ramp): exact, whatever the fader's own position
            self.decks[i].trim = (1.0 + base_trim) * (1.0 + self.decks[i].land_c) - 1.0;
        }
        if !(phase_lock && self.decks[i].playing && self.master_runs()) {
            return;
        }
        if !self.phase_moves(i) {
            return; // tempo only
        }
        let e = wrap_half(self.master_phase() - self.decks[i].phase()); // beats; > 0: the deck is behind
        if self.decks[i].stab_unaligned {
            // HV-168 Performative: a cue stab is not corrected while it is held (PLAY lines it up, `control_block`).
            if !self.cue_stab_glide && !self.decks[i].landing {
                return;
            }
            // Glide: decided once, at the start: a stab within the dead zone is never corrected (the deck keeps its
            // offset until it stops or SYNC is pressed); a bigger one is pulled in, at most 6 %
            if !self.decks[i].glide_decided {
                self.decks[i].glide_decided = true;
                self.decks[i].glide_on = e.abs() > GLIDE_DEAD_BEATS;
            }
            if !self.decks[i].glide_on {
                return;
            }
            let secs = e * 60.0 / self.master_bpm().max(1.0);
            if self.decks[i].landing {
                // the tempo ramp and, on top of it, the phase pull (inside 6 %)
                if secs.abs() < GLIDE_DONE_SECS && self.decks[i].land_c.abs() < 1e-9 {
                    let d = &mut self.decks[i];
                    d.landing = false;
                    d.stab_unaligned = false;
                    d.glide_on = false;
                    d.glide_decided = false;
                    return;
                }
                let ramp = (1.0 + base_trim) * (1.0 + self.decks[i].land_c) - 1.0;
                // the phase pull may only use the headroom the tempo ramp leaves under 6 % (HV-185: the first step of the Yoga check was 9.46 %,
                // 5 % of ramp plus 4.46 % of pull): the speed is never more than 6 % off the master at any block of the landing
                let head = (GLIDE_MAX - self.decks[i].land_c.abs()).max(0.0);
                self.decks[i].trim = ramp + (secs / PHASE_LOCK_SECS).clamp(-head, head);
                return;
            }
            if secs.abs() < GLIDE_DONE_SECS {
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
                return;
            }
            self.decks[i].trim += (secs / PHASE_LOCK_SECS).clamp(-GLIDE_MAX, GLIDE_MAX);
            return;
        }
        if e.abs() > PHASE_SNAP_BEATS {
            self.align_phase(i);
            return;
        }
        let secs = e * 60.0 / self.master_bpm().max(1.0);
        self.decks[i].trim += (secs / PHASE_LOCK_SECS).clamp(-PHASE_LOCK_MAX, PHASE_LOCK_MAX);
    }

    /// The control side of a block, before any sound is made: the switches, the tempo master, the
    /// Master Clock and SYNC. `render_block` and the silent simulation of the tests both run it.
    pub(crate) fn control_block(&mut self) {
        self.push_switches();
        if self.mute_cd {
            for d in &mut self.decks[2..] {
                if d.playing {
                    d.diag.stop(crate::playdiag::Why::MuteCd);
                }
                d.playing = false;
            }
        }
        self.sync_hands_to_clock();
        self.update_master();
        // the Master Clock follows the master deck (manual 756-757)
        if let Some(m) = self.master_deck {
            if let Some(b) = self.decks[m].bpm().filter(|b| *b > 1.0) {
                self.clock_bpm = b.clamp(CLOCK_MIN_BPM * 0.5, CLOCK_MAX_BPM * 2.0);
            }
        }
        let follows = |e: &Engine, i: usize| e.decks[i].sync && !e.decks[i].analysing && e.decks[i].track.is_some() && e.master_deck != Some(i) && e.master_ready();
        for i in 0..NDECKS {
            let d = &self.decks[i];
            let (playing, was, pressed, resync) = (d.playing, d.was_playing, d.sync && !d.sync_prev, d.resync);
            // HV-144(b): the analysis of a streamed song has just landed on a playing deck whose SYNC was armed meanwhile
            let landed = d.analysing_prev && !d.analysing && d.sync && d.sync_prev && playing;
            // HV-168: a deck that starts playing because CUE (or a hot cue) is held is a stab: it plays from its cue
            // point without a phase jump, whatever the stab mode
            let stab_start = playing && !was && d.hold.is_some();
            self.decks[i].resync = false;
            if stab_start && self.beat_sync && follows(self, i) {
                self.decks[i].stab_unaligned = true;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            }
            // SYNC landing (ruling (c)): no instant tempo step, no phase jump: the smooth path (see `lock_deck`)
            if landed && !stab_start && self.beat_sync && follows(self, i) && self.phase_moves(i) {
                let d = &mut self.decks[i];
                d.landing = true;
                d.land_s0 = Some(d.speed());
                d.land_c = 0.0;
                d.stab_unaligned = true;
                d.glide_decided = true;
                d.glide_on = true;
            }
            // SYNC pressed: the beat is lined up as always, whatever a stab left
            if pressed {
                self.decks[i].landing = false;
                self.decks[i].land_s0 = None;
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            }
            // SYNC pressed, a synced deck that starts playing (BeatSync re-aligns when the deck
            // plays normally again; TempoSync only on SYNC, manual), or a loop left (the original
            // does it by default): line the beats up
            if follows(self, i) && playing && (pressed || (self.beat_sync && !was && !stab_start) || (resync && self.phase_sync_on_exit)) {
                self.sync_deck(i, true);
            }
        }
        // HV-168: what becomes of a stab that was not lined up
        for i in 0..NDECKS {
            if !self.decks[i].stab_unaligned {
                continue;
            }
            if !self.decks[i].playing || !follows(self, i) || !self.beat_sync {
                // the stab ended (CUE released), or the deck is no longer following
                self.decks[i].landing = false;
                self.decks[i].land_s0 = None;
                self.decks[i].stab_unaligned = false;
                self.decks[i].glide_on = false;
                self.decks[i].glide_decided = false;
            } else if self.decks[i].hold.is_none() && !self.cue_stab_glide && !self.decks[i].landing {
                // Performative: PLAY (CUE held, then PLAY) keeps the deck going: it snaps onto the grid
                self.decks[i].stab_unaligned = false;
                self.sync_deck(i, true);
            }
        }
        for d in self.decks.iter_mut() {
            d.was_playing = d.playing;
            d.sync_prev = d.sync;
            d.analysing_prev = d.analysing;
        }
        // keep synced decks locked to the master
        for i in 0..NDECKS {
            if follows(self, i) {
                self.lock_deck(i);
            } else {
                self.decks[i].trim = 0.0;
                self.release_fader(i);
            }
        }
    }

    /// Advance the effects' master clock over a block. Returns the master tempo, the beat position
    /// at the start of the block and the beats per frame.
    /// HV-147: the deck the Loop Recorder locks to when Record is pressed: the deck that is playing; with several playing, the tempo
    /// master, else the loudest by its own output level; none playing: None (the Master Clock).
    pub fn loop_source_deck(&self) -> Option<usize> {
        let playing: Vec<usize> = (0..NDECKS).filter(|&i| self.decks[i].playing && self.decks[i].track.is_some() && self.decks[i].bpm().is_some()).collect();
        match playing.len() {
            0 => None,
            1 => Some(playing[0]),
            _ => self.master_deck.filter(|m| playing.contains(m)).or_else(|| playing.iter().copied().max_by(|&a, &b| self.decks[a].meter.total_cmp(&self.decks[b].meter))),
        }
    }

    pub(crate) fn deck_id(&self, d: usize) -> usize {
        self.decks[d].track.as_ref().map_or(0, |t| Arc::as_ptr(t) as *const u8 as usize)
    }

    /// The Record button on the audio thread: on an empty recorder it first picks the deck the loop locks to (see `loop_source_deck`)
    /// and moves the loop's timeline onto that deck's beat grid and tempo, then starts the first pass at that tempo.
    pub fn loop_record(&mut self, bpm: f64, sr: f32) {
        let mut bpm = bpm;
        if self.looprec.state == looprec::State::Empty {
            match self.loop_source_deck() {
                Some(d) => {
                    self.looprec.lock_deck = d as i8;
                    self.looprec.lock_lost = false;
                    self.lr_track = self.deck_id(d);
                    self.looprec.rebase_to(self.decks[d].beats());
                    bpm = self.decks[d].bpm().unwrap_or(bpm);
                }
                None => {
                    if self.looprec.lock_deck >= 0 {
                        self.looprec.lock_deck = -1;
                    }
                    self.looprec.rebase_to(self.fx_clock);
                }
            }
            self.lr_expect = None;
        }
        self.looprec.record_button(bpm, sr);
    }

    /// The user picks the deck the loop locks to (or the Master Clock, -1): the loop goes on from where it is.
    pub fn loop_lock(&mut self, d: i8) {
        let d = if (0..NDECKS as i8).contains(&d) && self.decks[d as usize].track.is_some() { d } else { -1 };
        if d == self.looprec.lock_deck {
            return;
        }
        // from the timeline it plays on now to the new one, no jump
        let to = if d >= 0 { self.decks[d as usize].beats() } else { self.fx_clock };
        self.looprec.rebase_to(to);
        self.looprec.lock_deck = d;
        self.looprec.lock_lost = false;
        if d >= 0 {
            self.lr_track = self.deck_id(d as usize);
        }
        self.lr_expect = None;
    }

    /// The beat counter and the beats per frame the Loop Recorder plays on this block: its source deck's while that deck plays its
    /// track, else the Master Clock's. When the deck stops, ejects or loads another track, the loop goes over to the clock with no
    /// jump (every beat it keeps is shifted) and says so.
    pub(crate) fn lr_timeline(&mut self, beat0: f64, beat_inc: f64, frames: usize) -> (f64, f64) {
        let sr = self.out_sr as f64;
        let l = self.looprec.lock_deck;
        if l >= 0 && self.looprec.state != looprec::State::Empty {
            let d = l as usize;
            let ok = self.decks[d].playing && self.decks[d].track.is_some() && self.deck_id(d) == self.lr_track;
            if ok {
                let b0 = self.decks[d].beats();
                let bpm = self.decks[d].bpm().unwrap_or(master_bpm_fallback(beat_inc, sr));
                self.lr_last_bpm = bpm;
                let inc = bpm / 60.0 / sr;
                // a jump of the deck (a cue, a loop, a seek) moves the loop with its beat grid; the expected beat is only used when the deck is lost
                self.lr_expect = Some(b0 + inc * frames as f64);
                return (b0, inc);
            }
            // the source is gone: onto the Master Clock, from where the loop is now
            // ... at the tempo it was playing at: with no tempo master the Master Clock takes it, so the loop does not change speed
            if self.master_deck.is_none() && self.lr_last_bpm > 0.0 {
                self.clock_bpm = self.lr_last_bpm.clamp(CLOCK_MIN_BPM, CLOCK_MAX_BPM);
            }
            let beat_inc = self.master_bpm() / 60.0 / sr;
            self.looprec.rebase_to(beat0);
            self.looprec.lock_deck = -1;
            self.looprec.lock_lost = true;
            self.lr_expect = Some(beat0 + beat_inc * frames as f64);
            return (beat0, beat_inc);
        } else if l >= 0 {
            self.looprec.lock_deck = -1;
        }
        self.lr_expect = Some(beat0 + beat_inc * frames as f64);
        (beat0, beat_inc)
    }

    /// HV-156 (5), HV-147 per loop: the beat counter and beats per frame loop `lane` plays on this block: its source deck's while that
    /// deck plays the track the loop was recorded against, else the Master Clock's (`beat0`, `beat_inc`). When the source deck stops, ejects
    /// or loads another track, the loop goes over to the Master Clock with no jump (its beats are shifted) and `lock_lost` says so.
    /// Nothing here allocates.
    pub(crate) fn lane_timeline(decks: &[Deck], lane: &mut crate::loopdeck::Lane, own: usize, beat0: f64, beat_inc: f64, frames: usize, sr: f64) -> (f64, f64) {
        let was_ramp = lane.ctx.ramp;
        let (b0, inc) = Self::lane_timeline_inner(decks, lane, own, beat0, beat_inc, frames, sr);
        let c = &mut lane.ctx;
        // the hand-over's measures: it is counted where the loop loses its source (lane_timeline_inner), also when the ramp is zero blocks
        // long (the source ran at the Master Clock's tempo); the tempo and jump measures run while the ramp does
        if c.ramp || was_ramp {
            if c.prev_inc > 0.0 && frames > 0 {
                let rate = ((inc - c.prev_inc).abs() / c.prev_inc * sr / frames as f64 * 100.0) as f32;
                c.ho_rate = c.ho_rate.max(rate);
            }
            // (the block it arrives the beat counter is moved over to the Master Clock's, the loop's content does not move: not a jump)
            if c.ramp {
                c.ho_jump = c.ho_jump.max((b0 - c.prev_expect).abs() as f32);
            }
        }
        c.prev_inc = inc;
        c.prev_expect = b0 + inc * frames as f64;
        (b0, inc)
    }

    pub(crate) fn lane_timeline_inner(decks: &[Deck], lane: &mut crate::loopdeck::Lane, own: usize, beat0: f64, beat_inc: f64, frames: usize, sr: f64) -> (f64, f64) {
        let fr = frames as f64;
        // a loop that lost its source is moving to the Master Clock's tempo: the tempo ramps there at the rate of a full 6 % Glide (HV-185),
        // never a step, on the loop's own beat counter; when it has arrived the loop goes on the Master Clock's counter with no jump
        if lane.ctx.ramp {
            if lane.rec.state == looprec::State::Empty {
                lane.ctx.ramp = false;
            } else {
                let max = lane.ctx.ramp_inc * (GLIDE_MAX / PHASE_LOCK_SECS) * fr / sr;
                if (beat_inc - lane.ctx.ramp_inc).abs() <= max {
                    lane.ctx.ramp = false;
                    lane.rec.rebase_to(beat0);
                    return (beat0, beat_inc);
                }
                lane.ctx.ramp_inc += (beat_inc - lane.ctx.ramp_inc).signum() * max;
                let b0 = lane.ctx.ramp_beat;
                lane.ctx.ramp_beat += lane.ctx.ramp_inc * fr;
                return (b0, lane.ctx.ramp_inc);
            }
        }
        let l = lane.rec.lock_deck;
        if l >= 0 && lane.rec.state != looprec::State::Empty {
            let d = l as usize;
            let ok = d < NDECKS
                && d != own
                && decks[d].playing
                && decks[d].track.as_ref().is_some_and(|t| Arc::as_ptr(t) as *const u8 as usize == lane.ctx.track_id);
            if ok {
                let bpm = decks[d].bpm().unwrap_or(beat_inc * 60.0 * sr);
                lane.ctx.last_bpm = bpm;
                let inc = bpm / 60.0 / sr;
                // the decks are rendered before the loops: their beat is already the END of this block, the loop's first frame is a block earlier
                let b0 = decks[d].beats() - inc * frames as f64;
                lane.ctx.expect = Some(b0 + inc * frames as f64);
                return (b0, inc);
            }
            // the source is gone: onto the Master Clock, from where the loop is now (the Master Clock is never bent): at the tempo the loop
            // had the ramp starts, on the loop's own beat counter
            lane.rec.lock_deck = -1;
            lane.rec.lock_lost = true;
            // HV-156 (V1+ REQ, 23 Nov): the hand-over is counted HERE, on lock loss, not on the ramp's rising edge: a loop whose source ran at
            // the Master Clock's tempo has a ramp of no length and the edge never showed (DEV5's finding)
            lane.ctx.ho_count += 1;
            lane.ctx.ho_rate = 0.0;
            lane.ctx.ho_jump = 0.0;
            lane.ctx.expect = Some(beat0 + beat_inc * fr);
            let inc0 = if lane.ctx.last_bpm > 0.0 { lane.ctx.last_bpm / 60.0 / sr } else { beat_inc };
            lane.ctx.ramp = true;
            lane.ctx.ramp_inc = inc0;
            lane.ctx.ramp_beat = lane.rec.beat_now() + inc0;
            return Self::lane_timeline_inner(decks, lane, own, beat0, beat_inc, frames, sr);
        } else if l >= 0 {
            lane.rec.lock_deck = -1;
        }
        lane.ctx.expect = Some(beat0 + beat_inc * frames as f64);
        (beat0, beat_inc)
    }

    /// HV-156 (5): the Record button of loop `k` of the Loop Deck on deck `deck`, on the audio thread. On an empty loop it first picks what
    /// the loop locks to: the chosen source deck's beat grid while that deck plays a track, else the Master Clock (as `loop_record` does for
    /// the Loop Recorder). The loop goes on from where it is, no jump.
    pub fn lane_record(&mut self, deck: usize, k: usize, bpm: f64, sr: f32) {
        let Some(mut ld) = self.loopdecks.get_mut(deck).and_then(|x| x.take()) else { return };
        let mut bpm = bpm;
        let src = ld.lanes[k].src_deck.filter(|&s| s < NDECKS && s != deck && self.decks[s].playing && self.decks[s].track.is_some());
        let id = src.map_or(0, |s| self.deck_id(s));
        let lane = &mut ld.lanes[k];
        if lane.rec.state == looprec::State::Empty {
            match src {
                Some(s) => {
                    lane.rec.lock_deck = s as i8;
                    lane.rec.lock_lost = false;
                    lane.ctx.track_id = id;
                    lane.rec.rebase_to(self.decks[s].beats());
                    bpm = self.decks[s].bpm().unwrap_or(bpm);
                }
                None => {
                    lane.rec.lock_deck = -1;
                    lane.rec.lock_lost = false;
                    lane.rec.rebase_to(self.fx_clock);
                }
            }
            lane.ctx.expect = None;
        }
        lane.rec.record_button(bpm, sr);
        self.loopdecks[deck] = Some(ld);
    }

    /// HV-156: each Loop Deck's four loops, each on its own timeline (its source deck's beat, or the Master Clock), into `deck_buf[i]` (what the deck's channel strip then takes as the deck's
    /// sound). A loop records `Lane::src_deck` (a chosen deck's own sound, before its channel strip) or, without one, the main mix of the
    /// other decks (post fader, one frame of no lag since the decks are rendered ahead); the Ext, Cue and Aux sources come with the link
    /// seam. Nothing here allocates: the loops and the buffers are made on the user interface's thread.
    pub(crate) fn render_loop_decks(decks: &[Deck], deck_buf: &mut [Vec<[f32; 2]>], loopdecks: &mut [Option<Box<crate::loopdeck::LoopDeck>>], frames: usize, beat0: f64, beat_inc: f64, sr: f64, ch_vol: &[f32; NDECKS], ext_blk: &[[f32; 2]], beat_sync: bool, kl: &mut KlCtl) {
        use crate::loopdeck::LANES;
        for i in 0..NDECKS {
            if !decks[i].loopdeck {
                continue;
            }
            let Some(mut ld) = loopdecks[i].take() else {
                deck_buf[i].clear();
                deck_buf[i].resize(frames, [0.0; 2]);
                continue;
            };
            // each loop's own timeline: its source deck's beat while that deck plays the track the loop was recorded against, else
            // the Master Clock's (HV-147, per loop)
            let mut tl = [(beat0, beat_inc); LANES];
            // HV-156 (sync): the deck's sync mode, as on any deck: Beat Sync (the default) holds the loops in phase with the Master Clock; Tempo Sync follows its
            // tempo and keeps the loop's own phase (a start sets it); SYNC off runs the loop on its own beat counter at the tempo it was recorded at
            let mode: u8 = if !decks[i].sync { 2 } else if beat_sync { 0 } else { 1 };
            for (k, lane) in ld.lanes.iter_mut().enumerate() {
                let want_free = mode == 2 && lane.rec.lock_deck < 0 && !lane.ctx.ramp && lane.rec.state == looprec::State::Ready && lane.rec.len > 0;
                if lane.ctx.free && !want_free {
                    // back on the clock: the loop goes on where it is (its phase kept)
                    lane.rec.anchor += beat0 - lane.ctx.own_beat;
                    lane.ctx.free = false;
                }
                if lane.ctx.mode != mode {
                    if mode == 0 {
                        lane.rec.snap_anchor();
                    }
                    lane.ctx.mode = mode;
                }
                lane.rec.free_phase = mode != 0;
                if want_free {
                    if !lane.ctx.free {
                        lane.ctx.free = true;
                        lane.ctx.own_beat = beat0;
                    }
                    let inc = lane.rec.beats / lane.rec.len as f64;
                    tl[k] = (lane.ctx.own_beat, inc);
                    lane.ctx.own_beat += inc * frames as f64;
                } else {
                    tl[k] = Self::lane_timeline(decks, lane, i, beat0, beat_inc, frames, sr);
                }
            }
            // HV-230 stage 2: the Loop Deck's key lock. Decided BEFORE any stretcher primes: if the loops that would stretch at this tempo, with the
            // other Loop Decks', are more than the limit, or the measured guard tripped, the WHOLE deck follows the tempo by plain speed change
            // (all its loops together, with the crossfade); it never switches back by itself, and a deck the user set ON by hand is left alone.
            let mut keylock = decks[i].loop_keylock;
            if keylock && !decks[i].loop_keylock_hand {
                let c = ld.stretch_count(&tl);
                if c > 0 && (kl.guard_trip || kl.stretched + c > kl.limit as usize) {
                    keylock = false;
                    kl.auto_off[i] = true;
                } else {
                    kl.stretched += c;
                }
            } else if keylock {
                kl.stretched += ld.stretch_count(&tl);
            }
            ld.prepare_block_b(&tl, frames, keylock, &mut kl.primes);
            let mut buf = std::mem::take(&mut deck_buf[i]);
            buf.clear();
            let mut blk_peak = [0.0f32; LANES];
            for n in 0..frames {
                let beats: [f64; LANES] = std::array::from_fn(|k| tl[k].0 + tl[k].1 * n as f64);
                // the main mix of the other (non-loop) decks, once per frame, for the loops that record it
                let mut main = [0.0f32; 2];
                for j in 0..NDECKS {
                    if j != i && !decks[j].loopdeck {
                        if let Some(s) = deck_buf[j].get(n) {
                            main[0] += s[0] * ch_vol[j];
                            main[1] += s[1] * ch_vol[j];
                        }
                    }
                }
                let mut inputs = [[0.0f32; 2]; LANES];
                for (k, lane) in ld.lanes.iter().enumerate() {
                    inputs[k] = match lane.src_deck {
                        Some(s) if s < NDECKS && s != i => deck_buf[s].get(n).copied().unwrap_or([0.0; 2]),
                        Some(_) => [0.0; 2],
                        None => match lane.rec.source {
                            looprec::Source::Main => main,
                            // HV-156 (iv): the External Input pair of this block (empty unless a loop wants it, in External mixing)
                            looprec::Source::Ext => ext_blk.get(n).copied().unwrap_or([0.0; 2]),
                            _ => [0.0; 2],
                        },
                    };
                    if lane.src_deck.is_none() && lane.rec.source == looprec::Source::Ext {
                        blk_peak[k] = blk_peak[k].max(inputs[k][0].abs().max(inputs[k][1].abs()));
                    }
                }
                buf.push(ld.tick_at(&inputs, &beats, n));
            }
            // the External Input's level each Ext loop was given, as a peak that decays over about 5 s (read by the soak's state line)
            let decay = (-(frames as f32) / (sr as f32 * 5.0)).exp();
            for (k, lane) in ld.lanes.iter_mut().enumerate() {
                let ext_lane = lane.src_deck.is_none() && lane.rec.source == looprec::Source::Ext;
                lane.ctx.in_peak = if ext_lane { blk_peak[k].max(lane.ctx.in_peak * decay) } else { 0.0 };
            }
            deck_buf[i] = buf;
            loopdecks[i] = Some(ld);
        }
    }

    pub(crate) fn clock_block(&mut self, frames: usize) -> (f64, f64, f64) {
        let master_bpm = self.master_bpm();
        let beat_inc = master_bpm / 60.0 / self.out_sr as f64;
        // the effects' master clock: the tempo master's beat grid, else free running
        let beat0 = match self.master_deck.filter(|&m| self.decks[m].playing) {
            Some(m) => self.decks[m].beats(),
            None => self.fx_clock,
        };
        self.fx_clock = beat0 + beat_inc * frames as f64;
        (master_bpm, beat0, beat_inc)
    }

    /// A block of control and playhead movement without sound: what `render_block` does to the
    /// decks' positions, so hours of playing can be simulated in seconds.
    #[cfg(test)]
    pub(crate) fn step_silent(&mut self, frames: usize) {
        self.control_block();
        let _ = self.clock_block(frames);
        let sr = self.out_sr as f64;
        for d in self.decks.iter_mut() {
            d.advance_silent(frames, sr);
        }
    }

    /// Activate Fade In & Fade Out Markers: when a playing deck's playhead passes a Fade Out
    /// marker, the other deck of its pair (A-B, C-D) starts playing from its Fade In marker, and
    /// the crossfader moves over to it (manual 2634-2664, 6741-6742).
    pub(crate) fn fade_marker_step(&mut self, pos0: &[f64; NDECKS]) {
        for i in 0..NDECKS {
            let d = &self.decks[i];
            if d.track.is_none() || !d.playing || d.reverse {
                continue;
            }
            let (a, b) = (pos0[i], d.pos);
            // only ordinary playback crosses a marker (not a jump or a loop wrap)
            if b <= a || b - a > d.beat_len() * 4.0 {
                continue;
            }
            if !d.cues.iter().any(|c| c.kind == CueType::FadeOut && c.pos > a && c.pos <= b) {
                continue;
            }
            let j = i ^ 1;
            let o = &self.decks[j];
            if o.track.is_none() || o.playing {
                continue;
            }
            let Some(start) = o.cues.iter().filter(|c| c.kind == CueType::FadeIn).map(|c| c.pos).min_by(|x, y| x.total_cmp(y)) else {
                continue;
            };
            let o = &mut self.decks[j];
            if o.covered {
                continue;
            }
            o.pos = start;
            o.playing = true;
            self.fade_started = Some((i, j));
            let (si, sj) = (self.decks[i].xf_side, self.decks[j].xf_side);
            if si != sj && sj != XfSide::Thru {
                self.start_auto_fade(sj == XfSide::Right);
            }
        }
    }

    /// Fill an interleaved output buffer. Runs on the audio thread: it never locks, allocates or
    /// touches files (rt.rs hands everything in and out through lock-free queues).
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for part in out.chunks_mut(MAX_BLOCK * channels) {
            // HV-144(b): a streamed song's reader is told where each deck's playhead is and how fast it moves, and that
            // the block is over (it frees chunks only after that)
            for d in self.decks.iter_mut() {
                d.stream_block_begin();
            }
            self.render_block(part, channels);
            for d in self.decks.iter_mut() {
                d.stream_block_end();
            }
            if let Some(t) = self.tone.as_mut() {
                let sr = self.out_sr;
                for frame in part.chunks_mut(channels) {
                    let v = t.next(sr);
                    crate::outputs::put(frame, t.pair, v);
                }
                if t.done(sr) {
                    self.tone = None;
                }
            }
        }
    }

    pub(crate) fn render_block(&mut self, out: &mut [f32], channels: usize) {
        let sr = self.out_sr;
        let frames = out.len() / channels;
        self.block_secs = frames as f64 / (self.out_sr as f64).max(1.0);
        // HV-156: a covered deck cannot play: a start from any route is refused here, before any audio of this block is made
        for d in self.decks.iter_mut() {
            if d.covered && (d.playing || d.hold.is_some()) {
                d.diag.stop(crate::playdiag::Why::Covered);
                d.diag.refuse();
                d.playing = false;
                d.hold = None;
                d.start_refused = true;
            }
        }
        self.control_block();
        // per-block coefficients
        let split = self.eq_type.split();
        let split_c = split.map(|s| mixer::SplitCoef::new(&s, sr));
        let ftype = self.filter_type;
        let pk = self.dsp_picks;
        for u in self.fx.units.iter_mut() {
            u.dw_pick = pk.dry_wet;
        }
        for l in self.limiters.iter_mut().chain(self.ext_limiters.iter_mut()).chain(std::iter::once(&mut self.ext_lr_limiter)) {
            l.pick = pk.limiter;
        }
        let mut filt_cl = [false; NDECKS];
        let mut filt_o: [Option<mixer::FilterCoef>; NDECKS] = [None; NDECKS];
        let mut eq_g = [[1.0f32; 4]; NDECKS];
        let mut pre = [0.0f32; NDECKS];
        let mut ch_vol = [0.0f32; NDECKS];
        let mut pan = [(1.0f32, 1.0f32); NDECKS];
        let classic = split.is_none();
        let four = self.eq_type.four_band();
        let hr = 10f32.powf(self.headroom_db.min(0.0) / 20.0);
        let meter_k = if self.headroom_meters { 1.0 } else { 1.0 / hr };
        // Mixing Mode External: each deck to its own output pair, the internal mixer bypassed
        // (outputs.rs says what is kept)
        let ext = self.mixing == MixingMode::External;
        let xo = self.ext;
        let map = self.outputs;
        let eq_on = !ext || xo.eq_gain;
        let mfx_ok = !ext || xo.mixer_fx;
        let ext_hr = 10f32.powf(xo.headroom_db.min(0.0) / 20.0);
        let ext_g = ext_hr * if xo.master_vol { knob_gain(self.master_vol) } else { 1.0 };
        let ext_meter_k = if xo.headroom_meters { 1.0 } else { 1.0 / ext_hr };
        let ext_lim = xo.limiter.then_some(xo.limiter_type);
        let mut pos0 = [0.0f64; NDECKS];
        for i in 0..NDECKS {
            let d = &mut self.decks[i];
            pos0[i] = d.pos;
            if !d.sounds() {
                continue;
            }
            // Beat Tick: the next beat line ahead of the playhead
            if d.beat_tick && d.playing && d.track.is_some() {
                let b = d.grid.beats(d.pos);
                d.tick_next = d.grid.pos_of_beat(b.floor() + 1.0);
                if (b - b.round()).abs() < 1e-9 {
                    d.tick_next = d.pos;
                }
            }
            // the Filter Mixer FX: the decompiled Z filter, or the Ladder / Xone filter
            if d.mfx_on && d.mfx_sel == 0 {
                match ftype {
                    FilterType::Z => {
                        d.clean_filt.set_rate(sr as f64);
                        d.clean_filt.set_knob(d.filter as f64);
                        filt_cl[i] = true;
                    }
                    _ => filt_o[i] = mixer::filter_coef(d.filter, sr),
                }
            }
            if let Some(s) = &split {
                // low to high: LOW, (MID LO), MID, HI
                let g = |x: f32, k: bool| if k { 0.0 } else { s.gain(x) };
                eq_g[i] = if four {
                    [g(d.eq[2], d.kill[2]), g(d.eq_midlow, d.kill_midlow), g(d.eq[1], d.kill[1]), g(d.eq[0], d.kill[0])]
                } else {
                    [g(d.eq[2], d.kill[2]), g(d.eq[1], d.kill[1]), g(d.eq[0], d.kill[0]), 1.0]
                };
            } else {
                let (eq, kill) = (d.eq, d.kill);
                // Clean-room Classic EQ takes low, mid, high
                let (k, kl) = ([eq[2] as f64, eq[1] as f64, eq[0] as f64], [kill[2], kill[1], kill[0]]);
                d.clean_eq.set_rate(sr as f64);
                d.clean_eq.set(k, kl);
                if d.stem_pack.is_some() && !d.stems_off {
                    d.clean_eq_dry.set_rate(sr as f64);
                    d.clean_eq_dry.set(k, kl);
                }
            }
            pre[i] = if eq_on {
                knob_gain(d.gain)
            } else if xo.autogain {
                // External without EQ + GAIN: the track's analysed gain, not the GAIN knob
                10f32.powf(d.auto_gain_db.unwrap_or(0.0).min(GAIN_MAX_DB) / 20.0)
            } else {
                1.0
            };
            ch_vol[i] = d.volume * d.volume;
            pan[i] = mixer::balance(d.pan);
        }
        // the effects' master clock: the tempo master's beat grid, else free running
        let (master_bpm, beat0, beat_inc) = self.clock_block(frames);
        // HV-079 / HV-147: the Loop Recorder's loop, key-locked to the tempo of its timeline (its source deck's, else the clock's)
        let (lb0, linc) = self.lr_timeline(beat0, beat_inc, frames);
        self.looprec.prepare_block(lb0, linc, frames, true);
        // HV-020: Remix Decks play on this clock (they render ahead, without the engine)
        for d in self.decks.iter_mut() {
            d.rmx_clock = crate::remix::BlockClock { bpm: master_bpm, beat0, inc: beat_inc };
        }
        // FX units: which channels each one runs on, by routing (Send needs an external mixer)
        let nunits = self.fx.count();
        let mut ins = [[false; NDECKS]; fx::NUNITS];
        let mut post = [[false; NDECKS]; fx::NUNITS];
        for u in 0..nunits {
            let mut a = [false; NDECKS];
            for i in 0..NDECKS {
                a[i] = self.decks[i].fx[u] && self.decks[i].sounds();
            }
            match self.fx.units[u].routing {
                fx::FxRouting::Insert => ins[u] = a,
                fx::FxRouting::PostFader => post[u] = a,
                fx::FxRouting::Send => a = [false; NDECKS],
            }
            self.fx.units[u].begin_block(a);
        }
        let mfx_kind: [fx::MixerFxKind; NDECKS] = std::array::from_fn(|i| self.fx.mixer_kind(self.decks[i].mfx_sel));
        // a stopped deck whose channel has gone silent makes no sound until it plays again: its
        // EQ, filter and limiter are not run. Not while an FX unit is on it (a delay's echo can
        // come after a silent block), a Mixer FX other than the Filter is on (it may make a
        // sound of its own), or its Beat Tick is still sounding.
        let idle: [bool; NDECKS] = std::array::from_fn(|i| {
            let d = &self.decks[i];
            !d.live && !d.loopdeck && d.quiet && !d.playing && d.tick_t >= TICK_SECS && !(d.mfx_on && d.mfx_sel != 0) && (0..nunits).all(|u| !ins[u][i] && !post[u][i])
        });
        // rc.41: the user interface asked for the levels: the peaks start again
        if self.level_epoch != self.level_seen {
            self.level_seen = self.level_epoch;
            for d in self.decks.iter_mut() {
                d.out_lv.peak = 0.0;
                for l in d.stem_lv.iter_mut() {
                    l.peak = 0.0;
                }
            }
        }
        let mut peak = [0.0f32; NDECKS];
        let mut meters = [0.0f32; NDECKS];
        let mut mmeter = [0.0f32; 2];
        let mut rmeter = [0.0f32; 2];
        let mut ameter = 0.0f32;
        let mg = knob_gain(self.master_vol);
        let fx_ret = fx_return_gain(self.fx_ret_knob);
        let rg = knob_gain(self.rec_gain);
        let cue_g = self.cue_vol * self.cue_vol;
        let aux_g = knob_gain(self.aux_vol);
        let fade_step = 2.0 / (self.auto_fade_secs.max(0.1) * sr);
        let want_cue = self.routing != Routing::Off;
        let lim = self.limiter_on.then_some(self.limiter_type);
        let boost_of = |t: LimiterType| if t == LimiterType::Maximizer { 10f32.powf(self.max_boost_db.clamp(0.0, mixer::MAX_BOOST_DB) / 20.0) } else { 1.0 };
        let boost = boost_of(self.limiter_type);
        let ext_boost = boost_of(xo.limiter_type);
        // HV-261 v2: the Maximizer's ceiling (linear) and release, read once per block
        let max_ceiling = mixer::ceiling_linear(self.max_ceiling_db);
        let max_rel = self.max_release.min(mixer::REL_SLOW);
        self.master_true_peak.set_ceiling_dbtp(self.max_ceiling_db);
        let to_device = self.routing == Routing::Device && self.cue_ring.is_some();
        // External: the preview player plays when Output Preview or a headphone device takes it
        let preview_out = if ext { map.preview != outputs::NONE || to_device } else { want_cue };
        let mut dropped = 0u64;
        // Input Aux: take this block's samples from the input device; when the two devices drift
        // apart, what is more than a quarter second behind is skipped to keep the latency short
        let mut aux_q = self.aux_ring.as_mut();
        if let Some(q) = aux_q.as_mut() {
            let max = (sr * 0.25) as usize * 2;
            let n = q.slots();
            if n > max {
                if let Ok(c) = q.read_chunk(n - max) {
                    c.commit_all();
                }
            }
        }
        let lr_source = self.looprec.source;
        // HV-079: the Loop Recorder's External source takes the device's input pair; the input
        // callback copies it only while this is on. Stale samples (from before, or when more than
        // a quarter second behind) are skipped to keep the loop's timing true.
        let lr_ext = ext && lr_source == looprec::Source::Ext;
        // HV-156 (iv): a Loop Deck loop that records Ext (no source deck, source Ext) takes the same pair, in External mixing only
        let lanes_ext = ext && self.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| l.src_deck.is_none() && l.rec.source == looprec::Source::Ext));
        let ext_wanted = lr_ext || lanes_ext;
        crate::recorder::set_lr_on(ext_wanted);
        let mut ext_q = self.ext_ring.as_mut();
        if let Some(q) = ext_q.as_mut() {
            let max = if ext_wanted { (sr * 0.25) as usize * 2 } else { 0 };
            let n = q.slots();
            if n > max {
                if let Ok(c) = q.read_chunk(n - max) {
                    c.commit_all();
                }
            }
        }

        // HV-156 (iv): the block's pairs, copied once: what the per-frame pop gave the Loop Recorder (a missing sample is 0.0, a missing right
        // channel repeats the left), now shared with the Loop Deck loops that record Ext. Nothing writes the ring during the block (ASIO runs
        // the input callback and this one in turn on the driver's thread); it fits the scratch (made with room for MAX_BLOCK).
        self.ext_blk.clear();
        if ext_wanted {
            for _ in 0..frames {
                let pair = match ext_q.as_mut() {
                    Some(q) => {
                        let l = q.pop().unwrap_or(0.0);
                        [l, q.pop().unwrap_or(l)]
                    }
                    None => [0.0, 0.0],
                };
                self.ext_blk.push(pair);
            }
        }

        // Wave 2 DVS: feed zero-alloc stereo timecode input into DvsDecoder before rendering decks.
        for i in 0..NDECKS {
            if self.decks[i].dvs_enabled {
                let mut fed = false;
                if let Some(q) = self.dvs_rings[i].as_mut() {
                    let want = frames * 2;
                    let avail = q.slots();
                    if avail > 0 {
                        self.dvs_blk.clear();
                        let take = avail.min(want);
                        for _ in 0..take {
                            self.dvs_blk.push(q.pop().unwrap_or(0.0));
                        }
                        if self.dvs_blk.len() % 2 == 1 {
                            self.dvs_blk.push(0.0);
                        }
                        self.decks[i].process_dvs_input(&self.dvs_blk, sr);
                        fed = true;
                    }
                } else if !self.ext_blk.is_empty() {
                    self.dvs_blk.clear();
                    for pair in self.ext_blk.iter().take(frames) {
                        self.dvs_blk.push(pair[0]);
                        self.dvs_blk.push(pair[1]);
                    }
                    self.decks[i].process_dvs_input(&self.dvs_blk, sr);
                    fed = true;
                }
                let _ = fed;
                let d = &self.decks[i];
                self.v2_shared.dvs[i].store(d.dvs_enabled, d.dvs_carrier, d.dvs_rpm_mode, d.dvs_state);
            }
        }

        let mut live_took = false;
        let probe_t = if crate::audioprobe::enabled() && self.decks.iter().any(|d| d.playing && d.track.as_ref().is_some_and(|t| t.stream.is_some())) { Some(std::time::Instant::now()) } else { None };
        // Each deck's block (track reading, looping, key lock) only touches that deck, so it is
        // rendered ahead. Multi-Core Processing used to start a thread per deck here; on the audio
        // thread that costs more than the decks themselves and can block, so they run in turn.
        {
            let srf = sr as f64;
            // the worker pool is a lock-step wait on other threads (HV-179: the stream busy load's late callbacks came with 'workers longest wait'
            // of 19-35 ms while a stems job kept the cores busy): it is used only when two decks have work to render, not for a loaded deck that
            // is stopped
            let loaded = self.decks.iter().filter(|d| d.sounds() && (d.playing || d.rmx.on || d.live || d.hold.is_some())).count();
            let pool = if self.multicore && loaded >= 2 { self.pool.clone() } else { None };
            crate::cbmarks::mark(crate::cbmarks::Sec::Control);
            let mut jobs = [crate::workpool::Job { deck: std::ptr::null_mut(), buf: std::ptr::null_mut(), dry: std::ptr::null_mut(), frames: 0, sr: 0.0 }; NDECKS];
            let mut which = [0usize; NDECKS];
            let mut nj = 0;
            for (i, (d, buf)) in self.decks.iter_mut().zip(self.deck_buf.iter_mut()).enumerate() {
                buf.clear();
                self.deck_dry[i].clear();
                self.deck_dry_live[i] = false;
                d.tick_fire_at = None;
                // HV-020: the first Live Input deck takes the Input Aux samples of this block
                if d.live {
                    if !live_took {
                        live_took = true;
                        for _ in 0..frames {
                            buf.push(match aux_q.as_mut() {
                                Some(q) => {
                                    let l = q.pop().unwrap_or(0.0);
                                    [l, q.pop().unwrap_or(l)]
                                }
                                None => [0.0; 2],
                            });
                        }
                    } else {
                        buf.resize(frames, [0.0; 2]);
                    }
                    continue;
                }
                if !d.sounds() {
                    continue;
                }
                if pool.is_some() {
                    jobs[nj] = crate::workpool::Job { deck: d as *mut Deck, buf: buf as *mut _, dry: &mut self.deck_dry[i] as *mut _, frames, sr: srf };
                    which[nj] = i;
                    nj += 1;
                } else {
                    self.deck_dry_live[i] = d.render_frames(buf, &mut self.deck_dry[i], frames, srf);
                }
            }
            if let Some(p) = pool {
                let mut lives = [false; crate::workpool::MAX_JOBS];
                p.run(&jobs[..nj], &mut lives);
                for k in 0..nj {
                    self.deck_dry_live[which[k]] = lives[k];
                }
            }
        }
        crate::cbmarks::mark(crate::cbmarks::Sec::Decks);
        // HV-156: the Loop Decks' loops play into their decks' buffers, before the channel strips
        let loops_t0 = std::time::Instant::now();
        let mut klc = KlCtl { limit: self.loop_kl_limit, guard_trip: self.loops_guard_trip, stretched: 0, auto_off: [false; NDECKS], primes: 1 };
        Self::render_loop_decks(&self.decks, &mut self.deck_buf, &mut self.loopdecks, frames, beat0, beat_inc, self.out_sr as f64, &ch_vol, &self.ext_blk, self.beat_sync, &mut klc);
        // HV-230 stage 2: the decks the count limit or the guard switched to follow-tempo (counted, said by the screen), and the measured guard:
        // the Loop Decks' render time in this callback, and its one-second mean (a block is 10 ms: 100 blocks), while loops stretch
        let mut switched = 0u8;
        for i in 0..NDECKS {
            if klc.auto_off[i] {
                self.decks[i].loop_keylock = false;
                self.loops_kl_auto = self.loops_kl_auto.wrapping_add(1);
                switched |= 1 << i;
            }
            self.decks[i].loop_kl_full = self.decks[i].loopdeck && self.decks[i].loop_keylock && klc.stretched > 0 && klc.stretched >= klc.limit as usize;
        }
        if switched != 0 {
            self.loops_kl_auto_decks = switched;
            self.loops_kl_auto_why = if klc.guard_trip { 2 } else { 1 };
        }
        let loops_ms = loops_t0.elapsed().as_secs_f64() * 1000.0;
        self.loops_ms_mean += (loops_ms - self.loops_ms_mean) * (frames as f64 / self.out_sr as f64).min(1.0);
        // (the peak trigger needs two callbacks over the limit within the last ten: a real overload repeats, a scheduler hiccup does not)
        let (bits, peak_trip) = guard_peak(self.loops_over_bits, loops_ms > self.loops_guard_peak_ms, self.loops_guard_count, self.loops_guard_window);
        self.loops_over_bits = bits;
        self.loops_guard_trip = klc.stretched > 0 && (peak_trip || self.loops_ms_mean > self.loops_guard_mean_ms);
        crate::cbmarks::mark(crate::cbmarks::Sec::Loops);
        if let Some(t) = probe_t {
            crate::audioprobe::stream_render(t.elapsed().as_nanos() as u64);
        }
        self.v2_audio.prepare_block(&self.v2_shared, frames, sr, master_bpm, beat0, &self.ext_blk);
        for i in 0..NDECKS {
            if self.decks[i].sounds() && self.v2_audio.has_deck_inserts(i) && self.deck_buf[i].len() >= frames {
                self.v2_audio.process_deck_inserts(i, &mut self.deck_buf[i][..frames]);
            }
        }

        self.tap_master_scratch.clear();
        for n in 0..frames {
            if let Some(tgt) = self.xf_target {
                if (self.xfader - tgt).abs() <= fade_step {
                    self.xfader = tgt;
                    self.xf_target = None;
                } else {
                    self.xfader += fade_step * (tgt - self.xfader).signum();
                }
            }
            let (gl, gr) = Self::xf_gains(self.xfader, self.xf_curve);
            let mut mix = [0.0f32; 2];
            let mut cue = [0.0f32; 2];
            let mut dk = [[0.0f32; 2]; NDECKS];
            let clk = fx::Clock { bpm: master_bpm, beat: beat0 + beat_inc * n as f64, sr };
            for i in 0..NDECKS {
                let d = &mut self.decks[i];
                if !d.sounds() || idle[i] {
                    continue;
                }
                let s = self.deck_buf[i][n];
                if d.tick_fire_at == Some(n) {
                    d.tick_t = 0.0;
                    d.tick_fire_at = None;
                }
                let mut dtick = 0.0f32;
                if d.beat_tick {
                    // in internal mixer mode the Beat Tick is only heard in the headphones, in
                    // external mode on the deck's own channel (manual 1437-1442)
                    let tk = d.tick_sample(sr);
                    if ext {
                        dtick = tk;
                    } else {
                        cue[0] += tk;
                        cue[1] += tk;
                    }
                }
                let mut y = [0.0f32; 2];
                if !eq_on {
                    y = [s[0] * pre[i], s[1] * pre[i]];
                } else if classic {
                    let (l, r) = d.clean_eq.process((s[0] * pre[i]) as f64, (s[1] * pre[i]) as f64);
                    y = [l as f32, r as f32];
                } else if let Some(k) = &split_c {
                    for c in 0..2 {
                        y[c] = d.split.tick(c, s[c] * pre[i], k, &eq_g[i]);
                    }
                }
                // Insert FX units sit right before the channel filter (manual 7247), chained 1 > 2 > 3 > 4
                for u in 0..nunits {
                    if ins[u][i] {
                        y = fx_return(y, self.fx.units[u].process(i, y, &clk), fx_ret);
                    }
                }
                // HV-081: a stem deck's stems that go round the FX join here, EQ'd alike
                if self.deck_dry_live[i] {
                    let sd = self.deck_dry[i][n];
                    if !eq_on {
                        y[0] += sd[0] * pre[i];
                        y[1] += sd[1] * pre[i];
                    } else if classic {
                        let (l, r) = d.clean_eq_dry.process((sd[0] * pre[i]) as f64, (sd[1] * pre[i]) as f64);
                        y[0] += l as f32;
                        y[1] += r as f32;
                    } else if let Some(k) = &split_c {
                        for c in 0..2 {
                            y[c] += d.split_dry.tick(c, sd[c] * pre[i], k, &eq_g[i]);
                        }
                    }
                }
                // Mixer FX: the Filter (Z, Ladder or Xone) or one of the four slots, one knob
                if d.mfx_on && mfx_ok {
                    match &filt_o[i] {
                        Some(fc) => {
                            y = [d.cfilt.tick(0, y[0], ftype, fc), d.cfilt.tick(1, y[1], ftype, fc)];
                        }
                        None if filt_cl[i] => {
                            let (l, r) = d.clean_filt.process(y[0] as f64, y[1] as f64);
                            y = [l as f32, r as f32];
                        }
                        None => y = d.mfx.tick(y, mfx_kind[i], d.filter, &clk),
                    }
                }
                if ext {
                    // External: no balance, fader or crossfader; the deck FX after the fader
                    // still run, then the deck's own limiter (manual 7119-7161)
                    let mut v = [y[0] * ext_g + dtick, y[1] * ext_g + dtick];
                    for u in 0..nunits {
                        if post[u][i] {
                            v = fx_return(v, self.fx.units[u].process(i, v, &clk), fx_ret);
                        }
                    }
                    if let Some(t) = ext_lim {
                        v = self.ext_limiters[i].tick_ex(v, t, ext_boost, max_ceiling, max_rel, sr);
                    }
                    peak[i] = peak[i].max(v[0].abs().max(v[1].abs()));
                    meters[i] = meters[i].max(peak[i] * ext_meter_k);
                    d.out_lv.add(v);
                    dk[i] = v;
                    continue;
                }
                // headroom: the channel level is lowered by the chosen amount (manual 2075-2082)
                y = [y[0] * hr * pan[i].0, y[1] * hr * pan[i].1];
                if !self.meter_post_fader {
                    meters[i] = meters[i].max(y[0].abs().max(y[1].abs()) * meter_k);
                }
                d.out_lv.add(y);
                if d.cue_phones {
                    cue[0] += y[0];
                    cue[1] += y[1];
                }
                let xg = match d.xf_side {
                    XfSide::Left => gl,
                    XfSide::Right => gr,
                    XfSide::Thru => 1.0,
                };
                let mut v = [y[0] * ch_vol[i], y[1] * ch_vol[i]];
                if self.meter_post_fader {
                    meters[i] = meters[i].max(v[0].abs().max(v[1].abs()) * meter_k);
                }
                // Post Fader FX units come after the channel fader, so their tails stay audible
                // with the fader down (manual 7255-7257)
                for u in 0..nunits {
                    if post[u][i] {
                        v = fx_return(v, self.fx.units[u].process(i, v, &clk), fx_ret);
                    }
                }
                peak[i] = peak[i].max(y[0].abs().max(y[1].abs())).max(v[0].abs().max(v[1].abs()));
                mix[0] += v[0] * xg;
                mix[1] += v[1] * xg;
            }
            if ext {
                // External: the deck pairs, the preview player (with the Master Clock tick) on
                // Output Preview and a headphone device, Output Send silent (no send effects yet);
                // the mix recorder takes the decks' sum
                let tick = clock_tick(&mut self.clock_tick_t, &mut self.clock_tick_accent, self.clock_tick, beat0 + beat_inc * n as f64, beat_inc, sr);
                let pv = if preview_out { preview_step(&self.preview, &mut self.preview_pos, &mut self.preview_playing, sr) } else { [0.0; 2] };
                let o = &mut out[n * channels..(n + 1) * channels];
                o.fill(0.0);
                let mut sum = [0.0f32; 2];
                for i in 0..NDECKS {
                    outputs::put(o, map.decks[i], dk[i]);
                    for c in 0..2 {
                        sum[c] += dk[i][c];
                        mmeter[c] = mmeter[c].max(dk[i][c].abs());
                    }
                }
                let phones = [(pv[0] * cue_g + tick).clamp(-1.0, 1.0), (pv[1] * cue_g + tick).clamp(-1.0, 1.0)];
                outputs::put(o, map.preview, phones);
                // HV-079: the Loop Recorder in External: the input pair is recorded and the loop
                // played to Output Send (to Master when no send pair is set); the mixer's own
                // channel brings it into the set.
                if lr_ext {
                    let [l, r] = self.ext_blk.get(n).copied().unwrap_or([0.0; 2]);
                    self.looprec.alt_in = sum;
                    self.looprec.out_gain = ext_g;
                    let mut lp = self.looprec.tick_clocked([l, r], [0.0; 2], lb0 + linc * n as f64);
                    if let Some(t) = ext_lim {
                        // the same limiter as the decks: the loop (with its GAIN and the MAIN stage) cannot clip or get louder than they can
                        lp = self.ext_lr_limiter.tick_ex(lp, t, ext_boost, max_ceiling, max_rel, sr);
                    }
                    self.looprec.note_output(lp);
                    outputs::put(o, outputs::loop_pair(xo.loop_output, &map, self.looprec.lock_deck), lp);
                } else if self.looprec.state != looprec::State::Empty {
                    let lp = self.looprec.tick_clocked([0.0; 2], [0.0; 2], lb0 + linc * n as f64);
                    outputs::put(o, outputs::loop_pair(xo.loop_output, &map, self.looprec.lock_deck), lp);
                }
                let rec = [(sum[0] * rg).clamp(-1.0, 1.0), (sum[1] * rg).clamp(-1.0, 1.0)];
                for c in 0..2 {
                    rmeter[c] = rmeter[c].max(rec[c].abs());
                }
                if let Some(p) = self.rec_feed.as_mut() {
                    if p.slots() >= 2 {
                        let _ = p.push(rec[0]);
                        let _ = p.push(rec[1]);
                    } else {
                        dropped += 2;
                    }
                }
                if to_device {
                    if let Some(p) = self.cue_ring.as_mut() {
                        if p.slots() >= 2 {
                            let _ = p.push(phones[0]);
                            let _ = p.push(phones[1]);
                        } else {
                            dropped += 2;
                        }
                    }
                }
                continue;
            }
            // AUX input (microphone) into the main mix
            let mut aux = [0.0f32; 2];
            if live_took {
                // a Live Input deck plays it on its channel
                let x = self.decks.iter().zip(self.deck_buf.iter()).find(|(d, _)| d.live).map_or([0.0; 2], |(_, b)| b[n]);
                aux = x;
                ameter = ameter.max(x[0].abs().max(x[1].abs()));
            } else if let Some(q) = aux_q.as_mut() {
                let l = q.pop().unwrap_or(0.0);
                let r = q.pop().unwrap_or(l);
                aux = [l, r];
                ameter = ameter.max(l.abs().max(r.abs()));
                mix[0] += l * aux_g * hr;
                mix[1] += r * aux_g * hr;
            }
            // Master Clock metronome tick (accent on the bar's first beat)
            let tick = clock_tick(&mut self.clock_tick_t, &mut self.clock_tick_accent, self.clock_tick, beat0 + beat_inc * n as f64, beat_inc, sr);
            if self.v2_audio.block_active {
                mix[0] += self.v2_audio.out_l[n];
                mix[1] += self.v2_audio.out_r[n];
            }
            // LOOP RECORDER: records the main mix, the cue or the aux input; plays into the main mix
            let lr_in = match lr_source {
                looprec::Source::Main => mix,
                looprec::Source::Cue => cue,
                looprec::Source::Aux => aux,
                looprec::Source::Ext => [0.0; 2],
            };
            self.looprec.out_gain = 1.0;
            mix = self.looprec.tick_clocked(lr_in, mix, lb0 + linc * n as f64);
            if want_cue {
                cue[0] += tick;
                cue[1] += tick;
            } else {
                // without headphones the tick is heard on the main output
                mix[0] += tick;
                mix[1] += tick;
            }
            // record bus: the mix before the MAIN knob, at the AUDIO RECORDER's GAIN
            let mut rec = [mix[0] * rg, mix[1] * rg];
            let mut main = [mix[0] * mg, mix[1] * mg];
            if self.iso_on {
                main = self.iso_dsp.tick(main, self.iso, sr);
            }
            // the main mix as the headphones' MIX knob takes it: before the master's limiter,
            // as the Monitor bus has its own instance (manual 2119-2121)
            let mut main_pre = main;
            if let Some(t) = lim {
                main = self.limiters[0].tick_ex(main, t, boost, max_ceiling, max_rel, sr);
                rec = self.limiters[2].tick_ex(rec, t, boost, max_ceiling, max_rel, sr);
            }
            if self.master_mono {
                let m = 0.5 * (main[0] + main[1]);
                main = [m, m];
                let m = 0.5 * (main_pre[0] + main_pre[1]);
                main_pre = [m, m];
            }
            for c in 0..2 {
                mmeter[c] = mmeter[c].max(main[c].abs());
                rec[c] = rec[c].clamp(-1.0, 1.0);
                rmeter[c] = rmeter[c].max(rec[c].abs());
            }
            let _ = self.master_true_peak.process_sample(main[0], main[1]);
            // headphones: preview player + cued channels, blended with the main mix
            let mut phones = [0.0f32; 2];
            if want_cue {
                let pv = preview_step(&self.preview, &mut self.preview_pos, &mut self.preview_playing, sr);
                cue[0] += pv[0];
                cue[1] += pv[1];
                let m = self.cue_mix;
                for c in 0..2 {
                    phones[c] = (cue[c] * (1.0 - m) + main_pre[c] * m) * cue_g;
                }
                // the Monitor bus instance, with the same boost, so a cued deck is heard at the
                // level it has on the master
                if let Some(t) = lim {
                    phones = self.limiters[1].tick_ex(phones, t, boost, max_ceiling, max_rel, sr);
                }
                if self.monitor_mono {
                    let m = 0.5 * (phones[0] + phones[1]);
                    phones = [m, m];
                }
                for p in phones.iter_mut() {
                    *p = p.clamp(-1.0, 1.0);
                }
            }
            if let Some(p) = self.rec_feed.as_mut() {
                if p.slots() >= 2 {
                    let _ = p.push(rec[0]);
                    let _ = p.push(rec[1]);
                } else {
                    dropped += 2;
                }
            }
            let mix = main;
            if self.tap_master_scratch.len() < self.tap_master_scratch.capacity() {
                self.tap_master_scratch.push(mix);
            }
            let o = &mut out[n * channels..(n + 1) * channels];
            o.fill(0.0);
            if channels == 1 {
                o[0] = 0.5 * (mix[0] + mix[1]);
            } else {
                // Output Master, and Output Monitor when the headphones are on a pair of this card
                let monitor = self.routing == Routing::Outputs34;
                match self.routing {
                    Routing::Split => outputs::put(o, map.master, [0.5 * (mix[0] + mix[1]), 0.5 * (phones[0] + phones[1])]),
                    _ => outputs::put(o, map.master, mix),
                }
                if monitor {
                    outputs::put(o, map.monitor, phones);
                }
                // Output Record: the record bus on its own pair; channels the master or the
                // monitor use are not overwritten
                for c in 0..2 {
                    if let Some(ch) = map.record[c].map(|c| c as usize) {
                        if ch < channels && !outputs::uses(map.master, ch) && !(monitor && outputs::uses(map.monitor, ch)) {
                            o[ch] = rec[c];
                        }
                    }
                }
            }
            if to_device {
                // the headphone device's callback keeps its own latency short (audio.rs)
                if let Some(p) = self.cue_ring.as_mut() {
                    if p.slots() >= 2 {
                        let _ = p.push(phones[0]);
                        let _ = p.push(phones[1]);
                    } else {
                        dropped += 2;
                    }
                }
            }
        }
        if !ext && channels >= 2 && self.routing != Routing::Split && self.v2_audio.has_master_inserts(&self.v2_shared) {
            self.v2_audio.process_master_inserts_interleaved(&self.v2_shared, out, channels, map.master);
        }
        self.master_true_peak_dbtp = self.master_true_peak.reading().hold_peak_dbtp;
        if self.rec_feed.is_some() {
            self.rec_frames += frames as u64;
        }
        self.dropped += dropped;
        for i in 0..NDECKS {
            let d = &mut self.decks[i];
            d.meter = meters[i].max(d.meter * 0.85);
            // -100 dB: the filters and the limiter have rung out
            d.quiet = !d.playing && peak[i] < 1e-5;
        }
        if ext {
            // the gain-reduction meter (Maximizer page) shows the deck limiter that works hardest
            for l in self.ext_limiters.iter_mut() {
                self.limiters[0].min_gain = self.limiters[0].min_gain.min(l.min_gain);
                l.min_gain = 1.0;
            }
        }
        if self.fade_markers {
            self.fade_marker_step(&pos0);
        }
        for c in 0..2 {
            self.master_meter[c] = mmeter[c].max(self.master_meter[c] * 0.85);
            self.rec_meter[c] = rmeter[c].max(self.rec_meter[c] * 0.85);
        }
        self.aux_meter = ameter.max(self.aux_meter * 0.85);
        if let Some(ref mut tap) = self.decks_pcm_tap {
            let n = self.tap_master_scratch.len();
            tap.push_block(
                self.out_sr.round() as u32,
                n,
                &self.tap_master_scratch,
                &self.deck_buf,
            );
        }
        crate::cbmarks::mark(crate::cbmarks::Sec::Mixer);
    }
}

/// One sample of the Master Clock metronome (accent on the bar's first beat).
#[inline]
pub(crate) fn clock_tick(t: &mut f32, accent: &mut bool, on: bool, clock_beat: f64, beat_inc: f64, sr: f32) -> f32 {    if on && (clock_beat - beat_inc).floor() < clock_beat.floor() {
        *t = 0.0;
        *accent = clock_beat.floor().rem_euclid(4.0) < 0.5;
    }
    if *t >= TICK_SECS {
        return 0.0;
    }
    let x = *t;
    *t += 1.0 / sr;
    let env = 1.0 - x / TICK_SECS;
    let hz = if *accent { TICK_HZ * 1.5 } else { TICK_HZ };
    (2.0 * PI * hz * x).sin() * env * env * TICK_LEVEL
}

/// One frame of the preview player.
#[inline]
pub(crate) fn preview_step(preview: &Option<Arc<Track>>, pos: &mut f64, playing: &mut bool, sr: f32) -> [f32; 2] {    if !*playing {
        return [0.0; 2];
    }
    let Some(t) = preview else { return [0.0; 2] };
    let (l, r) = t.frame(*pos as usize);
    *pos += t.sr as f64 / sr as f64;
    if *pos as usize >= t.frames {
        *playing = false;
    }
    [l, r]
}

impl Engine {
    /// Apply a lock-free `ControllerCommand` directly on the audio/engine thread.
    pub fn apply_controller_command(&mut self, cmd: combine_api::ControllerCommand) {
        use combine_api::ControllerCommand;
        match cmd {
            ControllerCommand::PlayToggle(d) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].playing = !self.decks[idx].playing;
                }
            }
            ControllerCommand::Cue(d, down) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].playing = down;
                }
            }
            ControllerCommand::ChannelFader(d, val) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].volume = val.clamp(0.0, 1.0);
                }
            }
            ControllerCommand::JogDelta(d, delta) => {
                let idx = d.index();
                if idx < NDECKS {
                    self.decks[idx].pos = (self.decks[idx].pos + delta as f64).max(0.0);
                }
            }
            ControllerCommand::StemMute(d, stem_idx, muted) => {
                let idx = d.index();
                if idx < NDECKS && (stem_idx as usize) < self.decks[idx].stem.len() {
                    self.decks[idx].stem[stem_idx as usize].mute = muted;
                }
            }
        }
    }

    /// Drain all pending lock-free commands from `cmd_ring` without blocking or allocating.
    pub fn drain_cmd_ring(&mut self, rx: &mut combine_engine::cmd_ring::CommandRx) {
        while let Some(env) = rx.try_recv() {
            self.apply_controller_command(env.payload);
        }
    }

    /// Apply a `Scope::Control` master-bus conditioning command from the Stage 2 local door.
    /// Converts linear EQ gains (`0.0..=2.0`, unity = `1.0`) to 3-band isolator knob values
    /// (`0.0..=1.0`, centre = `0.5`) and updates `max_ceiling_db`.
    pub fn apply_master_control(&mut self, cmd: combine_api::pipe_door::MasterControlCmd) {
        let gain_to_iso = |g: f32| -> f32 {
            let g = g.clamp(0.0, 2.0);
            if g <= 1.0 {
                0.5 * g.sqrt()
            } else {
                0.5 + (g - 1.0) * 0.5
            }
        };
        self.iso = [
            gain_to_iso(cmd.eq_lo),
            gain_to_iso(cmd.eq_mid),
            gain_to_iso(cmd.eq_hi),
        ];
        self.iso_on = self.iso.iter().any(|&v| (v - 0.5).abs() > 1e-4);
        self.max_ceiling_db = cmd.limiter_ceiling_db.clamp(-24.0, 0.0);
    }
}

