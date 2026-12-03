# rc.39 check on the Yoga (about 55 minutes)

Reply with the number and a word each ("1 ok, 2 too dark..."). Anything you skip stays open.

**Before you start**
- Open Harvesta on the Yoga. Help > About should say **0.5.0-rc.39**.
- DB2 and both X1s plugged straight into the Yoga (not the monitor hub or dock).
- Pause Windows Update (Settings > Windows Update > Pause updates).
- **Once, first:** most tracks are new on the Yoga and not analysed yet. In the browser, select the Track Collection, select all, right-click > Analyze > OK, and let it run (it can take a while; you can do section H meanwhile, or leave it running overnight).
- For the side-by-side checks, the mini PC with Traktor 4 next to the Yoga.

## A. Waveform and deck (10 min)

| # | Check | Good looks like |
|---|---|---|
| 1 | Colour depth, next to Traktor 4 | More shades per column (bass in the core, treble at the edges); closer to Traktor's depth, same shape. |
| 2 | Zoom buttons | Grey column inside the waveform's right edge: + top, = middle, − bottom. |
| 3 | Overview stripe | Cue flags and grid markers on every page. Preferences > Decks Layout > Overview Stripe offers Always / Minimized / Hidden. |
| 4 | Track-end warning | Slow flash (about once every 1.7 s), only the played part turns red, no border. |

## B. Loading and stems (8 min)

| # | Check | Good looks like |
|---|---|---|
| 5 | Load as Stem | A song you made stems for loads as a Stem Deck by itself; Shift + drag loads the plain track. |
| 6 | Stem Deck menu | Deck letter menu offers Stem Deck; a song with no stems offers Generate Stems (only while no deck plays). No freeze. |
| 7 | Stems speed | Generate Stems on a 3-minute song takes about 2 minutes or less on the Yoga. |

## C. Drag and drop from Explorer (5 min)

Use a song from Downloads or elsewhere, not one already in the collection.

| # | Check | Good looks like |
|---|---|---|
| 8 | Drop on the track list | Copied into Music\Harvesta Inbox and added; the original stays where it was. |
| 9 | Drop on a deck | It loads there straight away. |
| 10 | Drop on a playlist | It's added to that playlist. |
| 11 | Drop the same song again | Harvesta asks: use the one in the collection, or add this one too. |

## D. Auto-gain (5 min)

| # | Check | Good looks like |
|---|---|---|
| 12 | Gain like Traktor | Load the same analysed track in Harvesta and in Traktor: the deck gain (auto-gain) is about the same (within about half a dB). Quiet tracks get lifted more than before. |

## E. Recorder, Preferences, pre-gig (6 min)

| # | Check | Good looks like |
|---|---|---|
| 13 | Recorder | Recording starts; if it can't, a window says why with "Choose a folder...". |
| 14 | Preferences | No "Harvesta" page; its settings sit on Traktor's pages. Audio Setup has a "This Rig" section with Set Up This Rig. |
| 15 | Pre-gig check | "Tracks analysed" passes after the analysis run; a separate note lists files that are missing or have no audio; a "DJ power mode" line shows what's set. |

## F. Any rig (8 min)

| # | Check | Good looks like |
|---|---|---|
| 16 | Set Up This Rig | Audio Setup > This Rig > Set Up This Rig...: the guide lists the DB2 and both X1s, suggests the DB2 with External mixing. Skip through, save the rig as "Yoga". |
| 17 | Unplug the DB2 for a moment | The banner tells you to plug it straight into the laptop, not through a monitor hub or dock; sound comes back when it's plugged in again. |

## G. DJ power mode (5 min)

| # | Check | Good looks like |
|---|---|---|
| 18 | Power page | Preferences > Global Settings > Power shows your ticks (Mild and Aggressive items). |
| 19 | While Harvesta runs | Screen doesn't dim or sleep; closing the lid doesn't sleep the laptop; no Windows pop-ups. |
| 20 | Unplug the charger | An orange "on battery" banner. Plug it back in. |
| 21 | Close other apps | With only Notepad open besides Harvesta: the list shows Notepad; press Confirm; Notepad closes (asks to save if you typed in it). |
| 22 | After closing Harvesta | Lid, sleep and notifications behave as before. |

Note: "Performance + USB" now works on the Yoga too: USB power-saving off and full performance while Harvesta runs, all put back on close.

## H. Windows restart (3 min)

| # | Check | Good looks like |
|---|---|---|
| 23 | Restart with Harvesta open (also try it minimized) | Windows restarts without waiting on Harvesta; next start shows no "closed unexpectedly" and no crash report; DJ power mode settings are back to normal. |

## I. New in rc.38 and rc.39 (10 min)

| # | Check | Good looks like |
|---|---|---|
| 24 | SYNC on the master deck | Two decks playing, one MASTER, one SYNC. Press SYNC on the master deck: the Master Clock (top) becomes master at the same BPM, the deck shows SYNC, no jump in tempo or beat. Pressing SYNC again turns sync off. |
| 25 | NI stem file | Drag C:\HvTest\stems-samples\AA_ArtificialIntelligence onto a deck: a Stem Deck with Drums / Bass / Synths / Atmo, names and colours from the file. Shift + drag loads it as a plain track. |
| 26 | Stem level | The Stem Deck sounds about as loud as the same file loaded as a plain track (rc.39 is within about 2 dB; a later build closes the rest). |
| 27 | Per-stem FX send | With an FX unit on that deck: the stems are all sent by default; lighting a stem's FX button lets its knob set how much that stem is sent. |
| 28 | Pattern Player | Preferences > Effects > FX Panel Mode (or the FX unit's number menu) > Pattern Player, on a deck with a track loaded. PLAY: the 808 kit plays in time; clicking steps changes the pattern; Pitch, Decay and DUCK work. Is the panel clear to use? |

## After

- Reqs logs your answers; Dev fixes anything flagged.
- A later build brings the effects and Ozone re-measured against Traktor, and the last 1–2 dB of the stem level.
- When a build passes, it gets the v0.5 tag. Published only with your OK.
