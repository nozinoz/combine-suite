# PLAN: int.63 stems listen + banners check on the Yoga (one page, written 26 Nov at the desk; nothing run, Yoga stays OFF until the user says)

Candidate: C:\HvCapture\int63\harvesta_pro.exe, commit 2d49bbc9, 1.0.3-int.63, sha256 32ab57875627ecd245bdd271ad3cb72a8a048d498deddbcfdd58e35288b5f014 (also in int63\sha256.txt). Check with `Get-FileHash` and `--build-info` only, never --help.
HEAT RULING (Strategy, 27 Nov; supersedes any 'light only' wording below): today's budget COUNTS AS USED (about 12.8 of 15 min at or above 85 C; 2.2 min remain); the sitting is before midnight; stem separation (HT-Demucs on the CPU) is NOT light, expect a burst. Full rules in section 9. The user is at the Yoga for the whole sitting (the listen and the banner look need him).

## Who does what
| Mine (ssh, session 0) | The user's hands (at the Yoga) |
|---|---|
| hash/build-info, process list, hvmon, launch-own/close-own, logs, copies, reports | power on, sign in, lid open, Display mode, listening, saying "heard it / glitch at ..." and pressing Close when I cue it |

## 1. Preconditions (in this order; the precondition line goes first in every report)
1. I CANNOT BOOT THE YOGA and never restart it. The USER switches it on and signs in; Strategy relays to me when he says it is on; only then do I connect. The cue to him (via Strategy/Packaging): "Yoga on, signed in, lid open, music not playing, installed Harvesta closed, tell me when."
2. Settle 15 min counted from HIS boot, minutes since boot read from the Yoga (wait rule: 10 min + Vantage seen, or 15 min); nothing of Lenovo/Defender is touched.
3. Read-only: `ps-list.ps1` (one orchestrator, one ssh, no foreign harvesta_pro; if the INSTALLED Harvesta runs: STOP and ask the user to close it, I do not close it), minutes since boot, power-read not needed.
4. hvmon v3 started >= 60 s before the app; gate: live zone (_tz.thm0) under 58 C held 1 min (runone does this, "OK n C").
5. Hash of int63 exe matches the line above; `--build-info` says 1.0.3-int.63 / 2d49bbc9.
6. Display mode: Duplicate was seen on 26 Nov. THE USER sets Extend (Win+P, "Extend") if he wants it; I do NOT change it. The banner shots (section 3) do not need the screen at all; the listen does not care. I report which mode was active, nothing more. DB2 is the audio device (WASAPI/ASIO as in the int.62 window), faders and EQs open per the standard position, no sends to the mixer.
7. Data folder: C:\HvTest\int63\data (isolated; NO_SAVE applies; no settings.txt written). Nothing outside it is changed.
8. "Banners" = the STEMS status banners on the deck (Strategy, 26 Nov): banner-screenshots.ps1, all deck sizes (ui_deck.rs:409/805/488, no setting). The user's earlier "leave it off" was Windows' own notification banners on the Yoga: already off, stays as is. DJ mode "Notifications off" and the update banner are NOT part of tonight; I touch no toast/DJ/update setting and no registry.

## 2. Stems listen (user + me, 20-25 min, light)
Models reach the Yoga by LOCAL COPY ONLY (no download): copy of C:\HvCapture\mt\models-copy (Mini PC) into C:\HvTest\int63\data\Harvesta\models. Files and first-16 sha256 (from models-copy-sha.csv): htdemucs.onnx 2FB97E3996F6F002 (166.2 MB), onnxruntime.dll 68D0D5F502BE4509, msvcp140.dll 639342EA9A67C000, msvcp140_1.dll 456AEBCCB449FCBA, vcruntime140.dll 19C293AC482FDB88, vcruntime140_1.dll A253A12E4A8E9E23. Copy by scp (own pids only, one session), then Get-FileHash on the Yoga and compare to the CSV; a mismatch = stop and report, LOGGED to C:\HvCapture\gen\int63\models-copy-log.txt (what, from, to, sizes, hashes); nothing deleted, nothing overwritten outside the int63 data folder. (The Yoga's real %APPDATA% models are read only, never written.)
Data dir: env HARVESTA_DATA_DIR=C:\HvTest\int63\data (datafolder.rs:42, no --data flag); the app uses <dir>\Harvesta; models in <dir>\Harvesta\models (stems.rs:1846); both htdemucs.onnx AND onnxruntime.dll are needed (stems.rs:1859); no openvino folder = plain CPU runtime only (CPU only in this build). Songs over 20 min get no stems.
Run: runone with a short script, no loops: `--main --load C=<his chosen track> --soak 25`, deck C only; the user chooses a track he knows well (full-band, vocals + drums), I note which.
His part: load the track on deck C (STEM button beside MASTER, or deck letter menu > Deck Flavor > Stem Deck, or Shift+load = Load as Stem), press play; speed stems_speed=live (default: rough stems first, then HT-Demucs) - I do not change it; solo/mute vocals, drums, bass, other one at a time for a minute each, and say what he hears: clean cut or watery/ringing, any click, drop-out, delay when he mutes, and whether "Making stems / Rough stems playing" ends in the good stems.
Log events I grep (health-*.jsonl): stems_runtime_plan; stems ("HT-Demucs available: models in <dir>") or stems_unavailable; live_stems (start line "stems started on the deck (rough, then HT-Demucs)" and progress "rough N %, HT-Demucs N %, full true|false after S s"); "HT-Demucs pass started (pid N)"; stems_runtime ("runtime cpu"); stems_load ("stems loaded (N MB ...) in X ms"); stems_job (exit code); stems_clock (GHz); stem_model "failed" (download error, expected none). Per-stem timing is not logged (totals only). callback_cost every 30 s may not exist in this build: I check the real log and say so.
What I record (health log + hvmon, per window of the listen, health-stats.ps1): build/commit, that the model loaded and which engine path (HT-Demucs path line), time from stems-on to rough stems playing and to final stems, CPU (harvesta and total), rss first/last/max, callbacks, late/gaps/xruns/stalls, cb_max p50/p95/max, ui_fps level, zone temperature trace (hvmon samp.csv), any glitch, stems or heat_guard event lines verbatim. His "glitch at about mm:ss" is matched to the log time by the cue clock below.
Not checked: sound quality is HIS ear only; I give no verdict on it.

## 3. Banners check (user present)
Script: banner-screenshots.ps1 (b87f349: -DataRoot, -ModelSource, run-stamped folder): `-Exe C:\HvCapture\int63\harvesta_pro.exe -Song <his track> -Out C:\HvTest\int63\banner-shots -DataRoot C:\HvTest\int63\banner-data -ModelSource C:\HvTest\int63\data\Harvesta\models`. 12 PNGs (with/without model x Full, Small, Micro, ParallelSlim, ParallelFull, Extended4Adv), each case about 310 MB in its own run-stamped folder (disk: about 1.9 GB in total, 6 cases x ~310 MB; I read free space on the Yoga BEFORE the first case; if short, stop and tell the user, nothing is deleted). The script touches no setting (per case it sets HARVESTA_DATA_DIR/HARVESTA_NOTE_DIR for that process only); it waits 3 min then exits 3 while a foreign harvesta_pro runs, and waits only for its own PIDs.
Look together: pill on the waveform (Full/Advanced) and the one-line stripe (Small/Micro/Parallel); with model "Making stems: starting ... / Rough stems playing ..."; without "Stems model missing: ...". I copy the PNGs to C:\HvCapture\gen\int63\banners and send him the file names; he judges the look.
Run-stamped folders are mine; I delete nothing, not even them; I list them for the user's call.

## 4. Cues I send for the user's hands (his words, one at a time, wait for his answer)
1. "Power on the Yoga and sign in. Lid open. No music playing, installed Harvesta closed. Tell me 'ready'."
2. "Leave it alone for 15 minutes; I will say when the temperature is low enough."
3. (Only if he wants it) "Press Win+P and choose Extend. Tell me what the screens show."
4. "Harvesta is starting. When deck C shows your track, press play."
5. "Turn stems ON for deck C. Tell me 'stems on'."
6. "Mute vocals for one minute, then put it back. Tell me what you hear."
7. "Same for drums, then bass, then other. Say any click or dropout and the time on your watch."
8. "Stems check done. Press Close in Harvesta (normal close button), nothing else." (I use close-own as the backstop and report which closed it.)
9. Banners: "I am making the screenshots now, nothing for you to do for about 10 minutes; I will send the names of the pictures."
10. "Done. Do you agree I shut the Yoga down?" (only on his yes)
Anything he says is logged with my clock time.

## 5. Stop rules and end
- Close at >= 93 C held 10 s (after the first 90 s of the app), hard stop of the OWNED pid at >= 96 C held 3 s. Not expected: this is light. Start gate 58 C; per day max 3 heavy runs (0 tonight) and 15 min >= 85 C. Nothing over 30 min without his word.
- Own PIDs only (owned.pid); no kill by name/title/path; a foreign harvesta_pro = stop and report; never restart the Yoga; no registry writes; no powercfg changes; nothing deleted (stale ka-test.stop, batch-2 tidy items untouched); no DB2/X1 sends; never touch his Music folders.
- End: copy raw data (logs, samp.csv, results, PNGs) to C:\HvCapture\gen\int63\; KeepAwake stop is the LAST step; shutdown only after he says yes. Report with what was NOT checked (sound judged by ear only; Windows display mode not read or changed by me; no heavy runs; launcher check 2 unless he agreed).

## 6. OPTIONAL: launcher check 2 (nobody signed in), ONLY if the user agrees to a sign-out
Needs a sign-out, which ends his session: say so first and wait for his yes; do it LAST, after sections 2 and 3 and after the Yoga is otherwise finished (the app must not be running).
Checklist:
1. Close-out of sections 2/3 done, data copied, owned.pid empty, no harvesta_pro running.
2. He signs out (Start > his name > Sign out). The ssh session must stay up (check one ping/ssh); if ssh drops, nothing is lost, the check ends here.
3. Over ssh run launch-own.ps1 with the int63 exe: EXPECT it refuses ("nobody signed in" / no session 1), no process started, nothing written outside the int63 folder.
4. ps-list.ps1: no harvesta_pro. Record the exact refusal text.
5. He signs back in (or I shut down on his yes). Report PASS/FAIL with the text. If launch-own does something other than refuse (starts an app), I close the owned PID and report FAIL.

## 7. OPTIONAL: DJ power mode Lid + USB features, ONLY if the user says yes to Strategy's recommendation (skip entirely on a no)
Counts as a DJ RUN: the precondition line says "DJ mode ON". I change NO setting myself: the user ticks (or ticks on my cue) in Preferences > Power > DJ Power Mode the Lid feature (Feature::Lid = lid-close action 0) and the USB power feature (Feature::UsbPower = USB selective suspend 0 + USB3 LPM 0). Light only, stop rules unchanged, after sections 2 and 3.
Steps: (a) BEFORE ticking: read-only power-read.ps1 (lid close action AC/DC, USB selective suspend AC/DC) and the content of djmode-restore.txt in the computer-wide data dir (DEV1: djmode.rs:20, 659; may not exist yet); (b) cue: "Tick Lid and USB power in DJ Power Mode, tell me when." then power-read + djmode-restore.txt DURING (the journal is written before each change); (c) two decks playing (light, no loops): cue "Close the lid for about 10 seconds, then open it." Expect NO DB2 silence; compare with the 08:16 episode by grepping stream_gap, device_stalled, db2_reset, device_reopened in the health log; (d) cue "Untick/close Harvesta normally"; AFTER exit: power-read + djmode-restore.txt again to prove the restore (values back to the BEFORE ones; journal emptied or marked restored, as it is). Record all three snapshots and the log lines verbatim. If a value is NOT back after exit: report at once, do not fix it myself (next start / session end also restore it per DEV1; I note when it came back).
Not checked: Windows display mode, DB2 "allow turn off" flag (unreadable), anything else DJ mode changes.

## 8. OPTIONAL: HV-231 listening block (only AFTER the int.63 gate of sections 2-3, only if the user has time and the Yoga is cool; his call on the day)
Build: C:\HvCapture\hv231listen\harvesta_pro.exe, sha256 7267cfa301088aefe5a16a82e7f1a8ae322e51c71e1a8a30dd85798893f5b079 (= sha256.txt; NEW exe, 27 Nov; the old 0108f739 exe is NOT to be used), `--build-info` "version=1.0.3-int.63 asio=on stems=on test_build=yes commit=705d0a8f dirty=no" (same version text as int.63: I tell it by the COMMIT; a start with int.63's commit 2d49bbc9 = wrong exe, stop). Cue sheet (DEV5): planning reference/research/hv231-listening-cue-sheet-2026-11-27.md (ab4d2eb).
- Copy: LOCAL COPY ONLY from the Mini PC to C:\HvTest\hv231\ on the Yoga, logged (what, from, to, size, hash), sha256 verified on the Yoga, nothing deleted. Data dir C:\HvTest\hv231\data (NO_SAVE applies).
- Runs, in this order, about 5-7 min each, about 20 min total, light: A = defaults; B = HARVESTA_LOOP_INSTANT=0; C = HARVESTA_LOOP_SHARED=0 (HARVESTA_LOOP_SPLIT=0 is not in the suggested runs; not run unless asked). The user sets nothing: I set the env per run in the launcher and write the run name (A/B/C) in the run note and in my log with the clock time.
- Load: two decks playing, a few loops (the user makes them by hand per the cue sheet items 1-6; at most 4, no loops script, no 16-loop ramp, no heavy run). Heat rules unchanged: start gate under 58 C held 1 min (a second run only after cool-down under 58 C live), close 93 C held 10 s, hard stop 96 C held 3 s; each run counts toward the day's 3 runs / 15 min >= 85 C (expected nowhere near).
- Precondition line (first in the report): build + commit 705d0a8f, minutes since boot, ui_fps level, DJ mode state (OFF unless section 7 was done; if ON say so), one orchestrator + one ssh, no idle shells, rss before.
- Cues in his words: "Run A: play two decks, make a loop, then stop or mute it by hand, not on the beat. Say fine/odd/bad." then items 2-6 one at a time as the cue sheet lists them; "Run A is done, press Close." Same for B and C. He gives one line per item per run (fine / odd / bad + words, clock time for anything wrong).
- I record per run (health-stats.ps1, lane-lines.ps1, marks-dump.ps1): callback_marks lines, loop_keylock and tempo_master lines, late/gaps/xruns/stalls, cb_max p50/p95/max, cb_mean, rss, ui_fps level, zone temperature trace. I give NO judgment on the sound (his ear).
- CANNOT DO AS WRITTEN (tell Packaging/DEV5): (1) the launcher (launch-own/launch-inner) passes only HARVESTA_DATA_DIR and HARVESTA_NOTE_DIR; it has NO generic environment pass-through. Needs a small kit change (an -EnvPairs field in the job file, set before the app starts, for that process only) and a dry run on the MINI PC first, through its tester, before the Yoga. Until then runs B and C cannot be started from the launcher. (2) Item 4 "nudge, TAP, deck master" is his hands; a script `tempo` verb exists but a scripted tempo change is not a hand nudge: scripted tempo only if asked. (3) "the tester notes the run and time" = by my clock plus his spoken time; a clock offset between his watch and the Yoga clock is noted at the start.

## 9. HEAT RULING for tonight (Strategy, relayed by Packaging; replaces every "light only" line above)
1. ONE track's stems only: one deck, one separation. No second track, no repeat.
2. During the separation hvmon runs (v3, >= 60 s before the app) and I log the time at or above 85 C, time-weighted (awk on the zone column of samp.csv; heat-minutes.ps1 has a column-shift limit with extra columns), as TONIGHT'S OWN accumulation, counted separately from the day's base (about 12.8 min = 769 s before B1 plus later runs; the base is Strategy's figure, I do not recompute it). Running total reported after every phase.
3. Stop rules unchanged: plain close at >= 93 C held 10 s (after the first 90 s), hard stop of the OWNED pid at >= 96 C held 3 s; start gate under 58 C held 1 min.
4. If more than 2 min at or above 85 C accumulate tonight, NO further heavy work tonight: section 8 (HV-231 block) is skipped and moved to another evening.
5. The banner screenshots (each case a short launch) and section 7 (lid, light) may still run unless a stop rule fires.
6. If the zone is above 70 C after the separation, a cooling pause under 58 C live (held 1 min) comes BEFORE the banners. Nothing is closed or changed to cool it; I wait and read.
7. Report after each phase (precondition, models copy, separation/listen, banners, section 7, section 8): the running time at or above 85 C tonight and the zone peak.
Order tonight: precondition, exe + models local copy, free space, listen (one separation), cool-down if needed, banners, section 7 only on his yes, section 8 only if the budget and time allow.

- NEW RULE (Strategy option 1, HV-231 exe commit 705d0a8f): each listening pass quotes the loop_decks line from the health log (stems-events.ps1 prints it; text "deck made: shared on, split on, instant on" plus "; HARVESTA_LOOP_INSTANT='0' (read as off)" per switch set, "; shared off: split and instant are not used" when SHARED=0). The run is VALID only if it matches the env the launcher passed (launch-result.txt "env passed"); a MISMATCH = stop and report. Cue sheet: planning b031ab9/8b14450. The exe is copied to the Yoga only after the stems listen and banners, and only if section 9 lets section 8 run.
