# Yoga tester handoff (29 Nov 2026)

Written by the Yoga tester session. Note-writing only: the Yoga was not touched for this note. Figures below are from the 27 Nov logs; I have not re-read the Yoga since 13:55 on 27 Nov.

## Yoga state (as of 27 Nov 13:55)

- **Installed by us:** Harvesta test builds only as far as the 27 Nov clean-up left them (see A-D below). Nothing from the editor bench is installed.
- **Editor bench (V2-074):** Audacity 4.0.2, Audacity 3.7.7, Tenacity 1.3.5, ocenaudio 3.22.3 and WaveShop 1.0.14 were all removed on 27 Nov. Logs and results are at `C:\HvCapture\gen\editor-bench-2026-11-27\` on the Mini PC.
- **DJ power mode:** on (per the standing rule; not re-checked).
- **Keep-awake:** not re-checked; the Yoga is a test laptop, not the gig laptop.
- **Left running:** nothing of ours. No editor, Harvesta or hvmon process at 13:55.
- **Free space on C:** 165.01 GB.

## 27 Nov clean-up A-D (approved and done)

- **A:** 71 `HvTest` folders, plus `carbon-music-1115` and `rec-copies`, deleted. Music folders were not touched.
- **B:** `C:\HvTest\int62` and `C:\HvTest\int63` removed whole; the leftover loose exes and copies in other folders removed.
- **C:** Photon, Boris FX Hub, Boris FX Licensing Utilities, MwbLite and Brave uninstalled; BorisFX folders and Brave local data removed.
- **D:** Harvesta PRO 1.0.2-rc.2 removed by hand (its own uninstaller has no silent mode): both shortcuts, the HKCU Uninstall key, the empty Local\Harvesta folder and Program Files\Harvesta. **Kept:** the DB2 reset scheduled task and `Roaming\Harvesta` (25 items).
- Free C: went from 108.66 GB to 166.79 GB at the end of the clean-up.

Not checked: Brave profile data elsewhere, any other iZotope or Boris folders under different names, Documents (not touched), taskbar pins.

## Outstanding heat test (HV-240)

- Roughly 45 minutes of load on the Yoga, with the stop rules on.
- Needs: the user's word first (the Yoga is his to use), Harvesta's own logs from his session, the hvmon watcher running at least 60 s before the app, and the cool-down gate under 58 °C before launch.
- Do not start it while he is playing on the Yoga. Do not restart the Yoga without his word.
- Exact step list: see `reference/testing-kit/PLAN-int63-stems-banners-yoga.md`. I did not re-read it for this note.

## Standing rules

- The Yoga is the minimum-spec test laptop: lean background, bare essentials, DJ power mode on.
- Ramp the load; rest it between runs; never restart it without the user's word.
- Never touch music files, Music folders or Lenovo apps. Stay off it while the user plays.
- Stop rules: plain close at 93 °C held 10 s; hard stop at 96 °C held 3 s; start gate under 58 °C; no valid thermal reading means refuse.
- Only our own PIDs, checked by exact PID and start time. Never by name or title.
- Anything irreversible needs the user's named yes first.

## First three things for the successor

1. Confirm the Yoga is free (no Harvesta or hvmon process, CPU idle, zone under 58 °C) before touching anything, and check free space on C: against 165.01 GB.
2. Read `PLAN-int63-stems-banners-yoga.md` and the HV-240 section before any heat run; get the user's word for the 45-minute session.
3. Fix the kit before running it again: `reference/testing-kit/session-lib.ps1` polls scheduled-task state every second, and that alone pushed the Yoga about 20 °C higher on 27 Nov. Use a 15 s poll, and read the thermal zone through one persistent `PerformanceCounter`, not `Get-Counter` per check.
