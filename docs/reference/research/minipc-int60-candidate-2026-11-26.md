# Mini PC tester: 1.0.3-int.60 candidate window, 25-26 Nov 2026 (23:06-00:15)
Build: C:\HvCapture\int60\harvesta_pro.exe sha256 f18354732912e2c9fc2a12a0b8f602513eb663d16284a0a7e2515554e98610e8 (matches sha256.txt), --build-info version=1.0.3-int.60 asio=on stems=on test_build=yes commit=f8192c6a dirty=no. Device in every run: WASAPI Headset Earphone (Plantronics Blackwire 3220), 48000 Hz, priority class normal, no DJ mode, isolated data folders under C:\HvCapture\mt\. No valid CPU temperature sensor on this machine.
Machine before the window: no harvesta_pro, cargo or rustc; WmiPrvSE two processes (about 0-2 % of a core in a 15 s sample; one 85-93 % only while my own CIM query ran); MsMpEng 181 % in one instantaneous counter read, not above 3 % in the following 15 s sample; sleep.exe waiters of other sessions (no CPU).

## 1. Candidate gate (budgets3 script, median of 5, cycle time at 4001 MHz): GATE PASSED
~~~
candidate: C:\HvCapture\int60\harvesta_pro.exe  sha256 f18354732912e2c9fc2a12a0b8f602513eb663d16284a0a7e2515554e98610e8  (medians of 5 x 20 s; CPU = CYCLE TIME at the nominal clock (4001 MHz), not a Task Manager percentage)
audio device (stream open): WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 39 ms); driver latency not reported; timer 15.6 ms, priority class normal

Budget                                                                                                         Measured
------                                                                                                         --------
audio callback running (callbacks a second)                                                                         100
still screen CPU (one core, cycle time at nominal MHz)                                                            2.8 %
still screen frames a second                                                                                          1
one deck playing, CPU (window behind; cycle time at nominal MHz)                                                 10.4 %
UI-thread CPU per frame (busiest thread, deck playing)                                                          1.96 ms
threads at start                                                                                                     22
handles at start                                                                                                    519
working set at start, nothing loaded                                                                             225 MB
busiest thread, still screen                                                                                      2.4 %
start to first frame                                                                                             891 ms
health log per hour                                                                                             1.82 MB
stems separation child peak                                                                                           -
INFO: still CPU by the old reading (process times), median of 5  ...PU, busiest thread 2.3 %; cycle-time spread 2.8-3 %
INFO: deck CPU by the old reading (process times), median of 5   ...busiest thread 7.6 %; cycle-time spread 10.3-10.4 %
INFO: still screen, no stream open (not a budget)                                       2.8 % CPU, busiest thread 2.4 %



GATE: all measured budgets pass

~~~
First frame 891 ms against the 900 ms ceiling: 9 ms of headroom.

## 2. The eight speed gates (each alone through the build slot, own worktree C:\HvCapture\wt-mt60 at f8192c6a): all 8 "1 passed; 0 failed"
Logs: C:\HvCapture\mt\speed-*.txt, summary C:\HvCapture\mt\speed-int60.txt. Compile 7.8 min (not timed).

## 3. 16-loop master change (callback cb_mean_ms / cb_max_ms per second from the status rows, per window; 8 min soak each; xruns 0, stalls 0 in all six runs)
rep5 (first try): the 16-loop phase was INVALID (deck C is the tempo master until t~166; the clock lines at t=125-185 changed nothing). 12- and 8-loop phases are valid.
~~~
=== rep5 stretched
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 29 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 48002, late 2, gaps 0, gaps over 1.5 periods 66, stalls 0, stream errors 0, xruns 0
23:26:28 -> 126.5 BPM (12 of 12 loops) 25s: mean 2.10 ms, peak 11.52 ms
23:26:53 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.86 ms, peak 6.11 ms
23:27:03 -> 131.4 BPM (12 of 12 loops) 25s: mean 2.10 ms, peak 10.78 ms
23:27:28 -> 124.0 BPM (0 of 12 loops) 20s: mean 0.72 ms, peak 6.75 ms
23:27:48 -> 126.5 BPM (8 of 8 loops) 25s: mean 1.55 ms, peak 7.65 ms
23:28:13 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.68 ms, peak 4.84 ms
23:28:23 -> 131.4 BPM (8 of 8 loops) 25s: mean 1.56 ms, peak 9.25 ms
23:28:48 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.57 ms, peak 4.63 ms
xruns max: 0; rows 480
loop_keylock lines: 2; guard-off: 0; count-limit-off: 0; by-hand on: 0
=== rep5 follow
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 19 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 48000, late 0, gaps 0, gaps over 1.5 periods 79, stalls 0, stream errors 0, xruns 0
23:34:34 -> 126.5 BPM (12 of 12 loops) 25s: mean 0.53 ms, peak 5.58 ms
23:34:59 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.50 ms, peak 3.32 ms
23:35:09 -> 131.4 BPM (12 of 12 loops) 25s: mean 0.50 ms, peak 4.78 ms
23:35:34 -> 124.0 BPM (0 of 12 loops) 20s: mean 0.49 ms, peak 5.45 ms
23:35:54 -> 126.5 BPM (8 of 8 loops) 25s: mean 0.43 ms, peak 4.19 ms
23:36:19 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.41 ms, peak 0.58 ms
23:36:29 -> 131.4 BPM (8 of 8 loops) 25s: mean 0.42 ms, peak 3.32 ms
23:36:54 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.43 ms, peak 4.37 ms
xruns max: 0; rows 480
loop_keylock lines: 4; guard-off: 0; count-limit-off: 0; by-hand on: 0
=== rep5 default
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 24 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 47998, late 0, gaps 1, gaps over 1.5 periods 42, stalls 0, stream errors 0, xruns 0
23:42:40 -> 126.5 BPM (12 of 12 loops) 35s: mean 1.19 ms, peak 8.76 ms
23:43:15 -> 131.4 BPM (12 of 12 loops) 25s: mean 1.40 ms, peak 7.29 ms
23:43:40 -> 124.0 BPM (0 of 12 loops) 20s: mean 0.60 ms, peak 4.24 ms
23:44:00 -> 126.5 BPM (8 of 8 loops) 25s: mean 1.06 ms, peak 8.45 ms
23:44:25 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.53 ms, peak 4.09 ms
23:44:35 -> 131.4 BPM (8 of 8 loops) 25s: mean 1.08 ms, peak 6.07 ms
23:45:00 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.52 ms, peak 4.95 ms
xruns max: 0; rows 480
loop_keylock lines: 44; guard-off: 17; count-limit-off: 4; by-hand on: 20

~~~
rep6 (16-loop changes after t=175): all three phases valid.
~~~
=== rep6 stretched
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 19 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 47991, late 9, gaps 1, gaps over 1.5 periods 66, stalls 0, stream errors 0, xruns 0
23:51:37 -> 126.5 BPM (16 of 16 loops) 25s: mean 2.86 ms, peak 15.08 ms
23:52:02 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.84 ms, peak 7.77 ms
23:52:12 -> 131.4 BPM (16 of 16 loops) 25s: mean 2.75 ms, peak 15.00 ms
23:52:37 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.83 ms, peak 7.56 ms
23:52:47 -> 126.5 BPM (12 of 12 loops) 25s: mean 2.18 ms, peak 11.86 ms
23:53:12 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.72 ms, peak 6.09 ms
23:53:22 -> 131.4 BPM (12 of 12 loops) 25s: mean 2.16 ms, peak 11.11 ms
23:53:47 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.65 ms, peak 6.05 ms
23:53:57 -> 126.5 BPM (8 of 8 loops) 25s: mean 1.60 ms, peak 10.53 ms
23:54:22 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.58 ms, peak 4.70 ms
23:54:32 -> 131.4 BPM (8 of 8 loops) 25s: mean 1.61 ms, peak 7.58 ms
23:54:57 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.54 ms, peak 5.50 ms
xruns max: 0; rows 480
loop_keylock lines: 2; guard-off: 0; count-limit-off: 0; by-hand on: 0
=== rep6 follow
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 18 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 47996, late 0, gaps 1, gaps over 1.5 periods 60, stalls 0, stream errors 0, xruns 0
23:59:43 -> 126.5 BPM (16 of 16 loops) 25s: mean 0.60 ms, peak 4.87 ms
00:00:08 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.63 ms, peak 4.18 ms
00:00:18 -> 131.4 BPM (16 of 16 loops) 25s: mean 0.61 ms, peak 6.08 ms
00:00:43 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.57 ms, peak 5.13 ms
00:00:53 -> 126.5 BPM (12 of 12 loops) 25s: mean 0.52 ms, peak 5.51 ms
00:01:18 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.53 ms, peak 5.51 ms
00:01:28 -> 131.4 BPM (12 of 12 loops) 25s: mean 0.52 ms, peak 6.71 ms
00:01:53 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.47 ms, peak 4.41 ms
00:02:03 -> 126.5 BPM (8 of 8 loops) 25s: mean 0.43 ms, peak 6.92 ms
00:02:28 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.44 ms, peak 4.94 ms
00:02:38 -> 131.4 BPM (8 of 8 loops) 25s: mean 0.44 ms, peak 4.70 ms
00:03:03 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.44 ms, peak 3.73 ms
xruns max: 0; rows 480
loop_keylock lines: 4; guard-off: 0; count-limit-off: 0; by-hand on: 0
=== rep6 default
WASAPI: Headset Earphone (Plantronics Blackwire 3220 Series), 2 output channels, 48000 Hz (opened in 21 ms); driver latency not reported; timer 15.6 ms, priority class normal
time is up after 8.0 minutes: 0 loads, 0 failed; callbacks 47998, late 0, gaps 2, gaps over 1.5 periods 75, stalls 0, stream errors 0, xruns 0
00:07:48 -> 126.5 BPM (16 of 16 loops) 25s: mean 0.60 ms, peak 5.92 ms
00:08:13 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.68 ms, peak 3.35 ms
00:08:23 -> 131.4 BPM (16 of 16 loops) 25s: mean 0.61 ms, peak 5.22 ms
00:08:48 -> 124.0 BPM (0 of 16 loops) 10s: mean 0.68 ms, peak 5.19 ms
00:08:58 -> 126.5 BPM (12 of 12 loops) 25s: mean 1.38 ms, peak 7.00 ms
00:09:23 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.74 ms, peak 6.36 ms
00:09:33 -> 131.4 BPM (12 of 12 loops) 25s: mean 1.37 ms, peak 7.62 ms
00:09:58 -> 124.0 BPM (0 of 12 loops) 10s: mean 0.69 ms, peak 6.71 ms
00:10:08 -> 126.5 BPM (8 of 8 loops) 25s: mean 1.04 ms, peak 6.39 ms
00:10:33 -> 124.0 BPM (0 of 8 loops) 10s: mean 0.59 ms, peak 6.14 ms
00:10:43 -> 131.4 BPM (8 of 8 loops) 25s: mean 1.06 ms, peak 6.46 ms
00:11:08 -> 124.0 BPM (0 of 8 loops) 25s: mean 0.55 ms, peak 4.51 ms
xruns max: 0; rows 480
loop_keylock lines: 38; guard-off: 7; count-limit-off: 8; by-hand on: 18

~~~
Reading: follow-tempo mean 0.4-0.6 ms (<= 1.0 ms: pass) but the peak is 3.7-6.9 ms in every window INCLUDING the 124 BPM windows, so the peak is not tied to the tempo change and exceeds the 4 ms line (not a pass). Stretched (key lock by hand): mean 1.6-2.9 ms, peak 7.6-15.1 ms with 16/12/8 loops. Default: at the first change with 16 loops the count limit switches both decks to follow-tempo (as DEV5 expected), mean 0.6 ms; at 12 and 8 loops mean 1.0-1.4 ms, peak 6.4-7.6 ms.
FINDING (default variant, both rep5 and rep6): Loop Deck A flaps at 12 loops: loop_keylock shows "key lock off (automatically (the measured guard))" then "key lock on (by hand)" in the same second, about 20 times in 40 s (rep5: lines at 23:42:45-23:43:37); the script has no loopkey line. rep6: 38 loop_keylock lines, 7 guard-off, 18 "on (by hand)". Also "key lock on (by hand)" appears when the tempo returns to 124 without any script line.
Also: in the follow variant the tempo_master line still says "12 of 12 loops playing now play stretched" although loopkey A/B off ("by hand") was set; I do not know whether that count means "stretched" or "loops following the change".
NOT exercised: the "6 stretched loops: peak <= 4 ms" case (looplimit verb never set; the default pass starts at 16, 12, 8 loops).

## 4. End-of-track notice (end-of-track-run.ps1, playkey script, int.60): as EXPECTED
t=2 CUE mid-track: started/stopped; t=4 and t=8 PLAY at the end: "a press of PLAY was ignored: end of the track", then "stays stopped at 409.2 s ... end of the track was reached"; t=6 and t=9 CUE after the jump to the end: NO started/stopped lines (no preview). Stored cue value after t=6/9 not read (needs the screen).

## NOT done
Stems-banner screenshot checks (Full/Small/Micro/Parallel/Extended with and without the model): the exact --screenshot arguments for the banner were not given; I did not guess them. Heat is not measured here.