# HV-237 design note: lid-close and USB selective suspend through DJ power mode

Desk note, 26 Nov 2026, DEV1 for Packaging/Strategy. No code, no cargo, nothing run. All code facts are read with `git show 2d49bbc9:app/src/djmode.rs` (int.63 stage tip; hv-yieldmarks-63 77570225 does not touch djmode.rs). Facts carry file:line; **INFERENCE** marks my reading, not a measurement.

## 0. The main finding: the mechanism already exists; what is missing is that it is on

DJ power mode already has both settings the user asked for, as tick boxes, with the restore journal (HV-088, HV-198):

- `Feature::Lid` writes lid-close action = 0 (Do nothing) to the active plan, **AC and DC** (`LID_VALUES`, djmode.rs:492; text djmode.rs:158).
- `Feature::UsbPower` writes USB selective suspend = 0 (disabled) and USB 3 link power management = 0, **AC and DC** (`USB_VALUES`, djmode.rs:495; text djmode.rs:157).
- Both are in the MILD and AGGRESSIVE presets (djmode.rs:99-104).
- But: "every one is off until the user ticks it" (djmode.rs:3) and `DjSettings::default()` has `ticks: [false; ALL.len()]` (djmode.rs:185). `Status::on()` is true only when something is ticked (djmode.rs:~250); with nothing ticked DJ power mode is simply not running.

So HV-237 is, in code terms, not "write a new restore path": it is **make Lid and UsbPower apply by default when Harvesta runs**, and decide the migration for users who already have saved settings. **INFERENCE:** the Yoga int.62 lid test (HV-237 finding) ran with DJ power mode off, which is why Windows kept Sleep and selective suspend enabled (FACTS in HV-237: lid AC/DC = Sleep, USB selective suspend AC/DC = enabled, one scheme, Balanced). I did not read the tester's DJ-mode state; Packaging can confirm from that health log (a `dj_mode` line at start would show it).

## 1. Which settings, GUIDs, scheme, how applied and read back

| Setting | Subgroup GUID | Setting GUID | Target | Existing code |
|---|---|---|---|---|
| Lid close action | SUB_BUTTONS `4f971e89-eebd-4455-a8de-9e59040e7347` | `5ca83367-6e45-459f-a27b-476b1d01c936` | 0 = Do nothing | djmode.rs:30-31, 492 |
| USB selective suspend | SUB_USB `2a737441-1930-4402-8d77-b2bebba308a3` | `48e6b7a6-50f5-4782-a5d4-53bb8f07e226` | 0 = disabled | djmode.rs:36-37, 495 |
| (already bundled) USB 3 link power mgmt | SUB_USB | `d4e98f31-5ffe-4ce1-be31-1b38b384c009` | 0 = off | djmode.rs:38, 495 |

- **AC only or AC and DC:** the existing code always writes both (`write_power(.., v.value, v.value)`, djmode.rs:~1021) and notes both old values (`PowerOld { ac, dc }`, djmode.rs:~548). The user's words were "lid on AC". Recommendation: keep AC+DC (existing, tested, restores both). **Open for the user:** lid "do nothing" on battery means a closed laptop keeps running in a bag (heat). If the user wants AC only, `write_power` would need a "keep DC as it was" form: about 10 lines plus a test, and the journal line already stores each side separately.
- **Scheme:** the **active** scheme at entry: `backend.active_scheme()` (`apply_power`, djmode.rs:~992). No plan of its own is created. If the user switches plan mid-set, `tick()` (djmode.rs:~864-875) notices within 2 s, puts the old plan back and applies to the new one ("the settings move with it").
- **How applied:** the Windows power API, not `powercfg.exe`: `PowerWriteACValueIndex` + `PowerWriteDCValueIndex`, then `PowerSetActiveScheme` on the same plan so it takes effect (djmode.rs:1455-1477). A refused DC write puts the AC value back (djmode.rs:1466-1469).
- **Read back:** `PowerReadAC/DCValueIndex` before writing (djmode.rs:1442-1451) and after every put-back, which counts only if the value reads back as noted (djmode.rs:~1073 `put_back_value`, "it did not stick").
- **No admin:** user level, "no elevation is ever asked for" (djmode.rs:8-9); a value Windows refuses is reported as `NEEDS_ADMIN` skipped (djmode.rs:~1018-1049).

## 2. Where previous values are stored and restored (existing, no new file)

- **File:** `djmode-restore.txt` (`JOURNAL_FILE`, djmode.rs:20) in the **computer-wide** folder `power::machine_dir()` (HV-198, `journal_path()`, djmode.rs:659-661); an older data-folder note is read once and moved (`restore_left_over`, djmode.rs:727-745).
- **Format:** one line per value, `plan:<sub>/<setting>=<scheme>,<ac>,<dc>` (djmode.rs:552-553). The lid and USB lines already exist in it; the tests assert them (djmode.rs:1928-1929, 1943-1951: Lid+UsbPower apply, note contains LID_ACTION).
- **Order:** the note is written **before** the value is changed (djmode.rs:~1018-1022), so a kill right after still leaves a note.
- **Restore paths:** normal exit `stop()` (djmode.rs:~845); next start `restore_left_over()` called at startup before anything plays (app.rs:537-540); Windows session end `restore_for_session_end` (djmode.rs:675-680).
- **Vetting of a stale note** (`vet`, djmode.rs:~745-785): same computer name, every plan/setting exists, value in `sane_max` range (LID_ACTION max 3, USB_SUSPEND max 1, djmode.rs:520-530), and a note older than `NOTE_MAX_AGE_SECS` (14 days, djmode.rs:515) is applied only while the DJ values are still in force.
- **Fit:** the new behaviour fits entirely in this journal; **no new file, no new journal field.**

## 3. Risks

1. **Stale restore after a crash:** covered by the vetting above; remaining case: the user changes the lid setting by hand while the DJ value is still in force, then crashes: the next start would put the older value back over the user's hand change. **INFERENCE:** inherent to any journal; mitigated because `apply_power` skips values "already so" (djmode.rs:~1002) and the note is removed on every normal exit.
2. **Scheme changed during the set:** handled (section 1) by `tick()`; the move happens only when a power feature is applied and every 2 s.
3. **Default-on reaches whom?** `load_kv` only sets what is saved (djmode.rs:~226): a user whose saved settings have `g_dj_lid=0` keeps 0. Changing `Default` affects only fresh settings. **A one-time migration is a product decision** (see section 5).
4. **Lenovo software:** the Lid/USB writes use the user-level Windows power API, not Lenovo apps; `PauseLenovo` is a separate tick and stays untouched (HV-125). **INFERENCE:** Lenovo Vantage or Windows policy could rewrite plan values later; the put-back read-back (section 1) and the health log would show it, but I did not test it. Per the Lenovo rule nothing outside DJ mode touches it.
5. **Windows refuses:** reported as skipped with the reason, not a failure of DJ mode (djmode.rs:~1049).
6. **The lid is not the only mode switch:** HV-237 also records Duplicate display after the lid reopen and ui_fps stuck at about 39. Neither is touched by this fix (Windows display mode, cause open); keeping the lid open is the release-note line the user already approved.
7. **Soak and screenshot runs** never apply DJ power mode (`Status.test_run`, djmode.rs:~248), so a default-on change cannot alter automated runs.

## 4. Test plan

- **Unit (no timing, no Windows):** the fake `Backend`/`World` in djmode.rs:~1700 already models scheme, AC/DC values and `deny_*` failures. Add: (a) `DjSettings::default()` has Lid and UsbPower on and everything else off; (b) a fresh settings value applies lid=0 and selective suspend=0 AC and DC on the fake and notes the old (1,1)/(Sleep) values; (c) normal exit puts both back; (d) kill (drop without stop) then `restore_left_over` puts both back; (e) a saved profile with all ticks stored off migrates as decided in section 5 (and one with Lid explicitly off stays off); (f) deny_power: both reported skipped, nothing noted.
- **Yoga (the tester; heat rules apply, no extra load):** read-only read of the two settings AC and DC (a) before start, (b) during DJ power mode, (c) after a normal exit, (d) after a killed app (taskkill the exe, then start it again, check restore at start, then exit), same read each time. No lid close in the run itself; the user closes the lid on AC himself in his own window if he wants the 2.1 s check redone.
- Existing tests that stay green: the Lid+Usb tests djmode.rs:1928-1951 and the kill/restore tests at djmode.rs:2047-2230.

## 5. Effort and files (honest, lines)

| Piece | Where | Lines |
|---|---|---|
| Default ticks Lid+UsbPower on | `Default for DjSettings` djmode.rs:183-185 | ~5 |
| One-time migration of saved all-off profiles (product choice; or none: new installs only) | settings load path / `load_kv`, plus a marker key `g_dj_defaults_v2` | ~15-25 |
| UI text: says it is on by default, how to turn off | Power page text in djmode.rs:157-158 and the page | ~5-10 |
| Optional AC-only lid (only if the user wants it) | `write_power` / `PowerValue` | ~10-15 |
| Tests (section 4 a-f) | djmode.rs tests | ~60-90 |
| Release note line "Keep the laptop lid open and still during a set." (already decided) | CHANGELOG/notes | 1-2 |

Total about **35-60 lines of product code, 60-90 of tests**; files: `app/src/djmode.rs` (main), the settings page/prefs file that holds `g_dj_*` (one more key), CHANGELOG. **Not touched:** audio.rs, rt.rs, engine.rs, power.rs, no new file. Cost to the user's machine: none at run time (two API calls at start and exit); this feature must be written by the efficiency rule "state the cost first": zero extra CPU while playing.

**Decision still the user's:** 1.1 as int.64 (needs an int.64 build, suite, Yoga re-test) or 1.2. Also: AC+DC or AC only, and whether saved profiles are migrated.

## What I did not read

`app.rs` code that builds DjSettings from the saved profile (so the exact load/migration site is inferred), `power.rs` (`machine_dir`, `Real` backend internals), the Power page UI code, the tester's int.62 health log, and anything about Lenovo Vantage behaviour on this plan. Nothing was run.
