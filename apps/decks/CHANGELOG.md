# Changelog

Harvesta versions. Each update that goes to the DJ laptop raises the version in
`app/Cargo.toml` (shown in the header, the window title, About and the health log) and gets a git
tag `vX.Y` on the commit that was built.

## v1.2 (tag `v1.2`, commit 3d3ea8b5, 2026-12-03)

- Controller rigs: the whole set of controllers (two X1s, mixer, tablet, keyboard) is one named rig with its own preferred views. Copy a rig, add a controller, or switch back to the original.
- Layout Manager: each layout shows its skin and its rig. Add, Remove, Duplicate and Move Up / Move Down work on the list.
- Controller Manager lists your controllers in one table: the keyboard, each X1, then MIDI controllers. Each row shows its status, driver version and an edit button, and double-clicking a row opens the same setup.
- Each X1 row has a Decks drop-down that chooses which Harvesta decks each of its sides drives. By default each controller deck drives the Harvesta deck with the same letter. Decks the unit does not have are dimmed.
- Every controller shows whether Harvesta recognises it: Ready, Set up by learning, or Not recognised. Clicking an unrecognised controller offers to set it up by learning.
- Driver links: where the maker's driver is known, "Get driver" opens the maker's page, and "Download driver" saves the file to Harvesta's drivers folder after you confirm. Harvesta never runs it.
- Controller editor: opens from the edit button. It shows a picture of the controller with clickable controls, the Normal, Shift and Deck 3/4 layers, and Learn, Change function and Clear.
- Vinyl rotary mixer: one panel between the records with two effect units (dry/wet, rate or size, on/off), a volume control for the effect return, and four channel strips.
- The mixer matches Traktor 4.4.1 for each of the eight Mixer Layout tick combinations, including its width.
- Preferences opens in its own window, and its bottom buttons (Reset Settings to Default, Import, Export, Close) always stay inside it.
- Header: the battery sits in the left group, and the rig name shows in full. The recording time shows beside the recording dot where it fits and otherwise in the dot's tooltip. In a narrow window the Rig menu stays in Controller Manager only.
- DJ power mode now ticks "Closing the lid does nothing" and "USB power saving off" for a new install, on the charger only (your battery settings are never changed). Settings you saved before are left as they are.

## v1.1.2 (tag `v1.1.2`, commit 13b7e580, 2026-11-30)

- The mixer channels are in two columns with no A or B letters, and PAN shows on each channel. The channel meters follow the fader by default; a pre-fader option is in Preferences. The channel lights fall as the fader comes down.
- The headphones CUE/MIX knob crossfades evenly: full cue hears only the cue, full master hears only the master, and halfway is a blend.
- Touch-to-jump in Snap mode: the jump size is 16 or 32 beats (set in Preferences, 32 by default), and the landing is the master phrase or the phrase start, as you choose. A Snap click on a playing deck no longer stops it.
- Touch-to-jump and quantise only use a grid you can trust: the track must be analysed, have a grid marker and sit between 60 and 200 BPM.
- The scheduled laptop tasks no longer open a command window when they run.
- The last product-name text is gone from the visible parts of Harvesta (see the PRO line above).

- Preferences is now its own window that you can resize, instead of a panel inside the main window.
- The Maximizer has a Ceiling (-12 to 0 dB, new installs start at -1.0 dB) and a Release (Auto, Fast or Slow). An older settings file keeps its old sound.
- The Loop Recorder's loops can be kept in a folder you choose; moving them is safe, and changes are refused until the move has finished.
- The bottom bar is no longer cut off at the edge of the window.
- Your connected controllers are listed.
- The health log is a little smaller: a few fields are written only when they carry a value.
- The last "Harvesta PRO" names are gone, inside and out: the program file is now harvesta.exe, the Settings > Apps entry and the sound card reset task use the plain name, and the crash report, health log, DJ power mode note, exported collection files, Preferences texts and settings export all say "Harvesta". An update from 1.1.1 renames the file and moves the Settings > Apps entry on the first start; the sound card reset task keeps working under its old name until you run Setup again. The recordings folder "Harvesta PRO Recordings" in Music is renamed to "Harvesta Recordings" on the first start (the files inside are untouched and Harvesta's stored paths follow); new recordings still go to Documents\Harvesta\Recordings. One thing to know: the one-copy-at-a-time lock has a new name, so for the moment of the first restart after updating from 1.1.1 the old and the new copy do not see each other.

## v1.1.1 (tag `v1.1.1`, commit 92454913, 2026-11-29)

- A hot laptop now slows the stems being made for your decks (half pace, never paused, the sound is not touched) so it stays cooler; the stems come a little later. The health log says when it slows and when it is back at full pace.
- Collections saved before the rename now show the demo songs' artist as "Harvesta demo".
- Mixes recorded before the rename now show their artist as "Harvesta recording".
- The new Harvesta logo: the app and window icon (which follows the Windows light or dark theme), the header, the splash screen and the installer.
- The header shows your mark file, "Harvesta" and the version; the Windows title bar shows only "Harvesta".
- The mouse wheel no longer scrolls the song list behind Preferences: with Preferences open the wheel scrolls Preferences.
- Setup asks "Keep my settings" or "Start fresh (ignore my old settings)" when it finds settings from an earlier install. Start fresh moves them into a dated backup folder inside Harvesta's data folder (nothing is deleted) and the setup guide opens at the first start. Your Track Collection, playlists, history and music stay either way.

## v1.1 (tag `v1.1`, commit 148c52e4, 2026-11-26)

Before you play:

- Keep the laptop lid open and still during a set.
- Make stems before your set; making stems live can overheat smaller laptops.
- For the best sound use an ASIO sound card; the standard Windows output can click on a busy computer.

What is new:

- Setup and look: a new guided setup with "Your gear" as tiles, a splash image of your own at start, and the name is now just "Harvesta" wherever you see it. Setup installs for the current user by default (all users is an option). Preferences have collapsible sections and a search box, and every greyed-out item says why and when it comes.
- Pre-gig check: "Fix it for me" repairs what it can.
- Stems: settings for separation speed while a deck plays and for the saved format (Compact by default, with a later redo at Full quality when the computer is idle). Stems finish a little later while a deck is playing, so playback is not disturbed, and the screen no longer stalls at the end of a stem job. "Eco stems (fewer threads)" is in Preferences (off by default).
- Tempo and grid: a beat grid you edited by hand is never replaced by a re-analysis. BPM Range Automatic gives drum and bass its real tempo.
- Display and keys: a dark-booth display mode (F9) and a keyboard and controller cheat sheet (hold F8). If you saved your own keyboard mapping before this version, it gets the new default keys once; a key or command you already use is left as it is, and a row you delete afterwards does not come back. Controller (MIDI) mappings are not changed.
- Loops: the Loop Deck, with loops in the library browser (rename with F2 or double-click), a count limit for loops (default 4, in Preferences) and loops that stay in tune when the master tempo changes. The Loop Recorder output choice is saved at once.
- Recording: a tracklist and a .cue sheet for your recording.
- DJ power mode puts the computer's power settings back after a crash. Background stem separation pauses when the computer is too hot.
- The screen redraws only when something changes: much less processor use when nothing moves.
- A graphics error (for example a screen unplugged) is logged and the app carries on with a slower screen until the display is back.
- At the end of a track, PLAY shows a notice, and CUE goes back to the cue point and waits for PLAY.
- Stem status messages show on every deck size.
- Less work in the background: analysis runs at a lower priority, a sound card that will not open is retried with a pause, and the health logs are kept small.

## v1.0.2 (tag `v1.0.2`, commit 72b6e57a, 2026-11-19)

- A song with silence at the start loads cued on its first beat with sound, not at the start of the file. Preferences > Loading > "Initially cue to the first beat" turns it off. With Snap off the song loads at its first sound itself. A cue of your own, a Load marker or a hot cue always wins.
- The BEAT buttons on a controller jump exactly 1 beat, and SHIFT + BEAT is the pitch bend, as in Traktor. The 4-beat jump is no longer on the controller; "Beatjump by move size" is a mappable job for any button, and the screen and keyboard keep their size. The BEAT lights show how far the deck is from the beat of the tempo master, like the phase meter.
- Cue stabs on a synced deck play from the cue point at once, with no jump: an early press no longer starts in the quiet before the beat. Preferences > Transport > "Cue stab on a synced deck": Performative (the default: the stab is not corrected while you hold it, and PLAY puts the deck on the beat) or Glide (the deck is pulled into step by speeding up or slowing down, at most 6 %; a stab within an eighth of a beat is left as it is). Both work over loops, and a loop shorter than a beat keeps its own beat.
- The Loop Recorder's GAIN tooltip, and a few other notes in Preferences and the pre-gig check, are in plain words and no longer name a particular mixer.
- A released version ignores the settings that only test builds use for updates and the stem model download, and writes one line in the log when it does.
- Multi-Core Processing is now off by default: with it on, a stem job finishing could cause a short audio glitch, and off is the safest for live use. Your saved setting moves to off once (switch it back on in Preferences > Audio and it stays). The worker pool is also used only when two decks have work, and a held-up worker can no longer cause a burst of glitches.

## v1.0.1 (tag `v1.0.1`, commit 346797af, 2026-11-18)

- Stems: the stem model is its own download, in Preferences > Analyze Options > Download stem model. It is checked before it is used, and it waits while a deck plays or DJ power mode is on. Making new stems now works from there. (The 1.0 note that said stems need a download "in 1.0.1" is this.)
- Stems only on request: making stems for the whole library stays off, and switching it on first shows how much disk space and time it takes. Selections and playlists ("Make stems for this playlist") say how many songs and how much space first. Preferences shows what the stems store holds and how much space is free.
- Stems are faster: songs at 48 kHz take seconds, not minutes, to get ready, and the stem engine starts quicker after the first time.
- Stem Decks use less memory while loading: stems are read in small pieces, so the peak with four Stem Decks of long songs is lower than the near 2 GB of 1.0.
- A notice when the decks would hold more than 60 percent of the computer's memory, and a line in the pre-gig check for a list's very long tracks. The notice is short and shows in full when the pointer rests on it.
- Updates: with DJ power mode on, Harvesta now checks for updates at any time; only the download waits. A version can be skipped, and Preferences > Updates has "Go back to" the previous version. Each check is written in the log.
- Guided setup: a step-by-step guide (Welcome, Music, Files, Other DJ software, Your gear, Sound card, Mixer, Settings, Connect, Controllers, Library jobs, Summary) with test tones for each output pair, a controller light test and a Summary of what was set up. Setup passes what its system check found to the guide.
- Library jobs that take a long time (analysis on import, stems for the whole library) are off for a new install and show their time, processor and disk cost before they start.
- Loop Recorder: a loop locks to the deck it was recorded from, in tempo and phase. You choose where the loop is heard (Preferences and the guide's Mixer step); by default it records the deck mix as External overdub. The echo canceller no longer runs away with live sound in the return. The clock label reads "CLOCK (STOPPED)".
- Jog wheels and encoders stay smooth after a short freeze: the turns that queued up are joined into one, and button presses are never dropped.
- On a Lenovo laptop, DJ power mode can pause Lenovo programs while you play (off by default) and puts them back afterwards.
- Wording no longer names particular controllers or mixers, except one Loop Recorder tooltip, fixed in 1.0.2.
- The status bar: a message too wide for its room ends in "..." at a whole word, and the library summary on the right waits when a message needs the room.
- For testers: release candidates are marked as test builds and never update themselves.

## v1.0 (tag `v1.0`, commit c77a42f7, 2026-11-17)

- Harvesta PRO 1.0: decks, a mixer and effects built for a live gig with an external mixer and controllers.
- Stem Decks: stems you already have play. Making new stems, with progress and the time left shown, needs the stem model, which comes as a separate download in 1.0.1; until then a song without stems plays whole.
- Library: import your existing DJ collection (NML) and Paks, and use the Preparation list to get songs ready before a set.
- The Loop Recorder, with saved loops.
- Not in 1.0: support for other DJ hardware brands, and streaming services.
- The download is not signed. Windows SmartScreen may say "unknown publisher": choose More info, then Run anyway. If Smart App Control is on, Windows blocks programs that are not signed and Harvesta will not start; turning it off is your choice.
- Known limits: with DJ power mode on, Harvesta doesn't check for updates by itself; use Help > Check for Updates. With four Stem Decks of long songs, memory can briefly peak near 2 GB. Both are fixed in 1.0.1.

## v0.5.0 (release candidate for the test night of 8 Nov 2026)

rc.64: Stem Deck loads go one at a time (two decks loaded in the same second made four audio callbacks late in the 3-hour soak; the second deck's stems now wait for the first's, logged as load_gate); stored stems are dithered when they are written as 16-bit (TPDF, no noise shaping); the log says what priority the loader threads run at.
rc.63: the first frame after a song loads no longer stalls 1 to 3 s (the waveform's colour stripe was made on the user interface thread; it is made on the loader's thread now, outside the lock) (HV-021); the log's deck drawing marks name the part of a slow frame; the close line says how long since the last keyboard or mouse input and which program was in front.
rc.62: songs over 20 minutes get no stems (a deck plays them whole, the library never makes them, a right-click on one asks first and shows the time it takes) (HV-098); every deck starts as a Track Deck with STEM off, Load as Stem is on Shift by default and an older settings file is moved to that once (HV-122); the log says why Harvesta closed (close_reason); with the Loop Recorder's External overdub echo canceller, the LOOP GAIN dial and the key highlight from the other chats.
rc.61: the Loop Recorder fix: DEL always clears it, separate UNDO and REDO, deleting a loop from the LIST clears the recorder, LIST-load lands on the beat, the playback level matches the recorded level, and loop_save/load/delete go into the log (HV-079, HV-114); the STEM button (HV-122).
rc.60: test and release-candidate builds have the update checker off (no check, no download, no start-up swap) and the About box says so (HV-116); a download waits while a deck plays or DJ power mode is on (HV-118); tools\release.ps1 refuses an exe built without asio and stems (HV-117); `analyse <path>` in a test script also updates the song's collection entry; `preparewaves` logs progress every 30 s.
rc.59: test scripts can run "preparewaves" (the collection's waveforms) and "analyse <path>" (one file, saved with the current version, no other track touched).
rc.58 (re-check build): Loop Recorder follows the trace and key-locked tempo (HV-079); saved loops and the list (HV-114); the Preparation list with re-analyse and prepare-waveform lines (HV-112); stems overlap 0.10 and the OpenVINO bench variables; the load regression fix: the stored waveform is used, a first load analyses on 4 threads, capped at 2 while a deck plays, analysis and prepare jobs run below normal priority (HV-021, HV-113); the Drifteando tempo fix (HV-012).
rc.57 (the 1.0 candidate): stems: a live pass 50 % done or more goes on in the background when its song leaves the deck and is stored; a deck's song starts at once ahead of library work; progress and time left for every separation (status bar, deck pill, track list); three or more Stem Decks playing with key lock slow a user's separation to about half pace; real stems load one at a time as 16-bit (peak memory down by hundreds of MB); stem decks start one key lock stretcher per block; the log says which stems runtime is used (OpenVINO CPU provider first, thread spinning off: already the defaults) and the build's features; wall-clock tests moved out of the main suite.
rc.56: rc.55 built WITH the stems feature: rc.53, rc.54 and rc.55 were built without it, so no HT-Demucs plan could be made (every live stems start said "rough only", the overnight soak ran rough only); the log now says why when stems cannot be made ("stems_unavailable": no stems feature, or the models not in the data folder) and says "HT-Demucs available" once at start; build command: build-asio.ps1 build --release --features asio,stems. Do not use rc.55.
rc.55: key lock fades with speed as in Traktor (HV-109); a stem deck starts one key lock stretcher per block, not four in one callback (the overnight soak's 20 ms callbacks after each stem load, HV-094); stems use less memory while loading (zeroed silent stems, each 32-bit stem freed as soon as it is converted); the Mixer FX On LED starts off as in Traktor 4.4.1; Rubber Band R3 is behind HARVESTA_KEYLOCK_ENGINE=rubberband only (Signalsmith is the engine), and `harvesta_pro --keylock-bench` logs the key lock's cost per deck at -10, -3, +3 and +10 %; the Beatport (Preview) node sits after Playlists as in Traktor; tests keep their own data folder.
rc.54: rc.53 again, built with ASIO in (rc.53 was built without the asio feature and opened the DB2 over WASAPI).
rc.53: a soak's loads follow each deck's flavour (the default Load as Stem gesture had made every load in a plain soak a Stem Deck and started HT-Demucs; HV-086); the waveform of a Stem Deck's blank stems is made from the song directly (the 80-440 ms UI stall on each Stem Deck load); Tape Delay and other effects work from HV-059.
rc.52: only one stems separation runs at a time (before, every Stem Deck could start its own, so loads onto several Stem Decks made two to four at once, used over 2 GB and gave late audio callbacks on the Yoga); a deck that wants stems while another song's are being made plays the full mix and gets them when its turn is done; soak and benchmark runs start from Track Decks, whatever the saved settings say (HARVESTA_SOAK_STEMDECKS=n for Stem Decks); true-peak detection in the limiters; the Reverb is rebuilt after Traktor's (closer to its sound); the recorder's input meter shows in the test log.
rc.51: the 4-deck Small layout and the External layouts match Traktor more closely (HV-064: deck height, loop sizes, regions); a song that leaves a Stem Deck before its stems are in stays queued for later; test runs: a genstems script action, and commas in file names for --load.
rc.50: cues, loops and beat jumps land exactly on the beat grid (Snap and Quantize as in Traktor): with Quantize on, a hot cue, cue or stripe jump while playing waits for the next beat and then lands exactly on the cue; a loaded track with a known grid starts on a grid beat or its stored cue; beat jumps on a stopped deck land on beats; the Remix Deck cell-start log measures against the quantise in force. The Controller Manager .tsi export writes a knob or fader's set-to-value as a real number (test runs).
rc.49: stems on request: Generate Stems on a song (right-click, or the Stem Deck's offer) now starts at once and goes on while decks play (before, it waited until every deck had stopped, with only a line in the status bar), ahead of the library's songs; a song with no stems loaded on a Stem Deck (or loaded as stem) plays the full mix at once, makes its stems from the playhead on and switches to them smoothly as they come, with "Stems: deck A preparing x %" in the status bar; every request and every failure now says so on the status bar and in the health log.
rc.48: muting, unmuting and moving a stem's level on a Stem Deck no longer clicks (a 7 ms smooth fade; nothing changes in the sound while no stem moves); Multi-Core Processing keeps three helper threads on the Yoga and the mini PC and uses fewer only on computers with two or fewer cores for audio (test runs: HARVESTA_WORKERS=0-3 sets it); checked: with key lock on, a cue, play or hot cue sounds as soon as with it off.
rc.47: Multi-Core Processing's helper threads now run on the same processors as the audio (off CPU 0, where the USB controller's interrupts land) instead of anywhere, and the soak log says how long the audio waited for them; four Stem Decks keep a quarter less memory (the "other" stem is worked out from the song instead of kept); test runs can apply DJ power mode for the run only (--soak <minutes> --dj-mode mild or aggressive; put back at the end, after a crash or at Windows' session end, never saved); test-only script actions for Remix and Live Input decks, the preview, the recorders, library stems and faders.
rc.46: stems for a whole library fit on the laptop: Preferences > Loading > "Keep stems compact" (off by default) keeps new stems as small masks, about 16 times smaller (a 6-minute song about 6 MB instead of about 95 MB), with a little more bleed between them; compact stems export, import and remove like the others and fill in from the playhead as the song loads. Preferences > Analyze Options > "Make stems live while a song plays" (experimental, off by default): a song without stems on a Stem Deck plays at once, gets rough stems within a second, then HT-Demucs stems ahead of the playhead, then the finished stems (kept for next time). Test runs are steadier on a busy computer (the waveforms' light mode no longer switches on in the tests, and a slow track load no longer fails a test).
rc.45: Remix Decks: set a deck's flavour to Remix Deck (deck letter menu or Preferences > Decks) for 4 sample slots of 16 cells; a click plays a cell on the next beat of the tempo master (Quantize size 1/4 beat to 4 bars), loops stay in time through tempo changes, Shift+click stops a slot; each slot has volume, mute and filter; load a Remix Set (.trak), a sample per cell (right-click) or from the browser; capture a deck's loop or the Loop Recorder's loop into a cell (the cells are not kept after a restart yet). Live Input decks play the Input Aux device through the deck's channel (EQ, FX, fader). Ready-made mappings for the Numark Mixtrack Pro FX and Pioneer DDJ controllers, with jog wheels and their start-up messages (not yet tried on the hardware).
rc.44: Multi-Core Processing now works (up to three worker threads take decks' blocks, so four Stem Decks with key lock fit; the sound is the same as with one core) and track and stem loads run at lower priority; the Loop Recorder records the External Input in External mixing, with Rec. Latency, and plays on Output Send; the waveforms drop to half the columns by themselves when the screen cannot keep up (light mode), and a soak run ends with a pass or fail against the low-spec budgets; Export Playlist can write rekordbox XML; Preferences > Loading can make stems for the whole library in the background, and the track menu has Remove Stems.
rc.43: a graphics error (such as a window surface that goes invalid after a display change or a sleep) is written to the health log and the program carries on, instead of ending; the stem deck's level was checked against Traktor's (Traktor's stem deck is 2.8 dB under the file's mix, Harvesta's 1.8 dB) and left as it is.
rc.42: a start that dies before its first frame (killed, or a hang that was ended) no longer sends the next start to the graphics driver that crashes on the Yoga: DirectX 12 is tried once more, a record of another copy that is still starting is left alone, and a graphics backend that failed is turned off for good (Preferences > Audio Setup says so and how to undo it); a stem deck's stems are in a screenshot; the pre-gig check says DJ power mode is not applied in a soak; test-only script actions keylock, tempo and fx for the test runs.
rc.41: a Windows restart or shutdown, even a forced one with Harvesta minimized, puts DJ power mode's Windows settings and the power plan back at once and leaves no 'unexpected close' report; loading a track no longer holds the screen (the analysis it stores is made in the background); the test runs' script log has each deck's and each stem's level; the pre-gig check says DJ power mode is not applied in any test run.
rc.40: Preferences > Analyze Options > BPM Range has Traktor's Automatic, the default on a fresh install (saved settings keep their range): the beat is found as with Standard 85-170, then its octave is chosen between 55 and 240 BPM, preferring tempos near 125 (Drum and Bass at 174, not 87; hip-hop at 90, not 180); on your Traktor collection it gives the same tempos as before (207 of 216 at Traktor's). Clicking a waveform zoom button no longer stops the playing deck; the zoom buttons show while the mouse is over the waveform and are easier to hit. Loading a track no longer stutters the screen (the browser's file sizes are summed in the background), and slow screen frames are logged with their cause. Test-only commands for the test runs: --load, --stem/--track, --stemdeck, --fx, --script. Stem files (.stem.mp4) load as a Stem Deck with the file's own stems, names, colours and mastering (compressor and limiter); per-stem FX Send works as in Traktor (off: all sent; on: the knob decides); Pattern Player, a new FX unit mode with a 16-step grid, pitch, decay and ducking, on the master clock, with a free (CC0) TR-808 kit built in (credited in About). rc.38: SYNC on the tempo master deck hands the tempo to the Master Clock, which holds that BPM; the deck turns to SYNC with no jump (Preferences > Transport, on by default); DJ power mode's "Best performance" and "USB power saving off" now set the active power plan's own values (USB selective suspend and USB 3 link power off, PCIe link power off, processor maximum 100 %, best energy performance, disks and Wi-Fi never sleep), each put back on close or after a crash. rc.37: everything planned for after v0.5, before your Yoga test: stems run on OpenVINO (CPU fallback) with their own Visual C++ runtime, and stems that don't line up with the song are refused; auto gain on Traktor 4.4.1's model (within 0.6 dB); any rig: Set Up This Rig, the guided controller set-up, rig profiles, Find Moved Music, the pre-gig check for any rig, Traktor .tsi export, and "plug it straight into the laptop, not through a hub or dock"; DJ power mode (Preferences > Global Settings > Power: Mild and Aggressive presets, idle close, close other apps from a list, battery warning; every option off until you choose); closing while minimized (a Windows restart) now saves first. rc.36: Setup's System check works for any computer and hardware: it lists the sound devices and controllers it finds as information and never expects a particular mixer or controller; the Xone:DB2 driver warning moved to the pre-gig check; the DB2 reset task is installed only where a DB2 or its driver is present; test runs draw with one graphics backend. rc.35: the setup (Harvesta-PRO-Setup-....exe) draws with DirectX 12 like the app, so it opens on the X1 Yoga (it crashed in Intel's Vulkan driver before its window showed). rc.34: fixes a freeze in rc.33 (the window went white) when a Stem Deck got a song without stems, and the same kind of freeze on Preferences > Import (also in earlier versions). rc.33: Preferences > Loading > Load as Stem works like Traktor: a song whose stems were made loads as a Stem Deck by default, Shift + drag-drop loads the original song (the choice can be swapped); the old "Harvesta" page is gone, each of its settings is on the Traktor page it belongs to (your saved settings are kept); Decks Layout > Overview Stripe visibility works (default Always, as Traktor); Written to File Tags lists Traktor's four choices (greyed: Harvesta never writes tags); Windows restarting or shutting down closes Harvesta the normal way (recording finished, settings saved); the pre-gig check lists missing and empty files on their own line; drag songs in from Explorer; DirectX 12 graphics first; Stem Deck selectable per deck; recorder fixes; Track End Warning and zoom buttons as Traktor 4.4.1; fresh-install defaults as Traktor 4.4.1. rc.32: prepared stems are not loaded unless you turn it on (Preferences > Harvesta > Stems); the Vocal model option is marked experimental and slower (Standard scored better in both quality tests). rc.31: test runs can end with the decks stopped for a while (for the stems test). rc.30: stems (private build only, the models are never shipped): Generate Stems makes a song's drums, bass, other and vocals while no deck plays, and a song with stems plays as a Stem Deck (four coloured rows with volume, mute, filter and FX send per stem, also on the keyboard, MIDI and X1); Export Stems / Import Stems carry them to another computer; the limiter type reads "Maximizer" (Boost 0-20 dB, presets Fast/Smooth); auto gain follows Traktor's analysed gain more closely; crash reports are pulled reliably. rc.29: a second waveform look, colours fitted to Traktor 4 on your own track (the old look stays selectable); tracks load faster (decoding on up to 4 threads); an offline crash reporter with a notice and "Copy report to..." at the next start; the log notes the DB2 driver's latency at each open. rc.28: the Xone:DB2's ASIO driver stays loaded between reopens of the same device, so a reopen no longer leaves a driver handle behind (HV-034); it is loaded afresh after the mixer is gone from USB, a failed open, a device, rate or buffer change, for its control panel and before a USB restart. rc.27: the sound card no longer keeps a Windows handle behind at each reopen (HV-034, MMCSS); Preferences match Traktor Pro 4 page by page (names, order, controls; items Harvesta cannot do yet are shown greyed), and Harvesta's own settings moved to a last page "Harvesta"; the decks' button text, rows, tempo fader, overview and hotcue numbers match Traktor 4 more closely. rc.26: loading onto a playing deck works when "Loading only into stopped Deck" is off; GRID page: Move Grid Left/Right by a beat, Set Downbeat, BPM x2/3; crisper, solid waveforms drawn per screen pixel; a new recording shows in Audio Recordings at once; the Track End Warning flashes only while the deck plays; the demo tracks are "Demo Groove 1-4"; recorder GAIN up to +24 dB from the External Input, with its level in dBFS and CLIP; the log notes when the Xone:DB2 comes back. rc.25: the effects now match Traktor's measured sound much more closely (Filter, Delay, Gater, Flanger, Phaser, Beatmasher, the delays and reverbs, Bouncer, Turntable). rc.24: 64-beat loops (one step above 32) on the loop row, the X1 LOOP knob, keyboard, MIDI and mappings. rc.23: the selected track is always fully visible (the list scrolls in whole rows, wheel included); Preferences > Browser Details has a list Font Size, default matched to Traktor's row height so more rows fit. rc.22: the X1 browse knob turned clockwise now moves down the list (it went up), and the track list scrolls to keep the selected track in view. rc.21: FX Effect 1/2/3 selector commands, Send Monitor State as a command, 'Is In Active Loop' out command, LED readouts for every Out-capable command. rc.20: a slow audio callback at close no longer leaves the engine unfetchable (reopen works). rc.19: the Xone:DB2 restart attempts are capped (3 in 2 minutes, 10 s apart, then the switch-it-off banner); a stuck X1 call is given up after 1 s; the collection file now ends with a check line, so a half-written file is never loaded.

This is the big one. It is v0.4.7 plus everything built this weekend. Your music folders are never touched.

### Try these first

1. **Drive the decks from both X1s.** Play, cue, sync, loops, beat jump, browse and load, the FX knobs. The lights should follow the decks. Press a loop size twice to end the loop.
2. **Help > Pre-gig Check.** Run it before you start mixing. Every line should pass, or say plainly what to fix.
3. **Help > Devices.** It lists the Xone:DB2, both X1s and the laptop. Press Test LEDs and both X1s should light up.
4. **Put it next to Traktor.** The Essential, Extended, Mixer, Browser, Preparation and Parallel layouts, the fonts, row heights and waveform zoom now follow Traktor's captures. Try the new waveform colour modes too.
5. **Start it a few times, then play.** Sound should come within about a second, and the timing should feel steadier.
6. **Record the DB2's mix.** Mix Recorder > Source External, then pick the input pair that carries the DB2's mix (try 1/2 first). Move an EQ and a fader while recording, then play it back.
7. **Preview in your headphones.** Output Routing > Output Preview: pick a pair, press that channel's CUE on the DB2, and preview a track from the browser.
8. **Open the X1 mapping editor.** Controller Manager > Kontrol X1 MK1. Press controls and watch them light up on screen.

### What's new

**Sound and the Xone:DB2**
- Steadier timing. The wobbles of about 16 ms that we kept seeing are gone in the short checks. A long run is still to be judged by you.
- Faster start: the DB2 now starts in about 0.6 seconds.
- A start that comes up silent should be caught and fixed in about a second, on its own. It has not happened on the laptop since the change, so watch for it.
- Harvesta no longer wakes the sound driver for no reason. The driver is only used when it plays, and its latency and control panel show in Audio Setup. Opening the drivers control panel stops the sound until you close it.
- While it plays, the laptop stays awake and switches to the DJ power plan. Closing the lid does nothing in that plan. Your old plan comes back when you quit, even after a crash.
- The DB2 sets itself up until you choose otherwise.

**Controllers**
- Both X1 MK1 units drive the decks, told apart by serial number, through Native Instruments' own driver. Traktor still works.
- A mapping editor for the X1 with a picture of the hardware, and import of your Traktor X1 settings and mappings (.tsi).
- Generic MIDI controllers: pick input and output ports, learn buttons, faders and knobs, drive LEDs.
- Many more things can be mapped to keys, X1 or MIDI: every browser action, Move Cue and Grid commands, BPM Adjust.
- New settings, as in Traktor: Swap Channels, Deck Focus, Sample Dir and Root Dir, and settings Import/Export.
- Deck Focus follows the X1 you touched last. BEAT < and > jump by the deck's Move size, as in Traktor.
- The MIDI icon in the header flashes when an X1 sends.

**Library and browser**
- Faster track loads: Harvesta remembers each track's BPM, grid and key (about 2 s down to 0.5 s). A tool can fill this memory for the whole collection.
- Importing a Traktor collection (NML) now brings cues, beat grid, key and gain. Importing again fills gaps without doubling cues.
- On first start Harvesta offers to bring in your Traktor set-up: collection, playlists and X1 settings. It only reads them.
- iTunes import brings rating, play count, comment, grouping, dates and track number.
- Remix sets (.trak) import as a playlist. Stem files show in the list.
- Your collection is saved safely as you work. A crash no longer loses edits or play history.
- The key highlight follows the deck's locked key. You can change the browser font. Search and tree commands work from keys and X1.

**Mixing and recording**
- External mixing options follow the Traktor manual, including the Limiter and Maximizer labels and behaviour.
- Mix Recorder can record the DB2's mix from an input pair you choose. Recordings go outside your Music folders, with the path and an Open folder button shown.
- Output Preview: choose any output pair for the preview player, as in Traktor. It stays unassigned until you pick one.

**Look**
- The header, decks, mixer, browser, fonts and waveform zoom match Traktor's captures in the Essential, Extended, Mixer, Browser, Preparation and Parallel layouts. Layouts with no Traktor capture to compare (External with no mixer column, 4 decks Small) are for you to judge next to Traktor. Essential decks now have Traktor's compact loop size box instead of mouse IN/OUT.
- New waveform colour modes: Ultraviolet, Infrared, X-Ray and Spectrum.
- Parallel Slim and Parallel Full deck sizes in every layout. View > Layouts and Fullscreen are in the menu.

**Setup and data**
- Only one copy of Harvesta runs. Starting it again brings the open window forward. The window remembers its size and place.
- The data folder is now %APPDATA%\Harvesta (it moved on the first start). You can move it from File Management > Root Dir; it moves at the next start, with a check, and never into a music folder.
- Setup removes older copies itself. Uninstall closes a running Harvesta first. "Install and restart" says why if it cannot finish.
- All old internal names are gone from the app.

**Your music is safe**
- Harvesta never writes to your music folders. It does not write tags.
- "Delete from Collection" only removes the entry. The file stays where it is.
- Exports and recordings refuse to save into a music folder.

### Known gaps

- Traktor Pak import is not done.
- Importing Traktor .tsi files for generic MIDI controllers is not done. The X1 import works.
- FX default values are not changed yet. Your stored Traktor settings hold them, but which number belongs to which knob still has to be checked against Traktor (press RST on Gater and read the knobs).
- Three colour modes (Ultraviolet, Infrared, X-Ray) were drawn from the manual alone. They are best guesses, so tell me which ones look wrong next to Traktor.
- 3 tracks in the collection could not be analysed.
- Only you can judge on Sunday: how the X1s feel, which input pair carries the DB2's mix, the Maximizer by ear, how it looks next to Traktor, and whether the sound stays steady over a long mix.
- No long soak was run for this build. Only short checks.

### If something goes wrong

On the laptop, open `runs\FALLBACK-to-v0.4.7.txt`. It has the exact commands. In short:
1. Quit Harvesta.
2. Restore the backed-up data folder (`runs\backup-data-v0.4.7-20261107`) to the folder v0.4.7 uses, as the file says.
3. Run the saved v0.4.7 program from `runs\backup-v0.4.7`.

## v0.4 (in progress; 0.4.0 is the laptop test build of 5 Nov for HV-023 and HV-032; 0.4.1, tag `v0.4.1`, the laptop test build of 6 Nov for HV-037, HV-038 and HV-032; 0.4.2, tag `v0.4.2`, the same evening: the port cycle on by default; 0.4.3, tag `v0.4.3`: the computer stays awake while Harvesta plays; 0.4.4, tag `v0.4.4`: a second witness for the soaks; 0.4.5, tag `v0.4.5`, built but not installed; 0.4.6, tag `v0.4.6`: the audio callback kept on the fast cores, off CPU 0; 0.4.7, tag `v0.4.7`: the build for the test window of 8 Nov)

- **Both Kontrol X1 MK1 units drive the decks (HV-008):**
  - Through Native Instruments' own driver, so Traktor keeps working. KOQMMTS7 drives decks A+C and MX0P8RO2 drives B+D.
  - Traktor's default mapping: play, cue, sync, loops (the active size again ends the loop), beat jump, browse and load, the FX units, and hotcues in the HOTCUE layer. SHIFT is hold, HOTCUE is toggle. The LEDs follow the decks.
  - The Controller Manager shows each unit's state, and the health log records connects and losses.
- **A stuck DB2 start is fixed in about 3 s (HV-042):** "Starting Xone:DB2…" shows over the decks until the first sound, and a start with no sound 1 s after the open is reset at once.
- **SYNC stays on** for every next track until it is switched off (HV-033, from 6 Nov).
- **Faster loads (HV-021):** a track's detected BPM, grid and key are kept after its first analysis, and later loads reuse them (2.0 s → 0.5 s on a 7-minute MP3).
- **Waveform colours like Traktor's Spectrum mode (HV-040):** bass red and treble blue, with mids green. **Steadier scrolling (HV-019):** the outline and grain no longer shimmer, and the position glides between audio updates.
- **One copy at a time (HV-026):** a second start brings the open window to the front. **The window keeps its size and place (HV-009).**
- **Soak tools:** the health log adds "callback_wobble" lines, the performance counter on glitch lines, a clock line and the callback thread's id. The unattended soak runs segments back to back. tools/segment_report.py summarises each segment.

- **The audio callback stays off CPU 0 (HV-032):**
  - On its first callback, and again whenever the driver calls back on a new thread, the sound card driver's thread is kept on the fastest cores except the one CPU 0 is on. On the laptop's i7-1260P that is processors 2–7: the performance cores without CPU 0 and its pair, CPU 1. The health log says which ("audio_cpus" at the start; "on its chosen processors" in each "callback_thread" line).
  - Why: in the 3-hour awake soak of 7 Nov, the one dropout (28.7 ms) was a callback that started on CPU 0 and was held there while the other cores ran on time. On the laptop, Windows' USB host controller driver (USBXHCI.SYS) runs on CPU 0 every 5 ms for 1–2 ms each time, a quarter of that core.
  - Only Harvesta's own audio thread changes; no Windows setting does. `HARVESTA_AUDIO_CPU0=1` leaves it where the driver puts it, to compare in a soak.
  - Each "slow_callback" and "callback_gap" line now also says how long the thread actually ran on a processor (its cycle count against the processor's rated clock), and its priority. Ran about as long as the wall time: the thread itself was running. Ran much less: it was waiting, ready without a processor, or held by interrupt and DPC work (which Windows does not count to the thread).
  - The soak tools now keep a kernel trace of each of the first 3 slow callbacks or callback gaps (`kernel-glitch-N.etl`), and the kernel trace adds context switches and ready-thread events (CSWITCH, DISPATCHER). Before, the 1 GB circular file held only the last 40 minutes of a 3-hour soak. The spinning witness of 0.4.4 is left off in the soaks: at idle priority it measured other threads, not the machine.

- **A spinning witness for the soaks (HV-032, `HARVESTA_WITNESS_SPIN=1`, off by default):**
  - A thread at idle priority, pinned to the core before the last, reads the performance counter in a loop and logs every gap over 20 ms ("witness_spin_gap", at most 5,000). The status line gets `witness_spin_max_ms`.
  - Unlike the timer witness, it needs no timer. In Modern Standby on 6 Nov, every core's timers waited for CPU 0, so a late wake couldn't tell a whole-machine stop from CPU 0 being held.
  - The soak kernel trace adds WDF_DPC, WDF_INTERRUPT, POWER and IDLE_STATES, and the circular file grows to 1 GB.

- **The laptop stays awake while Harvesta plays (HV-043):**
  - While a stream is open, and while a lost sound card is being brought back, Harvesta asks Windows to keep the computer and its screen on. It lets go when the stream is closed on purpose, and when Harvesta quits.
  - Why: in the 3-hour soak of 6 Nov, the screen turned off after the 60-minute idle timeout and the laptop went into Modern Standby with the music still playing. In the 101 minutes of standby, the sound dropped 6 times for 64–117 ms. With the screen on, before and after, there were no dropouts. Mixing only on the X1s, with nobody touching the laptop, would have the same effect.
  - It changes no power setting. `powercfg /requests` lists Harvesta under SYSTEM and DISPLAY while it plays. Closing the lid still does what Windows is set to do.
  - The health log says when the request is taken and released ("keep_awake"), and if Windows refuses it ("keep_awake_failed").

- **A stuck Xone:DB2 is reset by itself (HV-023, HV-032):**
  - When the DB2 stops sending audio in mid-set, Harvesta waits 1 s, closes the stream and restarts the DB2's USB connection once, with no Windows prompt. In the tests of 5 and 6 Nov the DB2 never came back by itself from such a stop, and a reopen without the restart stayed silent. The sound is back about 7–10 s after it stopped.
  - When a stream opens and never sends audio (the DB2 left stuck by another program), the restart comes after 3 s.
  - The restart uses a task Setup installs, which runs only Windows' pnputil on the DB2's hardware id.
  - A sound card that cannot be restarted this way keeps its stream open through up to 5 s without audio, and is then reopened.
  - Each silence over 0.4 s goes into the health log ("stream_gap"). It still counts as a dropout, and the soak report lists it.
  - If the sound is still missing 8 s later, a banner says "The Xone:DB2 isn't sending audio. Switch it off and on again."
  - The restart is asked for only while Harvesta has no stream open on the DB2. Windows does not restart a device in use: it puts it off until a reboot (seen on the laptop on 5 Nov, exit code 3010). Nothing is reopened until Windows has finished, and the log says whether it restarted the DB2 or put it off. If it put it off, the power-cycle banner shows at once.
  - Both steps go into the health log ("db2_reset").
  - For the laptop tests only: HARVESTA_RIDE_OUT_MS sets how long a silent stream stays open. HARVESTA_TEST_DB2_RESET_S forces one close-and-reset that many seconds after the start.
  - Uninstall asks Windows for permission once, to remove the task.
- **An unplugged Xone:DB2 is waited for (HV-038):**
  - When the DB2 leaves USB (cable out, or switched off), Harvesta sees it within half a second.
  - It doesn't restart the DB2 or ask you to switch it off and on. The banner says the DB2 is disconnected and that the sound comes back by itself.
  - Nothing is opened while the DB2 is away. Before, Harvesta opened its driver at 44.1 kHz, and when the mixer came back the driver asked for a reset, which cost about 4 s.
  - It checks for the mixer 5 times a second, so the sound is back about 1.5 s after the DB2 is on USB again. The mixer itself takes about 1.1 s.
  - "Seconds without sound" in the health log now counts from the last audio callback.
  - After every open, the health log gives the first callback to the millisecond ("first_callback"), so a drill measures replug to sound directly.
- **DB2 reset by a USB port cycle (HV-037), for the laptop trial only:**
  - The DB2 is reset by cycling its USB port through its own driver, the effect of a quick cable pull. In the trial of 6 Nov it was back on USB in 0.5 s, against about 6 s for Windows' restart, and the sound was back 2.0 s after it stopped. It's the default from v0.4.2; `HARVESTA_DB2_PORT_CYCLE=0` switches it off (Windows' restart alone).
  - The order (approved 6 Nov): 1 s without a callback while the DB2 is on USB, then the port cycle, then Windows' restart if the DB2 isn't back on USB within about 4 s. There are no reopens before the reset: in the trace of 6 Nov, a reopen never reached the mixer.
  - If the port cycle brings the DB2 back on USB but its reopened stream stays silent for 3 s, Windows restarts it once (approved 6 Nov). Only if that fails too does the banner ask you to switch it off and on. There is at most one such restart per stall.
  - The health log's "s without sound" counts from the last callback to the first new one.
- **Callback gaps over 30 ms are logged (HV-032):** each one gets a "callback_gap" line in the health log, with the longest gap of that second, and the status line counts them ("gaps_30"). The soak report lists them. In the 1.2.0 stall of 6 Nov, an 87 ms gap came just before the DB2 stopped. It was the only gap over 20 ms in 105 minutes.
  - Each such line names the processor the callbacks ran on.
  - A callback that runs over 20 ms gets a "slow_callback" line with its processor at the start and the end. At the stall, one callback ran 86.9 ms; the next slowest in 180 minutes ran 12 ms.
  - The health thread logs how late each of its ticks is ("tick_late_ms"), and a "sampler_late" line when a tick is over 20 ms late. Together, these show whether a pause stopped the whole laptop or held one processor.
  - For soaks only, `HARVESTA_WITNESS=1` starts a "witness" thread. It runs on the last processor (or `HARVESTA_WITNESS_CPU`), away from CPU 0, wakes every millisecond at time-critical priority, and logs each wake over 20 ms late ("witness_late"), with the precise system time to line it up with a USB trace. The status line gives its worst wake each second ("witness_late_max_ms").
    - A late wake at the time of a USB gap on CPU 0 means the whole laptop stopped. On-time wakes through the gap mean CPU 0 alone was held.
    - It's off by default, and nothing in the audio path changes.
    - On the mini PC its worst wake was 4–7 ms a second. CPU 2 there was up to 36 ms late, even without Harvesta.
  - `tools/db2/db2-portcycle.ps1` tries the cycle once by hand.
- **Setup's System check** finds the Xone:DB2 by its real USB id (0A4A:FFD2).
- **Less memory and CPU over a long set (HV-013):**
  - A loaded track takes only the memory its audio needs. Before, it could reserve up to twice that (268 MB for a 7.6-minute track), which with four decks loaded was about 400 MB more.
  - A stopped deck costs nothing once its channel is silent. Before, decks C and D stopped with their tracks loaded still cost a quarter of the audio time. A stopped deck with an FX unit on it keeps running, so its echoes go on.
  - The health log gives the memory of the loaded tracks ("tracks_mb"), and the soak report shows the memory change without it.
  - The thread that calls the audio back (the ASIO driver's own) joins Windows' "Pro Audio" scheduling and is never slowed down to save power, and Windows is told not to power-throttle Harvesta when its window is not in front. On a CPU with fast and slow cores, such as the laptop's i7-1260P, the audio then stays on the fast ones. The health log says what Windows granted ("callback_thread", "power_throttling").

- **SYNC stays on (HV-033):** once a deck's SYNC is on, it stays on for every next track loaded onto that deck, until you switch it off.
  - A deck that becomes tempo master, by AUTO or by its MASTER button, keeps SYNC lit. Traktor puts it out here; this follows your requirement instead.
  - The master's tempo fader still works.
  - The next track loaded onto it follows whichever deck is master then.
  - Preferences > Loading > Reset deck on load no longer switches SYNC off.

## v0.3.1 (tag `v0.3.1`, commit 4d0fac1, 2026-11-05)

- **External mixing looks like Traktor Pro 4's:**
  - faders without handles, and an empty crossfader slot;
  - the GAIN, EQ and filter knobs dark;
  - KEY, FX assign and cue as usual.
- **No mixer column** when a layout's Mixer Layout has EQ + Fader and Filter + Key + Gain + Cue + Balance both off: the decks take the width (the user's Xone:DB2 layout).
- **Output Routing** is laid out like Traktor's: a heading per output, with L and R rows of wide lists.
- **Decks Layout:**
  - the deck layout, tempo faders and deck header are saved per layout; the waveform settings are shared, as in Traktor;
  - 1, 2 or 4 decks in every layout;
  - the Essential layout starts with tempo faders on A and B only.
- **Waveform:** a darker background (#121212) with a 1 px line under the track information.
- **Tempo fader off:** the SYNC row, waveform and stripe take its place.

## v0.3 (tag `v0.3`, commit 93a0ee0, 2026-11-05, on the laptop only)

- **Updates:** Harvesta PRO checks GitHub for a newer version 15 seconds after the start and every
  4 hours, and downloads it in the background (checked against the release's SHA-256). Preferences
  > Global Settings > Updates: Check for Updates on or off, and when a download is ready either
  *Remind me to install* (a blue reminder with Install and restart or Later; it shows only while no
  deck plays, and Later waits until the next start) or *Install at next start*. Also in About
  (Check Now, Install and restart) and Help > Check for Updates. A dot after the version in the
  header means an update is ready.
- **Setup wizard:** `Harvesta-PRO-Setup-v0.3.exe` installs Harvesta PRO in
  `C:\Program Files\Harvesta` (Welcome, System check, Options, Installing, Done). The system
  check shows Windows, memory, disk space, screen, graphics, sound outputs, the Xone:DB2 and its
  ASIO driver, the Kontrol X1s found and whether updates can be reached. One Windows permission
  prompt at install; setup gives your Windows user write access to the folder, so updates install
  without asking. Start menu and desktop shortcuts; uninstall from Settings > Apps (keep or
  remove settings and collection).
- **Loops:** pressing the loop size that is already looping switches the loop off, and the
  track plays on from where it is. Another size changes the loop.
- **Preferences > Decks Layout and Mixer behave as in Traktor:**
  - 4 decks (Show Deck C & D) in every layout and deck size.
  - Every option on the Decks Layout page is saved with the active layout.
  - The Mixer Layout ticks work in every layout that has a mixer.
  - External mixing greys the controls that do nothing instead of hiding them.
  - The crossfader curve is saved.
  - Ticking Autogain sets the decks already loaded.
  - New: External "Apply Headroom to Channel Meters".
  - A Preferences change no longer restarts the sound unless the headphone device or its routing changed.
  - Choices for a later version are shown greyed: Remix, Stem and Live Input decks, three colour modes, and the Parallel deck sizes.
- **Sound card start-up:** when the Xone:DB2's ASIO driver is slow to send its first audio
  after opening, each retry now waits longer (1, 2, 4, then 8 s) instead of giving up after 1 s
  every time, which could leave Harvesta silent. Harvesta also closes the sound card the moment
  it is asked to quit (Install and restart too), so the driver is ready for the next start; the
  health log says "audio_stopped" with how long it took.
- **Soak test:** `harvesta_pro.exe --soak 180` plays an unattended 3-hour set (decks A and B
  synced, a new track every 4 minutes, decks C and D for ten minutes each hour) for the
  stability test; `tools/soak_report.py` checks the result. The health log also counts audio
  callbacks more than 1.5 periods late.
- **Releases** are published with `tools/release.ps1` to the public repo nozinoz/harvesta-releases
  (only the exe and its notes; the source stays private).
- About names Steinberg's ASIO.

## v0.2 (tag `v0.2`, commit b2f1262, 2026-11-05)

- The version shown in the app comes from `app/Cargo.toml`; the health log names the version in
  its first line.
- **Splash screen** the moment the app is started: logo, version, build and what is loading. It
  fades out when the main window has drawn its first frame. The health log gets one "startup"
  line with the time each step took.
- **Logo:** the Harvesta PRO mark (record, tone-arm, rising bars, sickle), redrawn as a vector
  from the Gemini design. It appears on the splash, in the header, in About, as the window and
  taskbar icon, and as the .exe icon. The brand pack (SVG, PNG, ICO, lockups) is in
  `reference/brand/pack`, made by `reference/brand/make_brand.py`.
- **Starts in about half a second** instead of about 7: the decks start empty, as in Traktor. The
  two demo grooves were made at every start; now they are made only when loaded.

## v0.1 (tag `v0.1`, commit b5d0fb7, 2026-11-05)

The first build tested on the laptop with the Xone:DB2 (External mode, ASIO). It includes:

- **Engine:** the audio thread owns the engine (no shared lock), health log, Signalsmith keylock,
  beat sync that follows the master tempo exactly and pulls the phase in.
- **External mode:** ASIO output, per-deck output routing (A 1/2, C 3/4, B 5/6, D 7/8), playing
  decks count as on air, so the tempo master holds in External mode.
- **Audio recovery:** a stalled or lost device is found within a second and reopened until it is
  back, with no restart (tested: DB2 power cycle, sound back by itself).
- **Grids:** MP3s decode on Traktor's timeline (imported grids were 51 ms off), better autogrid,
  NML import.
- **Look and behaviour:** both Traktor review passes (B1-B20): deck, mixer, global section, FX,
  browser, layouts and Preferences as in Traktor Pro 4.
- **Build:** a self-contained exe (no MinGW DLLs needed).

Not yet: X1 MK1 support, MIDI input, the 11 mod-pack effects.
