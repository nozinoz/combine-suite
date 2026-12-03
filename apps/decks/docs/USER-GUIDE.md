# Harvesta PRO v0.5.0: your guide

This guide is for the owner of this set-up. You know Traktor well, so it covers only what is new or different. Nothing here changes your music or your Traktor files.

**Your set-up**
- Lenovo ThinkPad X1 Carbon.
- Allen & Heath Xone:DB2 in External mixing mode over ASIO. Decks A to outputs 1/2, C to 3/4, B to 5/6, D to 7/8.
- Two Kontrol X1 MK1s. KOQMMTS7 drives decks A and C. MX0P8RO2 drives B and D.
- Traktor 3.11.1 stays installed as your backup.

---

## 1. Before a set

1. **Close Traktor and NI's Controller Editor.** Harvesta reaches the X1s through NI's own driver and will not find a unit another program holds.
2. **Switch the DB2 on and plug it straight into the laptop. Then start Harvesta.** Only one copy runs. A second start brings the open window to the front.
3. **Watch for the banner "Starting Xone:DB2... the sound is ready in a moment".** It shows from the open until the first sound. It blocks nothing, but do not start a track while it shows. It normally goes in about a second. If a start comes up silent, Harvesta resets the DB2 by itself (section 10).
4. **Run Help > Pre-gig Check...** It opens the Devices window and runs the check in 2 to 20 seconds. It only reads: it sends nothing to the devices and changes no setting.

The result is a list, with FIX lines first.

| Result | Meaning |
|---|---|
| **PASS** | Fine. |
| **FIX** | Sort this out before the set. The line says how. |
| **NOTE** | Worth knowing. Nothing has to change. |

The heading says "Ready for the set" when nothing needs fixing, or "N to fix before the set". The check covers:
- The DB2 stream: playing over ASIO at 48 kHz with a 512-frame buffer.
- The DB2's driver (tested with 2.9.91.0) and firmware (it should say audio firmware 1.2).
- The audio thread, the keep-awake request, the power plan, power source, USB selective suspend, sleep and screen, and the lid (section 8).
- Each X1 by serial: on USB and driving its decks. Tested driver: 3.0.1.648.
- **An X1 LED test: every LED on both units lights for one second.** Look at both. A light that stays dark is broken.
- Tracks analysed: how many tracks in the browser's shown list are not analysed yet. Those load slowly.
- Disk space for recording (a 3-hour recording takes about 2 GB).

**Help > Devices...** is the same window without the check. It shows the DB2, both X1s (by serial) and the laptop: state, driver, firmware and the last 24 hours (stalls, losses, resets, dropouts). It has **Run the pre-gig check**, **Read the devices again**, **Open the log folder**, **Reset the DB2** (it asks first) and, for each X1, **Reconnect** and **Test LEDs**.

During a set, avoid two things:
- **Settings** on Preferences > Audio Setup. It opens the DB2 driver's control panel, and the sound is off until you close it.
- Changing Mix Recorder > Source or External Input. That reopens the sound card.

---

## 2. Your set-up in Harvesta

**The DB2 sets itself up.** When it is plugged in, Harvesta uses its ASIO driver, External mixing, 48 kHz, 512 frames and A 1/2, C 3/4, B 5/6, D 7/8. This happens at start and after a replug, until you choose something else. Your own choice is then kept. **Use the Xone:DB2 set-up**, on Audio Setup and Output Routing, puts it all back.

**Output Routing** (File > Preferences... > Output Routing). With Mixing Mode External, each deck has its own "Output Deck" pair. **Default routing for this card** resets them. In External mode Harvesta's own channel faders, crossfader, cue and balance are greyed and do nothing: the DB2 does that job. The External Mixing Mode options on the Mixer page follow the Traktor manual, including the Limiter and Maximizer labels. Leave **Output FX Return** alone: it stays silent. **Swap Channels** on Audio Setup has Traktor's five buttons.

**Output Preview** lets you listen to a browser track without loading it.
1. In Output Routing, find **Output Preview**. It stays unassigned until you pick a pair (a hint says so).
2. Pick a pair. It may be one a deck also uses.
3. Preview a track. Press that channel's CUE on the DB2 and keep its fader down.

You should hear it in the headphones, not on the main mix.

**The X1 layout.** Each unit has two halves, and each half drives one deck.
- KOQMMTS7: left half deck A, right half deck C.
- MX0P8RO2: left half deck B, right half deck D.

Serials decide, so swapping USB ports changes nothing. The default mapping is Traktor's.

| Control | Normal | SHIFT held |
|---|---|---|
| FX knobs, DRY/WET | FX unit knobs | nothing |
| FX ON | FX on | nothing |
| FX 1 to 3 | FX buttons | next effect |
| Assign 1, 2 | FX assign | set master; Snap (left half) or Quant (right half) |
| BROWSE turn, push | list up/down; load | seek; only browser |
| LOOP turn, push | loop size; loop at the selected size, or off | move loop; loop active |
| IN, OUT | loop in, out | tempo down, up |
| BEAT <, > | beat jump back, forward | bend down, up |
| CUE, CUP | cue, cue-play | jump to start, next cue |
| PLAY | play | key lock |
| SYNC | sync | tap tempo |

**Layers.** **SHIFT** is hold: it works while pressed. **HOTCUE** is toggle: press once for on, again for off. In the HOTCUE layer the eight bottom buttons are hotcues 1 to 8, in the order IN, OUT, BEAT <, BEAT >, CUE, CUP, PLAY, SYNC. HOTCUE with SHIFT deletes the hotcue. The lights follow the decks, and the header's MIDI icon flashes while an X1 is used.

---

## 3. Playing

**Loading.** After a track's first analysis, Harvesta remembers its BPM, grid and key. Later loads reuse them: about 2 seconds became about 0.5 on a 7-minute MP3. Your own edits still win. A track not yet analysed loads slowly the first time.
- Analyse by right-clicking tracks, a playlist or the Track Collection in the browser and choosing **Analyze**.
- Starting the program with `--analyze-all` runs every collection track through the loader once and prints progress to the console.
- The pre-gig check names how many tracks in the shown list are not analysed.

**Where it differs from what you expect**
- **Pressing the active loop size again ends the loop.** Press 4 for a 4-beat loop. Press 4 again and the loop ends, with no jump. On the X1, turn LOOP to pick a size, press it to loop, press again to end. A different size while looping changes the loop to that size.
- **BEAT < and > jump by the deck's Move size**, as in Traktor. That is the size on the deck's MOVE page. The default is 4 beats.
- **SYNC stays on.** Once a deck's SYNC is on, it stays on for every next track you load there until you press SYNC off. A deck that becomes master by AUTO or MASTER keeps its SYNC lit. Traktor switches it off there; this is your own rule. "Reset all Deck controls when loading track" (Preferences > Loading) leaves SYNC alone too.
- **Deck Focus.** Set it to Hardware (Preferences > Global Settings) and the focus follows the X1 half you touched last.
- Browser actions (Delete, Analyze, Relocate, Edit, Search and more) can go on keys, X1 buttons or MIDI.

---

## 4. Recording your mix

1. Open Preferences > **Mix Recorder**. Set Source to **External**.
2. Set **External Input** to the pair that carries the DB2's mix. Try **Input 1/2** first. If the file is silent, try another pair and note which one works.
3. Record with the red dot in the AUDIO RECORDER panel. If it is hidden, click the recording light in the header.
4. Move an EQ and a fader on the DB2 while recording. Play the file back: the moves should be in it.

Source Internal records Harvesta's own record bus. In External mode that is not the DB2's mix.

Files are called "Mix <date> <time>.wav" and go to `Documents\Harvesta\Recordings` unless you choose another Directory. **Recordings never go in a music folder.** If the folder is inside your Music, Harvesta refuses and says so. The page shows the last recording's path and an **Open folder** button. Audio Recordings in the browser lists them. Files split at 650 MB by default.

---

## 5. Mappings

Open Preferences > **Controller Manager**. It has two tabs: **Kontrol X1 MK1** and **Keyboard and MIDI**.

**X1 mapping editor** (tab Kontrol X1 MK1)
- Each unit shows its state, with **Reconnect** and **Test LEDs**.
- A picture of the unit shows every control's job. Choose the **Layer**: Normal, SHIFT, HOTCUE or HOTCUE + SHIFT. Pressed controls light up on screen.
- **Learn:** switch it on and use a control on the unit. It is selected, not carried out. Then pick its job. You can also click a control in the picture. Mappings are saved per serial.
- A job used twice in one layer shows as a red **Clash**.
- **Reset to Traktor default** restores the unit's mapping.
- **Import from Traktor...** reads your Traktor Settings.tsi: the X1 settings and both units' mappings, with a list of anything Harvesta does differently. It also copies SHIFT/HOTCUE modes, LED brightness and Default Setups. Afterwards, check that Default Setups still shows KOQMMTS7 on A+C and MX0P8RO2 on B+D.
- "Traktor X1 preferences" holds knob recalibration, LED brightness, SHIFT/HOTCUE hold or toggle, and Default Setups with **Restore** and **Swap**.

**Generic MIDI and keyboard** (tab Keyboard and MIDI)
- **Add...** offers Generic Keyboard, Generic MIDI and Import... (a keyboard mapping .txt).
- For MIDI, pick the **In-Port** and **Out-Port**. The Out-Port drives LEDs; **Send Monitor State** sends them now.
- **Add In...** and **Add Out...** add rows. **Learn** assigns the next key or MIDI message to the selected row.
- **Edit...** has Edit Comment, Duplicate, Export..., Delete and Restore Default Mapping.
- More things can be mapped now: every browser action, Move Cue and Grid commands, BPM Adjust.

---

## 6. Bringing your Traktor collection in

Harvesta only reads Traktor's files. Nothing in Traktor is changed, and your music is not touched or copied.

- **First start.** If Harvesta has no collection of its own yet, it finds your newest Traktor folder in Documents\Native Instruments. It offers "Bring in your Traktor set-up": collection, playlists and X1 settings. Tick what you want and press **Bring it in**, or press **Not now**.
- **Later.** Choose **File > Import from Traktor...** to bring up the same offer. It only reads your Traktor files. You can also right-click Track Collection > **Import another Collection...** and choose `collection.nml`, or for the X1 use **Import from Traktor...** on the X1 tab (section 5).
- The NML import brings tags, BPM, key, gain, beat grid, cues, hotcues and loops. Importing again fills gaps and does not double cues.
- Tracks not where Traktor had them show as missing. **Relocate** finds them.
- iTunes import brings rating, play count, comment, grouping, dates and track number. Remix sets (.trak) import as a playlist.

---

## 7. Look and layouts

The look follows Traktor: header, decks, mixer, browser, fonts, row heights and waveform zoom match Traktor captures in the Essential, Extended, Mixer, Browser, Preparation and Parallel layouts. Two layouts had no capture to copy: External with no mixer column, and 4 decks Small. Judge those next to Traktor.

- **View > Layouts** switches layout. **View > Fullscreen** goes fullscreen.
- **Preferences > Layout Manager** renames, adds, removes, duplicates and reorders layouts.
- **Preferences > Decks Layout** sets Decks (1, 2 or 4), Size A & B and Size C & D (Micro, Small, Essential, Full, Advanced, Parallel Slim, Parallel Full) and the tempo faders.
- **Color Mode** (also Decks Layout): Ultraviolet, Infrared, X-Ray, Spectrum. Ultraviolet, Infrared and X-Ray were drawn from the manual alone.
- **Preferences > Browser Details** sets the browser font. It applies at once.
- Essential decks show Traktor's compact loop size box instead of mouse IN/OUT.
- The window remembers its size and place.

---

## 8. Power and the laptop

- **Keep-awake.** While the sound plays, Harvesta asks Windows to keep the computer and screen on. `powercfg /requests` lists Harvesta under SYSTEM and DISPLAY. It lets go when it quits.
- **The DJ power plan.** Preferences > Global Settings > Power has "Switch to the DJ power plan while playing", on by default. While the sound plays, your Windows plan named **DJ USB audio** becomes active. When the sound stops on purpose or Harvesta quits, your own plan returns. Only the active plan changes. If no plan has that name, nothing changes.
- **The lid.** In the DJ plan, closing the lid does nothing and the sound carries on. The pre-gig check has a Lid line and says FIX if your plan would sleep the laptop.
- **After a crash.** Before switching plans, Harvesta writes a note of the plan to return to. On the next start, if the note exists and no sound is open, that plan is restored first. The collection is saved as you work, about every 30 seconds, and the played-tracks history is recovered. You can lose up to about 30 seconds of edits.

---

## 9. Your music is safe

- Harvesta never writes to your music folders and never writes tags.
- **Delete from Collection** only removes the entry. The dialog says the files are never changed or deleted. Clear Collection is the same.
- Exports, recordings, Sample Dir and Root Dir all refuse a music folder.
- Harvesta's data is in `%APPDATA%\Harvesta` (moved there on the first v0.5.0 start). You can move it under Preferences > File Management > Root Dir. It moves at the next start, with a check, never into a music folder.

---

## 10. If something goes wrong

**The DB2 goes silent.** Harvesta handles it in this order:
1. It sees no sound for 1 second while the DB2 is on USB.
2. It closes the stream and cycles the DB2's USB port, like a quick cable pull. Sound is usually back about 2 seconds after it stopped.
3. If the DB2 is not back on USB within about 4 seconds, or is back but silent for 3 seconds, Windows restarts it once. This takes several seconds longer.
4. Only if that fails does the banner say **"The Xone:DB2 isn't sending audio. Switch it off and on again."** That is when you switch the DB2 off and on. Not before.

**The DB2 is unplugged or off.** The banner says "Waiting for Xone:DB2: disconnected. The sound comes back by itself when it is plugged in and switched on". Do not power-cycle anything. Plug it in and wait. Sound returns about 1.5 seconds after the DB2 is back on USB. **Reset the DB2** on the Devices window does the same reset by hand, at most once every 10 seconds.

**An X1 does not respond.**
1. Open Help > Devices... and find the unit by serial. "connected, driving its decks" is healthy.
2. A unit with no first report is retried by itself: the start again, then up to two reopens. The pre-gig check shows NOTE meanwhile.
3. Press a button on it, or press **Reconnect**.
4. Still dead: close Traktor and Controller Editor, unplug the unit for 2 seconds, plug it in.
5. If Windows reports a problem code and a replug does not clear it, reinstall NI's X1 driver with Native Access.

**The health log.** One file per run in `%APPDATA%\Harvesta\logs` (inside your Root Dir if you moved it). The Devices window has **Open the log folder**. It records DB2 and X1 connects and losses, resets, keep-awake and the pre-gig check. Keep the newest file when you report a problem.

**Falling back to v0.4.7.** On the laptop, open `runs\FALLBACK-to-v0.4.7.txt` for the exact commands. In short:
1. Quit Harvesta.
2. Restore the backed-up data folder (`runs\backup-data-v0.4.7-20261107`) to the folder v0.4.7 uses, as the file says.
3. Run the saved v0.4.7 program from `runs\backup-v0.4.7`.

Traktor 3.11.1 is your second backup.

---

## 11. Known gaps

- Traktor Pak import is not done.
- Importing Traktor .tsi files for generic MIDI controllers is not done. The X1 import works.
- FX default values are not changed yet. Which stored number belongs to which knob must be checked against Traktor (press RST on Gater and read the knobs).
- Ultraviolet, Infrared and X-Ray are best guesses.
- 3 tracks in the collection could not be analysed.
- Remix Decks, Stem Decks and scratch control are not part of Harvesta.
- Only you can judge: how the X1s feel, which input pair carries the DB2's mix, the Maximizer by ear, how it looks next to Traktor, and whether the sound stays steady over a long mix.
- No long soak was run for this build. Only short checks.
