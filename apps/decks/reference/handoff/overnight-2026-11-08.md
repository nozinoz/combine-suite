# Overnight 2026-11-08/09 on the Carbon: HV-034, HV-060, HV-039

## Morning summary (Dev)

**On the Carbon:** still rc.26 (85284D37BB4B37545C991DB03F5EC95B49D2653CF49B88FC2D492E0F0903F8B1).
- rc.27 is built, tested (503 pass), tagged and bundled (`runs\rc27.bundle`, `runs\install-rc27-laptop.ps1`), but **not installed**. The overnight helper stopped keep-awake at about 00:45, so the Carbon went to sleep before rc.27 could go on. A Wake-on-LAN packet didn't wake it.
- So the HV-041 wobble series also didn't run, and the HV-077 track pick (which reads the Carbon's library) is still to do.
- Once the Carbon is awake, rc.27 installs with the 60 s smoke and the pre-gig check. Say when.

**Test results** (details below):
- HV-034 fails. Every reopen leaves one more handle in Harvesta's process: +195 over 200 reopens, +12% private memory. The DB2's own device handles stay flat.
  - **Fix in rc.27 (bce6af6, not yet proven on the DB2).** The callback thread's MMCSS (Pro Audio) registration was only handed back when the thread ended normally. An ASIO driver that kills its callback thread at close leaves exactly one handle behind each time. The stream now hands it back itself when it closes.
  - On the mini PC: 100 killed threads leave 0 handles with the fix and +100 without it. A WASAPI run with 200 reopens stayed flat at 312 handles, and all 200 streams called back.
  - The test now really runs on ASIO, waits for each first callback, and lists which handle types changed. To check on the Carbon:
    ```
    cd app
    $env:CARGO_TARGET_DIR='target-hv034'; $env:HARVESTA_DEVICE='Xone:DB2 USB ASIO driver'; $env:HARVESTA_REOPENS='200'
    ..\tools\asio-probe\build-asio.ps1 test --release --features asio reopening_the_real_sound_card_leaves_no_handles -- --ignored --nocapture 2>&1 | Tee-Object ..\runs\hv034-rerun.txt
    ```
  - If handles still grow, the next suspect is releasing the driver on the teardown thread: rerun 20 reopens with `$env:HARVESTA_TEARDOWN='here'`.
  - **Rerun on rc.27, 2026-11-09 06:41 (laptop `runs\hv034-rerun\`, `runs\hv034-here\`): still FAIL, cause found.**
    - 200 reopens: handles 287 after reopen 5, 482 after 200. Private memory went from 23.0 to 27.1 MB.
    - The only handle type that changed is **Event**, +1 per reopen (39 to 234).
    - MMCSS registrations still held: 0, so the rc.27 fix works.
    - 200 of 200 streams called back: median 18 ms after the open returned, slowest 22 ms.
    - Teardown on the opening thread (20 reopens) also gave +15 Events. Which thread closes the stream doesn't matter.
    - The leak comes from loading the driver itself. asio-sys unloads the ASIO driver at every close (ASIOExit, then the COM release in `remove_current_driver`) and loads it again at the next open, because HV-063 loads it once per stream. The DB2's driver, or the SDK's loader, leaves one Event behind per load/unload. WASAPI stays flat.
    - Proposed fix (needs Reqs' OK, as it changes HV-063): keep the driver loaded between reopens on the supervisor thread while the DB2 is present. Do a fresh load after the device was absent (USB out), after a failed open, or when the driver or device is changed. Unload for the control panel as now.
    - Gig impact today: about 1 Event and 20 KB per reopen, and reopens happen only after a device drop or stall.
- HV-060 needs you: the Ploytec panel can only be closed by hand. The steps are in its section.
- HV-039: the driver didn't take 480. It reads its buffer size only when the DB2 restarts (switched off and on), so both runs played at 512: 0 gaps, 3 wobbles each in 10 min. The value is back at 512, checked against the backup. The 480 trial needs you to switch the DB2 off and on, and so does Traktor's 480 check.
- The laptop's idle check (hv041chk / quser) never reads "free" while Mouse Without Borders is connected. The helper used the last-input time instead.

**rc.27** = rc.26 + HV-078 (Preferences like Traktor Pro 4) + HV-076 (deck look).

*Preferences (HV-078).* Audit: `reference/parity/prefs-audit.md`. Page renders: `reference/visual/hv078/`.
- Fixed: 11 of 11 renamed, now using Traktor's names ("Xone" EQ and filter, "Ozone" limiter and page); 23 of 31 different; 18 of 20 missing (greyed "Not available yet in Harvesta PRO" where there's no feature); 1 of 2 moved (Output Monitor Mono).
- Moved to the new last page **"Harvesta"**:
  - from Audio Setup: Driver, Channels, Buffer Size Default;
  - from Output Routing: the Output Monitor modes (pair / Split / second device), their Device, and "Restart the sound" (it replaces the old Apply);
  - from Input Routing: the Input Aux device, refresh, meter and status;
  - from Transport: Phase Sync on Loop Exit;
  - from Mixer: Crossfader Side;
  - from the Ozone Maximizer page: Use the Maximizer and its gain-reduction meter;
  - from Analyze Options: "Analyze the tracks in the current list" and the Min/Max BPM range;
  - from File Management: iTunes/Music Default Dir.
  Saved settings carry over.
- Kept in place because you asked for them: the DB2 set-up (HV-047), the Settings button and latency (HV-060), the browser font (HV-057), Key Reference (HV-056), the recorder rows (HV-031/071), the power plan (HV-043/044), updates (HV-001), and the X1 editor inside Controller Manager (HV-008/048).
- Left, for you to decide:
  - Defaults where only your Traktor screenshots disagree (the manual gives no factory value): Loading only into stopped Deck (ours on, capture off), Reset all deck controls (ours off, capture on), Advanced Tabs (ours Cue x4, capture Move/Cue/Cue/Move), EQ type (ours Classic, capture Xone), limiter (ours Transparent, capture Ozone), Mixer Layout ticks, Global left/right panels, FX1 Pattern Player, browser font 15 vs 14.
  - Not changed: the Output Master names, the "System default" audio device entry, the Maximizer preset list, the 16-channel External Input list, the 1-Deck choice, tag writing (HV-050: never) and the CDJ-3000 page (only with a CDJ).
- New behaviour: a new Internal-mode output pair restarts the sound at once (no Apply). Auto-Detect Size and Min. Playtime are sliders up to 60 s; a larger saved value is kept until the slider is moved.

*Deck look (HV-076).* Audit: `reference/visual/deck-sections-audit.md`. Crops: `reference/visual/hv076/after/`.
- Fixed:
  - button text greys (#a7a7a7 loop sizes, #a0a0a0 MOVE/CUE/GRID);
  - the GRID BPM field (#323232);
  - labels 1-2 px up;
  - page tabs 40x13;
  - the tempo fader ticks;
  - the overview starts at x40, and an empty deck shows Traktor's red playhead and lime cue marker;
  - hotcue numbers and loop arrows;
  - remaining time rounds up like Traktor.
- Kept as you chose: the darker waveform background and the line under the header (marked as accepted differences).
- Remaining pixel diffs:
  - overview frame 10.4% (was 11.9);
  - GRID page 11.7% (mostly your HV-069 controls);
  - tempo 2.0% (was 5.6);
  - sync row 0.7% (was 5.7);
  - waveform 32.7% (HV-077 session).
  Text weight and the deck letter's width are still a font difference.
- New Traktor captures of loaded, playing, hotcue and loop states: `reference/visual/traktor-4.4.1/p3/`. They used a synthetic 124 BPM tone.
  - Traktor was launched once (Run Demo only) and closed with its window X.
  - Its settings were restored byte for byte (411/411 verified).

**Built earlier tonight, in rc.26 (installed):** HV-068 to HV-075. A track loaded onto a playing deck arrives stopped, as you chose.

**Parked for you:**
- HV-079: Loop Recorder with the DB2 ("Wait for me").
- HV-060: the panel check.
- HV-039: the 480 trial with a DB2 power cycle, and Traktor's 480 check.
- The Preferences defaults above.
- When to install rc.27.

Approved by the user (via Reqs): "Yes, Dev can run HV-034, HV-060 and the HV-039 480 trial on the
laptop overnight. Keep it awake." Installed build: v0.5.0-rc.26 (85284D37...F8B1), laptop repo at
5cd1c98 (branch v0.5). Run files on the laptop: `runs\hv034-overnight\`, `runs\hv039-overnight.txt`,
`runs\hv039-512\`, `runs\hv039-480\`, `runs\config-changes-20261107.txt` (every change and revert).

Start conditions (every test): DB2 present; no Harvesta, Traktor, rekordbox, Serato or Mixxx
running (only MwbLite, left alone); laptop idle. Note: `quser` (used by runs\hv041chk.ps1) said idle
"none" all night, but GetLastInputInfo in the user's session showed the last input 45 min earlier
(23:28). So the idle test used that instead (`runs\ov-chk.ps1`, one-sample helper task
`\Harvesta\OvIdle`, removed at the end). **hv041chk's idle logic does not work on this laptop:**
it never reads FREE while MWB is connected (probably).

## HV-034: 200 DB2 reopens over ASIO: FAIL (handles +1 per reopen)

What ran: the ignored test `reopening_the_real_sound_card_leaves_no_handles`, built on the laptop
with `--release --features asio` (CARGO_TARGET_DIR app\target-hv034), HARVESTA_DEVICE="Xone:DB2 USB
ASIO driver", HARVESTA_REOPENS=200, started 00:20:45 in the user's session (scheduled task, removed
after). devhandles (elevated ssh) sampled the test process every ~1.6 s (77 samples).

**The test cannot run on ASIO as committed. It needed two temporary laptop-only patches
(reverted, `git status app\src` clean afterwards):**
1. It never selects ASIO: `driver()` falls back to cpal's default host (WASAPI). Patch:
   `if let Ok(d) = std::env::var("HARVESTA_DRIVER") { set_driver(&d); }` in the test.
2. Under `cfg(test)`, `asio_names()` lists only `TEST_REG` (HV-063's fake registry), so with no fake
   registry the real DB2 is "no ASIO sound output found". Patch: a `None if HARVESTA_DRIVER set =>
   crate::sys::asio_drivers()` arm.
Also: the release test exe is GUI-subsystem (`windows_subsystem` in main.rs), so PowerShell's `&`
does not wait and its output is lost unless piped. The first try (00:14) ran unobserved. The second
failed at once on (2).
Dev should commit both patches (or an equivalent) so the test works on the laptop.

Result (200 reopens in 123 s, every open succeeded: "ASIO: Xone:DB2 USB ASIO driver, 8 output
channels, 48000 Hz (opened in 306 ms)"):

| | after reopen 1 | after reopen 5 (test's start) | after 200 | change from 5 |
|---|---|---|---|---|
| process handles | 268 | 272 | 467 | **+195 (+72 %)**, exactly +1 per reopen |
| private memory | | 22.8 MB | 25.5 MB | +2.7 MB (+12 %) |
| DB2 file handles (devhandles: `\CONTROL`) | 1 | 1 | 1 | 0 |
| other XONE / DB2 / 22F0 file handles | 0 | 0 | 0 | 0 |

- Against the acceptance ("handle count and private memory within a few percent"): **fail.** Handles
  grow by one per open/close, a steady leak (not the ~3/reopen or ~18/stall seen in the soaks).
  Private memory: about 14 KB per reopen.
- The DB2's own device handles do **not** leak: one `\CONTROL` handle the whole time and no other
  file object on the device. The leaked handle is another type (devhandles counts only File
  handles; event, thread, registry key or the like). The next step is a per-type count
  (`NtQuerySystemInformation` by ObjectTypeIndex) over 20 reopens, ASIO vs WASAPI.
- The test also failed its own check "every stream's callback thread is boosted once": **0**
  `callback_thread` events in 200 streams (expected 200). In the app the event comes on the first
  callback (it did in both HV-039 runs). Either no callback arrives within the test's 300 ms (the
  open alone takes ~306 ms, first callback normally 325-426 ms after the open begins) or the event
  is not raised in the test harness. Probably the 300 ms is too short for the DB2. So the 200 opens
  may not all have reached a running callback. The test should wait for the first callback (or
  ~800 ms).
- After the test, the DB2 was fine, but the next Harvesta start (HV-039 baseline, 00:23:43) got "no
  callback at all in the 600 ms since it opened". Harvesta cycled the USB port (HV-037) and was
  playing again 1.5 s later. This is likely an after-effect of the 200 reopens.
- Other holders of the DB2 before and after: only `svchost.exe` pid 2224 (2 handles matching "DB2",
  unchanged).

## HV-060: driver control-panel check: NEEDS THE USER (not run)

No unattended path exists. The panel opens only from Audio Setup's Settings button
(`request_control_panel` → `Supervisor::ask_control_panel`). There is no env hook or ignored
hardware test (the three panel tests use the fake backend). Code cannot close the Ploytec panel:
`close_control_panel` only releases the driver after `control_panel_up` sees the panel window gone,
which needs a human click. No UI clicking was improvised.

Steps for the user (DB2 on, Harvesta rc.26 on ASIO):
1. Load and play a track. Open Preferences > Audio Setup and note the latency shown (input and
   output, ms and samples). Expected for 512 at 48 kHz: about 10.7 ms output plus the driver's
   safety offset. Compare with the latency the Ploytec panel shows, and with Traktor's Audio Setup
   at another time.
2. Click **Settings**. The Ploytec panel should open. Sound stops, with the banner "The sound is off
   while the control panel of ... is open". Health log: `control_panel ... opened (its stream was
   closed first)`.
3. Change nothing in the panel and close it. Within about a second the health log should show
   `control_panel ...: the control panel was closed after N s; its stream opens again`, then
   `device_opened`/`device_reopened`, and the sound comes back.
4. Pass = all three happen and playback carries on with no stall afterwards. Run `runs\v.ps1` to
   see the log lines.

The latency part can't be confirmed from the health log: `device_opened` does not record the
driver's reported latencies. Dev could add them to that event so this can be checked unattended.

## HV-039: 480-frame trial: 480 NOT TAKEN (Harvesta ran at 512); reverted and verified

Key `HKLM\SYSTEM\CurrentControlSet\Services\XONE_DB2_USB\Parameters`, before: DefBufferSize 512,
DefBufferSize_Force 1, PerformanceMode_USB_LEN 5, _NUM 4, Check 0. Backup of the whole service key:
`runs\hv039-backup-20261109-002337.reg` (logged).

| run (10 min, soak, HARVESTA_PREGIG=1) | buffer_frames opened | period_ms | callbacks | gaps (>2 periods) | over 1.5 periods | slow20 | stalls | cb_mean_ms | interval_max_ms |
|---|---|---|---|---|---|---|---|---|---|
| hv039-512, 00:23-00:33 (registry 512) | 512 | 10.667 | 56016 | 0 | 3 (first minute 0) | 0 | 1 (start-up, see HV-034) | 0.613 | 16.552 |
| hv039-480, 00:34-00:44 (registry 480) | **512** | 10.667 | 56209 | 0 | 3 (first minute 2) | 0 | 0 | 0.644 | 16.700 |

- DefBufferSize was written to 480 at 00:33:59 (read back 480). No audio app was running, and
  devhandles found no process with a DB2 file handle except svchost pid 2224 (2 handles, as before).
- **The driver did not take it.** Harvesta's health rows and the pre-gig check both say "512
  frames (10.7 ms)". The kernel driver reads DefBufferSize when the device starts, so it needs the
  DB2 power-cycled or the driver restarted. Neither was done (no power cycle possible remotely; no
  driver actions). The 480 run is therefore a second 512 run: the 10/15 ms grid question is
  untested.
- Both 512 runs were unusually clean (3 intervals over 1.5 periods in 10 min, against 16-23 per
  minute on rc.4 and 107-280 per 10 min on rc.21-23). That's worth a note for HV-041.
- **Revert:** at 00:44:13 DefBufferSize set back to 512. Read back DefBufferSize 512, Force 1, LEN 5,
  NUM 4, Check 0: matches the backup. A fresh export of the whole key
  (`runs\hv039-after-20261109-002337.reg`) differs from the backup in 0 lines. Logged.
- Left for the user: a real 480 trial needs DefBufferSize 480 written, then the DB2 switched off and
  on (with nothing open), then Harvesta 10 min and Traktor's Audio Setup at 480 (Traktor not
  launched tonight), then the revert and another power cycle.

## Every laptop change and its revert

| change | revert |
|---|---|
| keep-awake started 23:00 (`tools\keep-awake.ps1 start -Hours 8`; the 17:12 one had ended) | stopped ~00:45 (`keep-awake.ps1 stop`); the laptop went to sleep within ~30 s (ssh dropped) |
| HV-034 temporary test patches (2 lines) in laptop `app\src\audio.rs` | `git checkout app\src\audio.rs`, status clean |
| HV-034 build output `app\target-hv034\`, devhandles built in `tools\devhandles\target\` | left (build output only) |
| scheduled tasks `\Harvesta\HV034`, `\Harvesta\OvIdle` | both unregistered |
| DefBufferSize 512 → 480 (00:33:59) | 512 at 00:44:13, verified against the backup |
| helper scripts `runs\ov-*.ps1`, `runs\ov34*.ps1`, `runs\ov39.ps1` | left (not committed, harmless) |

Nothing else changed: no power plan, sleep, security or driver settings. No process stopped, Traktor
not launched, no music folder touched.

## HV-034 fix in rc.28 (2026-11-09, approved via Reqs)

The user's approval, relayed by Reqs: "Yes. Dev can keep the DB2 driver loaded between reconnects while the DB2 is present, and reload it fresh after USB loss, a failed open or a device change."

What changed (`app/src/audio.rs`):
- `CpalBackend` keeps the driver of the last good ASIO open in `DriverKeep<AsioHold>`: the cpal listing stopped at the device, which holds asio-sys's driver instance.
- The keep is keyed by driver name, preferred rate and preferred buffer. An open with the same key reuses the instance, because asio-sys hands out an already-loaded driver by name; it doesn't load it again. Any other key releases the old instance first (ASIOExit), then loads afresh.
- Closing a stream no longer unloads the driver. The driver keeps running with no callback until the next open; cpal then stops it and rebuilds the buffers itself. To keep that silent, an ASIO stream being stopped waits up to 200 ms for two more callbacks: the supervisor has taken the engine back, so both buffers hold silence.
- When the driver is let go (afresh next time):
  - after a failed open: the open's own hold goes with it, plus `open_failed`;
  - when the device is gone from USB: `release_driver`, from the supervisor's absent paths;
  - on a driver, device, rate or buffer change;
  - before the control panel opens;
  - before a USB port cycle or Windows restart of the DB2: `reset_device` and `restart_device`, part of HV-037;
  - when the app closes.

  If the ASIO turn isn't available because a stream is still stopping, the held driver is parked and goes at the next turn. It is never waited on.

HV-063 audit, updated:
- Still holds:
  - One driver instance per process; no second instance while a stream is open. The kept instance is the stream's own, and nothing else loads.
  - Device listing comes from the ASIO registry keys only (`asio_names`).
  - Nothing is called on a non-streaming instance; the kept one gets no calls until the next open builds on it.
- Changed: "loaded once per stream" becomes "loaded once per device, rate and buffer while present". `ASIO_LOADS` no longer counts a reopen that reuses the kept instance.

Tests (508 pass, 16 ignored):
- `a_kept_driver_is_used_again_only_for_the_same_device_rate_and_buffer` (device change)
- `a_failed_open_loads_the_driver_afresh`
- `losing_the_device_from_usb_lets_go_of_the_kept_driver`

Checks:
- Mini PC, WASAPI, 200 reopens: 320 handles from reopen 5 to 200, flat. WASAPI doesn't use the keep, so the ASIO path is proven only on the Carbon, where the rerun needs Reqs' OK while the laptop is idle.

HV-037 (USB-cycle recovery):
- The kept driver is let go before the port cycle and before Windows' restart, so Windows sees no open handle of this program on the DB2, as before.
- After the cycle, the DB2 is either absent first (release) or back on USB; the next open loads afresh either way.
- One difference: a reopen after a stall now reuses the running driver instead of loading it again. If the DB2's driver needs a full reload to recover from a stall, the first reopen may fail. That failure releases it, so the second try loads afresh: at worst one extra retry, about 200 ms, before HV-023/037's reset ladder.
- **Carbon, rc.28 (hash 5ACB2A33…D8CA00), 2026-11-09 07:18: PASS.**
  - 200 ASIO reopens on the DB2: 291 handles after reopen 5 and 291 after 200. No handle type changed.
  - Private memory: 27.0 to 27.1 MB.
  - 200 of 200 streams called back: median 7 ms, slowest 22 ms. MMCSS registrations still held: 0.
  - Smoke: 0 gaps, 0 callbacks over 1.5 ms, 0 stalls. Pre-gig: 11 pass, 1 to fix (unanalysed tracks), 3 notes.
