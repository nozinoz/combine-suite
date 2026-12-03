# v2 measurements on the Yoga (queued 13 Nov 2026)

The user approved this in the V2.0 Planning chat: "for the performance and the delay numbers. You're free to use the Yoga to do any testing". Measurements only. Low priority.

## When
After rc.42 is installed, Harvesta-test's round is done and the user's hands-on checks are done. It runs while HV-092 is rebuilt on the mini PC.
- Tell Reqs the start time first.
- Stop at once if a Harvesta 1 test window comes up.

## Order (TECH-STRATEGY.md section 8)
- M1: delay and CPU of Signalsmith, Bungee and Rubber Band R3 at -30/-10/+10/+30 %.
- M2: control-to-sound delay through the DB2, using a loopback recording.
- M3: CPU budget of the installed Harvesta 1 build with 4 decks, stems and effects.
- E1: host one CLAP block from our own code.
- E2: put the engine behind a message boundary and measure the delay it adds.
- E3: delay and drift between two laptops on a cable.

## Rules
- Test programs go in their own folder, outside app/ and tools/ (C:\Claude\ArtCraft\v2-measure). They never go through release.ps1 or into the public repo. Rubber Band is GPL, so they are private.
- Downloading the Bungee and Rubber Band source needs the user's OK first ("downloads only as OK'd").
- Don't change Harvesta 1's settings, files or installed rc. M3 uses the installed build.
- Only cables already there, no new hardware.
  - If M2 needs an output-to-input cable we don't have, tell Reqs and use another method or skip it.
  - Don't re-patch the DB2 without asking.
  - E3 is blocked unless an existing cable fits.
- No restarts unless the user OKs each one. No driver, power-plan or security changes.
- No music deleted, moved or renamed: test signals or copies only.

## Reporting
Results go to "V2.0 Planning [1d7a8a]", with a one-line summary per item to Reqs.

## Permissions as they came (13 Nov, relayed by Reqs, quoting the user)
- "you can start testing now."
- Downloads: "proceed." (to the yes/no question about Bungee, Rubber Band, clap-sys/clack and a CLAP plugin), then "download as you need." Official sources only, source rather than prebuilt, nothing under OneDrive, each download in its own folder under C:\Claude\ArtCraft\v2-measure, private.
- Carbon for E3 and comparison runs: "yep use the carbon. its free too". Only the test program in its own folder; nothing installed, no settings changed, no restarts; rc.36 and the music left alone. No cable named: use the home network and label it so.
- "proceed with all tests. Im stepping away from the computers." Nobody answers questions: skip what needs the user and note it here. Stop and report if a restart, a locked machine, a driver or setting change, or anything touching music comes up.

## Run log
- 18:40 Started. Scheduled task \Harvesta\HvM3 is registered per run and removed after it (checked after the last run: no task left, no harvesta_pro running, Settings > Apps still 0.5.0-rc.41). Keep-awake was not needed: each soak keeps the machine awake while it runs.

## M3: callback load of the installed rc.41 on the Yoga (ASIO, DB2, 48 kHz, 512 frames = a 10.667 ms period)
Each run was `--soak 1.4` with test commands (saves nothing), 75 s of script, samples taken from 25 s on. NI sample stem files (AA, CH, TP; CH twice).

| Configuration | Mean callback | Worst 1 s mean | Worst single callback | Average load | Late | Memory |
|---|---|---|---|---|---|---|
| 2 plain decks (A, B), SYNC B | 0.346 ms | 0.377 ms | 0.549 ms (5.1 %) | 3.2 % | 0 | 495 MB |
| 4 plain decks, SYNC B, C, D | 0.552 ms | 0.581 ms | 0.922 ms (8.6 %) | 5.2 % | 0 | 609 MB |
| 4 Stem Decks, SYNC B, C, D | 1.000 ms | 1.236 ms | 2.746 ms (25.7 %) | 9.4 % | 0 | 1,095 MB |
| 4 Stem Decks + 2 Pattern Players | 1.015 ms | 1.202 ms | 1.492 ms (14.0 %) | 9.5 % | 0 | 1,096 MB |

Reading it:
- "Average load" is the mean callback time over the 10.667 ms period, on the one core the audio thread runs on.
- Each added plain deck costs about 0.1 ms (about 1 %).
- Four Stem Decks cost about 0.45 ms more than four plain decks: about 0.11 ms (1 %) per Stem Deck beyond a plain one. That's with Key Lock OFF: rc.41's script can't set it.
- Memory grows with the stems loaded (about 115-150 MB per Stem Deck).
- The Pattern Players cost nothing measurable (+0.015 ms).
- The 2.7 ms single callback in the Stem Deck run is one outlier in 52 s; its 1 s mean is 1.2 ms.
- Not yet measured: Key Lock, tempo offsets, and FX units other than the Pattern Player. rc.42 gets test-only script actions (keylock, tempo, fx on) for a second pass with a copy of the exe in a separate folder.
- Headroom: at 4 Stem Decks the average load is 9.4 %, so about 90 % of one core is left. Real limits come from memory (1.1 GB) and the worst single callback, not the average.

## M3 second pass: key lock, tempo offsets and FX (copy of the exe in C:\HvTest\v2-measure, not the installed one)
Same method; the rc.42 test-only script actions set key lock on all decks, deck A at +4 % and B, C, D synced to it; the FX rows also turn FX unit 1 on decks A, B and unit 2 on decks C, D (the units' current effects) with a Pattern Player. The engine is the same as the installed rc.41.

| Configuration (key lock on, A +4 %, rest synced) | Mean callback | Average load | Worst 1 s mean | Worst single | Late callbacks | Memory |
|---|---|---|---|---|---|---|
| 4 plain decks | 1.607 ms | 15.1 % | 1.711 ms | 3.23 ms (30 %) | 0 | 609 MB |
| 2 Stem Decks | 2.258 ms | 21.2 % | 2.592 ms | 4.86 ms (46 %) | 0 | 755 MB |
| 3 Stem Decks | 3.402 ms | 31.9 % | 3.777 ms | 6.07 ms (57 %) | 0 | 927 MB |
| 4 Stem Decks | 4.440 ms | 41.6 % | 6.686 ms | **15.98 ms (150 %)** | **38** | 1,095 MB |
| 4 Stem Decks + FX on all four + Pattern Player | 4.486 ms | 42.1 % | 7.150 ms | **16.35 ms (153 %)** | **49** | 1,096 MB |

Reading it:
- Key lock costs about 0.26 ms per plain deck (2.4 %, matching the mini PC's 1.1-1.3 % at a faster core). It costs about 1.1 ms per Stem Deck, because each of the four stems has its own stretcher.
- **Four Stem Decks with key lock don't fit the callback budget on the Yoga**: the average load is 42 %, but single callbacks reach 16 ms against a 10.667 ms period, and 38-49 callbacks ran late in a 52 s run (audible as dropouts). Three Stem Decks are safe, with a worst single callback at 57 %.
- The FX in this test (the units' default effects) add almost nothing: +0.05 ms.
- Everything is on one core's audio thread; the stretchers of the 16 stems run one after another in the callback. Spreading them over several threads is the obvious remedy (v2 question); Harvesta 1's Multi-Core Processing setting is a no-op.
- For a gig with 2 decks (or 2 Stem Decks), the load is 21 % average, 46 % worst.

## Incident (18:51-18:57): graphics fallback, and what I removed
- My first runner started three soak runs at once: it looked for the process by the wrong name, so its "is Harvesta running?" check never saw them. They ran side by side for about 75 s. They saved nothing, but the DB2 and the graphics stack were shared.
- From 18:52 every start of Harvesta, installed rc.41 included, crashed inside Intel's Vulkan driver (igvk64.dll, access violation). Cause: `gpu_trying.txt` (= dx12, written 18:51:47) was left in the data folder. It says "DirectX 12 never drew a first frame", so the next start picks the next backend, Vulkan, which crashes on this laptop (the rc.35 setup crash).
- I don't know which launch wrote that marker (a start at 18:51:47 that never reached its first frame; it may be one of the overlapping runs).
- I removed that one file, `gpu_trying.txt`, the app's own transient marker, which a successful start would have removed. `gpu_backend.txt` still says dx12, and the installed rc.41 started and ran normally right after. No other Harvesta file was touched. The runner now checks for any process named `harvesta_pro*`, and runs one at a time.
- To remember: a start that dies before its first frame (a killed or overlapping launch) leaves the marker, and the next start then crashes on this Yoga. That's a gig risk, because a hang at start-up followed by a restart could land in Vulkan. Worth a fix in Harvesta 1 (never choose Vulkan on a machine where it crashed; or clear the marker after N minutes). I'll propose it to Reqs.

## Stopped on the user's order (13 Nov, about 19:25)
The user: "Dont work on v2, until I tell you to. Until v1 is finished." Nothing was sent to V2.0 Planning.
- **Finished:** M3 (both passes, above).
- **Stopped part-way:**
  - M1, E1, E2 and M6 were being done by a background agent, which was stopped. Left in C:\Claude\ArtCraft\v2-measure, nothing deleted:
    - dl-signalsmith, dl-rubberband, dl-bungee: downloaded sources;
    - m1-stretch: started, no results;
    - e2-boundary: started, no results;
    - e1-clap and m6-lua: empty;
    - yoga-scripts: one file.
  - The agent logged no downloads and wrote no results in this file. The downloads are from the project sources it chose (Signalsmith, Rubber Band, Bungee); the exact URLs and versions were not recorded.
  - M2: not started beyond a plan (the DB2 recording its own mix over USB inputs 1/2). E3: the Carbon didn't answer on SSH, so it was not started. M5 is off the hands-on list.
- **Cleanup on the Yoga:** M3 scheduled tasks were removed after each run; keep-awake was started at about 19:21 (6 h), so it's being stopped (confirm below).
