# The candidate gate: how the Mini PC tester runs it (HV-215)

`tools\candidate-gate.ps1` reads the efficiency budgets that are CPU, frame, memory, count and time figures on a RUNNING build, once per candidate, on the MINI PC only (never the Yoga or the Carbon). Counts and sizes that cannot flake are suite tests (`app/src/budgets.rs`); the script and `budgets.rs` hold the same ceilings and a suite test compares them.

## Run it

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\candidate-gate.ps1 `
  -Exe C:\HvCapture\int59\harvesta_pro.exe `
  -Song 'C:\HvCapture\carbon-music-stage\1\<a song>.mp3' `
  -Data C:\HvCapture\gate-data-int59
```
Arguments: `-Exe` the candidate (check its sha256 against the one Packaging gave you first, and use `--build-info` only to read a version, never `--help`: it opens the GUI); `-Song` any song with a file (about 5 minutes is fine); `-Data` an ISOLATED data folder (it sets `HARVESTA_DATA_DIR` and `HARVESTA_NOTE_DIR`, so the real settings, logs and restore notes are never touched; use the SAME folder name pattern for builds you compare); `-Windows` windows of 20 s per state (default 5: the CPU rows are the MEDIAN OF 5); `-NoStreamData <folder>` adds an information-only extra still row for a folder whose saved output device is absent (no stream opens; not a budget); `-Stems <5-minute song>` adds the separation child's peak working set (heavy: several minutes of CPU, only when asked); `-DryRun` runs one short window per state to check the script (the figures are not valid).
About 5 minutes per build. To compare two builds alternate them (A B B A) in the same folder.

## What it measures, and the traps

* **With an audio stream open.** The gate runs with the machine's default sound device open (on the mini PC: WASAPI "Headset Earphone (Plantronics Blackwire 3220 Series)", 48000 Hz). It prints the device ("audio device (stream open): ...") from the app's `device_opened` event; name it in your report. It FAILS if no stream opened, and FAILS if the audio callback ran fewer than 50 times a second over the measured span (an open but silent stream proves nothing).
* **CPU from cycle time** (`QueryProcessCycleTime`, `QueryThreadCycleTime`) as a share of one core at the nominal clock, median of 5; the OLD reading (process times) is printed beside it as an INFO row with the cycle-time spread. The old reading was bimodal by about 3 points on an idle stream.
* **Outside-process discard.** A window in which any process outside the app (not the gate's own PowerShell) uses more than 50 % of a core is THROWN AWAY and repeated (up to 4 tries); an INFO row names the process and the percentage ("rustc used 390 % of a core, repeated"). If every try is tainted the window is kept and marked TAINTED. So before starting: the process list must be clean of `cargo`, `rustc`, `harvesta_pro` and the build-slot wrapper must show no job (`tools\build-slots.log`: the last line is an END). No other tester may be on the mini PC.
* **Launch only your own app.** The script refuses to start if another `harvesta_pro` runs (it is not yours: never stop it; wait or ask). It stops only the process it started, by PID. Never run it while DJ mode or Gig mode is on, and never start another copy of the exe by hand during a run.
* **The rows** (ceilings, Strategy 25 Nov): still-screen CPU at most 4 % of one core; still frames at most 2 a second; one deck playing (window behind) at most 12.5 % (cycle-time unit; it was 11 % in the old time-based unit: a change of unit, x1.15, not a loosening); UI thread at most 4 ms a frame; threads at most 25; handles at most 600; working set at start at most 260 MB; busiest thread on a still screen at most 3.5 % (the audio callback thread); first frame at most 900 ms; health log at most 2.0 MB an hour; stems child peak at most 2.0 GB (with `-Stems`). The CPU figures are CYCLE TIME as a share of one core at the nominal clock (not a Task Manager percentage); one deck measured 11.0-11.6 against the 12.5 ceiling: read the median and the spread, do not judge one window.
* **A fresh data folder** opens the first-run guide: the same for every build compared, but not the user's normal start.
* **Do not raise a ceiling to pass a build.** A FAIL goes to Packaging with the INFO rows and the log folder (`<Data>\Harvesta\logs`).

Exit code 1 if a budget fails (not on a dry run), 3 if another `harvesta_pro` runs.

## Reading the health log (rate)
The still and one-deck runs measure the health log's growth per hour from the real file length (opened with read-share, because a file being written shows a stale size in a directory listing). The per-second status line is about 470 bytes (1.7 MB an hour); the device facts are in a `device_status` line once a minute, from the first minute on.

## The speed gates (also yours from now on)
`cargo test --release --features asio,stems -- --ignored <name> --test-threads=1`, each ALONE on a quiet machine, through the build-slot wrapper (`tools\with-build-slot.ps1`) and `tools\asio-probe\build-asio.ps1`. Pass the arguments with `-CargoArgs @('test','--release','--features','asio,stems','--','--ignored','<name>','--test-threads=1')` inside a `powershell -Command` (a bare `--` is eaten by PowerShell), and redirect through `cmd /c "... > file 2>&1"` (cargo's stderr is otherwise reported as an error). The eight gates: `saving_on_the_worker_thread_queues_a_42_mb_loop_speed_median_of_three_under_250_ms`, `each_item_is_timed_speed_median_of_three_within_the_window`, `render_while_the_ui_holds_its_engine_speed_median_of_three_under_2_3_s`, `the_pacer_full_pace_does_not_sleep_median_of_three_under_60_ms`, `forty_seconds_at_48_khz_resample_speed_median_of_three_under_4_s`, `a_cache_hit_takes_no_pass_speed_median_of_three_under_50_ms`, `a_cancel_the_driver_completes_returns_at_once_speed_median_of_three_under_500_ms`, `led_test_window_median_of_three_under_2_5_s`. Build the test binary for the candidate's commit in its own worktree first (about 8 minutes); the compile is not a timing measurement, the eight tests are.

## Where the ceilings live
The numbers are in two places that a suite test keeps equal: the `$Budget` table at the top of `tools\candidate-gate.ps1` and `CEILINGS` in `app/src/budgets.rs` (test `the_gate_script_holds_the_same_ceilings`). A change is made in both, by Strategy's ruling only.

## What a discarded window looks like (an INFO row in the table)
```
INFO: still window 1: rustc used 387 % of a core, repeated
INFO: still window 1: rustc used 394 % of a core on the 4th try: kept, TAINTED
```
"repeated" = that window was thrown away and measured again; "TAINTED" = all four tries had an outside process over 50 % of a core: report the row but do not judge the build on it, and re-run when the machine is quiet. The old reading (`INFO: still CPU by the old reading (process times)...`) and its cycle-time spread are printed once per state for the next candidate or two so the two readings can be compared.

## The end-of-track notice check (the playkey script)
* The script is `reference\testing-kit\end-of-track-playkey.txt` (eight lines: jump A to 50 s, CUE, jump A to the end, `playkey A` at t=4, CUE at t=6, jump to the end again, `playkey A` at t=8, CUE at t=9); `end-of-track-run.ps1` in the same folder runs it (`-Exe`, `-Song`, `-Data`) and prints the lines to read. It needs a build with the `playkey` verb (int.59 and later). What to read is at the foot of `end-of-track-run.ps1`.
* A copy used on 25 Nov: `C:\HvCapture\s19-end.txt` and `C:\HvCapture\s19-end.ps1` on the mini PC.
