# Your v1 checks: Sunday 15 Nov 2026

These are the BACKLOG rows only you can confirm:
- the 31 rows the 14 Nov audit marked "built, only the user can confirm it";
- HV-020, HV-079, HV-083, HV-084 and HV-091;
- HV-098 and HV-099, added 15 Nov (stems on request, grid snapping).

**Only what needs your eyes, ears or hands on the gear is here.** Everything a script, the health log or a screenshot comparison can prove now runs on the Yoga without you (Harvesta-test, list at the end).

Total time is **about 35 minutes**, in three short groups. Each line says what to do, then → what good looks like. Note anything that isn't good next to its ID. Stop whenever you like.

## A. X1 Yoga with the rig: about 28 min

You need the Xone:DB2, both X1 MK1s, headphones and an external display. Packaging moves the Harvesta data folder aside before you start.

**A0. Install (1 min)**
- **HV-022** (1 min): run the latest rc Setup in `C:\HvTest` (the newest `Harvesta-PRO-Setup-v0.5.0-rc.NN.exe` there) → Done lists any older copies it removed, and Start and Settings > Apps show one Harvesta PRO.

**A1. Set-up (11 min)**
- **HV-085** (8 min): start Harvesta with the DB2 and both X1s plugged in and follow the set-up guide → in 15 minutes or less you have two decks playing with headphone cue. (Harvesta-test checks afterwards that every setting it made is right.)
- **HV-047** (2 min): unplug and replug each X1, then swap their USB ports → each comes back on the same decks.
- **HV-046** (1 min): Help > Devices, press Test LEDs on an X1 → the X1 lights. Press Reset on the DB2 → it asks before doing anything.

**A2. Controllers (7 min)**
- **HV-008** (3 min): on each X1 press play, cue, sync, a loop, a beat jump, browse and load, and turn the FX knobs → the deck follows and the LEDs light. Unplug one X1 → it is back within about 1 s.
- **HV-048** (2 min): Controller Manager > Kontrol X1 MK1 → the picture matches your X1 (FX 2x2 order, SHIFT and HOTCUE in the right places). Write down two answers: does SHIFT+SYNC snap to the grid or the tempo, and does Swap Sides swap the FX units or the halves?
- **HV-081** (2 min): load a song with stems, mute the vocals → the rest sounds clean. Turn a stem's volume with an X1 knob → it follows.

**A3. By ear, and by hand (7 min)**
- **HV-016** (2 min): switch the EQ type and the crossfader curve while a track plays → each sounds as you expect.
- **HV-095** (2 min): with a track playing, unplug and replug the external display → the audio keeps going and the screen is back within 2 s. Do the same with sleep and resume.
- **HV-099** (1 min, sync on, SNAP and QUANT on, the default): play deck A, sync deck B. On B press CUE, a hot cue and a loop in the middle of a beat, and make an auto loop → each lands on the beat, none sounds late. While B plays, press a stored hot cue → it waits for the next beat, then comes in on the beat with no phase slip. Load a new song, then beat jump forward and back with the X1 → it starts on a beat and every jump lands on one.
- **HV-098** (1 min): right-click a song with no stems > Make stems while other decks play → it starts and shows progress. Drag a song with no stems onto a Stem Deck → it plays at once, shows "preparing stems", and switches to stems without a click.
- **HV-087** (1 min): drag a song from Explorer onto a deck → it loads. Drop it again → you are asked Use existing / Add this one too / Cancel.

**A4. Last of all (2 min)**
- **HV-027** (2 min): with Harvesta still open, Settings > Apps > Harvesta PRO > Uninstall → it says Harvesta is open and offers Close or Cancel. Choose Close and finish → C:\Program Files\Harvesta is gone. Then run the latest rc Setup in `C:\HvTest` again, so the Yoga has Harvesta for Harvesta-test.

**Optional, 2 min, only if you have another MIDI controller:**
- **HV-010:** add it as Generic MIDI, Learn one knob and one button → a deck control moves.

## B. Any screen: about 5 min

- **HV-019 / HV-070 / HV-040 / HV-077** (3 min): Harvesta-test leaves a side-by-side of Harvesta and Traktor 4.4.1, a picture and a short screen recording of the same passage, in `C:\HvTest\checks\waveform\`. Look at it → the waveform is as sharp and steady as Traktor's, bass red, treble blue, with similar shading. **Sign off, or say what is off.**
- **HV-012** (2 min): play 2 of the odd-grid tracks (the list is in the HV-012 row) → the grid sits on the beat. (The grids were also checked against Traktor's by the grid measurements.)

## C. Decisions, no gear: about 2 min

- **HV-013:** does the scripted soak on the Yoga stand in for a long mix? Is the side-by-side with Traktor waived, or still wanted?
- **HV-017:** accept the code audit plus the visual tests for the feature comparison, or walk its "needs hands-on" rows?
- **HV-048:** your two answers from A2.
- **HV-077:** your waveform sign-off from B.

The Setup and Uninstall wizards stay with you. Both need a Windows administrator prompt (UAC), and an unattended run cannot answer one. There is no silent mode, and making one would mean changing how the installer gets administrator rights, which is a security change. That is why A0 and A4 are here.

## Not on this sheet

- **HV-083** Numark Mixtrack Pro FX: only if you borrow one (5 min). Set Up This Rig offers its mapping → the controls do what their labels say.
- **HV-091 (a)** Pioneer DDJ mappings: you own none of these controllers, so they stay untried.
- **HV-091 (b)** rekordbox XML: rekordbox may only be opened in a research window, so Packaging schedules it.

---

## For Harvesta-test: scripted on the Yoga, no user

The scripts use the test-run commands: `--soak <min>` or `--screenshot <file>`, with `--load`, `--script`, and `HARVESTA_DATA_DIR` for a fresh data folder. Each check passes on the lines named; the `script_state` lines are in the health log.

New script actions (testrun.rs, in builds from 1470214 and 12363e6 on):
- `flavor <deck> track|remix|stem|live`
- `remix <deck> cell|trigger|stop|mute|filter|volume|quant|capture ...`
- `preview <file>|stop`
- `rec start|stop` (into `%TEMP%\harvesta-testrun-rec`)
- `looprec record|play|delete|source ...`
- `stemslib on|off`

The state line now also shows:
- each Remix Deck slot's cell and the clock beat it started on;
- Live Input decks;
- the main meter, the preview, the recorder and the Loop Recorder;
- the aux meter and the stem queue.

| ID | Recipe | Pass |
|---|---|---|
| **HV-020 Remix** (each cell's start is logged against its boundary: `cell 1 from beat 16.0000, +0.000 ms off its 1 Bar boundary`) | `--soak 3 --load A=<124 BPM test song> --script`: `t=0 play A`, `t=0 flavor C remix`, `t=0.5 remix C cell 1 1 <a 4-beat loop wav>`, `remix C cell 2 1 <a hit wav>`; `t=3 remix C trigger 1 1`; `t=3.3 remix C quant 4`, `t=3.3 remix C trigger 2 1`; `t=6 tempo A 4`; `t=8 remix C mute 1 on`; `t=9 remix C filter 1 0.2`; `t=10 remix C stop 1`; `t=11 remix C capture 3 1 A`; `t=12 remix C trigger 3 1`; `t=20 end` | Every `ms off its ... boundary` is under 0.5 ms; `from beat` is a whole beat (quant 1) or a multiple of 4 (1 Bar). The cells keep playing through the tempo change. Deck C's out rms drops when slot 1 is muted. Slot 1 shows `-` after the stop. The capture adds a cell (`remix_capture` event), and it plays from a whole beat |
| **HV-020 Live Input** | Input Aux = the Yoga's microphone (Preferences, in the run's own data folder). `--soak 1 --script`: `t=0 flavor D live`, `t=1 log every 1`, `t=15 volume D 0`, `t=30 end` | `D live input` appears. Deck D's out level follows the aux meter. After `volume D 0` the main meter falls to 0 while the aux meter still moves (the input goes through D's channel, not straight to the mix) |
| **HV-053** Output Preview | External mixing with Output Preview on a pair. `--soak 1 --script`: `t=1 preview <file>`, `t=10 preview stop`, `t=12 end`, no deck playing | `preview playing` and its position moving, while the main meter stays at 0 |
| **HV-031** Mix Recorder | External mixing, Source External on the DB2's input pair, a deck playing through the DB2. `t=1 rec start`, `t=31 rec stop` | The `recorder` event names the file in `%TEMP%\harvesta-testrun-rec`. The file is 30 s long, its level is the rec meter's, and there are no silent gaps (a WAV scan) |
| **HV-079** Loop Recorder | The same rig. `t=0 looprec source ext`, `t=2 looprec record`, `t=12 looprec play` | `looprec Ready`, frames = 4 beats at the clock tempo, with level on the main/Output Send |
| **HV-084** library stems | `t=0 stemslib on`, `t=1 play A`, `t=30 stop A`, `t=300 end` | The stem status reads "paused while a deck plays" while A plays and "preparing" once it stops. The track menu shows Remove Stems on a screenshot |
| **HV-047** auto set-up | `HARVESTA_DATA_DIR=<empty folder>`, a start with the DB2 and both X1s plugged in, then close | The new settings.txt holds External mixing, 48 kHz, 512, decks A 1/2, C 3/4, B 5/6, D 7/8, and each X1 on its decks |
| **HV-085** the 1-hour no-gaps part | `--soak 60 --four-decks` on the rig | No late callbacks or dropouts in the soak's verdict |
| **HV-008 / HV-083** long play | as HV-085 | as HV-085 |
| **HV-015 / HV-076 / HV-078 / HV-016 look** | The visual tests, and `--screenshot` with `--layout`, `--deck-size`, `--decks` and `--prefs <page>` against the Traktor 4.4.1 captures in `reference/visual` | Within each region's limit in `visual_tests` |
| **HV-019 / HV-040 / HV-070 / HV-077 material** | A screenshot pair and a 10 s screen recording of the same passage in Harvesta and Traktor 4.4.1 (mini PC), left in `C:\HvTest\checks\waveform\` | Ready for the user's B check |
| **HV-061** first-start import | `HARVESTA_DATA_DIR=<empty>` on a machine with a Traktor folder, `--screenshot` of the first start; then accept | The offer shows; the health log counts the songs, playlists and mappings brought in |
| **HV-062** .tsi import | Import the user's own Generic MIDI .tsi (`reference/baseline`) through the import test | Every assignment is there, or listed in the Import Report |
| **HV-003** Setup system check | `setup-test.ps1`, with a screenshot of the System check | Information only, no "expected DB2/X1" line |
| **HV-022 / HV-027 file checks** | After the user's A0 and A4 | One copy under Program Files and one Settings > Apps entry after A0; nothing left under C:\Program Files\Harvesta after A4's uninstall; settings and collection kept |
| **HV-009** window place | Move and resize, close, start again (also maximised) | window.txt and the new window match |
| **HV-052** crash | Kill the process mid-play after an edit | The edit and History survive the restart |
| **HV-082** no Ozone text | A strings scan of the exe and UI screenshots; load an old settings file | No "Ozone" or "iZotope"; the old file loads |
| **HV-021** load time | Load timings from the health log | Playing within about 0.5 s, waveform within about 1.5 s |
| **HV-099** grid snapping (scripted part) | Two songs with grids on A and B, `--soak 3 --load A=<song>,B=<song> --script tools/test-scripts/hv099-grid-sets.txt` (20 cue and loop sets on a synced B, 4 QUANT hotcue jumps, 4 beat jumps) | Every `grid` line for a set point reads `+0.000 samples off the grid` (under 1.000); each QUANT jump line says `waits for` a frame whose beat is whole; the `script_state` phase of B stays within 0.005 of A after the jumps |
| **HV-098** stems on request (scripted part) | `HARVESTA_DATA_DIR=<empty>`, 3 other decks playing, then 10 times each: right-click Make stems on a song without stems, and drop a song without stems on a Stem Deck (the recipe is in the HV-098 row) | 10 out of 10 start; the stem queue line shows progress; no failure is silent |
| **HV-087** file unchanged | Hash a song before and after it is dropped | Same hash; a copy is in Music\Harvesta Inbox |
