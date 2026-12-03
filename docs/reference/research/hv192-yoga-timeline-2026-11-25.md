# HV-192: timeline from the user's own Yoga health logs (desk read, 25 Nov 2026)

DEV3, read only. Logs copied by Harvesta-test to `C:\HvCapture\hv192-yoga-logs\`: health-20261121-094456 (5 min), health-20261123-112535 (23 s), health-20261123-112929 (17 s), health-20261123-174648 (2 min). All four are build cec47c86 = 1.0.2-rc.2 (the log says "v1.0.2-rc.2"), DB2 on ASIO, two X1 units connected.

**There is no log from 22 Nov**, the day of the report. The user's freeze session itself is not among these files.

## What these old logs CAN and CANNOT show
Can: per-second callback max/mean, late, gaps, stream stalls, device reopen, RSS, deck flavor changes, track and stem loads, power-plan changes, X1 connects, close reason.
Cannot: when a deck was started or stopped and by what (no `deck_play`, no key events), key lock, sync or tempo state, stem cut/mute commands, deck play state at any moment, whether the stems were live (HT-Demucs in progress) or finished (only "stems loaded (289 MB)").

## Timeline
**21 Nov 09:44:56 session (5 min)**
- 09:45:20 track_load (404 ms, stored analysis) on deck A; 09:45:22 deck A becomes Stem Deck; 09:45:24 stems loaded (289 MB), the finished-stems path, no live separation.
- 09:45:42 second track loaded; 09:46:22 Track Deck; 09:47:30 Stem Deck again.
- 235 s of clean callbacks: cb_max never above 0.88 ms, late 0, gaps 0. 09:48:41 a 118 ms slow frame (UI, "cruise, power, soak"), nothing in audio.
- **09:48:52 `stream_gap`: the DB2 ASIO driver delivered no callback for 414 ms "and no error from the driver"; at 1001 ms `device_stalled`.** The callback before the gap took 0.45 ms (not ours, not slow) and the thread ran only 1 ms in the gap. Callback 22012 was the last one.
- Harvesta's own recovery: let the driver go, `db2_reset` cycled the DB2's USB port, reopened at 48 kHz; **2.4 s without sound**, sound back 0.8 s after the reset (09:48:54). RSS flat through it (894 MB).
- Afterwards: callbacks clean again (cb_max 0.3 to 0.8 ms). 09:49:32 Track Deck, two loads (RSS +127 MB each load, unrelated). 09:50:01 a close request Harvesta did not ask for (window close, taskbar or another program), deck not playing.

**23 Nov 11:25 and 11:29 sessions (23 s, 17 s):** start up, no deck activity, close. Nothing relevant. The 11:29 one shows an X1 start sequence resent once (first report after 1 recovery step).

**23 Nov 17:46 session (2 min):** deck A Remix Deck at 17:47:20, Track Deck 17:47:28; no anomaly in the second rows; the log simply ends at 17:48:54 with no close_reason and no audio_stopped (DEV5 reads this END for HV-198).

## Does anything fit "the deck stopped and needed several presses"?
- **Closest fit: the 21 Nov 09:48:52 DB2 stall.** A Stem Deck had been up since 09:47:30 (about 82 s). Audio stopped for about 2.4 s with the app alive; the driver, not the engine, went quiet (no driver error, previous callback fast). It fits "stopped, app stayed alive" but NOT "several presses needed": Harvesta recovered by itself after 2.4 s, and the logs cannot say whether the deck kept playing afterwards. It is also a day before the report and on the same rc.2 build the user used.
- Not stretcher/key-lock prime: no callback over 0.9 ms in the 235 s before, and the stall is longer (1 s) than any callback; a key-lock prime would show as one late callback (cb_max in the tens of ms), not a missing stream.
- Not stems loading: the stems loaded at 09:45:24, 3 min before; no stems_* or track_load event within 80 s of the stall.
- Nothing in the 23 Nov logs fits.

## Open
1. The 22 Nov log is the one that matters: ask whether it still exists on the Yoga (the health folder is %APPDATA%\Harvesta\logs).
2. The 21 Nov stall says the DB2 ASIO driver can go silent without an error; whether an unrecovered variant exists is untested here (no Yoga run, no DB2 on the mini PC).
3. A 1.0.3 build with `deck_play` and stalled-stream events would settle future cases.
