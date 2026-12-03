# A5: threads that poll, timers, logging and disk writes (DEV4, 25 Nov 2026; reading plus numbers from existing logs and tonight's runs; 0 builds, no product change)

## 1. The reopen retry loop ("Ableton Move ASIO driver did not load"), the lead
**What it is.** On the mini PC the saved output is the ASIO device "Ableton Move", which is not connected. The audio supervisor (`audio.rs`, `retry_later` at about line 1990) retries opening it for as long as the app runs. Every one of my tonight's idle and soak runs on the mini PC (A1, HV-214) was in this loop: the log of the 01:02 run shows `try 3` at 01:02:47 and `try 60` at 01:04:12, so **one attempt every 1.4 to 1.5 s** (57 tries in 85 s).
**Backoff.** There is one: 200 ms first, doubling, but it stops growing at `RETRY_PRESENT_MAX` = 1.5 s while the driver is registered (`audio.rs:1537`; 3 s `RETRY_MAX` when it is neither present nor absent; 200 ms `ABSENT_POLL` for a device that is simply not attached, `audio.rs:1541`). A registered driver whose device is off (Move) counts as "present", so it settles at 1.5 s and never grows further: 2,400 attempts an hour, with no upper limit.
**Cost per attempt (inferred, not isolated).** In state b of A1 (window minimised, nothing drawn) the whole process used 1.8 % of a core and the busiest thread 1.7 %: that thread is the retry loop plus the 1 s health sample. 1.7 % of a core at one attempt per 1.5 s is about 25 ms of processor time per attempt (a driver load and an open try, some of it inside the vendor's driver). It also stands behind the "second thread at 1.5 to 2.6 %" seen in every A1 table: it was this loop, not the audio and not the screen. So an unplugged saved device costs about 1.7 % of a core, around the clock, on any machine.
**Logging from it.** Bounded: the supervisor logs tries 1 to 3, every new reason and every 20th try (`audio.rs:1996`): about 3 lines an hour at 1.5 s, roughly 500 bytes an hour. The log is not the problem; the attempts are.
**Can it disturb an audio device?** Each attempt loads the named ASIO driver in this process. ASIO allows one driver per process, so if another device were playing in the same process at the same moment, an attempt to load the absent driver could contend with it; I did not test this (it needs the second device). In the tested case nothing was playing, so nothing was disturbed.
**Lever.** Let the backoff keep growing for "present but failing": 1.5 s for the first 20 tries, then 5 s, then 15 s, then 30 s; an attached device is noticed by the device watcher (below), not by retrying blindly. Saving: from 1.7 % to under 0.2 % of a core when the saved device is off. Cost S (`audio.rs:1537` and `retry_later`; a test with a fake clock exists in the same module). Risk: a Move that is switched on again is noticed later (up to the cap) unless the device watcher's arrival event shortcuts the wait: add that (`device_watch`) so a plug or power-on retries at once. Function touched: reconnect after a lost or absent device.

## 2. Threads that poll instead of waiting
| Thread or loop | Rate | Cost | Lever |
|---|---|---|---|
| Audio supervisor retry (above) | 1 per 1.5 s | about 25 ms each, 1.7 % of a core | grow the backoff (S) |
| "device watcher" (`audio.rs:1268`) | wakes every 100 ms, reads a flag set by the Windows device notification | 10 wakeups a second, negligible CPU, but a poll where an event wait would do | wait on the notification event with a timeout (S); a wakeup saving, not a CPU number |
| Health sampler (`health.rs:347`) | 1 line a second, flushed each time | see section 3 | none needed |
| Heat sampler (`heatguard.rs:505`) | every 2 s | negligible | none |
| UI frame | the HV-214 rate | the screen | step 1 and 2 |
| X1 scan and the 16 ms LED sender (`x1.rs:2441`, `2593`) | LED update every 16 ms only while an X1 is connected | not measured here (no X1 attached) | none without a device to measure |
| The test-only sleeps (`rt.rs`, `audio.rs` tests) | tests only | n/a | none |
No thread was found that spins without sleeping or waiting.

## 3. Logging volume and disk writes
- The health log writes one line a second, 416 bytes (`health.rs:347`): **1.5 MB an hour, about 36 MB a day, the same idle or playing** (the line has fixed fields; a playing deck adds events, not size). The 13 MB log of 4 Nov is 32,532 lines = 9 hours. It is `flush`ed every line (a small write a second, no fsync): trivial for the disk; the volume is the cost.
- The logs folder holds 65 files, 18 MB. **No pruning of old health logs was found** (searched `health.rs` for prune, retention or size limits; none), so the folder grows by about 36 MB for every day the app is open. A cap by age or total size is S.
- Events are rate-limited where it matters (the reopen log, the slow-frame log over 80 ms, the frame-gap log over 250 ms).

## 4. Per-test timings (Track B question)
Not available from existing logs: the suite prints one total per run (the 25 Nov full suite: `finished in 624.71 s`), and the test list has no times. nextest is not installed. Nothing cheap to read; it stays an open measurement (a run with per-test timing).

## Budgets this suggests
Retry loop: at most 0.2 % of a core when the saved device is absent (test with a fake clock: the backoff reaches 30 s after N tries). Logging: health log at most 2 MB an hour; logs folder capped (for example 200 MB).

Not measured: the CPU of one attempt alone (inferred from the minimised run), the interaction with a second playing ASIO device, X1 polling with a device, the log growth with an X1 and MIDI traffic.
