# Saved configuration: design note (HV-226)

Status: PROPOSED, not confirmed. TOML is Strategy's proposal, not yet confirmed by name. Written 25 Nov 2026 by DEV2 for Strategy, from reading only (code at v1.1-candidate-b 063a746e plus the HV-197 work; no code run). Decisions it rests on: BACKLOG HV-226 (user, 25 Nov: a profile carries rig and personal preferences; two units of one model can do different jobs; a standard format; 1.2 work), ROADMAP 25 Nov "New devices go through set-up", V2-123 (Combine-wide store), ARCHITECTURE-platform 7.2 (shared header, forward only, backup before upgrade).

Wording rule (HV-148): where mappings are described in anything the user sees, no names of the user's own gear. Examples below say "unit", "model", "role".

---

## 1. What the app writes today

All files sit in the data folder (`library::data_dir()`, library.rs:296; `%APPDATA%\Harvesta` by default, movable, datafolder.rs). Written atomically with a `.bak` copy where noted (`safe_write::write_atomic`).

### 1.1 settings.txt (app.rs:2594 file, 2849 save, 2860-2925 to_text; read app.rs:2598-2608)

Plain `key=value`, one per line, written whole on close and on change (`Settings::save`, app.rs:2849; `save_settings` app.rs:1266). Split below: **R** = machine set-up (belongs to this computer, card, room or rig), **P** = personal preference (goes with the person), **?** = open, see section 10.

| Line(s) | Source | Split |
|---|---|---|
| `defaults_v` | app.rs:2877 (`DEFAULTS_V` 6, app.rs:2115) | header (format version, see 6) |
| `four_decks` | 2877 | P (derived from layout and deck count) |
| `eq` | 2877 | ? (mixer in the rig, but a preference of how it sounds) |
| `routing` | 2877 | R |
| `main_device`, `phones_device` | 2877 | R |
| `xf` (one letter per deck: L, R, T) | 2877 | R (follows the mixer's wiring) |
| `bpm_range` | 2877 | P |
| `layout`, `global_left`, `global_right` | 2891 | P |
| `auto_fade`, `bend_sens`, `beat_sync`, `key_open` | 2891 | P |
| `show_cover`, `show_phase`, `min_playtime`, `only_stopped`, `cruise_loops`, `reset_on_load` | 2891 | P |
| `rec_dir` | 2891 | R (a path on this machine) |
| `rec_prefix` | 2891 | P |
| `phase_sync_exit`, `sync_to_clock`, `snap`, `quant` | 2908 | P |
| `stems_load`, `stems_vocal`, `stems_library`, `load_stem_alt`, `stems_speed`, `stems_format`, `stems_library_compact`, `loop_limit_gb` | 2908-2913 | P (the heavy ones stay off by default) |
| `stems_dir` | 2910 | R (path) |
| `deck_*` and `booth_*` lines (`Prefs::deck_kv`, app.rs:2464): stop at end, duplicate, load next, cue to load, booth on/tint/scale, cue first beat, fade markers, reset mixer, bend progressive, keylock scratch, show result key, autodetect, bars per phrase, mouse snap, cup release, cue stab glide, deck count, tempo fader, grid mode, minute/bar markers, grid contrast/downbeat, stripe cues/grid, adv tabs, flavors, warning, playmarker, zoom | 2914 | P (`deck_flavors` also records which deck is a Remix, Live or Loop deck: P, because it is how the person works) |
| `g_*` lines (`Prefs::global_kv`, app.rs:2397): `g_show_global`, `g_tooltips`, `g_deck_focus`, `g_show_values`, `g_header_warnings`, `g_fullscreen`, `g_hidden`, `g_panels`, `g_mixer_eq`, `g_mixer_fkgcb`, `g_mixer_xf`, `g_layouts`, `g_update_check`, `g_update_install` | 2914 | P |
| `g_rec_split`, `g_rec_auto` | 2914 | P |
| `g_rec_source`, `g_rec_input`, `g_aux_device`, `g_sample_dir` | 2914 | R (a device or a path) |
| `g_power_plan`, `g_dj_*` (DJ power mode) | 2914 | R (this laptop) |
| mixer lines (`self.mx`, `ui_master::mixer_kv`) | 2914 | ? (levels and the mixer view: P, but a rig's trims are R) |
| FX lines (`eng.fx.save_kv`) | 2917 | P (the FX pre-selection and unit set-ups) |
| `out_dev=` (one per sound card, the output routing the card was last used with; `devices.lines()`) | 2920 | R |
| `audio_by_user` | 2923 | R |

### 1.2 keyboard.txt (ui_controller.rs:94-96 file, 153-162 save; keyboard.rs:1286 `Mapping::to_text`, `parse_all`)

All the user's keyboard and generic MIDI mappings in one file, a `# Harvesta PRO keyboard mapping` block each (so a mapping is separated by a blank line). Per mapping: `name`, `comment`, `target` (focus or deck A to D), `defaults` (keyboard only: default rows offered, HV-188), `device=midi<TAB>input<TAB>output` (ports named, or all/none), `sysex` lines, then the rows (control, deck target, mode, value, key or MIDI message, modifier conditions, encoder mode, invert, soft takeover, comment, In or Out). Written with plain `fs::write` (not atomic, no `.bak`): a gap to close at conversion (7).
Split: the **rows** are P (how this person wants a control to behave); the **port names** are R (they name this machine's devices) and the **device identity** is the unit's (4).

### 1.3 x1.txt (x1.rs:384-397 `X1Settings`, 444 `to_text`, 2171-2177 load/save)

`# Harvesta Kontrol X1 MK1 preferences v1` header, then `shift`, `hotcue` (layer modes), `led_on`, `led_off`, `first=a,b`, `second=a,b` (the decks of the first and second unit: left and right half), `unit1`, `unit2` (which serial is first and second), `calib.<serial>=` (knob calibration per serial). Written with `fs::write`.
Split: layer modes and LED levels are P; `first`, `second`, `unit1`, `unit2` are **roles and decks**: they move to the per-unit entry (4); `calib.<serial>` is per unit (4, R: a property of that physical unit).

### 1.4 x1-mapping-<serial>.txt (x1.rs:2155-2177 `mapping_path`, `load_mapping_from`, `save_mapping_to`)

One per unit seen, the serial reduced to upper-case letters and digits. The unit's whole mapping (Traktor's default when absent). Today the mapping is bound to the **serial**, which is why two units of one model cannot share a mapping and cannot take different jobs by role: the point of HV-226.

### 1.5 Rigs\<name>.rig (rig.rs:451-465 `Profile`, 515 `dir`, 523-531 `file_name`, `save`)

`# Harvesta PRO rig profile 1`, then `name`, `card`, `devices` (`;` list of device names the rig expects), then a **bundle**: a settings export of the Audio, Controller and Keyboard parts (rig.rs:454). So a .rig already holds settings.txt lines, keyboard.txt and x1 files inside one text.

### 1.6 Preferences export (ui_dialogs.rs:541-552 `io_files`, 543 names; ui_prefs2.rs:768-777 names and `io_file_ok`, 818 `FILE_MARK`)

`# Harvesta PRO settings export 1`, then `@@file <name>` sections for settings.txt, browser.txt, keyboard.txt, x1.txt and each x1-mapping-<serial>.txt, each section the file's text. Names are checked (`io_file_ok`: letters and digits only in the serial; path tricks refused, tested at ui_prefs2.rs:1467). Import chooses categories.

### 1.7 window.txt (winstate.rs:53 `to_text`, 110-119)

`x`, `y`, `w`, `h`, `ppp`, `maximized`. A **screen** fact: R (it depends on this display), never exported, never part of a profile.

### 1.8 browser.txt (collection.rs:2685 read, 2691 write; `BROWSER_FILE` ui_prefs2.rs:768)

The browser's columns, sort, view: P. It travels in the Preferences export today but is not named in HV-226; proposed as a **preferences** part (3).

### 1.9 Not configuration (left alone)

State and logs the app keeps for itself: the collection and History, stripes, the crash marker (crash.rs:101), the GPU choice file (gpu.rs:184-223, R but self-managed), handover.txt (handover.rs:55), the heat guard's thresholds (heatguard.rs:546), the DJ power mode's put-back file (djmode.rs). They stay as they are; the new store does not touch them.

---

## 2. Proposed files and folder layout (TOML, proposed)

One folder, `Config\`, inside the data folder (V2-123 moves it, section 9):

```
Config\
  profiles\<profile>.toml        the manifest of one profile (3)
  rigs\<rig>.toml                machine set-up: card, routing, devices, paths (R)
  prefs\<prefs-set>.toml         personal preferences (P)
  mappings\<model>\<name>.toml   one mapping per controller model (4)
  units.toml                     every unit ever seen: serial, model, role, overrides (4)
  window.toml                    screen state, never in a profile
  backup\                        copies of every 1.x file the converter read (7)
```

Why this split: HV-226 says "a profile carries both the rig and the personal preferences" (user, 25 Nov). So a profile is a **named pair of pointers** (a rig and a prefs set, plus unit roles), not one fat file; the pieces stay reusable (the same personal preferences with a home rig and a gig rig). The **bundle** (5) is what puts a whole profile in one file for transport.

TOML is proposed because it has comments, typed values and tables; the current `key=value` text has none and each reader hand-parses it. Reading cost is negligible (a few KB at start; the parse crate is the only new code).

---

## 3. The profile manifest

`profiles\<profile>.toml`:

```toml
[header]
kind = "combine.profile"
format = "1.0"
written_by = "Harvesta 1.2.0"

[profile]
name = "Gig"
rig = "gig-laptop"          # rigs\gig-laptop.toml
prefs = "my-prefs"          # prefs\my-prefs.toml
mappings = ["keyboard-default"]   # keyboard / generic MIDI mappings in use

[[unit]]                    # which unit takes which role in THIS profile
serial = "A1B2C3"
role = "left"
[[unit]]
serial = "D4E5F6"
role = "right"
```

A rig carries the card, routing, device names the rig expects (today `card` and `devices` of the .rig), `main_device`, `phones_device`, `out_dev` memory, `rec_dir`, `stems_dir`, the power-mode choices, `xf` and (open) `eq`. Prefs carry the P lines of 1.1, `browser.txt`, X1 layer modes and LED levels.

---

## 4. The per-unit entry and the mapping per model

Today the mapping hangs on the serial (1.4). Proposed: the mapping hangs on the **model**; the **unit** says which model it is and what it does.

`mappings\<model>\<name>.toml` holds what x1-mapping-<serial>.txt holds now (the rows), plus the header and `model = "..."`. A model can have several named mappings ("Default", "FX on left").

`units.toml`, one entry per physical unit:

```toml
[[unit]]
serial = "A1B2C3"
model = "x1-mk1"
mapping = "default"          # a name under mappings\x1-mk1\
role = "left"                # left | right | none (a unit of any model has a role)
decks = [0, 2]               # the decks this role drives (was x1.txt first/second)
calibration = "0.0123:0.9876,..."   # was calib.<serial>
[unit.overrides]             # per unit, changes to the model's mapping, as rows
```

Rules:
- Two units of one model share a mapping file but have their own `role`, `decks` and `overrides`: "left X1 maps to xx, right X1 to yyy" (user, 25 Nov, 1) is two units with the same model, different `mapping` or different `overrides`.
- A **role** can be reassigned without touching the mapping: swapping two units is two lines.
- Overrides are a short list of rows that replace the model's rows for this unit only; most users have none.
- A unit with an unknown serial is the new-device flow (8).

---

## 5. The bundle for transport

`bundle\<name>.combine.toml` (or a single `.toml` the user picks), one file:

```toml
[header]
kind = "combine.bundle"
format = "1.0"

[profile]  ...  # the manifest
[rig]      ...  # the rig it names
[prefs]    ...  # the prefs it names
[[mapping]] ... # every mapping the profile uses, with model
[[unit]]   ...  # unit roles and overrides (serial included)
```

Replaces both the .rig bundle (1.5) and the Preferences export layout (1.6), keeping their rules: names checked before anything is written, nothing outside the data folder, **import chooses what to take** (rig, prefs, mappings, unit roles), nothing is overwritten without a backup. Machine-local paths (R: `rec_dir`, `stems_dir`, `g_sample_dir`) are exported but flagged and not applied on import unless the person says so (a path from another computer is usually wrong). `.tsi` import and export stay as they are (`tsi_export.rs`, `midi.rs`): a mapping is imported from a .tsi into `mappings\`, and exported from there. Limit already known: a TSI cannot carry jog rows or pad LED rows (HV-197 note); the export names them.

---

## 6. The common header

Every file starts with `[header]`: `kind` (`combine.profile`, `.rig`, `.prefs`, `.mapping`, `.units`, `.bundle`), `format = "major.minor"`, `written_by`. Per ARCHITECTURE-platform 7.2: forward only. A 1.x build never reads these files (it keeps its own); a 2.x build reads every 1.x file (via the converter below); a build that meets a **newer major** refuses with a plain message and uses its default; the file is backed up before any upgrade. Minor versions add keys; unknown keys are kept, not dropped (so a newer minor survives a round trip through an older one).

---

## 7. Conversion of each 1.x file, with backup

One converter, run once at the first start of 1.2 and again from Preferences (Restore from a 1.x copy), never in the audio thread, never on a frame:

| 1.x file | becomes | notes |
|---|---|---|
| settings.txt | `rigs\<this-machine>.toml` (R lines) and `prefs\default.toml` (P lines) | split by the table in 1.1; unknown lines kept under `[unrecognised]` so nothing is lost |
| keyboard.txt | `mappings\keyboard\*.toml`, one file per `# Harvesta PRO keyboard mapping` block | port names go to the rig (R) as "this mapping's device"; rows to the mapping |
| x1.txt | prefs (layer modes, LEDs) and `units.toml` (first/second, unit1/unit2, calib) | `first/second` become `role` + `decks` per serial |
| x1-mapping-<serial>.txt | `mappings\x1-mk1\<serial>.toml` first, then merged by name if two serials hold the same rows | no row is changed |
| Rigs\<name>.rig | `profiles\<name>.toml` + its rig + prefs | the bundle inside is split like settings.txt |
| Preferences export file | read by the importer into the bundle path | an old export imports through the same converter |
| window.txt | `window.toml` | trivial |
| browser.txt | prefs part | |

**Backup first:** every file the converter reads is copied to `Config\backup\1.x-<date>\` before anything is written; a conversion that fails leaves the 1.x file in place and the app on its defaults with a plain message. The 1.x files themselves are **not deleted** (the person may go back; 1.2 and 1.1 can live side by side). Tests: one conversion test per 1.x file (HV-226 item 8), each from a real saved file of that kind, round trip back to the same rows, and a "damaged file" case each.

---

## 8. The new-device flow

User, 25 Nov: "Harvesta should ask for new X1s. New devices in general need to go through a new setup and configuration process."

One flow, no second one, reusing what exists:
1. **Detection** (exists, HV-197 build 2): the new-device prompt (`ui_addctl.rs`, `new_device_prompt`) lists MIDI ports at most every 3 s on drawn frames, silently at start, and offers a device that appears later. For a known X1 unit, the X1 module already sees the serial (x1.rs); a serial not in `units.toml` raises the same prompt.
2. **Known serial:** nothing; the unit takes its saved role and mapping. A known device never sees the flow again.
3. **Unknown serial of a known model (an X1 that is new):** one question: "Which role does this unit take over? Left, right, or none." It inherits that role's mapping, decks and overrides; the unit is written to `units.toml`. No guide.
4. **Unknown model:** the HV-197 **Add a controller** three-step flow (pick, ports, try) then the **guided set-up** (`rig.rs GUIDE`, now with jog, pads, loops, FX, decks C and D) if there is no ready-made mapping; the result is a mapping under `mappings\<model>\`, the unit gets a role of its own.
5. **First run** (HV-085, the first-run guide): the same flow, started from the guide's controller step; "Skip" always possible, re-runnable.

What the flow never does: send anything to a device it was not asked to; show all ports by default; auto-apply a mapping without the person's yes.

---

## 9. What moves to a Combine-wide folder in v2 (V2-123)

Per V2-123 and V2-072: user data lives outside a module's own folder, keyed by model and by module.
- `mappings\<model>\...`, `units.toml`, `profiles\`, `rigs\`, `prefs\` become `<Combine data>\config\`, with a `module` key (`harvesta`, later others) in prefs and profiles; **mappings, units and rigs are module-agnostic** (a controller and its role belong to the person, not to one program).
- The header's `kind` already carries the namespace (`combine.*`), so no file changes shape; only the folder moves, with the same backup step (the moves in datafolder.rs are the model).
- `window.toml` and browser/library state stay per module.
- To confirm with V2-050 (the Kit's mapping contract) and V2-070/071 (Kit config): whether the Kit reads the same TOML or a derived one. This note does not decide that.

---

## 10. Open questions for the user

1. **TOML**: confirm it by name (Strategy's proposal, 25 Nov). Alternatives are JSON (no comments) or keeping `key=value` (hand-parsed). Cost of changing the answer later is the converter only.
2. **eq** (mixer curve) and the **mixer lines**: part of the rig or of the person's preferences? Today they follow the person; proposed here as rig because they follow the mixer.
3. **xf sides**: the crossfader assignment follows the mixer's wiring (rig) or the person's habit (prefs)?
4. **Where profiles live when two people share one laptop**: one data folder per Windows user (today), or one folder with profiles per person? (Affects 9.)
5. **Overrides per unit**: needed in 1.2, or only roles and decks now and overrides later? (Saves the largest step in 11.)
6. **Conversion timing**: at first start of 1.2 automatically, or only when the person asks in Preferences? Proposed: automatically, with the backup, once.
7. **Old files after conversion**: keep the 1.x files forever (proposed), or offer to remove them later? (No removal without a named yes.)
8. **Machine-local paths on import**: not applied unless the person says so (proposed). OK?
9. **A unit with role "none"**: use it as a plain MIDI device with its model mapping, or ignore it?

---

## 11. Size and cost per step, with an efficiency line each

Sizes: S 15 calls, M 40, L 80. Run times are build and test minutes in the lighter routine (fast subset per change, one full suite at the tip, about 10 min). Run-time cost for all steps: files are read **once at start** and written **only on change** (as today); no polling; the converter runs once.

| Step | Size | Test and build cost | Efficiency line |
|---|---|---|---|
| A. TOML reader and writer with the common header, forward-only check, unknown keys kept | M | fast subset about 5 min, new unit tests | one parse at start (a few KB), no per-frame work; one new small crate |
| B. Split settings.txt into rig and prefs (the table in 1.1), both ways | M | fast subset; the existing settings round-trip tests move over | read once, write on change; the same number of writes as today |
| C. Mapping per model, `units.toml` with role, decks, calibration; the X1 module reads roles instead of serial first/second | L | engine-side touches avoided; X1 tests 5 min; full suite once | the unit lookup happens when a unit appears (plug-in), not per frame |
| D. Profile manifest and bundle export/import (replaces .rig and Preferences export), TSI kept | M | export/import tests, names-checked tests; one full suite | file work only on a button; no background work |
| E. Converter for each 1.x file with backup, one test per file and a damaged case each | L | one test per 1.x file; at least 8 tests; fast subset | runs once, off the screen thread; copies a few KB |
| F. New-device flow: role question for an unknown unit; hook to the HV-197 flow and HV-085 first run | S to M | UI tests plus visual check on the Yoga (not checked without the hardware) | no new polling: the existing 3 s on-drawn-frames look; nothing added to the frame |
| G. Overrides per unit (if question 5 says yes) | M | X1 tests | applied once at load |
| H. Move to the Combine-wide folder (v2, V2-123) | M, in v2 | datafolder-style move tests | one move at upgrade |

Total for 1.2: about A + B + C + D + E + F = M + M + L + M + L + S/M, roughly 8 to 10 working sessions of the lighter routine; one build per complete package. Not checked in any step without hardware: the role question for a real second unit, a new device appearing live, mapping behaviour on a real controller.

---

## What this note does not do

It does not change a file, a format or a default today; it makes no recommendation on licensing; it does not decide the Kit's format (V2-050). All TOML shown is a sketch to be confirmed at the design review.
