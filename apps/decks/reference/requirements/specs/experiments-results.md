# Combine Pro 2: experiment results

Results for `experiments-and-measurements.md`. One section per test, in the order run. Raw files stay in `C:\Claude\ArtCraft\v2-measure\<test>\`.

### V2-X0 Housekeeping: inventory of v2-measure   (run 2026-11-14)

Result in one line:  done. Eight folders inventoried, SOURCES.txt written in each. Nothing deleted, moved or renamed. None of the 13 Nov numbers is usable as a result.
Decision it feeds:  step 0 keep-or-start-again decision (Packaging decides).
Stage affected:  none (housekeeping).

Run details
- Machine: mini PC, read-only inspection plus new SOURCES.txt files. No builds, no downloads, no processes started.
- Versions were read back from each clone's own `.git` and licence files. Downloads were made 13 Nov 19:14-19:15 (folder time stamps).

| Folder | Content | Source, version, licence | Proposal |
|---|---|---|---|
| dl-bungee (126 MB) | Bungee git clone + 3 submodules | github.com/bungee-audio-stretch/bungee, tag v2.4.39, commit 61f52bf (2026-10-11), MPL-2.0. Submodules: eigen c29c80012 (MPL-2.0), cxxopts 4bf61f0 (MIT), pffft 02fe771 (BSD-like) | **Keep.** Version now recorded; needed for M1. |
| dl-rubberband (2.4 MB) | Rubber Band git clone | github.com/breakfastquay/rubberband, commit e4296ac (2025-02-27), meson says 4.0.0, no tag at this commit, GPL-2+ | **Keep, with a note.** It is a post-4.0.0 development commit, not a release. Before M1 quotes "Rubber Band 4.0.0", check it against the release tag; re-clone the tag if they differ. Private only. |
| dl-signalsmith (2.7 MB) | signalsmith-stretch + two identical clones of `linear` | stretch commit 88061fd (2026-10-22, no tag), MIT; linear tag 0.6.6 commit 7bb1c8f (2026-10-21), MIT | **Keep stretch.** `linear` and `signalsmith-linear` are the same repo twice: **remove one** (suggest `linear`, 0.2 MB). |
| e1-clap | empty | none | **Keep** (empty placeholder for E1). |
| m6-lua | empty | none | **Keep** (empty placeholder for M6). |
| e2-boundary (6 MB) | cargo "Hello, world" template, `target/` build cache, no commit | rtrb 0.4.1, windows-sys 0.61.2 (both MIT or Apache-2.0); rustc 1.99.1 | **Start again** (nothing of E2 exists). Rebuild in place; `target/` can be regenerated. |
| m1-stretch (27 MB) | m1.cpp (169 lines), m1.exe, obj/, mini PC output txt, data/music60.f32 | own code; links Signalsmith, Bungee, Rubber Band (private) | **Start again at M1.** Method does not match the spec: no stem-mute test, no p99.9, no 1/4/8 stretchers, no pinning, no machine state, not three runs. Keep m1.cpp as a starting point only. `m1.exe` and `obj/` can be removed (regenerable). |
| m1-stretch/data/music60.f32 (23 MB) | 60 s stereo 48 kHz float excerpt, origin not recorded | unknown | **Keep for now, flag.** Presumably a song copy; it is music-derived data. Stays in this folder; Packaging to confirm whether it stays or goes before M1. |
| yoga-scripts | runlocked.ps1 (lock file + harvesta_pro* check) | own code | **Keep** as a model for the runner script (step 0, item 5). It has a 20-minute wait loop and a LOCK file; the spec wants refuse-to-start instead. Not on the Yoga from here. |

Things worth knowing
- `m1-minipc.txt` (13 Nov mini PC run) shows about 0.1 ms per block for Signalsmith and Bungee, about 1 ms for Rubber Band R3. It is unverified, but it already hints that Rubber Band R3 costs several times the others. It also recorded 6 to 11 "underruns" per 5625 blocks for Rubber Band. Do not quote these before M1 is rerun properly.
- Disk: C: has 1.3 TB free. No process named harvesta_pro*, m1 or e2 was running at inspection.
- Rust 1.99.1 and cargo are present. No MSVC `cl` on PATH (bash). Build tools for Luau (M6) and Bungee (C++20, CMake) are not yet confirmed; that is checked at the start of each item.
- The mini PC output file records no machine state, so it cannot be compared with later runs.

What was not measured, and why:  nothing was measured; X0 is inventory only. Licences were read from files shipped in each clone, not from a legal check.
Files:  `C:\Claude\ArtCraft\v2-measure\*\SOURCES.txt` (8 files)
Checks done after the run:  nothing deleted or moved, no process started, no download, Harvesta and Harvesta-rc33 untouched, no music touched.

### V2-E2 Engine behind a message boundary   (mini PC, 14 Nov 2026; batch mini1 08:24-09:27, batch mini2 about 09:50-10:55)

Result in one line:  **provisional pass on the mini PC, no Yoga numbers yet.** In the clean runs the queue (B) and the shared-memory queue to a second process (C) add no measurable delay or callback cost over direct (A): added delay at p50 and p99 within 0.02 ms, callback p99 within 0.1 ms (limit 0.2 ms), 0 dropped, 0 reordered, time-stamped commands land on the exact sample. Only about half of the runs were clean; the rest were hit by multi-second host stalls (see below).
Decision it feeds:  stage 1 gate "no added delay; same processor load", backbone decision 4. Direction: decision 4 stands as written, pending the Yoga confirmation.
Stage affected:  1 (and 11 for variant C).

Run details
- Laptop / role:         mini PC (MINIPC, AMD Ryzen 9 8945HS, 8 cores / 16 threads, no battery, Windows "Balanced" plan, read only). **Not the Yoga: these numbers do not count for budgets.**
- Audio:                 **none, no device.** A paced thread (high-resolution timer plus spin, QPC clock) stands in for the ASIO callback: 512 frames at 48 kHz (10.667 ms), with a fixed busy-loop of 1.0 ms (calibrated at start) as the "engine work" plus rendering of a 512-sample marker buffer.
- Other hardware:        none
- Program and version:   C:\Claude\ArtCraft\v2-measure\e2-boundary (about 480 lines Rust, no git commit), release build, opt-level 3, panic=abort, no target-cpu=native, rustc 1.99.1 **GNU toolchain** (needs the WinLibs mingw64 bin first on PATH or dlltool fails). Crate: windows-sys 0.61.2 only. My own ring buffer is used for B and C (the rtrb crate from the 13 Nov scaffold was dropped).
- Variants: **A** control thread writes an atomic sequence number (plus its send stamp), callback reads it once per block. **B** lock-free single-producer ring (65,536 slots of 32 bytes), drained once per block. **C** the same ring in a Windows shared-memory mapping, engine in a second process. Odd commands are "immediate"; even commands (B and C only) carry a target sample 1024 to 2047 samples ahead and the callback applies them at that exact sample inside the block.
- Runs: 105,000 commands at random (exponential gaps, mean 1 ms) x 3 repeats x 3 variants, plain and with a second process loading one core to about 70 %; then one 10 minute run of 605,000 commands at a regular 1000/s per variant. First 5 s of each run discarded. Interleaved A, B, C order.
- Priority: below normal, own process only. The program also opts itself out of Windows power throttling (own process setting).
- Background load at start: only the Claude app over 1 % CPU. DEV's work on this machine is not controlled and is the likely cause of the stalls below.
- Harvesta 1 state:      not run. No Harvesta process was started or touched.
- Anything unusual:      **Host stalls.** In batch mini1 16 of 19 runs had stalls of seconds in the callback thread (wake latency up to 70 s, queue depth in the thousands), which makes the delay numbers of those runs meaningless (negative means come from a callback that fell behind its nominal time). Switching off Windows power throttling for the process (batch mini2) did not cure it: 10 of 19 runs are still stalled. The cause is not found; it looks like host load rather than the program. A run is called **clean** here if fewer than 10 callbacks finished after the next block's start. Clean runs of mini2: A rand-2 and randload-3; B randload-2 and randload-3 (B rand-3 has 49 overruns and a 100 ms stall, shown but marked suspect); C rand-1, rand-3, randload-1, randload-2. **The 10 minute runs were all stalled** (their correctness counts are still valid). All raw files are kept, stalled ones too.

Numbers (clean runs only; times in ms)

Added delay of an immediate command (the time the engine applies it, minus the time it was sent). One block is 10.667 ms.

| What | n | mean | median | p99 | max | run |
|---|---|---|---|---|---|---|
| A direct | 99,971 | 5.320 | 5.327 | 10.561 | 10.666 | rand-2 |
| A direct, loaded | 99,971 | 5.319 | 5.326 | 10.560 | 10.666 | randload-3 |
| B queue (suspect) | 49,966 | 5.213 | 5.286 | 10.558 | 10.666 | rand-3 |
| B queue, loaded | 49,966 | 5.324 | 5.339 | 10.560 | 10.667 | randload-2 |
| B queue, loaded | 49,966 | 5.337 | 5.349 | 10.560 | 10.666 | randload-3 |
| C process | 49,966 | 5.315 | 5.326 | 10.560 | 10.814 | rand-1 |
| C process | 49,966 | 5.332 | 5.343 | 10.561 | 10.671 | rand-3 |
| C process, loaded | 49,966 | 5.336 | 5.344 | 10.559 | 10.671 | randload-1 |
| C process, loaded | 49,966 | 5.336 | 5.349 | 10.562 | 10.671 | randload-2 |

Callback time per block (the 1 ms stand-in work plus the queue drain)

| What | n | mean | median | p99 | p99.9 | max | run |
|---|---|---|---|---|---|---|---|
| A | 9,370 | 1.135 | 1.133 | 1.439 | 1.779 | 2.613 | rand-2 |
| A, loaded | 9,370 | 1.193 | 1.180 | 1.527 | 1.836 | 2.788 | randload-3 |
| B (suspect) | 9,358 | 1.231 | 1.173 | 1.930 | 10.141 | 99.936 | rand-3 |
| B, loaded | 9,358 | 1.134 | 1.118 | 1.441 | 2.577 | 22.812 | randload-2 |
| B, loaded | 9,358 | 1.202 | 1.198 | 1.531 | 1.760 | 2.515 | randload-3 |
| C | 9,358 | 1.101 | 1.087 | 1.431 | 4.716 | 10.640 | rand-1 |
| C | 9,358 | 1.155 | 1.138 | 1.571 | 3.788 | 9.022 | rand-3 |
| C, loaded | 9,358 | 1.203 | 1.199 | 1.535 | 1.858 | 2.643 | randload-1 |
| C, loaded | 9,358 | 1.105 | 1.097 | 1.418 | 1.907 | 4.896 | randload-2 |

Memory (peak working set): about 14.6 MB (A), 15.8 to 16.0 MB (B), engine 15.8 MB and control 10.9 MB (C). The queue itself is 2.1 MB.

Pass/fail checks

| Check | Threshold | Measured | Pass |
|---|---|---|---|
| B vs A added delay, immediate commands | max not above one period, p99 under half a period | median +0.00 to +0.02 ms, p99 and max identical to A (10.56 and 10.67). The p99 reads about one period because an immediate command waits for the next block in A as well; the difference is what counts. | **Pass (mini PC, no device)** |
| Time-stamped commands land on the exact sample | zero error | 0 wrong in every B and C run in mini2 (about 50,000 per run; 300,000 in each 10 minute run). In mini1 one command per 10 minute run arrived after its target and was applied late. Output-buffer marker check: 0 mismatches in all runs. | **Pass** |
| B vs A callback cost | p99 within 0.2 ms | clean pairs: B 1.441 and 1.531 against A 1.439 and 1.527. The suspect run B rand-3 is 0.49 ms over but has a 100 ms host stall. | **Pass (mini PC)** |
| Dropped or reordered commands | zero in all runs | 0 dropped, 0 missing, 0 reordered in all 38 runs, stalled ones included | **Pass** |
| C vs B (reported only) | report | C is not worse than B: delay p50 and p99 equal; callback p99 1.42 to 1.57 against 1.44 to 1.53 | reported |

What was not measured, and why:
- No real audio device and no Yoga run. The stand-in callback is a timer thread, so driver and USB effects and the cost of ASIO's own callback are not covered. A Yoga run is needed before these numbers are used as a budget.
- The 10 minute controller-rate runs are all stalled by host noise, so their delay and cost numbers are not usable; only their counts (no drops, exact landing) are.
- Variant A cannot carry time stamps, so time-stamped landing was checked on B and C only.
- Memory growth over time was not tracked; only the peak working set at the end of each run.
- CPU temperature and clock were not read.

Compared with anchors:  not applicable (no audio path).
Surprises and risks found:
- Multi-second host stalls on the mini PC hit about half of the runs even at below-normal priority with power throttling off. Any timing run on a shared machine needs an idle machine, and the overrun and wake-latency columns must stay in the report.
- The mini PC build needs the WinLibs toolchain first on PATH (GNU Rust toolchain).
What to do next:  Yoga run on an idle machine with the same program: about 65 minutes unattended (the mini2 plan once, then a repeat of any stalled runs). Optional second step: replace the timer thread with a real audio callback (ASIO on the DB2, or WASAPI as the spec's fallback); about half a day of program work (the ASIO SDK must not be committed) and 20 minutes on the Yoga.
Files:  C:\Claude\ArtCraft\v2-measure\e2-boundary\results\mini1 and \mini2 (per run: cmds.csv, blocks.csv, meta-ctrl.txt, meta-engine.txt, summary.txt; machine.txt and log.txt per batch), run-all.ps1, src\main.rs.
Checks done after the run:  no e2 process left; the program's keep-awake request is released at the end of each run; no scheduled task created; Harvesta 1 not run and not touched; no music touched; nothing installed.

### V2-E1 Host one CLAP plug-in from Rust   (mini PC, 15 Nov 2026, offline, no audio device)

Result in one line:  **partial pass.** Items 1 to 5 and 9 pass on the mini PC with two CLAP plug-ins (clack's own gain effect and polysynth instrument). Items 6 (screen), 7 (thread pool) and 8 (60 minute Yoga soak) are not done. Surge XT was **not run**, so the plan's test plug-in is untested and the result rests on two small example plug-ins.
Decision it feeds:  Kit contract "CLAP-compatible, via clack-host or a thin layer of ours over clap-sys". Direction: clack-host 0.2.0 hosts both plug-ins without any extension of our own, so the contract can stay CLAP-compatible. The strongest caveat is the plug-ins used (below).
Stage affected:  5 (and 6).

Run details
- Laptop / role:         mini PC (MINIPC, Ryzen 9 8945HS), below-normal priority, nothing else of ours running.
- Audio:                 none. Offline: the host calls process() in a loop, 512 frames at 48 kHz, on the main thread.
- Other hardware:        none
- Program and version:   C:\Claude\ArtCraft\v2-measure\e1-clap\e1 (457 lines, no git commit), release build, rustc 1.99.1 GNU toolchain (needs WinLibs mingw64 on PATH). Run twice (run1.txt, run2.txt); run1 had a test-program mistake (see below), run2 is the result.
- Libraries and versions: clack-host 0.2.0 and clack-extensions 0.2.0 (crates.io, MIT OR Apache-2.0), clap-sys 0.5.0. Plug-ins: clack example plug-ins "gain" (effect, stereo in and out, 1 parameter) and "polysynth" (instrument, mono out, 1 parameter), built from github.com/prokopyl/clack tag v0.2 (commit 27ca283, 2026-09-12), MIT OR Apache-2.0. md5 of the two .clap files in plugins\md5.txt.
- Plug-in not run: Surge XT 1.3.4 (official pluginsonly zip, md5 checked, downloaded and unzipped, never loaded). Reason: it may create Documents\Surge XT and Documents here is under OneDrive. Packaging ruled that nothing may be written under OneDrive, even temporarily. The portable-install option (Surge keeps its data beside the program, if its own documentation allows it) was not looked into; the free-audio/clap-plugins repository needs Qt and a long build and was not tried.
- Harvesta 1 state:      not run, not touched.
- Anything unusual:      the clack example plug-ins are made with the same library family as the host (clack-plugin), so they test our host against a plug-in written by the same author, not against an independent one. Neither implements the latency or tail extensions.

Item results

| Item | Result | Detail |
|---|---|---|
| 1 Find, load, list, create | **Pass** | entry loaded in 3 to 5 ms; factory lists 1 plug-in each; instance created in under 1 ms |
| 2 Activate 48 kHz / 512, process 1000 blocks | **Pass** | synth: peak 0.200, not silent, no clipping, silent after note off (rms 0 in last 10 blocks); effect: 440 Hz sine in, 440.1 Hz out, output / input rms 1.000, no NaN. Process time per block: synth mean 0.0006 ms, p99 0.0009, max 0.041 ms; effect mean 0.0002, p99 0.0005, max 0.013 ms (trivial plug-ins, so this measures the host's own overhead: negligible) |
| 3 Parameters; 10,000 changes in a burst | **Pass** | 1 parameter each (Volume). Setting it away from its default changes the sound (1 of 1 on both). 10,000 changes in one block: 0.098 ms and 0.094 ms for that block, no crash. 10 changes per block over 1000 blocks: p99 0.0009 to 0.0020 ms, max 0.003 ms, no NaN. Only 1 parameter each, so this does not test large parameter lists (Surge has thousands). |
| 4 State save, destroy, new instance, load | **Pass** | state is 4 bytes; saved after a render, a new instance loaded it before activation: output identical to the original (max diff 0), while a fresh default instance differs (max diff 0.57 synth, 0.115 effect) |
| 5 Latency and tail | **Partial** | neither plug-in has the latency or tail extension (host reports "none"). Measured impulse delay on the gain effect: 0 samples, consistent with no latency. The check of a real reported latency against a measured delay is **not done**: it needs a plug-in with latency. |
| 6 Plug-in screen (floating, then embedded; resize; display scale) | **Not tried** | needs a host window and someone to look. clack's own gain-gui example (egui) exists in the cloned repo and is the natural test plug-in. Belongs in the user-present Yoga window (Y3). |
| 7 Thread-pool extension | **Not tried** | optional in the plan |
| 8 60 minute ASIO soak on the Yoga | **Not done** | no Yoga window yet; the host has no audio-device path yet |
| 9 Load and unload 200 times | **Pass** | 200 cycles of load, create, activate, 4 blocks, deactivate, drop: mean 0.56 ms (synth) and 0.69 ms (effect), max 1.13 ms; working set of the process 9,204 to 9,240 kB (synth) and 9,256 to 9,368 kB (effect): flat within 0.5 %, no leak seen, no hang |
| 10 Size of our layer on top of clack | **Done** | the whole test program is 457 lines, but the host layer proper is about 120: the handler types (about 40 lines, including the params and state extension handlers, 4 trait functions), load and create and activate (about 30), and the audio-buffer plumbing (about 50). **No extension had to be written by us**: params, state, audio-ports, latency and tail all come from clack-extensions; only HostParams and HostState are declared on the host side. |

Pass/fail check against the plan

| Check | Measured | Pass |
|---|---|---|
| Items 1 to 5, 8, 9 pass; item 6 at least floating | 1, 2, 3, 4, 9 pass; 5 partial; 6, 8 not done | **Not decidable yet.** Plan's "Pass" needs items 5, 6 and 8. |
| Anything fails because of clack | nothing failed | none |
| Anything fails because of the plug-in | run1 only: the polysynth panicked inside the plug-in when 10,000 events were sent out of time order (my test program's mistake: CLAP requires events sorted by time). The panic was caught and reported as a process error; the host kept running. Sorted events in run2 passed. | not a verdict on either side; note that a bad event stream took down only the plug-in's call, not the host |

What was not measured, and why:
- Surge XT (the plan's plug-in): not run, because of the OneDrive rule above.
- A plug-in with its own screen, with latency, with a large parameter list, with a thread-pool request, or from a different author.
- Audio-device run and 60 minute soak: no Yoga window.
- Memory over the 200 reloads was sampled every 20 cycles as the process working set only.

Surprises and risks found:
- clack's safe wrappers made the host short (about 120 lines) and needed no raw clap-sys code; build time of clack-host plus clack-extensions is about 15 s.
- Plug-in panics are caught by clack, which is good for a live host, but the plug-in's call fails; a live host must treat "ProcessingFailed" as a plug-in fault and mute it.
- The two example plug-ins are too simple to answer the real question (do big plug-ins with a GUI work). That remains open until Surge XT (portable) or another independent plug-in is run.
What to do next:  (1) Decide whether to look into the Surge XT portable option (read its documentation, keep its data folder under v2-measure, watch Documents while it loads); (2) the Yoga window for items 6 and 8 (about 1.5 hours; the 60 minute run is the bulk); (3) add the audio-device path to the host (ASIO or WASAPI) for item 8, about half a day.
Files:  C:\Claude\ArtCraft\v2-measure\e1-clap (e1\src\main.rs, e1\results\run1.txt, run2.txt, plugins\, SOURCES.txt).
Checks done after the run:  no e1 process left; nothing written outside v2-measure (the plug-ins used write no user folder: Documents and OneDrive were not touched, no Surge XT was loaded); no installer, no setting change, no music touched, Harvesta 1 not run.

### Where V2 experiments stand (15 Nov 2026, paused by Packaging for v1)

- X0 done. E2: mini PC part done, provisional pass; the Yoga run (about 65 min, idle machine) is not done. E1: items 1 to 5 and 9 done on the mini PC with two clack example plug-ins; item 5 latency, 6 screen, 7 thread pool and 8 Yoga soak are open; Surge XT was never run (OneDrive rule; its portable option was not investigated). M6 went to DEV2, M1 to DEV; nothing of those is here.
- Resume with: E1 host has no audio-device path yet; a real independent plug-in (Surge XT portable, proven not to touch Documents) is still wanted.
- Nothing is running. No test process or scheduled task is left. Files are in C:\Claude\ArtCraft\v2-measure (e1-clap, e2-boundary, SOURCES.txt in every folder). Nothing was deleted.
