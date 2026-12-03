# Mini PC tester handoff, 28 Nov 2026 (not committed)

## Box state
- Mini PC only (never Yoga/Carbon). Audio: Plantronics Blackwire WASAPI 48 kHz. Power plan Balanced.
- TIMER: NtQueryTimerResolution (mt\timer-read.ps1) read 1.0 ms with NO harvesta/Brave running (28 Nov, other apps: Claude desktop/WebView2, WhatsApp, Logi; holder not proven) and 15.6 ms later the same day. Always read it right before a gate; 1.0 ms adds ~1.5-3 points to one-deck CPU for any build.
- Brave (user's) is sometimes on: never touch it; CPU rows with Brave on = "unconfirmed (Brave)".

## Results (gate = tools\candidate-gate.ps1, 5 x 20 s, song mt\smoke-tracks\ilizwe.mp3)
- 0f93f90a: gate 1 FAIL health log 2.09 MB/h; gate 2 pass "2 MB". 8 speed gates PASS (also on 414700d9). Smoke pass.
- 414700d9 (cand 2, sha b90f79ad): gates pass x3 (timer 15.6): deck 10.3-10.4 %, still 2.7-2.8, UI 1.97-1.99 ms, health 1.81/1.93/1.92; STEMS child peak 1.48 GB (<2.0); smoke pass, CloseMainWindow clean. At timer 1.0: deck 12.9 FAIL (box).
- c94a07c5 (cand 3, sha 5609cdc7): at timer 1.0 + Brave: deck 12.5/13.7, health 2.01/1.89; Brave off, timer 1.0: A pass (deck 11.7, health 1.74), B+stems fail (deck 13.3, health 2.1, stems 1.48 GB). Verdict: box timer, not the build. Smoke pass (title exact 'Harvesta').
- 92454913 (cand 4, sha 3b63419c, timer 15.6, Brave on): gate PASS (deck 10.5, still 2.9, UI 2.03, WS 236 MB, first frame 508 ms, health 1.93); smoke pass, title exact, clean close.

## Where things are (C:\HvCapture\mt\)
- gate-gate*.txt tables; *-data and *-procs folders (KEEP); rel111, rel111b/c/d candidate copies; rel111*-smoke result folders; stems-models (309 MB copy, htdemucs.onnx sha 2fb97e39..., = manifest value); smoke-tracks (ilizwe.mp3, jabula.mp3 copies).
- Scripts: gate-snap-rel111*.ps1 (gate + process snapshots), gate-stems-rel111c.ps1 (isolated -Stems: APPDATA/TEMP/data redirected), smoke111g/h/i.ps1, speed-rel111b.ps1 + one-cargo.ps1 (8 speed gates, worktree C:\HvCapture\wt-mt60), shot244.ps1 (PrintWindow), timer-read.ps1.
- Kit: C:\Claude\Combine\1-planning\reference\testing-kit\launch-own.ps1 / close-own.ps1 (CloseMainWindow on own pid).

## Open items
- Single-instance (second launch raises the first): NOT run; launch-own refuses a 2nd copy, needs a dedicated one-off with own data folder.
- File > Exit, Preferences-window interactions (HV-258/260 jobs 1+2), keyboard learn, wheel: need desktop control; user was refused/undecided; request access myself when Packaging sends a new exe + list.
- Job 2 exe (wt-111c) was stale at the time (01a97a41 before da2e655c).

## Rules I follow
Isolated HARVESTA_DATA_DIR/NOTE_DIR, never real %APPDATA%\Harvesta; never --help (--build-info only, original name); verify sha before every run; start app only via launch-own, close only own PID; cargo only via tools\with-build-slot.ps1; check slot log END + no cargo/rustc/harvesta first; no deletes/downloads/installs without a relayed OK; no input injection; report: precondition line (device, TIMER, Brave, slot, RAM) first, then numbers, then NOT CHECKED, end "0 helpers left"; one message to Packaging per finished job.
