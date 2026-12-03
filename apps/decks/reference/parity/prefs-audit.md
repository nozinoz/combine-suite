# Preferences audit: Harvesta PRO v0.5 against Traktor Pro 4.4.1 (HV-078)

Date: 2026-11-08. Harvesta: v0.5, commit 5b65ee8 (code in `app/src`: `ui_settings.rs`, `ui_prefs2.rs`,
`ui_controller.rs`, `ui_x1map.rs`; defaults in `app.rs` `Prefs::default`, `collection.rs`
`BrowserPrefs::default`, `engine.rs`, `mixer.rs`, `outputs.rs`, `fx.rs`). This is an audit only; no app
code was changed.

Sources:
- Captures of Traktor 4.4.1: `reference/visual/traktor-4.4.1/p2/prefs-*.png` (01-09, 11-16, 19-22).
  Missing numbers: 10 = Remix Decks, 17 = Streaming, 18 = Broadcasting, 23 = Controller Manager. These four
  come from the manual only (`Traktor-Pro-4-Manual-English.txt`, lines ~6476-7640), and say so below.
  Capture 12 is the Ozone Maximizer page.
- The captures come from the user's own Traktor install (paths such as `C:\Users\nosta\...`), so a few values
  in them are the user's choices, not Traktor's factory defaults. Where a Harvesta default differs from a
  capture I say "capture shows" and mark it "verify".
- Some captures are cut off at the bottom (Effects list, File Management buttons). Those parts come from
  the manual.
- BACKLOG.md in this v0.5 worktree stops at HV-064; HV-065 to HV-078 were read from the main checkout's
  BACKLOG.md.

Status words: same, missing, extra, renamed, moved, different (behaviour, options, range, default or control
type), not built (shown but does nothing).

## Summary

Page level: 23 of 23 page names present in Traktor's order (1 renamed: Maximizer); 5 pages are placeholders (External Sync, Timecode Setup, Remix Decks, Streaming, Broadcasting); the X1 page moved into Controller Manager; CDJ-3000 page missing.

Item rows audited: 188.

| Status | Rows |
|---|---|
| same | 88 |
| different | 31 |
| renamed | 11 |
| moved | 2 |
| extra | 23 |
| missing | 20 |
| not built | 13 |

Top 15 gaps and the list of liberties are at the end of this file.


## Page list comparison

| # | Traktor 4.4.1 order | Harvesta order | Note |
|---|---------------------|----------------|------|
| 1 | Audio Setup | Audio Setup | same |
| 2 | Output Routing | Output Routing | same |
| 3 | Input Routing | Input Routing | same |
| 4 | External Sync | External Sync | placeholder page |
| 5 | Timecode Setup | Timecode Setup | placeholder page |
| 6 | Loading | Loading | same |
| 7 | Transport | Transport | same |
| 8 | Decks Layout | Decks Layout | same |
| 9 | Track Decks | Track Decks | same |
| 10 | Remix Decks | Remix Decks | placeholder page |
| 11 | Mixer | Mixer | same |
| 12 | Ozone Maximizer | Maximizer | renamed (no iZotope name) |
| 13 | Global Settings | Global Settings | same |
| 14 | Effects | Effects | same |
| 15 | Mix Recorder | Mix Recorder | same |
| 16 | Loop Recorder | Loop Recorder | same |
| 17 | Streaming | Streaming | placeholder page |
| 18 | Broadcasting | Broadcasting | placeholder page |
| 19 | Browser Details | Browser Details | same |
| 20 | Layout Manager | Layout Manager | same |
| 21 | File Management | File Management | same |
| 22 | Analyze Options | Analyze Options | same |
| 23 | Controller Manager | Controller Manager | same; Harvesta adds a "Kontrol X1 MK1" / "Keyboard and MIDI" switch at the top |
| - | device pages that appear when hardware is plugged in (Traktor X1, Pioneer CDJ-3000) | none; the X1 page lives inside Controller Manager (`ui_x1map.rs`) | moved; no CDJ-3000 page |

The 23 page names and their order are the same, with one rename. Pages 4, 5, 10, 17, 18 are placeholders that
say "<name> is not part of Harvesta PRO v0.5. The original has this page; nothing here changes the app."
(`not_here` in `ui_settings.rs`). The bottom bar (Reset Settings to Default, Import, Export, Close) is the
same; Import and Export open a category filter as the manual describes (`ui_prefs2.rs`). Window size:
Traktor's dialog is about 656 x 739 px, Harvesta's floating dialog is 640 x 668 px; at first start Harvesta
shows Preferences as a full-window setup screen (our own, with the first-start set-up flow, HV-047/HV-061).

## 1. Audio Setup (capture 01)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| (none) | the driver is part of the device name, e.g. "2- High Definition Audio Device (WASAPI...)" | Driver | extra | drop-down of sound systems (WASAPI / ASIO); our own liberty |
| Audio Device | drop-down of devices | Audio Device | different | lists only the chosen driver's devices; first entry "System default: ..."; adds "(N out)" after a name |
| (none) | - | Channels | extra | read-only box ("N outputs, format"); our own liberty |
| (none) | - | Use the Xone:DB2 set-up | extra | button; asked: HV-047 |
| Sample Rate | drop-down, 48000 Hz | Sample Rate | same | list read from the device; entries "48000 Hz" |
| Buffer Size | bar plus value (512); on Windows set in the driver panel | Buffer Size | same | bar is read-only when the driver fixes the size (DB2: 512); draggable when the driver has a range |
| (none) | - | Default (next to Buffer Size) | extra | button, "back to the driver's own size"; our own liberty |
| Settings (Windows, manual) | button that opens the audio device's control panel | Settings | same | shown for ASIO only; asked: HV-060 |
| Latency: Processing / Output / Overall | three read-only values in ms (10.7 / 10.7 = 21.4) | Latency : | same | Output uses the driver's reported latency when it has one (HV-060) |
| (none) | - | "Reported by the driver" hint | extra | asked: HV-060 |
| Phono / Line > Input Channel | box "not supported" | Phono / Line > Input Channel | same | |
| Routing > Swap Channels | 3x3 grid of arrow buttons | Routing > Swap Channels | same | tooltips are ours |
| Built-in Soundcard > Win Built-In | drop-down, "Please choose..." | Built-in Soundcard > Win Built-In | same | |
| Multi-Core > Multi-Core Processing | check box in a dark field, ticked | Multi-Core > Multi-Core Processing | same | |
| Reset Settings to Default / Import / Export / Close | bottom bar | same | same | Reset keeps music folders, favourites, columns |

## 2. Output Routing (capture 02)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Mixing Mode | two radio boxes Internal / External | Mixing Mode | same | |
| (none) | - | Use the Xone:DB2 set-up (button + hint) | extra | asked: HV-047 |
| Output Monitor L / R | two "- not connected -" drop-downs, Mono check box on the L row | Output Monitor (headphones) | different | Internal mode first shows a mode drop-down ("- not connected -", "A pair of the main sound card", "Split: left = shop, right = headphones (mono)", "A second sound device"); the L/R pair shows only for "A pair". The Split and second-device modes are ours; no HV row found. The section title adds "(headphones)" |
| Output Monitor > Mono | check box | Mono | moved | own row under the monitor |
| Output Master L / R + Mono | two drop-downs, Mono check box | Output Master | different | L/R rows plus a Mono row; entries read "1: Out 1" (Traktor shows the driver's channel names) |
| Output Record L / R | two drop-downs | Output Record | same | |
| (none) | - | Apply | extra | button restarts the sound; Traktor applies at once |
| Output Deck A-D (External) | one L/R pair each | Output Deck A-D | same | |
| Output Preview (External) | one L/R pair | Output Preview | same | used by HV-053 |
| Output FX Return (External) | one L/R pair | Output FX Return | not built | listed, stays silent (send effects not built) |
| (none) | - | Default routing for this card | extra | button; DB2 layout A 1/2, C 3/4, B 5/6, D 7/8 (HV-047) |

## 3. Input Routing (capture 03)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Input Deck A / B / C / D | L (Mono) and R drop-downs, level meter each | Input Deck A-D | not built | one greyed "- not connected -" button each; no L/R pair, no meter |
| Input FX Send (Ext) | L (Mono) and R drop-downs | Input FX Send (Ext) | not built | greyed |
| Input Aux | two groups of L (Mono) / R drop-downs | Input Aux | different | one drop-down of whole input devices, not channel pairs; one aux, not two |
| (none) | - | refresh button, level meter, status hints | extra | our own |

## 4. External Sync (capture 04)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| External Clock Source | radio LINK (default) / EXT | - | missing | placeholder page; no Link, no MIDI clock |
| MIDI Clock Settings > Enable MIDI Clock | check box, off | - | missing | |

## 5. Timecode Setup (capture 05)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Timecode Inputs (four scopes A-D, each with a mode such as "Internal Playback") | scopes and drop-downs | - | missing | placeholder; no timecode control in Harvesta |
| Tracking > Track Start Position | drop-down, 0 min (up to 10 min) | - | missing | |
| Turntable Speed ([] 45 rpm), Tracking Alert, Load next track when flipping record, Use playlist scrolling zone, Switch to Absolute Mode in lead-in, Switch to Absolute Mode when loading, Skip to start in lead-in | check boxes (the last one ticked) | - | missing | |

## 6. Loading (capture 06)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Loading only into stopped deck | check box; capture shows off | Loading only into stopped Deck | different | Harvesta default is ON (`loading_only_stopped: true`). Verify Traktor's factory default; HV-068 shows the user wanted it off |
| Stop playback at end of track | on | Stop playback at end of track | same | |
| Duplicate deck when loading same track | on | Duplicate Deck when loading same track | same | capital D (manual wording), cosmetic |
| Load next at end of track | off | Load next at end of track | same | |
| Initially cue to load marker | on | Initially cue to Load Marker | same | capital M, cosmetic |
| Activate fade in and fade out markers | on | Activate Fade In & Fade Out Markers | renamed | "&" for "and" |
| Cruise loops playlist | on | Cruise loops playlist | same | |
| Loading to Deck > Load as Stem | drop-down "Drag-drop / Push (controller default)" | Load as Stem | not built | box "not supported" |
| Loading to Deck > Load as Track | text "Shift + drag-drop / Double Push (controller alternative)" | - | missing | |
| Reset all deck controls when loading track | capture shows on | Reset all Deck controls when loading track | different | Harvesta default is OFF; verify Traktor's factory default |
| Reset all mixer controls when loading track | off | Reset all mixer controls when loading track | same | |

## 7. Transport (capture 07)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Tempo (eye icon beside the title) | eye icon = setting is saved per layout | Tempo | missing | no eye icons on any page (also Decks Layout, Mixer, Global Settings) |
| Set Tempo Range To | drop-down, 100 % | Set Tempo Range To | different | list 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 25, 35, 50, 100 %; verify against Traktor's list |
| Current Tempo Range | four read-only boxes "8 %" | Current Tempo Range | different | boxes read "A 8 %" (deck letter added) |
| Tempo Bend > Sensitivity | slider, 100 % | Sensitivity | different | slider 0 to 200 % with an egui value box |
| Tempo Bend Progressive Sensitivity | off | same | same | |
| Sync Mode | radio Tempo Sync / Beat Sync (Beat Sync) | Sync Mode | same | |
| Auto Master Mode > Remix Decks can be Tempo Master | on | same | not built | greyed, on (no Remix Decks) |
| Only On Air Decks can be Tempo Master | off | same | same | |
| Key Lock > Mode | radio Scratch / Normal (Normal) | Mode | same | |
| Key Lock > Appearance | "Show Resulting Key and Offset", on | Displaying resulting key and offset | renamed | |
| Loops > Auto-Detect Size | slider, 10 sec | Auto-Detect Size | different | number box 0 to 600 s instead of a slider |
| (none) | - | Phase Sync on Loop Exit | extra | check box, on; not on Traktor's page; our own liberty (no HV row) |
| Play Count > Min. Playtime | slider, 10.0 sec | Min. Playtime | different | slider 0 to 120 s |
| Beat Counter > Bars per Phrase | slider, 4 bars | Bars per Phrase | different | number box 0 to 64 |
| Mouse Control > Mode | radio Vinyl / Snap (Snap) | Mode | same | |
| Cue Play (CUP) Mode > Mode | radio Instant / On Release (Instant) | Mode | same | |

## 8. Decks Layout (capture 08)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Deck Flavor A, B, C, D | four drop-downs, each "Track Deck" (also Remix, Stem, Live Input) | Deck Flavor | different | one drop-down labelled "A, B, C, D"; other flavours greyed "planned for a later version" (HV-020) |
| Deck Layout > Decks | drop-down, "4 Decks" | Decks | different | options 1, 2, 4, those the active layout cannot draw are greyed; default 2 |
| Size A & B / Size C & D | drop-downs, "Advanced" | same | same | seven sizes |
| Tempo Fader | four check boxes "Deck A" .. "Deck D" in 2x2 | Tempo Fader | renamed | labels "A".."D" in one row |
| Platter / Scope | four drop-downs, Off | Platter / Scope | not built | one read-only line "Off (scratch control is not part of Harvesta PRO)" |
| Waveform > Grid Mode | drop-down, Dim | Grid Mode | same | Full, Dim, Ticks, Invisible |
| Grid Edit Contrast | slider, 60 % | Grid Edit Contrast | same | |
| Grid Markers reset Downbeat | on | same | same | |
| Show Minute Markers | off | same | same | |
| Show Bar Markers | on | same | same | |
| Color Mode | drop-down, Spectrum | Color Mode | same | Ultraviolet, Infrared, X-Ray, Spectrum |
| Overview Stripe > Cue Point Visibility | drop-down, Always | same | not built | greyed, one choice "Always" |
| Overview Stripe > Grid Marker Visibility | drop-down, Always | same | not built | greyed |
| Deck Header > Show Cover Art | on | same | same | |
| Deck Header > Show Phase Meter | on | same | same | |
| (none) | - | hint "Saved in the active layout..." | extra | text only |

## 9. Track Decks (capture 09)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Deck Header > Top Row | three drop-downs: Title, Remaining Time, Stable BPM | Top Row | same | same defaults |
| Middle Row | Artist, Total Time, Stable Tempo | Middle Row | same | |
| Bottom Row | Release, Label, Off | Bottom Row | same | |
| Advanced Tabs A, B, C, D | 2x2 drop-downs; capture shows A Move, B Cue, C Cue, D Move | Advanced Tabs | different | one row A to D; Harvesta default is Cue for all four; verify Traktor's factory default |
| Miscellaneous > Track End Warning | slider, 30 s | Track End Warning | same | 0 to 120 s; 0 = off (HV-073) |
| PlayMarker Position | slider, 50 | PlayMarker Position | same | |
| Stripe View Fit | radio Record / Track (Track) | Stripe View Fit | not built | "Record" greyed |
| Default Zoom | slider, -0.75 | Default Zoom | same | |
| (none) | - | hint "The top row is shown larger..." | extra | text only |

## 10. Remix Decks (manual only; no capture)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Remix Deck Layout: Show Volume Fader, Show Filter Fader, Permanently Show Slot Indicators, Set Auto-Gain When Loading Samples | check boxes | - | missing | placeholder page; no Remix Decks (HV-020 later) |
| Behaviors: Auto-Enable Deck Play on Sample Trigger, One-Shot Samples Ignore Punch Mode, One-Shot Samples Ignore Quantize Mode | check boxes | - | missing | |
| Saving: Auto-Save Edited Remix Sets | check box | - | missing | |

## 11. Mixer (capture 11)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| EQ Type | drop-down; capture shows Z ISO | EQ Type | different | options Classic, P600, NUO, 4-Band, Z ISO, P800; default Classic. The manual's name for the fourth type is replaced by "4-Band" (our rewording) |
| Filter Type | drop-down; capture shows Z | Filter Type | different | options Ladder, Mellow, Z; "Mellow" replaces the manual's name (our rewording); default Z |
| Match to connected NI hardware mixers | check box, ticked | same | not built | greyed, ticked |
| (none) | - | hints under EQ Type, Filter Type, Mixer FX | extra | text only |
| Mixer FX Slot 1-4 | four drop-downs: Reverb, Dual Delay, Noise, Time Gater | Mixer FX Slot 1-4 | same | same defaults; one slot per row (Traktor: two per row) |
| Crossfader > Auto Crossfade Time | slider, 4.0 sec | same | same | range 0.5 to 30 s |
| Smooth / Sharp | slider with end labels | Smooth | same | |
| (none) | - | Crossfader Side | extra | A-D "L / thru / R" buttons; Traktor sets this on the main screen; our own duplicate |
| Mixer Layout > EQ + Fader, Filter + Key + Gain + Cue + Balance, Crossfader | three check boxes (capture: only the middle one ticked) | Mixer Layout | different | Harvesta default: all three ticked; verify Traktor's default; no eye icon |
| Internal Mixing Mode > Enable Autogain | on | same | same | |
| Limiter/Boost Type + Enabled | one row: drop-down (capture: Ozone) and an "Enabled" box (ticked) | Limiter (Enabled), then Limiter/Boost Type | different | two rows in the other order; options Classic, Transparent, Maximizer (Ozone renamed); default Transparent |
| Headroom | drop-down, -3 dB | Headroom | renamed | entries read "-3dB", "None" (no space) |
| Apply Headroom to Channel Meters | off | same | same | |
| External Mixing Mode > Enable Master Volume Control | off | same | same | default off |
| Enable EQ + GAIN | off | same | same | default off |
| Enable Filter / Mixer FX | off | Enable Mixer FX | renamed | default off |
| Enable Autogain | on | same | same | |
| Limiter/Boost Type + Enabled | Ozone, ticked (capture) | Limiter/Boost Type, then Limiter | different | same row-order difference; default Transparent, enabled |
| Headroom | None (capture) | Headroom | same | default None |
| Apply Headroom to Channel Meters | off | same | same | |
| (none) | - | hint "Used when Mixing Mode is External..." | extra | text only |

## 12. Ozone Maximizer (capture 12)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| iZotope Ozone Maximizer (section title) | title, iZotope logo | Maximizer | renamed | no trademark name; our rewording |
| Boost | slider, 3.0 dB | Boost | same | 0 to 12 dB, default 3.0 |
| Preset | drop-down, Fast | Preset | different | options Smooth, Punch (default Smooth); Traktor's list has Fast |
| (none) | - | gain-reduction meter, "Use the Maximizer" button, hints | extra | our own |

## 13. Global Settings (capture 13)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Global Section > Show Global Section | on | same | same | no eye icon |
| Left / Right | drop-downs "Loop Recorder" / "Recorder" (capture) | Left / Right | renamed | entries "FX Unit 1", "LOOP RECORDER" / "FX Unit 2", "AUDIO RECORDER"; Harvesta's default is FX1 / FX2 (verify Traktor's) |
| Fullscreen Resolution | drop-down, Desktop | same | not built | greyed button "Desktop" |
| Switch to Fullscreen on Startup | off | same | same | |
| Show Tooltips | on | same | same | |
| Deck Focus | drop-down, Software | Deck Focus | different | three radio buttons Software / Hardware / None |
| Show value when over control | on | same | same | |
| Enable Deck Header Warnings | on | same | same | |
| Reset Hidden Dialogs | "Reset" button | Reset Hidden Dialogs | renamed | the button carries the label |
| Usage Data Tracking | text, "Read More" button, radio Yes / No | Usage Data | different | one line "Harvesta PRO collects no usage data."; no radio |
| (none) | - | Power > Switch to the DJ power plan while playing | extra | asked: HV-043, HV-044 |
| (none) | - | Updates > Check for Updates, When Downloaded, update controls | extra | asked: HV-001 |

## 14. Effects (capture 14)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| FX Unit Routing FX1-FX4 | drop-downs Insert / Send / Post Fader (capture: Insert) | FX1-FX4 | different | options Insert, Post Fader; "Send" greyed (not built); FX3 / FX4 greyed with 2 FX units |
| 2 FX Units / 4 FX Units | radio, 2 FX Units | same | same | |
| Restore parameters when switching FX | off | same | same | |
| FX Panel Mode FX1-FX4 | drop-downs Single / Group / Pattern Player (capture: FX1 Pattern Player, FX2-4 Group) | FX1-FX4 | different | Single, Group; "Pattern Player" greyed (not built); Harvesta defaults to Group on every unit |
| FX Pre-Selection: Available Effects / Pre-Selected Effects, Add, Remove | two lists and buttons | same | same | |
| Move Up / Move Down | two buttons | Up / Down | renamed | |
| (none) | - | hints | extra | text only |

## 15. Mix Recorder (capture 15)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Source | radio Internal / External | Source | same | |
| External Input | drop-down (grey unless External) | External Input | different | entries "Input 1/2", "Input 3/4" ... fixed 16 channels, not read from the card; asked: HV-031 |
| File > Directory | path box + "..." | Directory | same | default `Documents\Harvesta\Recordings` (Traktor: `Music\Traktor\Recordings`) |
| Prefix | text box | Prefix | same | |
| Split file at size | drop-down, 650 MB | Split File at Size | same | list 100 MB to 2048 MB |
| (none) | - | Last recording, Open folder | extra | asked: HV-031 ("easy to find"), HV-071 |

## 16. Loop Recorder (capture 16)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Latency > Rec. Latency | slider, 10 ms | Rec. Latency | not built | greyed slider |
| Overdubbing > LoopDecay | slider, 10 % | LoopDecay | same | 0 to 100 % |

## 17. Streaming (manual only; no capture)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Beatport Streaming / Beatsource Streaming (log in, free trial, log out) | buttons and login status | - | missing | placeholder page; streaming is on the v2 "rejected" list |

## 18. Broadcasting (manual only; no capture)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Proxy Settings: Custom / Default / None, Proxy Address, Port | radio and boxes | - | missing | placeholder page |
| Server Settings: Address, Port, Mount Path, Password, Format | boxes | - | missing | |
| Metadata Settings: Stream URL, Name, Description, Genre | boxes | - | missing | |

## 19. Browser Details (capture 19)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Allow Inline Editing in List Window | on | same | same | |
| Font & Font Size | font drop-down ("Traktor") and size drop-down (14) | Font & Font Size | different | font list starts with "Default" then installed fonts (asked: HV-057); sizes 9 to 18; Harvesta default 15 (capture shows 14; HV-065: the user found the list font large) |
| List Row Height | slider, 40 px | List Row Height | same | 14 to 64 px; row height follows the font size |
| Show Preview Player | off | same | same | |
| Show Cover Art | off | same | same | |
| Show Playlist Favorites | on | same | same | |
| Show Track Info | off | same | same | |
| Show Status Bar/Error Messages | on | same | same | |
| Key Highlighting | drop-down, "Only color matching keys" | same | same | four entries, same words |
| Key Reference | radio Master Deck / Deck Focus (Master Deck) | Use the focused deck as the key reference | different | one check box instead of a two-way radio (HV-056) |
| Beatport Search > Results Retrieved | slider, 100; hint "For faster search choose a smaller number" | - | missing | only needed with Beatport |
| (none) | - | hints under Inline Editing and Key reference | extra | text only |

## 20. Layout Manager (capture 20)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Change Name + Rename | text box and button | same | same | |
| Personal Layouts | table Nr / Name / Type; "1(Active)" | same | same | Essential, Extended, Browser, Mixer, Parallel, Preparation |
| Add... / Remove / Duplicate | buttons | same | same | "Add..." opens a menu of layout bases |
| Move Up / Move Down | buttons | same | same | |
| (none) | - | hint line | extra | text only |

## 21. File Management (capture 21)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Import Music-Folders at Startup | off | same | same | |
| Determine track-time automatically (before analysis) | off | same | same | |
| Analyze new imported tracks | on | same | same | |
| Analyze new tracks when loading into deck | on | same | same | |
| Save created Loops and Samples automatically | on | same | not built | greyed; tooltip says "no loop or sample recorder", yet Harvesta has a Loop Recorder (wording to check) |
| Show Consistency Check Report on Startup | off | same | same | |
| File structure mode | four radios None / Flat / Artist / Label | Playlist export (drop-down) | different | drop-down, section title kept, new row label "Playlist export", hint line |
| Tag writing mode | three radios (Write all tags to files, Only write custom Traktor tags, Do not write any tags to files) | - | missing | deliberate: HV-050 (Harvesta never changes music files) |
| Directories > Root Dir | path + "..." + Default Dir | Root Dir | different | moves the data folder at the next start; "Default" button |
| Sample Dir | path + "..." + Default Dir | Sample Dir | same | |
| Remix Sets Dir | path + "..." + Default Dir | - | missing | no Remix Sets |
| iTunes/Music | path + "..." + Default Dir | iTunes XML | renamed | |
| Music Folders | list with Add..., Delete, Change... | Music Folders | same | |

## 22. Analyze Options (capture 22)

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| BPM Range | drop-down, "Automatic" (also ranges) | BPM Range | different | "Automatic" greyed; presets plus "Custom (Min / Max)" with number boxes. The code comment says the user asked for simple presets; I found no HV row for it |
| Automatic Markers | drop-down, Only Grid Marker | same | same | No Markers, Only Grid Marker, Grid Marker and Cue Point |
| (none) | - | Analyze the tracks in the current list... | extra | button; our own liberty |
| Musical Key > Displayed in Traktor | drop-down, Open Key | Displayed in Harvesta | renamed | three notations in the same order |
| Written to File Tags | drop-down, Open Key (Musical, Musical (all sharps), Open Key, Key Text) | - | missing | stored (`key_tag_mode`) but not shown; Harvesta never writes tags (HV-050) |
| Stem Separation > Stem Files Location | path + "..." + Default Dir | - | missing | no stems |

## 23. Controller Manager (manual only; no capture)

The manual names four blocks and the repo has no screenshot, so only block names were compared.

| Traktor item | Traktor control / options / default | Harvesta item | Status | Note |
|---|---|---|---|---|
| Device Setup | block at the top (device, add, edit, ports, target) | Device Setup | same | Device drop-down, Add... (Generic Keyboard, Generic MIDI, Import..., Import from Traktor (.tsi)...), Edit... (comment, duplicate, export, delete, restore default), ports, Device Target, Modifier State; exact entries unverified |
| Assignment Table | list of assignments, Add In... / Add Out... | Assignment Table | same | |
| Device Mapping | block (Learn, Mapped to) | Device Mapping | same | |
| Mapping Details | block (Modifier Conditions, Interaction Mode) | Mapping Details | same | exact fields unverified |
| separate device page "Traktor X1" when an X1 is plugged in | own Preferences page | Kontrol X1 MK1 switch at the top of this page | moved | X1 mapping editor and device list; asked: HV-008, HV-048 |
| Pioneer CDJ-3000 page | Nudging Sensitivity slider | - | missing | no CDJ in the set |

## Liberties (our own additions or rewordings the user did not ask for)

Rewordings and renames:
- "Maximizer" for "Ozone Maximizer"; limiter type "Maximizer" for "Ozone".
- EQ type "4-Band" and filter type "Mellow" instead of the manual's names.
- "Displaying resulting key and offset", "Displayed in Harvesta", "iTunes XML", "Playlist export" (for File structure mode), "Up" / "Down" (Traktor: Move Up / Move Down), "Enable Mixer FX" (Traktor: Enable Filter / Mixer FX), Left / Right entries "FX Unit 1 / LOOP RECORDER" (Traktor: Loop Recorder / Recorder), Tempo Fader boxes "A".."D" (Traktor: Deck A..D), "Current Tempo Range" boxes with the deck letter, headroom text "-3dB".
- Placeholder wording on five pages ("is not part of Harvesta PRO...").

Extra items and controls:
- Audio Setup: Driver drop-down, Channels row, buffer Default button, hints.
- Output Routing: Output Monitor mode drop-down ("A pair", "Split", "A second sound device"), Apply button, "Default routing for this card".
- Input Routing: Input Aux as a device list with refresh button and level meter (not two L/R pairs).
- Transport: Phase Sync on Loop Exit.
- Mixer: Crossfader Side row; Limiter row order; many hint lines.
- Maximizer: "Use the Maximizer" button, gain-reduction meter.
- Analyze Options: BPM presets and Custom range replacing Automatic; "Analyze the tracks in the current list..." button.
- Browser Details: check box in place of the Key Reference radio.
- Grey hint paragraphs under many rows and tooltips on almost every control.
- First-start full-window setup screen.

Extras the user did ask for (keep, and mark as Harvesta-only): Use the Xone:DB2 set-up and hint (HV-047), Settings button and "Reported by the driver" (HV-060), power plan (HV-043, HV-044), Updates (HV-001), Mix Recorder Last recording / Open folder (HV-031, HV-071), browser font face list and sizes (HV-057, HV-065), key reference by deck (HV-056), Controller Manager X1 section (HV-008, HV-048). The 64-beat loop (HV-067) and the recorder GAIN to +24 dB (HV-075) are main-screen items, not Preferences items, so nothing in Preferences needs marking for them.

## Top 15 gaps for the user's set (External mixer DB2, 2 x X1 MK1, Traktor 3.11.1 habits)

1. Loading page defaults: "Loading only into stopped deck" is ON in Harvesta, off in the capture; "Reset all Deck controls when loading track" is off in Harvesta, on in the capture. Both change what a load does mid-set (HV-068 is the same area).
2. Mixer page limiter rows: Traktor has one row "Limiter/Boost Type [type] [x] Enabled" in both mixing modes; Harvesta has two rows in a different order, "Maximizer" for "Ozone", and the default type is Transparent (capture shows Ozone).
3. Output Routing, Internal mode: Output Monitor has our own mode drop-down and a separate Mono row instead of Traktor's L/R pair plus Mono, and an extra Apply button. External mode (the DB2) matches by name; Output FX Return does nothing.
4. Audio Setup: the Driver drop-down and Channels row are not in Traktor, and the device list does not carry the driver in the name as Traktor's does. Buffer and Settings behave like Traktor's on the DB2.
5. Input Routing: Input Deck A-D and FX Send are greyed dead boxes; Input Aux is one device list instead of two L/R pairs.
6. Track Decks > Advanced Tabs: one row, default Cue for all four; the capture shows A Move, B Cue, C Cue, D Move in a 2x2 grid. The X1 hotcue and loop habits touch this page.
7. Transport: sliders became number boxes (Auto-Detect Size, Bars per Phrase) and ranges differ; extra "Phase Sync on Loop Exit"; tempo range list unverified.
8. Decks Layout: Deck Flavor is one drop-down for four decks, Platter / Scope is a text line, Overview Stripe visibility drop-downs are greyed, and no eye icons mark layout-specific settings.
9. Effects: Pattern Player and Send do not exist (greyed), the capture's FX1 default is Pattern Player, and the buttons are "Up / Down", not "Move Up / Move Down". Send matters if the DB2 is ever used with an FX loop.
10. Global Settings: Deck Focus is three radios, not a drop-down; Fullscreen Resolution is a dead button; the Usage Data section is a sentence; extra Power and Updates sections (asked).
11. Browser Details: Key Reference is a check box, not "Master Deck / Deck Focus"; default font size 15 against the capture's 14; Beatport Search item missing.
12. File Management: "Save created Loops and Samples automatically" is greyed with a wrong reason (Harvesta has a Loop Recorder); File structure mode is a drop-down with a new label; Remix Sets Dir and Tag writing mode missing (Tag writing mode is deliberate, HV-050).
13. Analyze Options: BPM Range lost "Automatic" and got presets (no HV row found); "Written to File Tags" and Stem Separation missing; extra Analyze button; "Displayed in Harvesta" label.
14. Mixer page names and layout: EQ "4-Band", filter "Mellow", "Enable Mixer FX", headroom text "-3dB"; Mixer Layout default all three ticked against one in the capture; extra Crossfader Side row; no eye icons.
15. Five pages are placeholders (External Sync, Timecode Setup, Remix Decks, Streaming, Broadcasting) and there is no CDJ-3000 page. External Sync (Link, MIDI clock) is the only one a DJ set could touch.
