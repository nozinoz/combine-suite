# HV-227 step one: wall-clock tests and what each needs

Written 25 Nov 2026 by DEV2 for Strategy and Packaging. Reading only (no cargo run, no code changed). Code at v1.1-candidate-stage 7a6d7583; line numbers are at that tip (`app/src/...`). Source of the list: DEV3's ~20 tests.

**The rule behind the table.** A test that asserts an UPPER bound on wall time ("returns within 250 ms") fails on a busy machine (the full suite at 10+ minutes, the Yoga, a CPU-loaded laptop) and says nothing about correctness. A LOWER bound ("waited at least 100 ms") cannot fail from load; it only costs real time. The model is `forty_seconds_at_48_khz_resample` (stems.rs:3174 correctness, no clock, in the unit suite; stems.rs:3188 `#[ignore]`d speed gate, median of 3, run by hand or by the candidate gate).

**Three outcomes per test:**
- **INJECTED**: already runs on a fake clock; nothing to change.
- **SPLIT**: correctness stays in the unit suite with no clock and no upper wall bound; the timing assertion moves to an `#[ignore]`d candidate-gate test, median of 3, same naming style (`..._speed_median_of_three_under_...`).
- **KEEP**: only a lower bound or a hang guard (generous timeout that only fires when something is stuck); no flake from load. A one-line widening where the guard is tight.

| # | Test | file:line | Clock today | Upper-bound risk | Outcome and the change (one line) |
|---|---|---|---|---|---|
| 1 | a_teardown_that_never_returns_is_left_behind_and_the_reopen_still_works | audio.rs:3931 | real: `teardown_wait` 100 ms, `waited >= 100 ms && < 1 s` (3948-3952); polling with real sleep (3970-3974) | yes, `< 1 s` | SPLIT: set `teardown_wait` to 1 ms, assert only "left behind, reopen works, teardown noticed later"; move the `100 ms <= waited < 1 s` check to an ignored gate |
| 2 | a_device_that_comes_back_after_several_tries_is_picked_up | audio.rs:3983 | injected: the supervisor is stepped with a virtual `t` (3993-4025); asserts are on virtual time | no | INJECTED: no change (the `t0 = Instant::now()` is only the origin of the virtual clock) |
| 3 | an_unplugged_db2_is_waited_for_without_a_reset_and_plays_again_once_back | audio.rs:4197 | injected: virtual `t` (4209-4267) | no (the `unix_ms` store at 4254 is written, not compared with wall time) | INJECTED: no change |
| 4 | a_stuck_db2_start_is_heard_within_2_s | audio.rs:4316 | injected: "under 2 s of the fake clock" (4318) | no | INJECTED: no change |
| 5 | a_first_open_that_fails_is_tried_again_until_it_works | audio.rs:5112 | injected: `until_back` on virtual time (5131-5134) | no | INJECTED: no change |
| 6 | the_supervisor_thread_gets_the_sound_back_soon_after_the_device_is_free | audio.rs:5230 | REAL: the loop on its own thread and the wall clock by design (5231); `took <= RETRY_PRESENT_MAX + 300 ms` (5259); 10 s hang guards (5241-5255) | yes, +300 ms slack | SPLIT: unit test asserts only "tries >= 5, then it opens once the device is free" (hang guards stay); the `took <= ...` bound becomes an ignored gate, median of 3 |
| 7 | saving_on_the_worker_thread_returns_at_once_and_everything_arrives | loop_store.rs:894 | real: `queued_in < 250 ms` for a 42 MB loop (898-906) | yes | SPLIT: unit test keeps "everything arrives, no error, name and frames right"; replace the clock with a structural proof: hold the worker on a gate, `save` must return while the worker is still held, then release; the 250 ms bound becomes an ignored gate |
| 8 | each_item_is_timed_and_the_slow_one_named | pregig.rs:1628 | real: probes sleep ~1.6 s (`slow_power`); asserts `r.took` 1.6-2.4 s, items `< 500 ms`, `>= 1 s` (1657-1661) | yes (`< 2400 ms`, `< 500 ms`) | SPLIT: give `run_with` a time source (or let the probes return their own `took`) so the unit test checks naming, levels, the line count and the " s)" format with fake durations; the real 1.6-2.4 s window becomes an ignored gate |
| 9 | render_completes_while_the_ui_holds_its_engine | rt.rs:1622 | real: 200 callbacks timed; `took < 2300 ms` (1637-1646); 20 s hang guard (1644) | yes | SPLIT: keep the 20 s `recv_timeout` (it proves the audio thread was not blocked) and the position asserts; the `< 2300 ms` (real-time ratio) becomes an ignored gate |
| 10 | an_update_start_waits_for_the_old_copy_to_exit | single.rs:264 (windows) | real: closer sleeps 400 ms; `300 ms <= elapsed < 4 s` (268-280) | `< 4 s` only | SPLIT: drop the upper bound (keep "second starts after first is dropped", `raised == 0`, lower bound `>= 300 ms` is safe); the upper bound is not needed for correctness |
| 11 | separation_waits_while_a_deck_plays | stems.rs:2259 | real: `elapsed >= PAUSE_POLL * 2` (2270-2273) | no (lower bound only) | KEEP: no change |
| 12 | the_pacer_sleeps_only_when_slow | stems.rs:2804 | real: 120 ms sleeps; `< 60 ms` at full pace, `>= 90 ms` slow (2808-2817) | yes, `< 60 ms` | SPLIT: make the wait a pure function (`pace_wait(segment_took, mode) -> Duration`) and assert 0 and about 120 ms on values; the actual `thread::sleep` is one call |
| 13 | forty_seconds_at_48_khz_resample_to_the_right_length | stems.rs:3174 | none (correctness only) | no | DONE already: the model |
| 14 | forty_seconds_at_48_khz_resample_speed_median_of_three_under_4_s | stems.rs:3188 | `#[ignore]`, median of 3 (3192-3199) | gate by design | DONE already: the model |
| 15 | a_precomputed_stripe_is_in_the_cache_for_the_first_frame | stripe.rs:394 | real: `< 50 ms` (399-403) | yes | SPLIT: the proof is already `is_cached` and `Arc::ptr_eq` (397-402); delete the clock assert from the unit test; keep a `< 50 ms` ignored gate if wanted |
| 16 | a_cancel_the_driver_never_completes_is_given_up_after_the_wait_and_its_buffers_are_leaked | x1.rs:2968 | real: `cancel_within(0, 50)`; `40 ms <= took < 900 ms` (2974-2977) | `< 900 ms` | SPLIT: keep the lower bound (>= 40 ms: it did wait) and every correctness assert; drop the `< 900 ms` (or make it `< 20 x timeout`) |
| 17 | a_cancel_the_driver_completes_returns_at_once | x1.rs:2988 | real: `elapsed < 500 ms` with a 5000 ms timeout (2994-2996) | yes | SPLIT: the event is already signalled, so the proof is "true, not pending, nothing leaked"; make the bound relative (`< timeout / 2`, 2500 ms) or move it to the gate |
| 18 | unplug_and_replug_reconnects | x1.rs:3694 | real scan thread, 5 ms tick, 5 s hang guards (3705-3735) | no assertion on duration, only hang guards | KEEP: widen the 5 s guards to 30 s; no timing assert |
| 19 | request_reconnect_reopens_the_unit | x1.rs:4101 | 5 s hang guards; one negative wait `recv_timeout(100 ms).is_err()` (4108) | the negative wait can only pass late, never fail from load | KEEP: widen the 5 s guards to 30 s |
| 20 | led_test_lights_everything_for_a_second | x1.rs:4118 | real: `900 ms <= took < 2500 ms` (4132-4138) | yes, `< 2500 ms` | SPLIT: unit test asserts "all LEDs 127, then back to the normal frame" with only the hang guard; the "about a second" window is an ignored gate (or the duration is a constant asserted by value) |
| 21 | wait_until (helper) | x1.rs:4179 | 5 s hang guard, 2 ms polling | no duration assert | KEEP: widen to 30 s in the one helper (also the guards in 18, 19 and the local `wait_for` closures at x1.rs:3705, 4124) |
| 22 | units_found_together_open_one_after_the_other (the stagger test) | x1.rs:4262-4283 (assert at 4282) | real: `t[1] - t[0] >= STAGGER - 50 ms` | no (lower bound) | KEEP: no change; widening of `wait_until` covers it |

**Count:** 22 rows (DEV3's list gave ~20). INJECTED 4 (rows 2-5); DONE 2 (13-14); KEEP 5 (11, 18, 19, 21, 22); SPLIT 11 (1, 6, 7, 8, 9, 10, 12, 15, 16, 17, 20).

## Proposed conversion (step two, not started)

Branch `v1.1-hv227-wallclock` off origin/v1.1-candidate-stage 7a6d7583, small commits in this order (each touches one file, so DEV5's HV-230 on audio.rs/health.rs conflicts at most with commit 1):
1. x1.rs: rows 16, 17, 20, 18, 19, 21 (one file; widening of `wait_until` and the guards).
2. stems.rs: row 12 (pure `pace_wait`).
3. loop_store.rs: row 7 (gate on the worker).
4. stripe.rs, single.rs, rt.rs: rows 15, 10, 9.
5. pregig.rs: row 8 (time source for `run_with`; the largest edit, touches product code by one parameter).
6. audio.rs: rows 1 and 6 (last, because DEV5's HV-230 owns this file first).

Each commit: fast subset on its module, then ONE full suite per tip; no build; the ignored gate tests are named `..._speed_median_of_three_under_...` or `..._within_...` and listed in one place (a comment block in `test-tiers.md` is the candidate gate's job, not done here). Run-time cost of the product: none (all in `#[cfg(test)]` except rows 8 and 12, which add one parameter and one pure function with no cost when not tested).

## Not checked

Nothing was run. The bodies of rows 2-5 were read only for their clock use (the fake clock is visible in the asserts and in `until_back`); I did not trace that every internal wait inside them is virtual. Row 8's change depends on how `run_with` takes its time; I read the test, not `run_with`.
