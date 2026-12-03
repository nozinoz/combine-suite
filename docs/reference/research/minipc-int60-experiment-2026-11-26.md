# Mini PC tester: int.60 peak experiment (Strategy), 26 Nov 2026 00:18-00:42
Same exe f8192c6a sha256 f18354732912e2c9fc2a12a0b8f602513eb663d16284a0a7e2515554e98610e8, WASAPI Plantronics 48 kHz, isolated data, no DJ mode; 8-min soaks; no sampler of mine ran beside the app (no hvmon, no Get-Process loop; only a blocking WaitForExit); process lists before/after in C:\HvCapture\mt\exp-*\procs-*.txt. exp-a = rep6-noloops (decks C,D, no loops); exp-b and exp-c = rep6-follow (16/12/8 loops, loopkey off), identical conditions.
~~~
=== exp-a [whole run]: seconds 480, cb_max median 0.85 p95 3.28 max 5.59 ms; seconds over 4 ms: 6; gaps(s) of consecutive over-4 seconds: 73,142,10,14,19; exactly 3 s apart: 0
=== exp-a [from t=175 (loops steady / sources ended)]: seconds 305, cb_max median 1.13 p95 3.55 max 5.59 ms; seconds over 4 ms: 6; gaps(s) of consecutive over-4 seconds: 73,142,10,14,19; exactly 3 s apart: 0
sections for the over-4 ms seconds (callback_marks line within +-1 s):
  00:21:36 max 4.091 : no callback_marks line within 1 s
  00:22:49 max 4.598 : no callback_marks line within 1 s
  00:25:11 max 5.594 : marks slowest 5.59 ms; loops/mixer and effects 5.47 ms
  00:25:21 max 4.609 : no callback_marks line within 1 s
  00:25:35 max 5.426 : marks slowest 5.41 ms; loops/mixer and effects 0.18 ms
  00:25:54 max 4.829 : no callback_marks line within 1 s
=== exp-b [whole run]: seconds 480, cb_max median 2.80 p95 4.45 max 6.71 ms; seconds over 4 ms: 47; gaps(s) of consecutive over-4 seconds: 23,25,9,12,3,3,4,9,17,9,20,3,17,2,3,2,10,3,16,6,20,7,3,2,2,5,12,13,4,6,7,4,2,2,2,5,18,5,26,43,7,8,30,5,2,1; exactly 3 s apart: 6
=== exp-b [from t=175 (loops steady / sources ended)]: seconds 305, cb_max median 2.79 p95 4.56 max 6.71 ms; seconds over 4 ms: 34; gaps(s) of consecutive over-4 seconds: 2,3,2,10,3,16,6,20,7,3,2,2,5,12,13,4,6,7,4,2,2,2,5,18,5,26,43,7,8,30,5,2,1; exactly 3 s apart: 3
sections for the over-4 ms seconds (callback_marks line within +-1 s):
  00:26:39 max 5.695 : marks slowest 5.69 ms; loops/mixer and effects 5.55 ms
  00:27:02 max 4.061 : no callback_marks line within 1 s
  00:27:27 max 5.647 : marks slowest 5.64 ms; loops/mixer and effects 5.37 ms
  00:27:36 max 4.120 : no callback_marks line within 1 s
  00:27:48 max 4.285 : no callback_marks line within 1 s
  00:27:51 max 4.293 : no callback_marks line within 1 s
  00:27:54 max 4.023 : no callback_marks line within 1 s
  00:27:58 max 4.496 : no callback_marks line within 1 s
  00:28:07 max 4.299 : no callback_marks line within 1 s
  00:28:24 max 4.453 : no callback_marks line within 1 s
  00:28:33 max 4.452 : no callback_marks line within 1 s
  00:28:53 max 4.169 : no callback_marks line within 1 s
  00:28:56 max 5.358 : marks slowest 5.35 ms; loops/mixer and effects 4.97 ms
  00:29:13 max 4.746 : no callback_marks line within 1 s
  00:29:15 max 4.607 : no callback_marks line within 1 s
  00:29:18 max 4.654 : no callback_marks line within 1 s
  00:29:20 max 4.214 : no callback_marks line within 1 s
  00:29:30 max 4.509 : no callback_marks line within 1 s
  00:29:33 max 4.342 : no callback_marks line within 1 s
  00:29:49 max 5.130 : marks slowest 5.13 ms; loops/mixer and effects 4.79 ms
  00:29:55 max 4.273 : no callback_marks line within 1 s
  00:30:15 max 4.189 : no callback_marks line within 1 s
  00:30:22 max 5.554 : marks slowest 5.55 ms; loops/mixer and effects 5.21 ms
  00:30:25 max 4.602 : no callback_marks line within 1 s
  00:30:27 max 5.040 : marks slowest 5.04 ms; loops/mixer and effects 4.79 ms
  00:30:29 max 6.348 : marks slowest 6.34 ms; loops/mixer and effects 6.02 ms
  00:30:34 max 6.713 : marks slowest 6.71 ms; loops/mixer and effects 6.44 ms
  00:30:46 max 4.284 : no callback_marks line within 1 s
  00:30:59 max 4.556 : no callback_marks line within 1 s
  00:31:03 max 5.006 : marks slowest 5.00 ms; loops/mixer and effects 0.21 ms
  00:31:09 max 5.072 : marks slowest 5.07 ms; loops/mixer and effects 4.71 ms
  00:31:16 max 4.192 : no callback_marks line within 1 s
  00:31:20 max 4.306 : no callback_marks line within 1 s
  00:31:22 max 4.158 : no callback_marks line within 1 s
  00:31:24 max 4.839 : no callback_marks line within 1 s
  00:31:26 max 4.096 : no callback_marks line within 1 s
  00:31:31 max 4.381 : no callback_marks line within 1 s
  00:31:49 max 4.764 : no callback_marks line within 1 s
  00:31:54 max 5.859 : marks slowest 5.86 ms; loops/mixer and effects 5.58 ms
  00:32:20 max 4.564 : no callback_marks line within 1 s
  00:33:03 max 4.603 : no callback_marks line within 1 s
  00:33:10 max 4.666 : no callback_marks line within 1 s
  00:33:18 max 4.276 : no callback_marks line within 1 s
  00:33:48 max 4.018 : no callback_marks line within 1 s
  00:33:53 max 4.387 : no callback_marks line within 1 s
  00:33:55 max 4.247 : no callback_marks line within 1 s
  00:33:56 max 4.538 : no callback_marks line within 1 s
=== exp-c [whole run]: seconds 480, cb_max median 2.76 p95 4.51 max 8.29 ms; seconds over 4 ms: 41; gaps(s) of consecutive over-4 seconds: 21,12,2,8,2,10,9,1,1,5,2,6,3,1,16,25,5,1,9,7,3,1,3,10,2,3,1,14,5,6,26,6,10,11,30,16,17,15,27,80; exactly 3 s apart: 4
=== exp-c [from t=175 (loops steady / sources ended)]: seconds 305, cb_max median 2.75 p95 4.34 max 7.99 ms; seconds over 4 ms: 22; gaps(s) of consecutive over-4 seconds: 7,3,1,3,10,2,3,1,14,5,6,26,6,10,11,30,16,17,15,27,80; exactly 3 s apart: 3
sections for the over-4 ms seconds (callback_marks line within +-1 s):
  00:34:54 max 4.711 : no callback_marks line within 1 s
  00:35:15 max 4.139 : no callback_marks line within 1 s
  00:35:27 max 4.595 : no callback_marks line within 1 s
  00:35:29 max 4.291 : no callback_marks line within 1 s
  00:35:37 max 5.147 : marks slowest 5.14 ms; loops/mixer and effects 4.82 ms
  00:35:39 max 4.152 : no callback_marks line within 1 s
  00:35:49 max 8.289 : marks slowest 8.28 ms; loops/mixer and effects 8.00 ms
  00:35:58 max 4.066 : no callback_marks line within 1 s
  00:35:59 max 4.764 : no callback_marks line within 1 s
  00:36:00 max 4.550 : no callback_marks line within 1 s
  00:36:05 max 4.600 : no callback_marks line within 1 s
  00:36:07 max 4.767 : no callback_marks line within 1 s
  00:36:13 max 4.506 : no callback_marks line within 1 s
  00:36:16 max 4.295 : no callback_marks line within 1 s
  00:36:17 max 4.241 : no callback_marks line within 1 s
  00:36:33 max 4.557 : no callback_marks line within 1 s
  00:36:58 max 4.103 : no callback_marks line within 1 s
  00:37:03 max 4.443 : no callback_marks line within 1 s
  00:37:04 max 4.069 : no callback_marks line within 1 s
  00:37:13 max 4.210 : no callback_marks line within 1 s
  00:37:20 max 4.338 : no callback_marks line within 1 s
  00:37:23 max 4.006 : no callback_marks line within 1 s
  00:37:24 max 4.628 : no callback_marks line within 1 s
  00:37:27 max 4.159 : no callback_marks line within 1 s
  00:37:37 max 5.556 : marks slowest 5.55 ms; loops/mixer and effects 5.18 ms
  00:37:39 max 4.660 : no callback_marks line within 1 s
  00:37:42 max 5.439 : marks slowest 5.44 ms; loops/mixer and effects 5.07 ms
  00:37:43 max 5.593 : marks slowest 5.44 ms; loops/mixer and effects 5.07 ms
  00:37:57 max 4.629 : no callback_marks line within 1 s
  00:38:02 max 6.114 : marks slowest 6.11 ms; loops/mixer and effects 5.78 ms
  00:38:08 max 5.110 : marks slowest 5.11 ms; loops/mixer and effects 4.66 ms
  00:38:34 max 7.987 : marks slowest 7.98 ms; loops/mixer and effects 7.69 ms
  00:38:40 max 4.492 : no callback_marks line within 1 s
  00:38:50 max 4.548 : no callback_marks line within 1 s
  00:39:01 max 5.067 : marks slowest 5.06 ms; loops/mixer and effects 4.77 ms
  00:39:31 max 5.045 : marks slowest 5.04 ms; loops/mixer and effects 4.82 ms
  00:39:47 max 4.868 : no callback_marks line within 1 s
  00:40:04 max 5.676 : marks slowest 5.67 ms; loops/mixer and effects 5.39 ms
  00:40:19 max 5.793 : marks slowest 5.79 ms; loops/mixer and effects 5.52 ms
  00:40:46 max 4.188 : no callback_marks line within 1 s
  00:42:06 max 4.270 : no callback_marks line within 1 s

~~~

## Addendum 1 (saved logs, no new run): seconds >= 3.5 ms and rss_mb range per run
~~~
exp-a [from t=0]: seconds >= 3.5 ms: 17 of 480; rss_mb 319.4 - 410.3
exp-a [from t=175]: seconds >= 3.5 ms: 17 of 305; rss_mb 344.1 - 345.1
exp-b [from t=0]: seconds >= 3.5 ms: 64 of 480; rss_mb 342.4 - 437.8
exp-b [from t=175]: seconds >= 3.5 ms: 46 of 305; rss_mb 342.4 - 437.8
exp-c [from t=0]: seconds >= 3.5 ms: 66 of 480; rss_mb 345.6 - 438.9
exp-c [from t=175]: seconds >= 3.5 ms: 40 of 305; rss_mb 435 - 438
~~~
rss: (a) steady 344-345 MB after t=175; (b) 342-438 and (c) 435-438 MB: the 16 loops hold about 90 MB more than two decks alone.

## Addendum 2: effects state
The health log does NOT record the state of the effect units or the per-loop FX flags; none of the scripts has an fx line; the data folders were fresh (default state). NOT proven off. A run (d) with all FX off, or an fx_state line in the health log, decides (Packaging takes it to Strategy).

## Addendum 3: over-4 ms seconds against loop wraps and deck state (script_state, after t=166)
~~~
exp-a: after t=166 314 seconds, 6 over 4 ms; seconds with at least one loop wrapping: 0 of all, 0 of the over-4 seconds (0% of over-4 vs 0% of all); decks playing in the over-4 seconds: 0 deck(s): 2, -1 deck(s): 4
exp-b: after t=166 314 seconds, 35 over 4 ms; seconds with at least one loop wrapping: 210 of all, 27 of the over-4 seconds (77% of over-4 vs 67% of all); decks playing in the over-4 seconds: 0 deck(s): 27, -1 deck(s): 8
exp-c: after t=166 314 seconds, 24 over 4 ms; seconds with at least one loop wrapping: 220 of all, 21 of the over-4 seconds (88% of over-4 vs 70% of all); decks playing in the over-4 seconds: 0 deck(s): 21, -1 deck(s): 3
~~~
Method: a loop 'wraps' in a second when its script_state progress falls by more than 0.3 against the previous second's row. Rows exist per second only from t=110/170 (log every 1), so a few over-4 seconds have no state row (shown as -1).
Reading: loops wrap in 67-70 % of ALL seconds (16 loops of 8 s), and in 77 % ((b)) and 88 % ((c)) of the over-4 seconds: a weak association, not a discriminator. No deck was playing in any over-4 second that has a state row (decks C and D stop at t~166), so no peak is a deck stopping or ending. In (a) no loop exists, so no wrap: its 6 peaks are not wrap-related. LOOPS RECORDED FROM SILENCE: none in these scripts (all lane recordings are at t=15-105 while decks C and D play; the sources end at t~166), so DEV5's exact-zero (denormal) hypothesis is not tested by rep6; it would need a script recording loops after t=170.

