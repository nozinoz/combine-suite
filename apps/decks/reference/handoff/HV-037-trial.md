# HV-037 trial: the DB2 reset by a USB port cycle (laptop, 6 Nov 2026, 19:04–19:06)

v0.4.1 (fa31005), firmware 1.2.0, Balanced. The user's OK in the dev chat: "Yes, run it". The logs
are in `runs\hv037-trial\` on the laptop.

| Run | What | Result |
| --- | --- | --- |
| 1 | `db2-portcycle.ps1 -Yes`, Harvesta closed | The call returned in 118 ms. The DB2 was gone from USB at 157 ms and back at 467 ms. The fwver read at 1,978 ms answered 1.2.0 (k3). |
| — | Windows' restart through Harvesta's task (pnputil), Harvesta closed | The task finished in 5,053 ms (result 0), and the device was OK at about 6.0 s. The fwver read then answered 1.2.0 (k3). |
| 3 | Harvesta v0.4.1 on the DB2 (ASIO) with `HARVESTA_DB2_PORT_CYCLE=1` and `HARVESTA_TEST_DB2_RESET_S=20` | Two port cycles by Harvesta itself, both from the user's session (no elevation needed). See the two rows below. |
| 3a | A stuck open at the start: the DB2 opened but never called back, right after the restart and the fwver read above | Port cycle at 3.4 s: the call took 0.1 s, the DB2 was gone after 0.2 s and on USB after 0.5 s. **Sound was back 1.5 s after the reset, 5.6 s after the first open.** |
| 3b | The forced reset in mid-stream | Port cycle: the call took 0.1 s, the DB2 was gone after 0.1 s and on USB after 0.5 s. **2.0 s from the last callback to the first new one** (prediction 2.5–3.5 s). Sound was back 1.5 s after the reset. |

- **Run 2** (the script's cycle with Harvesta open on WASAPI) was not done: it needs the driver switched in Preferences at the laptop. Run 3 answers its question anyway. With Harvesta open and its stream closed, the DB2 was back on USB in 0.5 s, the same as with Harvesta closed. Nothing Harvesta holds slows the reconnect.
- **Compared with Windows' restart:** the DB2 was back on USB in 0.5 s instead of about 6 s.
  - In a real mid-set stall, v0.4.1 with the port cycle should give about 1 s (detection) + 2 s = **about 3 s of silence**, against 7–10 s with Windows' restart and 21.8 s with v0.4.0 (16:39 today).
- **Not yet seen:**
  - the cycle on a DB2 that is actually hung (a soak stall);
  - the pnputil step after a silent cycle (only in the tests);
  - the cycle while the cable is out;
  - Traktor resuming by itself after a cycle (nothing cycles while Traktor runs, so this doesn't block Harvesta's default).
- **Decision (user through Reqs, ac2921f):** the port cycle is the default from v0.4.2, and `HARVESTA_DB2_PORT_CYCLE=0` switches it off. The next soak judges acceptance 3: every stall recovers faster than pnputil.

## HV-038 drill on firmware 1.2.0 (same evening, 19:09–19:11, v0.4.1, a 20-minute soak playing, traced)

The user's OK in the dev chat: "Yes, at the laptop". The trace and log are in
`runs\usbtrace-drill120-20261106\` on the laptop.

| | Pull 1 | Pull 2 |
| --- | --- | --- |
| Cable out: the last good transfer, then a transaction error on all pipes | 19:09:26.316 | 19:10:40.111 |
| Harvesta saw it gone (`device_disconnected`) | 430 ms after the last callback | 436 ms after the last callback |
| Cable back (port 9 connect) | 19:09:32.751 (out **6.4 s**) | 19:11:16.433 (out **36.3 s**) |
| First PCM transfer on the new device | 19:09:33.666 (0.92 s after connect) | 19:11:17.574 (1.14 s after connect) |
| Harvesta's first callback (from the last one plus its "s without sound") | about 19:09:33.9 | about 19:11:18.1 |
| **Sound back after the replug** | **about 1.2 s** | **about 1.7 s** (the open took 471 ms) |
| Windows restarts (pnputil) / `db2_reset` lines | 0 | 0 |

- **The banner:** the user saw the red "disconnected" banner while the cable was out, and the music came back "within a second or 2".
- **HV-038 passes:** sound back within 2 s of the replug, no pnputil, and the disconnected banner.
- **Compared with the 1.0.2 drill:** Harvesta's own share after the DB2 streamed again fell from 0.1–0.6 s and about 4 s to about 0.3 s and 0.6 s.
