# Phase 4 Prep: Close-Exit Investigation & `Harvesta` → `DECKS` Rename Audit (`TA-01`)

## 1. Close-Not-Exiting (`apps/decks/app/src/app.rs:3157-3200`)

Observed in `App::closing_step`:
- `ctx.input(|i| i.viewport().close_requested()) && !self.closed_once` triggers:
  1. `stop_recording_and_wait(eng, 3s)`
  2. `on_close()` + `save_settings(eng)`
  3. `audio_sys.shutdown()`, `dj.stop()`, `power.shutdown()`, `stem_jobs.shutdown()`
- **Next diagnostic step when reproducing on Windows:**
  - Check the health log for `"a close request Harvesta did not ask for"` (if missing, `WM_CLOSE` / viewport close never reached `eframe`).
  - Verify whether an open **Preferences** secondary viewport (`ui_prefs2.rs`) intercepts/cancels close or keeps the event loop alive after `closed_once = true`.

## 2. `Harvesta` → `DECKS` Rename Checklist (`TA-01`)

Per `TA-01` (`choice-sheet-2026-11-29.md`):
- **Keep compatibility aliases:**
  - Exported collection XML root/app tags (for import compatibility).
  - Updater / existing install discovery (`harvesta_pro` / `Harvesta PRO` until Package Manager migration).
- **Rename to `DECKS`:**
  - Window title, About dialog, crash report header, power-mode file (`djmode.rs:2066` still has `"# Harvesta PRO DJ power mode"`), health log header, installer product name, and binary target (`decks.exe` alongside `apps/decks/`).
  - Legacy `"Harvesta PRO"` constants are already centralized in `apps/decks/app/src/old_names.rs` (`NAME`, `SHORTCUT`, `DB2_RESET_TASK`, `RECORDINGS_FOLDER`, `RIG_PROFILE_HEAD`, `WINDOW_TITLE_START`, `DEMO_ARTIST`, `RECORDING_ARTIST`) for migration/import compatibility.
