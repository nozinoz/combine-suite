# NOTE: the blind guard on 26 Nov and what changed (Test - Yoga, desk, 27 Nov; nothing run)

## What failed (26 Nov, banner run, Yoga, int.63, "without model" shots)
Six app launches in a row each spiked the zone from about 54 C to 79-96 C within 10 s (peak 96 C held about 6 s at 15:29:37-43; 89 s at or above 85 C in all). The user's rule is hard stop at 96 C held 3 s. It was NOT enforced, for four reasons:
1. **hvmon -NoApp had no pid to act on.** The banner driver ran hvmon in `-NoApp` (trace only); the screenshot launches had no pid file, so the 93/96 C rules could not close anything.
2. **WMI zone read returned -1.** The script's own per-case "stop at 93 C" read the zone with WMI MSAcpi_ThermalZoneTemperature in the user's session (not admin); every value was -1, so the check never fired and nobody noticed (the log said "zone -1 C").
3. **No cool-down gate between launches.** Only one gate at the start; each next launch started from 76-84 C.
4. **The 90 s start-up ignore window also covered the hard stop.** hvmon v3 acted only in state "running" (after the first 90 s of an app); in a short launch (8-15 s) the whole life of the process was inside the ignore window.
(The earlier live run, 15:21:03, WAS guarded: hvmon hard-stopped pid 7232 at 96 C held 3 s. That was the guard working.)

## What changed (kit commits listed in the report to Packaging)
- **hvmon v4** (`hvmon.ps1`): (A) the hard stop applies from the FIRST SECOND in every mode; only the plain close (93 C/10 s) keeps the start-up window, and only in single-app mode; in multi-pid mode both apply from the first second. (B) new multi-pid mode `-PidsFile` (one pid per line, own pids only, process name `-ProcName`): hvmon re-reads it every second and acts on every live listed pid, also with `-NoApp`, and keeps watching after a stop. (C) FAIL CLOSED: no valid zone (empty, non-number, sensor failure) for more than 5 s while owned pids are alive = event "NO VALID ZONE ... FAIL CLOSED" and a hard stop. (D) `-FakeZoneFile` (test only): zone from a file. (E) the zone is read only from the Thermal Zone Information counters; everything else reads hvmon's samp.csv (newest row under 5 s old).
- **banner-without.ps1 v2** + driver: hvmon runs with `-PidsFile`; every launched pid is appended to it; the script itself reads the zone only from samp.csv (valid only if under 5 s old and 20-120 C; else REFUSE/STOP exit 5), waits under 58 C for 20 s before EVERY launch (max 10 min), and also stops its own child at 96 C/3 s and 93 C/10 s (second guard).
- **hvmon-dry-check.ps1**: the dry check below.

## The rules in every phase (exact)
| Phase | Hard stop 96 C / 3 s | Plain close 93 C / 10 s | No valid zone > 5 s |
|---|---|---|---|
| Before the app (gate) | n/a (nothing owned) | n/a | NOT COOLED, nothing starts |
| First 90 s of a single app | APPLIES (from the first second) | ignored (start-up window, logged) | hard stop (fail closed) |
| After 90 s, single app | applies | applies | hard stop |
| Multi-pid mode (-PidsFile), any time | applies from the first second | applies from the first second | hard stop |
The start limit stays 58 C (live zone held); at most 3 heavy runs and 15 min at or above 85 C per day.

## What the dry check proves (and does NOT)
`hvmon-dry-check.ps1` (dummy powershell processes, fake zone file, no Harvesta, no Yoga): S1 80 C stops nothing; S3 a 2 s spike at 97 C stops nothing; S2 97 C kills a newly listed dummy within seconds (no ignore window); S4 94 C for 10 s logs a PLAIN CLOSE for the own pid; S5 empty zone for over 5 s = FAIL CLOSED, dummy stopped; S6 an unlisted pid is never touched. It does NOT prove the real thermal counters on the Yoga, that CloseMainWindow closes a real Harvesta window, or the hot-launch behaviour of the real app. STATUS: written and parse-checked at the desk; NOT yet run (waiting for the Mini PC tester). No Yoga launch of any kind until Strategy lifts the ban.

## Addendum (27 Nov, same day): task limit and the second dry check
- **Task limit (10 min of session-lib's interactive task):** NOT raised. `banner-without.ps1` now takes `-First/-Count` and `-RunRoot`; the driver runs the six cases as TWO tasks of three cases, sharing one run-stamped folder, and stops at the first stop/refusal found in the log (`banner-without-log.txt`). Each chunk still has its own cool-down gate before every launch.
- **Normal app mode (hvmon, single app, runone):** the rules are the first two rows of the table above. The hard stop (96 C/3 s) applies from the first second after the app starts (code: `hvmon.ps1`, `if ($t -ge $HardAt) { ... }` without the old `$state -eq 'running'` condition); only the plain close keeps the `IgnoreSec` window. Both the normal mode and the multi-pid/-NoApp mode fail closed on an invalid zone for more than 5 s while owned pids are alive.
- **Dry check 2: `banner-guard-dry-check.ps1`** (Mini PC tester; fake samp.csv written by a background writer + a sleeping dummy process, no Harvesta): B1 stale samp refused (exit 5), B2 a -1 row refused, B3 a text row refused, B4 the cool-down gate waits at 75 C then launches and the dummy ends by itself, B5 97 C hard-stops the own dummy in a few seconds (exit 7), B6 94 C held logs the plain close (the hidden dummy has no window: the 15 s fallback then hard-stops it), B7 a zone that goes stale mid-run stops the own dummy. Together with `hvmon-dry-check.ps1` (hvmon's own logic) this covers: stop at 96 C/3 s, stop at 93 C/10 s, refuse on stale/-1, gate waiting. STATUS: both dry checks written and parse-checked at the desk, NOT yet run; Yoga use stays banned until they pass on the Mini PC and Strategy lifts it.
