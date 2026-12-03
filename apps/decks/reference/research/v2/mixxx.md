# Mixxx research for Harvesta v2.0 ideas

Researched 2026-11-08. Mixxx is GPL-2.0-or-later: **ideas and designs only, never code**. Spec/format knowledge (Rekordbox PDB/export structure, Serato crate/tag formats, Traktor NML, search-syntax grammar as a user-visible convention) is fine to learn from. Mixxx's own docs are CC-BY-SA-ish documentation but should still be treated as reference, not copied.

> **[VALIDATION 2026-11-13, licence line corrected, see final section]**
> - Licence: the official README and LICENSE file say **GPL version 2**. Neither says "or later". Packagers (FreeBSD, Guix) call it GPLv2+, Wikipedia says GPL-2.0-or-later, and Debian's copyright records show a mix of GPL-2-only and GPL-2+ files plus LGPL and other bundled parts. So "GPL-2.0-or-later" is **not confirmed**; treat it as GPLv2, per-file terms may differ.
> - Documentation licence: no source I found states a licence for the manual (the manual repository shows none). "CC-BY-SA-ish" is **unverified**. CC-BY-SA appears in Debian's records only for some skin art.
> - **GPL decision changes the "never code" rule.** The project has since decided GPL code is acceptable for its private builds. Every "ideas only, never code" conclusion in this report is therefore **superseded for private builds** (this line, F1, F3, weakness 10). It still holds for anything public (public release path). Two cautions: (a) GPL duties start when a build is handed to someone else, so a private build must stay private; (b) if a Mixxx file is GPL-2-only it cannot be linked with GPLv3-only or Apache-2.0 code in the same binary (general licensing knowledge, not a Mixxx source). Check each file's header and each Rust crate before copying.
> - Status: as of 2026-11-13 Mixxx 2.6 still has no final release that I could find. Latest stable is 2.5.6 (27 March 2026). The 2.6 manual changelog still says "Unreleased". Everything tagged "2.6" below is beta or unreleased.

Confidence note: the manual pages, the 2.5.0 CHANGELOG and the 2.6 beta post were read directly. Several wiki pages (HID, developer guide internals, QM analyzer details) were index pages only, so statements about them are marked "(from general knowledge, unverified here)". Mixxx 2.6 final notes were not found; only the beta (May 2025) and an unreleased changelog.

Verdict scale: Fit = good / partial / no for the user's setup (offline, Xone:DB2 external mixer, 2x X1 MK1, Windows, no new hardware, never write to music folder). Effort S/M/L/XL.

---

## 1. Summary: the 11 strongest ideas

| # | Idea | Beats Traktor 4? | Fit | Effort |
|---|------|------------------|-----|--------|
| 1 | Rich, documented library search grammar (field:value, `=` exact, ranges, `-` negate, `OR`, empty-field `genre:""`, `~key:` harmonic fuzzy, `~bpm:` pitch-window fuzzy, `duration:`, `crate:`, `bpm:locked`) | Yes: Traktor search is plain text + a few fields; no harmonic/pitch-range search | good | M |
| 2 | Missing-track records kept (not deleted) so cues/grids survive; custom colour for missing; purge only removes Harvesta data | Partly: Traktor has "Check Consistency"/relocate, but Mixxx's never-lose-prep stance is a good principle | good | S-M |
| 3 | Hide-from-library vs purge as two reversible states | Traktor has no soft-hide | good | S |
| 4 | Read-only external library import (Traktor NML, Rekordbox export, Serato, iTunes) incl. hotcues/loops from Rekordbox | N/A for Traktor-to-Traktor; useful for migration in/out | partial (user is Traktor-only) | L |
| 5 | Intro/outro markers (4 points) driving Auto DJ transitions, with 4 fade modes incl. Skip Silence [VALIDATION: 4 modes in 2.5, 5 in unreleased 2.6; markers optional since 2.4.0] | Traktor 4 has no Auto DJ-style intro/outro cue pairs (unverified: Traktor 4 does have an Auto-play-style function only in limited form) | good (also useful manually: "start next at intro start") | M |
| 6 | Controller settings schema (2.5): mappings declare typed user settings (bool/int/real/enum, 2.6: file/colour) shown as a generated GUI | Yes: Traktor Controller Manager has no per-mapping setting UI beyond assignment tables | good (X1 customisation) | M |
| 7 | Component-library pattern (Button/Pot/Encoder/Deck/EffectUnit; `shift()/unshift()`, `reconnectComponents`, in/out key split, layer switching) | Yes: Traktor has no scripting | good, as design for a Rust declarative+scripted X1 layer | L |
| 8 | Batch property editor + star ratings + track colour palettes + key-column colour coding + overview-waveform column | Traktor has colours/ratings; batch edit and key colours are comparable | partial | S-M |
| 9 | Sync-lock without fixed master (any synced deck's rate change propagates; soft leader chosen automatically; explicit leader since 2.4; "steady tempo" option) | Traktor has master/auto-master; Mixxx's soft-leader hand-over during transitions is a refinement | partial | M |
| 10 | Undo for beatgrid/BPM changes, hotcue drag-to-reposition, "reorder hotcues by position", beatloop anchor (set from either end) | Traktor lacks beatgrid undo and cue drag-reposition | good | S-M |
| 11 | Stable numeric control model ("group/item" control objects) as the single bus between engine, UI, controllers, and tests | Architecture lesson | good | M (design) |

---

## 2. Library management: what to learn for a dedicated management view

Mixxx's library sidebar: Search, Tracks, Auto DJ, Playlists, Crates, Computer, Recordings, History, Analyze, External Libraries ([manual: Library](https://manual.mixxx.org/2.5/en/chapters/library)). The pieces worth copying as *ideas* for a Harvesta "Manage" view:

1. **One query language everywhere.** The same search box/grammar applies to whichever view is open (tracks, crate, playlist). For a management view, expose the grammar as clickable "chips" generated from the same parser, plus save-as-smart-list. Mixxx does not have saved searches/smart crates natively (users request them); Traktor has Smart Lists. Harvesta can combine: grammar + chip UI + saved.
2. **Analyze view as a work queue.** A dedicated "Analyze" sidebar page that lists tracks, lets you select and queue them (also right-click on a crate/playlist), shows progress, and warns that analysis is CPU heavy and may cause audio skips. For a gig laptop, Harvesta should add: queue pauses automatically while a deck is playing, or runs at lowest priority/one thread. (Mixxx's warning is a known weakness; see section 4.)
3. **Missing and hidden states.** Missing files stay in the DB (cues/beatgrid kept), shown with a custom colour (2.5, PR #12895); "Hide from library" is a reversible soft-delete; "Purge" removes only the database record, never the file ([manual: Library](https://manual.mixxx.org/2.5/en/chapters/library)). Maps directly onto Harvesta's hard rule: nothing ever touches the music folder; "delete" in Harvesta only ever means "forget in Harvesta DB".
4. **Relocate by drive/prefix rather than per file.** Mixxx (2.x) can relocate missing tracks through a "Relink" dialog on directories and Library > Preferences directory change; fuzzy relocation is a long-standing user complaint (from general knowledge, unverified). A Harvesta management view should offer "folder moved: remap prefix X to Y and verify by size+duration+short audio hash", all in its own DB.
5. **Crates are unordered sets, playlists are ordered, history is sessions.** History sessions can be renamed, locked, split, joined, exported. Split/join of a recorded set is a nice gig-recap feature (e.g. split an accidental 6-hour session at the break).
6. **Playlist/crate import-export formats:** m3u, m3u8, pls, txt, csv. 2.5 adds importing external playlists as crates (PR #11852). Useful for the user's offline backup: export crate -> m3u without touching music.
7. **Batch property editor (2.5, PR #12548)** and star ratings (PR #12700). A management view needs multi-select editing of Harvesta-side fields (genre, comment, rating, colour, key override) stored in the DB only.
8. **Duplicate handling:** the manual says nothing about duplicate detection (verified: the page doesn't cover it). Crates reject duplicate entries; the library itself does not dedupe. Opportunity: Harvesta could ship a duplicate finder (same artist+title normalised, duration within 1s, optional audio fingerprint) that only *reports* and lets the user hide/merge in the DB. Not a Mixxx lesson; a gap to fill.
9. **[VALIDATION: corrected in detail.** Manual order is: first image embedded in ID3v2 or Vorbis tags; a single image file in the track's folder; a JPG named after the track file; `%album%.jpg`; `cover.jpg`; `front.jpg`; `album.jpg`; `folder.jpg`. Formats jpg, jpeg, png, gif, bmp. **Analyze view: only partly confirmed.** The manual says analysis needs considerable CPU and may cause audio skips during a performance, and offers "Analyze entire playlist/crate". It does not describe a queue or progress display (point 2 above says it does: unverified).**] Original: Cover art lookup order** (embedded tag, then image in folder, then cover/front/folder.jpg names; jpg/png/gif/bmp) is a reasonable, read-only chain; Harvesta should cache art in its own folder.
10. **Track colours via palette with next/prev controls** (`track_color_next/prev`, PR #13066) so a controller button can colour-tag a track while browsing. Good for X1 use.

### Search grammar (verified from the manual)
- Text fields: `album_artist, album, artist, comment, composer, crate, genre, grouping, location, title`; `field:value`, quote multi-word, `field:=value` exact.
- Numeric: `bpm, bitrate, played, rating, track, year, added/dateadded/datetime_added/date_added`; operators `< <= > >=`, ranges `rating:3-5`; `added` takes locale short date, no ranges.
- `bpm:` also matches half/double; `bpm:=` exact. `~bpm:100` matches a window computed from pitch range (default 8%) and a "BPM search range" (default 75%), e.g. ~94-106. `~key:c#m` matches harmonically compatible keys. `duration:2m10`, `duration:<2:10`, `duration:>62`.
- `-` negation, `genre:""` empty field (works for `crate`), space = AND, `|` or uppercase `OR`, OR lower precedence than AND. Lowercase `or` is literal text. 2.5 added `type`, `id`, BPM filter, OR; 2.6 beta adds `bpm:locked`.
- **[VALIDATION, additions]** The 2.5 manual page does not document `type`, `id` or `bpm:locked`; those come from the changelogs (2.5: PRs #13338 type, #13694 id, #12072 BPM filters, #12061 OR; 2.6 unreleased: `bpm:locked` #14590, `bpm:const` #14642, `directory` #15701, short filter names such as `t|title` and `a|artist`, a fix to the `not` operator #15923, and fuzzy BPM now including half/double #16703). The `~key:` page says only "harmonically compatible keys" (example `~key:c#m`); the exact rule (which neighbours count) is not documented, so **still unverified**. Defaults confirmed: pitch range 8 percent, BPM search range 75 percent, `~bpm:100` gives 94 to 106.
- Source: [manual: Library](https://manual.mixxx.org/2.5/en/chapters/library), [2.5.0 changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md), [2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released).

---

## 3. Detailed findings by area

### 3.1 Library / metadata

**F1. Search grammar** — see above. Beats Traktor: yes (harmonic and pitch-window fuzzy search are what a DJ actually wants during a gig: "what can I mix into this at +4%?"). Fit: good; S-M effort because it is a pure parser + SQL builder in Harvesta's DB. Design only; the grammar is user-visible convention, writing your own parser avoids any GPL issue. **[VALIDATION: with GPL now acceptable for private builds, Mixxx's own search parser could be reused or read in a private build; writing a fresh one is a choice, not a licence necessity.]**

**F2. Tag writing is opt-in.** Mixxx by default does *not* modify audio files; edits go to the library only. "Track Metadata Synchronisation" in preferences writes tags, plus manual "Export to File Tags"/"Import from File Tags". Rescan does not detect external tag edits ([manual: Library](https://manual.mixxx.org/2.5/en/chapters/library)). Traktor 4 writes some tags/analysis to files only if you ask (Export/ID3 write of key/BPM); its default is also DB-only for most things. Lesson: Harvesta's always-off policy is stricter than Mixxx, and that is correct for the user's hard rule. **Do** copy the "Import from File Tags on demand" button (read-only direction) and a "tags changed on disk since last read?" indicator (mtime/size compare) - Mixxx lacks that, a known user complaint. Fit: good, S.

**[VALIDATION F3: confirmed with additions. Manual says: iTunes, Traktor, Rhythmbox, Banshee read from the library XML with playlist import (right-click Import Playlist); playing a track from them adds it to the Mixxx library. Rekordbox: only drives written in Rekordbox Export mode (FAT or HFS); databases moved via Rekordbox database management are not supported; one main cue, one loop and 38 hotcues, so extra cues and loops are mapped onto hotcues; cue colours carry over. Serato: libraries and crates from local drives and USB; smart crates not supported; cues, loops, track colour and beatgrids read from file tags (cues may shift a few milliseconds); waveforms, gain, flips not imported; Ogg Vorbis with Serato data not supported. Traktor cues, loops and grids are NOT imported (wishlist bug 1475416, status New/Wishlist, migrated to GitHub issue #8158, last activity 2022). Traktor is listed for Windows and macOS only. Rekordbox 2.4.0 fixes: saved loops, missing playlists, corrupt PDB crash (#10452).]**

**F3. External libraries read-only.** Mixxx reads iTunes, Traktor (collection.nml), Rhythmbox, Banshee, Serato, Rekordbox. Rekordbox import covers folders, playlists, beatgrids, hot cues, memory cues and loops from a Rekordbox-exported USB/SD (reads the export-mode PDB database; 2.4.0 fixes crashes on corrupt PDB, [changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md)). Serato: libraries and crates, not smart crates, waveforms, gain, flips. Traktor: playlists/tracks; a long-open request exists for importing Traktor cues/beatgrids ([Launchpad bug 1475416](https://bugs.launchpad.net/bugs/1475416)), so Traktor import is the weakest of the set, and a Reddit thread reports a crash/sandbox path issue on macOS ([r/MIXXX](https://axebps-redlib.hf.space/r/MIXXX/comments/1jax4ck/help_traktor_playlist_not_showing)).
Harvesta angle: the user is on Traktor, but Harvesta is a Traktor clone, so a **Traktor NML importer (read-only, including cues, grids, loops, playlists, history)** is the most valuable import, and Mixxx shows both the path and the gap. Rekordbox/Serato import only matters if the user ever gets tracks from other DJs' USBs. Fit: partial/good (NML import is already presumably in scope for parity; others are v2.0). Effort L (each format), M for NML.

**F4. Hidden / missing / purge** — covered above. Fit good, S.

**F5. History sessions** with rename/lock/split/join/export. Beats Traktor? Traktor has History with export to TXT/M3U/NML and "Create playlist from history"; Mixxx's split/join and lock are small extras. Fit good, S.

**F6. Recordings page** in the library (recordings listed as a browsable folder with search). Traktor has Recording but not a library page for it. Fit partial (user uses mixer, recording could be from Xone:DB2 via sound card) S.

**F7. Track colours, star ratings, key colour column, overview-waveform column** (2.6 beta: Key column colour palettes; waveform overview column; [2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released)). A tiny per-row overview waveform in the list lets you eyeball the structure (breakdown positions) when browsing. Traktor does not show waveforms in list rows. Fit good, M (needs cached downsampled overview in DB).

### 3.2 Analysis / track prep

**[VALIDATION F8: confirmed, with one correction and one gap filled. Correction: Auto DJ has four modes in 2.5; a fifth, "Skip Silence, Start with Xfader centered" (#13628), is in the unreleased 2.6. Gap: since 2.4.0 Auto DJ also works for tracks with no intro/outro markers, using a fixed transition time (#11830), so markers are optional, not required. Intro controls (`intro_start_*`, `intro_end_*`) exist since 2.3.0; the visible controls list showed no outro controls (page truncated, unverified). The analyser sets intro start at first sound and outro end at last sound, where sound means above -60 dBFS. The user sets intro end and outro start (right-click the overview waveform works for outro start). Sources: manual DJing page, 2.5.0 changelog, 2.6 manual changelog.]**

**F8. Intro / outro markers.** Four points: intro start, intro end, outro start, outro end. The analyzer places intro start at the first sound and outro end at last sound (2.4.0 added a first-sound sanity check, 2.4.2 fixed last-sound detection when the file does not end in silence; [changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md)); the user sets intro end and outro start ([manual: DJing](https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx)). Auto DJ modes: **Full Intro + Outro** (default; crossfade over the shorter of outro/intro, align ends when outro longer), **Fade At Outro Start**, **Full Track** (fixed seconds crossfade), **Skip Silence** (trim below -60 dBFS at both ends).
Why it beats Traktor: Traktor has no Auto DJ transition engine driven by section markers; its cue types are Load/Fade-In/Fade-Out/Grid/Cue/Loop. In practice Traktor 4's Fade-In/Fade-Out cues exist but nothing consumes them automatically. A manual-DJ use of these markers is also strong: a "mix-in countdown" bar showing how many bars remain until outro start, and a "cue the next deck to intro start" button. Fit: good for manual prep (user mixes live on external mixer); Auto DJ itself is partial (user plays 3-hour sets live; Auto DJ is more a fallback for breaks). Effort M. Design only.

**[VALIDATION F9: partly corrected.**
- **Wrong as stated: "libKeyFinder not in official builds".** That was true only of the 2020 comment. Mixxx 2.3 (news post 2021-04-08) enabled KeyFinder in the official Windows, macOS, Fedora and Arch builds, but Queen Mary (QM) stays the **default** and KeyFinder must be switched on in Key Detection preferences. The same post says KeyFinder is "considerably better" than QM but slower (QM analyses only every 8th window). A Reddit comment saying KeyFinder became the default is a secondary claim that conflicts with the official post; I trust the official post.
- **The "about 36 percent key accuracy from a 2019 12-app comparison" is NOT verified.** I could not find any 2019 twelve-app comparison. The well-known comparison is by Reddit user bascurtiz, posted July 2020 (r/DJs, "Key detection comparison 2020"), repeated Dec 2021. Reported figures in secondary write-ups: Mixed In Key 76.5 percent, Traktor 73.8, rekordbox 69.2, Engine Prime 62.5, djay Pro 61.6, Serato 60.6, VirtualDJ 42.7. Digital DJ Tips (which reposts it) does not list Mixxx at all and says the method is not described. The Reddit page itself would not open for me (mirrors failed or returned 403), so I could not check whether Mixxx 2.2.1 is in the sheet. One 2021 Reddit comment says 80 percent accuracy means a 36 percent chance that at least one of two tracks is mis-keyed (1 minus 0.8 squared); that is a different statistic and may be where "36" got mixed in (my guess, not shown). Reliability of the 36 percent figure: **unsupported**. Reliability of the bascurtiz comparison itself: a crowdsourced test by one person, undisclosed ground truth and sample, not peer reviewed; use it as a rough ranking only. Better evidence found: a 2026 Dubspot blog test reports Mixxx with KeyFinder at 76 percent overall (90 percent on dance music) versus rekordbox 7 at 69 percent (secondary, vendor blog, not opened in full). What would settle it: open the original Reddit threads and their linked sheet on a reachable mirror, or run a small ground-truth test.
- **Beat detector: the manual does not name the library.** The 2.5 manual calls it "ultra-precise" and does not say QM. Older Launchpad evidence (a log line naming the qm-tempotracker plugin) supports QM-based, but it is historical. "QM-based beat detection" is therefore **unverified for 2.5/2.6**. 2.6 unreleased lists "Improve beat detection" (#15127 and others).
- Confirmed: "Assume constant tempo" is the recommended default; unticking it gives the raw grid; "Reanalyze (variable BPM)" exists in the Analyze menu; Fast Analysis uses only the first minute. Manual warns a 0.02 BPM error drifts on long tracks.
- Confirmed: undo of last BPM/beat change (#12954); stack holds up to ten states. `beats_set_halve/_twothirds/_threefourths/_threehalves/_fourthirds/_double`, `beats_translate_*`, `beats_adjust_faster/slower` (plus or minus 0.01 BPM) and `bpmlock` (new in 2.5.0) all exist.
- Unverified: "re-analyse if BPM invalid (2.4.0)" and "Mixxx misreads 3/4 or psytrance grids" (a 2023 user post I could not open).]

**F9. Beat detection.** Mixxx's built-in analyzer is Queen Mary (QM) DSP library-based beat/tempo detection with a "constant tempo" assumption by default; "Reanalyze (variable BPM)" exists ([manual: DJing](https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx)). Key detection is QM key detector by default; libKeyFinder possible if built in (slower; not in official builds as of 2020 thread, [Reddit](https://lr.in.psf.lt/r/DJs/comments/hwlzyt/key_detection_comparison_2020)). Real-user reports: a 2019 12-app comparison put Mixxx 2.2.1 key detection near the bottom (~36%); Mixxx misreads 3/4 or psytrance grids ([r/Beatmatch 2023](https://lr.us.psf.lt/r/Beatmatch/comments/12rorli/mixxx_is_the_best_bpm_analyser)). Traktor is generally rated stronger. **Lesson: do not copy Mixxx's analysers; Harvesta needs Traktor-class results. What to copy is the *workflow around* the analyser:** re-analyse if BPM invalid (2.4.0), undo for last BPM/beat change (PR #12954), `beats_set_*` scale buttons (halve/double/2/3), `beats_translate`, `beats_adjust`, "BPM lock" (stops accidental edits; search `bpm:locked`), and "first-sound sanity check". Fit: good, S-M each.

**F10. Hotcues.** Per-slot controls (`hotcue_X_activate/set/clear/goto/color/type`), types hotcue and saved loop, per-hotcue colour and palette mapping (`ColorMapper` lets a controller with a limited palette pick the nearest colour). 2.6 beta: drag to reposition a hotcue, "reorder by position", swap by drag-and-drop, drag-to-play-button to keep playing ([2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released)). Traktor 4 has hotcue colours and 8 slots but no drag-reposition. Fit good, S-M.

**F11. Beatloop anchor (set a loop from either end, PR #12745), beatjump falls back to seconds when no beats exist (PR #12961).** Small robustness details: tracks with no grid still beatjump. Fit good, S.

**[VALIDATION F12: the "not verified" gap is filled. Mixxx uses an EBU R128 loudness analyser (libebur128, MIT licence) with a ReplayGain 2.0 reference of -18 LUFS, per the 2.3.0 source listing and the Launchpad EBU R128 evaluation (secondary: source listing and bug threads). 2.4.0 added "Update ReplayGain" in deck track menus (#4031) and 2.4.2 fixed detection for short tracks. The manual DJing page does not cover ReplayGain.]**

**F12. ReplayGain.** Mixxx analyses ReplayGain (EBU R128-style in 2.x) and applies gain per track; manual page did not yield details (not verified). Traktor 4 has Auto-gain, so only "Traktor already has this".

**F13. Sync.** Any synced deck's rate change moves all synced decks; no fixed master; matches half/double BPM; "Use steady tempo for Sync mode" makes all decks followers during transitions; explicit leader (crown button, 2.4.0, PR #2768); 2.6: sync uses current BPM not file BPM ([manual: DJing](https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx), [2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released)). Quantize is separate from sync (tempo vs phase). Traktor has Master/Auto-Master/phase sync. Mixxx adds soft-leader handover by outro tempo, which suits long blends. Note: user has external mixer with no sync; tempo sync is still software-side. Fit partial, M.

**F14. Stems (2.6 beta).** Mixxx only plays *pre-made stem files* (4 stems: drums, bass, melody, vocals), with per-stem volume/effects and controller mappings for per-channel stem mute/effect buttons; stems must be made with third-party tools ([2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released)). Traktor 4 has stems (.stem.mp4 and own on-the-fly separation). Traktor already has this; nothing to add.

### 3.3 Controller system

**F15. JS mapping engine.** XML descriptor lists `scriptfiles` with `functionprefix`; control rows bind MIDI status/midino to a script function (`Script-Binding`); init/shutdown hooks; handlers get `(channel, control, value, status, group)`; SysEx handlers get raw data ([wiki: Midi Scripting](https://github.com/mixxxdj/mixxx/wiki/Midi-Scripting)). Engine API: `getValue/setValue`, normalized `getParameter/setParameter`, `makeConnection(group,key,cb)` returning a connection object with `disconnect/trigger`, `engine.trigger`, `softTakeover`, `softTakeoverIgnoreNextValue`, `beginTimer/stopTimer` (~20 ms resolution), `scratchEnable/Tick/Disable`, brake/spinback/softStart, a color API with `ColorMapper`, and a Settings API. Key principle stated by the wiki: **update LEDs from output callbacks that follow engine state, not from input handlers**, so LEDs never lie.

**[VALIDATION F15 confirmed: every listed API item (scriptfiles/functionprefix, Script-Binding, init/shutdown, handler arguments, SysEx handler, get/setValue, get/setParameter, makeConnection with disconnect/trigger/isConnected, engine.trigger, softTakeover, softTakeoverIgnoreNextValue, timers with "20ms resolution", scratch functions, brake/spinback/softStart, ColorMapper, engine.getSetting) is on the wiki page. The wiki says input handlers should not send MIDI directly and LEDs follow output callbacks. The manual says scripts are JavaScript run by the Qt engine and recommends Components-JS for new mappings. Registering input handlers from JS is 2.5.0 (#12781, #13089). F16 correction: the Components-JS wiki lists EffectUnit with `knobs[1-3]` and `enableButtons[1-3]` plus dry/wet and focus; its intro says "4 knobs and 4 buttons". The report's "4 knobs + 4 buttons + dry/wet + focus" is therefore only half right: **3 effect slots (knob plus button each) plus dry/wet and focus**, and the page contradicts itself. Deck takes deck numbers [1,3] or [2,4], and sets group strings through `setCurrentDeck`; the rest of F16 is confirmed (Button push/toggle/powerWindow, Pot soft takeover default and 14-bit via inputLSB/inputMSB, Encoder, forEachComponent, reconnectComponents, shift/unshift, sendShifted).]**

**F16. Components JS.** Each physical control is a Component with `midi`, `group`, `inKey`, `outKey`, `input()`/`output()`; Button types push/toggle/powerWindow with on/off values for multicolour LEDs; Pot (soft takeover default, 14-bit); Encoder; `ComponentContainer` with recursive `forEachComponent`, `reconnectComponents` (disconnect, rewrite `group`, reconnect, re-trigger -> LED refresh) used for deck/layer switching; `shift()/unshift()` with push buttons reset on shift change to avoid stuck inputs; `sendShifted` to emit a second message; `Deck` swaps groups [1,3]/[2,4]; `EffectUnit` is 4 knobs + 4 buttons + dry/wet + focus ([wiki: Components JS](https://github.com/mixxxdj/mixxx/wiki/Components-JS)). Since 2.5.0 input handlers can be registered in JS rather than XML.
**What a Rust equivalent looks like for the X1 MK1 (design):**
- A declarative mapping file (TOML/JSON) listing X1 physical controls (buttons, encoders with push, knobs; take the exact control list from Harvesta's own X1 HID map) with `{ id, kind, in: action, out: state_source, shift: {...}, layer }`.
- A small **component runtime in Rust** (Button/Encoder/Pot with in/out split, shift, layer switch, "reconnect on layer change" that recomputes LED state) and an optional embedded scripting language (Rhai or Lua via mlua; Rhai is pure Rust, no extra DLL to ship) for the exotic cases. Rust-native avoids GC pauses in the control path and sandboxes the script.
- **LED output is a pure function of engine state** (the Mixxx principle), evaluated on state change events, never from the input handler.
- Hot-reload mapping file while running (Mixxx requires reloading controller preferences). Fit: good (user has exactly 2 X1 MK1 and wants customisation). Effort L. Traktor beats: Controller Manager is assignment-table only, no layers beyond Modifiers, no conditional logic.

**[VALIDATION F17: confirmed in outline, schema details unverified.** Confirmed: mapping user settings arrive in 2.5.0 (#11300, #13046, #13057, #13045, #13656, #13738, #13979, #13990); 2.6 unreleased adds file and colour types (#13669) and a collapsible group box (#14324). Users of settings: Traktor S4 MK3 (#12995), Numark Scratch (#13404), MIDI for Light (#13721), Denon MC7000 (2.5 release post). The S4 MK3 manual page shows what the settings look like: they are edited under Preferences > Controllers; types seen are boolean (for example UseMotors), numeric with min and max (for example tempoCenterRangeMm 0.3 to 5.0, WheelSpeedSample 1 to 50) and lists of allowed values (for example DefaultPadLayout: default, hotcue, samplerBeatloop, keyboard). So "bool/int/real/enum" is a fair reading but the **exact XML element and attribute names are unverified**: I found no wiki page that documents the schema (the Controller Mapping Settings URL I tried returned the wiki home page), and the 2.5 manual does not document it. Settle by reading the settings entry in a bundled mapping file or the PR #11300 description. The DDJ-REV1 "compatibility Auto/Force 2.5/Force 2.6" example is from a netlify preview page I did not open: **unverified**.]**

**F17. Controller settings (2.5, PR #11300 and follow-ups).** Mapping files declare typed settings (boolean/integer/real/enum; 2.6 adds file and colour types) which Mixxx renders as a settings page in preferences; mappings read them from script. Used by Traktor S4 MK3, Numark Scratch, MIDI for Light, Denon MC7000 ([2.5.0 changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md), [2.6 beta](https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released)). E.g. "sampler pad layout", "jog sensitivity", "compatibility Auto/Force 2.5/Force 2.6" ([DDJ-REV1 manual](https://deploy-preview-874--mixxx-manual.netlify.app/hardware/controllers/pioneer_ddj_rev1)). Why good: lets users tune a mapping without editing code. Fit good (encoder acceleration, LED brightness, which hotcue row, shift behaviour), M.

**[VALIDATION F18: wizard confirmed; the X1 statement is NOT verified.** Confirmed: the wizard is in Preferences > Controllers, saves XML to the user controllers folder, works only for MIDI devices, cannot map shift or platter rotation, and most mappings need scripting. The 2.5 hardware manual lists "Native Instruments Traktor Kontrol X1" (no MK2 entry), but its page is a stub: mapping "new in version 1.11.0", description missing, and it does not say HID or MIDI nor MK1 or MK2. So "X1 MK1 is HID ... with a dedicated mapping" is **unverified** (a third-party gist exists for HID mappings of X1 MK2 and Z1 for 2.5, which does not answer MK1). What would settle it: the bundled X1 mapping file's header in a 2.5 install, or the mapping forum thread.]**

**F18. MIDI Learn wizard.** Wizard in Preferences > Controllers creates an XML in the user mapping folder; "most controllers still need JS for a complete mapping" ([wiki: mapping file format](https://github.com/mixxxdj/mixxx/wiki/MIDI-Controller-Mapping-File-Format)). X1 MK1 is HID in NI's own mode (Mixxx supports "Traktor Kontrol X1" via HID with a dedicated mapping), so MIDI Learn is irrelevant; what applies is "learn a control by moving it" in Harvesta's HID layer, which Harvesta has already (per user's setup). Beats Traktor: no. Fit partial.

**F19. Mapping sharing.** Two tiers: *Mixxx Certified* (bundled, dev-verified) and *Community* (forum posts; user copies .xml + .js into the user mapping folder, restarts the prefs) ([manual: Controlling Mixxx](https://manual.mixxx.org/2.5/en/chapters/controlling_mixxx)). Each mapping's `info` block carries name, author, description, wiki/forum URLs shown in prefs. For Harvesta (offline, one user) this reduces to: **mapping = one self-describing file, versioned (`schema_version`), with an `info` header, dropped in a folder, listed in the UI with enable/disable.** Skip any sharing site. S.

**F20. Screens.** 2.6 adds screen renderer support for controllers with screens. X1 MK1 has none. Not applicable.

**[VALIDATION F21: partly confirmed.** Mixxx supports both MIDI and HID controllers (manual). HID mappings use a JavaScript packet-parser library, `common-hid-packet-parser.js`, and a separate TypeScript declaration file `hid-controller-api.d.ts` (2.4 developer news, 2024-08-18). The S4 MK3 page confirms a mapping built on HID for buttons, knobs, faders and LEDs, motor jogwheels, and screens over USB bulk, which Mixxx 2.5 does not render (2.6 unreleased adds a screen renderer, #11407). The names "BitVector", "HIDController" and "hid.js" are **unverified**: the old wiki pages that use them (HID mapping format, HID device API) are marked as proposals from the 1.11 era. The advanced-topics manual page gives no HID API. Wiki pages were index pages only for me too.]**

**F21. HID.** Mixxx has a HID backend with JS packet parser (BitVector / HIDController / hid.js) - wiki pages were index-only so internals unverified. S4 MK3 and others use HID. Lesson: HID reports as typed fields parsed in mapping data, not hard-coded - which fits Harvesta's X1 HID layer.

### 3.4 Engine / architecture lessons

**F22. Control-object bus.** Everything - engine state, UI widgets, controllers, keyboard, skins - addresses state through `[Group] item` keys (e.g. `[Channel1] hotcue_3_activate`, `[Master] crossfader`), with a documented control list of hundreds of entries ([manual: controls list](https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls)). Benefits: a mapping can reach anything, tests drive the engine without a UI, skins are just views. Costs: stringly-typed, 20 ms polling-like timers for scripts, and a global lookup. **Rust version:** typed registry (`ControlId` enum + dynamic string alias for scripts), lock-free atomics for realtime reads/writes, change-event channel for LED/UI. Fit good (it matches Harvesta's keyboard/controller/test seam; HV-065's end-to-end headless test is the same idea), M design.

**F23. Skins.** XML skins (Deere, LateNight, Shade, Tango) and an experimental QML UI (`--qml`, PR #13152) in 2.5. Lesson (from the project's own direction): the XML-widget skin system with its own control bindings was a big maintenance cost, and they moved to QML. For Harvesta, a Rust UI toolkit should expose a theme file (colours, row heights, fonts) but not a full layout language. Avoid: user-built skin layouts.

**[VALIDATION F24: one claim wrong.** The 2.5.0 changelog and release post list Compressor, Glitch and the macOS Audio Unit backend; **LV2 is not mentioned in either**, so the report's attribution of LV2 to the 2.5.0 changelog is wrong. Primary source on LV2: the Mixxx 2.2 release post says LV2 is enabled on GNU/Linux and macOS, **not on Windows**, with no plugin GUIs and plugins opt-in in the Effects preferences. A 2024 German review (Bonedo, secondary) says Windows still had no LV2 support at 2.5. I found no primary source that changes this for 2.5 or 2.6, so "no LV2 on Windows" is likely but **not confirmed for 2.5/2.6**. For a Windows user LV2 is no help either way. Also confirmed: 4 effect units (2 shown by default), 3 effects per unit chain, 2.4 added Noise, Pitch Shift, Distortion; 2.6 unreleased adds White Noise, Tremolo, Quick Effects, and stem effects. Audio Units are macOS only. VST is not supported (not mentioned anywhere I read; absence only).]**

**F24. Effects.** Effect chains with 4 units each containing 3 effects (+ metaknobs), built-in effects (2.4 Noise/Pitch Shift/Distortion, 2.5 Compressor/Glitch), LV2 plugins and macOS Audio Units ([2.5.0 changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md)). Traktor has its own FX suite; LV2/plugins in Harvesta is XL with cross-platform pain. Skip for now.

**F25. Audio and latency.** Preferences expose sound API, buffer size, sample rate, per-output routing; `[App]` controls expose audio latency and **overload indicators**, `[Master] latency`. Lesson: expose a live "audio buffer underrun / overload" indicator and counters in the UI - cheap, high-value for a gig laptop. Fit good, S.

**F26. Robustness bugs listed in their changelog** (crash on eject from controller, crash on corrupt Rekordbox PDB, segfault at shutdown from stale controller connection, crash with null track pointer, "event loop took too long" debug log, [changelog](https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md)). Pattern: controller connections and track references outliving the objects they point to. In Rust: use ids/handles and event channels, not shared pointers; add a "slow event loop" watchdog log (PR #12094 idea). Fit good, S.

**F27. Testing approach.** Mixxx has C++ unit tests including controller-engine/script tests and a mapping test harness (general knowledge, unverified here); the benefits are tests that load a mapping and feed fake MIDI/HID to assert LED output. Harvesta should do this for the X1 mapping: record/replay HID packets. Fit good, M.

**F28. Settings/profiles.** A Mixxx "profile" is a directory with config and DB (`--settingsPath`), allowing separate profiles for gig vs practice (general knowledge). Harvesta: `--profile` or a "gig mode" profile with a frozen DB copy so prep experiments cannot damage the gig library. S.

---

## 4. Weaknesses to avoid (from complaints and Mixxx's own history)

1. **Analysis quality**: key ~36% in a 2019 test, 3/4 and psytrance grids wrong, constant-tempo assumption by default. Harvesta must compete with Traktor's analyser, not Mixxx's. Offer a quick manual override + "mark grid correct/locked" (bpm:locked is the Mixxx answer).
2. **Analysis steals CPU and causes audio skips** (the manual itself warns). Pause the analysis queue when decks play.
3. **Traktor library import is the weakest importer**; open wishlist since the Launchpad days for cues/grids.
4. **Controller setups need the right mapping loaded manually** ("Without loading the correct mapping, your controller does not work"); Harvesta should auto-detect X1 and load its mapping.
5. **Duplicates, saved searches and smart crates are absent** from the manual; users have to work around. Provide them.
6. **Rescan does not detect external tag edits.** Show a stale indicator.
7. **Skin/UI variance** (XML to QML migration still experimental); avoid two UI systems.
8. **Mapping quality varies** (certified vs community); X1 has only one device so one first-class mapping wins.
9. **Stringly-typed control keys** produce silent bugs when a name changes (deprecated and removed control lists exist in the manual for that reason). Use typed ids with a compatibility alias table.
10. **[VALIDATION: SUPERSEDED for private builds. The project now accepts GPL code in its private builds, so "do not read Mixxx's code" is no longer a rule there; it still applies to anything public. See the licence cautions at the top.]** **GPL contagion**: do not read Mixxx's code while implementing the same feature; derive from behaviours and manuals above. Safe format knowledge: Rekordbox export/PDB structure and Serato tag/crate formats are third-party formats; learn from format docs (e.g. Deep Symmetry's [crate-digger](https://github.com/Deep-Symmetry/crate-digger) docs, MIT/EPL - check licence before relying), not from Mixxx's importers.

---

## 5. Sources

- Mixxx 2.5 manual: Library - https://manual.mixxx.org/2.5/en/chapters/library
- Mixxx 2.5 manual: DJing with Mixxx (sync, intro/outro, Auto DJ) - https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx
- Mixxx 2.5 manual: Controlling Mixxx - https://manual.mixxx.org/2.5/en/chapters/controlling_mixxx
- Mixxx 2.5 manual: Preferences (TOC only) - https://manual.mixxx.org/2.5/en/chapters/preferences
- Mixxx 2.5 manual: Controls list - https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls
- Wiki: Midi Scripting - https://github.com/mixxxdj/mixxx/wiki/Midi-Scripting
- Wiki: Components JS - https://github.com/mixxxdj/mixxx/wiki/Components-JS
- Wiki: MIDI Controller Mapping File Format - https://github.com/mixxxdj/mixxx/wiki/MIDI-Controller-Mapping-File-Format
- Wiki: Developer Guide (index only) - https://github.com/mixxxdj/mixxx/wiki/Developer-Guide
- 2.5.0 CHANGELOG - https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md
- Mixxx 2.6 beta announcement - https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released
- Unreleased 2.6 CHANGELOG - https://www.github.com/mixxxdj/mixxx/blob/main/CHANGELOG.md
- Traktor cue/grid import wishlist - https://bugs.launchpad.net/bugs/1475416
- r/MIXXX Traktor playlist problem - https://axebps-redlib.hf.space/r/MIXXX/comments/1jax4ck/help_traktor_playlist_not_showing
- Key detection comparison 2020 (Mixxx libKeyFinder note) - https://lr.in.psf.lt/r/DJs/comments/hwlzyt/key_detection_comparison_2020
- r/Beatmatch "Mixxx is the best BPM analyser" - https://lr.us.psf.lt/r/Beatmatch/comments/12rorli/mixxx_is_the_best_bpm_analyser
- DDJ-REV1 manual (settings examples) - https://deploy-preview-874--mixxx-manual.netlify.app/hardware/controllers/pioneer_ddj_rev1
- Controller mapping overview (third party, 2026) - https://linuxdj-project.pages.dev/notes/controller-mapping-clinic-2026-for-mixxx/

---

## Validation pass (2026-11-13)

Checker: independent, web only. Primary sources: Mixxx 2.5 and 2.6 manual, 2.5.0 CHANGELOG, 2.6 manual changelog, Mixxx news posts, wiki, GitHub README and LICENSE, Launchpad bugs. Secondary sources are labelled "(secondary)". Mixxx 2.6 had no final release that I could find (beta May 2025, changelog "Unreleased"); 2.5.6 (27 March 2026) is the latest stable. Items about Traktor, rekordbox and Serato themselves (the "Beats Traktor 4?" column) were out of scope and are **not checked**.

Verdict key: confirmed / corrected / still unverified / wrong.

| # | Claim | Verdict | Source URL | Note |
|---|-------|---------|-----------|------|
| 1 | Licence is GPL-2.0-or-later | corrected | https://github.com/mixxxdj/mixxx/blob/main/README.md | README and LICENSE say GPLv2 only; "or later" is stated by packagers and Wikipedia (secondary), and Debian records show mixed GPL-2 and GPL-2+ files. |
| 2 | Mixxx docs are "CC-BY-SA-ish" | still unverified | https://github.com/mixxxdj/manual | Manual repo shows no licence. CC-BY-SA found only for skin art (Debian, secondary). Settle by asking the project or reading a licence file once one exists. |
| 3 | "Ideas only, never code" for Mixxx | corrected | (project decision, 2026-11) | Superseded for private builds by the GPL decision; still holds for public release. Cautions listed at top of report. |
| 4 | Text search fields list; field:value, quotes, = exact | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 5 | Numeric fields, comparison operators, rating:3-5, added has no ranges | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 6 | bpm: matches half/double; bpm:= exact | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 7 | ~bpm: uses pitch range 8% and BPM search range 75%; ~bpm:100 is 94 to 106 | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Defaults are in Preferences > Library > Track Search. |
| 8 | ~key:c#m finds harmonically compatible keys | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Exists; the exact compatibility rule is not documented (unverified). |
| 9 | duration: formats (2m10, <2:10, >62) | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 10 | "-" negation, genre:"" empty field (also crate), "\|" or uppercase OR, OR binds looser, lowercase or is literal | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | 2.6 unreleased fixes the not operator (#15923). |
| 11 | 2.5 added type, id, BPM filter, OR | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | Not on the manual page; changelog PRs #13338, #13694, #12072, #12061. |
| 12 | bpm:locked is in 2.6 beta | confirmed | https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released | Still unreleased. 2.6 also adds bpm:const, directory, short filter names. |
| 13 | Missing tracks keep cues and grids; custom colour for missing (#12895) | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Changelog confirms #12895 in 2.5.0. |
| 14 | Hide is reversible; Purge removes only DB data, never files | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 15 | Relink / relocate of missing tracks; "fuzzy relocation complaint" | still unverified | https://manual.mixxx.org/2.5/en/chapters/preferences/library | Rescan tries to relocate moved files and Preferences has a relink function (confirmed). The "fuzzy" complaint is unsourced. |
| 16 | History: rename, lock, split, join, export | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Split only splits off the current session; join appends to the previous one. |
| 17 | Analyze view is a work queue with progress | corrected | https://manual.mixxx.org/2.5/en/chapters/library | Manual only gives a CPU and audio-skip warning and "Analyze entire playlist/crate". No queue or progress text. |
| 18 | Export formats m3u, m3u8, pls, txt, csv | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Engine DJ export also exists. |
| 19 | Import external playlists as crates (#11852); batch editor (#12548); star ratings (#12700) | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | All 2.5.0. |
| 20 | No duplicate detection; crates reject duplicates | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 21 | Cover art order and formats | corrected | https://manual.mixxx.org/2.5/en/chapters/library | Full eight-step order now recorded in section 2 item 9. |
| 22 | track_color_next/prev (#13066) | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | Not seen in the controls page (page truncated for me). |
| 23 | Tag writing is opt-in; rescan misses external edits; manual Import/Export file tags | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | |
| 24 | No saved searches or smart crates | confirmed | https://bugs.launchpad.net/bugs/661460 | Manual silent; Serato smart crates unsupported; long-open wishlist. Current GitHub status not checked. |
| 25 | Reads iTunes, Traktor, Rhythmbox, Banshee, Serato, rekordbox | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Also Engine DJ in 2.6 unreleased. |
| 26 | rekordbox import: folders, playlists, grids, hot cues, memory cues, loops from Export-mode drives; corrupt PDB fix 2.4.0 | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Export mode only; extras mapped onto hotcues. |
| 27 | Serato: crates and libraries, not smart crates, waveforms, gain, flips | confirmed | https://manual.mixxx.org/2.5/en/chapters/library | Cues, loops, colour, grids do import (from file tags). |
| 28 | Traktor import is the weakest (no cues or grids) | confirmed | https://bugs.launchpad.net/bugs/1475416 | Wishlist, migrated to GitHub #8158, no activity since 2022. Manual: playlists only. |
| 29 | Reddit report of Traktor playlist crash on macOS | confirmed | https://manual.mixxx.org/2.6/en/chapters/appendix/changelog | Thread not opened; corroborated by the 2.6 fix for sandboxed Traktor collection on macOS (#16205). |
| 30 | 2.6 beta: key column colours, overview waveform column | confirmed | https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released | Unreleased. |
| 31 | Intro/outro: four points; analyser sets first sound and last sound at -60 dBFS | confirmed | https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx | |
| 32 | Auto DJ has four modes (Full Intro+Outro default, Fade At Outro Start, Full Track, Skip Silence) | corrected | https://manual.mixxx.org/2.6/en/chapters/appendix/changelog | Four in 2.5, correct. Fifth mode in unreleased 2.6; markers optional since 2.4.0 (#11830). |
| 33 | 2.4.0 first-sound check; 2.4.2 last-sound fix | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | #4773 and #13545. |
| 34 | "Re-analyse if BPM invalid (2.4.0)" | still unverified | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | Not found (second half of the changelog not read). Settle by searching the 2.4.0 section. |
| 35 | Built-in beat detector is Queen Mary based | still unverified | https://manual.mixxx.org/2.5/en/chapters/preferences/beat_detection | Manual does not name it; only old Launchpad logs do. |
| 36 | Constant tempo default; "Reanalyze (variable BPM)" | confirmed | https://manual.mixxx.org/2.5/en/chapters/preferences/beat_detection | Plus Fast Analysis (first minute only). |
| 37 | Key detection: QM default; libKeyFinder "not in official builds" | corrected | https://mixxx.org/news/2021-04-08-new-in-2-3-keyfinder | QM default is right. KeyFinder is in official Windows and macOS builds since 2.3, opt-in. |
| 38 | Key accuracy about 36% (2019, 12 apps, Mixxx 2.2.1) | still unverified | https://www.digitaldjtips.com/best-dj-key-detection-2020/ | No 2019 comparison found. The known one is bascurtiz 2020 (Reddit); Mixxx not listed in the reposts I could open. Possible mix-up with 1 - 0.8^2 = 36% (my guess). Unsupported; do not quote. |
| 39 | Mixxx misreads 3/4 and psytrance grids | still unverified | https://lr.us.psf.lt/r/Beatmatch/comments/12rorli/mixxx_is_the_best_bpm_analyser | Thread would not open. User anecdote at best. |
| 40 | Undo of last BPM/beat change (#12954) | confirmed | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | beats_undo_adjustment, up to ten states. |
| 41 | beats_set_*, beats_translate, beats_adjust, BPM lock | confirmed | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | bpmlock new in 2.5.0; adjust steps are 0.01 BPM. |
| 42 | Hotcue controls, types hotcue and saved loop, colours, ColorMapper | confirmed | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | |
| 43 | 2.6 beta hotcue drag, swap, reorder, drag to play | confirmed | https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released | |
| 44 | Beatloop anchor (#12745); beatjump falls back to seconds (#12961) | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | |
| 45 | ReplayGain is EBU R128 style | confirmed | https://bugs.launchpad.net/mixxx/+bug/1407010 | (secondary) Launchpad and 2.3.0 source listing: libebur128, -18 LUFS. |
| 46 | Sync: no fixed leader, steady tempo option, explicit leader 2.4.0 (#2768), quantize separate, 2.6 uses current BPM | confirmed | https://manual.mixxx.org/2.5/en/chapters/djing_with_mixxx | |
| 47 | Stems in 2.6 beta, four stems, third-party tools | confirmed | https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released | 2.6 changelog: NI .stem.mp4 via FFmpeg. Unreleased. |
| 48 | JS engine API list (scriptfiles, Script-Binding, makeConnection, softTakeover, timers about 20 ms, scratch, ColorMapper, getSetting) | confirmed | https://github.com/mixxxdj/mixxx/wiki/Midi-Scripting | Page read to about 100k of 124k characters. |
| 49 | JS input handlers (2.5.0) | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | #12781, #13089. |
| 50 | Components-JS: Button, Pot, Encoder, ComponentContainer, shift, sendShifted, Deck | confirmed | https://github.com/mixxxdj/mixxx/wiki/Components-JS | Deck uses deck numbers; groups set later. |
| 51 | EffectUnit is 4 knobs + 4 buttons + dry/wet + focus | corrected | https://github.com/mixxxdj/mixxx/wiki/Components-JS | List shows 3 knobs, 3 enable buttons, dry/wet, focus; the page's intro says 4 and 4. |
| 52 | 2.5 controller settings with bool/int/real/enum and generated GUI | corrected | https://manual.mixxx.org/2.5/en/hardware/controllers/native_instruments_traktor_kontrol_s4_mk3 | Types seen: boolean, numeric with range, list. XML schema names unverified. |
| 53 | 2.6 adds file and colour settings types | confirmed | https://manual.mixxx.org/2.6/en/chapters/appendix/changelog | #13669; plus group box #14324. |
| 54 | Settings used by S4 MK3, Numark Scratch, MIDI for Light, Denon MC7000 | confirmed | https://mixxx.org/news/2024-12-24-mixxx-2_5-released | |
| 55 | DDJ-REV1 "compatibility Auto/Force" setting | still unverified | https://deploy-preview-874--mixxx-manual.netlify.app/hardware/controllers/pioneer_ddj_rev1 | Preview page not opened. |
| 56 | MIDI Learn wizard behaviour | confirmed | https://manual.mixxx.org/2.5/en/chapters/advanced_topics | MIDI only; no shift or platters. |
| 57 | Certified vs community mappings; info block; manual loading steps | confirmed | https://manual.mixxx.org/2.5/en/chapters/controlling_mixxx | |
| 58 | X1 MK1 is HID with a dedicated Mixxx mapping | still unverified | https://manual.mixxx.org/2.5/en/hardware/manuals | X1 is listed (no MK2); its page is a stub. HID or MIDI, MK1 or MK2 not stated. |
| 59 | HID backend with BitVector / HIDController / hid.js | still unverified | https://mixxx.org/news/2024-08-18-controller-api-declartions | HID exists; real names are common-hid-packet-parser.js and hid-controller-api.d.ts. The three named in the report are only in old proposal pages. |
| 60 | Screen support in 2.6 | confirmed | https://manual.mixxx.org/2.6/en/chapters/appendix/changelog | #11407. S4 MK3 screens not rendered in 2.5. |
| 61 | Control bus [Group] item, hundreds of controls | confirmed | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | |
| 62 | QML UI via --qml in 2.5 | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | #13152. A 2026 GSoC report on a QML LateNight skin also exists (secondary). |
| 63 | Effects: 4 units x 3 effects; 2.4 Noise, Pitch Shift, Distortion; 2.5 Compressor, Glitch; AU on macOS | confirmed | https://manual.mixxx.org/2.5/en/chapters/effects | |
| 64 | LV2 plugins listed in the 2.5.0 changelog | wrong | https://mixxx.org/news/2018-12-24-Mixxx-2-2-released | Not in the 2.5.0 changelog or post. LV2 is Linux and macOS only (2.2 post), not Windows; no plugin GUI. 2.5 Windows state from a secondary source only. |
| 65 | Overload indicators and [Master] latency | confirmed | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | [App] audio_latency_overload (resets after 500 ms), _overload_count, audio_latency_usage. |
| 66 | Changelog robustness fixes (eject crash, corrupt PDB, shutdown segfault, null pointer) | confirmed | https://github.com/mixxxdj/mixxx/blob/2.5.0/CHANGELOG.md | "Event loop took too long" log is 2.5.0 (#12094). |
| 67 | --settingsPath gives separate profiles | confirmed | https://manual.mixxx.org/2.3/nl/chapters/appendix/commandline_dev_tools | Seen via a search summary of the 2.3 appendix (secondary read). |
| 68 | Mixxx has unit tests that drive controller scripts with fake MIDI/HID | still unverified | n/a | Not checked. Settle by reading the repo's controller test folder. |
| 69 | "Beats Traktor?" comparisons (no Auto DJ, no beatgrid undo, etc.) | still unverified | n/a | Traktor facts out of scope. |
| 70 | Deep Symmetry crate-digger is MIT/EPL | still unverified | n/a | Not a Mixxx claim; not checked. Report already says check the licence. |
| 71 | 2.6 final notes not found | confirmed | https://mixxx.org/news/archives | News list to 2 Nov 2026 has no 2.6 release; GitHub releases stop at 2.5.6. |

### Recommendations changed by this pass
1. **Licence rule.** "Ideas only, never code" no longer applies to private builds. Mixxx's search parser, mapping-settings loader and importers may be read or reused privately, subject to the cautions at the top (private only, per-file GPL-2-only vs GPL-2+, crate compatibility).
2. **Key detection.** Do not quote 36 percent. If a number is needed, KeyFinder (opt-in in Mixxx) is the better-evidenced detector; QM is the weak default.
3. **Auto DJ.** Idea 5 stands, but markers are optional (fixed-time fallback exists) and a fifth mode is coming; design for both.
4. **Effects.** F24 stays "skip", now with the correct reason: LV2 is not available on Windows in Mixxx, so Mixxx offers no plugin lesson for a Windows build.
5. **X1.** Do not rely on "Mixxx proves X1 MK1 over HID"; the manual page is empty.

### Still unverified, and what would settle each
- Exact ~key: compatibility rule: read the search code or test in a 2.5 install.
- XML names of controller-setting types: PR #11300 or a bundled mapping.
- X1 mapping mode and MK1/MK2: bundled mapping file header or forum thread.
- HID JS API object names: current wiki HID pages or the shipped packet-parser file.
- 36 percent key figure, 3/4 and psytrance claims: original Reddit threads and sheets on a reachable mirror.
- Beat detector library in 2.5/2.6: source or developer statement.
- "Re-analyse if BPM invalid": 2.4.0 changelog section.
- LV2 on Windows in 2.5/2.6: build flags or a primary note.
- Documentation licence; "or later" GPL status per file.
- DDJ-REV1 setting example; controller test harness; Traktor comparisons; crate-digger licence.
