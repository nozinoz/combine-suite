# Guided first-run setup (HV-149)

Status: DRAFT 2026-11-17, for V2.0 REQ and the user. Source row: HV-149 in `reference/requirements/BACKLOG.md`. Joins up HV-002, HV-003, HV-046 to HV-049, HV-061, HV-062, HV-085, HV-088, HV-146 and HV-148.

Code references are to `origin/main` (a648b073) as `file:line` under `app/src/`. The local checkout is stale, so line numbers will not match it. Nothing was run; this is a reading of the code, so "built" means "the code is there", not "seen working".

The user's requirement (16-17 Nov 2026, verbatim): "I want to spend some time working on the inevitable issue, new users with very different controllers. so a seamless first install, with the guide asking where the local music files are, whether they are ok with file locations, what tools they used previously, what hardware they intend to use, what sound cards they have based on what we (the installer script) can see, what mixers they intend to use (internal/external), some questions for fundamental settings, essentially a guided walk through of key settings to properly install the software and walk them through the setup processes and checks for connecting hardware and setting up / adding controllers and configuring them ( controller mappings). this must be prioritised."

---

## Part 1. What exists today

### 1.1 The flow, screen by screen

There are two separate programs-in-one: the Setup wizard (the exe under another name), then the app's own first start. They do not talk to each other: Setup collects no answers, and the app's first start asks the rig guide's questions, but not the music-folder, data-location, previous-tool or fundamental-settings questions.

**A. Setup wizard** (`setup.rs`, `install.rs`). Five pages, `Page` enum at `setup.rs:93`; buttons at `setup.rs:276`. The exe is "the setup" when its file name contains "setup" or `--setup` is given (`install.rs:20`).

| # | Page | What it does | Ref |
|---|------|--------------|-----|
| 1 | Welcome | Says what Setup will do. Text still says "Four-deck DJ software" (HV-148 wants no "four decks"). If already installed, says it will update. | `setup.rs:338-360` |
| 2 | System check | Runs `syscheck::run_all` on a thread. Rows: Windows, Memory, Disk space (Block under 100 MB, Warn under about 2 GB), Screen, Graphics, Sound output count, Audio devices (ASIO drivers listed from the registry, as information), Controllers (MIDI ports and X1 USB units, as information), Runtime, Updates (GitHub reachable). Only a Block stops the install. | `setup.rs:362-387`, `syscheck.rs:48-217` |
| 3 | Options | Install folder (default `C:\Program Files\Harvesta`, `install.rs:11`), Start menu and Desktop ticks, a note that older copies are removed and settings are kept. | `setup.rs:389-422` |
| 4 | Installing | Four steps: ask Windows for permission (one UAC prompt), copy the exe and give the user write access, shortcuts and Settings > Apps entry, remove older copies. | `setup.rs:186-223`, `setup.rs:424-451`, `install.rs:56` |
| 5 | Done | Path, uninstall hint, list of removed older copies, "Start Harvesta PRO now" tick. | `setup.rs:453-477` |

Setup never asks anything about music, hardware, mixers, previous tools or settings. The System check lists sound devices and controllers as information only (the user made it hardware-agnostic at rc.36, HV-003). It has no answer it keeps.

**B. First start of the installed app.** "First start" means the settings file does not exist (`app.rs:596`).

1. DB2 shortcut first: if a Xone:DB2 is on USB and the user has not chosen audio, the app sets it up before the sound card opens (External, 48 kHz, 512, A 1/2, C 3/4, B 5/6, D 7/8) and the guide is skipped (`app.rs:597-625`, HV-047; the choice logic is in `outputs.rs` and `db2.rs`). This is the user's own rig path and must keep working.
2. Otherwise the "Set Up This Rig" window opens at step 1 (`app.rs:619-631`, `open_rig_guide` at `ui_rig.rs:165`). It is a floating egui window, not full screen, with a clickable step bar and Back/Next/Close (`ui_rig.rs:302-366`). Steps (`ui_rig.rs:17`):
   1. Devices: scans USB ids and MIDI ports against a built-in known-device table (`rig::KNOWN`, `rig.rs:52`), shows each with driver state, a plain missing-driver notice and "Run an installer..." (only on click, `rig.rs:213`, `rig.rs:237`, `ui_rig.rs:367`). Lists "other MIDI controllers" it does not know. Also holds the "Find moved music" button when tracks are missing (`ui_rig.rs:395-403`, `ui_rig.rs:253-300`). Read-only.
   2. Sound card: lists every device from `dev_infos` with host, output count, "(suggested)" and "(in use)"; `rig::best_card` (`rig.rs:297`) prefers a DJ mixer's card, then most outputs, then ASIO. "Use this sound card" applies the card, its routing and mixing mode (`rig::plan_for`, `rig.rs:273`; `rig_use_card`, `ui_rig.rs:412-468`). Rule: 2 outputs, master only with a note about cue; 4 or more, master 1/2 and cue 3/4; DJ mixer or 8 or more outputs, External with one deck per pair.
   3. Buffer: automatic test, 128 to 1024 frames, 8 s each, smallest first, first clean one kept; refuses while a deck plays; restores the old buffer if none is clean (`rig.rs:336-450`, `ui_rig.rs:470-547`).
   4. Mixer: Internal or External radio, with a suggestion from the card (`ui_rig.rs:549-571`).
   5. Controllers: known controllers get a ready-made mapping on one click (`rig_ready_made`, `ui_rig.rs:606`); unknown MIDI ports get a Guided set-up of 26 two-deck steps with Skip, Undo and a duplicate refuser (`rig::GUIDE`, `rig.rs:614`; `Guided`, `ui_rig.rs:75-146`; `rig_guided`, `ui_rig.rs:632-675`). It writes a mapping and saves it, replacing the device's other mappings.
   6. Check: one button that opens the pre-gig check (`ui_rig.rs:677`, `ui_devices.rs:24`).
   7. Rig profile: save sound, routing, mixing and mappings under a name; export and import as a file for a USB stick; use or delete (`rig.rs:451-580`, `ui_rig.rs:685-784`). A saved profile is offered again when matching gear is plugged in, never switched silently or while a deck plays (`ui_rig.rs:786-843`).
3. Preferences opens as a full-window setup screen only in screenshot runs (`app.rs:622-626`), so a real user never sees it.
4. The collection loads. If no collection file exists (`browser_logic.rs:244`): `~/Music` (if it exists) becomes the music folder with no question, the old `playlist.txt` is carried over, `offer_traktor_on_first_start` runs, and all music folders are imported (`browser_logic.rs:297-316`, `library.rs:283`). Import then queues analysis of every new track because `analyze_on_import` defaults to true (`collection.rs:2517`, queue at `browser_logic.rs:1248`).
5. The Traktor offer (`ui_dialogs.rs:597-662`): looks in `Documents\Native Instruments` for the newest `Traktor x.y.z` folder with a collection or X1 .tsi (`collection.rs:2019`); a dialog with ticks for collection and X1 mapping, "Bring it in" or "Not now", read-only; remembered by the file `traktor_offer_done`; repeatable from File > Import from Traktor (`ui_dialogs.rs:1747`). It opens at the same moment as the rig guide, so the two windows can overlap (not checked on screen).

**C. Later entry points.** Help > Set Up This Rig (`ui_dialogs.rs:1791`), Preferences > Global Settings > "This Rig" button (`ui_settings.rs:1070-1078`), Controller Manager > Add > Guided Set-up (`ui_controller.rs:932`, `:818`). Help > Devices and the pre-gig check (`ui_devices.rs`, `pregig.rs`).

### 1.2 The parts the guide would send people to

- **Device detection.** USB instance ids (`sys.rs:73`), MIDI input names (`sys.rs:125`), `audio::list_devices(host)` giving name, output count, rates, format and driver buffer range (`audio.rs:437`, `DevInfo` at `audio.rs:405`); drivers from `audio::drivers()` with ASIO only in `--features asio` builds. No HID enumeration beyond the X1's own USB path (`x1.rs`, `devprobe.rs`). MIDI output ports are listed for LEDs (`rig::out_port_for`, `rig.rs:666`).
- **Audio Setup and Output Routing** pages (`ui_settings.rs:808`, `:1208` driver row), Traktor-order pages (`PAGES`, `ui_settings.rs:31`).
- **Controller Manager.** Add menu: Generic Keyboard, Generic MIDI, Import from Traktor (.tsi), Guided Set-up, built-in X1 (`ui_controller.rs:907-940`). Learn toggle assigns the next note or CC to the selected row (`ui_controller.rs:1204`, `:1683`). Assignment Table with conflict warnings (`rig::midi_clashes`, `rig.rs:799`). .tsi import covers generic MIDI via the 546-ID table (HV-062). X1 editor with live lighting (`ui_x1map.rs`, `ui_controller.rs:874`).
- **Ready-made mappings** exist for Mixtrack Pro FX, DDJ-400, DDJ-FLX4 and DDJ-FLX6, built from makers' MIDI charts and "not tried on the hardware" (`rig.rs:52-117`, `controllers.rs`).
- **Data location.** Data lives in `%APPDATA%\Harvesta` (`datafolder.rs:36-75`); File Management > Directories > "Root Dir" moves it at the next start, refusing a music folder or Program Files (`ui_settings.rs:1883-1930`, `datafolder.rs:315`). `HARVESTA_DATA_DIR` makes a fresh-machine test (`datafolder.rs:40`).
- **Music folders.** File Management > Music Folders list with add and remove (`ui_settings.rs:1960`); `import_folders` (`browser_logic.rs:483`). Moved music: Relocate and "Find moved music" (`ui_rig.rs:253`). Tag writing is shown greyed on "Do not write any tags to files" (`ui_settings.rs:1874-1880`); `tags.rs:1` states Harvesta never writes to a music file (HV-050).
- **Importers.** Traktor collection, playlists and X1 .tsi (HV-061). iTunes Library XML is read for browsing only, from a path in File Management (`browser_logic.rs:852-880`). No rekordbox, Serato or Mixxx importer exists (grep finds none).
- **DJ power mode** (Global Settings > Power): an older tick "Switch to the DJ power plan while playing", default on (`ui_prefs2.rs:332-338`, `app.rs:1998`), and DJ power mode (HV-088) with Mild and Aggressive presets, every feature off by default ("defaults_are_all_off", `djmode.rs:1414`; rows at `ui_prefs2.rs:344`).
- **Heavy-job settings today.** "Make stems for the whole library" is off by default (`app.rs:1940`, reset at `:3260`) but has no size warning (`ui_settings.rs:2123-2131`). "Analyze new imported tracks" and "on load" default ON (`collection.rs:2517-2518`, `ui_settings.rs:1843`). `import_at_startup` is off.

### 1.3 Cross-check against the backlog rows

| Row | What it asks | State in code | Gap for first-run |
|-----|--------------|---------------|-------------------|
| HV-002 wizard | Dark Welcome > Check > Options > Install > Done | Done (accepted). `setup.rs` | Collects no answers; no hand-off to the app |
| HV-003 dependencies | System check lists hardware as information | Built, user not yet seen it. `syscheck.rs` | Check is Setup-only; not re-runnable from the app; text names "Native Instruments Kontrol X1 MK1" at `syscheck.rs:193` |
| HV-046 Devices page | DB2, X1s, laptop, health, fixes | Built, never tried on real devices. `ui_devices.rs` | Page is organised around the owner's rig (DB2 section, X1 serial sections, `ui_devices.rs:1`, `:55`, `:372-390`); only X1 has "Test LEDs" (`ui_devices.rs:385`, `x1::led_test` `x1.rs:2214`) |
| HV-047 plug and play | Known device sets itself up | Built, unit-tested only. `app.rs:597`, `outputs.rs` | Hard-wired to DB2 and X1 serials; stays as is |
| HV-048 mapping editor | Press a control, click what it does; clash flags; .tsi import | Built for the X1 (`ui_x1map.rs`), Generic MIDI Learn and Assignment Table (`ui_controller.rs`) | Learn is per selected row, not a guided "test your controls" step; no live "this control moved" confirmation page |
| HV-049 pre-gig check | One click, pass or fix list | Done, ran clean in soaks. `pregig.rs` | Wording and items still gig-rig first (e.g. `pregig.rs:378-394` name the Xone:DB2); `rig_stream_item` (`pregig.rs:678`) is the generic form |
| HV-061 Traktor first-start offer | Offer import once | Built. `ui_dialogs.rs:597` | Only Traktor; independent of the guide; settings part not covered |
| HV-062 .tsi generic MIDI | Import Traktor generic mappings | Built, no real export tested | Fine as a choice in the controllers step |
| HV-085 any rig | Guide, buffer test, controllers, profiles, moved music | Built at rc.36/37; cold-rig test (15 min) not run by the user | See 1.1 B: the guide is 7 steps, opens only on first start, and lacks music folders, previous tools, intended hardware, fundamentals, test tone, output-by-output checks |
| HV-088 DJ power mode | Mild and Aggressive, off until ticked | Done | The guide only mentions the power plan in a check; it does not ask |
| HV-148 hardware-agnostic | No model names in what users see | New, 1.0.1, S-M | See 1.4 |
| HV-146 + heavy-jobs rule | Heavy whole-library jobs off by default with time, CPU and disk warning | New, 1.0.1 | `analyze_on_import` defaults ON and runs at first import; library stems warn about nothing |
| HV-149 | This spec | New | All of Part 3 |

### 1.4 Built, half-built, hard-wired

**Built and reusable as is.** Installer and System check; device scan and driver notice; sound-card ranking and routing plan; buffer test; internal/external choice; guided learn for unknown MIDI controllers (26 steps); ready-made mappings for four known controllers; .tsi import; rig profiles with export and import; Find moved music; pre-gig check; Traktor first-start offer; DJ power mode; data-folder move; fresh-machine switch (`HARVESTA_DATA_DIR`).

**Half-built.**
- The guide opens only when the settings file is absent and it is not the DB2 shortcut, and only as a floating window with a step strip that lets people jump anywhere (no first-time order, no per-step "done" state, no summary at the end).
- No music-folder question: `~/Music` is imported silently (`browser_logic.rs:297-314`).
- No data-location question or confirmation of any path.
- No output test: there is no test tone per output pair or per channel anywhere in the app (the only tone is in unit tests, `engine.rs:2705`, `outputs.rs:634`). The only audible proof today is "play a track".
- No cue check for internal mixing beyond a text note on 2-output cards.
- LED test exists only for the X1 (`ui_devices.rs:385`, `pregig.rs:535`); generic MIDI controllers with LED out rows get no test.
- No "test your controls" page after mapping.
- Other-tool imports: Traktor only. iTunes is browse-only. rekordbox, Serato, Mixxx: none.
- No answer is stored from "intended hardware", so the guide cannot adapt its steps (e.g. skip sound-card steps for a laptop-only user).
- Returning-user rule is implicit: first-start test is "no settings file" (`app.rs:596`). There is no "setup completed" flag and no per-step status, so a user who closes the guide half way never sees it again by itself.

**Hard-wired to the owner's rig (HV-148 says it must not be what users see).**
- `rig::KNOWN` lists "Xone:DB2" and "Traktor Kontrol X1 MK1" with setup sentences and driver text (`rig.rs:52-77`); shown as "maker name" lines in step 1 and 5 when one is plugged in. That is a device naming itself, which HV-148 allows, but the setup sentences ("two units control decks A+C and B+D") and "A 1/2, C 3/4, B 5/6, D 7/8" in `plan_for`'s note (`rig.rs:279`) read as the owner's rig.
- `syscheck.rs:193-194` prints "Native Instruments Kontrol X1 MK1 (driven directly)" in Setup; `setup.rs:341` "Four-deck DJ software"; `setup.rs:635` mentions "Xone:DB2 reset".
- Audio Setup shows a permanent "Use the Xone:DB2 set-up" button and DB2 hints (`ui_settings.rs:1246-1266`, `:1132`).
- Help > Devices is a DB2 and X1 page (`ui_devices.rs:1-55`, `:372-390`); the pre-gig check's gig-rig items name the DB2 and X1 serials (`pregig.rs:313-545`).
- Controller Manager has a "Kontrol X1 MK1" tab and "built in" entry (`ui_controller.rs:886`, `:936`); `X1_EXPECTED` serials (`ui_controller.rs:265`).
- `rig_use_card` and `rig_expect` special-case the DB2 (`ui_rig.rs:229-231`, `:456-458`).
- A string scan test of everything user-visible, as HV-148(4) asks, does not exist yet (one test only checks Setup rows, `syscheck.rs:252`).

---

## Part 2. Prior art

Sources are the vendors' own docs where I could fetch them; the rest are forum posts or search snippets and are marked. Quotes are kept to a few words. Nothing was run.

### 2.1 Traktor Pro 4

From `reference/manuals/Traktor-Pro-4-Manual-English.txt`, lines 314-360, and the HV-085 note in the backlog (Reqs 2026-11-10). There is no wizard in the manual. "Configuration Steps" are three: import previous data, external audio interface, layouts (lines 318-331).
- Order: (1) on first start it "will ask if you want to import your previous data" by copying it to a new folder, leaving the old data alone (line 334); (2) connecting an external interface sets Mixing Mode to External by itself (line 325); (3) layouts.
- Sound: Preferences > Audio Setup, pick the device; Output Routing, pick master and monitor pairs (lines 346-352). Mixing Mode Internal or External. Manual setup of the interface: "Internal under Mixing Mode", master pair, monitor pair, optional record pair (lines 349-351).
- Music folders: via the Browser tree, "Import Music Folders" (line 1845). Not asked at first run.
- Controllers: Preferences > Controller Manager, Add (Generic Keyboard, Generic MIDI, Import .tsi, built-in mappings), Learn, Assignment Table. Native devices are configured by NI's separate Controller Editor and Native Access for drivers.
- Tests: none built in (no test tone, no LED test in the manual).

### 2.2 rekordbox

Sources: rekordbox FAQ and the rekordbox 7 manual (<https://rekordbox.com/en/support/faq/> and <https://cdn.rekordbox.com/files/20250718115648/rekordbox7.1.4_manual_EN.pdf>); I read only search snippets, not the manual body, so details below are limited to what they showed.
- Audio: Preferences > Audio has a "Mixer Mode" (Internal or External) and "Output channels" for PERFORMANCE mode (<https://rekordbox.com/pl/support/faq/trouble-shooting-5/>). For Pioneer mixers, a separate Setting Utility sets the mixer's output per channel.
- Library: imports from iTunes via an Advanced > Database setting (older manual, snippet). The snippets found no first-launch wizard and no built-in Traktor or Serato import; third-party tools convert through rekordbox XML (<https://www.digitaldjtips.com/reviews/dj-conversion-utility-4-0/>). Newly imported tracks start analysis automatically (<https://wearecrossfader.co.uk/blog/pioneer-dj-rekordbox-software-review-guide/>).
- Not confirmed: whether a first-run screen exists in rekordbox 7; test tone; mapping choice. Hardware is mostly Pioneer, so mapping is built in.

### 2.3 Serato DJ Pro

Sources: Serato support, <https://support.serato.com/hc/en-us/articles/10173685541775> and manuals found by search.
- Design: officially supported hardware "unlocks" the software, so there is no manual MIDI mapping or audio routing to do; the setup screen has tabs DJ Preferences, Audio, Library + Display, Mixer, MIDI (shown only with hardware connected) and Expansion Packs.
- Audio tab: USB buffer size setting for latency.
- MIDI: a MIDI Assign mode, entered with the MIDI button, for secondary controllers.
- Library: "Show iTunes Library" tick under Library; Serato's help says Apple Music/iTunes import is not supported on Windows (search snippet, not read in full).
- No first-run question flow, no test tone found.

### 2.4 Mixxx (open source; files cited)

Sources: manual <https://manual.mixxx.org/2.5/en/chapters/getting_started>; code <https://github.com/mixxxdj/mixxx>.
- Music: on first launch Mixxx asks for the music folder before anything else. `src/coreservices.cpp`, `CoreServices::initialize()`: when `loadRootDirs()` is empty, `QFileDialog::getExistingDirectory` with "Choose music library directory", then `m_pLibrary->requestAddDir`. On mobile targets it takes the platform Music folder without asking.
- Analysis: the manual recommends analysing tracks before a set and also analyses a track the first time it loads (manual "Getting Started").
- Sound: not a wizard. Preferences > Sound Hardware; the manual says to choose internal mixing outputs when there is no external mixer, and to use the controller's inputs if it has a card. `src/preferences/dialog/dlgprefsound.h` has `queryClicked()` (Query Devices), `slotResetToDefaults()`, `slotApply()`, buffer and sample-rate slots; it lists no hardware test (I read the header only).
- Controllers: `CoreServices::initialize()` creates `m_pControllerManager` with no first-run controller step (the excerpt shows none). The learning wizard is `src/controllers/dlgcontrollerlearning.h` and `.cpp`: pick a target control from a menu or by clicking it in the GUI, listen for MIDI (`startListening`, first and last message timers), then retry, cancel, preview or commit the mapping (read from the header; the step content of the .cpp was not read).
- Imports: other tools via Library preferences and the iTunes/Rhythmbox/Traktor tree views (not verified in this pass).
- Mapping choice: shipped presets selected per controller in the Controllers preferences (not verified in this pass).
- Note: Mixxx's mappings are GPL; only the facts of its flow are used here (v1 rule in HV-085).

### 2.5 djay (Algoriddim)

Sources: <https://help.algoriddim.com/user-manual/djay-pro-windows/getting-started/audio-settings> and <https://help.algoriddim.com/topic/first-steps/audio-setup>.
- Order: Mixer mode, Main output, Pre-cueing, then a Windows-only Audio Buffer Size; "Reset to Defaults" restores routing for connected hardware.
- Mixer mode: Internal (mix in djay, e.g. with a MIDI controller) or External (separate channels to an outside mixer or interface).
- Controllers: for a supported plug-and-play controller djay "will automatically detect the controller" and configure the audio; others need a custom MIDI mapping.
- Cue without a controller or second card: "Split Output" puts master on one side of a stereo cable and cue on the other, with a split cable.
- Test: a manual pre-cue test: play a track on each deck, move the crossfader, hear master in speakers and cue in headphones. No generated tone.
- Windows cue problems are common in the forum (community posts, treat as anecdote): sound cards show as 2 channel unless Windows is set to a multichannel layout, and some controllers' headphone outputs are unsupported (<https://community.algoriddim.com/t/using-external-usb-sound-card-for-pre-cueing-windows-djay-pro/8714>).

### 2.6 VirtualDJ

Sources: <https://virtualdj.com/manuals/virtualdj/settings/audiosetup.html> and hardware manuals, e.g. <https://virtualdj.com/manuals/hardware/numark/mixdeck/setup.html>.
- First launch: an Audio Setup for Master Output only is made by itself (search snippet from the manual).
- Presets: basic icons (speakers, speakers plus headphones, separate decks) that apply common settings which can then be adjusted; audio profiles saved and recalled.
- Detection: supported sound cards and controllers are shown, and clicking the device's button creates a "pre-defined Audio Setup for the device"; a detection window appears when a supported unit is first connected, with a "Use Soundcard" style button (hardware manual snippet).
- No test tone or LED test found in the pages read.

### 2.7 Lessons for Harvesta

1. Nobody asks music folder, sound card, controller and previous tools in one guided order. Mixxx is the only one that asks the music folder first. Harvesta's chance is the single ordered walk.
2. Mixer mode is always an explicit Internal or External choice with output pairs (Traktor, rekordbox, djay). Harvesta already derives it; the guide should still ask in words ("Do you mix on the laptop, or on a separate mixer?").
3. Everyone leaves the cue check to the user (play a track, move the crossfader). A generated tone per output pair is better and none of them has one.
4. Detected supported hardware gets a one-click preset (VirtualDJ, djay, Serato). Harvesta has this for four controllers plus plug-and-play; unknown controllers get Mixxx-style learn.
5. Starting analysis of everything on import is the norm (rekordbox, Traktor, Mixxx); Harvesta's own rule says to ask first.

---

## Part 3. The spec

### 3.0 Principles

1. **One walk, first start, in a fixed order**, with a visible list of steps and a state per step (Not done, Done, Skipped, Needs attention). The jumpable strip stays; the order is the default.
2. **Every step is skippable and re-runnable.** Entry points: Help > Set Up Harvesta... (whole walk, with a step list that shows state), and each step is also reachable from its Preferences page by a "Run this step again..." button (Audio Setup, Output Routing, File Management, Controller Manager, Global Settings). "Skip" never blocks and never leaves a half-applied change.
3. **Detect first, ask second.** Each step shows what Harvesta found and a default that is right for most; the user only confirms or changes.
4. **Works offline.** Nothing in the walk needs the internet. The only network step in the app (updates) is not part of it.
5. **Music files are never moved, renamed or written.** Stated on the music step and enforced as today (`tags.rs:1`). Reads only.
6. **Hardware-agnostic wording (HV-148).** No model names unless a device reports its own name in a list. Generic terms: "your mixer", "your sound card", "controller". Device-specific behaviour (DB2 stall recovery, X1 serial auto-setup) stays in the background.
7. **Heavy whole-library jobs are offered OFF, with a warning showing estimated time, CPU impact and disk space, and run only after the user confirms** (user rule 2026-11-17, HV-146 point 7). This includes analysis of the whole library on import, library stems, and waveform preparation.
8. **A returning user gets no wizard.** The walk starts by itself only when a new "first-run completed" marker is absent AND no settings file exists (see 3.2). An upgraded install with settings never sees it unless the user asks.
9. **The owner's rig keeps working.** The DB2 plug-and-play shortcut (`app.rs:597`) still runs first; on that path the walk still opens, with steps 5-7 pre-filled and marked Done, so the summary is the same.

### 3.1 The steps

Ten steps plus a summary. Numbering follows the user's list; "Welcome" and "Summary" bracket it. Steps 1, 2, 5, 6 and 9 are new or changed; 7, 8 and 10 reuse most of today's guide.

Each step lists: Purpose; Detects; Asks (default); Sets; Skip and return; Proof.

**Step 0. Welcome** (new, small)
- Purpose: say what the walk does, how long it takes, that everything can be changed later and that no music file is touched.
- Detects: whether any music folder, previous DJ tool, sound card, MIDI or USB controller is present; screen size (to size the window).
- Asks: nothing, only "Start" or "Skip all (set up later)". Default: Start.
- Sets: nothing. Skip all writes the first-run marker as "skipped" and leaves defaults (including heavy jobs off).
- Skip and return: Help > Set Up Harvesta.
- Proof: the step list appears with all steps "Not done".

**Step 1. Music folders** (new)
- Purpose: tell Harvesta where the music is, read-only.
- Detects: the user's Windows Music folder (as today, `library.rs:283`) and its size and file count (a quick count of audio files only, capped at a few seconds); other drives' top-level folders named Music or similar are offered but not scanned.
- Asks: "Where are your music files?" A list of folders with Add folder... and Remove; the detected Music folder is pre-listed and ticked. Also asks, as one line, "Add these to your library now?" with default Yes for the import of names and tags only (reading tags, no analysis; see step 10).
- Sets: `music_folders` in browser prefs (`collection.rs:2419` area) and starts `import_folders` (`browser_logic.rs:483`) when confirmed. Does not tick `analyze_on_import` (see step 10).
- Skip and return: Skip leaves the library empty (a message in the browser says how to add a folder); File Management > Music Folders > "Add folders with the guide...".
- Proof: after import, "N songs found in M folders" with a count of unreadable files and missing files; a sample of three titles. If zero songs: plain message with the folder, not a silent empty library.

**Step 2. File locations** (new)
- Purpose: let the user confirm or change where Harvesta keeps its own data, and confirm nothing in the music folders is changed.
- Detects: the data folder (`%APPDATA%\Harvesta`, `datafolder.rs:72`), free space on its drive, the drive of each music folder, whether a music folder is on a removable or network drive, where the recordings go.
- Asks: "Harvesta keeps its settings, collection and recordings here: <path>. OK?" default OK. Change... uses the Root Dir logic and its refusals (not inside a music folder, not Program Files; moves at next start, `ui_settings.rs:1883`, `datafolder.rs:315`). Also: a warning if the data drive has under about 5 GB free.
- Sets: Root Dir (applies at next start; the walk says so and continues), recordings folder if the app has one to set.
- Skip and return: Skip keeps the default; File Management > Directories.
- Proof: "Harvesta can write to this folder" (a temp file written and removed in Harvesta's own folder only, never in a music folder) and the free space figure. Never writes to a music folder.

**Step 3. Previous DJ tools** (new, extends HV-061)
- Purpose: bring in cues, grids, playlists and mappings from what the user used before.
- Detects: Traktor (`Documents\Native Instruments\Traktor *`, as today, `collection.rs:2019`); iTunes or Apple Music Library XML at the usual path (`collection.rs`, `itunes_xml_path`); rekordbox, Serato and Mixxx by their usual data folders (existence only: `%APPDATA%\Pioneer\rekordbox`, `Music\_Serato_`, `%LOCALAPPDATA%\Mixxx`). Only the existence and folder name are read to decide what to offer.
- Asks: "Which DJ software did you use before?" Ticks, each with what can come in; default: none ticked except what was found, shown with a plain list of what comes in. Choices: Traktor (collection, playlists, controller mappings), iTunes or Apple Music (playlists, read from the XML), rekordbox, Serato, Mixxx, "Something else", "None".
- Sets: runs the existing Traktor import (`import_nml_collection`, `x1::import_tsi`, `tsi_midi_start`) and iTunes import. For rekordbox, Serato and Mixxx: first version records the answer and offers the playlist route that exists (export a playlist or a library from that tool and use Harvesta's M3U import; Serato crates and rekordbox XML are listed as "planned") rather than a silent promise.
- Skip and return: Skip leaves the File menu entry; File > Import from other software... repeats it; Help > Set Up Harvesta.
- Proof: a result line per import ("12 playlists, 3,140 tracks, 214 with cues"), nothing in the other tool's folders changed, tracks not found shown as Missing with Find moved music offered (reuse `ui_rig.rs:253`).
- Open: the rekordbox, Serato and Mixxx importers do not exist (size L as a group); see Part 4.

**Step 4. Your hardware** (new)
- Purpose: learn what the user intends to play on, so the next steps ask only what is relevant.
- Detects: sound devices and MIDI controllers and USB DJ gear from the scans in 1.2 (the same data as step 5 and 8, shown as a short "found" list).
- Asks (multiple choice, defaults from what was found):
  a. "How will you mix?" (1) On the laptop with a controller; (2) On the laptop with only the keyboard; (3) With a separate DJ mixer; (4) A controller that has its own sound card (all-in-one); (5) I am not sure. Default: from detection (one MIDI controller found and no multi-channel card: option 1; a card with 8 or more outputs: 3; a known controller with its own card: 4; nothing found: 2).
  b. "Will you use headphones to listen ahead (cue)?" Yes/No. Default Yes.
  c. "How many decks do you want to see at start?" 2 or 4. Default 2. (Decks default is a layout choice, not a model name.)
- Sets: records the answers in settings (`first_run` section) and chooses defaults for steps 5, 6, 8, 9; sets the starting layout.
- Skip and return: Skip picks "not sure" and the later steps show everything.
- Proof: none needed; the summary lists the answers.

**Step 5. Sound cards** (reworks today's "Sound card", `ui_rig.rs:412`)
- Purpose: choose the card and prove it makes sound.
- Detects: every output device by host (ASIO, WASAPI) with output count, rates, buffer range (`audio::list_devices`, `DevInfo`); the Windows default output; which are USB; missing ASIO drivers for known devices (`rig::driver_notice`); `rig::best_card` suggestion.
- Asks: "Which sound card will you play through?" Radio list, suggested one pre-selected, with plain text "2 outputs: speakers only, no separate headphone cue" or "4 outputs: speakers and headphone cue". Also a "Show only the sound card I listed in step 4" filter. If an ASIO card is present with no ASIO driver, the driver notice (maker name only if the device reports it).
- Sets: driver, device, rate and buffer default (card's own), via `rig_use_card` (`ui_rig.rs:446`); marks audio as chosen by the user so auto-setup stops overriding it.
- Skip and return: Skip keeps the Windows default output; Audio Setup > "Run the sound card step...".
- Proof (new): **a test tone per output pair**. Buttons "Play test tone" for each stereo pair the card has (1/2, 3/4, ...), quiet by default (about -24 dBFS, a low-level tone with a 1 s fade in and out, maximum 3 s), with a volume cap, left then right ("left", "right" as a short click pattern so people can hear channel order). Prompt: "Did you hear it? Which output?" Yes/No per pair; "No" suggests checking the Windows volume, the USB cable and the driver. Tones are generated, not music; the guard refuses while a deck plays.
- Also (new): a "Windows reports this card as 2 channels but the maker says more" note, for the multi-channel problem djay users meet (2.5): offer to open Windows Sound settings (a link, no change).

**Step 6. Mixer: inside or outside, and headphones** (reworks "Mixer", `ui_rig.rs:549`)
- Purpose: set Internal or External mixing, and the master and cue outputs, to match.
- Detects: the plan from `rig::plan_for` (`rig.rs:273`): External when the card is a DJ mixer's card or has 8 or more outputs; Internal otherwise; whether a cue pair exists; the answers from step 4.
- Asks (plain words):
  a. "Do you mix with Harvesta's own mixer (EQ, faders, crossfader on screen or on a controller), or with a separate mixer?" Default from the plan; suggested label shows why ("this sound card has 8 outputs, so it looks like a mixer's card").
  b. Internal: pick master pair and cue pair (default 1/2 and 3/4); with 2 outputs only: "No separate cue" with the three real options spelled out: a second sound card for headphones, a Split Output style cable (master left, cue right; the Harvesta equivalent to be decided, see Part 4), or no cue.
  c. External: pick which output pair each deck plays on (default one deck per pair in order), plus a note that the outside mixer does the EQ, faders and cue.
- Sets: `eng.mixing`, `eng.outputs` (`OutputMap`, `outputs.rs:88`), remembered per device (`dev_mem`, `ui_rig.rs:449-451`).
- Skip and return: Skip keeps Internal with the card's best routing; Output Routing > "Run the mixer step...".
- Proof: a second tone test, per role: "Master", "Cue (headphones)" and, in External, one tone per deck output pair named Deck 1... Deck N, with the check "Master only in your speakers? Cue only in your headphones?" Plus an internal check for cue: a tone sent only to the cue pair while the master is silent, and the reverse. Results are logged to the health log.

**Step 7. Fundamental settings** (new, short)
- Purpose: set the few options that matter before the first track; everything else keeps its default.
- Detects: the sound card's buffer range; laptop (battery present) or desktop; screen size.
- Asks (each with a default, one line of explanation):
  1. Buffer (latency): "Test the lowest buffer that plays without gaps" (the existing test, 8 s per size, `ui_rig.rs:470`) or "Use the safe default" (512 frames, or the driver's). Default: safe default, test offered. The test only starts on click, never while a deck plays.
  2. Key notation: Musical, Musical (all sharps), Open Key or Key Text (`KEY_TAG_CHOICES`, `ui_settings.rs:152`). Default: Open Key as today. Shown as display only; tag writing stays "do not write".
  3. DJ power mode: Off, Mild or Aggressive (the HV-088 presets). Default: Mild offered with an explanation of what it changes and that it is put back on exit; the existing "Switch to the DJ power plan while playing" tick stays on. Anything needing administrator rights is skipped and said so.
  4. Updates: check for updates on start (default on, as today) and install at next start or remind me. Skipped silently when offline; the setting is still saved.
  5. Recording folder and format, if the app asks for one.
- Sets: `preferred_buffer`, key display, `prefs.dj` preset, `update_check`.
- Skip and return: Skip keeps defaults; each is on its Preferences page, plus "Run this step again".
- Proof: after the buffer test, "512 frames runs clean (8 s, no gaps)" or the failure advice; DJ power mode shows the list of Windows settings it will change before anything is applied.

**Step 8. Connect and check hardware** (reworks "Devices", "Check", `ui_rig.rs:367`, `:677`)
- Purpose: confirm each device is connected and working, and say what to fix in plain words.
- Detects: USB devices and MIDI ports now, drivers by USB id (`rig::scan`, `rig.rs:227`), devices that appear or disappear while the page is open (poll every second; hot-plug).
- Asks: "Plug in your mixer and controllers now. Harvesta will show them here." Rows: device, connected, driver state. A "Scan again" button as today. A "Not here yet" tick for a device the user does not have with them (so the step can finish).
- Sets: nothing by itself; known devices are set up as in HV-047/HV-085.
- Skip and return: Skip, Help > Devices (renamed to be rig-agnostic) and Help > Pre-gig Check.
- Proof: a pass or fix line per device (reuse `pregig::midi_item`, `rig_stream_item`, `pregig.rs:678-702`), and an LED test for any controller that has LED output ports (generalise `x1::led_test`, `x1.rs:2214`, to MIDI Out: send each mapped LED note on then off), as "Do the lights on your controller come on?". An audio check: the buffer test result from step 7 or "the stream is running and calling back".

**Step 9. Controllers and mappings** (reworks "Controllers", `ui_rig.rs:573`)
- Purpose: get each controller working with the right mapping, or knowingly use none.
- Detects: known controllers (ready-made mapping available), the USB controllers Harvesta drives directly, unknown MIDI input ports (`rig::unknown_midi`, `rig.rs:201`), MIDI output ports for LEDs.
- Asks, per controller found, one choice with a default:
  1. **A known mapping** (default when one exists): "Use the ready-made mapping for <name the device reports>".
  2. **Import** a Traktor .tsi or Harvesta mapping file (`ui_controller.rs:926`).
  3. **Learn it** (default for an unknown MIDI controller): the guided set-up of 26 steps with Skip and Undo (`rig.rs:614`), or MIDI Learn control by control in the editor (`ui_controller.rs:1204`).
  4. **No mapping**: "I will use the mouse or keyboard." (A Generic Keyboard mapping stays.)
  Also "Add another controller" until the user says Done. For an all-in-one controller: ask whether the controller's own sound card should be used (a link to step 5 and 6 pre-selected).
- Sets: `kb.maps` (saved by `kb.save()`), replacing a device's old mapping only after a clear "this replaces..." line (`ui_rig.rs:662`). Never two mappings on one device without a warning (`rig::midi_clashes`).
- Skip and return: Skip leaves the existing mappings; Controller Manager > Add... > Guided Set-up; the editor stays the place for fine work.
- Proof (new, the "test your controls" page): a live picture or list of the mapped controls for the controller (Play, Cue, jog, faders, knobs, pads), each lighting when moved ("Move a knob on your controller"); the guide tells you which controls it has not seen move yet; the user must move at least Play and one fader or knob to mark the step "Done". For LED outputs, step 8's LED test. Controls mapped twice are flagged. All tests are done without a track playing so a wrong mapping cannot start music unexpectedly: the guide holds the controller's commands while the test page is open and shows what each would do.

**Step 10. Heavy jobs, offered OFF** (new)
- Purpose: let the user choose, with eyes open, whether to prepare the library in the background.
- Detects: song count and total size of the music folders (from step 1), free space on the data drive, whether stems are available (model present), laptop on battery.
- Asks: three unticked options, each with its own estimate before it can be ticked:
  1. Analyse the whole library (BPM, key, grid). Estimate shown as "about N minutes at normal speed on this computer, uses up to X percent of the processor while it runs, disk space about Y MB for the analysis data".
  2. Prepare waveforms for the whole library (HV-021/HV-113): same three lines.
  3. Make stems for the whole library (HV-084/HV-146): "Did you know selecting this will take your X GB library to X GB in stem files as well." with the estimate (about 16 MB per minute for lossless, 1 MB for compact, HV-146), time (about minutes per song), CPU impact, and free space; ticking requires a second click on "Yes, do it" and a note that it runs only while no deck plays.
  Default for all three: OFF. Single songs and lists stay available by right-click at any time. Analysis on load (when a track goes on a deck) is a separate, light setting that stays ON (a user loading one track asked for it).
- Sets: `analyze_on_import` false unless ticked in 1 (this changes today's default `collection.rs:2517`), `stems_library` false unless confirmed (`app.rs:1940`), waveform preparation off.
- Skip and return: Skip leaves all three off. Preferences > File Management / Loading / Analyze Options show each setting with the same warning when turned on later.
- Proof: a line per job shown in the summary ("Library analysis: off"), and when on, the job starts only after the confirmation and shows progress in the Preparation list.

**Summary** (new)
- Purpose: show what was set and what was skipped.
- Shows a one-screen list: Music folders (N, M songs), data folder, imported from (names), mixing (Internal or External, master and cue pairs, test results), buffer, key notation, DJ power mode preset, controllers and their mappings with test result, heavy jobs (all Off), anything skipped or failed with "Fix now".
- Buttons: Finish, Back, "Save as a rig profile..." (reuses `ui_rig.rs:685`), "Copy this summary" (plain text for support), "Run the pre-gig check".
- Sets: the first-run marker (completed, with the app version and date) and a settings flag per step (done, skipped).
- Proof: the summary is built from the settings actually saved, not from what the user clicked; if a value differs, it says so.

### 3.2 Trigger rules

| Situation | What happens |
|-----------|--------------|
| No settings file and no first-run marker (new user) | Setup wizard; app starts; walk opens at Step 0 |
| Settings file exists (upgrade, returning user) | No walk; Help > Set Up Harvesta... only |
| Settings file exists but the user deleted the marker | No walk |
| Walk closed half-way | State of each step kept; at next start a small non-blocking reminder "Finish setting up: 4 steps left" (once per start, dismissible, never while a deck plays); no window |
| User chooses "Skip all" | Marker "skipped"; nothing nags again |
| DB2 plug-and-play on a fresh install (owner's rig) | The walk still opens, with steps 5-7 pre-filled; user may close it |
| Offline | No change; no step uses the network |
| Re-run from Preferences | Opens the walk at that step only; no other step is touched |

Setup and the app hand over by a small file in the data folder written by Setup (for example the chosen install folder and the "tour" choice); Setup itself stays a short wizard. The System check page may also show the music-folder and device lists as information, as today. The "installer script" in the user's wording is Setup's System check; it can write what it saw (sound devices, controllers) into the hand-over file so the app's step 5 and 8 start with the same list, but the app re-scans anyway.

### 3.3 Hardware-agnostic wording rules for the walk

- Names appear only as the device reports them in a list (sound card name, MIDI port name) or as a mapping's own name.
- Never: "DB2", "Xone", "X1", "Kontrol", "Traktor Kontrol" in static text, headings, hints or buttons. "Traktor" is allowed only in the import step as a source ("Traktor") and in ".tsi" file labels, because it names software the user's files come from. (Check against HV-148, which removed Traktor names from the public page: the in-app import step needs the name to be understandable; open question 4.)
- No "four decks" claim; say "decks".
- The device-specific text in `rig::KNOWN` `setup` fields is shown only when the device is connected, and rewritten to say what Harvesta does ("Set up by itself: each unit controls its decks"), not the deck letters.

### 3.4 Tests

- **Clean Windows account, four cases (HV-149(14)):** no controller; an unknown MIDI controller (learn path); an all-in-one controller with its own sound card; the user's rig. Each: installer to a two-deck mix with working cue in 15 minutes or less (HV-085 bar), then the summary matches saved settings.
- **Unit tests:** first-run trigger table (3.2); each step's defaults from fake device lists (no devices; 2-output card; 4-output card; 8-output card; unknown MIDI; known controller); heavy jobs default OFF after the walk (analysis, waveforms, stems); a string scan of all user-visible text for model names (HV-148(4)); the walk never opens for a settings file that exists; no write under any music folder (a test that counts file changes in a temp music folder before and after a full walk, including import and analysis); tone generator level and duration; the walk works with the network disabled.
- **Screenshot test** per step (the visual tests already render guide steps, `visual_tests.rs:1427`).

---

## Part 4. Gaps, order, and open questions

### 4.1 Gaps between today and this spec

Size: S = under a day, M = 1 to 3 days, L = about a week or more.

| # | Gap | Size | Where it lands |
|---|-----|------|----------------|
| 1 | Step list with state, order, Back/Next that follows it, Skip all, summary page, first-run marker and per-step flags | M | `ui_rig.rs` frame (`:302`), settings |
| 2 | Trigger rules (marker, "finish later" reminder), Help > Set Up Harvesta, "Run this step again" on five Preferences pages | M | `app.rs:596-631`, `ui_settings.rs`, `ui_dialogs.rs:1791` |
| 3 | Step 1 music folders question, quick count, import on confirm (no silent `~/Music`) | S-M | `browser_logic.rs:297`, new step |
| 4 | Step 2 data and file locations with writability and free-space check | S | `datafolder.rs`, `ui_settings.rs:1883` |
| 5 | Step 3 previous tools: detect others and one front end; keep Traktor; iTunes one-click | M | `ui_dialogs.rs:597` |
| 5b | rekordbox, Serato and Mixxx importers (playlists and cues) | L (each) | new importers; research needed (V2.0 REQ's REA scope covers facts) |
| 6 | Step 4 intended hardware questions and plumbing of the answers | S | new |
| 7 | **Test tone** per output pair, level cap, left/right pattern, refused while playing | M | new in `audio.rs`/`engine.rs` (audio-thread-safe injection) |
| 8 | Step 6 role tests (master, cue, per deck) built on the tone generator; cue-only test; 2-output options text | M | `ui_rig.rs:549` |
| 9 | Step 7 fundamentals page (buffer test link, key notation, DJ power Mild, updates) | S-M | new, reuses `ui_rig.rs:470` and `ui_prefs2.rs:344` |
| 10 | Step 8 live device list with hot-plug, generic LED test for MIDI out | M (LED) | `rig.rs:227`, `x1.rs:2214` pattern |
| 11 | Step 9 test-your-controls page (live control lighting, required moves, hold commands while testing) | M-L | `ui_controller.rs` (live state exists for the X1 editor, not generic MIDI) |
| 12 | Step 9 unified controller chooser (known, import, learn, none, add another) | M | `ui_rig.rs:573` |
| 13 | Step 10 heavy-job panel: estimates for time, CPU and disk, library analysis default OFF, warning banners in Preferences | M | `collection.rs:2517`, `ui_settings.rs:1843`, `:2123`, HV-146 |
| 14 | HV-148 strings: scrub the model names (`syscheck.rs:193`, `setup.rs:341`, `ui_settings.rs:1246`, `ui_devices.rs`, `pregig.rs` gig items, `rig.rs` setup sentences) and the string-scan test | S-M | already HV-148 |
| 15 | Setup hand-over file and System check re-run from the app | S | `setup.rs`, `syscheck.rs` |
| 16 | Overlap of the Traktor offer and the guide at first start (fold the offer into step 3) | S | `browser_logic.rs:314` |
| 17 | Test matrix on clean accounts (4 cases) and screenshot tests per step | M | HV-149(14), `visual_tests.rs` |
| 18 | Split Output style cue for 2-output cards (if wanted) | M-L | `outputs.rs`, `audio.rs`, not in current code |

Whole thing: about L (1 to 2 weeks), as V1+ REQ sized it. 5b and 18 are outside that.

### 4.2 Suggested build order

Order is by value to a new user and by risk, with the 1.0.1 split HV-149 allows (steps 1 to 8 plus known controllers and .tsi import first; learn path polish and test-your-controls later).

1. Frame and trigger: gaps 1, 2, 14 (strings, in step with HV-148), 16. Gives the order, the marker, re-run entry points and the summary skeleton, on today's guide steps.
2. Heavy-job defaults, gap 13 first half: set `analyze_on_import` default false and add the warning banners. Cheap, and the rule affects every new user on the first import.
3. Music and locations: gaps 3, 4.
4. Hardware questions and fundamentals: 6, 9.
5. Output tests: 7, then 8. Highest value for "does my sound work?", and the longest-lead new piece (audio thread).
6. Connect and check: 10, 15.
7. Previous tools front end: 5 (Traktor and iTunes only).
8. Controllers: 12, then 11 (the test page). Unknown-controller learn already exists, so 1.0.1 can ship without 11.
9. Clean-account test matrix, gap 17.
10. Later: 5b importers (one tool at a time), 18.

### 4.3 Open questions for the user

1. Should Setup ask nothing and leave everything to the app's first start (as drawn here), or should it also ask the music folder and previous tools on the installer screens, so a new user is questioned before the app opens?
2. Previous tools: Traktor and iTunes are real today. For rekordbox, Serato and Mixxx, is "list them, import later when built" acceptable for 1.0.1, or must at least playlists import for one of them first, and which?
3. Two-output sound cards (a laptop): the guide will say there is no separate headphone cue. Do you want a Split Output style cue (master left, cue right on one stereo cable, as djay offers) built, or just the honest message?
4. Traktor is named in the import step ("Traktor" as the software the files come from). HV-148 removed Traktor names from the public page; is the name fine inside the app for the import choice, or should it say "other DJ software" with the names appearing only when found?
5. DJ power mode in the walk: offer Mild pre-selected (it only applies while Harvesta runs and is put back), or Off pre-selected, with Mild one tick away?
