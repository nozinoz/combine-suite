# Vendor-derived code: what goes in, and what goes back

Owner: main chat (V2.0 REQ). Started 15 Nov 2026 from the user's instruction. Status: decision tree accepted by the user (15 Nov): "I agree with the decision tree. Proceed." Revised the same day to the user's best-of-breed rule (below). Send-back terms: proposal stands, to confirm with the contract manager.

## Agreements (user, 15 Nov)

Each agreement was reached separately with one vendor. The contract manager and General Counsel manage them as one portfolio.

| Vendor | Products we work from | Agreement |
|---|---|---|
| Native Instruments | Blanket (user, 15 Nov): "all applications and packages and code in the native access toolset and on the website as part of their bundle". Today: Traktor Pro 4.4.1 (decompiled), its manual, X1 MK1 and Controller Manager behaviour | Yes, everything NI has |
| AlphaTheta (Pioneer DJ) | rekordbox, Pioneer formats | Yes |
| Serato | Serato DJ, its library format | Yes |
| Mixxx | Mixxx source code and documentation | Yes |
| Anyone else (other library managers, iZotope, Steinberg, the stretcher and stem libraries, and others) | | None reached yet. Each new pull is logged against "no agreement yet" so the contract manager can see it |

## What "put back" means here

Code learned through REA or worked out from these vendors' software comes back into the build wherever it earns its place, and not where it doesn't. The tree below decides each piece. It replaces the blanket rule in HV-092 ("rebuild all decompiled code with our own before public release") with a choice made piece by piece. HV-092 is a Harvesta 1 backlog row, so the Harvesta 1 requirements chat makes the change to it.

**Flag the limits (user, 15 Nov):** "we need to flag things and understand where the limitations are so we can get the agreements in place." Every ledger row names its agreement. Where that's unclear, the row says so. This includes another company's code that ships inside a vendor's product (for example a licensed library inside Traktor). The open rows go to the contract manager as a list.

## Inventory today

| Where | What came from the vendor | Vendor |
|---|---|---|
| app/src/orig_dsp.rs (410 lines) | Classic EQ, channel filter, effect dry/wet law, rebuilt from decompiled code (24 address references) | NI |
| app/src/fx.rs, mixer.rs, engine.rs | Effect ids and values, hot cue states, mixer numbers | NI |
| app/src/app.rs, ui_deck.rs, ui_settings.rs, looprec.rs, recorder.rs | Default settings and behaviour read from decompiled code and the manual | NI |
| app/MECHANICS.md (613 lines) | Every address and number used above | NI |
| reference/parity/x1mk1-traktor-trace.md, tools/db2*, .tsi export | X1 MK1 and Controller Manager behaviour | NI |
| reference/research/v2/rekordbox.md, serato.md, dj-cue-storage.md | Facts only, no code | AlphaTheta, Serato |
| reference/research/v2/mixxx.md | Facts only, no Mixxx code built in yet | Mixxx |
| Our own alternative: clean_dsp.rs (HV-092 groundwork, commit a380ab9, not wired in) | Textbook DSP fitted to Traktor captures | none |

## The decision tree (one run per piece of code; best of breed, user 15 Nov)

The user, 15 Nov, verbatim: "If it's the core code that comes out of the native instruments product, and that is the product that is the most effective tool and gets us the best result, then I want to use that. If it's something that we've developed in-house, then that should be the primary ... If it does take a while to go from our internal code to back to the core code ... then we'll put that on the pipeline and then introduce that when the time comes". Also: "Don't be lazy with the amount of work that it takes."

So the best result wins, and the work it takes is never a reason to skip it. A slow port goes on the pipeline instead.

```
1. Which agreement covers it?
     Always add a send-back ledger row. If no agreement covers it yet, mark
     it "unclear" for the contract manager, then carry on (it is still evaluated).

2. Find every candidate for the job:
     ours (in-house), the vendor's (decompiled), open source (Mixxx and others),
     and any third-party component inside a vendor product.

3. Bench-off on the Yoga, same tests for all candidates:
     - accuracy against the reference (Traktor's own output for parity,
       capture and compare as fx_fit does)
     - processor cost per audio callback, and the worst callback
     - added delay; click-free on changes; all existing tests pass
     - for non-audio parts: correctness on the test set, speed, memory
   The best result wins.
   On a tie (within measurement noise), the in-house version is primary.

4. If the winner isn't the one wired in today:
     - estimate the days to bring it in (port, adapt to the architecture:
       real-time safe, the backbone rules, the block contract; tests; review)
     - put it on the pipeline as a backlog row (v1 rows through V1+
       requirements, v2 rows in BACKLOG-v2.md), with the bench-off numbers
       and the estimate
     - until it lands, the current version stays

5. Bring it in on a branch. The file header names the source. Add the
   send-back ledger row. The release bar is the 3-hour gig test.
```

### First case: orig_dsp.rs against clean_dsp.rs (HV-092)

- Candidates: orig_dsp.rs (decompiled from Traktor, wired in) and clean_dsp.rs (in-house, commit a380ab9, not wired in).
- The bench-off is cheap, because fx_fit already compares a render with Traktor captures. About 1 to 2 days, queued with Packaging.
- If Traktor's version is clearly better, orig_dsp.rs stays. If it's a tie, clean_dsp.rs becomes primary, which means a pipeline row to wire it in.

**Public releases (user, 15 Nov):** asked whether public releases should wait for the HV-092 bench-off, the user said, verbatim: "Don't wait". Releases resume with the current mixer sound (orig_dsp.rs), and the bench-off result follows in a later release.

## Send-back ledger

One row per piece of vendor-derived code: vendor, file(s), what it does, where it came from (address, manual page, or format fact), the date it came in, and the release it first shipped in. The main chat keeps the ledger. Each pack is cut from it.

## Send-back: the three questions, reframed

- **When.** Every time, or at set points? Proposed: at each milestone that changes vendor-derived code (a Harvesta release, or the v2 gate), not on every commit.
- **To whom.** Proposed: always to the contract manager, who forwards each pack to that vendor's contact. We never send to a vendor directly.
- **In what form.** When we send code back, what does the vendor actually receive? Three options:
  - **The files themselves:** a copy of our source files that came from their software, plus a one-page note of what changed since the last pack.
  - **A change list (patch):** only the lines we changed against their original code. This only works where we started from their source, which today means Mixxx.
  - **Read access to our repository:** they look at it themselves. This shows them everything, not only their part.

  Proposed: the files plus the note for NI, AlphaTheta and Serato; a patch for Mixxx.

## Open (for the user and the contract manager)

1. Confirm the three proposals: at milestones; through the contract manager; files and a note, or a patch for Mixxx.
2. Whether any agreement says something different for a particular vendor.

## Further REA on software we already hold (best-of-breed sweep, 15 Nov)

**Every component, not only where a row is waiting.** The user wants the best of breed "for all of the snippets of code, decompiled elements, software applications, and modules and components that are in these tool sets". So the sweep covers every subsystem of the products we hold. The timeline sets the order, not the size of the work.

What we hold:
- On the mini PC: Traktor Pro 4 (Traktor Pro 4.exe, 544 MB), Controller Editor, Native Access, NTKDaemon, and NI's bundled plug-ins (iZotope, zplane, Celemony). There are earlier Ghidra analyses of Traktor (MECHANICS.md, x1mk1-traktor-trace.md) and of the DB2 driver (C:\Claude\ArtCraft\db2-rea).
- The Mixxx source: download approved 15 Nov, in C:\Claude\ArtCraft\vendor-src\mixxx.
- On the laptops: rekordbox, Serato and Mixxx, under the research-window rules.
- Inventory of other companies' code inside NI's software: reference/parity/rea/third-party-in-ni.md.

Order (v1 parity first, because of the timeline):

| # | Subsystem | Candidates to compare | Waiting for it | Status |
|---|---|---|---|---|
| S1 | Effects (15 HV-059 effects, Group mode) | Traktor, ours, Mixxx | HV-059 | Running |
| S2 | Mixer EQ, filter, limiter and boost | Traktor (orig_dsp), ours (clean_dsp), iZotope Maximizer inside Traktor, Mixxx | HV-092 | Bench-off queued with Packaging |
| S3 | Key lock and time-stretch | zplane élastique in Traktor, Signalsmith (ours), Rubber Band, Bungee, Mixxx | HV-094, M1 | After S1 |
| S4 | Stems: separation, and gain, mute and filter laws | Traktor's (HT-Demucs through iZotope's DLL with ONNX Runtime), ours (HT-Demucs), Mixxx | HV-081 | After S1 |
| S5 | Beat, tempo and grid detection | Traktor, ours (autogrid), Mixxx (QM, Queen Mary) | Grid rows, V2-036 | Mixxx part now |
| S6 | Key detection | Traktor, ours, Mixxx | Library analysis | Mixxx part now |
| S7 | Sync, master clock and phase | Traktor, ours (sync_real), Mixxx | Sync rows | After S3 |
| S8 | Loudness and auto-gain | Traktor, ours, Mixxx (ReplayGain, EBU R128) | Auto-gain rows | Mixxx part now |
| S9 | Waveform analysis and drawing data | Traktor, ours, Mixxx | HV-064 | Later |
| S10 | Library formats: NML, rekordbox, Serato | Traktor, ours, Mixxx parsers, rekordbox and Serato on the laptops | Crate stages 4 and 9 | Mixxx part now |
| S11 | Controllers: X1 MK1, HID and MIDI, scripting | Traktor and NTKDaemon, ours, Mixxx controller engine | Controller rows, V2-087 | Mixxx part now |
| S12 | Audio file decoding (MP3 time origin) | Traktor's decoder, ours, Mixxx (and FFmpeg inside it) | cp1 time origin | Later |
| S13 | Recorder, loop recorder, Remix Decks | Traktor, ours | v1 rows | Later |
| Parked | Massive XL and other NI instruments | | Synthesizer (V2-096, parked by the user) | Until the user un-parks it |

Rules for every batch:
- The analysis is static and read-only. Nothing is installed, and no vendor software is run or changed.
- The downloaded Mixxx source is read only. It is not built or run.
- No app code is touched by this sweep. Results are facts, pseudo-code and bench-off candidates in reference/parity/rea/. The developers build from them, through the pipeline rows.
- Each finding gets a send-back ledger row naming its agreement, or "unclear", for the contract manager.

## REA log: functions read (Native Instruments, Traktor Pro 4.4.1; agreement: yes, blanket)

| Date | Functions (address) | Purpose | Vendor | Notes |
|---|---|---|---|---|
| 2026-11-17 | FUN_1405367f0, FUN_140514590, FUN_140c652a0, FUN_140c68640 (settings loaders for CueToMarker, Synchronize.Start, PhaseSyncOnExit, SyncMode); registry FUN_140c04fe0 (strings only) | HV-166/HV-168 study | Native Instruments | Settings plumbing only; behaviour not reached. Facts in reference/parity/rea/hv166-168-traktor-cue-load.md. No code copied. |
