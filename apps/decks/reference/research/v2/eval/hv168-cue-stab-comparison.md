# HV-168: cue stabs on a synced deck, across DJ tools (Phase 1, desk work)

Status: Phase 1 (desk) done 2026-11-17 by DEV3. Phase 2 ran on the Carbon on 17 Nov (results below; Traktor in demo mode); the window plan is at the end. The brief is `reference/requirements/specs/hv168-cue-stab-study.md`. The design options go to the user via V2.0 REQ. Nothing here is a recommendation: the user picks.

The user's tolerance: a press within ±⅛ beat counts as on the beat (at 128 BPM, ⅛ beat = 58.6 ms).

## Where each answer comes from

| Tool | Phase 1 source | Confidence |
|---|---|---|
| Harvesta 1.0 | DEV1's engine tests and evidence (branch v1.0.1-cue-investigation, `reference/handoff/HV-168-cue-evidence.txt`) | high |
| Mixxx | its source (`vendor-src/mixxx`), read only, facts only | high on the mechanism, medium on timings worked out from its constants |
| Traktor Pro 4.4.1 | the TP4 manual, strings in the exe, and V2.0 REQ's desk REA (settings only, see below). The engine code was not reached. The code questions went to V2.0 REQ's REA tooling, pending the user's OK. | medium (manual), none (mechanism) |
| rekordbox, Serato | public help pages and forum posts | low to medium |
| CDJ-3000 | forum posts; beat-link's source (downloaded with the user's OK, read only); the CDJ-3000 manual is **not available from the official source** (Pioneer's pages give no PDF and return 403; third-party copies are not covered by the OK) | low (cue behaviour), high (what the protocol shows) |
| Engine DJ | forum posts; the Engine DJ software manual v5.3.0 (downloaded with the user's OK, read only; desktop software only) | low to medium |
| VirtualDJ, djay Pro | manuals and public pages only, **manual-only** (not cleared) | low to medium |

## Comparison

| Tool | Stab on a stopped, synced deck | Pull into phase (how, cap, time) | Key Lock while pulling | Loops | Settings that change it |
|---|---|---|---|---|---|
| **Harvesta 1.0** | Starts at once with a **hard phase jump**: the start moves by the press's offset from the master beat (a press 20 ms early starts 21 ms before the cue). An early press therefore starts in the quiet before the kick and is heard faintly or not at all; a late press loses the start of the kick. Same for CUE and hot cue, BeatSync and TempoSync, Quantize on or off. Sync off: starts exactly at the cue. | Tempo pull capped at 3 %. DEV1: converging in 1 to 4 beats needs a 3 to 50 % tempo change, depending on the offset. | as set by the user | not studied yet | sync mode, Quantize, the CUP mode |
| **Mixxx** (source) | Starts at once with a **hard phase seek** (up to ½ beat), only when the deck's Quantize is on and another deck is playing, **whether or not sync is on**. This is the same shape as Harvesta 1.0, so an early stab can start in the quiet too. Release goes back to the cue exactly. CUP plays on release, so it is not a stab. Hot cues ignore the cue mode. | A rate offset only, never a seek while playing. Cap **±5 %**; no correction within 1 % of a beat; a proportional pull from 1 to 20 % of a beat; beyond 20 % a fixed +5 %. About 4 to 6 beats (2 to 3 s at 128 BPM) from a 0.2-beat error, 6 to 10 s from 0.5 beat (worked out from the constants, not measured). | not forced. Key Lock off: the pitch follows the trim, up to about 0.85 semitone | L1, L2: the phase-shifted start is wrapped to stay inside the loop. L3: sync knows nothing of loops; followers only trim. A loop under 1 beat on the deck turns its trim off. | per-deck Quantize (default on) gates all of it; the cue mode; Key Lock |
| **Traktor 4.4.1** (measured on the Carbon, demo mode; manual) | **A hard phase jump at the start**, for a CUE, hot cue or CUP stab with SYNC on. It lands in phase from the first beat. **An early press moves back before the cue: silence until the cue.** A −0.45 beat press sounded after 215 ms. 60 ms stabs from about −0.5 to −0.26 beat, and from +0.4 to +0.5, made **no sound**. The same with QUANT on or off, and with SyncMode 0 or 1. Key release works: a stab returns to the cue. | None needed: aligned from the first beat; **no glide** while held. | not measured (no pull happens) | L1/L2: the same jump with a loop active on the deck. L3: with the master looping ½ beat, the stab deck keeps a steady beat and **does not re-phase**. | none of QUANT, SyncMode or CUP mode changed it |
| **rekordbox 7.2.19** (measured on the Carbon; docs) | **A CUE stab plays at once from the cue**: 0 to −3 ms from the cue, 25-70 ms from press to sound. **No phase jump; the press offset is kept**, and it stays exactly constant over an 8-beat hold. **PLAY** from the cue jumps hard into phase, and an early press waits out the silence before the cue (−0.43 beat → 190 ms). **PLAY pressed during a CUE hold** snaps into phase. A hot cue from a stopped deck starts and **latches** (CDJ-style). | None while CUE is held; at PLAY, a jump; no glide. | not measured | **pending, next Carbon window** (L1-L3, booked with the HV-126 recorder REA) | Beat Sync and Quantize on throughout; per the docs, the hot cue and loop quantize preference |
| **CDJ-3000** (forums, beat-link) | Nothing official says Beat Sync corrects a cue stab. beat-link (the Pro DJ Link protocol) shows the player's play state (CUED, CUE_PLAYING while CUE is held, SEARCHING) and its SYNCED, MASTER and BPM-only flags, but no phase re-alignment when a cue plays: the protocol cannot tell. A pitch-bend nudge while synced drops the player to "BPM only" sync (tempo, no phase). Forum reports (firmware 2.02) say a hot cue turned Beat Sync off, and cues did not quantize; the workaround was Beat Sync off, fire the cue, Beat Sync on. The cue is "snappy" because nothing corrects it. | not documented | not documented | not found | Beat Sync, Quantize |
| **Serato DJ Pro** (docs, old) | CUE drops Smart Sync to Simple Sync (tempo only). A jump to another cue does the same even with Quantize on. | Snap to Beatgrid makes a SYNC press jump the playhead | not documented | not found | Smart / Simple Sync, Quantize, Snap to Beatgrid |
| **Engine DJ** (forums, software manual) | CUE is not quantized; sync stops and flashes (forums). Play with sync and quantize starts on the downbeat. The software manual says Sync matches "BPM and phase" and has a Sync Mode of Bar, Beat or Tempo, but says nothing about a cue on a synced deck (it covers the desktop software, not the players). | not documented | not documented | Cue/Loop Quantization (Off, 1/8 to 4 beats) aligns cue, hot cue and loop points as they are set | Sync Mode (Bar, Beat, Tempo), Sync Button Action, Cue/Loop Quantization, Paused Hot Cue Behavior (Momentary or Trigger) |
| **VirtualDJ** (manual-only) | The CUE button cannot be quantized or synced (forum); Smart Play starts a paused track from the nearest beatmatched position; a stutter hot-cue mode is the workaround. | SYNC pressed while playing "smoothly aligns" (manual) | not documented | not found | Smart Play, Quantize, hotcuesMode |
| **djay Pro** (manual-only) | Quantize snaps cues; a setting keeps sync active through cue jumps; quantize on saved cues only works with both decks playing (staff, old). | not documented | not documented | not found | Quantize, keep-sync setting |

What the comparison shows (desk work plus the Carbon measurements):
- **Traktor 4.4.1 does what Harvesta 1.0 does**: a hard phase jump at the start of a synced stab, with the **same early-stab silence**. Harvesta 1.0 is at Traktor parity here.
- **rekordbox avoids the silence on CUE** by not phase-correcting a CUE stab at all. It aligns only when the deck goes on playing (PLAY, or PLAY during a CUE hold), and then by a jump.
- CDJs, Serato, Engine DJ and VirtualDJ also leave a CUE stab uncorrected or drop sync on it (docs and forums, lower confidence). That is why a CDJ cue feels "snappy".
- **No tool measured or documented glides into phase.** Mixxx (source) trims with a capped tempo offset, ±5 % over several beats, but only after its own hard seek at the start.
- No tool keeps re-phasing a follower to a master that loops a fraction of a beat (Traktor measured; Mixxx source).

### Traktor: what the desk REA settled

**V2.0 REQ's desk REA (2026-11-17, `reference/parity/rea/hv166-168-traktor-cue-load.md`, dd4de7b8 on branch v0.5)**, high confidence, settings only (the engine code was not reached: headless Ghidra reloads the 570 MB exe for 15-25 min a pass):
- `Loading.Advanced.CueToMarker` and `Transport.Synchronize.Start` are plain booleans: the loader `FUN_1405367f0` (bytes 6 and 8) and the registry `FUN_140c04fe0`.
- `Transport.Loops.PhaseSyncOnExit` is a boolean at +0xaa4, read in `FUN_140514590` (6 callers, not traced).
- `Transport.SyncMode`, `MasterQualified` and `OnAirDecksMaster` belong to SyncModeSettings (constructor `FUN_140c68640`).
- `AVTransportLoadMarker`, `AVCupMode` and `AVSyncMode` are only preference-page names.
- `TraktorApp::onTrackAutoGrid` exists, but its code was not reached.
- Still unknown: B1 to B5, A1, A2 and L1 to L3. A3 is only partly answered (Synchronize.Start is a boolean; what it does is not traced).
- **Since answered by observation:** the Carbon measurements below (Phase 2 results) answer B1-B5, A1, A2 and L1-L3 for Traktor. rekordbox L1-L3 are still pending, for the next Carbon window. What `Transport.Synchronize.Start` does (A3) is still not traced; it was left at its saved value (off).
So the Carbon run is the main source for Traktor's behaviour; these addresses back what it observes.

## Phase 2 results: what the tools actually do (Carbon window, 2026-11-17)

**How it was measured:**
- Each test was a synthetic master M (55 Hz kicks, 128 BPM) and a stab track S (a 1 kHz tone throughout plus a 2 kHz burst on each beat).
- Scripted key presses were logged against the system clock.
- Our own WASAPI loopback recorder (`tools/loopback-rec`) captured the output; the analysis was done afterwards (`analyze.py`, checked to about 2 ms on a simulated recording).
- Offsets are in beats: + means late against the master. The recordings and press logs are on the mini PC (scratchpad), not in the repo.

Conditions:
- **Traktor 4.4.1** ran in **demo mode**, three sessions of under 30 minutes each, with the user's OK. Its own recorder is disabled in demo mode; that doesn't matter, because we recorded with the loopback tool.
- **rekordbox 7.2.19** ran in Performance mode on its trial.
- **Mixxx 2.5.6** was cut: it didn't take the scripted key releases, so its stabs latched. Its findings stay source-only.
- **Serato** was not run, under the `Music\_Serato_` rule.

### HV-168: a stab on a synced deck (the master playing, both tracks at 128.00)

| | Traktor 4.4.1 | rekordbox 7.2.19 |
|---|---|---|
| CUE stab from a stopped deck | **A hard phase jump at the start.** It lands in phase from the first beat, whatever the press offset. | **Plays at once from the cue**: 0 to −3 ms from the cue, 25-70 ms from press to sound. **No phase jump; the press offset is kept.** |
| An early press | The playhead moves back before the cue, giving **silence until the cue** (a −0.45 beat press sounded 215 ms later). | Sounds at once. |
| A 60 ms stab, by offset | **No sound** for presses from about −0.5 to −0.26 beat and from +0.4 to +0.5 beat (the ½-beat wrap); late presses up to +0.4 sound. | Every stab sounds. |
| Held (8 beats) | Locked in phase from the first beat; steady beat spacing; no glide. | The press offset stays **exactly constant**; no correction while held. |
| PLAY from the cue | (not run separately; CUP behaves like CUE, below) | **A hard phase jump at the start**. An early press waits out silence before the cue (−0.43 beat → 190 ms). |
| CUE held, then PLAY | — | Snaps into phase at the PLAY press, with no glide. |
| Hot cue stab | Same as CUE: a hard jump and the same early-press silence (−0.45 to −0.28 beat, and +0.49). | A hot cue from a stopped deck starts playing and **latches**, CDJ-style. |
| CUP | The same jump at the start; early presses wait out the silence (−0.43 beat → 180 ms). | — |
| QUANT on or off | **No difference.** | Quantize was on throughout. |
| Sync mode | **TempoSync (`Transport.SyncMode` 0) behaves the same as 1**: the same jump. (Session 1 was mode 1 with QUANT off; session 3 was mode 0 with QUANT on.) | Beat Sync. |
| L1/L2: a loop active on the stab deck, cue inside it | The same hard jump; locked in phase. | (not run) |
| L3: the master looping a fractional ½ beat (SNAP off) | The stab deck keeps a **steady beat** (469 ms) while its phase against the looping master cycles (+0.21, −0.28, −0.03, …): **no re-phasing and no correction** while the master loops. | (not run) |
| Key release | Registers; a 200 ms CUE hold stops at the cue. | Registers. |

**What this means for HV-168:**
- **Traktor 4.4.1 has the same early-stab silence as Harvesta 1.0.** Harvesta's current behaviour (DEV1's evidence) is Traktor's.
- **rekordbox avoids the silence on CUE** by not phase-correcting a CUE stab at all. That is option (v) while held.
- rekordbox only aligns once the deck goes on playing (PLAY, or PLAY during a CUE hold). That is option (ii).
- **Neither tool glides into phase.** Option (i), the user's glide idea, has no precedent in these two; Mixxx (source) trims at ±5 %.

These results confirm and refine the manual's "re-aligns when the deck plays normally again": for a stab, Traktor aligns at once, by moving the playhead.

### HV-166 and HV-169: load position and first beat (no markers of their own)

| | Traktor 4.4.1 (Initially cue to Load Marker on, SNAP on) | rekordbox 7.2.19 (Auto Cue off in this profile) |
|---|---|---|
| Load position | **0:00, the start of the file**, for every test track: before the pickup, at the start of the silence, at the start of the intro. | **0:00, the start of the file**, for every test track. |
| The first grid marker (beat 1) | AutoGrid puts its marker **on a grid beat within the first ~1.5 s of the file, extrapolated back through silence and intros**, never at the first sound. Against the true downbeat, its bar phase is right in 3 of 7 cases (P25, P75, I20) and wrong in 4 (P50, SIL, I40, HARD). The exact times are in `hv169-notes.md`. | Bar 1 is **on the true downbeat** for pickups of ¼, ½ and ¾ beat; the pickup is never beat 1. The grid extends backwards, through the beatless intros too. |
| BPM read | 127.998 to 128.0016 on every test track. | 128.00 on most; **127.94 to 127.98 on 5** (I20, I40, K-C, K-E, P25). |

### The HV-129 Key Sync answers (rekordbox) are in `hv129-key-match-comparison.md`.

### Mixxx 2.5, from its source (not measured: Mixxx didn't take the scripted key releases on the Carbon)

The Carbon run showed one thing consistent with this: with sync on, its decks ran beat-aligned.

| What | Behaviour | Confidence |
|---|---|---|
| A stab from a stopped deck (CUE preview or hot cue) | Starts at once with a **hard seek to the phase-matched position**, by up to ½ beat (EngineBuffer::processSeek, BpmControl::getBeatMatchPosition). This is the same shape as Traktor and Harvesta 1.0, so an early press can start before the cue. | high (code) |
| What triggers it | The **per-deck Quantize** (default on) and another deck playing, **whether or not sync is on**. With Quantize off: no seek and no trim (tempo only). | high |
| Release | Goes back to the cue exactly, with no phase shift. A press and release inside one audio buffer gives a silent stab. | high / medium |
| Correction while playing | A **rate trim only**, never a seek. No correction within 1 % of a beat; proportional from 1 to 20 % of a beat (gain 0.7, slew 0.02 per callback); beyond 20 % of a beat a fixed +5 %. **Capped at ±5 %.** | high (code constants) |
| Time to come into phase | About 4-6 beats from a 0.2-beat error, 6-10 s from ½ beat, worked out from the constants. | medium (not measured) |
| Pitch | Key Lock is not forced. Without it, the trim bends the pitch up to about 0.85 semitone (85 cents). | high |
| Loops | L1/L2: the synced start is wrapped to stay inside the loop. L3: the sync code doesn't know about loops; followers only trim. A loop under 1 beat on the deck turns its trim off. | high |
| CUP mode | Plays on release, so it isn't a stab. Hot cues ignore the cue mode. | high |

### Pitch against time: what each approach costs (128 BPM)

Converting a tempo change to pitch, with Key Lock off: 3 % ≈ 51 cents, 5 % ≈ 84 cents, 6 % ≈ 101 cents (one semitone), 12.5 % ≈ 204 cents, 25 % ≈ 386 cents, 50 % ≈ 702 cents. With Key Lock on, the pitch is held, but the audio is time-stretched by the same percentage, which brings stretch artefacts at large amounts.

**Harvesta today and DEV1's figures** (an estimate, not a measurement; from the study brief):
- The smooth correction caps at ±3 %, and Harvesta hard-snaps when the deck is more than 0.06 beat out.
- Pulling in within 1-4 beats needs an average tempo change of 3-12 % at ⅛ beat out, 6-25 % at ¼ beat, and 12.5-50 % at ½ beat. A smooth ramp peaks at about 1.5× those averages.

| Cap | ⅛ beat out | ¼ beat out | ½ beat out | Pitch at the cap, Key Lock off |
|---|---|---|---|---|
| 3 % (Harvesta's smooth correction today) | about 4 beats | about 8 beats | about 17 beats | about 51 cents |
| 5 % (Mixxx's trim cap, source) | about 2.5 beats | about 5 beats | about 10 beats | about 84 cents |
| 6 % | about 2 beats | about 4 beats | about 8 beats | about 101 cents |
| 25 % (a 1-beat pull from ¼ out) | 1 beat or less | 1 beat | 2 beats | about 386 cents |

**What the other tools trade:**

| Tool | How it gets into phase | Pitch cost | Time cost |
|---|---|---|---|
| Traktor 4.4.1 (measured) | A hard jump at the start; it never pulls | none | none, but an **early press is silent** for up to ½ beat |
| rekordbox 7.2 (measured) | No correction on a CUE stab; a jump at PLAY | none | none; the offset stays while CUE is held |
| Mixxx 2.5 (source) | A hard seek at the start, then a trim of ±5 % at most | up to about 84 cents with Key Lock off | 4-10 beats to close any leftover error |
| CDJ, Serato, Engine DJ, VirtualDJ (docs and forums) | CUE is uncorrected, or sync drops | none | the offset stays |

**Each option:**

| Option | Pitch change | Time to be in phase | Silence risk |
|---|---|---|---|
| (0) Today's hard jump | none | immediate | an early press is silent for up to ½ beat (as in Traktor) |
| (i) Glide | 51-101 cents at a 3-6 % cap (4-17 or 2-8 beats); 386-702 cents for a 1-beat pull from ¼-½ out. Key Lock on hides the pitch but stretches the audio 3-50 %. | 1-17 beats, depending on the cap | none |
| (ii) No correction while held; align at PLAY | none while held; at PLAY none with a jump, or as (i) with a glide | at PLAY | none while held |
| (iii) Wait for the phase | none | the start is delayed by up to ⅛-1 beat | a short stab can end before it starts |
| (iv) A setting | as the chosen modes | as chosen | as chosen |
| (v) No stretch, keep the offset | none | never (the offset stays until the user corrects it) | none |
| (v-⅛) A ±⅛-beat dead zone | none within ±⅛ (at most 58.6 ms off, inside the user's tolerance); beyond it, as the chosen option | as the chosen option, beyond ⅛ | none within ±⅛ |

## Design options for Harvesta (for the user to choose)

These are the user's options for the stab on a synced deck in 1.0.2 (HV-168). They are listed neutrally; the user picks.

**Background:**
- At 128 BPM, ⅛ beat is 58.6 ms; the user counts a press within ±⅛ beat as on the beat.
- DEV1's figures: pulling into phase within 1-4 beats needs a 3-50 % tempo change, depending on the offset, against today's 3 % cap.
- Loops (L1-L3) apply to every option: a stab's start must stay inside an active loop (Mixxx wraps it; Traktor jumps within it).
- With a master looping a fraction of a beat, neither Traktor nor Mixxx re-phases continuously.

| Option | How it feels | What it costs | Compared with Traktor 4.4.1 | Compared with rekordbox 7.2 | Size |
|---|---|---|---|---|---|
| **(0) Keep today's behaviour**, a hard jump at the start | In phase at once. An early press is silent, or heard late, for up to ½ beat. | Nothing. | **The same** (measured). | Different: rekordbox plays a CUE stab at once from the cue. | none |
| **(i) Play at once, then glide into phase** (the user's idea) | Every stab sounds at once from the cue. The first hit is off by the press error, then slides into phase over 1-4 beats; a big error is heard as a tempo wobble, or as a pitch bend without Key Lock. | A pull controller with a much higher cap than 3 % (up to about 50 % for a 1-beat pull), time-stretch during the pull, tests at each offset and for loops. | Different: Traktor jumps and has the early silence; it never glides. | Different: rekordbox keeps the offset while CUE is held and jumps only at PLAY. | M, 2-3 days |
| **(ii) No correction while held; align on PLAY or release-to-play** | The stab plays exactly from the cue while held. When the deck goes on playing, it lines up, by a jump (as rekordbox does) or a short glide (choose one). | Gate the start alignment while CUE is held, and do one alignment at the PLAY edge. | Different: Traktor aligns at once, with the early silence. | **The same as rekordbox** (measured: CUE keeps the offset; PLAY during the hold snaps into phase). | S, about 1 day (with a jump at PLAY) |
| **(iii) Wait for the phase** (a quantized start) | The press is held back until the deck's beat meets the master's: up to ⅛ beat, or up to a whole beat, late. A short stab can end before it starts, unless a minimum length is latched. Feels late. | A scheduled start in the engine, plus a minimum stab length. | Different: Traktor jumps instead of waiting. | Different: rekordbox's CUE doesn't wait. (Its hot cue/loop quantize preference can wait for the next beat, per its docs.) | S-M |
| **(iv) A setting to choose between them** | Each user picks the feel, for example (0), (ii) or (v). | The chosen modes, plus one preference, its tests and its help text. | Traktor has no such setting (QUANT, SyncMode and CUP mode didn't change it). | rekordbox has none for a CUE stab. | the chosen modes plus S |
| **(v) No stretch, keep the offset** (the user's "no stretch") | The snappiest: it plays at once from the cue at the synced tempo and is never corrected. A press within ±⅛ beat stays within the user's tolerance; a sloppy one stays off until nudged or until SYNC is pressed again. | Turn off the start alignment for CUE and hot-cue stabs; keep tempo sync. | Different: Traktor jumps. | The same as rekordbox **while CUE is held**; rekordbox then aligns at PLAY, (v) never does. | XS-S, under a day |
| **(v-⅛) A variant for (0), (ii) or (v): no correction within ±⅛ beat** | A press within the user's tolerance plays exactly from the cue and is left alone; only a press further off is corrected, by the chosen option's method. Within tolerance, a stab never goes silent. | A dead zone of ⅛ beat on the start alignment (Mixxx's is 1 % of a beat). Small, with tests at −⅛, −1/16, 0, +1/16, +⅛ and ±½. | Different: Traktor corrects every press, with no dead zone. | rekordbox never corrects a CUE stab at all, so it has no need for a dead zone. | XS on top of the chosen option |

## Phase 2: the Carbon window plan (carried out 2026-11-17; kept for the record)

All observation runs happen on the **Carbon**, in one research window of two blocks: Traktor, rekordbox, Serato and Mixxx. There is no run on the mini PC or the Yoga. The HV-167 LED check is not possible without moving hardware (the X1s are on the Yoga) and is dropped.

Scope:
- HV-168: stabs on a synced deck, and loops L1 to L3.
- HV-166: where a song is cued when it loads.
- HV-129: key match.
- HV-169 (now in 1.2): where each tool puts the first beat, against a 30 s intro rule; and whether re-analysis keeps the user's own early cues, with no re-gridding over them.

### Step 0, read only (stop if it fails)

- Find where Traktor keeps its settings and collection on the Carbon:
  - read the Documents folder from the registry (`User Shell Folders` > Personal);
  - test whether `Documents\Native Instruments\Traktor 4.4.1` exists.
- **If it is under OneDrive: stop, change nothing and tell Packaging.**
- Note, without changing them:
  - where rekordbox (`%APPDATA%\Pioneer`) and Mixxx (`%LOCALAPPDATA%\Mixxx`) keep theirs;
  - that the libraries still point at `C:\HvResearch\tracks`.
- Check that no DJ app, Harvesta or Traktor is running. If one is, report it and never kill it.

### What DEV3 brings

All of it is created only inside `C:\HvResearch\`, which is already on the deletion list.
- **Synthetic test tracks**, in `C:\HvResearch\tracks\hv168\` (no music is used):
  - **M**: kicks at 128 BPM;
  - **S**: 2 kHz bursts on each beat;
  - **HV-166 and HV-169 set**:
    - **P¼, P½, P¾**: a pickup ¼, ½ or ¾ beat before the downbeat;
    - **SIL**: 8 s of silence first;
    - **HARD**: a kick at 0:00;
    - **I20, I40**: a 20 s and a 40 s beatless intro before beat 1, for the 30 s intro rule;
  - **HV-129 set**: tonal loops with known keys: C major, D major, E major, F♯ major, A minor and B♭ minor.
- **The stab script**, `C:\HvResearch\scripts\stab.ps1`: SendInput, nothing installed. It logs each press with a QPC timestamp.

### Block 1: Traktor (about 2 h 10 min)

| Block | What | Time |
|---|---|---|
| Set-up | Back up Traktor's settings folder to `C:\HvResearch\traktor-backup\` with a hash list. Set the preferences: import at startup off, consistency check off, analyse on import, internal mixing, recorder to `C:\HvResearch\rec\`. Add a keyboard mapping for the stab script. Import only the hv168 test tracks into a playlist, HV168. Dry run. | 25 min |
| HV-168 offsets | A sweep from −½ to +½ beat in 1/32-beat steps (33 presses of 60 ms, one every 2 beats), plus 4 held stabs of 2 beats. Run it for CUE, Hot cue, CUP Instant and CUP On Release; BeatSync and TempoSync; Quantize on and off (the most informative 10 combinations first). | 40 min |
| Key Lock | The pull-in rows again with Key Lock on and off | 10 min |
| Fast stabs | 64 at ¼-beat spacing | 5 min |
| Loops | L1: a 4-beat loop active on S. L2: the cue inside an active loop. L3: M looping 4 beats, then 1.5 beats. | 15 min |
| HV-166 | Load P¼, P½, P¾, SIL and HARD with no markers: Initially cue on and off, SNAP off. Read the playhead each time (screenshot). | 15 min |
| HV-169 | Read the first grid marker on P¼, P½, P¾, SIL, HARD, I20 and I40. Then set a hot cue on I40 at 0:05 (in the intro), run AutoGrid again (re-analyse), and see whether the cue and the first marker move. | 10 min |
| HV-129 | Traktor has no key-match button. Note the semitone steps, the Key knob and Resulting Key on C against F♯ with Key Lock on and off. | 5 min |
| Restore | Close Traktor. Move every file it created or changed to `C:\HvResearch\traktor-window-files\` (nothing deleted), copy the backup back, and check it against the hash list. | 15 min |

### Block 2: rekordbox, Serato, Mixxx (about 2 h 30 min)

| App | What | Time |
|---|---|---|
| Set-up | Copy the test tracks into each app's test library. Key mappings: rekordbox and Mixxx by file edits, backed up and logged; Serato settings are the user's own UI step. Dry run. | 20 min |
| rekordbox | HV-168: CUE and Hot cue × Beat Sync, Quantize on and off, the offset sweep, L1 to L3. HV-166: load position. HV-129: Key Sync on C against D, E, F♯, A minor and B♭ minor (the target, the shift, the tritone, the mode, Key Lock). HV-169: the first beat on the set, and whether a hot cue on I40 survives re-analysis. | 45 min |
| Serato | The same, with Smart Sync and Simple Sync, and Key Sync (Pitch 'n Time) where the licence allows | 45 min |
| Mixxx | A check of the source findings: the phase seek at start, the ±5 % trim, loops, sync_key on the HV-129 set, the first beat | 25 min |
| Clean-up | Restore the edited settings files, close all three apps | 15 min |

**Total:** about 4 h 40 min in two blocks. If time is short, cut from Mixxx first (the source already answers it), then the other apps' rows. No Traktor row is cut: since the desk REA could not reach the engine code, Block 1 is the main source for Traktor.

**Recording:** each app's own recorder of its master output. No press-to-sound delay is measured, because that would need the DB2. Everything is analysed afterwards at the desk.

### Rules

- Research windows only, booked by Packaging; DEV3 does not take the Carbon on its own.
- Each app is open only in its block, and Harvesta and the other apps are closed.
- Test folders only (`C:\HvResearch\tracks`), with each library's writing, auto-import, analysis of the user's music and updaters off.
- Never `Music\_Serato_`.
- No music is moved, renamed or deleted; nothing is deleted at all.
- Facts, not code.
- Anything created goes on the deletion list.

### Added to the deletion list (HV-066, at the end, on the user's OK)

All of these are inside `C:\HvResearch\`, which is already listed:
- `C:\HvResearch\tracks\hv168\`
- `C:\HvResearch\scripts\`
- `C:\HvResearch\rec\`
- `C:\HvResearch\traktor-backup\`
- `C:\HvResearch\traktor-window-files\`

## Send-back ledger: what Phase 1 read

- **Mixxx source**, read only, under `vendor-src/mixxx/src`:
  - `engine/controls/`: bpmcontrol, cuecontrol, ratecontrol, loopingcontrol, enginecontrol, quantizecontrol, keycontrol (.cpp)
  - `engine/enginebuffer.cpp`
  - `engine/sync/`: enginesync.cpp, synccontrol.cpp, enginesync.h, syncable.h
  - `preferences/dialog/dlgprefdeck.cpp`
- **Traktor 4.4.1**: strings only, no code: `Loading.Advanced.CueToMarker`, `Transport.Synchronize.Start`, `Transport.Loops.PhaseSyncOnExit`, `Transport.SyncMode`, `Transport.MasterQualified`, `Transport.OnAirDecksMaster`, `AVCupMode`, `AVSyncMode`, `QuantizeControl`, `onTrackAutoGrid`.
- **Public pages (URLs kept in the desk notes)**: rekordbox, Pioneer community, Serato and DJTechTools, Engine DJ community, VirtualDJ, Algoriddim.
- Ledger rows in the existing format: `reference/parity/rea/ledger-rows-hv168.md`.
- **Downloaded with the user's OK (2026-11-17), to the mini PC only, read only:** beat-link (a git clone, commit 1483c00, 3.4 MB) and the Engine DJ User Guide v5.3.0 (9,049,263 bytes). The CDJ-3000 manual was not available from the official source and was skipped.
