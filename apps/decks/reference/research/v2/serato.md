# Serato DJ Pro (3.x / 4.x) research for the Harvesta v2.0 idea list

Date: 2026-11-08. Purpose: curated ideas borrowed from Serato, each standalone, filtered against the user's setup (offline gigs, Allen & Heath Xone:DB2 external mixer, 2x Traktor Kontrol X1 MK1, Windows laptop, no new hardware) and the HARD RULE (Harvesta never writes to music files or music folders).

> **Validation status (2026-11-13):** independently checked against Serato sources. Corrections are applied inline and marked **[CORRECTED 2026-11-13]**. The full claim-by-claim table is the last section, "Validation pass (2026-11-13)". Important baseline change: Serato DJ Pro 5.0 was released on 2026-10-20 (secondary sources) and the official downloads page now lists 5.1.0, so this report's "3.x / 4.x" baseline is one major version behind. See the new section 3.5.

## Method and confidence (read first)

- serato.com support articles (support.serato.com) returned HTTP 403 to automated fetch in this session. Facts below come from search-result summaries of those pages, the Serato 4.0.0 release notes page (fetched OK), a fetched Digital DJ Tips Flip tutorial, and DJ TechTools / Digital DJ Tips / Serato forum snippets.
- Each finding carries a confidence tag: **[verified]** = seen in a fetched or quoted source with a URL; **[recall]** = from general knowledge of Serato, not re-verified this session. Treat [recall] items as "check in the Serato manual before speccing".
- Reddit/forum sentiment was only thinly retrievable (a few forum/DJTT threads). Opinions are indicative, not statistical.
- Serato's "Pitch Play" and Serato's current Stems pricing/hardware requirements could not be confirmed from fetched pages. The 4.0.0 release notes page does not mention either.

## 1) Summary: strongest ideas (ranked)

| # | Idea | Beats Traktor 4? | Fit for user | Effort |
|---|------|------------------|--------------|--------|
| 1 | **Flip-style cue-sequence recorder** (record cue triggers + forward/reverse play on a track, replay as a "Flip", several per track, stored in Harvesta DB) | Yes: Traktor has no per-track performance edit recorder | Good (X1 MK1 has hotcue buttons; fully offline) | L |
| 2 | **Sidecar library: no writes to files** (Serato stores cues/grids/Flips inside file tags; Harvesta stores the same in its own DB keyed by content fingerprint + path) | Process win over both | Good (HARD RULE) | M |
| 3 | **Rich Smart Crates** with All/Any logic over many fields (Artist, BPM, Comment, Composer, DJ Playcount, Filename, Genre, Grouping, Key, Label, Rating, Remixer, Song, Year...) **[CORRECTED 2026-11-13: Serato's own article lists Added, Album, Artist, BPM, Comment, Composer, Filename, Genre, Grouping, Key, Label, Remixer, Song, Whitelabel, Year; Plays-based rules exist (Plays article); Rating and Rating Emoji as rule fields are unconfirmed]** | Traktor Smart Playlists exist but are weaker/less discoverable; Serato crates live in the library tree | Good | M |
| 4 | **Relocate Lost Files with scoped drag-folder + % progress + missing-file status column** | Traktor's Consistency Check is clunkier | Good (external drives at gigs) | M |
| 5 | **Prepare + History panels as first-class, dockable above or beside the track list**, History exportable and re-usable | Traktor has a Preparation list and History; Serato makes them dockable and history exportable | Good | S-M |
| 6 | **Practice mode** (full UI, two virtual decks, no hardware) **[CORRECTED 2026-11-13: Practice mode has no mixer panel and no headphone cue; the laptop-only mixer with EQ, channel filter, crossfader and split-cable cue is the separate paid "Serato Play" expansion, see 3.1 G]** | Traktor needs audio device/controller to feel "live" | Partial: mostly for testing/dev and for prepping at home | M |
| 7 | **Pitch Play / pad-based keyboard play of a cue** (play a cue chromatically) **[CORRECTED 2026-11-13: confirmed as semitone steps on pads for ONE selected cue; in Serato it needs Suite with the Pitch 'n Time DJ expansion plus hardware that supports the mode]** | Traktor 4 has no pitch-play mode on pads | Partial: X1 MK1 has only 4x4 buttons mapped in Traktor; feasible by mapping | M |
| 8 | **Sampler: 4 banks x 8 = 32 slots, per-slot modes** and **Instant Doubles** (clone playing track to other deck at same position) **[CORRECTED 2026-11-13: Instant Doubles is a Setup option, not a button: loading a track that is already playing on the other deck jumps to its position and copies keylock, sync and loop; it also works by dragging a playing track onto a sample slot. Slot modes are Trigger, Hold, On/Off]** | Traktor 4 has Remix/Sample decks but no "Instant Doubles" button | Good (cheap, useful for scratch/loop tricks) | S |
| 9 | **Slicer mode and Auto Loop / Loop Roll modes on pads** | Partly in Traktor (Freeze/slicer on some controllers) | Partial | M |
| 10 | **Crate sorting (custom/alphabetical/date), crate colours, favourite crates, "Show Track in Crates"** | Traktor lacks "show which crates contain this track" | Good | S |
| 11 | **Analyze on Import** with BPM-range locking and key from analysis (Set Key) | Traktor already has analysis; import trigger is the win | Good | S |
| 12 | **Smart Fades / Serato-style stability ethos**: small, boring, crash-proof core | Not a feature, a priority | Good | n/a |

## 2) Library-management view: management vs performance, and what to learn

Serato's design split is clear:

- **Management** happens in the library window (left: Files/crates tree; centre: track list; panels for Files, Prepare, History, plus Album Art view). In DJ Pro 4.0 Serato rebuilt this as the "new Serato DJ Library" with ratings column (custom emoji), crate sort modes (Alphabetical / Date Created / Custom), crate colours, favourite crates, crate info footer (track count, total time, size), right-click menus, "Show Track in Crates", crate search + improved "Search All", Analyze on Import, resizable album-art view, and panels that can sit above or beside the track list. [verified: https://serato.com/dj/pro/downloads/4.0.0/releasenotes]
- **Performance** happens in the deck area; the library is one pane. Prepare is a temporary holding area (queue tracks for the set; Serato's setting lets you keep tracks in it after they are played; it clears on exit). History logs every track played across sessions and can be exported or sent to Serato Playlists. [verified (search summary of support pages): https://support.serato.com/hc/en-us/articles/14359483189135-Navigating-and-Managing-your-Library , https://support.serato.com/hc/en-us/articles/203015464-Sorting-and-browsing-your-library]

What to learn for Harvesta (all fit the hard rule because it is all DB state):

1. **Make the library the sole home of prep data**, and make crates cheap and colourful. Crate colour and favourites let a DJ find "tonight's folder" in one glance; Traktor's folder tree is more rigid.
2. **"Show Track in Crates"** answers "where did I file this?" (duplicate-membership awareness). Easy once crate membership is a DB table.
3. **Missing files are a status, not a failure.** Serato marks moved files orange, offers a Location column showing the expected path (sorting by the first column groups missing files together), and the Relocate Lost Files button in the Files panel which scans the whole computer and all drives, or a folder you choose with "Relocate from folder"; 4.0 added a percentage and "improved" matching. **[CORRECTED 2026-11-13: the "dragged-on folder" and "status column" wording was not confirmed; the official article describes a "Relocate from folder" button and sorting by the first column. Percentage and improved matching are confirmed from the 4.0 notes.]** [verified: https://support.serato.com/hc/en-us/articles/14359604291599-Relocate-Lost-Files , https://support.serato.com/hc/en-us/articles/202310634-Using-the-Relocate-Lost-Files-feature]. For Harvesta, relocation must only update paths in the DB, never touch files.
4. **Crate/library views are separate from deck panels** so a long scan never blocks audio. Keep analysis on a worker thread.
5. **Complaints from Serato users** on library: no hierarchical smart crates (cannot nest smart crates or group them into containers to OR several BPM/key ranges) **[CORRECTED 2026-11-13: official 4.0 crate article says smart crates CAN be placed as subcrates; what is not documented is nested rule groups (AND of ORs). The differentiator is rule grouping, not crate nesting]**, a 2012 forum report of a ~20-rule limit (possibly outdated), and some users say Serato lacks library management depth versus rekordbox/Traktor tags. [source: search summary of forum threads https://serato.com/forum/discussion/1606690 , https://serato.com/forum/discussion/497765 ; confidence low-medium]. Harvesta can beat this by allowing nested rule groups.

## 3) Detailed findings by area

### 3.1 Library / music management

**A. Crates, subcrates, Smart Crates**
- What: Crates (manual) with subcrates; Smart Crates (rule-based, auto-updating).
- How: In the Smart Crate dialog you choose "All" or "Any" for match logic (All = every rule must be satisfied, Any = at least one), then add rows of field + condition + value. Fields listed by Serato's crate article: Artist, BPM, Comment, Composer, DJ Playcount, Filename, Genre, Grouping, Key, Label, Rating, Rating Emoji, Remixer, Song, Whitelabel, Year. Operators: BPM greater/less-than-or-equal style, Year is/before/after (older 2010 forum info, treat as possibly outdated); text fields have contains/does not contain/starts with/ends with/is [recall]. **[CORRECTED 2026-11-13: Serato's article lists fields Added, Album, Artist, BPM, Comment, Composer, Filename, Genre, Grouping, Key, Label, Remixer, Song, Whitelabel, Year and operators Contains, Is, Does not contain, Is not. "Starts with/ends with" and BPM greater/less are unconfirmed. Match All/Any is confirmed. A "Live Update" checkbox keeps the crate current; if off, a refresh button updates it. Smart crates can be subcrates. No limit on rules is documented.]** [https://support.serato.com/hc/en-us/articles/203021384-How-to-use-Smart-Crates , https://support.serato.com/hc/en-us/articles/360001447715-Library-Smart-Crates , https://wearecrossfader.co.uk/blog/five-library-management-tips-serato-dj/ ; field list from search summary, medium confidence]
- Why better than Traktor 4: Traktor has Smart Playlists, so this is not unique. Serato's edge is that Smart Crates sit in the same tree as crates and are first-class. Harvesta can go further: nested groups (AND of ORs), "Played in last N days" from history, "In crate X".
- Fit: good. Effort: M.

**B. Prepare window**
- What: A holding list for the set you are about to play. [verified summary: support articles above]
- How: drag tracks to Prepare (Ctrl+P also adds); option "Tracks remain in Prepare Panel" (Setup, Library + Display tab); everything is discarded on exit unless you drag the contents onto Make New Crate [confirmed 2026-11-13]; in 4.0 a Panel Layout button flips Files/Prepare/History between horizontal and vertical; clears on exit (Serato) -- Harvesta should instead persist prepared lists in the DB (named, reloadable) so a crash does not lose them.
- Traktor already has Preparation lists; the improvement is persistence + docking. Fit good; effort S.

**C. History panel + session export**
- What: Automatic log of every played track per session; Serato can send it to Serato Playlists (online) and export. [verified summary] **[CONFIRMED and detailed 2026-11-13: sessions have date, start/end and notes; each row has start, end, played time and deck; you can insert tracks played from vinyl/CD and mark played/unplayed; export formats are Serato Playlists, TXT, CSV and M3U (M3U holds paths only); a session can be dragged to make a crate; 5.0 adds a Reset Played Tracks button. Where session data is stored is not stated.]**
- How (Harvesta-friendly, offline): store sessions in DB with start/end times, played-at times, deck; export M3U/CSV/text tracklist. Make "played within the last N gigs" a smart-crate rule (Serato exposes "DJ Playcount" as a rule field).
- Traktor 4 also has History; the win is DJ Playcount as a rule and a clean exported tracklist (good for sets posted to Mixcloud, with timestamps). Fit good; effort S-M.

**D. Files panel / Album Art view**
- Files panel = a file-system browser for drives and folders; Serato 4.0 adds "eject external drives from the Files panel". [verified 4.0 notes]
- Album-art view is resizable. Fit good; effort S (Harvesta must READ art only, never write). A tick: reading embedded art from files is fine; caching into Harvesta's own cache is fine.

**E. Serato Library+ / offline handling**
- I could not find a real feature called "Library+" in the fetched sources; Serato has "Library + Display" settings (e.g. iTunes library option, keep played tracks in Prepare). Treat "Serato Library+" as a settings tab, not a feature. [search summary of Relocate Lost Files page]
- Serato is a fully offline app for local files (streaming is optional); Harvesta is offline by design, so no action.

**F. Duplicates**
- Serato has no strong built-in duplicate finder; users rely on third-party tools. [recall, medium] Harvesta can offer a read-only duplicate report (same fingerprint/duration/tags). Effort M. Fit good, and it is a differentiator vs Serato.

**G. Practice mode and Serato Play**
- Practice mode: mix two tracks in the full UI without hardware; controls driven by mouse or keyboard shortcuts. [verified summary: https://support.serato.com/hc/en-us/articles/360001274635-Practice-mode]
- "Serato Play" is listed as an expansion of Serato DJ Suite, no detail found. [https://serato.com/upgrade, from search summary] I could not confirm it is an "offline-player mode"; do not spec it from this research.
- **[CORRECTED 2026-11-13, Serato Play now documented]** Serato Play is a paid expansion (Suite) that lets you DJ on a laptop with no Serato hardware: 1 to 4 virtual decks, a mixer panel with 3-band EQ, a channel filter FX (changeable), crossfader with per-channel assignment, keyboard "Hotkeys" mode, and a cue-level control for a split headphone cable (stereo to 2x mono) for headphone pre-listen. It cannot be used with connected hardware. Practice mode is the free, hardware-free, two-deck version without those mixer features. Both play out of the computer's current default audio device. Practice-mode facts: mouse or keyboard control, an on-screen practice crossfader, volume faders and gain meters, pitch slider, bend/nudge; no headphone cue (secondary: Digital DJ Tips); the product page says set recording is not available in Practice mode. Plays are counted in Practice/Play mode when the software channel fader and crossfader are open.
- Practice mode fit: partial. Real value is for the Harvesta developer/tester and for laptop-only rehearsal. Effort M (virtual decks + keyboard map).

### 3.2 Track prep / analysis

**A. Hot cues, saved loops, cue colours/names**
- Serato: 8 cue points per track, coloured and named; saved loops (also 8) [confirmed 2026-11-13, Software Overview 4.0; 5.0 adds Cue Loops, a cue and a loop triggered by one pad]. Traktor 4 has 8 hotcues with colours/names and stored loops. Not a differentiator. Where Serato differs is storage: cues, loops, beatgrid, colours, and Flips are written to ID3/Vorbis/MP4 tags in the file (GEOB frames like "Serato Markers2", "Serato BeatGrid") and in a `_Serato_` folder database. [recall; commonly documented in the open-source community] **[CONFIRMED 2026-11-13: Serato's read-only-drive article says cue points, analysis data, ID3 tags and beatgrids are saved to the file, and kept only for the session on a read-only drive; on a read-only FILE on a writable drive they are kept in the library on this computer only. The Flip guide says Flip data is stored in the file's metadata. Frame names Serato Markers2, Serato BeatGrid, Serato Autotags, Serato Overview, Serato Analysis are community-documented (Holzhaus/serato-tags on GitHub), not official; whether Flips live in a frame is unconfirmed.]** **Harvesta must not do this.** Keep all of it in the DB, keyed by a content fingerprint (hash of decoded PCM or first N KB plus duration) plus path, so renaming/moving a file does not lose cues (Relocate then just updates the path). Optional: import Serato/Traktor data read-only from files.

**B. Beatgrid editor**
- Serato: "Edit Grid" mode (Edit Grid button in the deck area); tools: set beat 1 (anchor), adjust/slip grid, double/halve BPM, shift, clear grid, add multiple grid markers for tracks with tempo changes, and lock grid so accidental edits are impossible. [partly verified: "Edit Grid button" per https://support.serato.com/hc/en-us/articles/14173738028175-Software-Overview-Serato-DJ-Pro-4-0 ; details of tools = recall] **[CORRECTED 2026-11-13: the Edit Grid button only appears when Sync Mode is Simple Sync with Snap to Beatgrid, or Smart Sync. Confirmed tools: Slip, Adjust, Clear; in 5.0 also Set Grid Start, Set Beat, Set Bar. Multiple "Beat Warp Markers" (tempo changes) are confirmed only from 5.0 Lucid Beatgrids (Flexible or Fixed mode per track). Double/halve BPM and a grid lock are NOT confirmed; the analysis article only says files that are locked do not get a new beatgrid or key on re-analysis.]**
- Traktor 4 has Flexible Beatgrid and Grid Lock, so parity is roughly even. Harvesta: just reach Traktor parity. Do not copy.

**C. Key detection, BPM range**
- Serato analyses BPM and key on import (4.0 adds "Analyze on Import") and has a BPM range setting (e.g. 60-130 vs 80-160) to avoid half/double-time errors. Key display in Camelot/Open Key/musical notations. [verified for Analyze on Import; rest recall] **[CONFIRMED 2026-11-13: BPM Range is a global analysis setting with lower/upper limits (example in the article: choose 68-135 so a 140 BPM track is not read as 70); it is not per track. Auto BPM does not run on tracks that already carry BPM. "Set Key" is a checkbox; re-analysis overwrites manual key and grid edits. Key display options live in Setup, Library + Display.]** Traktor already analyses and has key notation options. Idea: a **per-track "BPM range lock"** stored in the DB so re-analysis never flips a dubstep track to 70 BPM. Effort S. Fit good.

**D. Stems**
- **[CORRECTED 2026-11-13]** Serato's support pages say prepared Stems are cached as `.serato-stems` files on disk (analysis runs when a Stems function is first used, optionally on song load, or in advance via a "Stems crate"); deleting a track from the Stems crate deletes those files. Where they are stored by default is not stated. So Serato Stems are "analyse once, then play", not purely real-time from the original file, and the cache is on disk (Harvesta must keep any such cache in its own folder). Stems tab controls show when Serato primary hardware is connected or Serato Play is in 2-deck mode. DJ Pro 5.0 adds Stem Slip (scratch or trigger cues on one stem). AVX CPU support is required for current Serato DJ Pro. Stems launched with DJ Pro 3.0 in December 2022 (secondary sources) and are included in Pro; Stems FX are in Pro but not in Lite.
- Serato Stems: real-time stem separation (vocals, melody, bass, drums) from 3.0 onward; Stem FX (vocal echo, instrumental echo, instrumental braker, drums echo) are Pro-only; can be put on slicer/sampler pads on supported controllers. Needs decent CPU; early beta advice was an M1/M2 Mac. [search summary: https://www.engadget.com/serato-dj-stems-audio-isolation-and-effects-200025497.html , https://serato.com/upgrade]
- Traktor 4 already has stems (Stem Decks, .stem.mp4 + on-the-fly?). Note: Traktor's stems rely on pre-made files or its own analysis; Serato's are computed in real time from ordinary files. Harvesta should avoid shipping heavy ML at v2.0. Fit: partial/no for now (no internet, CPU budget on one laptop). Effort XL.

**E. Track overview and Beat Matching Display**
- Serato shows a zoomable waveform with beatgrid, plus a stacked/horizontal two-deck waveform and a "sync-lock" tempo display for beat matching. [recall] Traktor has its own waveform/phase meter. Skip.

### 3.3 Performance features

**A. Serato Flip (the standout)**
- What it is: A paid expansion that records a performance of cue-point triggers (and forward/reverse playback) on one track and stores it as a replayable "Flip", so you can make live edits (short edit, extended intro, clean radio edit with Censor, re-arranged breakdowns) without rendering audio. [verified: https://www.digitaldjtips.com/how-to-make-dj-short-edits-dj-intro-edits-with-serato-flip/ , https://djtechtools.com/2014/08/03/serato-flip/ , https://serato.com/latest/blog/17521/pro-tips-on-flips]
- Exact behaviour:
  1. Open the Flip panel. Optionally set Quantize in DJ Preferences (1/2 beat or 1 beat suggested); with Quantize on, cue triggers snap to the beatgrid for tight edits, turn it off for finger-drumming.
  2. Press Record to arm the deck. Recording actually starts when you press play or trigger the first cue point.
  3. Perform: trigger cue points from keyboard/controller/mixer; play forward or in reverse is also captured.
  4. Press Stop; the performance is saved as a Flip. The edit data is stored with the track's metadata in Serato's library (and, per Serato, in the file's tags), not as audio. Deleting a cue point afterwards does not break the Flip. [verified]
  5. Playback: Flips are listed in the Flip tab of the deck; double-click to rename (same as cue names). A Flip plays like an alternate version of the track. By default the recorded sequence plays as a loop; a loop on/off button next to Save turns looping off so it plays through like a normal song and ends.
  6. Up to six Flips per track. [CONFIRMED 2026-11-13: official Flip page says "up to six"; the User Guide says only one Flip can be ON per track at a time, Save goes to the next free slot, deleted Flips cannot be recovered, Flip data lives in the file's metadata so it only works with that exact file.]
  6a. **[ADDED 2026-11-13, from the Flip User Guide]** Panel controls: Record, Start, On, Loop, Save, Loop Snap. Record flashes red when armed, turns solid when the first cue or Censor is used on any deck, the active deck gets a red border, and the backslash key arms/stops recording. Loop Snap uses the track BPM to set a quantised end so looping stays in time. Triggering a cue inside a running Flip resets the automation to that cue's first occurrence. Flip is a Suite expansion (not in Pro alone); you can record Flips in Practice mode. In 5.1.0 the Flip on/off state now persists after reloading a track.
  7. Sharing: Flips only play inside Serato. To share, set pitch to zero and use Serato's REC to record the Flip into AIFF/WAV and convert if needed. [verified]
- Typical uses: remove a verse (Cue1 -> jump to Cue3), loop an intro 8 or 16 bars before the vocal, DJ-Premier-style live re-sequencing. [verified]
- Why it beats Traktor 4: Traktor has no per-track edit/sequence recorder; the Loop Recorder and Remix Decks do different jobs (capture audio, trigger samples).
- Harvesta design: store a Flip as an ordered list of events {time_in_track_beats, action: jump-to-cue / play-fwd / play-rev / loop-on, quantized} in the DB; play it by driving the deck's transport (a "sequence player" over hotcues). No file writes. Because the HARD RULE blocks tag writing, export is optional as a separate rendered WAV into a Harvesta-owned folder.
- Fit: good (works with X1 MK1 hotcue buttons, offline). Effort: L (record engine + quantized scheduler + UI + undo).

**B. Pitch Play**
- **[CORRECTED 2026-11-13, now verified from https://support.serato.com/hc/en-us/articles/115003094007-Using-Pitch-Play]** Pitch Play triggers ONE selected cue point at semitone steps across the performance pads. Pad 0 is the original pitch; on an 8-pad 2x4 layout the ranges are Middle (-4..-1 top, 0..+3 bottom, default), Upper (+4..+7 / 0..+3) and Lower (-3..0 / -7..-4). Hold Shift plus pads 1-8 to choose the cue (cue 1 by default; an empty pad creates a cue; cues cannot be deleted in this mode). A new track resets to the Middle range. Requirements: Serato DJ Suite with the Pitch 'n Time DJ expansion enabled, and hardware that supports Pitch Play mode (some hardware has only the Middle range). Earlier text (below): From general knowledge: pad mode that maps the pads to semitone steps of a cue point so you can play the cue melodically. Needs key-lock time-stretch quality. Fit partial (X1 MK1 has 4x4 pads). Effort M.

**C. Pitch 'n Time**
- The paid time-stretch/pitch engine (also used in the separate Serato Sample plug-in) for key-lock and key shift at high quality. [search summary: https://www.pluginboutique.com/products/4113-Serato-Sample ; Pitch 'n Time listed as DJ Suite expansion on https://serato.com/upgrade]. Traktor has Key Lock with its own algorithm and key shift. For Harvesta: use a good open stretcher (Rubber Band-class); quality > quantity of features. Effort L. Fit good: key-lock quality is real on a long gig.

**D. Sampler**
- Pro: up to 32 samples across 4 banks; trigger stings, loops, acapellas, whole tracks; per-slot playback modes (one-shot, hold, toggle/loop) [CORRECTED 2026-11-13: official names are Trigger (plays to end, a press restarts, stop with Alt-click), Hold (plays while held) and On/Off (press again to stop and reset); 4 banks x 8 slots confirmed by Serato's Sampler guide and a Roland manual; Serato DJ Lite has fewer slots]; "Instant Doubles" clones the playing deck's track and position onto the other deck for tricks. [banks/slots: search summary of https://serato.com/upgrade ; Instant Doubles named in the Pro manual index, mechanism recall].
- Traktor 4 has Sample Decks (4 decks of 16 slots each); the Serato approach is simpler. Instant Doubles as a "Duplicate Deck" button is the cheap win. Effort S. Fit good.

**E. Slicer, Roll, Auto Loop modes**
- Slicer chops the playing track into beat fragments mapped to pads; features depend on controller. Loop Roll gives momentary loops that release back to the "slip" position (Slip mode keeps the track timeline running underneath). 4.0 adds Slip Release (a release time for Slip). [verified: 4.0 notes; slicer: search summary]
- Traktor 4 has Freeze/slicer on some controllers, loop move, and Flux mode (equivalent to Slip). X1 MK1 has little pad real estate in default Traktor mapping, so this is only partially useful. Effort M.

**F. Sync, Key Sync/Shift**
- Serato offers Simple Sync (tempo only; for tracks without grids) and Smart Sync (grid-aware, keeps phase) plus relative pitch control. [verified summary of Pro manual contents]. Key Sync/key shift as a deck feature exists via Pitch 'n Time [recall]. Traktor has Sync + Key Lock + Master Key sync. No clear win.

**G. Smart Fades / Serato Fades**
- I could not verify a distinct "Smart Fades" feature in the sources; treat as unverified. Effort unknown. **[2026-11-13: searched again; no Serato feature by this name exists. Closest: "Serato Fade FX" (crossfader-linked stem blends, announced with two Numark controllers; secondary source). Treat summary row 12 "Smart Fades" as a mis-name; the row is a priority statement, not a feature.]**

### 3.4a Hardware, plugins and licensing (added 2026-11-13)

- **Does Pro need Serato hardware?** No for a limited mode, yes for full performance. Serato's product page: Practice mode is a free, basic version of Pro that runs on a laptop without DJ hardware; Pro works with 150+ listed controllers, turntables and mixers; hardware that "unlocks" Pro needs no extra licence; other devices (paid-upgrade mixers, Lite controllers) need a Pro licence or subscription; DVS and Club-Kit mixers need Suite. Without hardware, the Offline Player (one deck) and Practice mode (two decks) play through the computer's current default audio device.
- **Arbitrary sound cards:** Serato does not publish a statement that an unlisted sound card or controller runs the full Pro mixer. Pro plays through the default audio device in no-hardware modes. For a full mixer on a laptop with nothing attached, the Serato Play expansion is the official route. Whether a generic MIDI controller or an external mixer such as the user's can drive Pro outside those modes is not documented in anything fetched; Pro has a MIDI Assign mode in its toolbar.
- **Third-party plugins in Serato DJ Pro:** no evidence it hosts them. Serato's plugin pages (VST2, VST3, AU, 64-bit) describe Serato Studio, not DJ Pro. DJ Pro has 50+ built-in FX, plus the Hex FX and Serato Sample plugins which run inside other DAWs. One 2026 forum reply says DJ Pro does not load third-party VST effects. No official DJ Pro support article states this directly.
- **Licensing (official buy page, USD):** DJ Pro 11.99/month or 299 to buy. DJ Suite 14.99/month or 499. Suite adds all expansions (Pitch 'n Time DJ, DVS, Video, Flip, Play, advanced FX), Club Kit, Serato DJ for iOS and Serato Studio.

### 3.4 Workflows and strategies

- How Serato DJs prep (from tutorials): crate per gig/genre/energy; set cues and colours in the library at home; analyse on import; keep Prepare for tonight's list; use History to review. [https://wearecrossfader.co.uk/blog/five-library-management-tips-serato-dj/ , https://serato.com/latest/blog/20219/library-organization-w-jordan]
- Why Serato DJs say it is better: DJ TechTools describes Serato as having "a well-earned reputation of stability, having consistently prioritized performance over features"; forum comments say it is plug-and-play and that browsing is nicer than Traktor. [https://djtechtools.com/amp/tag/traktor-scratch/ , https://forum.djtechtools.com/showthread.php?p=755291 ; quotes from search summary]
- Counter-opinions: Traktor is seen as more customisable and flexible, and Serato "less setup options". [same sources]

### 3.5 What changed in Serato DJ Pro 5.0 / 5.1 (added 2026-11-13)

Official release notes (https://serato.com/dj/pro/downloads/5.0.0/releasenotes , https://serato.com/dj/pro/downloads/5.1.0/releasenotes) list: Lucid Beatgrids (new analysis engine that follows tempo changes, Flexible or Fixed per track, Set Grid Start / Set Beat / Set Bar), Cue Loops, Open Streaming (several providers at once), iOS Transfer, Protect Library (new library protection feature, details not fetched), M3U import, History "Reset Played Tracks", Stem Slip, custom crate columns, and the end of install support on macOS 11 and earlier. 5.1.0 adds the DJM-A7 mixer and macOS 27 support, and fixes Flip state persistence. Release date 2026-10-20 is from secondary sources (MusicRadar, DJ Mag); the official pages show no dates. For Harvesta: automatic tempo-following beatgrids are now a Serato selling point, so the "beatgrid: parity only" advice in 3.2 B should be re-checked against Traktor's flexible grid. "Protect Library" should be read before the "Sidecar library" idea is specced.

## 4) Weaknesses of Serato to avoid in Harvesta

1. **Writes to file tags and the library database in the music folder**: edits modify the music files; errors, drive swaps, or read-only drives cause lost cues; cloud sync of music folders triggers re-uploads. Harvesta: DB-only with content fingerprint. Provide a one-way, read-only importer instead.
2. **Flips and cues are Serato-only**: no open export. Harvesta: export sequences as JSON and optionally render WAV.
3. **No nested smart crates / limited rule logic**. Allow nested All/Any.
4. **Paid expansions fragment the product** (Flip, Pitch 'n Time, Stems FX in Pro, etc.). Harvesta: everything in. **[CORRECTED 2026-11-13: Stems and Stems FX are included in Pro. The Suite-only expansions are Flip, Pitch 'n Time DJ (key shift/sync, Pitch Play), DVS, Video and Play.]**
5. **Online ties creeping in** (Spotify/streaming in 4.0, Serato Playlists). Keep Harvesta strictly offline-first; no login at start.
6. **Weak duplicate management and analysis control**; add read-only duplicate report and per-track BPM-range lock.
7. **Prepare cleared on exit**: persist.
8. **Heavy CPU Stems**: do not enable by default; on one Windows laptop with a big library, analysis must never starve the audio thread.

## 5) Sources

- Serato DJ Pro 4.0.0 release notes: https://serato.com/dj/pro/downloads/4.0.0/releasenotes
- Digital DJ Tips, Serato Flip short edits: https://www.digitaldjtips.com/how-to-make-dj-short-edits-dj-intro-edits-with-serato-flip/
- DJ TechTools Serato Flip: https://djtechtools.com/2014/08/03/serato-flip/ , https://djtechtools.com/2015/02/24/make-your-own-edits-with-serato-flip , https://djtechtools.com/2015/04/21/7-ways-to-use-serato-flip
- Serato blog Flip tips: https://serato.com/latest/blog/17521/pro-tips-on-flips , https://serato.com/latest/blog/17597/pro-tips-on-flips-2
- Serato Smart Crates: https://support.serato.com/hc/en-us/articles/203021384-How-to-use-Smart-Crates , https://support.serato.com/hc/en-us/articles/360001447715-Library-Smart-Crates
- Library / Files panel / Relocate: https://support.serato.com/hc/en-us/articles/14359483189135-Navigating-and-Managing-your-Library , https://support.serato.com/hc/en-us/articles/360001447735-Library-Files-Panel , https://support.serato.com/hc/en-us/articles/14359604291599-Relocate-Lost-Files , https://support.serato.com/hc/en-us/articles/202310634-Using-the-Relocate-Lost-Files-feature
- Software overview: https://support.serato.com/hc/en-us/articles/14173738028175-Software-Overview-Serato-DJ-Pro-4-0 , https://support.serato.com/hc/en-us/articles/224859147-Software-Overview-DJ-Pro-3-0
- Practice mode: https://support.serato.com/hc/en-us/articles/360001274635-Practice-mode
- Stems/Engadget: https://www.engadget.com/serato-dj-stems-audio-isolation-and-effects-200025497.html
- Serato upgrade page (expansions list): https://serato.com/upgrade
- Library tips: https://wearecrossfader.co.uk/blog/five-library-management-tips-serato-dj/ , https://serato.com/latest/blog/20219/library-organization-w-jordan
- Community: https://serato.com/forum/discussion/1606690 , https://serato.com/forum/discussion/497765 , https://forum.djtechtools.com/showthread.php?p=755291 , https://djtechtools.com/amp/tag/traktor-scratch/
- Serato Sample (Pitch 'n Time context): https://www.pluginboutique.com/products/4113-Serato-Sample

Note: support.serato.com pages returned 403 on direct fetch; statements sourced to them rest on search-result summaries. Items marked [recall] should be re-checked before being specced. (2026-11-13: most of these pages were later read through Serato's public Help Center JSON endpoint; see the validation section.)

## Validation pass (2026-11-13)

Method: independent check against Serato's own pages. support.serato.com article pages return 403 to a normal fetch, but the same articles were readable through the Help Center's public JSON endpoint (support.serato.com/api/v2/help_center/en-us/articles/{id}.json), so most items below rest on Serato's own wording. Secondary sources are labelled "secondary". Nothing was read from this computer. Facts are paraphrased, not copied.

Verdict key: confirmed, corrected (statement changed or completed), wrong (statement is false), still unverified (could not be settled after a real attempt).

| # | Claim (original wording, shortened) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | Report baseline is "Serato DJ Pro (3.x / 4.x)" | corrected | https://serato.com/dj/pro/downloads | Official page lists 5.1.0 as current. 5.0 launched 2026-10-20 (secondary: https://www.musicradar.com/music-tech/dj-software/seratos-latest-update-introduces-open-streaming-and-lucid-beatgrids-that-can-adapt-to-bpm-changes ). See 3.5. |
| 2 | 4.0 library: ratings column with emoji, crate sort modes, colours, favourites, info footer, Show Track in Crates, Search All, Analyze on Import, resizable art, panels above or beside | confirmed | https://serato.com/dj/pro/downloads/4.0.0/releasenotes | Sort modes are Custom, Alphabetical, Date. https://support.serato.com/hc/en-us/articles/227561407 |
| 3 | Show Track in Crates | confirmed | https://support.serato.com/hc/en-us/articles/227561407 | One track at a time only; the crate panel filters to crates holding it; no crate edits in that view. |
| 4 | Files panel can eject external drives; Slip Release; Spotify streaming in 4.0 | confirmed | https://serato.com/dj/pro/downloads/4.0.0/releasenotes | |
| 5 | Prepare: holding list, keep-played option, clears on exit | confirmed | https://support.serato.com/hc/en-us/articles/227561367 | Option "Tracks remain in Prepare Panel" is in Setup, Library + Display. Contents can be saved by dragging onto Make New Crate. |
| 6 | History logs played tracks, exportable, sends to Serato Playlists | confirmed | https://support.serato.com/hc/en-us/articles/223455687 | Exports: Serato Playlists, TXT, CSV, M3U (paths only). Sessions can be edited by hand. |
| 7 | Relocate: orange missing files, Location column, status column, scans all drives "or only a dragged-on folder", 4.0 percentage | corrected | https://support.serato.com/hc/en-us/articles/14359604291599 | Orange and whole-computer scan confirmed; folder search is a "Relocate from folder" button; drag and a status column not confirmed; percentage confirmed from 4.0 notes. |
| 8 | Smart Crate All/Any logic | confirmed | https://support.serato.com/hc/en-us/articles/203021384 | Plus a Live Update checkbox (https://support.serato.com/hc/en-us/articles/360001447715). |
| 9 | Smart Crate fields include DJ Playcount, Rating, Rating Emoji | corrected | https://support.serato.com/hc/en-us/articles/203021384 | Listed fields: Added, Album, Artist, BPM, Comment, Composer, Filename, Genre, Grouping, Key, Label, Remixer, Song, Whitelabel, Year. A Plays-based rule exists (https://support.serato.com/hc/en-us/articles/360001031675). Rating rule fields unconfirmed. |
| 10 | Operators include starts with / ends with; BPM greater/less | still unverified | https://support.serato.com/hc/en-us/articles/203021384 | Article names only Contains, Is, Does not contain, Is not. Settle by opening the Smart Crate dialog in the app. |
| 11 | "Cannot nest smart crates" | wrong | https://support.serato.com/hc/en-us/articles/227561407 | Smart crates can be subcrates. Nested rule groups are not documented, so Harvesta's edge is rule grouping only. |
| 12 | Forum report of a ~20-rule limit | still unverified | https://support.serato.com/hc/en-us/articles/203021384 | Official article states no limit. Settle by testing in the app. |
| 13 | "Serato Library+" is a settings tab, not a feature | confirmed | https://support.serato.com/hc/en-us/articles/227561367 | The real name is the "Library + Display" Setup tab. |
| 14 | No strong built-in duplicate finder | still unverified | none found | No Serato article on duplicates found. Settle by reading the full manual index. |
| 15 | Practice mode: two virtual decks, no hardware, mouse or keyboard | confirmed | https://support.serato.com/hc/en-us/articles/360001274635 | Free, no licence, plays through the default audio device (https://support.serato.com/hc/en-us/articles/235211327 ). Set recording is not available in it (https://serato.com/dj-pro). |
| 16 | Practice mode has no headphone cue | confirmed | https://www.digitaldjtips.com/serato-dj-pro-serato-dj-lite-launched/ | Secondary source. Not stated in the official article. |
| 17 | "Serato Play": no detail, not an offline player mode | corrected | https://support.serato.com/hc/en-us/articles/360000654836 | Paid Suite expansion: 1 to 4 virtual decks, mixer panel (3-band EQ, channel filter, crossfader), hotkeys, split-cable headphone cue. Not usable with connected hardware. Also https://support.serato.com/hc/en-us/articles/360001274856 |
| 18 | 8 cue points and 8 saved loops per track | confirmed | https://support.serato.com/hc/en-us/articles/14173738028175 | |
| 19 | Cues, loops, grids and Flips are written into file tags | confirmed | https://support.serato.com/hc/en-us/articles/12859447021455 | Official: cues, analysis, ID3 tags and beatgrids are saved to the file (session-only on read-only drives; library-only for a read-only file). Flip: https://support.serato.com/hc/en-us/articles/203157550 |
| 20 | Tag frame names (Serato Markers2, BeatGrid etc.) | confirmed | https://github.com/Holzhaus/serato-tags | Community source, not Serato. Flips in a frame: not stated. |
| 21 | Data also in a `_Serato_` folder database | still unverified | none | Recalled only. Not checked on this computer by rule. Settle from a Serato support article on the library folder. |
| 22 | Edit Grid button exists | confirmed | https://support.serato.com/hc/en-us/articles/227626988 | Shown only when Sync Mode is Simple Sync with Snap to Beatgrid, or Smart Sync. |
| 23 | Grid tools: set beat 1, adjust/slip, double/halve, shift, clear, multiple markers | corrected | https://support.serato.com/hc/en-us/articles/17557222838543 | Confirmed: Slip, Adjust, Clear; 5.0 adds Set Grid Start, Set Beat, Set Bar and multiple Beat Warp Markers. Double/halve not confirmed. |
| 24 | Grid lock prevents accidental edits | still unverified | https://support.serato.com/hc/en-us/articles/14361435885327 | Only found: locked files are skipped by re-analysis. A lock control for grids is not documented in what was fetched. |
| 25 | BPM range setting avoids half/double errors | confirmed | https://support.serato.com/hc/en-us/articles/14361435885327 | Global lower/upper limits, not per track. |
| 26 | Analyze on Import; Set Key | confirmed | https://serato.com/dj/pro/downloads/4.0.0/releasenotes | |
| 27 | Key shown in Camelot / Open Key notations | still unverified | https://support.serato.com/hc/en-us/articles/202538540 | Key display options exist in Library + Display; the notation names were not seen. |
| 28 | Stems: real-time, computed from ordinary files, from 3.0 | corrected | https://support.serato.com/hc/en-us/articles/5700969287183 | Analysed once and cached as .serato-stems files on disk (default location not stated). 3.0 launch in Dec 2022 is secondary: https://www.digitaldjtips.com/serato-dj-pro-lite-3-0-with-stems-launched-today/ |
| 29 | Four Stem FX: vocal echo, instrumental echo, instrumental braker, drums echo | confirmed | https://support.serato.com/hc/en-us/articles/5700921209615 | In Pro, not in Lite (https://serato.com/upgrade). |
| 30 | "Stem FX are Pro-only" listed among paid add-ons | corrected | https://serato.com/dj/pro/buy-dj-pro | Stems and Stems FX are in Pro. Suite-only: Pitch 'n Time DJ, DVS, Video, Flip, Play. |
| 31 | Stems need a decent CPU; beta advice M1/M2 Mac | still unverified | https://support.serato.com/hc/en-us/articles/227883108 | Only found: AVX CPU required for Pro; stems time depends on file, length, machine. Windows minimums not published in fetchable text. Settle from the Downloads page system-requirements block. |
| 32 | Stem pads on controllers | confirmed | https://support.serato.com/hc/en-us/articles/5700921209615 | Stem pads and Stem FX pads can be toggled together. |
| 33 | Flip is a paid expansion | confirmed | https://serato.com/dj/pro/expansions/flip | Part of Suite. |
| 34 | Flip recording starts "when you press play or trigger the first cue point" | corrected | https://support.serato.com/hc/en-us/articles/203157550 | Starts when a cue or Censor is used on any deck, not on Play. |
| 35 | Flip: up to six per track | confirmed | https://serato.com/dj/pro/expansions/flip | Only one Flip is ON at a time. |
| 36 | Flip: loop on/off button; plays through when off | confirmed | https://support.serato.com/hc/en-us/articles/203157550 | Per-Flip loop setting is in the deck's Flip tab. Default state not stated. |
| 37 | Flips only play in Serato; share by recording with REC | confirmed | https://support.serato.com/hc/en-us/articles/203157550 | |
| 38 | Quantize 1/2 or 1 beat suggested for Flip | still unverified | https://djtechtools.com/2014/08/03/serato-flip/ | Official guide says turn Quantize on; the 1/2 vs 1 beat advice was not seen. |
| 39 | Pitch Play: could not verify; semitone steps of a cue | corrected | https://support.serato.com/hc/en-us/articles/115003094007 | Verified. One cue at a time; needs Suite with Pitch 'n Time DJ plus supporting hardware. |
| 40 | Key Sync / Key Shift via Pitch 'n Time | confirmed | https://support.serato.com/hc/en-us/articles/207748178 | Pitch 'n Time DJ expansion required. Plain Keylock is in base Pro (4.0 overview). |
| 41 | Sampler 4 banks x 8 = 32 slots | confirmed | https://serato.com/latest/blog/20145/learn-serato-sampler | Also a Roland SP-404MK2 manual (secondary). |
| 42 | Sampler modes: one-shot, hold, toggle/loop | corrected | https://support.serato.com/hc/en-us/articles/227629728 | Names are Trigger, Hold, On/Off. |
| 43 | Instant Doubles clones the playing track to the other deck | corrected | https://support.serato.com/hc/en-us/articles/223363407 | A Setup option. Load the same track on the other deck and the playhead jumps; keylock, sync and loop are copied. Dragging a playing track onto a sample slot also works (https://support.serato.com/hc/en-us/articles/227629908). |
| 44 | Slicer mode | still unverified | none | No Serato article on Slicer found. Settle in the manual's pad-mode chapter. |
| 45 | Loop Roll and Slip mode | confirmed | https://support.serato.com/hc/en-us/articles/235191207 | Slip returns the playhead to where it would have been. Loop-roll pad assignments appear in controller guides. |
| 46 | Simple Sync and Smart Sync | confirmed | https://support.serato.com/hc/en-us/articles/227626988 | |
| 47 | "Smart Fades" feature | still unverified | https://the-drop.serato.com/announcements/two-new-numark-controllers-with-serato-fade-fx/ | No such feature found. Likely a mix-up with Serato Fade FX (secondary page). |
| 48 | Pro runs fully only with Serato-supported hardware; Practice mode otherwise | confirmed | https://serato.com/dj-pro | Official wording summarised in 3.4a. Hardware that unlocks Pro needs no licence; other devices need a Pro licence. |
| 49 | Pro accepts arbitrary sound cards | still unverified | https://support.serato.com/hc/en-us/articles/202260274 | Licensing article does not mention sound cards. No official statement found. Settle by asking Serato support, or testing with the exact gear. |
| 50 | Serato DJ Pro can host third-party plugins | still unverified | https://support.serato.com/hc/en-us/articles/360001447875 | Plugin pages describe Serato Studio only. Forum: DJ Pro does not load VST FX (https://serato.com/forum/discussion/1734248 ). Likely no, but no official DJ Pro statement. |
| 51 | Weakness: Prepare cleared on exit | confirmed | https://support.serato.com/hc/en-us/articles/227561367 | |
| 52 | Weakness: online ties creeping in (Spotify, Playlists) | confirmed | https://serato.com/dj/pro/downloads/4.0.0/releasenotes | 5.0 adds Open Streaming (several providers). |
| 53 | Traktor 4 comparisons (no per-track edit recorder, Stem decks, Flexible Grid, Sample Decks) | still unverified | none | Out of scope; not checked against Native Instruments sources. |
| 54 | User sentiment quotes (stability, plug-and-play) | still unverified | https://djtechtools.com/amp/tag/traktor-scratch/ | Opinions only; not re-fetched. |
| 55 | Paid expansions fragment the product (Flip, Pitch 'n Time, Stems FX in Pro) | corrected | https://serato.com/dj/pro/buy-dj-pro | Pro 11.99 per month or 299; Suite 14.99 per month or 499 (USD). Stems FX are in Pro. |

### Changes to recommendations

- Summary rows 3, 6, 7, 8 and weakness 4 are corrected in place.
- Practice mode (row 6): its mixing value on a laptop is thin. The laptop-only mixer experience Serato sells is Serato Play (EQ, filter, crossfader, split-cable cue). Treat "Practice mode" as a dev/test and prep mode, and consider a "laptop-only fallback mixer" as a separate small idea.
- Pitch Play (row 7): idea stands, but it depends on a quality pitch-shift engine; Serato gates it behind its Pitch 'n Time engine.
- Stems: Serato analyses and caches stems on disk. If Harvesta ever does this, the cache must live in Harvesta's own folder (HARD RULE) and the first-use delay must be handled by a pre-analysis step.
- Smart crates (row 3): do not claim "Serato cannot nest"; claim nested rule groups.
- Beatgrids: Serato 5.0 now follows tempo changes automatically. Re-check Traktor parity before calling grids "parity only".
- Sidecar idea (row 2): read Serato's "Protect Library" (5.0) before speccing.

### Still unverified (what would settle it)

- Smart Crate operators beyond the four named, and the ~20-rule limit: open the Smart Crate dialog in the app (not done: no installed app may be opened).
- Duplicate finder, Slicer, grid lock, double/halve BPM, Quantize advice for Flips: the full Serato DJ Pro manual (PDF) index.
- `_Serato_` folder database role, Stems cache location: a Serato support article on library folders; not checkable here by rule.
- Stems CPU/Windows minimums and the beta M1/M2 advice: the Windows block of the official Downloads page.
- Generic sound card or external mixer with full Pro: written answer from Serato support.
- Third-party plugin hosting in DJ Pro: written answer from Serato support, or the FX chapter of the manual.
- Camelot/Open Key notation names: Library + Display help text.
- Traktor comparison statements and sentiment quotes: Native Instruments documentation.
- Official 4.0 and 5.0 release dates: Serato announcement posts (release-note pages carry none).
