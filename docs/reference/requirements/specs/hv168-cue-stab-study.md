# HV-168 study: cue stabs on a synced deck, across DJ tools

Owner: V1+ REQ (brief). Packaging runs the work, books the laptop windows and assigns a DEV. Target: the HV-168 design for 1.0.2.

## Why

The user's decision (2026-11-17, via V2.0 REQ), verbatim: "I'm happy for the stabs and the queuing work to be done in 1.02. I would try and study behavior across all of the DJ tools before we land on what we should do here. I need an effective, efficient, and really quick way of getting sync lifted to being effective. I know that the Pioneer CDJs have a really snappy queue, but I don't think they're synced. So that's something to think about. Sync was lit."

The confirmed cause in Harvesta: with SYNC on (BeatSync), a cue stab from a stopped deck counts as a start. `engine.rs` `control_block` then aligns the phase (`beat_sync && !was` → `align_phase`). An early press starts in the quiet before the kick, so the user hears nothing. The X1 path, the CUE hold and `cue_down`/`cue_up` are unchanged since v1.0.

**More user input (2026-11-17, via V2.0 REQ), verbatim:** "The queuing and staying to the beat is something the DJ has to learn how to do. A good DJ will be at the most an eighth of a beat off the mark when pressing any other buttons, so they're not going to be as far as half a beat away from the mark. So we can actually tighten the tolerances up on this. The other option to play without stretching and time stretching the cue audio is just to let it play in sync, perfectly synced up, but just let it play the whole cue sample, an eighth of a beat to the right or to the left, and just let the DJ work it out that they're not effectively that good at it. I do play a lot of loops, so queuing over a loop is needs to be resolved regardless of what we do with the treatment."

What this sets:
- **Tolerance:** presses land within ±1/8 beat of the mark. The options and tests are designed for that. A ±1/2 beat press is only an edge case: it must still sound, but it needn't sound good.
- **A named option, "no stretch":** the stab plays from the cue point at once, at the synced tempo. There is no phase correction while it is held, so it keeps the press's offset of up to 1/8 beat. The DJ owns the timing.
- **Loops are required, whatever option is picked.** Cue stabs must work in all three of these cases, which are in the study, the tests and the Traktor REA:
  - (L1) a stab on a deck with an active loop;
  - (L2) a stab whose cue point is inside a loop;
  - (L3) a stab over another deck's loop. That deck is playing a loop and may be the sync master.

  Packaging and DEV1 are to confirm which case the user meant, but all three are covered either way.

**Who and when (Packaging, 2026-11-17):**
- DEV3 owns the study.
- Phase 1, desk work, starts at once: beat-link, the Mixxx source, the existing Traktor REA and captures, the manuals, and Engine DJ where a build is already on disk. Any download goes to Packaging first, for the user's OK.
- Phase 2 is the laptop windows on the Yoga, provisionally 19 and 20 Nov, after the 1.0.1 rc.4 closing run.
- **Changed 2026-11-17 (user, via V2.0 REQ):** the observation runs of the other tools happen on the Carbon, using its installed Traktor, Serato, Mixxx and rekordbox. Packaging arranges the window. The strict competitor-app rules apply there: research windows only, a test folder, writing off, and never touching `Music\_Serato_`. The Yoga stays for Harvesta tests.
- DEV1's rate numbers are the Harvesta baseline.

## Questions, for each tool

1. **The stab on a synced deck.** What does a CUE stab do, and what does a hot-cue stab do, from a stopped deck with sync on? The possible answers:
   - a hard phase jump at the start;
   - a delayed start that waits for the phase;
   - it starts at once, then pulls into phase;
   - no correction while the button is held, then a correction on release or play.
2. **Pulling in.** If the deck starts off-beat, how fast does it pull into phase (ms, or beats), and how audible is that (a pitch bend, a skip, or a time-stretch glide)?
3. **Repeated stabs.** Do fast stabs (1/4-beat spacing at 128 BPM) all sound? Does each one land in the same place?
4. **Press-to-sound latency** where it can be measured: input event to the first audio at the output, with the buffer size noted.
5. **Settings.** Which preference or mode changes the behaviour? Traktor's CUP Mode Instant / On Release, the sync mode (beat or tempo), and quantize are examples.
6. **The pull-in rate (added 2026-11-17, DEV1's sizing).** What is the cap on the tempo change used to pull into phase? How long does it take to converge, in beats? Does the tool use Key Lock, or a time-stretch, while pulling in, and is the pitch change audible on sustained notes?

   DEV1's arithmetic for Harvesta at 128 BPM is an estimate, not a measurement. Harvesta's smooth correction today caps at ±3 % (about 51 cents with Key Lock off), and it hard-snaps when the deck is more than 0.06 beat out. Pulling in within 1 to 4 beats needs these average tempo changes:
   - ⅛ beat out: 3 to 12 %;
   - ¼ beat out: 6 to 25 %;
   - ½ beat out: 12.5 to 50 %.

   A smooth ramp peaks about 1.5× those averages. Time to converge at each cap:

   | Cap | ⅛ beat out | ¼ beat out | ½ beat out |
   |---|---|---|---|
   | 3 % | about 4 beats | about 8 beats | about 17 beats |
   | 6 % | about 2 beats | about 4 beats | about 8 beats |

   With Key Lock on, the pitch change is hidden, but the audio is stretched by 12 to 25 %, which brings its own artefacts. The comparison must show the user this pitch-versus-time trade-off for each option.
7. **CDJ.** Does a CDJ-3000 with Beat Sync on correct a cue stab at all? The user says the CDJ cue is "really snappy" but isn't sure CDJs sync on cue.

## Tools and how

| Tool | Status | Method |
|---|---|---|
| Traktor Pro 4.4.1 | covered (NI) | REA plus a run on the laptop in a research window with the X1s |
| rekordbox | covered (AlphaTheta) | REA plus a run in Performance mode; the CDJ behaviour via rekordbox, cdj3k-emu or beat-link |
| beat-link (CDJ protocol) | cleared (Deep Symmetry, 16 Nov) | read the source and docs for the CDJ sync and cue state |
| Serato DJ Pro | covered | REA plus a run |
| Mixxx | covered | read the source (sync and cue engine) and a run |
| Engine DJ | cleared (inMusic, 16 Nov) | REA and a run, or the manual where no build is to hand |
| VirtualDJ, djay | not covered | manuals only, marked as such; no clearance request (user, 2026-11-17: "Leave virtual DJ and DJ aside. Just read the manuals for now. But yeah, let's do a look at some of the other software that's available to us.") |

The rules apply:
- Competitor apps run in research windows only, on a test folder, with writing off.
- Never touch `Music\_Serato_`.
- The user's music is never moved, renamed or deleted.
- Laptop windows go through Packaging.
- Facts, not code: findings describe behaviour and are not copied code. Any vendor code that is read goes in the send-back ledger (specs/vendor-code-review.md) with its agreement.

## Measurement

- The same test track (a clear kick, a known grid, about 128 BPM) and a second synced master deck playing.
- Record the master output. Use a loopback or the DB2 return where possible.
- Stab at controlled phase offsets of −1/8, −1/16, 0, +1/16 and +1/8 beat against the master (the user's tolerance), plus ±½ beat as an edge case that must still sound; and in each loop case L1, L2 and L3. Use a scripted MIDI sender where the tool accepts MIDI, otherwise hand presses logged against the recording.
- Report, for each tool and each offset: whether there is sound (yes or no), the start offset from the cue (ms), the time to come into phase (ms), and any audible artefact.

## Output

Write a short comparison table and 3 to 5 design options for Harvesta in `reference/research/v2/eval/hv168-cue-stab-comparison.md`. For each option, give how it feels, what it costs, where it differs from Traktor and its size.

Candidate options to test against the findings:
- (i) Play at once, then glide into phase. This is the user's idea, through a short time-stretch or tempo pull.
- (ii) Play at once with no correction while held, then align on release or play.
- (iii) Wait for the phase, as Traktor-style quantize does.
- (iv) A setting that lets the user choose between them.
- (v) "No stretch" (the user's option): play at once from the cue at the synced tempo, with no correction while held, keeping the offset of up to 1/8 beat.

Every option must handle the loop cases L1 to L3.

The options go to the user via V2.0 REQ. The user picks, and then HV-168 (a) and (b) are designed and built in 1.0.2.
