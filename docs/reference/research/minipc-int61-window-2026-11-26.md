# Mini PC tester: int.61 window, 26 Nov 2026

Build C:\HvCapture\int61\harvesta_pro.exe, sha256 b305d81b7e53384e820b313500784b14d804cf8b9551d74113e6437b30942b21 (checked before the gate and equal to sha256.txt), 1.0.3-int.61, commit dac6ce94. Mini PC, device WASAPI Plantronics 48000 Hz, priority class normal, isolated data folders, no DJ mode. Before the window: no cargo/rustc/harvesta_pro running, only WmiPrvSE. 0 helpers left.

## 1 Candidate gate (median of 5 x 20 s, cycle time at 4001 MHz): PASS
callbacks 100/s; still 2.7 % (fps 1, busiest thread 2.3 %); one deck 10.4 %; UI 1.99 ms/frame; threads 22; handles 519; working set 224 MB; first frame median of launches 2-6 474 ms (launch 1 on its own 477 ms; all six 477/489/474/461/479/469); health log 1.93 MB/h (limit 2.0; int.60 1.82). Stems peak not measured (no -Stems).

## 2 Eight speed gates (alone, --nocapture, own worktree at dac6ce94): all pass
pregig 1.601 s; led window 1.002 s; render while UI holds engine 0.037 s; stripe cache hit 0 ms; saver queue 42 MB 0 ms; pacer 0 ms; cancel 5e-7 s; resample 40 s prints no value (ok, 1.74 s test time).

## 3 Scripted runs (glide.wav on C and D, 8-minute soak; rep7-six 6 min)
| run | cb_max median / p95 / max from t=175 | s >= 3.5 ms | s > 4 ms | rss MB | xruns |
|---|---|---|---|---|---|
| rep6 follow (int.61) | 2.88 / 4.50 / 5.74 | 51 of 305 | 37 | 311-439 | 0 |
| rep6 default (int.61) | 2.83 / 4.59 / 5.99 | 45 of 305 | 33 | 351-439 | 0 |
Whole-run max: follow 9.55 ms, default 7.79 ms (int.60 follow/default gave 4+ ms peaks too, not a regression of the flap fix).
Flap check (default): 4 loop_keylock lines in the whole run, ONE count-limit "off" pair (02:53:42, 16 loops, both loop decks), no off(guard)/on(by hand) pair repeating. PASS.
rep7-six (6 loops on A, looplimit 16, loopkey A on): 6 of 6 loops stretched at +6 % (131.4) in both windows. cb_max median / p95 / max: window t175-200 4.63 / 6.43 / 7.83 ms (20 of 25 seconds >= 3.5, all 20 > 4); window t215-240 4.57 / 6.52 / 7.34 ms (23 of 25 > 4). Whole-run max 16.86 ms at 03:00:09 (while the 6th loop was recorded). PASS LINE (peak <= 4 ms) NOT MET. No xruns, 1 late callback.

## 4 Surface fault (DEV4's script, HARVESTA_TEST_SURFACE_FAULT=10): script verdict FAIL
Process alive at the end; fewest callbacks/s in the episode 99 (>= 90 ok). But 0 `surface_error` and 0 `display_back` lines; the log holds 20 `gpu_error` lines ("surface fault ... Dimension X is zero (graphics error N; the window carries on)"); ui_fps 30.3 then 39.2, 39.2, 39.2 (not <= 6): the guard did not engage. Either the injected error takes a path the guard does not watch or the script expects event names this build does not write.

## 5 Banner screenshots (12, my script + models-copy): done
C:\HvCapture\shots-int61: Full, Small, Micro, ParallelSlim, ParallelFull, Extended4Adv, each with and without model (stem-with-model-*.png / stem-without-model-*.png, 227-381 KB). I did not judge the picture contents.

## 6 Health-log bytes per event type and per field (saved gate logs: still and one-deck, about 124 s each, scaled to one hour)
Caveat: logs are 2 minutes, so start-up events count too much per hour; the raw-file totals int.60 still 1.97, deck 1.93 MB/h; int.61 still 2.02, deck 2.00 (the gate figure, growth over the windows, is 1.82 -> 1.93). Biggest differences (bytes/h):
| key | still int.60 | still int.61 | delta | deck int.60 | deck int.61 | delta |
|---|---|---|---|---|---|---|
| event callback_wobble | 212,806 | 260,100 | +47,294 | 93,715 | 165,165 | +71,449 |
| event light_mode | 0 | 0 | 0 | 0 | 7,432 | +7,432 |
| status line (all fields together) | 1,693,858 | 1,693,800 | -58 | 1,702,253 | 1,703,903 | +1,650 |
| status field gaps_15 | 45,087 | 45,029 | -58 | 43,200 | 44,506 | +1,306 |
| event ui_fps | | | | 33,898 | 34,171 | +273 |
| events start / stems_runtime_plan / stems_unavailable / data_folder | ~21,500 | ~22,100 | +600 | ~21,000 | ~21,700 | +600 |
Reading: the once-a-second status line is the same size in both builds (about 1.69 MB/h, no field changed by more than 1.3 KB/h). The growth is the `callback_wobble` event (+47 to +71 KB/h = +0.05 to +0.07 MB/h) and `light_mode` (+7 KB/h in the deck run). Full per-field table: C:\HvCapture\mt\logsplit-out.txt (script logsplit.ps1).

Not checked: stems peak, rep7-six on int.60 for comparison, run (d) with all effects off, the denormal hypothesis, picture contents of the banners.

## 7 Sections of the slow callbacks (from saved logs, Strategy's follow-up; script C:\HvCapture\mt\marks61.ps1)
IMPORTANT LIMIT: the health log has `callback_marks` lines only for a callback PAST HALF THE PERIOD (at most about one a second), giving the section split of that one slowest callback. There is no per-section mean or p95 over ALL callbacks in any log, so "mean/p95" below are over those slow callbacks only (biased high) and the counts are small. The whole-callback mean (`cb_mean_ms`) is the only all-callbacks figure.
| window | whole-callback mean (ms) | marks | loops section biggest / mixer+effects biggest | loops col mean / p95 / max (ms) | mixer+effects col mean / p95 / max (ms) |
|---|---|---|---|---|---|
| six loops stretched, +6 % t175-200 | 1.28 | 9 | 8 / 1 | 5.55 / 6.78 / 7.64 | 0.74 / 0.19 / 5.32 |
| six loops stretched, +6 % t215-240 | 1.28 | 8 | 8 / 0 | 6.05 / 6.54 / 7.14 | 0.18 / 0.18 / 0.26 |
| rep6 follow, 16 loops NOT stretched, t>=175 | 0.51 | 8 | 1 / 7 | 0.60 / 0.32 / 2.82 | 4.67 / 5.03 / 5.42 |
| rep6 default, 16 loops, t>=175 | 0.51 | 8 | 0 / 8 | 0.28 / 0.32 / 0.42 | 5.12 / 5.53 / 5.71 |
Reading: when the six loops are stretched (6 of 6 at +6 %), the slow callbacks are in the LOOPS section at 5.5-6 ms each (7.6 ms max) and the whole-callback mean rises from 0.5 to 1.28 ms; "not marked" is 0.00 ms throughout. In the rep6 runs (16 loops, not stretched) the loops section stays at 0.3-0.6 ms and the slow callbacks sit in MIXER AND EFFECTS (4.7-5.1 ms). So the stretching cost is real and in the loops section (about 6 ms for 6 stretched loops in the slow callback, against 0.3 ms unstretched), and the mixer-and-effects peaks are a separate, older thing. Seconds over 4 ms in six: 43 of 50 in the two windows; marks exist for only 17 of them.
The 16.86 ms peak at 03:00:09 (while the 6th loop was recorded, decks C and D playing): loops 0.18 ms, MIXER AND EFFECTS 16.64 ms, not marked 0.00; one callback_wobble line says the callback before the 17.4 ms gap took 16.86 ms (ran 0.5 ms of it). So it is not the loops section; it fits a stall of the mixer-and-effects section (the thread ran 0.5 ms of 16.9 ms: it was waiting, not computing).

## 8 The ~5 ms mixer band against what else happened (saved logs and event logs, no run; script C:\HvCapture\mt\band5.ps1, full table C:\HvCapture\mt\band5-out.txt)
Read without admin: all 136 event logs that hold records (except PowerShell, which is my own scripts) for 02:42-03:06: 152 events, none from USB, audio, kernel-PnP, kernel-power or thermal (Audio/Operational, Kernel-Power/Thermal, DriverFrameworks-UserMode, Kernel-PnP Driver Watchdog: 0 events; USBHUB3-Analytic is an analytic log that cannot be read this way). What exists: PushNotification-Platform 99, AppModel-Runtime 22, Diagnosis-DPS 8, Hyper-V VmSwitch 7, Store 6, Defender 2, others 1-2. Nothing from the headset or its driver is logged, so the USB suspect can be neither shown nor excluded from these logs.
The 30 slow callbacks whose mixer-and-effects section is >= 4.0 ms and bigger than the loops section (follow 9, default 12, six 9; band 4.69-7.38 ms, one 16.64 ms): gaps between consecutive ones 1-118 s (9, 9, 12, 15, 16, 16, 16, 23, 25, 32, 34, 38, 43 ... irregular, no period). Only 3 of the 30 have any system event within 2 s: follow 02:46:44 (Diagnosis-DPS #100 + #105), default 02:51:44 (the same pair), default 02:52:37 (PushNotification #1267 + #1223); the other 27 have none. Nothing recurs. Those DPS/PushNotification events are background Windows services, not driver activity.
Wobble lines (interval over 1.5 periods) within 1 s of a peak: only 6 of the 30 (follow 02:43:18 16.68 ms cpu 13, 02:47:00 15.97 ms cpu 5, 02:50:02 16.05 ms cpu 10; six 03:00:09 16.88 ms cpu 11, 03:01:37 15.8 and 16.7 ms cpu 13 and 5, 03:04:04 16.01 ms cpu 13). All six: thread priority 24, "the thread ran 0.0 ms in the gap", on a different processor every time (5, 10, 11, 13), and the length 15.8-16.9 ms is one timer tick (the log says timer 15.6 ms). The other 24 peaks (4.7-5.5 ms) have no wobble line: the callback itself took the time while the thread was running.
Reading: no outside activity explains the band (no device event, no repeated service event). The 16 ms intervals fit a thread that was not scheduled for one timer tick; the 5 ms band is a different thing: a callback section that runs longer with the thread on the CPU, at irregular times. The int.62 marks (cycles and page-fault delta) are what can split "computing" from "waiting" for the 5 ms band.

## 9 Guard test on int.61 (sha b305d81b…, 26 Nov 03:47-04:05, three 6-min runs, no outside process, xruns 0 in all; scripts C:\HvCapture\mt\scripts, analysis gan61.ps1, output gan61-out.txt)
Per-second cb_max (ms) unless stated; whole = whole-callback mean; slow-callback marks give loops / mixer columns (mean over the few slow callbacks only).
| run | window | s | median / p95 / max | s > 4 ms | whole mean | loops col (marks) | mixer col (marks) |
|---|---|---|---|---|---|---|---|
| guard (6 loops, key lock default, looplimit 16) | before t110-175 | 65 | 2.98 / 4.50 / 8.85 | 8 | 0.50 | 0.21 (1) | 8.60 (1) |
| | +6 % win1 t175-200 | 25 | 0.54 / 3.16 / 6.39 | 2 | 0.41 | 6.16 (1) | 0.21 (1) |
| | between t200-215 | 15 | 0.58 / 3.31 / 3.74 | 0 | 0.40 | - | - |
| | +6 % win2 t215-240 | 25 | 2.46 / 3.61 / 4.73 | 1 | 0.40 | - | - |
| three (A1-A3, loopkey on) | before t110-175 | 65 | 0.54 / 4.23 / 4.59 | 5 | 0.40 | - | - |
| | +6 % win1 | 25 | 3.66 / 5.56 / 9.05 | 9 | 0.83 | 3.03 / max 6.74 (5) | 3.32 / max 6.81 (5) |
| | between | 15 | 0.50 / 3.17 / 5.84 | 1 | 0.40 | 5.66 (1) | 0.16 (1) |
| | +6 % win2 | 25 | 3.62 / 5.54 / 5.88 | 6 | 0.82 | 5.29 / max 5.64 (5) | 0.19 (5) |
| four (A1-A4, loopkey on; changes at t=176/216) | before | 65 | 2.88 / 4.00 / 5.31 | 4 | 0.45 | 0.17 (1) | 5.10 (1) |
| | +6 % win1 | 25 | 3.85 / 6.30 / 8.15 | 10 | 1.00 | 4.26 / max 7.95 (9) | 1.84 / max 5.93 (9) |
| | between | 15 | 2.74 / 4.39 / 4.53 | 3 | 0.47 | - | - |
| | +6 % win2 | 25 | 4.06 / 5.55 / 6.60 | 13 | 0.99 | 5.86 / max 6.31 (3) | 0.24 (3) |
Guard run, loop_keylock lines: 3 in the whole run: two "on (at the start)" at t=0 and exactly ONE "Loop Deck A: key lock off (automatically (the measured guard)); 0 of 6 loops playing stretched" at the +6 % change (03:50:33, t=175); no further line; Loop Deck B never changed. Seconds around it: t=173 0.52, 174 2.83, 175 4.51, 176 6.39 (the switch seconds), 177 0.54, 178 0.58, 179 0.46, 180 2.95 ms. After the guard fired the loops are no longer stretched (0 of 6 at t=215 too), so cb_max falls to the unstretched level (mean 0.40 ms); before it fired, the same six loops stretched cost 4.6 ms median (rep7-six). Count limit: with hand-set ON, 3 stretched loops: 15 of 50 s over 4 ms in the +6 % windows, whole mean 0.82 ms, loops col 5.3 ms in the slow callbacks; 4 loops: 23 of 50 s, mean 1.0 ms; 6 loops (rep7-six) 43 of 50 s, mean 1.28 ms. So even 3 stretched loops do not stay under 4 ms per second on this machine (median 3.6-3.7, p95 5.5), but they cost about half of six.
Not checked: int.60 comparison of the guard path, the guard on Loop Deck B, a pitch/audibility check of the unstretched loops, the stems peak.
