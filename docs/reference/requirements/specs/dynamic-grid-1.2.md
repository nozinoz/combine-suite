# Dynamic grid: a beat grid that follows the song (planned for 1.2)

The user, 16 Nov 2026, verbatim: "Can you do a deep dive into Rekordbox and this dynamic analysis mode and the grid that follows the song? Can you look at that feature in detail and plan it for version 1.2 as an element to introduce?"

It started with Comin' 2 Get You in the rc.60 sitting. Its tempo really drifts, by about 5 ms a minute, so a grid with one tempo is on the beat in one part of the song and off in another. It does the same in Traktor.

## 1. What the others do

| App | Automatic | By hand | Notes |
|---|---|---|---|
| **rekordbox** | **Yes.** Preferences > Analysis has a BPM mode, Normal or **Dynamic**. Dynamic places a new beat wherever the tempo changes. | "Adjust from current position" with a new BPM. It changes everything after the playhead, and earlier sections stay. | The analysis mode applies when a track is analysed, so changing it means re-analysing. Dynamic shows a BPM range. On steady electronic music it reports small wobbles that aren't real (127.6 to 128.4 on a 128 track). Users choose Normal for music made in a DAW, and Dynamic for live drums, disco, funk, soul and rock from before 1985. It is stored per beat: each beat in the PQTZ tag has a beat-in-bar number, a tempo ×100 and a time in ms. The XML export repeats TEMPO elements. |
| **Traktor Pro 4** | No. The analysis always puts down one marker with one tempo (manual, Beatgrid). | **Yes.** Each Grid Marker sets the tempo until the next, so several tempos are possible in one track. | Harvesta already copies this model (`app/src/grid.rs`). |
| **Serato** | Not found. | Yes. With two or more tempo markers you can stretch one section without moving the rest. Up to 128 markers. | The best model for stretching one section on its own. |
| **Mixxx** | Partly. "Assume constant tempo" off keeps the analyser's raw beats. | Limited. | Its bug tracker has several sync and quantize bugs on grids that aren't constant. This is a warning, not a model. |
| **VirtualDJ** | Weak; users ask for better. | A BPM editor. | One user found rekordbox's dynamic grids more accurate. |

Not yet known (research gaps, section 8): the rekordbox version that added Dynamic, how its Sync behaves when the master or slave has a dynamic grid, and which CDJs play dynamic grids correctly.

## 2. What Harvesta has today

- **The grid model is already right for this.** `Grid` in `app/src/grid.rs` is a list of markers, and each marker holds the tempo up to the next one. Every zone between markers holds a whole number of beats, so the beat count never skips. Beat position, beat-to-frame, phase and nearest beat already work zone by zone.
- **Traktor collections with several markers import as they are** (`grid_markers` in `library.rs`).
- **What's missing:**
  - an analysis that finds the drift and places the markers;
  - a tempo display that copes with a changing tempo;
  - Sync, the Master Clock, beat jump and loops checked against a tempo that changes inside the track;
  - editing tools for many markers;
  - a test set.
- **HV-102** has the first part: the constant-regions check that detects drift. Its drift flags moved to 1.x.

## 3. What we build

**Our choice: markers, not one entry per beat.** The analysis places markers on bar lines, with each zone's tempo fitted to the beats inside it. This keeps the grid model, the whole-beats rule and Traktor round-trips (NML) as they are. For export, it converts losslessly to rekordbox's per-beat form, because every beat time can be computed. Per-beat storage would make editing and Traktor export harder, for no gain we can hear: a zone of one bar is already finer than any drift we've measured.

### 3.1 Analysis
1. **The mode** goes under Preferences > Analyze Options, in Traktor's style: **Constant** (today's behaviour, the default) or **Follow tempo** (dynamic). Each track can override it from the track menu: Analyze > Constant tempo, or Analyze > Follow tempo.
2. **Auto suggest.** With Constant on, the HV-102 drift check still runs. A track that drifts by more than a threshold gets a "~" tempo flag in the browser and the offer "This track's tempo drifts. Re-analyse to follow it?". Nothing changes without the user's yes.
3. **Follow tempo:**
   1. track every beat (our beat tracker, which already places 91 % of beats within 5 ms of Traktor's);
   2. split the track into regions where the tempo is steady;
   3. place a marker at the start of each region, and every bar inside a region that drifts;
   4. fit each zone to a whole number of beats;
   5. merge neighbouring zones whose tempos differ by less than a tolerance.
4. **The quality gate (lesson 4).** If the fitted zones never differ from one tempo by more than the tolerance (start at ±0.15 BPM), the track keeps a single marker. This avoids rekordbox's fake wobble on steady electronic music.
5. **The BPM range** stays an analysis input (Traktor's Automatic, or a fixed range), because half and double tempo is the most common complaint.

### 3.2 Display
- **The browser BPM column** shows one summary tempo: the median of the zones, weighted by length, with a "~" when the grid follows the tempo. It doesn't show a range.
- **The deck header** shows the current tempo at the playhead, as Traktor already does for zones.
- **The waveform** marks each marker as Traktor does. An option shows a thin tempo curve under the overview.

### 3.3 Playing (the hard part, lesson 9)
Every beat-based feature works in local beats: the grid's beat position, never an average BPM.
- **A drifting deck is never the tempo master (decided by the user, 16 Nov: "Drifting track follows the master. The master does not follow the drifting track.").** A deck whose grid follows the tempo is never chosen as master automatically. If the user makes it master by hand, master passes to the Master Clock at once, as HV-089 does for SYNC on the master deck.
  - **If it is the only deck playing,** the Master Clock holds the mix's tempo: the last master's tempo, or the track's own summary tempo if nothing has played yet. The drifting deck follows the clock, so it plays steady. A mix at 125 stays at 125 when a drifting 125 track comes in.
  - **With SYNC off,** the drifting deck plays as recorded, tempo moving and all, and its grid still follows it for loops, cues and beat jumps.
- **Sync, with the dynamic deck as slave:** the deck's pitch is set so that its current zone tempo × pitch equals the master tempo. The pitch changes at each zone boundary, smoothed over one beat. Key lock keeps the key, and phase sync keeps the beats together. On a steady master this makes a drifting track play at a steady tempo: the same goal as beat normalisation (V2-037), done live.
- **Master Clock as master:** the same as being a slave.
- **Quantize, hot cues, beat jump, loops:** each lands on the local beat. A loop of n beats keeps n beats even when it spans a marker. Its length in time changes, its length in beats doesn't. A beat jump moves n beats, never n × an average beat.
- **The Loop Recorder, Remix Decks and the Pattern Player** follow the Master Clock, so they need nothing new.
- **Gig safety:** the grid can't be changed while that deck plays, except by the user's own edit.

### 3.4 Editing (lessons 5 to 7)
- **Adjust from here:** set the tempo from the playhead onwards, with a clear warning that the rest of the track shifts. Locked markers stop it spreading (next point).
- **Lock a marker:** a locked marker never moves. An edit before it stretches only the zones up to it, which is Serato's two-marker stretch.
- **Tap tempo per zone,** and the GRID page's ×½, ×2 and ×⅔ applied to one zone.
- **Edited by hand is a flag on the grid.** Re-analysing never overwrites a hand-edited or locked grid unless the user asks for it.
- **Undo** for every grid edit, as V2-036 asks.

### 3.5 Import and export (lesson 10)
- **Traktor NML:** several markers, both ways. This already works for import; export needs a round-trip test.
- **rekordbox XML:** one TEMPO element per marker (Inizio, Bpm, Metro, Battito). Import reads them, and export writes them (Crate's job in v2; Export Playlist's rekordbox XML in 1.x).
- **Later (Crate, v2):** PQTZ per-beat export for CDJ USB sticks (V2-100).

## 4. Proof: the test set and the bar
- **A test set of 20 drifting tracks** from the user's library, read-only: Comin' 2 Get You, and the songs the HV-102 check flags (live drums, disco, funk, older house), plus 40 steady tracks as the control.
- **Bar, part 1:** on the drifting set, 90 % of beats within 10 ms of hand-checked beats, across the whole track.
- **Bar, part 2:** on the steady set, nothing changes. Every track keeps a single marker, and HV-012's 91 % within 5 ms of Traktor does not drop.
- **Sync test:** two drifting tracks synced for 5 minutes stay within 5 ms of each other. A drifting slave on a steady master likewise. Measured by the overnight run, not by the user.
- **The user's ear check:** Comin' 2 Get You and two more from the set, at the start and near the end. That is a new feature, not a re-test.

**The scan of 16 Nov** (reference/parity/drift-set/) covered the 216 grid-verify tracks: 2 sure drifters, 4 probables, 178 steady and 36 unsure. Comin' 2 Get You drifts by 161 ms over 8.6 minutes, about 19 ms a minute on average and up to 46 ms a minute early on. Deeper Thoughts drifts by about 5 ms a minute. The library is almost all house and deep house, so 20 drifters need new material (live drums, disco, funk, older records). Until then the test set is 6 drift-side tracks and 40 steady ones.

## 5. Stages and size
| Stage | Content | Size |
|---|---|---|
| 1.2a | Analysis (3.1), the summary BPM and "~" (3.2), the test set (4) | M |
| 1.2b | Playing (3.3): Master Clock, slave pitch per zone, quantize, jump and loops on local beats | L, the risky part |
| 1.2c | Editing (3.4) | M |
| 1.2d | Import and export round trips (3.5) | S |

1.2a can start in spare capacity once 1.0 is out. It lives on its own branch until 1.2.

## 6. Linked items
- **HV-102:** the drift check becomes stage 1.2a's input.
- **V2-036:** the grid overhaul (undo, drag markers).
- **V2-037:** beat normalisation, the other route (make the audio steady instead of bending the grid).
- **V2-100:** CDJ USB export (PQTZ).

## 7. Decisions (16 Nov)
1. **Default analysis mode:** Constant, with a "~" flag and a re-analyse offer on drifting tracks, plus a "Re-analyse all drifting tracks" button. Nothing changes without the user's yes. The user, verbatim: "I'm happy to take recommendations on that". Recommended because it never changes a steady track.
2. **Sync:** the drifting track always follows the master, and the master never follows a drifting track (section 3.3). The user, verbatim: "Drifting track follows the master. The master does not follow the drifting track. That's not a good idea."
3. **The second route: Crate remasters the song (V2-037).** The user, verbatim: "Crate can remaster the song, essentially adjusting the beat of the song and putting it in the right tempo and making sure that it's tempo locked and it stays tempo locked forever." It's made for good in Crate (v2). Under the music-files rule, Crate always writes a new, steady copy beside the original, and never changes, moves or replaces the original. The dynamic grid (1.2) is the live route, for tracks the user hasn't remastered.

## 8. Research still to do (before 1.2b)
- How rekordbox's Sync treats a dynamic master and a dynamic slave, and how beat jump works on a dynamic grid. Sources conflict. This needs a rekordbox research window on the laptop, under the competitor-app rules (test folder, writing off).
- How CDJs and XDJs play dynamic grids from a USB stick (needed only for V2-100).
- Ableton Live's warp markers as the reference for a tempo map.

Sources: the research report of 16 Nov (web only: rekordbox.com, Pioneer DJ forums, Deep Symmetry and pyrekordbox format notes, the Serato help, the Mixxx manual and bug tracker, the VirtualDJ forum), the Traktor Pro 4 manual (Beatgrid) and `app/src/grid.rs`.
