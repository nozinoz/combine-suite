# Choice sheet (29 Nov 2026)

One sheet for the user to choose from: the feature options (FO-01..19, full text in `feature-options-2026-11-29.md`) and the trace audit's open items (TA-01..22, full text in `reference\audit\trace-audit-gaps-2026-11-29.md`). Each item keeps its own id. Reply with ids. Nothing here is decided or recommended; sizes are Feature Lab estimates (S = days, M = a week or two, L = longer; TA items have none).

Marks: **[1.1.2?]** = the audit's 1.1.2 candidates (TA-01..05). **RULE** = touches the music-file hard rule (Harvesta never changes a music file; Crate only on his explicit choice). **See** = the same subject appears in the other list or in an earlier decision.

---

## 1. Harvesta 1.1.2

The audit's candidates. All Harvesta, all asked by him earlier.

| ID | Item | Open question for him |
|---|---|---|
| TA-01 **[1.1.2?]** | "Harvesta PRO" still appears in 1.1.1 (crash header, power-mode file, health log, exe name and version info, installer product name, exported collection XML, harvesta_pro.exe). He said "drop" on 18 Nov; HV-187 said done in 1.1.0; row HV-300 reopened. | Do the exported XML names stay for import compatibility? Is the exe rename (with updater continuity) in 1.1.2? |
| TA-02 **[1.1.2?]** | A black cmd window appears constantly and won't close, on all laptops (his words, 16 Nov). Row HV-301, proposed, not built. | In 1.1.2 or later? |
| TA-03 **[1.1.2?]** | Channel LEDs stay lit all the way up when the fader is down (his words, 28 Nov). HV-302 wants the LEDs to fall with the fader in both meter modes. **Conflict:** HV-292 sets the default meter to pre-fader, and a pre-fader meter does not fall with the fader. | Which behaviour should the default LEDs follow? |
| TA-04 **[1.1.2?]** | CUE/MIX knob report (his words, 8 Nov): isolate cue, isolate master, or blend. The knob exists in 1.1.1 but no row records his report or a test of full cue / full master / blend. | Confirm by test, or add a one-line note? |
| TA-05 **[1.1.2?]** | "Forget the Truant song" (his words, 8 Nov) is not recorded; HV-049 still says "relink or drop it". Record only; no music file touched. | Record it as dropped? |

## 2. Harvesta 1.2

| ID | Item | From | Depends on | Size |
|---|---|---|---|---|
| FO-01 | **Mashup test on two Stem Decks.** Set each stem's level, loop a phrase to hear whether a pair works. | Mixed In Key Pro | HV-081, HV-122; saved pairings need FO-03 | M |

(Version is the user's to set; FO-01 is Harvesta-side and not tied to 1.2 by any decision.)

## 3. Crate

| ID | Item | From / depends on | Size |
|---|---|---|---|
| FO-02 | **Mashup partner suggestions.** Pick a track, get ranked candidates for the second deck, stem-aware. | Mixed In Key Pro. V2-013 (chosen), stems. | M |
| FO-03 | **Saved mashups list** (pairing, phrase loop, stem levels). | Mixed In Key Pro. FO-01 or FO-02, shared library. | S |
| FO-04 | **Pair audition in Crate** at the playing tempo, using two pre-listens. Near the declined V2-108 (spare Harvesta deck). | Mixed In Key Pro, DropLab. Crate pre-listen, grids. | M |
| FO-05 | **Graph Playlist view:** library as a graph linked by harmony, energy, mood; hover to pre-listen. | Djoid (already a design reference for Crate, 28 Nov). V2-105, key, a mood value. | M to L |
| FO-06 | **Scatter Map view:** tracks as points, distance = difference, select a zone to make a playlist. | Djoid. A similarity measure; V2-121. | L |
| FO-07 | **Chapter Builder:** a set split into named chapters of 3 to 20 tracks by energy, mood labels, suggestions, export each as a crate. **RULE:** writes crates in other apps' libraries, not music files. | Djoid. V2-116, V2-105, V2-012, V2-075. | M to L |
| FO-08 | **Reorder a playlist to flow** by key, BPM and energy. | Djoid (Magic Sorting). Key, BPM, energy. | S to M |
| FO-09 | **Auto Group:** Crate proposes crates by similarity. | Djoid. V2-055, similarity measure. | M |
| FO-10 | **Genre detection from the audio**, never overwriting a hand value. | Djoid. V2-055. | M |
| FO-11 | **Camelot key on the cover art** (optionally with energy). **RULE: edits artwork embedded in the music file.** Harvesta never; Crate only on his explicit choice. Variant (a): exported copies only; (b): in the file's art. | Mixed In Key Pro. V2-075/V2-077 for (a); V2-127 for (b). | S to M |
| FO-12 | **Notes pinned to a point in a track**, shown in Harvesta too. **See** the Taktix named cues (workstream 1, TA-12): names are covered, free text may not be. | DropLab. Shared library. | S |
| TA-09 | Photon "Option 2" (22 Nov): fast model for live stem decode; "long term stems integrate Photon into the crate tool." Not written in HV-191 or V2-074. Photon models load only in iZotope's own app. | Audit: Crate / stems | — |
| TA-10 | StemWave and ScratchWave ideas ("ingest, analyse, validate then recommend"; waveforms as options) never logged. He said on 23 Nov to drop the research and pass it to v2.0. Open: log as parked with his "drop" noted. | Audit: Crate / V2 | — |
| TA-12 | Taktix workstreams 1 and 2 (section detection, named cues, auto cue, "make it mixable") have no build-ready V2 row or acceptance test; IR-211, IR-224, IR-232 are "documented" only. **See** FO-12. | Audit: Crate | — |
| TA-13 | Crate Enhance and "DJ edit" (re-engineering, remastering, saved as the DJ edit) has no V2 row; IR-210, IR-214 documented only; HV-293 covers only the Harvesta tab. **See** FO-17 (mix-wide loudness) and workstream 5. | Audit: Crate | — |

## 4. Later / V2

| ID | Item | From / depends on | Size |
|---|---|---|---|
| FO-13 | **Chord-progression view:** compare two tracks' chord pace, common progressions with counts, MIDI export. **RULE:** writes a new MIDI file, not a music file. | Mixed In Key Pro. A chord analysis pass (not in the plan). | L |
| FO-14 | **Timeline mix view:** beat-synced timeline, auto lanes with crossfades, try mix-in/out points. Related: V2-110, V2-122. | DropLab. V2-036, V2-033. | L |
| FO-15 | **Transition presets and drawn curves** (volume, EQ, effects). | DropLab. FO-14. | M |
| FO-16 | **Edits that keep later transitions intact** (insert, move, remove a track). | DropLab. FO-14. | M |
| FO-17 | **Level-match across a mix:** LUFS auto-gain and peak metering over a rendered mix. **See** TA-13 (Enhance) and HV-105. | DropLab. FO-14. | S to M |
| FO-18 | **Stem sample library with slice, loop, group** (FX attached). Overlaps Loop Deck (HV-156) and Forage (V2-122). **RULE:** new audio files in Combine's own folder only. | DropLab. | L |
| FO-19 | **Warped video export.** Unclear what video is warped (the audio half is already V2-037). | Aural Beat Studio. | unclear |
| TA-06 | Release-page tone rule not recorded (his words, 16 Nov: use the rekordbox and Traktor product pages' "same language tone, same phrases"). | Audit: release page | — |
| TA-07 | Release-page feature table differs from his three columns (beyond Traktor; from Mixxx/Pioneer/rekordbox/Serato; AI, scripting, MCP server). Delivered: Perform / Prepare and organise / Connect, control and extend; no MCP or AI entry. | Audit: release page. Open: is the regrouped table acceptable? | — |
| TA-08 | thedjtoolbox: he asked what to borrow; 13 ideas sit only in the research note, only stems reached HV-142 and the register (examples: Pocket Crates, mastering advisor, spectral repeat finder, clean-preview stem swap). Feature Lab can log them in the ideas register. | Audit: ideas | — |

## 5. Records and process

Records (no product change):

| ID | Item | Open question |
|---|---|---|
| TA-11 | SooperLooper permission (24 Nov: "Yes to both. I also permit you downloading to Inspect/use the code") is in no ROADMAP, BACKLOG or memory line; "both" names no options. | Which two things did "both" mean? |
| TA-14 | Unclear ask, 3 Nov: "for our situation we dont need AI. Im happy with a guestimate preset or some options." Feature not named. | Which feature did he mean, or close as no action? |
| TA-15 | HV-279 carries stale text ("tip 92454913, not published" beside "published v1.1.1"). Edit only. | None |
| TA-16 | (a) 13 Nov list: items 3 to 5 not checked against rows. (b) "Is that the best CDJ-3000 emulator? any other repos?" may be unanswered. | Both small; finish or close? |
| TA-22 | Quotes traced (note). He is asked: is the "plays the full mix at once, its stems are made straight away" rule (BACKLOG 216) his? Were the five 13 Nov lines (BACKLOG-v2 102, 104, 114; BACKLOG-v3 46) his or his friend's? | Two confirmations |

Process (how asks are logged and relayed):

| ID | Item |
|---|---|
| TA-17 | Relayed sitting notes lose their source; one-line source tag (sheet file, date) on each such quote. |
| TA-18 | Quote marks used for non-quotes; one convention (his typed words in quotes; summaries marked "his meaning, not verbatim"). |
| TA-19 | Reported symptoms stored as "verification" or layout rows; a bug he types gets its own row with his words first. |
| TA-20 | Done status not tied to a commit or tag; "released" should name the tag and commit checked. |
| TA-21 | Commit 92454913 cites HV-277 where the row is HV-279; check ids against BACKLOG before writing a commit message. |

---

## Cross-references and overlaps

| Items | Link |
|---|---|
| TA-03 and HV-292 | Direct conflict: LEDs fall with the fader (HV-302) vs pre-fader meter default (HV-292). |
| FO-12 and TA-12 | Notes at a point vs Taktix named cues and sections (workstream 1). |
| FO-17 and TA-13 | Mix-wide level-match vs Crate Enhance / DJ edit loudness target (IR-210). |
| FO-18 and TA-10 | Stem sample library vs StemWave/ScratchWave ideas (both stem-sample themes; TA-10 was told to drop). |
| FO-01, FO-02 and TA-09 | All depend on how stems are produced in Crate and Harvesta (Photon note in TA-09). |
| FO-05..FO-07 and TA-08 | Library-view ideas from Djoid vs thedjtoolbox's Pocket Crates; both feed Crate's design. |

No item is duplicated across the two lists; the table above is the only place they meet.

## Counts

FO 19 (Harvesta: 1, Crate: 11, later: 7). TA 22 (1.1.2 = TA-01..05; Crate = TA-09, 10, 12, 13; later = TA-06, 07, 08; records = TA-11, 14, 15, 16, 22; process = TA-17..21). Total 41 items.
