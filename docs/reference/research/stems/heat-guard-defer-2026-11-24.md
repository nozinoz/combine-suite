# Heat guard: defer heavy job starts (read-only note, 24 Nov 2026)

Source: heatguard.rs at v1.1-heat-shed 40be8ba2; the int.12 Yoga run C:\HvCapture\gen\hv139i12 (hv139i12.jsonl). No code written, nothing built.

## 1. What the guard sheds today
Levels are added one at a time, in this order (ORDER in heatguard.rs):
1 waveform detail, 2 animation, 3 background library analysis (a running job finishes, no new one starts), 4 background stem separation (a deck's live separation is never shed), 5 stem preview in the browser. Audio is never shed.

Rules (confirmed in `HeatGuard::step`): pressure = 85 C or more for 10 s in a row, OR the clock held back for 10 s, OR battery under 20 % unplugged. First level after 10 s of pressure, then one more per 10 s, except that a temperature already 'FALLING_C' lower than at the last step holds the next level (that step is working). Giving back: under 82 C for 45 s, then one level per 30 s; between 82 and 85 C one level per 180 s of steady or falling temperature.

**Important finding: only level 2 (animation) is wired.** In the 1.1 line the only reader of the level is `apply_to_egui` (animation time) plus the banner and gauge. Nothing calls `is_shed(...)` for waveform detail, background analysis, separation or preview. The queue in stemjobs.rs and the analysis code never look at the level. So levels 1, 3, 4 and 5 are labels today: they would shed nothing even if reached.

## 2. Would deferral have prevented the throttling? (hv139i12 log)
- +11 s: 91 C (start-up spike), guard 0 to 1.
- +60 s: `stems_job: s3 separation started` (05:30:06), at 85-86 C, guard at level 1 (animation not yet even at level 2).
- +71-80 s: 96 C, clock 3476 to 2676 MHz, guard 1 to 2.
The separation is the load that took 85-86 C to 94-96 C in about 10 s (the Yoga was already carrying 4 stem decks and a Loop Deck at 85 C). Holding the start while at or above 85 C would very probably have kept it at 85-86 C: the temperature was flat before the start and rose only after it. I cannot prove the throttle would not have come anyway (4 stem decks + 8 loops alone sit at 85 C), but the step to 96 C follows the start. Deferral is the right lever; shedding level 4 as built would also have been too late, since a level only arrives 10 s per step after pressure and a separation starts in one frame.

## 3. Proposal
- **Signal:** the guard already publishes one byte. Add `pub fn hold_heavy() -> bool` in heatguard.rs: true when the temperature is at or above a start threshold (85 C, i.e. hot_c, read from the same snapshot, no 10 s wait) or the level is 3 or more. Plain atomic read, no lock.
- **Where decided:** `StemJobs::step` in stemjobs.rs already gates starts through `may_start(front_now, any_playing, live_busy)`. Add a fourth input `hot_hold`; a job does not start while it is true. Same flag read by library analysis (the analyse queue start) and Find keys (ui_loops_view.rs start button path) as a second step.
- **Does the live separation of a deck wait?** No: a deck's own live stems are performance (the guard's own rule). The hold applies to background and library jobs, and to a song the user asked for at once only with the override below.
- **User sees:** status line 'Waiting for the processor to cool (88 C) - Start now' with a click that starts the job anyway (override stored for that job only).
- **Risk and cap:** a machine that stays hot would wait forever. Maximum wait 2 min per job, then it starts (the child already paces itself on one thread when heavy). Log `heat_hold` start/end/timeout lines in the health log.
- **Hysteresis:** release under 83 C so a job does not start and stop at the line.

## 4. Size
M. Files: heatguard.rs (hold flag + tests), stemjobs.rs (may_start input, wait timer, status), the analysis queue start in app.rs, ui_loops_view.rs (Find keys hold), status text. Tests: pure `may_start` cases with the hold, the 2-minute timeout and override, hysteresis in HeatGuard, one log test. About 150-250 lines.
Separate and smaller (S): wire levels 1, 3, 4, 5 to their consumers; today they shed nothing, so the status note 'X off' overstates what happens. That wiring is HV-139's open "level hooks" item.
Needs a Yoga re-run of the realistic script to prove it (separation start at 85 C held, temperature stays under 90 C).
