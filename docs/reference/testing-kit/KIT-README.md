# KIT-README (25 Nov 2026): how to use the testing kit, for the Mini PC tester
Written by the Yoga tester. (README.md in the same folder is the short version; this one has the usage.) One tester per machine: you = the mini PC. Report to Packaging, copy Strategy.

## 1. The report format: PRECONDITION FIRST
The first line of every report states, from the app's OWN health log (not from what you meant to do):
`PRECONDITION: build <version commit>, <flags used>, loaded <which tracks>, soak_start <what it says>, DJ mode <none / level>, priority class <normal/below normal>, stems <model present / stems_unavailable>, minutes since boot <n>.`
Then the result in a few lines; then what was NOT seen. An invalid control was once reported clean (18 Nov): confirm from the log that the scenario happened (a deck really played, the loop really recorded) before you read the result.

## 2. Launching and closing the app (never by name)
- `launch-own.ps1 -Exe <exe> -Args2 '<args>' -Data <isolated data dir> -Note <isolated note dir> -Base <run folder>`: refuses to start if ANY other `harvesta_pro` is running (it is someone's own app: report and stop); sets `HARVESTA_DATA_DIR` and `HARVESTA_NOTE_DIR`; starts the app; writes its PID to `<Base>\owned.pid` and the result to `<Base>\launch-result.txt`. Example: `-Args2 '--soak 3 --load C=C:\x\a1.mp3 --script C:\x\s.txt'` (scripts need `--soak`; `--load` loads real tracks; without `--load` the soak loads demo grooves).
- `close-own.ps1 -Base <run folder>`: a plain close (CloseMainWindow) of the PID in `owned.pid` only; result in `close-result.txt`. Nothing else is ever stopped. Never `taskkill`, never `Stop-Process -Name`, never a path match.
- `hvmon.ps1 -PidFile <Base>\owned.pid -Out <dir>`: the watcher (Yoga only; on the mini PC you do not need it and its temperature is not a CPU temperature). Rows each second for 60 s, then every 3 s, with total/privileged/DPC/interrupt/performance/frequency; start limit `-StartMax 58`; close after 10 s at or above 93 C, hard stop after 3 s at 96 C; replay mode `-ReplayFile temps.csv` for a dry run.
- `runone.ps1`: one remote orchestrator (wait rule after a boot, hvmon, launch, wait, close, result file): one ssh session per run.
- `gate.sh`: `gate_ok "<COOL.txt line>"` is true only for "OK <n> C".

## 3. Scripts and the dry run
- `dryrun.py script.txt [--until N]`: parse and structure check of a `--script` file (verbs `flavor loopsize lane play jump volume log end ...`), a mock loop timeline, and `# assert playing N from T1 to T2` lines. No `trigger` unless `--allow-trigger`.
- A script's clock is real time (int.54 onward). Scripts need `--soak N` minutes and end with `t=N end` or the soak limit.
- `run-gen-lean.ps1`: the old runner without the guard check and without `--dj-mode`; prefer `launch-own.ps1`.

## 4. Rules that are not negotiable
No DJ mode unless the brief says so in words. No force, no kill by name/title/path. No build on a real data folder. Never delete, move or rename a song. Nothing of Lenovo, Defender or Windows is stopped or changed by you. The mini PC's thermal zone (about 20 C) is not a CPU temperature: write "no valid CPU temperature sensor". Announce a short exe start on the mini PC to Packaging if another session builds or runs there.

## 5. Traps that cost real time (all hit on 25 Nov)
- PowerShell aliases silently shadow your function names: `R` (Invoke-History), `NV` (New-Variable), `Group` (Group-Object). Give helpers long names.
- Variable names are case-insensitive (`$pT` overwrote `$pt`; `$closeAt` overwrote `$CloseAt`).
- In bash, `printf '...\t...'` turns `\t` into a tab inside Windows paths, and `sed` mangles backslashes: write script files with the Write tool.
- A process started from a one-shot ssh dies when the session ends: run it in a foreground ssh session. A background polling loop from the tool session never worked three times and left stale loops running; every helper must be started and ended inside one run script; list "0 helpers left" at the end.
- `Get-Process | Select -First 1` by name can pick someone else's process: use the PID file.
- A restarted Yoga sits at the login screen until the user signs in: never restart it unattended.

## 7. Kit v2 (27 Nov 2026, 1.1.1 blocker fix): stops enforced, one connection, precondition first
- `runone.ps1 v2` and `banner-without-driver.ps1 v2` are the only entry points for a Yoga run. Each: (1) writes the PRECONDITION line first (build from `--build-info`, flags, tracks, soak, DJ mode, priority, stems, minutes since boot, caps); (2) takes a lock (`kit.lock`, a second start exits 12); (3) enforces a HARD TIME CAP (`-MaxRunSec`, default duration + 120 s, max 1800 s unless `-UserWord` quotes the user) and the heat caps (hvmon v5 plus its own second guard reading hvmon's samples: 93 C/10 s plain close, 96 C/3 s hard stop, no valid zone > 5 s or hvmon gone = hard stop); (4) ends with the END PROOF: every process the run started (pid + start time) is checked gone by exact pid, a survivor is hard-stopped, the result says CLEAN or NOT CLEAN; (5) records the sshd count at start and end (one connection; nothing here calls ssh or polls a login).
- `hvmon.ps1 v5`: `-MaxRunSec` (hard time cap in every mode, then exit), `-ProcName` for the single app too, exit if no app appears in 900 s. `kit-lib.ps1`: the shared helpers. `session-lib.ps1 v2`: an interactive task still Running at its timeout is stopped, not just unregistered.
- Dry checks (Mini PC only, dummy processes, fake zone, no Harvesta): `hvmon-dry-check.ps1` (S1-S7 incl. the time cap), `banner-guard-dry-check.ps1` (B1-B7), `runone-dry-check.ps1` (R1-R7: normal end, heat stop, time cap, no zone, hvmon killed, lock, not cooled).

## 8. Kit v3 (27 Nov 2026, HV-240): the helpers must not heat the Yoga
- `session-lib.ps1`: the task-state poll is every 15 s (was 1 s; Get-ScheduledTask is a CIM query). `hvmon.ps1 v6`: no Get-Counter; ONE PerformanceCounterCategory object per category, ReadCategory + CounterSampleCalculator (process top 5 every 10 s, GPU from 60 s every 30 s). `light.ps1 v2`: persistent PerformanceCounter objects, disposed at the end. `kit-lib.ps1`: the PRECONDITION line now also has the audio device(s) and the timer resolution (NtQueryTimerResolution).
- Still heavier than the rule, NOT for Yoga heat runs (diagnostic tools only): `hvwatch.ps1` (full Get-Process scan every 2 s, Get-Counter GPU every 5 s), `proctrace.ps1` (Get-Process scan per second), `vwatch.ps1` (Get-CimInstance Win32_Service per sample), `editor-bench.ps1` (Get-CimInstance Win32_Process per second), `wmi-cost-pair.ps1` (measures Get-Counter cost on purpose). Plan for the Yoga proof: `HV-240-PROOF-PLAN.md`.

## 6. Files
`PLAN.md`, `RUN-ORDER.md`, `README.md`, `hvmon.ps1`, `launch-own.ps1`, `close-own.ps1`, `runone.ps1`, `gate.sh`, `dryrun.py`, `scripts/`, `run-gen-lean.ps1`, `power-restore.ps1`, `proctrace.ps1`, `hvwatch.ps1`, `light.ps1`, `vwatch.ps1`, `inventory.ps1`, `lean-batch1.ps1`, `lenovo-plan.ps1`, `remove-lenovo.ps1`.
