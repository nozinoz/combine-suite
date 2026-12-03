# Dev handoff, 14 Nov 2026 (from the Harvesta-dev session to the new attached DEV)

Written by the Harvesta-dev session when Packaging took over coordination. The old Dev stopped
at this point and took no new work.

## 1. Branches and worktrees

- Remote: `origin` = https://github.com/nozinoz/harvesta.git (private). Push there only. Never
  `harvesta-releases`, never `tools/release.ps1` (not until HV-092 is done).
- Code worktree: `C:\Claude\ArtCraft\Harvesta-rc33`, branch `rc37-integration`. All code goes here.
- Docs worktree: `C:\Claude\ArtCraft\Harvesta` (the main checkout), branch `v0.5` (Reqs/Packaging
  docs line: BACKLOG.md, reference/).
- `main` = `v0.5` = `rc37-integration` = **4a75a26** at the time of this note (pushed). Keep the
  three level: merge `rc37-integration` into `v0.5`, `git branch -f main v0.5`, fast-forward the
  rc33 worktree (`git -C ..\Harvesta-rc33 merge --ff-only v0.5`), `git push origin refs/heads/main`.
  (`main` alone is ambiguous with a tag name in this repo: use `refs/heads/main`.)
- Tag `v0.5.0-rc.44` -> 5efaf98 is pushed (rc.43 -> ac6faec also pushed).
- `hv083-mixtrack` is a local, unpushed branch (the Numark Mixtrack mapping and an ignored test;
  facts in `reference/mappings/` on that branch). HV-083 was since marked "done without hardware"
  by Packaging; decide whether to merge or drop it.
- There are many old `agent-*` worktrees under `Harvesta\.claude\worktrees\` and `Harvesta-b*`
  siblings: leftovers of earlier rounds, ignore them.
- Two worktrees `claude/hv091-pioneer-hv083-bbf88c` and `claude/hv020-remix-decks-d16fec` exist
  under `.claude\worktrees\` (created by the app for other sessions; not mine).
- `build-activity.log`, `craft.json`, `feed.json`, `questions.json`, `usage.json` in the main checkout
  are modified by other tools: never stage them. Stage files by name.

## 2. Last commits (rc37-integration)

- rc.44 (5efaf98): HV-094, HV-086, HV-079, HV-084 phases A-B, HV-091 part (b); version bumped in
  `app/Cargo.toml`, CHANGELOG line added.
- a98c580: Cargo.lock for rc.44.
- Before: 8276aa5 HV-084 A-B, the HV-091 (b) commit, the HV-086 commit, the HV-094 commit,
  d6e6f4e HV-079, f1c7bce the backlog audit.
- 646 tests pass (`cargo test --release --offline --quiet` in `app`, 140 s). One midi test can be
  flaky under heavy machine load; re-run it alone.

## 3. What was built today (all in rc.44, none on the Yoga yet)

- HV-011: measured, closed (ASIO open ~130 ms, first callback ~145 ms later; WASAPI 20-62 ms).
- HV-079 Loop Recorder External source: second ring in the ASIO input callback
  (`recorder::lr_block`, `Engine::ext_ring`), input pair = Preferences > Mix Recorder pair, Rec.
  Latency real (`looprec.rec_latency`, saved as `mx_lr_lat`), playback on `map.send` (else
  `map.master`). Choosing Ext sets `restart_audio` so the input opens. Needs a listening test on
  the DB2.
- HV-094 `workpool.rs`: up to 3 worker threads render decks (`render_frames`) in parallel; the
  audio thread takes jobs from the same queue and only waits for jobs already running.
  `Engine::pool_prepare()` is called from `rt::pair`. Load threads (`spawn_track_load`, stems
  load) run below normal priority (`sys::load_thread_priority`). Soak on the Yoga is still to do.
- HV-086: `frameprof` light mode (waveform columns halved when the frame code averages >12 ms),
  `soak::bench_verdict` at the end of every soak (health event `bench_verdict`, `bench.txt` in
  the log folder). Needs the Yoga 1-hour 4-deck run and the cold-rig test (HV-085).
- HV-091 (b): `collection::rekordbox_xml`, "rekordbox XML" in the Export Playlist dialog
  (ExportDlg.fmt: 0 M3U, 1 NML, 2 rekordbox). Not imported into rekordbox yet.
- HV-084 A-B: pref `stems_library` (Preferences > Loading), `App::queue_library_stems`,
  `StemJobs::skip`, `stems::remove`, "Remove Stems" in the track menu. Phases C (bar reuse, stored
  masks) and D (progressive stems while playing, risky) are NOT started.
- Edits in the rc33 worktree are all committed; nothing uncommitted except what is listed in the
  git status of the code worktree (clean at the time of writing).

## 4. Decisions in BACKLOG.md that apply

- HV-036 out of v1, HV-039 cancelled, HV-090 closed in v1 (v2).
- HV-058: complete for v1: LINK playlists out of v1, Traktor Pak out of v1 (no sample .pak; the
  only .pak files on the mini PC are Native Access's Chromium files). Remix Sets (.trak) and the
  stem icon were already built (284437d). Nothing to build.
- HV-091 (a): the user approved downloading Pioneer's published MIDI message lists for DDJ-400,
  DDJ-FLX4 and DDJ-FLX6, nothing else, into `C:\HvCapture\pioneer-docs` (not in the repo). Not
  downloaded yet. Mappings are written from those lists in the existing Harvesta Generic MIDI
  mapping text format (`Mapping::to_text` / `parse_all`), plus USB-id recognition and an offer in
  Set Up This Rig (`outputs.rs`, `ui_rig.rs`). They stay "built from the spec, not tried on
  hardware". Do not write them from memory.
- Order Packaging set: HV-011, HV-079 (done), HV-059, HV-092, HV-094 (done), HV-086 (done),
  HV-064, HV-058 (done), HV-084, HV-091, HV-083, HV-020 (Remix Decks, last).
- v2/v3 are paused until the user says so; only pick up v2 work Packaging passes on.

## 5. Capture session (HV-059, HV-092, HV-064) on the mini PC

Needs computer control switched on by the user (Settings in the Claude app); Packaging is asking
for it. One session of about 2.5 hours covers all three:

- HV-059: FX re-measure with the `fxcap` loopback recorder (`C:\HvCapture\fxcap`, test signal
  `fxtest120.wav`): Reverb, Reverb T3 (125-250 Hz hole), Iceverb max, Phaser, Tape Delay, Ramp
  Delay min, Bouncer middle, Delay and Filter LFO at max; 3 knob settings each.
- HV-092: Classic EQ sweeps (low/mid/high at min/25/50/75/max, log sweep + pink noise), channel
  filter (~8 positions both sides), FX dry/wet at 0/25/50/75/100 %, limiter static curve, attack
  and release. Knobs are set exactly with a temporary Traktor keyboard mapping ("Direct, set to
  value") that the settings restore removes. Then rebuild EQ/filter/D-W/limiter from textbook
  designs, delete `orig_dsp.rs` and `MECHANICS.md`, reword the 37 address citations. About 3.5 days.
- HV-064: Traktor captures of the External (no mixer column) and 4-deck Small layouts, for
  `reference/visual/`.
- Results of the first (cut-down) capture of 13 Nov: `reference/handoff/minipc-capture-2026-11-13.md`
  (stem deck level, no make-up gain needed). Synthetic input could not drag a stem file onto a
  Track Deck.
- **Settings backup and restore:** before touching Traktor, back up its settings folder
  (`C:\Users\nosta\OneDrive\Documents\Native Instruments\Traktor 4.4.1\`: Settings.tsi,
  collection.nml, Logs\Traktor.log) to `C:\HvCapture\tk-backup-<date>`. The last backup is
  `C:\HvCapture\tk-backup-1113` (restored and verified with `diff -rq`, IDENTICAL). The setting
  file was edited for WASAPI Shared Mode at 44.1 kHz for the run, then restored. Close Traktor
  with File > Exit; remove files it added (collection backup, history, cover art).
- Rules: Mouse Without Borders, Citrix and Signal are left alone; never delete/move/rename songs;
  no security, driver or power-plan changes; competitor apps only in research windows.

## 6. Build, installer, Yoga

- Build tools: WinLibs mingw on PATH (`C:\Users\nosta\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.MSVCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin`).
- Tests: `cd Harvesta-rc33\app; CARGO_TARGET_DIR=target-static cargo test --release --offline --quiet`.
  Tests that need `feature = "stems"` run only in the ASIO build:
  `CARGO_TARGET_DIR=target-asio powershell -NoProfile -ExecutionPolicy Bypass -File ..\tools\asio-probe\build-asio.ps1 test --release --offline --features asio,stems <filter>`
  (no `--` before the filter).
- Release exe (what goes on the Yoga): same script with `build --release --offline --features asio,stems`
  -> `app\target-asio\release\harvesta_pro.exe` (about 50.8 MB). The ASIO SDK is under `C:\SDK`
  (private: never in the repo, exe-adjacent files or a public release; the build script finds it).
  Demucs weights, GPU/VC runtimes, OpenVINO DLLs and the ASIO SDK are private.
- Tool lock test: `visual_tests::the_user_interface_never_locks_the_engine_inside_a_frame` allows
  11 `engine.lock()` in app.rs (HV-079 added one in `start_audio`); do not add UI-file locks.
- Per update: bump `app/Cargo.toml`, add the CHANGELOG line, commit, `git tag v0.5.0-rc.NN`, push
  the tag to the private origin.
- Yoga (test laptop; the Carbon is the backup): `ssh -i ~/.ssh/id_ed25519 nozzi@192.168.0.218`
  (cmd shell; run PowerShell by uploading a .ps1 and `-File`). Wi-Fi is flaky: for the 50 MB exe use
  `sftp -i ~/.ssh/id_ed25519 -l 8000 -b batch.txt nozzi@192.168.0.218` with `put` for new files
  (`reput` fails for new files), `reput` to resume, and always compare the SHA-256 after.
  Staging copies are in the scratchpad `...\scratchpad\yoga\` (`rc44.exe` sha256 starts
  `c9fa2b1a`, `install-rc44.ps1`).
- **rc.44 is NOT installed on the Yoga.** `install-rc44.ps1` is on the Yoga in `C:\HvTest\tools\`;
  `C:\HvTest\Harvesta-PRO-Setup-v0.5.0-rc.44.exe` there is a PARTIAL upload (30.8 MB of 50.8 MB):
  `reput` it (or `put` again) and check the hash before running the installer. The installer
  refuses while any Harvesta runs and keeps the previous rc in `C:\HvTest\backup-v0.5.0-rc.43`.
- Yoga tools in `C:\HvTest\tools`: `hv.ps1` (`start` / `close` / `dj`: starts Harvesta in the signed-in
  session via a one-off scheduled task, or closes it with WM_CLOSE; never kill), `kastop.ps1`
  (removes the keep-awake scheduled task), `keep-awake.ps1`, `ka-test.ps1`, `install-rc37..44.ps1`,
  `soakstart.ps1`, `soakread*.ps1`, `setup-test.ps1`, `close-setup.ps1`.
  A `\Harvesta\KeepAwakeTest` task was still registered when I looked (kastop reported 1 left); I
  did not create it today, so it may be Harvesta-test's. Check before removing.
- Yoga rules: no restarts without the user's OK; don't touch Harvesta there while Harvesta-test
  runs; tell Packaging before removing any Harvesta data file there.

## 7. Open items

- The batched Yoga round: HV-094 (4 Stem Decks, key lock +4 %, FX on, 10 min at 512 frames: no
  late callbacks, worst callback under 80 % of the period; Multi-Core off must restore
  single-thread behaviour; the slowest callback during track loads before/after, rc.42 soak max
  was 9.14 ms), HV-086 (`--soak 10 --four-decks` verdict, light mode events, 1-hour 4-deck run,
  cold-rig test HV-085), HV-084 (library option, Remove Stems), HV-091 (b) (the .xml opens).
  I told Harvesta-test rc.44 was ready and asked whether the Yoga was free; Packaging said it would
  start that round itself and asked for the installer path and sha.
- HV-079 needs the user on the DB2 (Loop Recorder Ext in External mixing).
- HV-095 (graphics surface-error handler) acceptance: display unplug and sleep/resume, user hands-on.
- HV-092 is "must before any further public release"; HV-059/HV-092/HV-064 wait for computer control.
- HV-084 C and D, HV-091 (a), HV-020 (Remix Decks), HV-083 are still to do.
- The HV-080 crash timer (`crash-pull.ps1 pull`, every 10 min, "Nothing new." when empty) was a
  session-only timer of the old Dev session and is now deleted. Re-create it in the new session if
  wanted: `powershell -NoProfile -ExecutionPolicy Bypass -File C:\Claude\ArtCraft\Harvesta\tools\crash-pull.ps1 pull`,
  then read `runs\crashes\new.txt`, analyse each report and message Packaging, then empty new.txt.

## 8. Traps for a fresh session

- Standing rules: never delete/move/rename songs (adding and editing on the Carbon is OK); no
  security, driver or power-plan changes; never kill processes (close with WM_CLOSE); MWB, Citrix and
  Signal are left alone; the gig laptop is never touched; no public release.
- Never copy Mixxx or GPL code; numbers are facts only. v2 (Combine Pro) code never goes through
  `release.ps1` or the public repo.
- Keep each file's line endings: BACKLOG.md is CRLF, most source files LF/CRLF as found. When
  scripting edits, write the Python script to a file with the Write tool: inline heredocs mangled
  backslashes (`\a` became a bell character) and `\\` collapsed.
- Bash `sleep N` chains and `/tmp` are blocked or are a different path than Windows Python's; use
  Monitor with an until-loop and the scratchpad directory.
- A test run's output file can contain an earlier command's output if you `cat` another file first
  in the same command; check the exit notice.
- The HV-013 note: the 9.14 ms slowest callback is from track loads; margin about 1.5 ms.
- Packaging is the session that was "Harvesta-Reqs"; message it by that name (it was renamed once).
