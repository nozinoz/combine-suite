# Testing efficiency, track C: helpers, Yoga need, Carbon (desk only, 24 Nov 2026, Harvesta-test)
Sources: the helper scripts and run logs on the mini PC; nothing run, nothing on the Yoga or Carbon touched. CPU numbers are ESTIMATES from the script loops (not measured); log sizes are measured (int40s4: 429 KB in 6.3 min = about 68 KB/min; int40ke 295 KB in 3.8 min).

## Ranked findings
| # | Finding | Saving (est.) | Cost | Risk | Function touched |
|---|---|---|---|---|---|
| 1 | Merge heat watcher (2 s poll) and sampler (0.8 s poll, counters for ALL processes) into one 3 s sampler that also does the 93 C close | one Get-Counter thermal query per cycle; sampler about 5-10% of one core down to about 1% | S | low: keep the close rule unchanged and test on the mini PC with a fake temp file | heat close, temp curve |
| 2 | Per-process CPU only when asked (top 6 at 10 s, not every 0.8 s) | most of the sampler cost | S | none | CPU per process |
| 3 | Stop the UI agent when idle: it polls every 200 ms for up to 3 h, and takes full-screen PNGs (1920x1080, 0.3-0.8 MB; look-sitting folder is 37 MB) | about 0.3% CPU; capture only the window region: about 3x smaller files | S | low | frames |
| 4 | Guard v6 polls every 400 ms with Get-Process: slow it to 1 s | small | S | low: its job is a 55 s pattern | input guard |
| 5 | Read fps, slow frames, loop state and underruns from the app's own health log (script_state each second, ui_fps per 10 s, slow_frame) instead of extra counters; ask DEV for temp and guard levels in that log (integration builds already have heat commits) | removes the sampler entirely for most runs | M | medium until temps are in the log | all |
| 6 | Dry-check scripts on the mini PC (parser plus a verb/timing table) before any Yoga launch | avoids lost runs: 4 of 9 today (about 25 min of heat) | S | none | none |
| 7 | One shared run wrapper with the guard session file set once (gen.sh resets it) | removes a known trap | S | low | guard |

## Which checks needed the Yoga (last three days)
Needed: heat and CPU curves, underruns, ASIO/DB2 output, real GPU frames at 1280x900 and 1920x1080, fps. NOT needed: covered-deck order and notice text (log lines and a unit test of the state machine), tooltip and status strings (source or test), script verb order and timing, hash and build-info checks, log parsing and README work, delete-undo and trim logic (unit tests); about half of the sitting's questions.

## Carbon (notes only)
Since 12 Nov the Yoga is the test laptop; the Carbon is the backup. From the notes it still holds the user's real music (adding/editing allowed, never deleting), has a keep-awake chain, and cannot be woken remotely when asleep; the 22 GB music stage copy lives on the mini PC. Still needed for: music-safety, a second-machine check, and the gig-laptop comparison. I could not verify what runs on it today (no connection).
