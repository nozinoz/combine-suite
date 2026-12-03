# HV-240 design note (release 1.1.1, HV-240 only)

Branch `hv240-heat-brake` from 5e0a0505 (v1.1.0 release). Read at that commit: heatguard.rs, livestems.rs, stems.rs (Pacer), app.rs (`job.set_slow(heavy)`), stemjobs.rs.

## The fault
A deck's live HT-Demucs pass has no heat input. The heat guard's fast brake (`heatguard::slope_pause()`: rise of 5 C within 5 s, or 90 C or more; resume at 86 C after 6 s, 30 s at most, then a 30 s rest) is read only by the BACKGROUND job (stemjobs.rs). The guard's levels need 85 C held 10 s and never shed a deck's live pass ("performance is never shed"). Yoga, 26 Nov: 82 -> 96 C in about 15 s from one live pass.

## What triggers the brake
Exactly the signal that already exists and is already tested: `heatguard::slope_pause()` (rise of 5 C or more in 5 s, or 90 C or more, with its own resume and rest rules), OR the heat guard at level 1 or higher (`heatguard::shed_level() >= 1`, 85 C held 10 s). No new sensor, no new threshold, no new thread.

## What it does
It slows the live pass to half pace, using the pacer that already exists for the heavy case (three Stem Decks): `job.set_slow(heavy || heat_brake)` for decks' live jobs and the detached ones. The child sleeps as long as each segment took, so its two cores run about half the time. It never pauses the pass and never stops it: the stems still arrive, later, and the windows still go from the playhead on. Rough stems and the deck's audio are untouched (the audio thread is not involved; the pacer lives in the child). When the brake ends the pass goes back to full pace.

## Default
ON. No new setting (a rule of the guard, like the background job's). Question for Packaging: the "never shed" design note in heatguard.rs says the live pass is never slowed; slowing it (not stopping it) is the change the user approved as 1.1.1. I will correct that comment and the test that asserts livestems.rs never contains `slope_pause` (stemjobs.rs:1019).

## How it shows
Health log, one line per change: `live_stems_pace` "slowed for heat: 94 C (slope rule / guard level 1)" and "full pace again: 84 C". The existing heat gauge and banner are unchanged. No new UI.

## Wording test first
A test that the two log lines name the cause and the temperature in plain words and contain no row id (HV-148 rule), plus a pure function `live_pace(heavy, slope_pause, level) -> Option<Why>` tested for: heavy alone, slope alone, level 1 alone, none, and that the level 0 / no-reading case never slows.

## Efficiency line (efficiency-first rule)
Cost of the code: one boolean OR per frame in the app loop, one health line per change; no thread, no allocation. Effect: while braked the pass takes up to about 2x as long (stems later; the rough stems cover the gap) and its two cores run about half the time, so heat production from the pass roughly halves. Measured zone effect: NOT yet known; the Yoga acceptance run (cool start, stated ceiling, audio clean) is Packaging's and the tester's, under the kit rules.

## Not in 1.1.1
HV-241 (start-up spike, 25-40 C in 10 s, cause unknown, no measurement) is a different problem with no fix to build; "plus start-up spike" in the brief: I take it as NOT in this release unless Packaging says otherwise.
