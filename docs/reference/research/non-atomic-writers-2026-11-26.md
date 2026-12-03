# Non-atomic writers of files the app reloads at start (desk, DEV4, 26 Nov, code at 2d49bbc9, non-test, `git grep -n -E "std::fs::write\(|fs::write\(|File::create\(" 2d49bbc9 -- app/src`, tests/bench/install-script lines filtered out by eye)

Reference: `safe_write::write_atomic` (safe_write.rs:20; temp + flush + rename, optional .bak, `read_recovering` fallback). Atomic already (temp then rename): loop_store.rs:207,257,741 (`.manifest.tmp` then rename), track.rs:558,810, stems.rs:1800, ov_cache.rs:102, power.rs:218 (tmp), update.rs part file, rollback part file; settings/browser/rigs use write_atomic (app.rs:2930, library.rs:306 `write_data`, rig.rs:532).

## Confirmed, per Packaging's question
- ui_controller.rs:976 is an EXPORT to a path the user picked in a save dialog (`rfd::FileDialog ... .save_file()`, ui_controller.rs:975): it can stay plain (a failed export shows "Could not save the mapping").

## Non-atomic writers of files reloaded at start (candidates for the same fix)
| file:line (2d49bbc9) | What | Reloaded at start? | Harm if torn |
|---|---|---|---|
| ui_controller.rs:161 | keyboard.txt (all keyboard/MIDI mappings) | yes (`KbState::load`) | mapping falls back to default |
| x1.rs:2168 | x1-mapping-SERIAL.txt | yes (`load_mapping_from`) | falls back to Traktor default |
| x1.rs:2175 | x1.txt (X1 prefs, unit serials, calibration) | yes | defaults |
| heatguard.rs:548 | heat guard limits file (`FILE` in the data dir) | yes (read at start, th_to_text/from) | limits revert to defaults (a user-chosen safety limit lost) |
| widgets.rs:1163 | wave mode file (`WAVE_MODE_FILE`) | yes ("keep it for the next start") | default mode |
| handover.rs:55 | Setup handover file (written by Setup) | yes, once | garbage is already handled (test handover.rs:76 writes garbage) |
| gpu.rs:184,188,223 | gpu bad/trying/good marker files | yes (start-up choice) | read tolerant by design; low risk |
| rollback.rs:82,234 | kept-exe note, skipped-versions list | yes | rollback metadata only |
| update.rs:437 | staged-update note | yes | update re-fetched |
| crash.rs:101,203 | crash marker / seen file | yes | by design best-effort |
| library.rs:743 | stripe cache (`save_stripe`) | yes (read when a song loads) | a cache; torn = recomputed (verify the reader checks the length; not read) |
| remix.rs:890 | remix wav write | (not config) | n/a |
Not config, ignore: recorder.rs (recordings), collection.rs:1972/1984 and library.rs:843 (user exports), stems.rs:1270-1669 (a `part` folder that is renamed whole), rectracklist.rs (outputs), soak/stream/heatguard 740/splash (temp diagnostics), model_dl.rs:200 and update.rs:409 (download part files, checksum-checked), health.rs:314 (append log).

## Verdict
Worth fixing with write_atomic (same one-line change, tested like HV-052): keyboard.txt, x1.txt, x1-mapping-*, and heatguard limits (safety setting), wave-mode file. The rest are caches, markers or best-effort by design. Not checked: each reader's tolerance of a torn file (I read only the writers, plus the keyboard/x1 loaders earlier); the heatguard FILE name and its reader were not opened.
