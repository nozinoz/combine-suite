# Feature options to choose from (29 Nov 2026)

From the Feature Lab, for the user. Sources: the public pages of Aural Beat Studio, DropLab, Mixed In Key 12 Pro and Djoid (nothing downloaded, installed or run). The Taktix workstreams, controller roadmap, Traktor mixer layout, waveform touch behaviour and the NightOwl skin/bridge are already in the ROADMAP and are not repeated here.

How to use: reply with ids ("FO-03, FO-07, FO-12"). Part 1 is the only list that needs a choice. Parts 2 and 3 are for information, so nothing already chosen or declined is asked again.

- **Size** is my rough estimate, not a quote: S = days, M = a week or two, L = longer.
- All claims about the four apps are the vendors' own marketing text; none is verified.
- **RULE** marks anything touching the hard rules (music files are never created, edited, retagged, renamed, moved or deleted by Harvesta; Crate only on his explicit choice).
- Ideas only. Never their art, code or assets.

---

## Part 1. New options (19)

### Harvesta 1.x

| ID | Option | From | Depends on | Size |
|---|---|---|---|---|
| FO-01 | **Mashup test on two Stem Decks.** Load two tracks, set each stem's level (vocals, melody, bass, drums), loop a phrase to hear whether the pair works. | Mixed In Key Pro (its Test mashup), Aural Beat Studio (names "mashup ideas", no detail) | Stem Decks and the STEM button (HV-081, HV-122). A saved list of pairings needs FO-03. | M |

### Crate

Djoid is already recorded (28 Nov) as a visual layout and design reference for Crate. Whether any of its views is built as a feature is open, so they appear below.

| ID | Option | From | Depends on | Size |
|---|---|---|---|---|
| FO-02 | **Mashup partner suggestions.** Pick a track, get ranked candidates for the second deck, with stem-aware pairing (for example vocal over instrumental). | Mixed In Key Pro | Related Tracks (V2-013, chosen), stems. | M |
| FO-03 | **Saved mashups list.** Keep a pairing with its phrase loop and stem levels in a "favourite mashups" list. | Mixed In Key Pro | FO-01 or FO-02, shared library (V2-126). | S |
| FO-04 | **Pair audition in Crate.** Hear the join of two tracks at the tempo you will play, before saving the playlist, using two pre-listens. Differs from the declined V2-108, which rehearsed on a spare Harvesta deck. | Mixed In Key Pro (DJ Mix), DropLab | Crate pre-listen (working), beat grids. | M |
| FO-05 | **Graph Playlist view.** The library as a graph, tracks linked by harmony, energy and mood. Hovering a suggestion pre-listens it. | Djoid | Energy (V2-105), key, a mood value (unclear how Djoid gets "emotion"; could be a MyTag, V2-012). | M to L |
| FO-06 | **Scatter Map view.** Every track a point; distance = difference; clusters ("vibe islands"); select a zone to make a playlist. | Djoid | A similarity measure (axes are not stated on Djoid's page); related to V2-121 (similar-by-sound research). | L |
| FO-07 | **Chapter Builder.** Split a set into named chapters (opening, build, peak), each of 3 to 20 tracks by energy, with mood labels; suggest tracks from your library; export each chapter as a crate. | Djoid | Gig plan (V2-116), energy (V2-105), MyTag (V2-012). Export to other apps follows V2-075. **RULE:** writes crates in other apps' libraries, not music files. | M to L |
| FO-08 | **Reorder a playlist to flow.** One press orders an existing playlist by key, BPM and energy. (V2-116's "Fill from rules" picks tracks that flow; this reorders a list you already have.) | Djoid (Magic Sorting) | Key, BPM, energy. | S to M |
| FO-09 | **Auto Group.** Crate proposes crates by similarity (sound, key, energy). | Djoid | Analysis passes (V2-055), similarity measure (as FO-06). Detail page not read. | M |
| FO-10 | **Genre detection from the audio.** Suggest a genre when the tag is empty, never overwriting a hand value. | Djoid | Analysis pass (V2-055). Not found in BACKLOG; online fill (V2-120) is a separate route. | M |
| FO-11 | **Camelot key on the cover art.** Print the key (optionally with energy) on the artwork, in a choice of styles, so it shows on a CDJ-style screen. **RULE: this edits embedded artwork inside the music file.** Harvesta never does this; Crate only on his explicit choice. Variants: (a) only on exported copies, (b) in the file's art, original art kept per the vendor. | Mixed In Key Pro | Crate export (V2-075/V2-077) for (a); the Crate write-on-choice rule (V2-127) for (b). Standing rule on tags: IR-004. | S to M |
| FO-12 | **Notes pinned to a point in a track.** Free-text notes at a spot on the waveform (for example "bass drop, mix out here"), shown in Harvesta too. | DropLab (timeline notes) | Named cues (workstream 1) cover names but not free text; whether they would cover this is unclear. Shared library. | S |

### Later / V2

| ID | Option | From | Depends on | Size |
|---|---|---|---|---|
| FO-13 | **Chord-progression view.** Compare two tracks' chord pace, list common progressions with counts, export as MIDI. | Mixed In Key Pro | A chord analysis pass (not in the plan). **RULE:** writes a new MIDI file, not a music file. | L |
| FO-14 | **Timeline mix view.** Tracks dropped on a beat-synced timeline, auto lanes with crossfades, try different mix-in/mix-out points. | DropLab | Grids (V2-036), mix points (V2-033). Related: V2-110 (re-mixable session) and Forage's arrangement (V2-122). Declined V2-106 was a different idea. | L |
| FO-15 | **Transition presets and drawn curves.** Reusable crossfade shapes plus multi-point curves for volume, EQ and effects. | DropLab | FO-14. | M |
| FO-16 | **Edits that keep later transitions intact.** Insert, move or remove a track and the later transitions stay as built; the same for reordering a setlist. | DropLab | FO-14. | M |
| FO-17 | **Level-match across a mix.** LUFS auto-gain and peak metering across all tracks of a rendered mix. | DropLab | FO-14. Per-track auto-gain already exists (HV-105). | S to M |
| FO-18 | **Stem sample library with slice, loop and group.** Keep pieces of stems as samples; slice and loop them with their FX and curves attached. | DropLab | Stems, Loop Deck (HV-156), Forage (V2-122) overlap. **RULE:** creates new audio files in Combine's own folder only. | L |
| FO-19 | **Warped video export.** Export a video (for example visuals) stretched to a corrected beat grid. | Aural Beat Studio | Unclear: the README does not say what video is warped. The audio half is already V2-037. | unclear |

---

## Part 2. Already decided or already a row (no choice needed)

| Idea (source) | Where it already lives |
|---|---|
| Next-track suggestions by key and energy; "Matching Tracks" (Mixed In Key Dynamic Playlist, Djoid) | V2-013 Related Tracks (chosen); Harvesta "Mixed with" lists (HV-128) |
| Energy per track and along the track; energy line over a whole event (Mixed In Key, Djoid, DropLab) | V2-105, V2-135, V2-116 (all chosen) |
| Key, tempo, energy, cues across the whole library; one "get it ready" pass (Aural Beat Studio, Mixed In Key Standard) | V2-055, V2-078, V2-105; tempo/key quality HV-101, HV-102 |
| Even beat grid and warped audio export (Aural Beat Studio) | V2-037 beat normalisation, V2-036 grid overhaul, V2-133 (all chosen); Harvesta side HV-123 dynamic grid |
| Adaptable grid for long files and drifting tempo (DropLab) | HV-123, V2-036 |
| One-press key match (Mixed In Key tools) | HV-129 (done) |
| Smart playlists and "Fill from rules" (partly Djoid's Auto Group and Magic Sorting) | V2-011, V2-116 |
| Vocal regions to avoid clashes (Mixed In Key stems) | V2-084 |
| Cue points set automatically (Djoid) | V2-032 (parked) |
| Online matches and store suggestions: Beatport Discovery (Djoid) | V2-120, V2-117, V2-118, V2-121 research |
| Import from and export to other DJ apps (Djoid) | V2-019, V2-075, V2-127 |
| Two decks with EQ and stems (Aural Beat Studio, Mixed In Key) | Stem Decks HV-081, HV-122; stem performance tools (workstream 4) |
| Named cues and sections (DropLab notes, partly) | Taktix workstream 1 |
| Per-track loudness target (DropLab) | HV-105 (auto-gain true peak), IR-210 Enhance (workstream 5) |
| Re-mixable post-gig session (DropLab, partly) | V2-110, V2-122 |
| Djoid's dark look with one accent colour | Not taken: his own direction is the grey, clean look (IR-236) |

## Part 3. Declined earlier by the user (shown so nothing is offered twice)

| Row | What it was | Related new option |
|---|---|---|
| V2-106 set arc planner (standalone) | Timeline of tempo, key, energy for one playlist; folded into V2-116 only | FO-05 and FO-07 are different views; FO-14 is a mixing timeline |
| V2-107 transition marks | Mark a pair worked/didn't | none |
| V2-108 transition rehearsal on a spare deck | Rehearse the next blend on a Harvesta deck | FO-04 is a Crate-side audition; the user decides whether it is too close |
| V2-043 Auto DJ, V2-045 practice mode | rejected | none |
| V2-138 artwork grid | Artwork only in the single-track view | Djoid's record-grid browse is not listed as an option for this reason |
| V2-031 automatic phrase detection | rejected | none |

## Part 4. Could not pin down

- **Aural Beat Studio:** the README gives three workspaces and no detail; no build released. How warp markers, video export and "mashup ideas" work is unclear.
- **Mixed In Key Pro:** no price shown. The page has no "handoff preview"; the closest is DJ Mix's transition listening. Stem export and drag-out to other apps are listed; whether Crate or Harvesta want it is not covered by any row I found.
- **DropLab:** docs, changelog and EULA pages not read. $89 one-time (Black Friday $63 may have ended); Windows and Mac.
- **Djoid:** Scatter Map axes and filters not stated; the 3 to 20 range and crate export appear only on the homepage; supported operating systems not read; how "emotion" is measured is not stated; Magic Sorting, Auto Group and Genre Detection detail pages not read. EUR 99 per year.
- **Not checked:** whether Harvesta already shows LUFS on the master or recorder, and how much of the "Enhance" workstream (5) overlaps FO-17.
