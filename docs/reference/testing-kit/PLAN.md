# Leaner Yoga test kit, 24 Nov 2026 (Harvesta-test; desk work, nothing touched the Yoga)
## Parts (all in this folder)
- `hvmon.ps1`: the ONE merged helper (25 Nov: starts at once with the app, 1 s rows with CPU and top-6 programs for the first 60 s, then 3 s) (replaces heatwatch3 + sampler). 3 s samples (temp, Harvesta CPU, state), per-program CPU top 6 + GPU every ~10 s, cool-down gate (-StartMax 55 or 61), first 90 s logged but ignored, plain close at 93 C, hard stop at 96 C only if the plain close did not end the app in 20 s. Outputs samp.csv, events.txt, COOL.txt.
  TESTED on the mini PC in replay mode (-ReplayFile) against the recorded curves: int40s4 -> "95 C ... PLAIN CLOSE at row time 22:56:51"; int40soak -> "93 C ... 22:38:10". Both match the old watcher's recorded events exactly. NOT tested live (needs the Yoga: counters, CloseMainWindow, Stop-Process).
- `dryrun.py`: parser + structural checks + mock timeline (126 BPM, record starts on the next bar) + `# assert playing N from T1 to T2` lines. TESTED: it rejects int40-2x4 and 2x8 (periodic `trigger`), and its mock reproduces the recorded 2x4 decline (8 playing at t=80-120, 7 at 160, 2 at 360; log: 8, 7, 2). All scripts in `scripts/` pass.
- `scripts/`: one question per file (below).
## Rulings (Strategy, 24 Nov)
1. cov1-cov3 are LOGIC checks: run them on the MINI PC first once int.47 (covered-deck fix + key_event log line) and the HV-216 test verb exist (Packaging tells me). If the mini PC shows a fail, the Yoga run is skipped. The Yoga's day 1 is then ONE confirming pass of each, not discovery.
2. hvmon.ps1's first live use is unproven (counters, close, stop): run 0 below must pass before any heat run depends on it.
Nothing touches the Yoga until the user says it is back and the candidate exists.

## Rules for every run (user directive 24 Nov: discreet, targeted, no thrash, no long soaks)
Each run is written down BEFORE it starts with four lines: the ONE question; the smallest load that can answer it; the cheapest machine that can (unit test, then mini PC, then Yoga); the pass line. No stacked aims. Logic is never tested under load (logic goes to a unit test or the mini PC; the Yoga only answers heat, real audio, real frame rate). No soaks by default; anything over 30 min needs the user's word. The old 60/90 min tier caps are replaced by this. No fixed rests (user 25 Nov: "instead of waiting for time to pass, its best to monitor live temps"): between runs read _tz.thm0 every 10 s with nothing else running and start the next run when it has stayed under 58 C for about a minute; close 93 C (hvmon); at most 3 heat-heavy runs and 15 min above 85 C per day; shut the Yoga down last.
## Run table
| Run | ONE question (pass line) | Load | Machine | Min | Heat budget |
|---|---|---|---|---|---|
| run0-idle | does hvmon read the counters, log rows and close/stop cleanly? (rows every 3 s, per-program line every 10 s, clean stop; optional test close at -CloseAt 70 only if the idle reading allows) | none: app open, nothing loaded | Yoga | 3 | idle floor 60-62 C, none above |
| cov1 | covered C refuses a scripted play with Large open? (every sample after the command reads C stopped, notice shown, C unchanged after SMALL) | B plays, C loaded | unit test, then mini PC (logic); Yoga only as ONE confirming pass | 4 | Large view 82-85 C, 1-2 min above 85 (counts 1 if run) |
| cov2 | same for covered D, Large on B (same pass line) | C plays, D loaded | as cov1 | 4 | as cov1 (counts 2) |
| cov3 | does a keyboard play reach a covered deck and get refused? (key_event line in the log, then C stays stopped) | B plays, Large on A | as cov1 | 3 | as cov1 (counts 3) |
| base-a | HV-214 before/after: idle temperature and CPU with the app open (peak and +3 min curve) | app open, nothing loaded | Yoga | 3 | light; STOP and tell Packaging if it climbs toward 85 |
| base-b | HV-214 before/after: one deck playing, no Loop Deck (same readings) | one deck playing | Yoga | 3 | light; same stop rule |
| ramp2x8 (ONE run, candidate window only) | does the guarded build hold 16 loops without dropouts and under the 93 C close? (0 underruns in the log; the app either holds under 93 C or the guard reduces load before the close; report guard levels and slope pauses with the curve) | two Loop Decks, +1 loop/60 s to 16, no trigger | Yoga | 24 (under the 30 min limit) | guard decides; hvmon closes at 93 C; counts as heavy; 15 min above 85 C is the day's cap |
| closing-short (replaces the long closing run) | does the release candidate start, load two tracks, play with real DB2 audio and close cleanly, with no dropouts? (0 underruns, plain close exit 0, power plan unchanged) | 2 decks playing, no loops, no soak | Yoga | 5 | light; expected under 85 |
Dropped: base-c, base-d, base-e (add back only if a later result asks, with their own question), and every soak or 60/90 min tier run. The ramped 2x8 is the only run over 10 minutes.
## Run order and checklist
See RUN-ORDER.md (the one page for int.53) and HUMAN-LOOK.md. Script clock finding: frame-time, 0.5-0.65x wall with a deck playing, much slower on a still screen.
## Open items
- cov3 needs an app log line for a key event (DEV); without it a "stopped" deck proves nothing about the key arriving.
- Driver clicks (LARGE position on deck B) need one frame first; times are in each script's header.
## Proposed row (NOT code, for Packaging to decide): health-log temperature
App writes `temp_c` (hottest thermal zone) in its own health log every 10 s plus guard level changes; then hvmon only needs to close, and fps/underruns/loop state come from the log already written (script_state each second, ui_fps, slow_frame). Saving: the sampler's per-program counters on most runs. Risk: medium (new code in the audio app); keep hvmon as fallback.
