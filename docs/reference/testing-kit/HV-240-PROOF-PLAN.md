# HV-240 Yoga proof PLAN (27 Nov 2026) - NOT STARTED. Run only when Packaging says go, with the user present, by the Yoga tester (one connection, runone v2 / hvmon v6).

Question: do the kit's own helpers still heat the idle Yoga (55 -> 76 C seen with per-second Get-ScheduledTask and Get-Counter polling)? Fixes under test: session task poll 15 s (was 1 s); hvmon uses persistent PerformanceCounter objects, no Get-Counter; light.ps1 persistent counters.

## Before (user, 2 min)
Yoga signed in, on power, nothing else open, lid open, the DJ power mode as already set for tests, 1.1 installed by the user. The user does not touch it during phases A-C. Tester starts from a cold-ish Yoga: zone under 58 C (the kit's gate waits up to 20 min; that wait is not part of the 45 min below).

## Phases (about 45 min of run time, inside the 60 min engine soak cap; hard cap 50 min enforced by -MaxRunSec)
A. IDLE BASELINE, 10 min: hvmon alone (-NoApp, 1 s rows, persistent counters). Measure: zone temperature start/end/slope, hvmon CPU (its own TotalProcessorTime).
B. HELPER LOAD, 10 min: hvmon plus one real launch-own / close-own cycle of a harmless interactive task (the dummy task of the dry check, NOT Harvesta) every 3 min (3 cycles), poll interval 15 s. Measure the same.
C. APP RUN, 15 min: runone v2 with the installed 1.1 exe, `--soak 15` demo grooves, no DJ mode, hard cap 20 min. Measure: zone start/max/end, the app's own health log (precondition check), hvmon CPU.
Precondition line first in every result file: build, flags, tracks, soak, DJ mode, stems, minutes since boot, audio device, timer resolution, caps.

## What is measured
Zone temperature per second (hvmon samp.csv), hvmon and tester CPU seconds, sshd count at start and end (one connection), END PROOF (CLEAN, pids gone), GUARD EVENTS.

## Pass
B zone rise over A under 3 C after 10 min; hvmon CPU under 2 % of one core in A and B (Mini PC dry check: 1.5 %); no heat stop and no time cap fired; END PROOF CLEAN in every phase; sshd count equal at start and end.

## Stop conditions (all enforced by the kit, no human polling)
93 C held 10 s plain close; 96 C held 3 s hard stop; no valid zone over 5 s = fail closed; hard time cap per phase (A 12 min, B 12 min, C 20 min); lock (second start refused, exit 12). The user can also say stop: tester writes SAMP-STOP and runs the END PROOF.

## What the user must do while present
Stay with the Yoga; say if the fan gets loud, the case feels hot or anything pops up; do not start or close programs; do not sign out or sleep it; afterwards confirm it is idle and tell the tester to remove the kit's temp folder.

## Not covered
Real 3 h gig heat; other machines; any DB2 or audio-interface test.
