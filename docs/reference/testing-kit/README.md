# Testing kit, hand-over to the Mini PC tester (25 Nov 2026, from the Yoga tester)
One tester per machine: Yoga = Yoga tester, Carbon = Machine-prep tester, Mini PC = you. You report to Packaging with a copy to Strategy.

## Rules that apply to every run (details: RUN-ORDER.md, PLAN.md)
1. FIRST LINE of every report = the precondition check from the app's own health log (build, what was loaded, soak_start/demo grooves, DJ mode yes/no, priority class, stems model present or not). Never report a result before you have confirmed from the log that the scenario happened.
2. No DJ mode (`--dj-mode`, DJ power mode, Gig mode) unless the brief says so in words. `run-gen-lean.ps1` has it removed.
3. Never stop or kill a process by name, title or path. Only the PID recorded at launch: `launch-own.ps1` writes it to `owned.pid`, `close-own.ps1` closes that PID with a plain close, `hvmon.ps1 -PidFile` watches that PID. `launch-own.ps1` refuses to start if any other `harvesta_pro` is running (it is someone's own app).
4. Scripts are dry-run first (parse; `dryrun.py` for `--script` files; replay mode for `hvmon.ps1`: `-ReplayFile temps.csv`). Nothing heavy; test scripts need `--soak N` and `--load` of real tracks, never the demo grooves.
5. The mini PC's thermal zone (about 20 C, `\_TZ.TZ01`) is NOT a CPU temperature: report "no valid CPU temperature sensor" on the mini PC. Heat is judged only on the Yoga with its named zone.
6. Use `HARVESTA_DATA_DIR` and `HARVESTA_NOTE_DIR` for an isolated data and note folder; never start a build on a real data folder.
7. PowerShell traps seen here (silent bugs): the names `R`, `NV`, `Group`, `nv`, `gci`-style aliases shadow your function names (`R` = Invoke-History, `NV` = New-Variable, `Group` = Group-Object): give helpers long names. Variable names are case-insensitive (`$pT` overwrote `$pt`). `printf '\t'` in bash turns `\t` into a tab inside Windows paths: write script files with the Write tool, not printf/heredoc. Background polling loops left running from a tool session cause ssh load and were a source of noise: start and end every helper inside one run script and list "0 helpers left" at the end.
8. The mini PC is the dev machine: announce to Packaging before a short exe start while another session builds or runs there; one tester at a time.

## The files
- `PLAN.md`, `RUN-ORDER.md`: the run table and rules (start limit 58 C, close after 10 s at 93 C, hard stop after 3 s at 96 C: Yoga only).
- `hvmon.ps1` (v3): the one light watcher: counters once, total/privileged/DPC/interrupt/performance/frequency per row, top-5 by one counter call, zone name, PID-only, `-NoApp` watch, replay mode. `-StartMax 58`.
- `launch-own.ps1`, `close-own.ps1`, `runone.ps1` (one remote orchestrator = one ssh session per run, wait rule after a boot), `gate.sh` (only "OK n C" starts a run).
- `dryrun.py` (script parser and mock timeline), `scripts/` (cov, base, ramp), `run-gen-lean.ps1` (no guard, no DJ mode), `power-restore.ps1` (powercfg only, no registry).
- `proctrace.ps1` (process start/stop trace, needs admin), `hvwatch.ps1`, `light.ps1`, `vwatch.ps1`, `inventory.ps1`, `lean-batch1.ps1`, `remove-lenovo.ps1`, `lenovo-plan.ps1` (read-only inventory / machine-prep, mostly for the Yoga and the Carbon).

## What the script clock does
From int.54 on the test script clock is real time. Scripts need `--soak N`; with `--load` only your loaded tracks play. The mini PC is busy with builds: its CPU numbers are not a reference.
