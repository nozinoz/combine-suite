# HV-226 design note: saved configuration (profiles and controller mappings). DESIGN ONLY, no code (DEV4, 26 Nov)

Facts are from the code at 2d49bbc9 (int.63), file:line as `git show 2d49bbc9:<file>`. Anything marked ASSUMPTION or ESTIMATE is not a fact. The file format is NOT decided: TOML is Strategy's proposal, not confirmed by the user (HV-226 row, V2-123).

## 1. What is saved today (1.x)
| File (in the data dir, `%APPDATA%\Harvesta`) | Holds | Reader | Writer | Safe write? |
|---|---|---|---|---|
| settings.txt | about 43 `key=value` keys read in `Settings::from_text` (app.rs:2687-2930) plus `g_*` prefs, `g_dj_*`, fx, layout, devices, paths, stems_*; first line `defaults_v=<DEFAULTS_V 6>` (app.rs:2182) | `Settings::load` app.rs:2677 via `safe_write::read_recovering` (HV-052) | `Settings::save` app.rs:2930 via `write_atomic(.., keep_backup=true)` (settings.txt.bak) | yes |
| browser.txt | music_folder, itunes_xml, favN, list layout/file defaults versions (collection.rs:2496-2691) | collection.rs:2685 | `library::write_data` library.rs:304 (atomic, no backup) | yes, no .bak |
| keyboard.txt | all Generic Keyboard/MIDI mappings, header `# Harvesta PRO keyboard mapping` per mapping (keyboard.rs:1287; `parse_all` :1325) | `KbState::load` ui_controller.rs:99 (plain read_to_string) | `KbState::save` ui_controller.rs:153: plain `std::fs::write`, NOT atomic | NO |
| x1.txt | X1 preferences: shift/hotcue mode, LED levels, first/second unit deck pairs, `unit1=`/`unit2=` serials, calibration (x1.rs:444-470) | x1.rs:2171 | x1.rs:2175 plain `std::fs::write` | NO |
| x1-mapping-SERIAL.txt | per unit mapping, header `# Harvesta Kontrol X1 MK1 mapping v1` (x1.rs:902), lines control TAB layer TAB job (x1.rs:979-1000) | x1.rs:2166 `load_mapping_from` (falls back to Traktor default) | x1.rs:2172 plain write | NO |
| Rigs\NAME.rig | `# Harvesta PRO rig profile 1`, name, card, devices, then an embedded settings bundle (rig.rs:451-490; save :532 `write_atomic`) | rig.rs:468 / `list` | rig.rs:532 | yes |
| settings export bundle (a file the user picks) | `Harvesta PRO settings export 1`, `@@file <name>` blocks of settings/browser/keyboard/x1/x1-mapping (ui_prefs2.rs:817-880; files allowed by `io_file_ok` :773) | `parse_bundle`; applied in ui_dialogs.rs (io_files :541) | `export_bundle` | n/a |
| .tsi import/export | Traktor Settings.tsi for generic MIDI mappings (ui_controller.rs:963, 1073; midi.rs and x1.rs tests with fixtures) | tsi importer | tsi exporter | n/a |

So today there is NO profile concept beyond the .rig (rig + embedded settings text) and no per-role X1 assignment (units are `unit1`/`unit2` by serial in x1.txt with a deck pair each, which is the seed of the "left/right" ask). Three of the controller files are written non-atomically.

## 2. Target layout (proposal; names are placeholders)
Common header on every file: `kind` + `major.minor` version (ARCHITECTURE-platform 7.2, forward only: 2.x reads every 1.x file; a 1.x build refuses a newer major with a plain message and uses defaults; no downgrade writer).
- `machine` (rig: devices, cards, paths, power/DJ mode) and `preferences` (personal: layout, behaviour): a split of settings.txt by key. `settings_cat` (ui_prefs2.rs:782) already classifies keys (Audio/Layout/Paths/Effects/Other), a starting map.
- `mappings\<model>`: one mapping per controller MODEL (X1 mapping text; each keyboard/MIDI mapping).
- `devices\<serial>`: per-UNIT record: model, role (left/right), decks, calibration, mapping reference. Two X1s of one model do different jobs (user ask 1). An unknown serial is asked its role (user, 25 Nov, a/b) through the HV-197 / HV-085 set-up, not a new flow.
- `profiles\<name>`: manifest naming machine + preferences + the device set; replaces the .rig.
- One bundle file for export/import replacing `.rig` and the settings export; .tsi import/export unchanged.
Reading cost: files read once at start, written only on change (HV-226 efficiency line).

## 3. Format: ASSUMPTION, alternatives, cost of changing
ASSUMPTION: TOML (human readable, comments, standard; serde on the screen thread only, never the audio thread, ARCH 8.1).
Alternatives: (a) keep key=value with a header (no new dependency; weak for nested per-unit data and arrays; the user rejected "home-grown"); (b) JSON (no comments, easy tooling); (c) RON or YAML (YAML is ambiguous; RON is Rust-only).
Cost of changing the format later: if all file IO goes through one `config_store` with `load_*`/`save_*` returning typed structs, a format swap touches that module and the conversion fixtures only (ESTIMATE 1 to 2 days); if types are serialised with derive in many places it touches every struct. So: build the typed structs and the store first, pick the format behind it.
Dependency: `git grep -n toml 2d49bbc9 -- app/Cargo.toml` printed nothing, so toml/serde are not direct dependencies in Cargo.toml (Cargo.lock not checked). Adding them is a size and licence line for the user.

## 4. Conversion from each 1.x file (versioning, backup, rollback)
Rules: on the first start of the new build with no new-format files, read each 1.x file, write the new files, and keep the originals untouched in `<data>\config-1x-backup-<date>\` (copy, not move) BEFORE any new file is written. Write everything with `write_atomic`. A marker file `migrated-from-1x` records the step. 1.x files are never deleted by us.
| 1.x file | Read | Written |
|---|---|---|
| settings.txt | all keys including unknown ones (kept in an `[extra]` table so nothing is lost); the `defaults_v` migrations run first exactly as now (app.rs:2691+) | machine + preferences by the key map |
| browser.txt | all keys | preferences (paths into machine) |
| keyboard.txt | `Mapping::parse_all` | mappings\<name> |
| x1.txt | `X1Settings::parse` | devices\<serial> from `unitN=`, role left for unit1 and right for unit2 (ASSUMPTION: matches how decks 1/2 vs 3/4 are paired today); prefs to preferences |
| x1-mapping-SERIAL.txt | `Mapping::parse` | mappings\x1 model if all units share it, else a per-unit override on the device record |
| Rigs\*.rig | `Profile::parse` | profiles\<name>; the embedded bundle is split with the same key map |
| settings export bundle | `parse_bundle` | still importable: converted on import |
Rollback: the backup folder plus the marker; "Go back to 1.x files" restores the copies, and a 1.x build still loads them (it reads only the old files, which we never changed).

## 5. Tests first (each is: file in, new file out, round trip)
1. For every 1.x kind a fixture (real files from a 1.1 install, the `defaults_v` 2..6 variants already used in app.rs:4390-4492 and ui_prefs2.rs:981-1210, x1 mapping fixtures, a keyboard.txt with two mappings, a .rig with an embedded bundle): convert and assert the typed values equal the old parse.
2. Round trip: old -> new -> typed == old -> typed; new -> write -> read -> equal.
3. Unknown keys and lines survive.
4. Backup made before any new file; a failure injected after file k leaves the old files readable and the app starts from them; the next start resumes.
5. A newer major is refused with the plain message and defaults.
6. Two X1s of one model with different roles each load their own assignment; a third unknown serial asks for a role (UI test); a known serial never asks.
7. Atomic-write tests for the three files that are not atomic today.
8. Hardware-agnostic wording scan (HV-148) on every new user-visible string.

## 6. What must NOT change for 1.1 users
- int.63's settings.txt, browser.txt, keyboard.txt, x1.txt, x1-mapping-*.txt and .rig files must still load unchanged in the new build (they are the migration input), and a 1.1 build must still load them after a rollback (we never modify them).
- No keys renamed in the 1.x files; `defaults_v` stays 6 in 1.x. Export bundles made by 1.1 import in the new build.
- This is 1.2 work (user, 25 Nov); nothing merges into the 1.1 line. First start after conversion must behave identically at the gig (a golden test on a real rig's files).

## 7. Risks
- Crash mid-write: `write_atomic` exists and gives a `.bak` (settings only today). The three controller files lack it. A power cut during a mapping save can leave a half file; `read_to_string` then parse falls back to the Traktor default, so the user's mapping would silently vanish. This is a real 1.x gap, a small fix that could go to a 1.1.x on its own (INFERENCE from ui_controller.rs:153 and x1.rs:2160-2175, not reproduced).
- Two writers: autosave vs close save are serialised inside `write_atomic` (safe_write.rs:9). The UI `KbState::save` and the X1 thread writing x1.txt are not covered; one `config_store` owner or lock fixes it.
- The split loses data if the key map misses a key: hence the `[extra]` table and test 3.
- Old and new files both exist during migration: the new build must never write the old files, or a 1.x rollback would see edits it cannot trust. Decision proposed: write new only; rollback restores the pre-migration copies and loses changes made after migration, said in words.
- Format not confirmed (section 3): do the typed structs first.
- Role by serial: a replaced X1 (new serial) needs the ask step; nothing syncs a unit across laptops.

## 8. Effort estimate by file (ESTIMATE, DEV days, desk, not measured)
| Work | Days |
|---|---|
| config_store + header/version + atomic IO (new module, tests) | 1.5 |
| settings.txt split + key map + extra table (app.rs keys, ui_prefs2 export categories) | 3 |
| browser.txt, keyboard.txt, x1.txt, x1-mapping: four small readers/writers, made atomic | 2 |
| devices/roles, per-unit assignment, role ask step reusing HV-197/HV-085 UI | 3 |
| profiles replacing .rig (rig.rs) + one bundle (ui_prefs2, ui_dialogs) | 2.5 |
| conversion + backup + rollback + the tests above | 3 |
| Yoga check (frames, a real install's files) | 0.5 |
Total about 15 to 16 DEV days. M as a design, L to build. The format decision changes only the first row.

## 9. Not checked
Cargo.lock for toml/serde; the full key list beyond the count of 43 (my match-arm grep may miss multi-pattern arms); other data-folder files (collection db, window file, Crate) are outside this note; nothing was run.
