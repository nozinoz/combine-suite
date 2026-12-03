# Heat: slope-based options for a new separation (read-only note, 24 Nov 2026)

Strategy's widening of heat-guard-preempt-2026-11-24.md. No code, no branch.

## Data, and its limits
- **temp.csv for hv139i12/i13/i14 does not exist** under C:\HvCapture\gen (those folders hold only the health jsonl and summary.txt). Numbers below come from: hv139i8/temp.csv (7 s samples, an 8-thread load run), the guard and stems lines of the hv139i12/13/14 jsonl, and the 3 s samples Packaging quoted for i14. Nothing here is a new measurement.
- **Baseline, decks and loops with nothing separating** (i8): 76-79 C steady for 4 minutes (23:26-23:30). i14 the same: 79 C steady after the 91 C start-up spike at +12 s (91 C at 06:54:09, back to 79 C at 06:55:49).
- **Heat step of a full-core burst** (i8 load8, 7 s samples): 76 C, then 91 C (+15 in 7 s), 97 C (+6 in 7 s, peak), and 14 s after the load ended 88, 86, 82, 80 C. So a burst adds about 15-20 C in 10 s and the machine gives back 9 C in 7 s once it stops: the temperature follows the load within seconds. That fall is why a short pause is an effective brake.
- **i12 and i14 separation starts** (jsonl): i12 separation at 05:30:06 with the Yoga at 85-86 C, 96 C and 3476 to 2676 MHz at 05:30:21 (15 s). i14: 79 C, separation at 06:56:59, 81/84/90/96 C in 9 s (3 s steps: +2, +3, +6, +6), no level change, no hold. In i13 the job started at 06:15:30 and the run ended 11 s later (no guard line).
- The guard samples every 2 s: it sees at most 3-4 readings between the job start and 96 C.

## 1. Thread ramp for a new separation
Start with 1-2 threads, add one every N s while the slope is flat or falling, hold or drop one when the slope exceeds X C per 5 s.
- **Problem:** the child's ONNX/OpenVINO session fixes its thread count when it opens (stems.rs; the Pacer exists because threads cannot change later). A ramp means closing and reopening the session per step (model re-warm, several seconds each) or running several sessions. It is not a small change. M-L, high risk.
- Cost: with 1 thread of 4-8 the job takes roughly 4-8 times as long at the start; the ramp averages maybe 2-3 times a full run. Full standard speed measured earlier: 47-52 s per minute of song (a 3:15 song about 10 min); so a ramped run is about 20-30 min for that song. (Estimate, unmeasured.)

## 2. Lower thread priority and a cap on threads while decks play
- Priority is already below-normal. It gives the decks scheduling right of way but draws the same power: it does not lower temperature. No gain.
- A cap while decks play exists: `--share-half` (half the physical cores) for a user-asked song. A tighter cap (quarter) is the same session-open change as above (child flag, slower job): M. Useful only as a second step.

## 3. Duty-cycling: pause the job when the temperature rises fast
- **Fits the existing protocol.** The child already takes `idle`/`play` and `slow`/`full` lines at any time and its Pacer sleeps as long as each segment took (half duty in `slow`). A pause costs no session change.
- Response time is one segment of work (a second of output per piece, `threads` pieces per wave, seconds). With the data above (+15 C in 7 s from a full burst, -9 C in 7 s once stopped), a pause of 5-10 s every time the slope rule fires should hold the peak near the point where the rule fired.
- Cost: separation time rises by the fraction of time paused; at a steady half duty about 2x (3:15 song: about 20 min); the status line already says "Stems: ... paused/waits".
- **Size: S.** A pure governor `fn decide(history: &[(f64 secs, f32 temp)], state) -> {Full, Slow, Pause}` in heatguard.rs, applied by `StemJobs::step` through the existing lines; tests on the pure fn with the i14 series (79, 81, 84, 90, 96).

## 4. Slope-based guard rule (rise over 8 C in 5 s = pressure at once)
- On the i14 series (3 s steps +2, +3, +6, +6): 8 C in 5 s is first reached at about 90 C (81 to 90 in 6 s), 6 C before the 96 C peak. As a SHED rule (levels step every 10 s) that is too late; as a trigger of the pause/slow governor in (3) it is early enough to cap the peak, because a pause shows its effect within seconds. A lower threshold (5 C in 5 s, or "above 75 C and rising 3 C in 3 s") would act at about 84 C. The start-up spike (91 C at +12 s, back to 79 C) would fire it once at app start: harmless if the response is a short pause of a job that is not running, but it must not shed levels.
- Size: S, same pure core. Keep it separate from level stepping (the levels are slow and visible; the governor is fast and only touches the separation).

## 5. Cost to separation time and what the user sees
| option | separation time | the user sees | size |
|---|---|---|---|
| start in `slow` while a deck plays (previous note) | about 2x | nothing (status unchanged) | S |
| slope governor (pause on fast rise) | 1.1-2x, only while hot | the status line "paused: processor warming" | S |
| thread ramp | about 2-3x for the first minutes | slow start | M-L |
| thread cap quarter | about 2-4x | slower always while decks play | M |
Instant tier (the rough pass) is light and not part of this; Full is the one that heats.

## Recommendation (no verdict)
The smallest option with a unit-testable core that should keep 4 stem decks + a separation + 8 loops under 93 C: the slope governor (3+4) plus `slow` from the first segment while a deck plays. One pure function `decide(history, state)` in heatguard.rs; the child protocol already carries the commands; no session change; hold_heavy and the level wiring stay as they are. Expectation (unverified): from 79 C a half-duty, half-core separation adds about 6-8 C, ending near 87 C, and a 5 C per 5 s slope rule pauses it before 90 C. Verify with one Yoga run of the realistic script on a build that has it; the temp.csv for that run should be saved with the jsonl.
