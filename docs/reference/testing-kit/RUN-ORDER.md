# RUN ORDER for the int.53 Yoga window (one page; Harvesta-test, 25 Nov 2026)
Candidate: C:\HvCapture\int53\harvesta_pro.exe, commit 5d4dd812, sha256 9b43163b95a6dd245d69ca9ce1fc9249a1d4ad7f36f56204e5a710ce32d6dee2 (check before each start; --build-info only, never --help).
Nothing starts until the user says the Yoga is back. Rules: start limit 58 C: no fixed rests, watch the live temperature (one light read of _tz.thm0 every 10 s) and start when it has stayed under 58 C for about a minute, plain close only, at most 3 heat-heavy runs and 15 min above 85 C per day, nothing over 30 min without the user's word, no DB2/X1 sends.

## FIRST JOB (before run 0)
1. Report to Packaging: uptime (last boot), idle temperature, process list (anything of ours still running).
2. List our scheduled tasks under \Harvesta\ by name: heat9watch, uiagent7, samp1, guard / guardV6 / guardUp, the cool-down waits, closeapp7, guide7, heat7load(2), heat8watch, hsize. DISABLE (not delete) only these; say which, one line each.
3. Hash-check the installed rc.2 (AE06EEE6...) is unchanged. Shut the Yoga down as the LAST step of the window.

## Runs, in order (one question each)
| # | Run | Question | Load | Min | Pass line | Heat budget |
|---|---|---|---|---|---|---|
| 0 | run0-idle | Does hvmon read counters, log every 3 s, and stop cleanly? | app open, nothing loaded | 3 | rows every 3 s, per-program line every ~10 s, clean stop | idle 60-62 C |
| 1 | base-a | HV-214 idle temp and CPU (peak, +3 min curve) | nothing loaded | 3 | numbers recorded; stop if it climbs toward 85 | light |
| 2 | base-b | HV-214, one deck playing, no loops | C=a1 | 3 | same readings | light, stop at 85 |
| 3 | cov (ONE confirming pass: cov1, cov2, real Shift+Q key) | covered deck refuses play; key reaches the handler | B/C playing or loaded, Large open | 4+4+3 | C/D stopped in every sample; key_event line says covered=true refused=true | counts 1 heavy run |
| 4 | closing-short | Start, 2 decks on real DB2 audio, plain close exit 0, no underruns | 2 decks, no loops | 5 | underruns 0, exit 0, power plan unchanged | expect under 85 |
| 5 | ramp2x8 (candidate only) | Does the guarded build hold 16 loops without dropouts under the 93 C close? | 2 Loop Decks +1 loop/60 s | 24 | 0 underruns; guard levels and slope pauses reported with the curve | heavy; the day's 15 min above 85 C is the cap |
Skip rule: if a mini-PC check already failed (cov), skip its Yoga pass. Report after each run to Packaging, one line.

## Script clock: read before timing anything (checked on int.53, mini PC, 25 Nov)
- The test script clock advances by frame time and is NOT wall time. Run `still.txt` (nothing playing): ui about 10 fps, script t=1 to t=2 took 6 s wall; step 4 ("force moving during a run") was NOT confirmed on int.53 at 10 fps.
- With a deck playing the clock ran about 0.5-0.65x wall (cov: script t=20 at about 32 s wall; ramp: t=10 at about 19 s wall; ui 39 fps).
- So: set --soak by WALL minutes; the app ends at the soak limit even if the script is not finished. For ramp2x8 (script to t=1259, 24 min wall = 1440 s) the last loops may not be reached; read the loop count from script_state, do not assume 16.
- Every script keeps one deck playing from t=1; base-a only needs `log every 5` at t=1, so it is safe. Use health-log timestamps, not script t, for any heat or time statement. ui_fps lines are in health-*.jsonl. Scripted input cannot take the foreground, so keys/clicks need the HUMAN-LOOK or the UI agent.

## Temperature sensor rule (Packaging, 25 Nov)
On the mini PC hvmon's temperature (about 20 C) is an ACPI/thermal zone, NOT a CPU temperature: every precondition and result line from a mini-PC run says "no valid CPU temperature sensor". Heat is judged only on the Yoga, with its named sensor: the Yoga's single zone _tz.thm0 (the hottest zone is used). hvmon names the zone in the events start line and in the temp_zone column of every samp.csv row.

## Boot wait rule, ssh load and reports (Strategy, 25 Nov, after the process trace)
- WAIT RULE: no run starts until the Lenovo Vantage add-in burst has passed. Fresh boot: at least 10 minutes since boot AND the LenovoVantage-*.exe add-ins seen running for at least 60 s (read-only process list), or 15 minutes since boot if they never appear. Resume from sleep: 3 minutes. runone.ps1 enforces it and writes the decision. Nothing of Lenovo, Defender or Windows is stopped or changed.
- ONE ssh session per run: start `runone.ps1` (one remote process: wait rule, hvmon at least 60 s before the app, launch-own, wait, close-own, stop hvmon) and read `runone-result.txt` and the logs at the end; at most one status check per minute; no polling loops. The 25 Nov trace counted 627 sshd + 233 conhost + 212 cmd starts in 15 minutes from polling; with runone the count is 1 session (plus one or two file copies) per run. Every login costs CPU and is scanned by Defender.
- EVERY REPORT states the minutes since boot at the start of the run (runone writes it) and the precondition line first.

## Close rules (user, 25 Nov)
Plain close of the owned app when the zone has been at or above 93 C for 10 s in a row (after the first 90 s of the app); hard stop of the owned PID when it has been at or above 96 C for 3 s in a row. A shorter spike closes nothing. Replay-tested on the mini PC: 4 s at 95 C: no close; 9 s at 93 C: no close; 11 s at 93 C: plain close; 3 samples (2 s) at 96 C: no stop; 4 samples (3 s) at 96 C: hard stop. Everything else (start limit 58 C, 90 s ignore window, daily caps) unchanged.

## Never restart the Yoga unattended (25 Nov, learned the hard way)
A remote restart (shutdown /r) leaves the Yoga at the login screen: the network, ssh and every tool stay down until the user signs in (the 25 Nov restart at 20:52 was unreachable until he signed in at 21:04). A remote restart therefore always needs him at the machine: never restart it unattended, and agree the time first. Also: a background polling loop (waiter) did not work from the tool session three times; start a trace with one foreground ssh session (the remote process dies when its ssh session ends), and do not rely on a background waiter.

## Heavy read-only queries only at the start of a window (Strategy, 25 Nov)
pnputil /enum-drivers, Get-AppxPackage -AllUsers, all-task scans (Get-ScheduledTask over everything), WMI/CIM sweeps and similar heavy reads run only at the very start of a window, before the 10-minute settle, never inside a trace or a timed run (the 25 Nov Lenovo read-back inside the trace caused the only 10 C step of the window, 52 to 63 C at 22:34:27). Batch plans list only items that measurably cost CPU or wake on a timer; items under one CPU-second in 30 minutes are said to be so and not proposed.

## Morning window on the final candidate (26 Nov, Strategy): order and the unplug tests
Candidate 1.0.3-int.61 (= int.60 + display-loss fix + HV-227 audio rows) if it is ready when the user switches the Yoga on; int.60 first otherwise. WITH THE USER PRESENT for the first two steps (each about one minute).
0. FIRST the new launcher (launch-own.ps1 v2: starts and closes the app inside the signed-in user's session through an interactive task, verifies the process's session id equals explorer's, refuses otherwise). The 25 Nov 23:20 and 23:27 session-0 launches (int.60 run A, int.59 control) are void as evidence: both panicked "Surface::configure: Invalid surface" because an ssh shell has no desktop. Every GUI start goes through launch-own v2 / runone; never Start-Process from an ssh shell.
1. UNPLUG TEST 1, on int.60, BEFORE the heat runs, two decks playing real tracks (--load, DJ off): ONE unplug and re-plug of the Dell, then ONE lid close and open. Log for each: did the window survive; did the music continue (audio callbacks per second in the health log across the event); any crash file (panic text); the health events (surface_error episodes, "display back"). If int.60 panics that proves the risk; if not, step 2 still shows the fix does no harm.
2. UNPLUG TEST 2, the same on int.61 (the fix build) when it exists. PASS for int.61: the music does not stop, exactly one surface_error episode per event, "display back" after 2 s clean.
3. Display and start check at the very start (lid, monitors present/active read-only); then the heat runs A-C as briefed (start under 58 C, close at 93 C held 10 s, hard stop 96 C held 3 s, hvmon v3 60 s before the app, no WMI trace, one session per run).
