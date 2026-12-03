# HV-023: resetting a stuck Xone:DB2 without a Windows prompt (design, 5 Nov 2026)

The user's decision: when the DB2 is stuck, Harvesta resets its USB device **once**, by itself and with no Windows prompt at that moment. The user gives the permission once, up front. If sound is still missing after that, Harvesta shows "The Xone:DB2 isn't sending audio. Switch it off and on again." Both steps go into the health log.

## The device

On the laptop the DB2 is **`USB\VID_0A4A&PID_FFD2\NO_SERIAL_NUMBER`**, "Allen & Heath Xone:DB2 2.9.91.0", class USB. Its audio and MIDI functions hang below it. Restarting this one device restarts the DB2's USB connection, the same as unplugging it and plugging it back in, but without touching the mixer.

## What runs with administrator rights

**No Harvesta code.** Setup's administrator half, which already runs once at install behind the single Windows prompt, registers one scheduled task:

- **Name:** `\Harvesta PRO\Reset Xone DB2`.
- **Runs as:** SYSTEM. No triggers, so it only runs on demand.
- **Action, fixed text:** `C:\Windows\System32\pnputil.exe /restart-device /deviceid "USB\VID_0A4A&PID_FFD2"`.
  - `pnputil` is Windows' own device tool, in System32, which users cannot change.
  - `/deviceid` restarts only devices with that exact hardware ID, which is the Xone:DB2 and nothing else.
- **Who may run it:** the task's security descriptor lets the installing user *run* it, and only administrators and SYSTEM *change* it: `D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;<user SID>)`.

## How Harvesta triggers it

Through Task Scheduler (`IRegisteredTask::Run` with no parameters, or `schtasks /run /tn …`), as the normal user. Windows runs the fixed action. Harvesta passes nothing in.

## What stops it doing anything else

- **No arguments:** the action is fixed text in the task, and the task uses no arguments, so Harvesta, or anything else running as the user, cannot make it restart another device or run another program.
- **Can't be edited:** the user's rights on the task are "run" only.
- **Nothing from Harvesta's folder:** the program that runs is Windows' `pnputil`. That matters, because Harvesta's own folder is writable by the user, so updates install with no prompt (HV-005). A task that ran `harvesta_pro.exe` as SYSTEM would let any program running as the user gain SYSTEM rights by replacing that exe. This design avoids that.
- **Worst case:** a program running as the user restarts the DB2 over and over, which is no more than unplugging it. Harvesta itself resets at most once per stuck episode.

## When Harvesta uses it (the audio supervisor, audio.rs)

1. **Stuck:** the stream is open but no audio for about 10 s in total, across the growing first-callback waits.
2. **Reset:** close the stream (ASIOStop, ASIODisposeBuffers, ASIOExit). Log `db2_reset: asking Windows to restart the Xone:DB2`. Run the task.
3. **Reopen:** wait up to 15 s for the device to go and come back; the existing device watch sees this. Then reopen.
4. **Sound within about 8 s:** log `db2_reset: sound back after the reset (N s)`.
5. **Still silent:** log `db2_reset: still silent after the reset; asked to switch the DB2 off and on`, and show the banner. Keep the normal reopen tries running, so a power cycle brings the sound back by itself, as now.
6. **Once per episode:** a later stuck episode can reset again, but never in a loop.
7. **Task missing** (for example, installed before this Setup): skip straight to the banner, and log that the reset isn't installed.

## Install, update, uninstall

- **Install:** Setup's administrator half creates the task, with the installing user's SID in its security descriptor. The same single prompt as now.
- **Self-updates:** they don't touch the task. They have no admin rights, and don't need them.
- **Older installs:** the laptop's v0.3.1 has no task, so it gets the banner only until the next Setup (v0.4) is run.
- **Uninstall:** deleting the task needs admin, so uninstall gains one Windows prompt. Its administrator half deletes the task, then the files go as now. If the prompt is declined, the task stays; it is harmless, since it only restarts the DB2, and Setup or a later uninstall removes it.

## Also found

Setup's System check looks for the DB2 under USB vendor 22F0; the DB2's real ID is 0A4A:FFD2. It showed green only because it also matches the DB2's sound-device name. This gets fixed with this work.

## Proven on the laptop (5 Nov 2026, the user's permission)

- `pnputil /restart-device /deviceid "USB\VID_0A4A&PID_FFD2"` (Windows build 26100), run from an admin shell with the DB2 idle:
  - it restarted only `USB\VID_0A4A&PID_FFD2\no_serial_number`, in 0.9 s;
  - all the DB2's audio and MIDI functions came back "OK";
  - Harvesta then played through it with 1,119 callbacks in 12 s, 0 stalls.
- The task exactly as above (XML with the SDDL, SYSTEM, fixed action), created with `schtasks /create /xml`:
  - from the user's normal, non-elevated session, `schtasks /run` started it with no prompt, and the run succeeded (last result 0, DB2 OK);
  - `schtasks /change … /disable` from that session was refused ("Access is denied").
- Then deleted again; Setup creates the real one.
- Not yet seen: a reset while the DB2 is actually stuck. The first real stuck episode will show it, in the health log.

## Approved by the user (through Harvesta-Reqs, 5 Nov 2026)

1. A scheduled task running Windows' `pnputil` as SYSTEM, limited to the DB2's hardware ID, created by Setup.
2. One extra Windows prompt at uninstall.
3. Reset once per stuck episode, after about 10 s of silence.
