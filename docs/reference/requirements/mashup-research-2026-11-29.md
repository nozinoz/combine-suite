# Mashup research and workflow models for Crate (29 Nov 2026)

Feature Lab, for Strategy and the user. Public pages only; nothing downloaded, installed or run; facts paraphrased, no code. Vendor and third-party claims are not verified; where a source was a search snippet or a forum, it says so. Some pages were only partly read; gaps are listed per tool.

**The user's model (29 Nov, on the Mashup board):** mashups are made in pre-production, DAW-like. Layer two or more tracks and their stems on lanes; turn them on and off; trim, loop, copy; take segments and repeat them; rearrange into a new song. He did not see how the Mashup board presented or controlled that.

---

## 1. How other tools handle mashups

| Tool | Arrangement model | Stems | Key / tempo | Output |
|---|---|---|---|---|
| **Mixed In Key Pro (Mashup Mode)** | Two decks, loops, cue points, saved "Favorite Mashups". **No timeline, clips or lanes.** Arranging is left to a DAW. | 4 per deck (vocals, melody, bass, drums), each with a level; acapella/instrumental switch. Where stems are made: not stated. | Key change per track, per-deck tempo, master tempo; suggestions refresh when key changes. Auto key-match: only a reviewer's wish. | Export full track, instrumental, acapella or stems (original key, or changed key with edits); drag a stem into another app. Formats unstated. Prep in MIK, play in Serato, rekordbox, Traktor, VirtualDJ, Denon, Ableton, DJ.Studio. |
| **DJ.Studio** | **One timeline per project**; tracks along it, transitions in sections; phrase lengths 4/8/16/32 bars. Not a live tool. | Right-click a track to split (extension, runs in the desktop app): drums, bass, melody, vocals as **separate lanes with mute, solo, volume automation**. Stems can be saved individually. | Analysed on add; "Harmonize" orders selected tracks by BPM and key. Suggested pitch shift for a vocal in a different key (accept or adjust). Per-clip vs global handling: not documented. | One rendered file (MP3 320, WAV, FLAC; optional per-track split, CUE sheet); video; M3U8/CSV playlists; **export to rekordbox, Serato, VirtualDJ, djay Pro, Engine DJ, Traktor** as crates of track copies with cues, loops, edits and stem changes; Ableton `.als`; Mixcloud. |
| **Serato Studio** | **Scenes** (looping sections of decks, pads, sequencer) arranged in **Song View**; Audio Tracks with 8 clip slots; clips can be dragged, resized, copied. Sample Deck chops up to 16 sections. | 4 (acapella, melody, bass, drums), separated in real time in the Sample Deck; per-stem level, automatable; mute unclear. | Project BPM and key drive everything; each chop/clip can override (own stretch, key shift, gain, EQ, filter, FX). | WAV or MP3: Export Master (mixdown) or Export Stems (one file per deck). No direct send of a mashup into Serato DJ described. |
| **Ableton Live (12.3+, Suite)** | **Session View** grid (clips in tracks, scenes as rows) and **Arrangement View** (linear timeline, track lanes, loop brace); Arrangement Record turns a Session performance into a timeline. | "Separate Stems to New Audio Tracks": vocals, drums, bass, others; each a clip on its own track in a group; local, no internet; saved in the project. | Warp markers pin beats to the grid; auto tempo detection; warp modes; per-clip transpose; a "lead" clip sets project tempo. No automatic key detection seen. Mashup recipe only from old forum threads. | DAW export/render (not read). |
| **Traktor Pro 4** | **Stem Deck:** one track as four stems, no arrangement. **Remix Deck:** 64 samples on pages of 16 cells, quantised triggers. | Per stem: volume, mute, filter, FX send. Loading stems into Remix Decks: no official statement found. | Remix Deck follows Tempo Master; each slot has key lock. Stem Deck key behaviour: not read. | Capture a loop into a cell; Remix Sets saved and exported. Live use. |
| **rekordbox** | None found for stems; live part muting. | 3 parts (vocal, drums, inst; a 4th reported by a third party): Active Part mute/solo, Part ISO volume, Part FX. | Track Suggestion and Related Tracks (rule-based on BPM, key, genre). | Export of separated audio: not found. |
| **VirtualDJ** | Pads and sampler banks; no timeline. | Stems 2.0: vocals, instruments, drums, bass; mute per stem; StemSwap sampler captures stems from a playing track and lays them over another (the matching stem underneath mutes). | Key/BPM handling of those samples: not found. | Live; render of mashups: not found. |
| **Mixxx** | None (decks, samplers). | Plays pre-made NI stem files; per-stem volume, mute, effects; cannot make stems itself. | Not addressed for stems. | Not addressed. |
| **Dedicated and DAW tools** (all from search snippets) | Fadr: stems from several songs in one remix project (clip-timeline depth not confirmed). Moises: multitrack mixer, no arrangement. BandLab, Logic Pro, FL Studio: ordinary DAW timelines with clips, cut, copy, loop. djay: decks, sampler, Automix. | 4 stems typical; more stems or better quality behind paid tiers. | **Fadr** stores key and tempo per stem and shifts every stem live to a chosen target key and BPM (clearest automatic match found). DAWs: manual. | Fadr MP3 free, WAV paid; DAWs: normal export. |

Not found: Mixonset, MashupMaker, a stand-alone "Mashup" app from Mixed In Key (an older separate Mashup app exists; third-party summary only: first song sets master tempo, others stretched to it). LALAL.AI has a mashup how-to; only its title was seen.

### Patterns across the tools

1. **Two families.** Deck/pad tools (Mixed In Key, Traktor, rekordbox, VirtualDJ, Mixxx, djay) audition and perform; **only timeline or scene tools (DJ.Studio, Serato Studio, Ableton, DAWs) support trim, loop, copy and rearrange.** The user's description is the second family.
2. **Stems are the unit.** One track becomes about four lanes or channels; mute/solo/level per stem is universal; automation of those levels is in the timeline tools.
3. **Project tempo and key, with per-clip override** (Serato Studio, Ableton, Fadr). Analysis on import; key shift suggested or manual.
4. **Output is rendering.** The mashup leaves as a rendered file, stems, or a crate of track copies. DJ.Studio carries edits and stem changes into DJ-software exports; Mixed In Key exports stems for use elsewhere.
5. **Audition before arranging.** Mixed In Key's pair + loop + test step feeds a later arranging step in a DAW; DJ.Studio and Serato Studio put audition and arrangement in one place.
6. **Gaps in public information:** export formats and key-shift range (Mixed In Key); how DJ.Studio warps; whether stem edits survive every export; mute behaviour of Serato Studio stems.

## 2. What Crate already has that a mashup page would sit on

From the Crate window brief and BACKLOG-v2 (no change proposed here):

- **Editor** (floating window over a dimmed library): one waveform block (whole-track strip, zoomed view, **four stem lanes**), per-stem channel strips (M/S, HP/LP/Gate/Level), tabs (Track info, Beat grid, Cue points, Loops/trim/gain, Stems, Format), and a separate **Edit audio mode** (selection, effects, history; Save as new file, or replace with backup kept).
- **Stems** made only on request (never automatic); stem arrangement and curated versions are Taktix workstream 2 (IR-232); Forage (V2-122) is the beat-making studio with song arrangement; Beat normalisation (V2-037) already renders a new file in Combine's own folder, never touching the original.
- **One shared library** with Harvesta: a rendered mashup could appear as an ordinary track in both.
- **Rules:** music files are never changed by Harvesta; Crate writes into a file only on his explicit choice. A rendered mashup is a **new file in Crate's own folder** (linked "made from" its sources), like the Format tab's "saved as new file".

## 3. Three workflow models for Crate's mashup page

All three produce a **new rendered track** and leave the sources untouched. Differences are in how the user builds it. Not ranked; sizes are Feature Lab estimates (S = days, M = a week or two, L = longer).

### Model A: Lanes timeline (a small DAW page)

A mashup project with a **timeline**. Each source track brings a group of four stem lanes (vocals, melody/other, bass, drums), colour-coded per track. The user:
- drags tracks from the library onto the timeline (or "start from this track" and add partners);
- toggles lanes on/off (mute/solo), sets levels, draws level/filter automation;
- **trims, splits, loops, copies and repeats segments** on the lanes, snapping to bars/beats; rearranges clips to build a new song;
- sets a project tempo and key; each clip can override (stretch, key shift), with a suggested shift when keys differ;
- hears it through pre-listen, then **Render** to a new file.

Like: DJ.Studio's timeline and stem lanes, Ableton Arrangement, Serato Studio's Audio Tracks. Fits Crate: lanes reuse the Editor's stem-lane widgets; project, clips and automation are new; renders through the V2-037 stretch engine. **Size L.** Depends on stems (V2-074), grid and warp (V2-036/V2-037), project file format, pre-listen. Open: how many tracks at once (performance on the minimum-spec laptop).

### Model B: Scenes and clip grid

A **grid of clips** (Serato Studio, Ableton Session, Traktor Remix Deck): the user cuts a track into sections (by cues, phrase or slicer), each section a pad; sections from different tracks/stems are launched together as a **Scene** (a looping combination), and Scenes are arranged in order into a song strip. Mute/level per stem per clip; project tempo/key with per-clip override.

Fits Crate: sections come from Crate's cue points, loops and key points (workstream 1); less timeline editing, more "try combinations, then order them". **Size L.** Depends on cues/sections, stems, project tempo/key, pre-listen. Open: whether scenes can be played live from Harvesta (unclear in the sources too).

### Model C: Mashup mode in the Editor (two sources, one set of lanes)

Extend the Editor rather than add a page: the existing Edit audio mode gains **a second (or third) source track**, shown as extra stem lanes under the first. The user cuts, copies, loops and mutes on those lanes inside the waveform block, using the Editor's selection, history and effects. Start from the current track: "Add partner" opens the partner list (FO-02) and a Test (pair + loop) step as in Mixed In Key. Result saved through the Editor's Save (new file linked "made from", or replace with backup).

Fits Crate: reuses the Editor's lanes, selection, history and Format; the mashup is an arrangement inside the one editor window the user already approved. Less new UI than A or B, but a simpler arrangement model (a longer waveform with extra lanes, no separate project). **Size M to L.** Depends on the Editor, stems, FO-02 for suggestions. Open: whether the Editor's single-track design stretches to multi-track arrangement without becoming a separate page anyway.

### Comparison

| | A: Lanes timeline | B: Scenes and clips | C: Editor mashup mode |
|---|---|---|---|
| Layer two or more tracks and stems on lanes | yes, lanes per track | by stem per clip | yes, extra lanes under the first |
| On/off per stem | yes, with automation | yes per clip | yes |
| Trim, loop, copy, repeat segments | yes, on the timeline | cut into sections, repeat by scene | yes, Editor selection tools |
| Rearrange into a new song | free timeline | order scenes | edit one long waveform |
| New UI needed | a page and a project format | a page, a grid, a scene strip | extra lanes in the Editor |
| Closest tools | DJ.Studio, Ableton Arrangement | Serato Studio, Ableton Session | none exactly; Editor reuse |
| Size | L | L | M to L |

## 4. Output and use in a set (all models)

- **Render to a new track** in Crate's folder, linked to its sources; appears in the shared library, so Harvesta plays it like any track (as with the V2-037 rendered normalisation). Originals untouched.
- **Open questions for the user:** (a) rendered file only, or also stems out (as Mixed In Key and Serato Studio offer); (b) save the project so it can be reopened and changed (Models A and B), or only the render; (c) export to other DJ software as a crate with the rendered track (as DJ.Studio does); (d) whether a live "mashup played from stems in Harvesta" (without rendering) is wanted at all; none of the Mashup-board options assumed it.

## 5. Not found / unclear

- Mixed In Key export formats, key-shift range, where stems are made; whether a mashup can leave as one mixed file.
- DJ.Studio warping and key-shift mechanics; per-clip vs global; export pricing tiers.
- Serato Studio stem mute behaviour; Studio-to-Serato-DJ handoff.
- Traktor: stems into Remix Decks (conflicting old sources); Stem Deck key lock.
- rekordbox: any export of separated audio; official Related Tracks definition.
- VirtualDJ: key/BPM of StemSwap samples; render of mashups.
- Mixxx: sync and key lock on stems.
- Ableton: launch quantisation, export dialog. Fadr: whether it is a full clip timeline.
