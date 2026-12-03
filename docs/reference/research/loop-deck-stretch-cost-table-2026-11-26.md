# Loop Deck key lock: cost per stretched loop (rig table, 26 Nov 2026)

Author DEV5. Test: `hv_stretchcost_tests::the_stretch_cost_table` on branch `v1.1-rigtable` (commit 2bf86978, test only, not merged; runs only with `HARVESTA_STRETCH_TABLE=1`).

## Method
- Mini PC, release build (`--features asio,stems`), the test exe run alone through the slot wrapper; 149.46 s, started 07:47:13.
- Rig: n loops playing on deck A, deck B silent, `loop_kl_limit` = 16 (so the guard and count limit do not interfere). Each row: blocks with the loops plain, then the master tempo changed +6 % so every loop is stretched (Signalsmith, per lane), blocks timed one by one.
- Columns: mean / p99 per block (ms) plain and stretched; the peak of the first 20 blocks after the change; extra mean per loop = (stretched mean - plain mean) / n.
- Cold start: 7 loops already stretched, the 8th triggered, first 20 blocks after it.

## Table
| Loops | Plain mean/p99 | Stretched mean/p99 | Peak, first 20 blocks after change | Extra mean ms per loop | Note |
|---|---|---|---|---|---|
| 0 | 0.284 / 0.350 | 0.304 / 0.343 | 0.35 | 0.000 | overlapped, rerun pending |
| 1 | 0.324 / 0.410 | 0.535 / 0.882 | 1.88 | 0.231 | overlapped, rerun pending |
| 2 | 0.329 / 0.848 | 0.725 / 1.417 | 3.24 | 0.211 | overlapped, rerun pending |
| 3 | 0.366 / 0.494 | 0.825 / 1.619 | 4.42 | 0.174 | overlapped, rerun pending |
| 4 | 0.387 / 0.585 | 0.901 / 2.212 | 5.66 | 0.149 | |
| 5 | 0.373 / 0.483 | 1.181 / 2.607 | 7.15 | 0.175 | |
| 6 | 0.380 / 0.481 | 1.364 / 2.899 | 5.93 | 0.177 | |
| 7 | 0.379 / 0.556 | 1.345 / 4.336 | 8.57 | 0.149 | |
| 8 | 0.386 / 0.545 | 1.528 / 3.436 | 7.87 | 0.153 | |

## Overlap caveat
DEV4's compile ran on the Mini PC from 07:47:25 to about 07:48 (30-40 s, killed by DEV4). The test does not timestamp rows, so rows are placed by proportion of the 149 s: rows 0-3 are marked overlapped (rows 0-1 show no outliers, but by rule they are inside the window); rows 4-8 and the cold-start checks ran after it. Rows 0-3 are to be rerun alone.

## Cold start (7 warm loops, 8th triggered; three runs)
Peak of the first 20 blocks: 3.42 ms (block 8), 2.55 ms (block 1), 2.99 ms (block 8). Warm mean 1.47 / 1.29 / 1.25 ms, warm p99 3.2 / 7.5 / 2.8 ms. No cold-start spike beyond the steady change peaks.

## Reading
- Steady cost is about 0.15-0.23 ms mean per stretched loop; 8 loops cost about 1.5 ms mean per block.
- The guard's earlier "about 1 ms per stretched loop" is the per-second MAX seen in the health log, not the mean. The mean is about a fifth of it.
- What does grow about 1 ms per loop is the PEAK right after a tempo change (6 loops 5.9 ms, 8 loops 7.9 ms): the stretchers all re-lock in the same blocks.
- Consequence for the count limit (default 6): judged on the per-second max the cost per loop is ~1 ms; on the mean it is far lower. The choice (keep 6 / 4 / 3) stays the user's, with the Yoga 4/5/6 runs.
