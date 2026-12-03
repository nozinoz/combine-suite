# Test coverage map: Harvesta 1.0 to 1.3

Written 2026-11-16 (read-only survey). Inputs: BACKLOG.md as of 07cdb50e, app code on origin/main 8bfb97f6 (16 Nov,
the newest code; the local v0.5 working tree is older), tools/*.ps1, the handoff sheets (user-checks-v1.md,
rc60-recheck.md, cold-rig-test.md, yoga-v2-measurements.md) and the Yoga chain logs in C:\HvCapture
(yoga-logs-overnight1115\TABLE.md, yoga-logs-chain2\summary.txt). Nothing was run. "Unverified" means I could not see the test or its result.

## What exists today

| Machinery | What it does | Where |
|---|---|---|
| Unit tests | 895 `#[test]` attributes in 87 files on origin/main, 63 of them `#[ignore]` (they need real audio, captures or hardware). Largest: audio.rs 49, collection.rs 40, x1.rs 33, track.rs 28, visual_tests.rs 26, engine/fx/stemdeck 24 each, looprec.rs 23, djmode.rs 23, transport.rs 22, keylock_tests.rs 22 | app/src |
| Test runs | `--soak <min>` (soak.rs: unattended set, nothing saved), `--screenshot <file>` with `--layout/--deck-size/--decks/--prefs/--external/--no-mixer/--four-decks/--recorder-panel/--loop-recorder-panel`; `--load`, `--stemdeck`, `--fx`, `--script` (testrun.rs: play, sync, master, clock, keylock, tempo, fx, stem, load, flavor, remix, preview, rec, looprec record/play/delete/source, stemslib, volume, cue, hotcue, loop, beatjump, snap, quant, log); `--dj-mode`, `--crash-test`, `--crash-after`, `--keylock-bench`, `--build-info`, `--gain-report`, `--analyze-all`; env HARVESTA_DATA_DIR, HARVESTA_PREGIG, HARVESTA_SOAK_STEMDECKS, HARVESTA_SOAK_LIVE_STEMS, HARVESTA_WITNESS | main.rs, testrun.rs, soak.rs |
| Health log | `script_state` lines: clock, decks, SYNC, per-deck RMS/peak, stems, remix cells, preview, recorder, Loop Recorder state/frames, aux meter; `soak_tick`, `soak_end`, `bench_verdict`, first_callback, device events, slow_frame/frame_gap | health.rs, frameprof.rs |
| Visual tests | headless render of the real App, 43 regions in reference/visual/regions.toml compared with Traktor 4.4.1 captures and with Harvesta's own golden crops. No Preferences region | visual_tests.rs |
| Measurement harnesses (ignored tests) | grid_verify (grid and Beat Sync on real audio), gridprobe (HV-012 vs Traktor NML), fx_fit (effects vs Traktor captures), dsp_bench (orig vs clean DSP), capture.rs (Traktor key-mapping for captures), rig_rehearsal (headless cold-rig guide timing), loadcost, keylock_bench | app/src |
| Laptop chain | laptop-run.ps1 starts runs in the user's session over SSH; overnight.ps1 and soak-unattended.ps1 chain them; each step checks the power plan against a baseline; results tabled per row (HV-099, 094, 086, 021, 020, 084, 098, 047, 053, 009, 052, 082, 081, 112, 113, 3-hour soak) | tools, C:\HvTest on the Yoga |
| Other tools | crash-pull.ps1 (crash reports every 10 min), release.ps1 (refuses builds without asio and stems), idle-check.ps1, keep-awake.ps1, usbtrace.ps1 (USB ETW), db2\db2-fwver.ps1, db2-portcycle.ps1, usb-desc.ps1, x1-capture\usb-record.ps1 + decode_x1.py, soak_report.py, segment_report.py | tools |

Not found: `setup-test.ps1` (named in user-checks-v1.md for HV-003) is not in tools/ (unverified elsewhere). There is no
X1/MIDI input replay into a running app, no scripted UI click or dialog action, no install or uninstall runner, no
display or sleep event injection, and no DB2 audio loopback analysis. M2 in yoga-v2-measurements.md (a loopback
recording through the DB2) was planned and never started.

## 1. Coverage table

Classes: **AUTO-NOW** (an existing test or scripted run covers it), **AUTOMATABLE** (existing hooks or a modest new tool
could cover it), **EAR / EYE / HANDS** (needs the user's judgment), **N/A** (a process rule, user task or history row). A
row's class is its weakest remaining acceptance point. Points that differ are listed as (n).
User minutes: **today** = what proving the human part takes with today's machinery; **tools** = after the new tools in
section 3 are built. 0 = automated. Rows that are already accepted or closed are 0 under the "no user re-tests" rule; their
class says how a regression would be caught.

Releases: everything is 1.0 except 1.0.1 (HV-119, 120, 121, 125), 1.1 (HV-108, 111, 115 "1.1 or 1.2"), 1.2 (HV-123),
1.3 (HV-124) and 1.x without a number (HV-091, HV-100). Left out: HV-036 (parked, out of v1), HV-039 (cancelled), HV-090 (v2).

| HV | Short title | Rel | Status | Class | Test or tool (existing; new) | Min today / tools |
|---|---|---|---|---|---|---|
| 001 | Update checker and auto-update | 1.0 | accepted | AUTO-NOW | update.rs (9) against a local fake release; the real path needs the install runner | 0 / 0 |
| 002 | Branded install wizard | 1.0 | accepted | AUTO-NOW | install.rs (18); wizard look seen once by the user | 0 / 0 |
| 003 | Setup System check | 1.0 | built | AUTOMATABLE | No test of the page (setup-test.ps1 not found); new: screenshot of Setup's System check through `--setup` or the install runner | 1 / 0 |
| 004 | Installs in Program Files | 1.0 | accepted | AUTO-NOW | install.rs; install runner for the real path | 0 / 0 |
| 005 | Updates without a Windows prompt | 1.0 | accepted | AUTOMATABLE | Only the user saw it (5 Nov). New: install runner updates a Setup-installed copy and watches for consent.exe | 0 / 0 |
| 006 | Builds on GitHub, source private | 1.0 | accepted | AUTOMATABLE | release.ps1 dry run; new: gh API check of the releases and the repo's visibility | 0 / 0 |
| 007 | Ship v0.3 | 1.0 | accepted | N/A | History | 0 / 0 |
| 008 | 2 x X1 MK1 as in Traktor | 1.0 | built | HANDS | x1.rs (33, incl. bits against a capture, encoder, loop push, takeover, recovery); X1s plugged in during the soaks. New: X1 HID replay. The feel of a real mix stays human | 3 / 2 |
| 009 | Window size and place kept | 1.0 | built | AUTO-NOW | Yoga chain step: PASS on rc.54; winstate.rs (9) | 0 / 0 |
| 010 | Generic MIDI input | 1.0 | built | AUTOMATABLE | midi.rs (10), ui_controller.rs (18); no real controller tried. New: MIDI replay; a real unit only when the Mixtrack arrives (HV-083) | 0 / 0 |
| 011 | Faster start with the DB2 | 1.0 | built | AUTO-NOW | Health log open and first-callback times in every chain step (ASIO opened in about 130 ms) | 0 / 0 |
| 012 | Odd-grid ear check | 1.0 | accepted | EAR (done) | Accepted on rc.60; regression: gridprobe, grid_verify (ignored, real files) | 0 / 0 |
| 013 | Performance ready | 1.0 | built | AUTO-NOW + decision | (a) `--soak 180` + soak_report.py (rc.42 PASS; the 4-Stem-Deck soak FAILS, see 086); (b) Traktor side-by-side never measured (AUTOMATABLE: laptop-run.ps1 can run Traktor); the user decides whether (b) is waived | 1 / 1 |
| 014 | Sign the Steinberg ASIO agreement | 1.0 | accepted | N/A | User task, done 5 Nov; About shows the ASIO credit | 0 / 0 |
| 015 | Decks Layout as in Traktor | 1.0 | built | AUTO-NOW | layouts.rs (9), visual regions for Essential, Extended, Advanced, Small 4, External 2/4, Parallel, Preparation. Micro and Full have no region (gap) | 0 / 0 |
| 016 | Mixer options as in Traktor | 1.0 | built | EAR | Look: mixer regions; settings tests. EQ type and crossfader curve by ear. New: A/B pack; DB2 loopback can measure the curves in Internal mode | 2 / 1 |
| 017 | Feature comparison trustworthy | 1.0 | built | AUTOMATABLE + decision | Code audit 7 and 9 Nov; `--screenshot --prefs <page>` exists; the user decides whether audit + visual tests suffice | 1 / 1 |
| 018 | Same loop size again un-loops | 1.0 | built | AUTO-NOW | transport.rs, x1.rs loop_push_twice_ends_the_loop | 0 / 0 |
| 019 | Smooth hi-res waveform | 1.0 | built | EYE | UI fps in soaks, frameprof; no smoothness metric, no Traktor frame-time comparison. Prep: side-by-side look pack (picture + 10 s recording) | 3 / 1 |
| 020 | Remix, Stem, Live Input decks; colour modes; Parallel sizes | 1.0 | built | AUTO-NOW | Chain HV-020 Remix PASS on rc.56; visual parallel2 regions. Live Input skipped by the user (DB2 loopback could prove it) | 0 / 0 |
| 021 | Fast track loads | 1.0 | built | AUTO-NOW | Chain load timings: PASS on rc.58 (275 ms average) | 0 / 0 |
| 022 | Setup removes old copies | 1.0 | accepted | AUTOMATABLE | install.rs; needs UAC, so only by hand today. New: install runner | 0 / 0 |
| 023 | Restart never loses the DB2 | 1.0 | built | AUTOMATABLE | Each chain step is a fresh start on the DB2 (about 17 a night) with first-callback checks. Not covered: 20 restarts incl. one through an update, the forced stuck state, Traktor to Harvesta. New: USB fault injector, install runner | 0 / 0 |
| 024 | Darker waveform background | 1.0 | built | AUTO-NOW | Golden crops in visual_tests | 0 / 0 |
| 025 | Tempo fader off widens deck | 1.0 | built | AUTO-NOW | Unit test on the widened layout | 0 / 0 |
| 026 | One copy at a time | 1.0 | built | AUTO-NOW | single.rs (5) | 0 / 0 |
| 027 | Uninstall while open | 1.0 | built | AUTOMATABLE | install.rs; hands-on skipped by the user. New: install runner | 0 / 0 |
| 028 | Install and restart says why not | 1.0 | built | AUTO-NOW | Unit tests on the swap messages | 0 / 0 |
| 029 | Layout with no mixer column | 1.0 | built | AUTO-NOW | Unit test; external2/external4 regions | 0 / 0 |
| 030 | Ship v0.3.1 | 1.0 | shipped | N/A | History | 0 / 0 |
| 031 | Recorded mix easy to find, as heard | 1.0 | accepted | AUTO-NOW | Scripted `rec start/stop` recipe (30 s, WAV scan, level against the rec meter); unverified that it is in the closing chain. Compares with the rec meter, not with the DB2's mix: DB2 loopback would | 0 / 0 |
| 032 | DB2 never stalls | 1.0 | accepted | AUTO-NOW | 3-hour soaks, usbtrace.ps1, witness | 0 / 0 |
| 033 | SYNC stays on | 1.0 | built | AUTO-NOW | Unit tests; soak loads with sync. Traktor side-by-side not done | 0 / 0 |
| 034 | Reopen leaks nothing | 1.0 | built | AUTO-NOW | One 200-reopen run (7e51037); soak memory and handle lines. Unverified that the 200-reopen run is repeatable or in the chain | 0 / 0 |
| 035 | DB2 firmware 1.2.0 | 1.0 | built | AUTO-NOW | tools\db2\db2-fwver.ps1, usb-desc.ps1 | 0 / 0 |
| 037 | Port cycle instead of a restart | 1.0 | built | AUTOMATABLE | Real stalls recovered on the Yoga; db2-portcycle.ps1 exists. (3) "every stall in a soak recovers" needs injected stalls: USB fault injector (with the user's OK, per the HV-037 rules) | 0 / 0 |
| 038 | Waits quietly while the DB2 is unplugged | 1.0 | built | AUTOMATABLE | Drill passed 6 Nov by hand; the wrong-rate check and first-callback timing are unit-tested. New: device disable/enable as a 2 s and 30 s pull (electrically not identical) | 0 / 0 |
| 040 | Waveform colours as Traktor's | 1.0 | built | EYE | "The user judges". The colour error metric against Traktor exists (HV-064 notes). Prep: three-passage side-by-side image | 3 / 1 |
| 041 | No stalls ever (governing) | 1.0 | accepted | AUTO-NOW | Soaks | 0 / 0 |
| 042 | First DB2 audio never silent | 1.0 | built | AUTO-NOW | Fake-clock unit tests; first_callback on every chain start | 0 / 0 |
| 043 | No standby while playing | 1.0 | built | AUTO-NOW | Soaks longer than the screen-off timeout; adding a `powercfg /requests` snapshot to the chain is trivial | 0 / 0 |
| 044 | DJ power plan applied and restored | 1.0 | built | AUTO-NOW | Plan diff 0 after every chain step; `--crash-after` restore | 0 / 0 |
| 045 | No cafe/bakery references | 1.0 | built | AUTO-NOW | datafolder.rs (15) migration; grep | 0 / 0 |
| 046 | One Devices page | 1.0 | built | EYE | Never checked with real devices. New: screenshot of the panel with devices attached; "Reset asks first" by scripted UI click. The X1 LED test still needs eyes | 1 / 1 |
| 047 | Known devices set up by themselves | 1.0 | built | HANDS | (1) chain PASS on rc.54 (fresh data folder); (3) serials unit-tested; (2) replug AUTOMATABLE (USB fault injector); swapping USB ports is physical | 2 / 1 |
| 048 | Mapping editor easier than Traktor's | 1.0 | built | EYE | x1.rs learn, clash, reset, per-serial, .tsi import tests; the picture against the real X1 needs eyes; two open questions (SHIFT+SYNC, Swap Sides) may be answerable from the Traktor manual or decompile (unverified) | 2 / 1 |
| 049 | Pre-gig check | 1.0 | built | AUTO-NOW | HARVESTA_PREGIG=1 on every chain step; pregig.rs (16) | 0 / 0 |
| 050 | Never changes the music library | 1.0 | built | AUTO-NOW | Tests that refuse music-folder destinations. Unverified: a before/after listing or hash of the Yoga's Music folder per chain run (one exists for the Carbon copy) | 0 / 0 |
| 051 | NML import with cues, grid, key, gain | 1.0 | built | AUTOMATABLE | collection.rs (40) on samples. The acceptance (20 tracks from the live collection.nml) needs a diff script against the user's NML | 0 / 0 |
| 052 | Crash never loses collection or history | 1.0 | closed | AUTO-NOW | `--crash-after` chain step PASS | 0 / 0 |
| 053 | Preview to the DB2 cue | 1.0 | closed | AUTO-NOW | Chain PASS on rc.56 (preview moving, main meter 0). The headphone audio itself is not captured | 0 / 0 |
| 054 | Browser actions mappable | 1.0 | built | AUTO-NOW | Command-list tests | 0 / 0 |
| 055 | iTunes import | 1.0 | built | AUTO-NOW | Sample XML test | 0 / 0 |
| 056 | Key highlight uses locked key | 1.0 | built | AUTO-NOW | Unit test | 0 / 0 |
| 057 | Browser font | 1.0 | built | AUTO-NOW | Persistence test | 0 / 0 |
| 058 | Pak, .trak, stem icons, LINK | 1.0 | built | AUTO-NOW | Synthetic Pak round trip; no real Pak exists | 0 / 0 |
| 059 | Effects as Traktor's | 1.0 | built | EAR | (1) defaults from the decompile; (2) fx_fit (7 tests, 5 ignored) needs Traktor captures, skipped by the user; (3) unit tests; (4) by ear, today with live Preferences A/B toggles next to Traktor. Prep: A/B pack rendered offline | 15 / 3 |
| 060 | Driver latency and control panel | 1.0 | built | AUTO-NOW | Latency in the health log of every chain step; the panel checked by the user 9 Nov | 0 / 0 |
| 061 | First start offers Traktor import | 1.0 | built | AUTOMATABLE | Finding the folder is tested; the dialog flow on a fresh install never seen. New: HARVESTA_DATA_DIR empty + scripted dialog accept + screenshot | 1 / 0 |
| 062 | .tsi generic MIDI import | 1.0 | built | AUTO-NOW | Import tests, all 60 IDs of the user's files resolve; a real generic-MIDI export from Traktor is untested | 0 / 0 |
| 063 | ASIO instance discipline | 1.0 | built | AUTO-NOW | Code audit; soaks | 0 / 0 |
| 064 | Pixel-for-pixel main screen | 1.0 | built | EYE | 43 visual regions and the colour error metric; Parallel Slim capture missing; the user's look check | 3 / 1 |
| 065 | X1 browse encoder direction | 1.0 | accepted | AUTO-NOW | x1.rs encoder tests, end-to-end list test | 0 / 0 |
| 066 | v2 chosen item by item | 1.0 | accepted | N/A | Process rule | 0 / 0 |
| 067 | Loops up to 64 beats | 1.0 | accepted | AUTO-NOW | x1.rs loop_encoder_reaches_64, transport tests | 0 / 0 |
| 068 | Load onto a playing deck | 1.0 | built | AUTO-NOW | Test; the X1 load path through HID replay later | 0 / 0 |
| 069 | Grid panel controls | 1.0 | accepted | AUTO-NOW | Tests | 0 / 0 |
| 070 | Crisp dynamic waveforms | 1.0 | built | EYE | (5) pixel diff exists (still differs); (6) the user's eye, with the look pack | 1 / 1 |
| 071 | New recording listed at once | 1.0 | built | AUTO-NOW | Rendered test | 0 / 0 |
| 072 | db2_present event | 1.0 | built | AUTO-NOW | Test for the event; no recorded test of the summary line (gap) | 0 / 0 |
| 073 | Track-end warning only while playing | 1.0 | built | AUTO-NOW | Two unit tests | 0 / 0 |
| 074 | Demo Groove names | 1.0 | built | AUTO-NOW | Unit test | 0 / 0 |
| 075 | External rec GAIN +24 dB, dBFS meter | 1.0 | built | AUTO-NOW | Unit tests (unverified which); DB2 loopback could check the meter against a known level | 0 / 0 |
| 076 | Deck sections in Traktor 4 look | 1.0 | built | AUTO-NOW | Deck-section regions; the user said "all seems good" 12 Nov | 0 / 0 |
| 077 | Waveform engine refined with the user | 1.0 | built | EYE | Sign-off of the same look pack as 070 | 0 / 0 |
| 078 | Preferences as Traktor 4's | 1.0 | built | EYE | `--prefs <page>` screenshots; no Preferences region in regions.toml. New: pixel diff of each page against the 4.4.1 captures (reference/visual/hv078); then a contact sheet for the user | 3 / 1 |
| 079 | Loop Recorder in External | 1.0 | in progress | EAR | looprec.rs (23) incl. Ext latency, DEL, LIST load, a simulated Ext return and the gain dial; chain recipe checks only "Ready, 4 beats". Missed on 16 Nov: (11) overdub feedback through the DB2 and (12) about 2.5 dB low. New: DB2 loopback harness for (11) and (12); (10) the user's re-check stays | 6 / 2 |
| 080 | Offline crash reporter | 1.0 | built | AUTO-NOW | `--crash-test`, `--crash-after`, crash-pull.ps1 | 0 / 0 |
| 081 | Stems as in Traktor 4 | 1.0 | built (not passed) | EAR | Chain: real HT-Demucs pass started, did not finish (rc.56). "Sounds clean" by ear; the stem knob from an X1 via HID replay. 1.0 ships without the model (HV-121) | 2 / 1 |
| 082 | No iZotope trademark | 1.0 | built | AUTO-NOW | Chain strings scan PASS | 0 / 0 |
| 083 | Numark Mixtrack Pro FX | 1.0 | built, no hardware | HANDS | Nothing until the borrowed unit arrives; then a 1-hour soak on its sound card (AUTO-NOW) and MIDI record-and-replay for later releases | 5 / 5 |
| 084 | Stems everywhere | 1.0 | accepted | AUTO-NOW | Chain HV-084 PASS on rc.56 | 0 / 0 |
| 085 | Any rig, cold-rig test | 1.0 | built | HANDS | rig_rehearsal (headless guide timing), mini PC clean run, 1-hour soak. A person setting up in 15 minutes is the acceptance | 8 / 8 |
| 086 | Runs well on a simple laptop | 1.0 | in progress | AUTO-NOW | bench_verdict, chain 4-deck PASS, 3-hour 4-Stem-Deck soak FAIL (rc.54, rc.56) | 0 / 0 |
| 087 | Drag and drop from Explorer | 1.0 | built | AUTOMATABLE | Copy logic unit-tested; the OS drop never seen. New: drop injector (OLE DoDragDrop from a medium-integrity helper) + hash before and after | 1 / 0 |
| 088 | DJ power mode | 1.0 | built | AUTO-NOW | djmode.rs (23), `--dj-mode aggressive` and plan diff every step | 0 / 0 |
| 089 | SYNC on master hands to the clock | 1.0 | built | AUTO-NOW | Unit test; scripted Yoga run, zero phase difference | 0 / 0 |
| 091 | Pioneer gear, simple part | 1.x | moved to 1.x | HANDS (blocked) | (3) rekordbox XML: schema check AUTOMATABLE, rekordbox import only in a research window. (1)(2) need Pioneer hardware the user will not have | 0 / 0 |
| 092 | Vendor-code decision tree | 1.0 | built | EAR | dsp_bench (3 ignored); all four picks are "orig", so output is bit-identical. The mixer A/B listening; prep: A/B pack orig vs clean | 5 / 2 |
| 093 | Stale GPU marker | 1.0 | built | AUTO-NOW | 3 unit tests; a kill-before-first-frame step could join the chain | 0 / 0 |
| 094 | Key lock over worker threads | 1.0 | built | AUTO-NOW | Chain step (FAIL on rc.54: 1 late on, 32 off) | 0 / 0 |
| 095 | Surface error never crashes | 1.0 | built | AUTOMATABLE | Uncaptured-error handler unit-tested; (2) display unplug and sleep/resume never run. New: display/power event injector | 2 / 0 |
| 096 | Stem mutes never click | 1.0 | built | AUTO-NOW | Offline render step-threshold tests (stemdeck.rs 24) | 0 / 0 |
| 097 | Key lock cue never late | 1.0 | closed | AUTO-NOW | keylock_tests.rs, 1 ms tolerance | 0 / 0 |
| 098 | Stems on demand never fail silently | 1.0 | built (not passed) | AUTO-NOW | Chain "genstems x10": 10 requests, 0 finished on rc.56 | 0 / 0 |
| 099 | Cues and loops on the grid | 1.0 | built | AUTO-NOW | tools/test-scripts/hv099-grid-sets.txt, chain PASS | 0 / 0 |
| 100 | Code signing | 1.x | unsigned (decided) | N/A + AUTOMATABLE | Buying a certificate is the user's; (2) signtool verify in release.ps1; (3) needs SAC switched back on by the user | 2 / 2 |
| 101 | Key detection vs Traktor | 1.0 | built | AUTO-NOW | keydetect.rs, keyhybrid.rs, library bench against Traktor's keys | 0 / 0 |
| 102 | Tempo and drift detection | 1.0 | in progress | AUTO-NOW | Bench on 216 tracks against Traktor BPM; gridprobe | 0 / 0 |
| 103 | Key-lock engine bench-off | 1.0 | built | EAR | `--keylock-bench` in the chain (PASS rc.56); (2) blind A/B needs a prepared pack: one person cannot blind themselves with a live switch. Unverified whether the user still wants it after the ruling | 10 / 2 |
| 104 | AAC/M4A start offset | 1.0 | closed | AUTO-NOW | Click-track test (f3a68ca7) | 0 / 0 |
| 105 | True-peak limiters | 1.0 | built | AUTO-NOW | truepeak.rs (3); (3) "no audible change" could be a null render (golden audio) | 0 / 0 |
| 106 | Soft takeover for MIDI | 1.0 | built | AUTO-NOW | x1.rs Mixxx truth-table test, .tsi field tests | 0 / 0 |
| 107 | MIDI value modes | 1.0 | built | AUTO-NOW | Per-mode tests, 14-bit Pitch Bend; Mixtrack 14-bit waits for hardware | 0 / 0 |
| 108 | Vinyl mode | 1.1 | branch | HANDS + EYE | Branch tests (unverified count); skin 3 look, motor start/brake, tone arm by drag, NFC tap: the user. NFC reader availability unverified | 5 / 3 |
| 109 | Key lock fade at high speed | 1.0 | built | AUTO-NOW | 0.15x-4x sweep tests | 0 / 0 |
| 110 | Overdub decay law | 1.0 | built | AUTO-NOW | looprec.rs decay test at 0/10/50/100 % | 0 / 0 |
| 111 | Skins as files | 1.1 | branch | AUTO-NOW | Loader tests on v1.1-skins (756 tests); new: golden render per skin | 0 / 0 |
| 112 | Preparation list with stem progress | 1.0 | built | AUTO-NOW | hv112 automated check PASS on rc.60 | 0 / 0 |
| 113 | Stem Deck load as quick | 1.0 | built | AUTO-NOW | Chain load timings PASS on rc.58 | 0 / 0 |
| 114 | Saved Loop Recorder loops | 1.0 | accepted | AUTO-NOW | loop_store.rs (6), ui_loop_list.rs (2, incl. a UI-flow click test) | 0 / 0 |
| 115 | Adopt cdj3k-emu ideas | 1.1/1.2 | candidate | AUTOMATABLE | Each item is a bench-off; (1) ALC only with a network link | 0 / 0 |
| 116 | Test builds never update | 1.0 | built | AUTO-NOW | build_info tests; About line on a screenshot | 0 / 0 |
| 117 | release.ps1 refuses missing features | 1.0 | closed | AUTO-NOW | Dry run with dry-full.exe and dry-nostems.exe | 0 / 0 |
| 118 | No update while DJing | 1.0 | built | AUTO-NOW | Tests per condition | 0 / 0 |
| 119 | Rollback in Preferences | 1.0.1 | branch | AUTO-NOW | Forward/back test on v1.0.1-rollback; (2) "older build reads newer settings" needs the migration corpus | 0 / 0 |
| 120 | One release line, old releases removed | 1.0.1 | new | AUTOMATABLE + decision | Nothing yet; release.ps1 dry-run deletion list with a test; (4) the user's OK on each deletion list | 1 / 1 |
| 121 | Stems model as hash-checked download | 1.0.1 | branch | AUTO-NOW | Branch tests: good, corrupt, unchanged; (4) copied folder offline AUTOMATABLE | 0 / 0 |
| 122 | STEM button on every deck | 1.0 | built | AUTO-NOW | Tests (DEV "all tested"); no visual region for the button (gap) | 0 / 0 |
| 123 | Dynamic grid | 1.2 | new (1.2a on branch) | EAR | Drift-check tests on v1.2-dynamic-grid; (1)-(3) bench and a two-deck sync script AUTOMATABLE; (4) the user's ear on Comin' 2 Get You | 2 / 1 |
| 124 | Xone trimodal EQ | 1.3 | new | HANDS + EAR | (4) curves matched to the user's DB2: DB2 loopback harness measures; someone must set the DB2's knobs to the prompted positions; then the ear | 15 / 4 |
| 125 | Lenovo apps paused in DJ mode | 1.0.1 | new | AUTOMATABLE | Nothing yet; service and task snapshot before/after, `--crash-after` journal replay like HV-044 (the Yoga is a Lenovo) | 1 / 0 |

## 2. Summary

| Class | Rows |
|---|---|
| AUTO-NOW | 77 (includes rows covered but failing: HV-086, HV-094, HV-098) |
| AUTOMATABLE | 17 |
| HUMAN-EYE | 8 (019, 040, 046, 048, 064, 070, 077, 078) |
| HUMAN-EAR | 8 (012 done, 016, 059, 079, 081, 092, 103, 123) |
| HUMAN-HANDS | 7 (008, 047, 083, 085, 091, 108, 124) |
| N/A | 5 (007, 014, 030, 066, 100) |
| Total | 122 |

User minutes:

| Scope | Today | With the section 3 tools |
|---|---|---|
| Remaining 1.0 rows (not accepted or closed) | about 81 min | about 36 min |
| 1.0.1 to 1.3, plus 1.x (091, 100) | about 26 min | about 11 min |

Of the 1.0 36 minutes, 13 cannot shrink: HV-085 (8, a person timing a set-up) and HV-083 (5, waits for the Mixtrack).
The rest is mostly 1-2 minute looks and listens. Under the 1.0 rule ("pick a couple of items and close the rest"), most of
these rows can close on automation without the user. These minutes are what a real check of the human part costs.

## 3. Top 10 new automation tools, by user minutes saved

Minutes saved = today minus tools in the table, plus repeats where a check recurs on each rc or release.

| # | Tool | Covers | User min saved | Effort | Machine |
|---|---|---|---|---|---|
| 1 | **A/B listening pack builder**: offline renders through the engine (fx_fit's render path, dsp_pick orig/clean, both key-lock engines, EQ types and curves), paired with the Traktor captures that exist (C:\HvCapture\fxcap, unverified which), blind-labelled WAVs + a one-page answer sheet | 059, 092, 103, 016, 081, 123 | about 26 once | S | mini PC |
| 2 | **DB2 loopback harness**: a deck plays a known signal (tone, clicks, noise) through the DB2; Harvesta records the DB2's USB return on its Ext input; scripted Loop Recorder record, overdub with the source muted, play; the harness logs RMS per pass of the source and the loop at the return, and the round-trip delay. New script actions: `looprec overdub on/off`, `looprec gain`, return RMS in script_state | 079 (11)(12), 031, 075, 020 Live Input, 016 curves, 124 (4), M2 latency | about 4 per Loop Recorder re-check (3 sittings so far), 11 on HV-124 | M | Yoga + DB2 |
| 3 | **Look pack generator**: `--screenshot` of each layout, Preferences page and waveform passage next to the stored Traktor 4.4.1 capture, with the diff, as one contact sheet + a 10 s recording pair | 019, 040, 064, 070, 077, 078, 015 | about 8 once, about 3 per release | S | mini PC (+ Yoga for recordings) |
| 4 | **Install runner**: in a clean folder and a fresh profile, install, upgrade, update through the real updater, uninstall while open; checks Program Files, Settings > Apps, shortcuts, kept data, consent.exe. Elevation: the installer's `--elevated-install/--elevated-uninstall` from an elevated SSH or scheduled task (unverified that it works without a UAC answer; needs the user's OK as an elevation change) | 001-005, 022, 026-028, 003, 116, 118, 119 | about 5 per release | M | Yoga |
| 5 | **MIDI record-and-replay**: record the Mixtrack's MIDI once at its first sitting, replay into midi.rs in a test build with script timing | 083, 010, 107, 106, 062 | about 5 per release after the first | S | any (the Mixtrack once) |
| 6 | **Scripted UI actions** in testrun: `click`, `menu`, `dialog accept/cancel`, `prefs <item> <value>` through egui events (already used in ui_controller, wave and widgets tests) | 061, 046, 079/114 button flows, 015/016 live changes, 122 | about 3 per release, plus failed sittings avoided (the rc.60/rc.61 DEL-behind-UNDO trap was a UI flow) | M | mini PC headless, Yoga |
| 7 | **X1 HID record-and-replay**: record reports with x1-capture\usb-record.ps1, inject at x1.rs's decode layer in a test build | 008, 065, 067, 068, 081 stem knob, 048 learn | about 1 per check, 2-3 per release | M | record on the Yoga, replay anywhere |
| 8 | **Display and power event injector**: DisplaySwitch topology change, monitor off, sleep and resume by wake timer (sleep needs the user's OK), WM_QUERYENDSESSION | 095, 043, 080 session end, 044/088 restore | 2 per release | S | Yoga |
| 9 | **USB fault injector**: db2-portcycle.ps1 (exists), device disable/enable for a 2 s and 30 s absence, X1 restart-device; logs time to sound | 023, 037, 038, 042, 047 replug, 008 replug | about 2 per release | S | Yoga + DB2 + X1s (admin, under the HV-037 rules) |
| 10 | **Explorer drop injector**: a medium-integrity helper does an OLE drag of a copied song onto a deck, playlist and folder; hashes the source before and after | 087 | 1 per release | S | Yoga |

**Would the DB2 loopback harness have caught the 16 Nov findings?**
- **Overdub feedback: yes.** The feedback is physical: the loop leaves on Output Send or Master, passes through a DB2 channel
  and comes back on the same Ext return. looprec.rs tests only a simulated return, and its main and cue taps do not hear the
  loop's playback (the_main_and_cue_taps_never_hear_the_loops_own_playback passes). A harness that overdubs while the
  source is silent sees the loop's level rise pass after pass. This is the backlog's own (11) test ("overdubbing silence
  leaves the loop unchanged"), run on the real path. Condition: the DB2 channel that carries the loop must be up.
- **2.5 dB low: it would have measured it, but not explained it.** The_loop_plays_back_at_the_level_it_was_recorded_at_the_defaults
  passes, so the loss is after the app (DEV5: the DB2 channel, send or return gain). The harness compares source and loop at
  the return, which is the mix the user hears, so the gap would show. Telling app from mixer needs a second pass with the
  loop on the same DB2 channel as the source.
- **Limit:** the harness cannot move the DB2's faders, trims or EQ. It needs one fixed "harness position" for the DB2
  controls, written down and photographed. It runs only in a Reqs-scheduled Yoga window, with the user's patching left
  as it is.

## 4. Gaps: requirements nothing tests today

- **HV-079 (11)(12) on the real DB2 path:** only simulated in looprec.rs. script_state logs neither the loop's playback
  level nor the Ext return level, and testrun has no overdub or loop-gain action (unverified whether `looprec record`
  during playback overdubs).
- **HV-013 (b) and HV-019:** the Traktor side-by-side (CPU, frame time) was never measured, and there is no smoothness metric
  beyond UI fps.
- **Install and uninstall on a real machine** (002, 004, 005, 022, 027): unit tests only, because of UAC. Nothing proves
  "no Windows prompt" automatically.
- **HV-023:** 20 restarts including one through an update, the forced stuck state, and switching Traktor to Harvesta.
- **HV-038:** the 2 s and 30 s cable-pull drill is not repeatable (it was done once by hand).
- **HV-046:** the Devices page has never been checked with real devices (no screenshot hook for the panel).
- **HV-047 (3):** swapping the X1s' USB ports is physical (serials are only unit-tested).
- **HV-051:** import of the user's live collection.nml (20 tracks) is unverified; tests use samples.
- **HV-053:** the preview in the DB2 headphones is checked by meters, not by audio.
- **HV-059 (2):** no measured comparison with Traktor; the captures were skipped by the user.
- **HV-061:** the first-start dialog on a fresh install (no scripted dialog action).
- **HV-062:** a real generic-MIDI export from Traktor.
- **HV-064 / HV-078:** no Parallel Slim capture; regions.toml has no Preferences region. **HV-015:** no Micro or Full region.
  **HV-122:** no region for the STEM button.
- **HV-072:** the summary line (return-to-first-callback) has no recorded test.
- **HV-010, HV-083, HV-107:** no real MIDI device until the Mixtrack arrives.
- **HV-087:** the OS-level Explorer drop, including the elevated-launch case.
- **HV-091 (1)(2):** Pioneer mappings can never be tested under the no-new-hardware rule.
- **HV-095 (2):** display unplug and sleep/resume while playing have never run.
- **HV-100 (3):** a signed build with Smart App Control on.
- **HV-081:** no objective separation-quality score in the chain (tools/stems/run_bench.py and C:\HvCapture\musdb7 exist;
  unverified whether they score quality). A full separation has not finished on the Yoga in a chain run (rc.56).
- **HV-050:** unverified that each chain run lists or hashes the Yoga's Music folder before and after.
- **HV-034:** the 200-reopen run is not in the closing chain (unverified).
- **HV-085:** the human-timed cold-rig test has not been run by the user. Only the headless rehearsal and the mini PC run exist.
- **HV-108:** whether an NFC reader exists on the user's gear is unverified.
- **HV-120, HV-125:** new rows; nothing exists yet.
