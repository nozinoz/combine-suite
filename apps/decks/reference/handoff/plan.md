# Harvesta Pro: Traktor Pro 4 parity for a 3-hour live set

## Context
Harvesta Pro (`C:\Claude\ArtCraft\Harvesta\app`, Rust + egui, about 24.7k lines) was built by Craft Anything (CA) over 24 rounds as a Traktor Pro 4 clone. It has 4 decks, an internal mixer, 31 FX, a library and 68 passing tests.

The acceptance test is a **3-hour DJ mix** on your laptop with an **Allen & Heath Xone:DB2 in External Mixer mode** and **two Traktor Kontrol X1 MK1**. Run in Traktor and in Harvesta, it must lose no functionality and no performance.

Harvesta is far from that today:
- **Missing entirely:** MIDI, HID, External Mixer mode and multi-output routing for deck channels. The app labels them "not part of v0.1".
- **Dropout risk:** the UI and the audio callback share one `Arc<Mutex<Engine>>`, and the callback outputs silence when it can't get the lock. That means dropouts over long sessions.
- **Recorded crash:** `pinned/play.log` shows a WASAPI device-invalidated error (0x88890004) with no recovery.
- **Weak spots:** keylock is a home-made grain shifter, and you reported Beat Sync drifting.
- **Wrong target:** CA's checks are pixel match on a Preferences screenshot (stuck at 93%) and "the value is in the code". Neither tests the gig.

**Decision:** Claude leads the architecture, controller support, DB2 integration and testing. CA gets only narrow, non-overlapping jobs (for example visual polish of a finished page), and never while Claude is editing `app/`.

**Facts from the surveys:**
- Traktor 4.4.1 (build 22) is installed and runs as a Demo, which is fine for comparison.
- Settings are in `C:\Users\nosta\OneDrive\Documents\Native Instruments\Traktor 4.4.1\`: WASAPI Exclusive, 48 kHz, latency 512, **no controllers configured**.
- No DB2 driver, NI X1 driver or ASIO driver is installed, and neither device has ever been connected.
- The Traktor Pro 4 manual is only in Temp: `C:\Users\nosta\AppData\Local\Temp\nimanual\m.pdf` and `m.txt`.
- A previous REA project exists at `investigation.cany\` (about 120 evidence records, 6 unknowns).
- The Rust toolchain is `stable-x86_64-pc-windows-gnu`.

## Phase 0: Setup (you, then Claude)
**Update, 4 Nov:** the ThinkPad X1 Carbon (your DJ laptop) is the test machine. It already has Traktor and both drivers, so steps 2 and 3 below are mostly done there. Setup steps are in `reference/handoff/LAPTOP-SETUP.md`. Step 4 is done on the mini PC: baseline commit 7d1f078. Step 6 should be redone from the laptop's real Traktor settings.

1. **You:** stop CA.
2. **You:** install drivers and connect the hardware:
   - the Allen & Heath Xone:DB2 Windows driver (USB audio and ASIO), from allen-heath.com
   - the Traktor Kontrol X1 MK1 driver, via Native Access or NI support
   - both X1s and the DB2
3. **You:** set up Traktor the way you play: External Mixer mode, the decks routed to DB2 USB channels, and both X1s on their default mapping. Play 10 minutes to confirm Traktor works as the baseline.
4. **Claude:** protect the code. Run `git init` in `Harvesta\` with a `.gitignore` for `target/`, then commit CA's state as the baseline before any edits.
5. **Claude:** gather reference material into `reference\manuals\`:
   - copy the Traktor manual out of Temp
   - download the X1 MK1 manual from native-instruments.com (you approved this)
   - ask you before downloading the DB2 manual from allen-heath.com, since that's a different site
6. **Claude:** snapshot your working Traktor setup into `reference\baseline\`: Settings.tsi and any exported X1 mappings.

## Phase 1: Parity review (deliverable, then a gate where you decide)
1. **Manual review.** Go through `m.txt` chapter by chapter, plus the X1 MK1 manual, and build `reference\parity\features.json`. Each feature gets:
   - its manual section
   - **gig-critical** (used in an External Mixer + 2×X1 set) or not
   - Harvesta status: done / partial / missing
   - how it will be tested

   This is summarized in my own words. No manual text is copied into the app.
2. **Every X1 control, mapped.** Watch the raw MIDI from each X1 MK1 control with a MIDI monitor, in every layer (Shift, Hotcue mode, FX), and write down what Traktor does with each one. Save as `reference\parity\x1mk1-map.json`. Also record how Traktor tells the two X1s apart and sends LED feedback back to them.
3. **REA on Traktor, focused on behaviour that matters for the set:**
   - Sync and phase-lock behaviour, and the BPM and beatgrid detection results on your real tracks.
   - How External Mixer routing works (which deck goes to which output).
   - The built-in default X1 MK1 mapping (strings and settings in the exe, the `KontrolX1.*` settings keys).
   - The parameters of the FX the X1 controls.

   REA runs from the existing `investigation.cany` project and its evidence is saved there. The rule: REA is for **observing and measuring behaviour**. Decompiled code is not translated into Harvesta from here on. `orig_dsp.rs` and the limiter port are noted as a copyright risk if Harvesta is ever distributed.
4. **Note on the mixer.** In External Mixer mode the DB2 does the EQ, filter, faders and crossfader. Traktor's internal-mixer items, such as the still-unknown crossfader curve, become non-critical for this test.
5. **Deliverable:** a ranked gap list published as an Artifact. **Gate:** you confirm scope before Phases 2–5.

## Phase 2: Engine reliability (needed for any 3-hour run)
**Status, 4 Nov:** merged to main (5c774dc), 86 tests passing.
- **Done:**
  - The audio thread owns the engine (`rt.rs`: the UI mirror diffs into rtrb; status comes back through triple_buffer).
  - Off-thread builds, with replaced items dropped on the UI thread.
  - `health.rs` writes to `%APPDATA%\Harvesta\logs\health-*.jsonl`.
  - A supervisor reopens lost devices, with 200 ms to 3 s backoff.
- **Still open:**
  - Keylock (signalsmith-stretch) and the sync drift fix.
  - Multi-Core Processing is now a no-op.
  - A headphone-device error reopens both streams.
  - Real unplug tests on the laptop.
- **Remove the shared lock** from `engine.rs`/`audio.rs`: the UI sends commands through a lock-free queue (`rtrb`), and the engine publishes a state snapshot back to the UI (triple buffer). The audio callback must never lock, allocate or do file I/O.
- **Decode on worker threads** into preallocated buffers. Track loading never touches the audio thread.
- **Dropout counter and health log:** callback timing, buffer underruns, CPU load and memory, written to `logs\health-*.jsonl`.
- **Device-loss recovery:** reopen the output when WASAPI reports the device is gone, without crashing the set.
- **Replace keylock** with a proper time-stretch library. The candidate is `signalsmith-stretch` (MIT), chosen for quality and CPU use.
- **Fix Beat Sync drift:** refine BPM estimates to sub-0.01 accuracy, and correct phase continuously against the master clock.

## Phase 3: External Mixer mode and output routing
- Make the Mixing Mode setting real. In External mode, each deck goes straight to its own stereo output pair on the DB2. The internal EQ, faders and crossfader are bypassed; deck FX are kept.
- Output-routing preferences that match Traktor's (Output Deck A–D).
- **Device pick-up, like Traktor:** list audio devices with their channel counts and watch for devices being plugged in. When a multichannel interface such as the DB2 appears, offer to switch Mixing Mode to External, the way Traktor switches automatically. Default the routing to your live layout (below). Remember the choice per device.
- **Audio backend:** your real Traktor 3.11.1 setup on the laptop uses **ASIO** ("Xone:DB2 USB ASIO driver", 48 kHz, 512-sample buffer), so ASIO is the main target.
  - Use cpal's `asio` feature. It needs the ASIO SDK and clang, and may mean adding the MSVC toolchain.
  - WASAPI is **not** a fallback for External mode. The DB2's WDM endpoints are stereo only; its 8 channels are reachable only through ASIO (laptop survey, 4 Nov). WASAPI is fine for internal mixing to a stereo device.
  - The routing default follows your live Traktor 3.11.1 settings, which you confirmed on 4 Nov: Deck A to 1/2, C to 3/4, B to 5/6, D to 7/8.
  - The first X1 (KOQMMTS7) controls A+C, and the second (MX0P8RO2) controls B+D. See `reference/baseline/laptop/traktor-setup.md`.

## Phase 4: Controller layer and X1 MK1 support
**Decided 4 Nov 2026:** the X1 MK1 is driven **directly over USB** (vendor protocol, `nusb` crate), not through MIDI mode. The design, the known protocol facts and the capture plan are in `reference/parity/x1mk1-usb.md`.
- **X1 direct USB:** `x1.rs` with a reader and an LED writer per unit, keyed by serial number, reconnecting on unplug, driven by the data in `x1mk1-map.json`.
- **Device setup, like Traktor's, in four parts:**
  1. **Auto-detect.** A plugged-in X1 appears in the Controller Manager as "Kontrol X1 MK1 #1/#2", already mapped, keyed by serial number.
  2. **A Preferences page for the Kontrol X1:**
     - Default Setups: which deck pair each unit controls
     - LED on and off brightness
     - SHIFT and HOTCUE as hold or toggle
     - knob recalibration
  3. **Controller Manager.** Add Device, for a native X1 or Generic MIDI. Import and export mappings. In-Port and Out-Port. Device Target.
  4. **Optional setup wizard.**

  NI's Controller Editor (a separate app that edits MIDI-mode templates) is not needed, because Harvesta drives the X1 natively.
- **MIDI input/output** with `midir` is still needed for generic controllers and DB2 MIDI. It runs on a worker thread and feeds the command queue from Phase 2.
- **Extend the existing Controller Manager** (`keyboard.rs`, `ui_controller.rs`) to MIDI. Reuse its assignment table, modifiers M1–M8, Learn and import/export. Add MIDI devices, In/Out assignments, LED output, and Direct, Relative, Toggle and Hold modes.
- **A built-in "Kontrol X1 MK1" default mapping** that reproduces `x1mk1-map.json`, including Shift layers and LEDs. Two units are handled as separate devices.
- **DB2 MIDI** (its controls, if your set uses them) is added only if Phase 1 shows it matters.

## Phase 5: Close the gig-critical gaps
Work down the Phase 1 gap list. Expected items:
- loading tracks and browsing with the X1 encoder
- hot cues and loops from the X1
- FX units 1–2 on the X1 (the knobs, the on buttons, and which deck each unit is assigned to)
- beatgrid editing
- deck flavours your set uses
- library import from your Traktor `collection.nml`, so both apps have the same tracks (Harvesta can already import NML)

## Verification
1. **`cargo test` stays green**, plus these new tests:
   - a simulated 3-hour render of two synced decks, with phase error under 1 ms throughout
   - a randomized stress test of control events
   - the audio callback never blocks
   - memory does not grow over the run
2. **MIDI replay.** Record your real X1 MIDI into fixtures, replay them into Harvesta, and assert each control has the effect `x1mk1-map.json` lists.
3. **Side by side.** For each gig-critical feature, do the same action on Traktor and on Harvesta with the same hardware, and record pass/fail in `features.json`. Target: 100% of gig-critical items pass.
4. **Unattended 3-hour soak.** Harvesta runs through the DB2 for 3 hours with automated loads and transitions. Pass means 0 dropouts and stable CPU and memory in the health log.
5. **Final test (you):** a real 3-hour mix with the DB2 and both X1s.

## Working agreements
- Only one writer in `app/` at a time. Every phase ends with a commit.
- CA tasks are written as narrow briefs and run only between Claude's phases.
- Progress is tracked in `reference\parity\features.json` and the memory files, because this project will span many sessions.
