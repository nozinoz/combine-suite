# Combine Pro 2: experiments and measurements before stage 1

Test plan, 14 Nov 2026. A document only: no code, nothing run. Written for Dev (who runs the tests) and the V2.0 Planning session (who reads the results).

Sources: TECH-STRATEGY.md section 8, ROADMAP.md ("Before stage 1" and "To check before a stage is promised"), the M3 write-up (`yoga-v2-measurements.md` on branch rc37-integration), and the research reports in reference/research/v2 (low-latency-sync-survey, scripting-language, open-plugin-standards, freedj-3000).

**Status (updated 14 Nov by V2.0 REQ).** The 13 Nov pause is replaced. The user to Packaging (formerly Harvesta-Reqs), 14 Nov: "you will prioritise v1 until its complete. but v2.0 REQs will issue you new work for future iterations. when time and processing time allows, you will also work on v2.0." So this plan runs in Packaging's spare capacity, never in a v1 laptop window, scheduled by Packaging. Thresholds marked "proposed" are accepted by V2.0 REQ as starting thresholds (14 Nov); raw numbers are always kept, so a rule can be re-judged later.

---

## 1. What is already done, and what is left

| Item | State |
|---|---|
| M3 (processor budget of Harvesta 1, 4 decks) | Done, both passes. Result: four key-locked stem decks overload one audio thread on the Yoga (42 % average, 16 ms worst callback, 38 late). Spreading work over cores is a stage 5 must. Not repeated here. |
| M4 (unsigned program from a USB stick) | Needs the gig laptop. Stage 9 only. Not in this plan. |
| E1, E2, E3, M1, M2, M5, M6 | This plan. |
| Partial work from the stopped run | C:\Claude\ArtCraft\v2-measure holds downloads (dl-signalsmith, dl-rubberband, dl-bungee), a started m1-stretch (with an m1.exe and a mini PC output file), a started e2-boundary (Rust project), empty e1-clap and m6-lua, and yoga-scripts. No results were logged, and the download URLs and versions were not recorded. **Treat all of it as unverified.** Step 0 below decides what to keep. |

## 2. Rules for every test (from the user and Reqs)

| Rule | What it means in practice |
|---|---|
| Own folder | Test programs live under C:\Claude\ArtCraft\v2-measure (one sub-folder per test). Never under app/ or tools/. Never through release.ps1. Never in the public repo. Rubber Band is GPL and Surge XT is GPL, so everything stays private. |
| Harvesta 1 untouched | No change to its settings, files or installed build. Do not open its data folder. Do not run it at the same time as a test. |
| One program at a time | The 13 Nov incident (three runs at once, then a graphics-fallback marker left behind) must not repeat. The runner checks for any process named `harvesta_pro*` or any earlier test process, and refuses to start if one exists. |
| No restarts | Not without the user's OK for each one. No driver, power-plan or security change. Keep-awake only through the test program's own execution-state request while it runs. The last laptop step of a night stops keep-awake (see the carbon keep-awake handoff note). |
| v1 first | Any Harvesta 1 test window takes priority. A test stops at once, and is rerun later, if a v1 window comes up. |
| Music | No song deleted, moved or renamed. Tests use generated signals or copies in the test folder. |
| Downloads | Official sources only, source rather than prebuilt, each in its own folder under v2-measure, nothing under OneDrive. Record the URL, version or commit, date and licence of every download in a `SOURCES.txt` (the 13 Nov run did not). Anything new beyond the list the user already OK'd (Bungee, Rubber Band, Signalsmith, clap-sys/clack, a CLAP plug-in, mlua) is asked first. |
| No new hardware | If a test needs a cable or device that is not there, it is reported **blocked** and the alternative in the test is used or proposed. Nobody buys anything. |
| DB2 | Not re-patched without asking. |
| Who answers questions | If the user is away, nobody answers. Skip what needs the user and note it. |

## 3. Common method (applies to every timing test)

- **Build:** release build, same compiler flags on every machine, no `target-cpu=native` (the Yoga's chip differs from the mini PC's). Build on the mini PC, copy the exe to the Yoga's own test folder (C:\HvTest\v2-measure, which already exists there). Copying a test exe is not installing anything.
- **Clock:** Windows QueryPerformanceCounter for all timings. Audio positions come from the ASIO sample counter.
- **Report the tail, not only the mean.** Every timing result gives n, mean, median, p99 (99th percentile) and maximum. A fixed delay can be calibrated out; jitter and glitches are what the DJ hears (IR-175, IR-176).
- **Machine state logged with every run:** laptop name, AC or battery, Windows power mode (read only), number of background processes over 1 % CPU at start, CPU model, audio driver and buffer, date and time, git hash or folder hash of the test program, the version of each library.
- **Warm-up:** the first 5 seconds of every run are thrown away and said so.
- **Repeat:** three runs per setting, results kept separately. Treat a run as suspect if any one differs from the other two by more than 20 % in the p99, and say so.
- **Raw data kept:** CSV beside every summary, in the test's own folder.
- **Sanity anchors** (IR-177), to compare the first numbers against before believing them: USB-MIDI to sound 5 to 9 ms on macOS with small buffers (NIME 2016, measured); Windows 11 ASIO round trip 2.5 to 4 ms at 32 to 64 samples on good hardware (user-reported); driver quality varies three-fold or more. At 512 frames and 48 kHz one buffer is 10.67 ms, so expect tens of ms, not single digits.

## 4. The tests

### E1: host one CLAP block from Rust

| | |
|---|---|
| **Question** | Is hosting a CLAP plug-in from Rust solid enough that the Combine Kit's contract can be "CLAP-compatible"? |
| **Stage that depends on it** | 5 (the Kit contract, the dev host, panels, first block). Also feeds 6 (Kit 1.0) and 8 (VST3 adapter is separate). Not stage 1. |
| **Equipment** | Mini PC first (any machine, no audio hardware needed: offline processing with synthetic input). Then the Yoga for the audio-device run and the timings. Libraries: `clack-host` (0.2.0 seen) and `clap-sys` (0.5.0 seen), MIT/Apache. Test plug-in: Surge XT in CLAP form (GPL-3.0; loaded as a binary at run time, never linked into our code; private). If the Surge XT install also has the separate effects plug-in, use that for the effect checks. Otherwise one effect from another official CLAP source, asked first. |
| **Cable fallback** | Not needed. |

**Method (in order; stop and log at the first hard failure, then try the next item anyway where it is independent):**

1. Find and load the `.clap` file; list the factory's plug-ins; create one instance.
2. Activate at 48 kHz, 512 frames; process 1000 blocks. For a synth: send note events, check the output is not silent and not clipping. For an effect: feed a known sine and check the result.
3. List the parameters; set several by event; check the sound changes. Do 10,000 parameter changes in a burst while processing: no crash, no stall.
4. Save the plug-in's state, destroy the instance, create a new one, load the state: the sound is the same.
5. Read the latency and tail extensions; check the reported latency against a measured impulse delay.
6. Show the plug-in's own screen (a) as a floating window, (b) embedded as a child window of a window we own, with resize and a change of display scale (IR-137: floating first, embedded second).
7. Implement the host's thread-pool extension and make a plug-in that asks for it use it (IR-138). Optional: record as "not tried" if it does not fit in the day.
8. Run the plug-in in a real audio callback on the Yoga over ASIO (DB2, 48 kHz, 512) for 60 minutes with a parameter sweep every second: no dropout, no memory growth.
9. Load and unload the plug-in 200 times: no leak, no hang.
10. Record how much of our own thin layer was needed on top of clack (clack says breaking changes can still happen). Count lines and the extensions we had to write.

**Log:** each item pass/fail/partial with the exact error text; per-block processing time (mean, p99, max) for the one instance on the Yoga; memory at start, after 60 min, after the 200 reloads; window handle and size reports for item 6; versions and hashes of clack, clap-sys, the plug-in and the compiler.

**Pass/fail (proposed):**

| Result | Meaning for the Kit |
|---|---|
| Items 1 to 5, 8, 9 pass, item 6 passes at least as a floating window | **Pass.** The Kit's contract is CLAP-compatible, using clack or a thin layer of ours over `clap-sys`. |
| Items 1 to 5 pass but 6 only floating, or 7 not done | **Pass with a note.** Module screens start as floating windows (as the roadmap's refinement already says). |
| Any of 1 to 5, 8 or 9 fails and the cause is clack | Retry once on `clap-sys` alone. If that also fails, the Kit defines its own small C interface modelled on CLAP and gives up direct plug-in compatibility. |
| Any of 1 to 5, 8 or 9 fails and the cause is the plug-in | Retry with a second CLAP plug-in before deciding. One bad plug-in is not a verdict. |

**Size:** 1.5 to 2 days of Dev work on the mini PC, plus about 1.5 hours on the Yoga (the 60 minute run is the bulk). **Unattended:** items 1 to 5, 8, 9, 10 yes. Item 6 needs someone to look at the screen (or a screenshot taken from inside the program); do it in the user-present window (section 7, Y3) if it can't be captured automatically.

### E2: the engine behind a message boundary, and the delay it adds

| | |
|---|---|
| **Question** | Can "one state changed only by commands, parts talk by messages" (backbone decision 4) be had without added delay or a heavier audio callback? |
| **Stage that depends on it** | 1 (its gate is "no added delay; same processor load"). Also 11 (the same boundary becomes a network link). **This is the first test to run.** |
| **Equipment** | Mini PC to build and debug. The Yoga for the real numbers, ASIO on the DB2 at 48 kHz / 512. A stand-in "engine": the audio callback runs a fixed workload shaped like Harvesta's (four stretched stem-deck streams plus mixing; reuse the M1 stretcher code once it exists, otherwise a fixed busy-loop sized to 1 ms). |
| **Cable fallback** | Not needed (the DB2 is already on the Yoga). If the DB2 is not available, use the Yoga's own audio device through WASAPI and say so; the timing result is the same kind. |

**Method.** One command thread sends commands to the engine thread in three ways, and everything else stays the same:

| Variant | What it is |
|---|---|
| A. Direct | The control thread sets a value the callback reads (the "today" baseline, like Harvesta 1). |
| B. In-process message queue | A fixed-size lock-free queue; commands carry a target time; the callback drains it once per block. |
| C. Across a process boundary | The same messages through shared memory or a local pipe to an engine in a second process. This is the stage 11 shape and the worst case. |

For each variant:
1. Send 100,000 commands at random times (and a second run of 1,000 per second for 10 minutes, the controller-like rate).
2. Stamp each command when sent, when received at the start of a block, and with the sample position at which it first takes effect (the stand-in engine writes a marker into the audio).
3. **Added delay** = (variant B or C effect time) minus (variant A effect time) for the same command, compared at p50, p99 and maximum.
4. **Cost** = callback time per block with and without the queue (mean, p99, max), and total memory.
5. Repeat while a second process loads one other core to about 70 % (the Yoga with a browser open is the realistic case).
6. Check time-stamped commands land on the exact sample they ask for (jitter should be zero within a block).

**Log:** per command the three stamps; per block the callback time; late callbacks; queue depth maximum; any dropped command.

**Pass/fail (proposed):**

| Check | Pass |
|---|---|
| B vs A, added delay | Not more than one callback period at the maximum, and p99 under half a period; but with time-stamped commands the effect lands on the exact sample (the real "no added delay" test) |
| B vs A, callback cost | p99 within 2 % of the period (0.2 ms at 512/48 kHz) worse than A |
| Dropped or reordered commands | Zero in all runs |
| C vs B | Reported only. If C's added delay at p99 is over one period, stage 11 plans for the engine to stay in-process on each laptop and only commands cross the network, which is already the stated design. |

Decision: pass on B means stage 1's gate is reachable and decision 4 stands as written. A fail on B means stage 1 gets a "bypass for audio-rate controls" design before it is promised.

**Size:** 1 to 1.5 days Dev, 1 hour on the Yoga. **Unattended:** yes, apart from starting it.

### E3: two laptops on a cable, delay and drift

| | |
|---|---|
| **Question** | Is Combine Link realistic, and what delay and drift budget does it get? |
| **Stage that depends on it** | 11 (its gate is "inside the budget from E3, on a wired switch"). Roadmap says it is a before-stage-1 check because v3's backbone pieces should be proven early; stages 1 and 2's clock gate also borrows its alignment test (IR-089). |
| **Equipment** | The Yoga and a second laptop (the X1 Carbon, kept as backup; "yep use the carbon"). A wired connection between them. Ableton Link (GPL 2 or later, fine for private tests) or our own small clock-sync, or both. For the audible part: a stereo recorder (see below). |
| **Cable inventory (step 0)** | Nobody can see the cables from here. Before anything, ask the user one question: "Is there an Ethernet cable (or a USB-Ethernet adapter, or a switch) that is already in the house and can join the Yoga and the Carbon, and do both laptops have an Ethernet port or such an adapter?" If the answer is no: **E3 audible part is blocked; E3 network part runs on the home network and is labelled Wi-Fi/home-network, not wired.** |

**The test is two parts, because the second needs more equipment than the first.**

**E3a. Network and clock only (no audio hardware).**
1. Both laptops run the test program. One is host, one is peer. Over the link they exchange timestamped ping-pong messages (clock offset and round trip), 10 per second for 60 minutes, then a 10 minute run under traffic load.
2. Log round trip (mean, p50, p99, max), offset estimate over time, and the clock drift in parts per million (slope of offset over the hour).
3. Repeat with Ableton Link's clock on both (the library's own start/stop and beat time), logging the beat phase difference between the two peers.
4. Repeat with Wi-Fi in place of the cable to show the difference. Label it clearly.

**E3b. Audible alignment (the real test, IR-089 and IR-176).** Both laptops play a click on the shared beat once a second for 1000 clicks (about 17 minutes), then again for a 60 minute run. Both outputs are captured on one recorder, so one clock times both. Offset between the two clicks gives alignment, per click. Then change the output buffer on one laptop (for example 512 to 256) while running and check alignment still holds (Ableton's own test).

| Recorder option | Needs |
|---|---|
| Best: stereo line-level recording (left = laptop 1, right = laptop 2) | Two cables from the laptops' outputs to one stereo input (for example the DB2's inputs and the Yoga recording the DB2's USB return). If there is not a pair that fits, blocked. |
| **No-cable fallback:** acoustic | Both laptops play out loud; one microphone (the Yoga's own) the same distance from each laptop's speaker, recording. About 0.3 ms uncertainty per 10 cm of unequal distance; keep the speakers 1 cm from equal using a ruler. Gives a rougher result (about plus or minus 1 ms) and is labelled so. |

**Log (both parts):** per sample the two stamps; per hour the clock drift in ppm; the laptop states (section 3); the network device names, link speed, and whether energy-saving Ethernet and power saving on the adapter are on (read only, not changed).

**Pass/fail (proposed):**

| Check | Pass |
|---|---|
| Alignment of the audible clicks | Within 3 ms at the maximum over 1000 clicks, and still within 3 ms after an output buffer change (Ableton's own test tolerance, IR-089). Target: p99 under 1 ms. |
| Drift | Reported in ppm; stage 11 needs a drift correction rule anyway. A drift over 100 ppm (about 6 ms a minute) means the correction loop in stage 11 is a must; under it, a slow correction is enough. |
| Round trip, wired | Reported; no pass number. Published wired UDP jitter is tiny; a p99 over 5 ms would be a finding. |
| Wired vs Wi-Fi | Reported. Project rule: all live audio uses a wired network, so a good Wi-Fi result is a bonus and a bad one changes nothing. |

**Size:** 1.5 to 2 days Dev, about 2 hours of two-laptop time (the 60 minute run twice, plus short runs). **Unattended:** yes once both laptops are on, awake and reachable. The Carbon did not answer on SSH on 13 Nov: someone must wake it and check the connection first. A sleeping Carbon cannot be woken from here.

### M1: three time-stretch engines, delay and processor cost

| | |
|---|---|
| **Question** | How much delay and how much processor does each engine cost, at the speeds a DJ uses, and what is the real stem-mute delay? Which engine should be the default for decks and stems? |
| **Stage that depends on it** | 5 (blocks, the processor budget; the M3 result says the stretcher cost decides how many stem decks fit), also 3 (Trellis stem mutes, because mute-to-sound delay is the problem IR-153 describes) and 6 (the sampler plays a region of a track in time and in key). |
| **Equipment** | A small program, built on the mini PC, run on the Yoga. No audio device needed for the cost runs (a timed loop in 512-frame blocks); no cable. Engines: **Signalsmith Stretch** (MIT, header-only C++; the engine in Harvesta 1 today), **Bungee Basic** (MPL-2.0, C++20, built with its own dependencies), **Rubber Band R3** (GPL 2 or later; real-time, "finer" engine, `set_max_process_size(512)`). Sources already in v2-measure; confirm and record versions (step 0). |
| **Cable fallback** | Not needed. |

**Settings.** Speeds: -30, -10, +10, +30 % (speed 0.70, 0.90, 1.10, 1.30), key lock on (pitch held). Sample rate 48 kHz, block 512 frames, stereo. Test signal: a click track (impulses at known positions, for delay), a 440 Hz sine (for pitch accuracy), and two real-music stem sets from copies in the test folder (for cost, so the load is not artificial).

**Four measurements per engine per speed:**

1. **Delay, reported:** the engine's own latency value, converted to ms.
2. **Delay, measured:** feed impulses and find where the output impulse appears (cross-correlation). Report (a) the steady-state delay after warm-up, (b) the delay straight after a reset (a cue jump, the cue-on-kick case), (c) the delay after a speed change mid-stream (a tempo nudge).
3. **Stem-mute delay (IR-153).** Two architectures, same engine: **A** mix the stems first, then one stretcher (mute is heard after the stretcher's delay); **B** one stretcher per stem, mix after (mute is heard within the output block). Measure the time from "mute command applied" to the output level dropping under half, for A and B. Note FreeDJ reported 70 to 120 ms for A with Rubber Band R3 (output buffer included) and an unmeasured 186 ms estimate for Bungee. These are the numbers to confirm or correct.
4. **Processor cost:** the time inside each 512-frame call (mean, p99, p99.9, maximum) and the real-time factor (processing time over audio time), for 1, 4 and 8 stretchers in a row (a stem deck is four stretchers; four stem decks are 16), pinned to one core, on the Yoga. Compare to Signalsmith in Harvesta 1's callback: M3 measured about 0.26 ms per plain key-locked deck and about 1.1 ms per key-locked stem deck on this laptop.

Plus quality checks that can be scored by program: pitch error on the sine (cents), attack peak kept at a transient (Harvesta's cue-on-kick test: peak over 0.6 of input and onset within 2 ms), output level. **Listening:** the program also renders each engine at each speed to WAV files with hashed names, so the user can do a blind listening round later (stretch_ab style). The listening is optional and needs the user; it is not part of the pass/fail below.

**Log:** the table of all combinations, per run CSV, the engine build options (Rubber Band option flags, Signalsmith preset, Bungee version), memory per stretcher, and the machine state.

**Decision rules (proposed):**

| Question | Rule |
|---|---|
| Fit for decks | An engine is fit if its p99 cost for one stretcher is within 1.5 times Signalsmith's at every one of the four speeds, or its measured delay is more than 30 ms lower. Otherwise it is a "quality option", not the default. |
| Budget input | Cost per stretcher (p99, p99.9, max) at 512 frames goes straight into the stage 5 budget table for decks 5 to 8 and instruments, together with M3. The worst single block matters more than the mean (M3's lesson). |
| Stem mutes live (Trellis, stage 3) | Under about 30 ms from command to sound: use architecture A. 30 to 100 ms: use B for stems that Trellis mutes, or accept ramps and show the delay as "calibrated out". Over 100 ms for the best engine: stem mutes are scheduled ahead of time only, not played live. |
| Default engine | The cheapest engine that passes the fit rule and the quality checks. If the quality listening round has not happened, the default stays Signalsmith and the others are recorded as measured candidates. |

**Size:** 2 days Dev (the build of three engines is the slow part), about 3 hours on the Yoga for all combinations. **Unattended:** yes.

### M2: control-to-sound delay through the DB2

| | |
|---|---|
| **Question** | From a controller move (an X1 button) to the sound changing out of the DB2 on the Yoga at 48 kHz / 512, how long, with what spread? |
| **Stage that depends on it** | Sets the budget for everything live: stage 1's "no added delay" gate has no yardstick without it; stages 2 and 3 (Trellis timing, "timed to about one audio block plus one screen frame"); stage 11 (Link). |
| **Equipment** | The Yoga, the DB2 over ASIO (48 kHz, 512), one X1 MK1, Harvesta closed. A test program that opens the DB2's ASIO device for output and for its USB return inputs (the DB2 sends its own mix back over USB inputs 1 and 2, as the 13 Nov plan noted). The program plays a click, listens on the return, and reads the X1 directly. |
| **Cable fallback** | None needed on the main route: the DB2's own USB return is the loop. **Blocked** if the DB2's USB return does not carry the signal that was played (to be checked in step 1 below; may need the DB2's fader positions set by hand, once). Fallbacks if blocked: (a) the Yoga's microphone hearing the DB2's headphone or speaker output (acoustic, plus or minus 1 to 2 ms, labelled as such); (b) the software-only parts of the chain, reported separately. Re-patching the DB2 is not an option without the user's say-so. |

**Method, in three steps. Step 1 and 2 run without the user; step 3 needs the user's hands.**

1. **M2a, loop check (no hands).** Play one click per second on the DB2's channel input over USB, with the DB2 set so that signal reaches the master and the USB return. (Needs the user to set the DB2's faders once, or Dev to confirm from a previous session; ask, not assumed.) Record the return. If the click comes back, the loop exists.
2. **M2b, round trip, no controller (no hands).** 1000 clicks at 512, then at 256 and 128 frames if the driver allows (a buffer change in the driver's own panel is a setting of the DB2, so it needs the user's OK: ask once, restore afterwards). Measure the output-to-return delay per click, with mean, median, p99 and maximum. The result is the DB2 chain's round trip, which includes both the output and the return buffer. Check it against the anchor figures in section 3.
3. **M2c, controller to sound (the user's hands, about 15 minutes).** The user presses an X1 button once a second when a prompt shows, 200 presses (a few minutes of tapping; 1000 by hand is not realistic, so n is 200 and reported as such). At each press the test program stamps the press (QPC at arrival of the controller report), plays a click at the next block, and records the return. Delay per press is the stamp to the click in the return. Also log how far into a block the press landed, because the delay changes with that (an event just after a block start waits almost a whole block longer).

**What this does not capture, and how it is reported.** There is no pulse generator, so the "hardware pulse" of the NIME 2016 method (IR-176) is replaced by the X1's own report timestamp. That excludes the X1's USB transit (about 1 to 8 ms, unmeasured here). The result is labelled "arrival at the program to sound in the return" and the missing piece is listed. The DB2 return also adds its own input delay; a one-way estimate is the round trip from step 2 minus one buffer, and is labelled an estimate.

**Log:** per trial the stamps and the delay; block position of the press; ASIO buffer and driver name and the ASIO driver's own reported input and output latency; DB2 settings (what the user set); the machine state.

**Pass/fail:** none; this is a measurement that sets budgets. **Decision rule:** the p99 and maximum of M2c, with the buffer arithmetic (one buffer is 10.67 ms at 512), become the "live budget" in the stage 1 and 2 gates (for example "added delay not above X ms of p99 of the baseline"). If the p99 is over 2 buffers, stage 3's Trellis and the stage 5 block graph must plan to ask the user for a smaller buffer on the Yoga (an advice, not a change here).

**Size:** 1 day Dev for the program, about 1.5 hours on the Yoga (20 minutes unattended for M2a/b, 15 minutes with the user). **Unattended:** M2a and M2b yes; M2c no.

### M5: what the DB2 sends as MIDI

| | |
|---|---|
| **Question** | Which of the DB2's controls (each EQ, fader, knob, button) send MIDI, and in what form? |
| **Stage that depends on it** | 3. If its EQ and faders send MIDI, Trellis can record those moves from the DB2 itself; if not, Trellis records only moves made in Harvesta (X1, screen). |
| **Equipment** | The Yoga with the DB2 on USB, **the user** at the DB2, a small MIDI-input logging program of our own (no new software installed on the laptop). Harvesta closed (it may hold the MIDI port). |
| **Cable fallback** | Not needed. |

**Method.** The program lists the MIDI ports and then asks the user, one control at a time, to move that control end to end and back slowly, then quickly. It records every raw message. The control list is prepared beforehand from the DB2's manual and Harvesta's existing DB2 mapping notes; the program shows the name, waits for MIDI traffic, and moves on when the user says next. About 20 to 30 minutes.

**Log, per control:** whether any message arrived; message type; channel; controller or note number; the lowest and highest value seen; the number of distinct values (resolution); whether the high-resolution pair (two controllers for 14 bits) is used; messages per second while moving; whether the control sends on release only (buttons); and any message that arrives on its own (clock, active sensing). Raw log kept in full.

**Decision rule:** each control is placed in one box: **sends MIDI (7 bit)**, **sends MIDI (14 bit)**, **sends nothing** (analog only), **buttons only**. Then: if channel EQs, channel faders and crossfader are all in the first two boxes, Trellis records them from the DB2 (stage 3 gets the DB2 as a recording source). If the EQs are "sends nothing", Trellis's first wave stays at the five confirmed elements (filter, effect amount, effect on/off, effect settings, stem mutes) and DB2 EQ capture is dropped from the plan. A mixed result gives a per-control list.

**Size:** half a day Dev, 30 minutes of the user's time. **Unattended:** no. Needs the user's hands and the DB2 powered and connected. Group it with M2c (the same sitting).

### M6: scripting cost, Luau and Lua 5.4

| | |
|---|---|
| **Question** | Is Luau through `mlua` fast, small, safe and buildable enough on the Yoga to be the one scripting language, and would Lua 5.4 be a safe fall back? |
| **Stage that depends on it** | No stage is named in the roadmap (scripting is V2-087, scripts on the command list, built on stage 1's command list; script bindings arrive with V2-092 in stage 5). The test confirms the language before it is built in, so it must be done before stage 1 freezes the command list's shape. |
| **Equipment** | A Rust test program, `mlua` with the `luau` feature, then again with `lua54` (the same Rust code behind a Cargo feature). Build on the mini PC; run on the Yoga. The build itself is a result: Luau needs a C++ build step on Windows. |
| **Cable fallback** | Not needed. |

**Measures (from the scripting report, section 4.7; each as min, median, p99, max):**

1. **Build:** time to build from clean on the mini PC and on the Yoga's toolchain if it has one; MSVC version; any failure. (The build is the report's biggest named risk.)
2. **Start-up:** time to create a state, turn on the sandbox, compile and run a 50-line mapping script, for 1, 10 and 50 scripts.
3. **Call cost:** Rust to script (2 integer arguments, 1 million calls); script to Rust (one command send).
4. **Controller load:** 1000 events per second for 10 minutes, 8 scripts, each handler doing one state read and one command send. Log CPU percent of one core and dropped or late events.
5. **Memory:** resident memory per state after load and after 10 minutes (growth check); the state's own used-memory figure.
6. **Worst pause:** the longest handler; the longest garbage-collection step under an allocation-heavy script; an infinite loop, and the time the interrupt takes to stop it (Luau interrupt; on Lua 5.4, an instruction-count hook).
7. **Sandbox probes:** script attempts for `io`, `os.execute`, `require`, loading precompiled bytecode, writing globals, the `getfenv`/`setfenv` tricks, reading files. All must fail. Lua 5.4 has no built-in sandbox, so the sandbox is built by hand and the probes show how much is missing.
8. **Panic check:** a Rust panic inside a callback. With `panic = "abort"` in the release profile this ends the process (the report's own reasoning); verify and record the profile setting that is needed.

**Decision rules (proposed):**

| Check | Pass |
|---|---|
| Build | Clean build works with our real toolchain, in CI-acceptable time (under 10 minutes, proposed) |
| Handler under 1000 events/s | p99 under 0.2 ms, max under 2 ms, and total under 2 % of one core |
| Start-up | Under 5 ms per script at p99 |
| Memory | Under 2 MB per state resident; no growth in 10 minutes |
| Runaway script | Stopped within 10 ms of the interrupt budget |
| Sandbox | All probes fail on Luau |
| Panic | Does not take down the audio engine |

If Luau passes: keep Luau. If Luau fails a hard check (build, or the sandbox) and Lua 5.4 passes with the hand-built sandbox: switch to Lua 5.4 (the report says the Rust API is the same, a Cargo feature). If both fail the speed or cost checks: the scripts stay off the audio thread and the language question is reopened. This test also replaces the "estimate" sizes in the report with measured ones.

**Size:** 1 day Dev for Luau (the report calls it a one-day proof of concept), half a day more for the Lua 5.4 repeat, about 1.5 hours on the Yoga (the 10 minute controller-load run twice and the rest). **Unattended:** yes.

## 5. Summary table

| Test | Stage that needs it | Equipment | Dev work | Laptop time | Unattended | Blocked by hardware? |
|---|---|---|---|---|---|---|
| E2 message boundary | 1 (gate), 11 | Mini PC, Yoga + DB2 | 1 to 1.5 d | 1 h | Yes | No |
| M6 Luau / Lua 5.4 | before the command list freezes (V2-087); 5 | Mini PC, Yoga | 1.5 d | 1.5 h | Yes | No |
| M1 time-stretch engines | 3, 5, 6 | Mini PC, Yoga | 2 d | 3 h | Yes | No |
| E1 CLAP from Rust | 5 (6) | Mini PC, Yoga + DB2 | 1.5 to 2 d | 1.5 h | Mostly (screen check by eye) | No |
| M2 control-to-sound | 1, 2, 3, 11 | Yoga, DB2, X1 | 1 d | 1.5 h (15 min with user) | M2a, M2b yes; M2c no | Possibly: depends on the DB2's USB return carrying the loop |
| M5 DB2 MIDI | 3 | Yoga, DB2 | 0.5 d | 0.5 h with user | No | No |
| E3 two laptops | 11 (and the clock gate of 1 and 2) | Yoga, Carbon, cable | 1.5 to 2 d | 2 to 3 h | Yes once reachable | **Yes** if no cable or adapter fits; fallback is home network (labelled) and acoustic recording |

Total Dev work about 9 to 11 working days if done one after another by one person. Total laptop time about 11 to 13 hours, of which about 1 hour needs the user.

## 6. Order and why

| Order | Test | Reason |
|---|---|---|
| 0 | Step 0: housekeeping | Decide what to keep from the stopped run; write SOURCES.txt; ask the user the cable question for E3 and the DB2 question for M2. |
| 1 | **E2** | It decides the shape of stage 1, the first stage. Cheap to build. |
| 2 | **E1** | Decides the Kit contract; the longest-lead item for stage 5 and can be done on the mini PC without the Yoga. |
| 3 | **M6** | Language must be settled before the command list is frozen; also quick. |
| 4 | **M1** | Feeds the stage 5 budget with the M3 result; needs the three-engine build, so it comes after the quick ones. |
| 5 | **M2 and M5** (one sitting) | One session with the user at the DB2. |
| 6 | **E3** | Last: it needs the most equipment, and the only item that can be blocked; nothing before it depends on it. |

Where the dependency allows, build and debug on the mini PC while the Yoga is busy with v1, so Yoga time is only run time.

## 7. Laptop windows

A "window" is a stretch of time when the Yoga (or Carbon) is free of v1 work. Windows are agreed with Packaging each time (start time told first, as on 13 Nov). Stop at once if v1 needs the laptop.

| Window | When it can run | What runs | Time | Who must be there |
|---|---|---|---|---|
| W0, no laptop | While v1 tests need the Yoga, or any time | Step 0, building and debugging on the mini PC: E2, E1, M6, M1 builds and offline checks (no timing numbers that count) | 4 to 6 days of Dev time | Nobody |
| Y1, Yoga unattended block | After a v1 round is closed and Harvesta is shut. An evening or night works best | M6, then M1, then E2, run one after another by a runner script that checks for other processes first. Keep-awake by the test runner itself, and stopped on the last step | About 5.5 h in total (M6 1.5, M1 3, E2 1) | Nobody, but Reqs told first |
| Y2, Yoga unattended block | Same condition | E1's Yoga part (60 minute soak, 200 reloads, ASIO run), then E1's report | About 1.5 h | Nobody (the screen check for E1 item 6 in Y3) |
| Y3, Yoga with the user | A moment the user has chosen, DB2 and X1 plugged in | M2a and M2b (unattended, 20 min), then M5 (30 min, user's hands), then M2c (15 min, user's hands); also the E1 item 6 screen look | About 1.5 h | **The user**, the last 45 minutes |
| Y4, two laptops | When the Carbon is awake and reachable, a cable or the labelled fallback agreed | E3a (60 min), E3b (17 min and 60 min), plus the buffer-change check | 2 to 3 h | Someone to wake the Carbon and confirm the connection; unattended after |

Windows Y1 and Y2 can be merged if a full night is free. Y3 should not be bundled with a v1 hands-on round, because the user's time in a v1 round is already booked and the DB2 has to be left as set by the v1 tests (not re-patched). Never run two windows on the same laptop at once. Never run any window on a laptop that is in a v1 soak.

## 8. Results template

Every result comes back in this shape: one section per test, same headings, so Planning can compare and file them. Raw files stay in the test's own folder, named in the section. Use plain numbers with units; round to two decimals for ms.

```
### <Test id> <short title>   (run <date>, <time start>-<time end>)

Result in one line:  <pass / fail / partial / blocked> and the number that matters.
Decision it feeds:  <the decision rule, and which way it went>
Stage affected:  <number>

Run details
- Laptop / role:         <Yoga or Carbon or mini PC>   AC or battery: <>
- Audio:                 <driver, device, rate, buffer>  (or "none, timing loop")
- Other hardware:        <DB2, X1, cable type, switch>  or  "none"
- Program and version:   <folder, git hash or folder hash, build flags>
- Libraries and versions: <engine, crate, plug-in, with the source URL>
- Background load at start: <processes over 1 % CPU>
- Harvesta 1 state:      <not running; installed build untouched; rc number only read>
- Anything unusual:      <>

Numbers (one table; n, mean, median, p99, max, unit)
| What | n | mean | median | p99 | max | unit |
|---|---|---|---|---|---|---|

Pass/fail checks (the checks from the plan, one line each)
| Check | Threshold | Measured | Pass |
|---|---|---|---|

What was not measured, and why:  <missing hardware, skipped step, assumption>
Compared with anchors:  <the published figure, and whether we agree>
Surprises and risks found:  <>
What to do next:  <one or two lines>
Files:  <absolute paths to CSV, logs and summary>
Checks done after the run:  <scheduled tasks removed, no test process left, keep-awake stopped, Harvesta 1 settings unchanged, no music touched>
```

One-line summaries go to Packaging, full sections to the V2.0 REQ session (as on 13 Nov). The same template is used if a test is stopped part-way: the result line then says "stopped" and why.

## 9. Risks

| Risk | What it does | Handling |
|---|---|---|
| A v1 window comes up in the middle of a run | A test is cut off or a timing run is polluted | Stop at once; each test is restartable from the start; the runner checks for Harvesta and any other test before each step; times are recorded so a polluted run can be thrown away |
| Two things running at once (the 13 Nov incident) | Wrong numbers, and an aborted start of Harvesta 1 can leave `gpu_trying.txt`, which makes the next start choose Vulkan and crash on the Yoga | One process at a time; the runner refuses to start while any `harvesta_pro*` or test process exists; do not touch Harvesta's data folder; if the marker problem happens again, tell Reqs and do not delete anything but a marker the app itself would clear, and only as the previous run did |
| Yoga timing noise (thermal limits, power saving, Windows updates, antivirus scans) | Tails in p99 and max look worse than they are | AC power only; three runs; log CPU temperature and clock if readable without installing anything; compare runs; do not change power settings; note any Windows Update activity |
| Numbers measured on the mini PC mistaken for Yoga numbers | Wrong budget | Only Yoga runs count for budgets; every result states the machine |
| Test exe copied to the Yoga is mistaken for an install | Clutter | Only in C:\HvTest\v2-measure; list and remove on the last step if the user wants it gone; no installs, no registry, no scheduled task left after a run |
| E3 or M2 blocked by missing cable | Result late or rough | Step 0 asks once; labelled fallbacks; no purchase |
| Carbon does not answer (it did not on 13 Nov) | E3 cannot start | Someone wakes it; E3 moves to a later window; the Yoga-only parts of E3a are not meaningful without a peer |
| DB2 return does not carry the signal | M2 round trip impossible on the main route | Check first (M2a); then acoustic fallback, or report blocked. The DB2 is not re-patched |
| ASIO driver is shared by one program at a time | A test cannot open the DB2 if anything else holds it | Harvesta closed before each audio test; check the driver is free |
| Buffer-size change is a driver setting | Needs the user's OK | Ask once at the start of Y3, restore afterwards, say so in the result |
| By-hand tests (M2c, M5) give small samples | Lower confidence than the 1000-trial method | n stated in the result; the loop-only M2b has 1000; flagged as such |
| Hardware pulse is missing for M2c and E3b | Method differs from IR-176 | Documented as an approximation with the missing piece listed in each result |
| Build problems: Luau and Bungee (C++), Rubber Band (GPL), clack (breaking changes) | Days lost | W0 builds first; the build outcome is itself a result; fall back to the alternatives stated in each test |
| Licence mistakes | GPL code (Rubber Band, Surge XT, Link) leaking into the public repo or a release | Folder rule; release.ps1 never touched; each result lists licences used; the Mixxx GPL 2 only note in TECH-STRATEGY section 8 is not touched by these tests |
| Wrong thresholds | A pass or fail that means nothing | All thresholds marked "proposed" are confirmed by the user or Planning before the run; the raw numbers are always kept so the rule can be re-applied |
| Partial results from the stopped run reused without checking | False confidence | Step 0: rerun from the beginning unless a partial result's method and versions are recorded and match this plan |
| Keep-awake left on or a sleeping laptop | Missed run, battery, or a laptop that cannot be woken remotely | Test runner holds the awake request only while it runs; the last step of a night stops it; confirm in the result's "checks done" |

## 10. Step 0: housekeeping before the first run

1. Read-only inventory of v2-measure: list what is in each folder; for each downloaded engine, find the version or commit and licence from its own files and write `SOURCES.txt`. If a version cannot be found, redownload from the official source (asked first).
2. Decide per folder: keep (method matches this plan) or start again. Do not delete without the user's say-so; move aside by renaming only inside v2-measure (it is test data, not music and not Harvesta data).
3. Ask the user two questions, once: the cable question for E3, and whether the DB2's USB return can carry a loop (and whether a buffer change in the DB2's driver panel is OK for M2b).
4. Confirm with Reqs the start time of the first Yoga window and that no v1 window is booked in it.
5. Prepare the runner script: checks for Harvesta and other test processes, runs one test, writes machine state and the "checks done" lines, always cleans up.
