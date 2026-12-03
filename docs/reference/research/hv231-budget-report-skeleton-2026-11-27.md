# HV-231 budget measurement: report skeleton (DEV5, filled after the slot)

Machine: Mini PC, release, `--features asio,stems`, test exe run directly, one slot, nothing else running. Rig: `hv231_tests::rig_with(8, ..)` = two Loop Decks x 8 loops at 124 BPM, 480-frame blocks, limit out of the way; clock +6 % (also +2 %); per run: first 20 blocks after the change (peak), then 400 blocks (mean, p99). Median of 3 runs per row. Same rig for every row; env switches per row.

| Row | Build/switch | Mean ms | p99 ms | Peak first 20 ms | Primes | Notes |
|---|---|---|---|---|---|---|
| 0 | 16 plain (clock tempo) | | | | | reference 0.69 |
| 1 | int.63 per-loop (HARVESTA_LOOP_SHARED=0) | | | | | reference 3.6 / 8.1 / 22 |
| 2 | shared, no B (SPLIT=0), summed only (INSTANT=0) | | | | | |
| 3 | shared + B, summed only (INSTANT=0) | | | | | budget: mean <= 1.0, peak <= 4 |
| 4 | shared + B + fallback (default) | | | | | |
| 5 | fallback event: one loop stopped by hand | | | one extra prime: | | cost of the gesture |

Hand-gesture latency (test 7 and 7b): instant stop, summed path ms / beats at 124 BPM (484 ms): __ / __; with B: __ / __; fallback: __ / __. Mute and level: same measure, by the first block below a floor.

Verdict lines: mean vs 1.0 (1.0-1.3 report to Strategy; above 1.3 stop); peak vs 4; int.63-path tests (hv230, hv230s2, loopdeck, looprec) counts; new tests 1-8 results; test 2 residual dB; anything not run.
