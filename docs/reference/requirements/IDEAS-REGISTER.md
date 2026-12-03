# Combine Pro: the ideas register

V2 planning, 13 Nov 2026. Names as in [NAMES-v2.md](NAMES-v2.md). This is the working list of every idea the nine research reports (and the controller-cues design study) offer that is better than what the plan has, or that the plan lacks. The planning works from this file.

## 1. The instruction and the rules

The owner, verbatim (13 Nov): "for every tool that we analyze, if there is a way of working that is better than the solution that we have currently, then I'd want you to incorporate those ideas ... we want to build something that is best of breed, not only in visual interface, in architecture, in protocols and technologies, but also in ways of working and approaches. So user experience is also a key element. Bring those good ideas home for us."

Rules used here:

1. **Ideas and documented behaviour only.** Never another product's code, artwork or exact screens. Facts about formats and protocols come from documentation, not from copying.
2. **An idea that refines an item already chosen is written into that item.** Section 3 gives the exact sentences to add, grouped by backlog ID.
3. **An idea that would be a new feature is a candidate for the owner to choose.** Section 4 gives each as a proposed backlog row. Nothing in section 4 is chosen.
4. **Trust the validated version of each claim.** Where a validation pass corrected a statement or could not verify it, this file uses the corrected fact. Ideas that rest only on a wrong or unverified claim are listed in section 7, not brought home.
5. **Already in the plan means one line.** Ideas the plan fully has are marked "yes" and kept short.

Source key (all in `reference/research/v2/`): **rekordbox** = rekordbox.md; **Serato** = serato.md; **Mixxx** = mixxx.md; **FreeDJ** = freedj-3000.md; **managers** = app-managers.md; **standards** = open-plugin-standards.md; **bridging** = bridging-closed-apps.md; **cues** = dj-cue-storage.md; **sync survey** = low-latency-sync-survey.md; **trellis study** = controller-cues-design.md. "s3.1" means section 3.1 of that report; "V#12" means row 12 of its validation table.

Confidence words: **confirmed in validation** (a primary source was read in the validation pass); **secondary source** (forum, press, vendor claim, or the author's own numbers); **idea of ours prompted by the tool** (the tool shows a problem or pattern; the answer is our own design and needs checking).

Kinds: UX = user experience; WoW = way of working; ARCH = architecture; TECH = protocol or technology; AVOID = thing to avoid.

---

## 2. The ideas, one table per tool

### 2.1 rekordbox (AlphaTheta)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-001 | Related Tracks is built from conditions the user makes: tempo, key, genre, rating, MyTag, "matching" two loaded tracks. The user picks the search target (folder or playlist) and the base (selected row, master deck or a chosen deck). Results are ranked and shown in a Rank column. Conditions can sit in folders. | The V2-013 row still describes three fixed lists. The real design is more flexible and fits our own search grammar. | UX | V2-013 (parked) | partly (V2-013 carries a validation note; its description is not rewritten) | confirmed in validation | rekordbox s1 item 1, s3.1; V#2 to 5 |
| IR-002 | Add era (release year range), label, composer and remixer as Related Tracks conditions. They are plain library comparisons, so they work offline. | Cheap extra answers to "what next?" in a 3-hour set. | UX | V2-013 | no | confirmed in validation (the features exist; offline behaviour is our assumption from local data) | rekordbox s3.1 (Track Suggestion), V#8 |
| IR-003 | MyTag: renamable tag groups, unlimited tags, several per track, filter with match-all or match-any, and BPM and key filters that follow the master deck. | This is the shape V2-012 already asks for. | UX | V2-012 | yes (V2-012) | confirmed in validation | rekordbox s1 item 2, V#10, V#11 |
| IR-004 | rekordbox can copy MyTag text into the Comments column and write the detected key into the file tag. We do not. | It shows the temptation to write back into files. Our rule stays. | AVOID | Standing rule | yes (never write tags) | confirmed in validation | rekordbox V#58, corrections 10 |
| IR-005 | Rule playlists: use rekordbox's eleven operators as the minimum set: equals, not equal, greater, less, contains, does not contain, starts with, ends with, is in the range, is in the last, is not in the last. rekordbox allows only one flat "match all or match any" list. Our nested groups are therefore a real edge, not catch-up. | V2-011 promises nesting but names no operator set. | UX | V2-011 | partly | confirmed in validation | rekordbox s3.1 Intelligent Playlists; V#13 to 15 |
| IR-006 | Played tracks are coloured in the track list, with a reset. Serato 5.0 adds "Reset Played Tracks" and a "keep tracks in Prepare after they are played" option. | Cheap and useful in a long set. V2-014's "drops each track once played" is our own design (the rekordbox claim for it is unverified); colouring is the confirmed version. | UX | V2-014 | partly | confirmed in validation | rekordbox s3.1 Palette, V#21; Serato s3.1 B and C |
| IR-007 | Palette playlists: up to four pinned playlists with a bank switch, plus up to eight shortcuts to folders or playlists above the tree. | Quick access with a mouse or touch while the hands are on the X1s. The number of banks is unverified; do not promise three. | UX | V2-014 | yes (V2-014) | confirmed in validation (banks count unverified) | rekordbox s3.1 Palette, V#18, V#19 |
| IR-008 | Phrase editing tools: drag a boundary to move it (dragging past another phrase joins them), cut a phrase in two, change a phrase's type from a list, clear all (the Intro stays), coloured blocks under the waveform, and fill-in detection at the end of sections. | V2-030 (manual labels) names no editing tools. These five are enough for a good manual editor. | UX | V2-030 (parked) | partly | confirmed in validation | rekordbox s3.2; V#33 |
| IR-009 | One uniform, user-editable label set for sections. Do not tie labels to a hidden "mood" the user cannot change. | Avoids a known complaint. The mood gating itself is unverified (user reports only), so this is a safe rule, not a proven fault. | AVOID | V2-030 | yes (V2-030) | secondary source | rekordbox s4, V#32, V#35 |
| IR-010 | Analysis is chosen per data type (grid, key, phrase, vocal), and re-analysis never overwrites what the user has edited. rekordbox re-analysis wipes phrase edits. Serato re-analysis overwrites a manual key and grid, and skips only locked files. Mixxx has a BPM lock. | Protects hours of grid and phrase work. No such rule exists in V2-036 or V2-055. | WoW | V2-055, V2-036 | no | confirmed in validation | rekordbox s3.1 Batch analysis, V#29, V#33; Serato s3.2 C, V#24, V#25; Mixxx F9 |
| IR-011 | Auto cues learn from the user: a "training playlist" of 30 or more tracks already cued, an Auto mode and a Manual mode (first beat, every N bars), "never overwrite", optional comments on cues. Limits are 16 hot and 10 memory cues. | The learning idea is the best part of rekordbox's feature. | UX | V2-032 (parked) | yes (V2-032) | confirmed in validation | rekordbox s3.2, V#37 to 39 |
| IR-012 | A library screen that works fully with no deck loaded, and a lean performance browser for the gig: fewer panes, bigger rows. | Users say rekordbox is strong for prep and weak for the stage. V2-001 gives the prep half; the Crate browser panel (V2-074) has no gig layout. | UX | V2-074 | partly (separate prep app in V2-001) | secondary source (user reports not re-opened; the 7.2.18 manual backs the prep screen) | rekordbox s2, V#60 |
| IR-013 | Let the user hide library sources they never use. | Less clutter, almost no work. | UX | V2-001, V2-074 | no | confirmed in validation | rekordbox s2, V#28 |
| IR-014 | Relocate that lists ambiguous matches instead of taking the first one, re-points many tracks at once, matches by filename plus duration (and fingerprint), and lists files on disk that are not in the library. A notice at start when many files (rekordbox: 50 or more) are missing. Auto-relocate folders are chosen in settings. | rekordbox's Relocate is decent but takes the first match and does not list unimported files. V2-015 has only a bulk folder search. | UX | V2-015 | partly | confirmed in validation | rekordbox s3.1 Duplicates/Missing, V#24 to 26 |
| IR-015 | Show vocal parts on the waveform. rekordbox does this. For us the vocal regions can be read off the vocal stem as an extra enrichment pass, with no new model. | Helps avoid vocal clashes when choosing a mix point. | UX | V2-055 (new pass); candidate V2-084 | no | idea of ours prompted by the tool (the rekordbox feature is confirmed) | rekordbox s3.2 Vocal detection, V#41 |
| IR-016 | Backup and restore the library from inside the app, and a bad release (7.2.12) withdrawn within two weeks with "go back one version" advice. Ours: automatic backup before any migration, plus one step back (Package Manager). | The lesson is the pair: backup and rollback together. | WoW | V2-021, V2-072 | yes (V2-021, V2-072) | confirmed in validation | rekordbox s4, V#54 |
| IR-017 | Cloud-only features (Collection Radar, Streaming Radar, Cloud Library Sync) do not suit offline gigs. | Keep them out. | AVOID | Rejected list | yes (rejected) | confirmed in validation | rekordbox s4 |
| IR-018 | rekordbox gates features by plan and by connected hardware (Mix Point Link is locked with a controller on Free and Core unless the hardware unlocks it). | Everything in, no tiers. | AVOID | Rejected list | yes ("paid add-on split" rejected) | confirmed in validation | rekordbox s4, V#43 |

### 2.2 Serato DJ Pro

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-019 | Flip recording feel: the Record button flashes while armed and goes solid when the first cue is used. One key arms and stops. Recording starts at the first cue, not on Play. A loop-snap end is quantised from the track's tempo. Deleting a cue later does not break a Flip. | A proven, simple recording gesture for the Trellis record button. | UX | V2-076 (first version) | partly (the design records from play or a chosen start, with a count-in) | confirmed in validation | Serato s3.3 A, V#34, 6a |
| IR-020 | Flip pitfalls to design out: a deleted Flip cannot be recovered; the data lives in the file's metadata, so it works only with that exact file; one forum report of small gaps at cue jumps. | Trellis already has history, fingerprint identity and a few-millisecond slew at jumps. | AVOID | V2-076 | yes (V2-076) | confirmed in validation (gaps: one forum report) | Serato s3.3 A, V#37 |
| IR-021 | Sidecar library: cues, grids and edits are kept in our own database keyed by content fingerprint, not in file tags. Serato writes into the files, so data is lost on tag stripping, conversion or read-only drives. | The strongest process lesson in the Serato study. | ARCH | V2-017 | yes (V2-017, V2-077) | confirmed in validation | Serato s3.2 A, V#19; cues Part A2 |
| IR-022 | Smart crates have a "Live Update" tick; with it off, a refresh button updates them. Smart crates can sit inside ordinary crates. | Small, clear control for slow libraries. | UX | V2-011 | partly | confirmed in validation | Serato s3.1 A, V#8, V#11 |
| IR-023 | Prepare, History and Files panels can be docked above or beside the track list, with one button that flips the layout. The Prepare list persists (Serato clears it on exit). | V2-018 has the persistent list; the docking and flip are new. | UX | V2-018 (parked) | partly | confirmed in validation | Serato s2, s3.1 B, V#5 |
| IR-024 | History sessions have date, start, end and notes; each row has start, end, played time and deck; you can insert tracks played from vinyl, mark played or unplayed, and drag a session to make a crate. Exports are TXT, CSV and M3U (paths only). Mixxx adds rename, lock, split and join (split a 6-hour accident at the break). | V2-022 gives a log and an export; the session tools make it usable for posting a tracklist. | UX | V2-022 (un-parked 16 Nov) | partly | confirmed in validation | Serato s3.1 C, V#6; Mixxx F5, V#16 |
| IR-025 | Crate comforts: sort modes (custom, alphabetical, date created), colours, favourites, an info footer (track count, total time, size), "Show Track in Crates" (one track at a time, filters the crate tree to crates that hold it), custom crate columns. | Mostly in V2-018. The sort modes and the footer are new. | UX | V2-018 | partly | confirmed in validation | Serato s2, V#2, V#3 |
| IR-026 | Analyse on import (a setting), and a global BPM range (for example 68 to 135 so a 140 BPM track is not read as 70). Ours goes one step further: a per-track range lock, so re-analysis never flips a dubstep track. | Already merged into V2-036, but "analyse on import" is not named. | UX | V2-036 | partly | confirmed in validation | Serato s3.2 C, V#25, V#26 |
| IR-027 | Stems are analysed once and cached on disk (Serato: .serato-stems), also in advance through a "Stems crate". Ours: the cache lives in Combine's own folder, and a playlist can be "got ready" in one batch. | The first-use delay is the pain; a batch before the gig removes it. | UX | V2-055; candidate V2-078 | partly (V2-055 has passes; no per-playlist batch) | confirmed in validation | Serato s3.2 D, V#28 |
| IR-028 | Analysis must never starve the audio. Serato stems are heavy; Mixxx's own manual warns that analysis can cause audio skips. Rule: the analysis queue pauses while any deck plays (or runs at lowest priority on one thread), shows progress, and never blocks the audio thread. | The plan lists an analysis queue but gives no rule. This is the most likely cause of a gig-day glitch. | ARCH | V2-001, V2-055 | no | confirmed in validation (the warning); the rule is ours | Mixxx s2 point 2, V#17; Serato s4 point 8 |
| IR-029 | Lucid beatgrids (Serato 5.0): a grid that follows tempo changes, Flexible or Fixed per track, with Set Grid Start, Set Beat and Set Bar and multiple warp markers. | The grid research must include it. | UX | V2-036 | yes (V2-036 validation note) | confirmed in validation (release date is secondary) | Serato s3.5, V#1 |
| IR-030 | Sampler slots have three modes: Trigger (plays to the end; a press restarts it), Hold (plays while held) and On/Off. A playing track can be dragged onto a slot. | A clear, small vocabulary for the sampler block. | UX | V2-068 (sampler) | no | confirmed in validation | Serato s3.3 D, V#42, V#43 |
| IR-031 | Pitch Play: one cue played at semitone steps. The user rejected it for the DJ deck (V2-044). As a sampler or synth deck feature ("keyboard mode") the idea fits. It needs a good stretch engine. | A natural keyboard mode for a sampler. | UX | V2-068 (sampler) | no | idea of ours prompted by the tool (feature confirmed in validation) | Serato s3.3 B, V#39 |
| IR-032 | Serato keeps adding online parts (Spotify, Open Streaming, iOS transfer). Keep Combine Pro offline with no sign-in. | Protects the gig. | AVOID | Standing rule | yes | confirmed in validation | Serato s4, V#52 |
| IR-033 | Paid expansions split the product (Flip, Pitch 'n Time, DVS, Video, Play are Suite-only; Stems and Stem FX are in Pro). | Everything in. | AVOID | Rejected list | yes | confirmed in validation | Serato s4, V#30, V#55 |
| IR-034 | Serato's reputation is stability: "performance over features". Small, boring, crash-proof core first. | A priority, not a feature. | UX | Rule 3 (a block can never stop the music) | yes | secondary source (an opinion quote) | Serato s3.4, V#54 |
| IR-035 | Safe-eject a music drive from inside the library (Serato 4.0 Files panel). | Gigs run from external drives. | UX | V2-018 | no | confirmed in validation | Serato s3.1 D, V#4 |

### 2.3 Mixxx

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-036 | A written search grammar: `field:value`, exact `=`, ranges, `-` to negate, OR, empty field `genre:""`, harmonic `~key:`, tempo-window `~bpm:` (default 8 percent pitch range and 75 percent search range, so `~bpm:100` finds about 94 to 106, half and double included), `duration:`, `crate:`, and filters for locked and constant grids. | Traktor search has none of this. | UX | V2-010 | yes (V2-010 chosen); the grid-lock filters are new | confirmed in validation (the exact key-compatibility rule is not documented) | Mixxx s2 search grammar, V#4 to 12 |
| IR-037 | One grammar everywhere: the same search text works in tracks, crates, playlists and the Crate browser panel. The grammar is shown as clickable chips made by the same parser, and any search can be saved as a smart playlist (the saved text is the rule). | Mixxx has no saved searches (a long-open request). We get search and smart playlists from one parser. | UX | V2-010, V2-011, V2-074 | no | idea of ours prompted by the tool | Mixxx s2 point 1, V#24 |
| IR-038 | Missing tracks stay as records, so cues and grids survive, shown in a custom colour. "Hide" is reversible. "Purge" removes only our database record, never the file. | Two reversible states instead of one scary delete. | UX | V2-015 | yes (V2-015) | confirmed in validation | Mixxx F4, V#13, V#14 |
| IR-039 | Read-only importers. Mixxx's lesson is the gap: its Traktor import brings playlists only (cues and grids are an open wish since 2022), so a full Traktor import is a real edge. rekordbox import covers Export-mode drives and maps extra cues onto hotcues; Serato import reads cues from tags but not smart crates. | Sets the bar for V2-019 and V2-075. | UX | V2-019, V2-075 | yes | confirmed in validation | Mixxx F3, V#25 to 28 |
| IR-040 | Importers must survive bad files. Mixxx fixed crashes on a corrupt rekordbox export database. rekordcrate fails a whole analysis file on one parse error. Treat every outside library as untrusted: size limits, catch panics, skip the bad track, report it, carry on. | A damaged library on the user's USB stick must never stop an import. | ARCH | V2-019, V2-075 | partly (a report after import exists; bad-file survival is not stated) | confirmed in validation (Mixxx fix); the rekordcrate point is the report's own recommendation | Mixxx s3.4 F26, V#66; FreeDJ s3.4 |
| IR-041 | Intro and outro markers: the analyser pre-fills intro start (first sound) and outro end (last sound above minus 60 dBFS); the user sets intro end and outro start. Tracks with no markers use a fixed time. A button "cue the next deck to intro start" and a countdown of bars to outro start help a hand-mix. | V2-033 has four markers and a countdown but no pre-fill. Half the work is done for the user. | UX | V2-033 | partly | confirmed in validation | Mixxx F8, V#31, V#33 |
| IR-042 | Controller settings schema: a mapping file declares typed options (true/false, a number with a range, a list; file and colour types are coming) and the settings page is drawn from them. | The Kit's "control list draws its own panel" idea already points the same way. | ARCH | V2-050, V2-054 | yes (V2-050, parked) | confirmed in validation (exact file element names are unverified) | Mixxx F17, V#52, V#53 |
| IR-043 | Controller component pattern: every control is a Button, Pot or Encoder with shift and layers. Changing layer re-reads state so LEDs refresh. Push buttons reset when shift changes (no stuck input). Pots use soft takeover; 14-bit knobs. | Makes a mapping for any device out of a few parts. | ARCH | V2-050, V2-054 | partly (V2-050 is parked; the stuck-input and refresh rules are not written) | confirmed in validation | Mixxx F16, V#50, V#51 |
| IR-044 | LEDs follow engine state through output callbacks. An input handler never writes an LED directly, so a light never lies. | A simple rule that prevents the most common mapping bug. | ARCH | V2-050 | yes (V2-050: "LEDs driven from engine state") | confirmed in validation | Mixxx F15, V#48 |
| IR-045 | A mapping is one self-describing file with an info header (name, author, notes), a schema version, and an on/off list. Hot-reload while running. Mixxx has "certified" and "community" tiers; ours is the verified badge. | Fits the Package Manager's badge idea and makes mapping sharing trivial. | UX | V2-054 | partly | confirmed in validation | Mixxx F19, V#57 |
| IR-046 | Auto-detect the controller and load its mapping. Mixxx makes the user load a mapping, and nothing works until they do. | Avoid a known first-run failure. | AVOID | V2-054, V2-069 | yes ("Set Up This Rig") | confirmed in validation | Mixxx s4 point 4 |
| IR-047 | Command ids are typed and stable. A renamed command keeps an alias, and a removed one is listed as retired. Mixxx's stringly-typed controls cause silent breakage when a name changes. | Needed for scripts, saved Trellis files and Kit modules that outlive a release. | ARCH | V2-060 seam 4, V2-070 | partly (the Kit has versions; no alias rule) | confirmed in validation (the control list and the deprecated lists exist) | Mixxx F22, s4 point 9 |
| IR-048 | Overload indicators: a latency-overload flag (clears after 500 ms), an overload count and a usage figure, plus a log line when the event loop runs slow. | Cheap, visible, high value on a gig laptop. | UX | V2-053, ROADMAP stage 2 | yes | confirmed in validation | Mixxx F25, V#65, V#66 |
| IR-049 | Robustness by design: controller connections and track references use ids and message channels, not shared pointers (Mixxx's shutdown crashes and null-track crashes came from stale pointers). | Rust and the message boundary already give this. | ARCH | Backbone decision 4 | yes | confirmed in validation | Mixxx F26, V#66 |
| IR-050 | Replay real controller packets in tests, and have the test check the LED output. | Catches mapping regressions with no hardware. | WoW | V2-052 (parked) | yes (V2-052) | idea of ours prompted by the tool (Mixxx's own test harness is unverified) | Mixxx F27, V#68 |
| IR-051 | One UI system, one theme file (colours, row heights, fonts), no user-built layout language. Mixxx moved from XML skins to an experimental QML UI and now carries both. | Avoids two UI systems and a skin-maintenance burden. | AVOID | Open question "how a module's screen is hosted" (ARCHITECTURE-overview 7) | partly | idea of ours prompted by the tool (the QML switch is confirmed in validation) | Mixxx F23, V#62 |
| IR-052 | A gig profile: separate settings and database per use (Mixxx `--settingsPath`). Ours: a frozen, read-only copy of the library for the gig, so a prep experiment on another laptop cannot touch it. | Goes one step beyond "Crate is not a writer during a performance". | WoW | candidate V2-085 | partly (V2-001: Crate does not write during a performance; Package Manager gig lock freezes software only) | confirmed in validation (read from a search summary) | Mixxx F28, V#67 |
| IR-053 | "Import from file tags on demand", plus a stale flag when a file's tags have changed since we last read them (modified time and size). | Mixxx lacks the flag; users complain. | UX | V2-020 (parked) | yes (V2-020) | confirmed in validation | Mixxx F2, V#23 |
| IR-054 | Cover art is read-only, in this order: image inside the tags; a single image in the folder; a JPG named after the track; `%album%.jpg`, `cover.jpg`, `front.jpg`, `album.jpg`, `folder.jpg`. Cache art in our own folder. | A clear rule for art that never touches the music folder. | UX | V2-001, V2-074 | no | confirmed in validation | Mixxx s2 item 9, V#21 |
| IR-055 | Batch property editor (edit many tracks at once), star ratings, a track-colour palette with next/previous controls a controller button can drive while browsing. | Fast tagging with hands on an X1. | UX | V2-001 | partly (V2-001: inline tag, rating, colour edit) | confirmed in validation | Mixxx s2 items 7 and 10, V#19, V#22 |
| IR-056 | A tiny overview waveform in each list row and a colour for the key column. | Spot structure and key fit while browsing. Needs a cached overview in the database. | UX | candidate V2-083 | no | confirmed in validation (still unreleased in Mixxx 2.6) | Mixxx F7, V#30 |
| IR-057 | Playlist and crate exchange: M3U, M3U8, PLS, TXT, CSV out; external playlists in as crates. | Cheap, helps backups. V2-075 names only plain M3U. | UX | V2-075 | partly | confirmed in validation | Mixxx s2 item 6, V#18, V#19 |
| IR-058 | Key detection: Mixxx offers libKeyFinder as an opt-in (since 2.3); its own post calls it "considerably better" than the default but slower. If key detection is ever reworked, test libKeyFinder (GPL, fine in private builds) against ours with a small ground-truth test. Do not quote the "36 percent" figure. | A cheap, honest way to check whether our key pass is as good as it can be. | TECH | V2-055 (key pass) | no | secondary source (accuracy figures are one blogger and a vendor blog; Mixxx's own post is primary) | Mixxx F9, V#37, V#38 |
| IR-059 | Grid-editing workflow: assume constant tempo by default with a variable re-analysis option; a fast analysis that reads only the first minute; scale buttons (half, double, two-thirds, three-quarters, three-halves, four-thirds); translate; adjust in 0.01 BPM steps; undo the last ten BPM or beat changes; BPM lock. | The right tools for grid work. | UX | V2-036 | yes (merged into V2-036) | confirmed in validation | Mixxx F9, V#36, V#40, V#41 |
| IR-060 | Hot cue handling: drag to reposition, swap by dragging, reorder by position; beat-loop anchor from either end; beat-jump falls back to seconds on a track with no grid. | Small robustness gains. | UX | V2-036 | yes (merged into V2-036) | confirmed in validation | Mixxx F10, F11, V#43, V#44 |
| IR-061 | Sync with no fixed master: any synced deck's rate change moves the others; the leader is chosen automatically and can be set by hand; a "steady tempo" option stops a transition from shifting the master. | Parity (Traktor) covers the basics. The soft hand-over is a refinement for the engine clock. | ARCH | V2-060 (engine clock, stage 1) | partly (v1 parity; the engine clock rule is not written) | confirmed in validation | Mixxx F13, V#46 |
| IR-062 | Macros prior art: Mixxx's cue-jump recorder was never shipped. Its open question (store a move relative to a hotcue or to a time) is our time-base question. An older branch could record crossfader, volumes and filters and simplified the result so it could be hand-edited. | Confirms the Trellis choices: beats plus an audio reference, and thinned points. | ARCH | V2-076 | yes (V2-076 design) | confirmed in validation | cues B5, V (macros) |
| IR-063 | Loudness: Mixxx uses an EBU R128 analyser (libebur128, MIT) against minus 18 LUFS, and has an "update ReplayGain" action per deck. | Answers the open question "which open-source code for loudness" in Crate's editor. | TECH | V2-074 (editor) | partly (editor has "normalise to a loudness target"; code not chosen) | secondary source (source listing and bug threads) | Mixxx F12, V#45 |
| IR-064 | A separate Recordings page in the library. | Crate's Recordings shelf. | UX | V2-074 | yes | confirmed in validation | Mixxx F6 |

### 2.4 Traktor (what the reports say about it)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-065 | Before building the Traktor importer, make a calibration export: one track with one hot cue, one 4-beat loop, one fade-in and one load marker. Read collection.nml (and the private TRAKTOR4 tag). | Cue TYPE values, the START unit (milliseconds), the LEN unit and whether hot cue numbers start at 0 or 1 come only from community sources that disagree. A 10-minute export settles it. | WoW | V2-019, V2-075 (stage 4) | no | confirmed in validation (the gaps and the way to settle them) | cues A3, still-unverified list |
| IR-066 | Link in Traktor: NI says phase can drift after stop and resume, and recommends a wired switch. Link overrides MIDI clock. NI's pages do not name Pro 4 (only launch press does). Our clock should re-align phase on resume, and Pro 4's LINK button should be checked on the real install. | A known weak point of Link in a real DJ app. | AVOID | ROADMAP stage 1 gate; V2-064 | no | confirmed in validation | bridging Q3, V#13, V#14, V#19 |
| IR-067 | Traktor's Controller Manager is cumbersome (the owner's own view). | Already the reason V2-054 exists. | UX | V2-054 | yes | secondary source (the owner's statement) | BACKLOG-v2 V2-054 |

### 2.5 VirtualDJ

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-068 | Action points: run a script action when the playhead reaches a point (for example "go to +32"). Also Remix, Automix (up to 8, with Tempo, Cut, Fade and Full types), one Load point per file. | A precedent for Trellis "discrete actions". The allowed-action list stays the owner's call. | UX | V2-076 (discrete actions) | yes (design 2c) | confirmed in validation | cues A5, B2 |
| IR-069 | VirtualDJ's wiki warns against writing its database from outside tools, and users call it "picky". Crate stays the only writer of its database. Other apps' libraries are touched only through files. | Matches our rule. | AVOID | V2-075 | yes (rule 1) | confirmed in validation | cues A5 |

### 2.6 Engine DJ

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-070 | Engine DJ 2.x moved its library to a newer layout (Database2). The documented layout is the older Prime 1.x one, from one device. Do not write an Engine library from the old documentation. Copy one real exported drive and inspect it first. | Prevents a corrupt export. | WoW | V2-075 | yes (validated note) | confirmed in validation | cues A6, V#(Engine) |
| IR-071 | Most database-corruption threads found in the rekordbox study were about Engine DJ. | Reason enough for backup before any import or export. | AVOID | V2-021 | yes | confirmed in validation | rekordbox s4, V#59 |

### 2.7 DJ.Studio

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-072 | Per-track automation lanes inside a project (volume, EQ bands, filter, noise, pitch, effect parameters), added by shortcut and drag, with "Reset All Track Automations". The closest model for Trellis lanes. No live DJ app stores continuous moves per track, and nothing stores them in a portable form. | Confirms the gap Trellis fills, and gives it a model. | UX | V2-076 | yes | secondary source (vendor help page) | cues B8, summary 7 |
| IR-073 | DJ.Studio's automation does not carry to a copied section. Trellis copy carries lanes, effect references and sound references. | A known limitation to avoid. | AVOID | V2-076 (copy and templates) | yes | secondary source (vendor help) | cues B8 |
| IR-074 | DJ.Studio can export a mix to an Ableton Live project folder with volume, EQ and effect automation, and to rekordbox with cues. (A vendor claim, not checked.) The checked, open route to a DAW is DAWproject (MIT, Bitwig and PreSonus; time in beats or seconds; automation for plug-in and device parameters). Ours: export a trellis, or a captured performance, as a DAWproject file. | Serves the owner's aim to bridge DJing and production. | TECH | candidate V2-080 | no | confirmed in validation for DAWproject; the DJ.Studio export is a vendor claim | cues B8, B12, C5 |

### 2.8 Other DJ tools and converters (djay Pro, Mixed In Key, Rekordbuddy, DJCU, dj-data-converter, Lexicon) and cue-storage standards

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-075 | Two levels of track identity: an exact one (hash of the decoded audio plus duration) and a fuzzy one (an acoustic fingerprint such as Chromaprint) with a computed time offset, so cues and a Trellis follow a re-encode (MP3 to FLAC) or a remaster. Path is only a hint. Lookup order: hash, then path, then ask the user to relink. | A PCM hash alone fails the moment a file is re-encoded, which is when users most want their cues kept. | ARCH | V2-017 | partly (V2-017: content fingerprint plus path; no fuzzy match) | idea of ours prompted by the tool (the report calls it its own proposal) | cues C1 |
| IR-076 | Neutral cue model: master position in sample frames at a declared rate and decoder origin; each value keeps its source unit and rounding; slot numbering per app is kept raw; a raw copy of each source's data is kept untouched for a lossless round trip; kinds include fade-in, fade-out, load, auto-trigger loop, active loop, remix and automix points; an open "extra" map. | V2-077 has the idea; these items make the round trip exact. | ARCH | V2-077, V2-075 | partly | confirmed in validation | cues A12 items 9 to 11 |
| IR-077 | Per-target export limits and overflow rules. Hot cue limits: Serato 8 and 8 loops, Engine 8 and 8, CDJ-3000 hardware 8, rekordbox desktop 16 (memory cues 10, unverified), VirtualDJ about 99 (forum only). Serato cue names are 1 to 51 bytes. Overflow: demote extra hot cues to memory cues or drop them, truncate names, flatten a variable grid to one anchor with a warning, and report each change. | Makes the export report precise. | UX | V2-075, V2-077 (export profiles) | partly (V2-075 notes a limit table per profile) | confirmed in validation (some limits secondary) | cues A11, C6; V# corrections 3 |
| IR-078 | MP3 start offset: classify each MP3 (a: no info frame; b: info frame with a valid LAME tag; c: info frame with no LAME tag, a lavc/lavf tag or a bad checksum). Store the class, the decoder and the offset. Our decoder always skips the info frame. Per-app offsets sit in the import profile, not in code, and are shown to the user. Start from Mixxx's published Serato values (minus 26 ms at 44.1 kHz and minus 24 ms at 48 kHz for its MAD and FFmpeg decoders). Keep a small test set: one MP3 of each class, checked in each app. | The 26 ms shift is one MPEG frame (the app counts the info frame as audio). The "1105 samples" default is wrong. | TECH | V2-075 | yes (validated note); the test set is new | confirmed in validation | cues A10, V corrections 1 |
| IR-079 | A "nudge all cues" tool: shift a track's cues and grid by plus or minus 1 or 10 ms, with a preview. Mixxx has controls for this, meant for decoder differences after moving a library to another computer. | A quick fix when a cue sounds late after an import. | UX | candidate V2-082 | no | confirmed in validation | cues A4, A10 |
| IR-080 | Ableton keeps warp data in a sidecar (.asd) next to the sample. If the sample moves without it, warp edits are lost. Our Trellis file attaches by fingerprint and keeps an "orphan" until the track arrives. | We already avoid the failure. | AVOID | V2-076 | yes (design section 5) | confirmed in validation | cues A9, B9 |
| IR-081 | Converters exist (Rekordbuddy 2, DJCU, dj-data-converter which is MIT, Lexicon) and they fix the MP3 offset when converting. Our edge is the one-button export pack with a report, not conversion alone. | Positions the feature. | UX | V2-077 | yes | secondary source (vendor and project pages) | cues A9, V# |
| IR-082 | Mixed In Key and Platinum Notes write into file tags or rewrite the audio. They show the cost: tags lost on convert, files changed, trust lost. | Our hard rule. | AVOID | Standing rule | yes | secondary source | cues B11 |
| IR-083 | djay Pro: its own library wins over embedded Serato cues, and users ask for a way to copy a cue set from one track to another. Ours: copy cues, loops and grid between two tracks (for example two edits of one song), with an offset found by audio match. | Handy for alternate versions. | UX | candidate V2-086 | no | secondary source (forum thread) | cues A7 |
| IR-084 | Time base for stored moves: beats as the authoring base, plus a sample position and the grid revision the move was written against. When a grid is fixed later, moves keep their musical place by default, with a "keep absolute time" option and a list of events that moved more than a set amount. | The Trellis design has this; the research confirms no tool does it. | ARCH | V2-076 | yes (design 2.1) | confirmed in validation | cues C2 |
| IR-085 | Stored curves and events: breakpoint curves with named shapes in the parameter's own scale (log for frequency, dB for level), simplified on record; typed discrete events; a reverse or censor event is always followed by a resume jump (the Flip pairing). | Same as the Trellis design. | ARCH | V2-076 | yes | confirmed in validation | cues C3 |
| IR-086 | Effect identity: stable block id, block version, stable parameter id (never an index), range and unit; a migration when a version changes; a missing block is bypassed and flagged; a "golden render" test per version. | Same as the Trellis design. | ARCH | V2-076 (Kit additions) | yes | confirmed in validation | cues C4; trellis study 2.2 |
| IR-087 | Open container and schema choices for the song standard: a versioned JSON Schema published with the format; an XMP-style pointer is possible but cannot carry curves; OpenTimelineIO (rational time) and Standard MIDI Files (tempo map plus CC lanes) are possible interchange later. | The track standard is "written down" in V2-077; a schema makes it testable. | TECH | V2-077 | partly | secondary source (general knowledge, not fetched) | cues C5 |
| IR-178 | When a trellis cannot travel to another app, export a hint: one memory cue per cluster of moves, named like "Trellis: filter sweep", so the DJ can see in the other app where moves happen. For Serato, a pure jump-and-censor subset could go out as Flip-compatible entries (practicality unchecked). The full data stays in our file and the report says so. | The design says "nothing carries". A visible marker is a cheap middle way. It is the owner's call. | UX | candidate V2-079 | no | idea of ours prompted by the tool | cues C6 |

### 2.9 Ableton Live and Ableton Link

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-088 | Link as the shared clock: tempo, beat and phase on a LAN; start and stop shared only on a user action; each app adds its output latency to the time it gives Link so outputs line up. | The accepted backbone choice. | TECH | Backbone decision 2 | yes | confirmed in validation | sync survey s1; bridging Q3 |
| IR-089 | Use Ableton's own test as our gate for the clock: click alignment within 3 ms between peers, and it must still hold when the output latency changes. | A ready, objective acceptance test for stage 1 and 2, and for E3. | WoW | ROADMAP stage 1 gate, V2-064 | no | confirmed in validation (it is a test tolerance, not a network spec) | sync survey s1, V# (Link) |
| IR-090 | Use rusty_link 0.4.9 (GPL-2.0-or-later; wraps the Link C wrapper; tested on Windows 11 with WASAPI) for the clock. Link Audio is not wrapped, so it needs a small shim of our own to `LinkAudio.hpp`. On Windows the Link README recommends an ASIO driver for audio-clock timestamps. | Names the building block and the gap. | TECH | V2-063 (v2 part), ROADMAP stage 1 | no | confirmed in validation | bridging Q3, V#45 |
| IR-091 | Link network rules for the session check: UDP port 20808 and multicast must work; firewalls and VPNs break it; managed switches may block multicast and unmanaged ones flood it; energy-saving ("green") Ethernet off; correct QoS; wired. | The "automatic check" in V3-004 has no content yet. This is the list. | UX | V3-004 | partly (the check exists, its content does not) | confirmed in validation | sync survey Q5, s3; Ableton help |
| IR-092 | Link Audio design pattern: a sender announces a named channel; audio is sent only while someone subscribes; the commit call is real-time safe; each stream is 16-bit interleaved, mono or stereo; the receiver adapts to the sender's rate and buffer size. Use the same shape for Combine Link streams. | Keeps the network quiet and the format simple. | ARCH | V2-063 (v3 part), V3-004 | no | confirmed in validation | bridging Q2, V#6 |
| IR-093 | Link Audio shows its state to the user: a latency slider, a "sync to incoming audio" switch, and a peers list that shows how much audio each peer has buffered. Ours: Console and master controls show per-link delay, buffer fill and drift live, with one safety-buffer dial. | Lets the DJ see and fix a bad link before it is audible. | UX | V3-003, V3-004 | partly (master controls show status; no per-link meters) | confirmed in validation (Ableton release notes) | bridging Q2 |
| IR-094 | Link Audio as a zero-install fallback for Live, accepted only where 100 ms or more is fine. The 100 to 200 ms figure is one hobby blog on Wi-Fi, not a wired measurement. | The plan already holds this. | TECH | V3-007 | yes | confirmed in validation (figure is a single secondary measurement) | bridging summary 2, V#11 |
| IR-095 | Third-party Link Audio peers exist, for example VoidLinkAudio (GPL-2.0-or-later, alpha), with Windows x64 builds. A ready tool for the first Live-to-core audio test. | Saves a step when V3-007 is picked up. | TECH | V3-007 | no | secondary source | bridging Q2 |
| IR-096 | The Live bridge plugin can be one of our own blocks wrapped as VST3 with clap-wrapper (MIT), instead of a separate plugin project. | One block, many hosts. | TECH | V3-007, candidate V2-081 | no | idea of ours prompted by the tool | bridging Q5, standards 3.1 |
| IR-097 | Even large vendors ship installs that antivirus trips on: Live 12.4.15 on Windows had a Defender-related install and launch error, fixed in 12.4.16. | Test every Combine Pro installer against real Defender. | AVOID | V2-072, TECH-STRATEGY M4 | partly | confirmed in validation | bridging V#3 |
| IR-098 | The master mixing desk look (channel strips, device chains, sends, main channel). | The Console. | UX | V2-066 | yes | confirmed in validation | BACKLOG-v2 V2-066 |

### 2.10 JetBrains Toolbox

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-099 | Keep the previous version of each tool on disk by default and roll back in one click. A setting removes old versions to save space. | The best-liked behaviour of any manager. | UX | V2-072 | yes (one step back) | confirmed in validation | managers s1.4, s3 item 1 |
| IR-100 | A cleanup screen shows leftover folders and download-cache sizes, deletable per tool. For us: per-module disk use, "keep N versions", and a button to clear the cache. | V2-072 lists disk space; the cleanup view is new. | UX | V2-072 | partly | confirmed in validation | managers s1.4 |
| IR-101 | Per-user install under the user's local data folder (no administrator rights), with a setting to move the store to another drive. | Avoids a privileged helper and permission prompts. | UX | V2-072 | no | confirmed in validation | managers s1.4, s5.2 |
| IR-102 | A channel per tool (for example stable and beta). Steam has branches with an optional key. | Lets the owner try a new block without touching a locked gig setup. | UX | V2-071, V2-072 | no | confirmed in validation | managers s1.4, s1.5 |
| IR-103 | The update loop to avoid: "update available", the update fails, "update available" again. Native Access runs dependency installs on every launch when its state check fails. Keep one state file and check it after every install. | The commonest manager complaint. | AVOID | V2-072 | no | secondary source (forum threads) | managers s1.4, s1.2, s4 |

### 2.11 Steam

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-104 | New files are built beside the old and swapped in only when complete. A failed update leaves the working version untouched. | The safest install pattern. | ARCH | V2-072 | partly (snapshots and "go back" exist; the atomic flip is not written) | confirmed in validation | managers s1.5, s5.5 |
| IR-105 | Delta updates: Steam splits files into about 1 MB chunks and sends only the changed ones. Big pack files whose offsets shift make huge patches. Store modules as many files, and use file-level delta first; Velopack's per-file zstd patches and Sparkle's deltas with a full-download fallback show the same idea. | Smaller downloads and faster updates for module sets. | TECH | V2-072 | partly (V2-072 says "copy Velopack's delta idea only") | confirmed in validation | managers s1.5, s1.15, s5.3 |

### 2.12 Waves Central, Plugin Alliance, Arturia, iZotope, Splice (offline and update patterns)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-106 | Offline bundle: export on an online PC, carry the Installation Manager itself in the bundle, verify on the offline PC, then install. The bundle states plainly what it does not contain (Waves leaves out licences and sample libraries). An "update pack" holds only changed files against a stated catalogue number. | The best offline model found. | UX | V2-072 | partly (offline bundles yes; "states what is missing" and update packs not written) | confirmed in validation | managers s1.8, s1.10, s5.7 |
| IR-107 | Offline "mode" that covers only licences (Arturia, iZotope) still needs a download. Our bundle covers the files. | Avoid a half-offline claim. | AVOID | V2-072 | yes | confirmed in validation | managers s1.6, s1.7, s4 |
| IR-108 | A standalone installer exists beside the manager (iZotope "install without Product Portal"). Combine Pro runs without the Package Manager. | Matches our rule. | UX | V2-072 | yes | confirmed in validation | managers s1.7 |
| IR-109 | Splice shows one clear button per item: Install, Update or Reinstall (repair), and a launch-at-startup option that can be turned off. | A "Repair" action fits the health check. | UX | V2-072 | partly (health is listed; repair is not) | confirmed in validation (support pages) | managers s1.11 |

### 2.13 The ArtCraft launcher

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-110 | Signed catalogue: one pinned Ed25519 public key; the signature is checked before parsing; the verified catalogue is cached and re-checked on every read; on failure fall back to the last verified cache, then the bundled list; size limits (1 MiB, 64 apps). | A tested pattern from our own stable. | ARCH | V2-072 | yes (signed catalogue); the fallback chain and size limits partly | confirmed in validation | managers s1.3, V (catalogue) |
| IR-111 | A signed catalogue needs a freshness number: reject a catalogue with a lower sequence than the last accepted one, and one dated far in the future. ArtCraft's own doc admits it has no freshness check. | Stops replay of an old catalogue. | ARCH | V2-072 | yes (V2-072: "give the signed catalogue a freshness counter") | confirmed in validation | managers s1.3, s5.4 |
| IR-112 | Put a second, backup public key in the Package Manager from the first release. Tauri's docs say that losing the private key strands existing users. With a backup key, a lost or stolen key can be replaced without a gap. | The current plan's recovery ("a new key pair and one Combine Pro update") has a trust gap if the update must be trusted by the key that was lost. | ARCH | MODULES-v2 "How pinning and signing would work", V2-072 | partly (key loss is covered; a pre-installed backup key is not) | idea of ours prompted by the tool (the Tauri warning is confirmed in validation) | managers s5.9, V#61 |
| IR-113 | The 2026-10 incident: "Update all" ran installers through a hidden, elevated, encoded PowerShell script; behavioural antivirus flagged it and one product removed the launcher. The fix was one visible installer prompt per app. Rule: no hidden elevated scripts, one visible prompt per action, per-user installs, and a test with real antivirus on. | A real failure from our own ecosystem. | AVOID | V2-072 | yes (V2-072 validated note) | confirmed in validation | managers s1.3 |
| IR-114 | Test the Package Manager from a USB bundle under the gig laptop's real Defender rules. Defender has rules that block unsigned programs run from USB and programs with no reputation. | Settles whether Authenticode signing is needed. | WoW | TECH-STRATEGY M4 | yes (M4) | confirmed in validation | managers s5.9, V#75 |
| IR-115 | The tray icon is optional and off by default, and exists only while the manager is open. A running app is never replaced. | Light by rule. | UX | V2-072 | yes | confirmed in validation | managers s1.3, s5.1 |
| IR-116 | Self-update by swap: the new Package Manager is downloaded and checked, and when the old one exits a one-off step swaps the files. No resident helper. No Package Manager update during a gig lock. | Keeps "no service". | ARCH | V2-072 | no | idea of ours prompted by the tool | managers s5.10 |
| IR-117 | A command-line mode: apply a bundle, lock, roll back, export a setup. Useful for scripts and for preparing the gig laptop. | One more way to restore a laptop quickly. | UX | V2-072 | no | idea of ours prompted by the tool | managers s5.1 |
| IR-118 | The launcher's gaps are the ones the Package Manager fills: no documented rollback or pin, no offline bundle, no freshness number, checksums beside the download. | Confirms the Package Manager's reason to exist. | UX | V2-072 | yes | confirmed in validation | managers s1.3, s4 |

### 2.14 Native Access, Adobe, Epic (cautionary cases)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-119 | A background service that must run before installs work (Native Access: NTKDaemon, often fails to start on Windows). We use no service. | The top complaint about vendor managers. | AVOID | V2-072 | yes (no always-on service) | confirmed in validation (the service exists; failure rate is forum-only) | managers s1.2, s4 |
| IR-120 | Online-only install and activation. Our Package Manager needs no account and works from bundles. | Offline gigs. | AVOID | V2-072 | yes | confirmed in validation (NI FAQ) | managers s1.2 |
| IR-121 | Download and content folders that collide, long Windows paths, and network drives cause failed installs; new paths apply only to future installs. Keep the store path short, check the path before installing, warn on a network drive. | Cheap checks that prevent a bad first install. | AVOID | V2-072 | no | secondary source (NI support snippets) | managers s1.2, s4 |
| IR-122 | Web-view shells with many helper processes (Adobe CC, Epic) use idle CPU and memory. Native, no web view. | Light by rule. | AVOID | V2-072 | yes | secondary source (forum threads) | managers s1.1, s1.12 |
| IR-123 | Adobe: update prompts that cannot be dismissed; update suppression stored where the updater can rewrite it; the previous version removed by default; "Other Versions" missing for some apps. Ours: never block starting the app, store policy where the Package Manager alone writes it, keep the previous version by default. | Each is a way a manager harms a gig. | AVOID | V2-072 | partly (switches and one step back exist) | secondary source | managers s1.1, s4 |

### 2.15 Update technology (Tauri, Velopack, Sparkle, winget, MSIX, minisign, zstd)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-124 | Tauri's updater: a signature check that cannot be turned off, a static JSON file as the catalogue (version, platforms, url, signature), the public key in the config. Do not adopt the framework (web view, no delta). Copy the manifest and signing ideas. | A clean, small pattern. | TECH | V2-072 | yes | confirmed in validation | managers s1.15, s5.11 |
| IR-125 | Use the minisign signature format. `minisign-verify` (MIT, zero dependencies, used by Tauri's own updater) in the Package Manager; the `minisign` crate to sign; `ed25519-dalek` (BSD-3-Clause) if raw Ed25519 is needed. | Names small, maintained building blocks. | TECH | V2-072 | partly (V2-072 says Ed25519; no crate named) | confirmed in validation | managers s5.11, V#66 to 69 |
| IR-126 | A content-addressed store: each file kept by its hash and linked into each version folder, so unchanged files are shared and delta is free at file level. A `current` pointer file is written atomically; one state file is the single source of truth; a quick self-check (hashes, and that the entry file loads for the right architecture) runs before the pointer flips. | Gives rollback in under a second with no network, and the atomic flip in IR-104. | ARCH | V2-072 | no | idea of ours prompted by the tool | managers s5.2 to 5.6 |
| IR-127 | winget has three kinds of pin: a pin (skipped by "upgrade all"), a block, and a gate on a version range (for example 1.2.*). Ours: an exact pin (decided) plus an optional "patch updates only" range pin. | Lets a gig setup take bug fixes but not new features. | UX | V2-071, V2-072 | partly (exact pin decided) | confirmed in validation | managers s1.13, V#(winget) |
| IR-128 | Package labels: `requires_core` as a range; `requires` and `provides` as named interface versions, not module versions; rollback is refused, with a reason, if the older module fails `requires_core`. | A module can say what it needs without naming another module. | ARCH | V2-071 (package label) | partly (label has "provides, needs") | idea of ours prompted by the tool | managers s5.3, s5.6, s7 q3 |
| IR-129 | User data (settings, libraries, presets) lives outside the package store, so rollback and uninstall never touch it. Because a rolled-back version may not read a newer database, a migration always makes a backup first, and "go back" restores the matching backup or refuses with a plain message. | Closes the gap between "one step back" and "one-click restore". Without it, a rollback can leave a library the old version cannot open. | ARCH | V2-021, V2-072 | no | idea of ours prompted by the tool (rekordbox 7.2.12 and the manager design) | managers s7 q7; rekordbox s4 |
| IR-130 | Gig lock in practice: a lock file holds a hash of the installed set; the app compares it at start and shows a lock icon, warning loudly if it differs; a named mutex stops the Package Manager starting while the app runs; the store can be set read-only while locked; a "gig-ready check" before locking (all hashes verify, needs are met, a previous version is kept, a last successful launch is recorded). | Makes "never running during a performance" concrete. It is a convention, not a security boundary; test it on the Yoga. | ARCH | V2-072 | partly (the gig lock is chosen; the mechanics are not) | idea of ours prompted by the tool (design inference, unverified) | managers s5.8 |
| IR-131 | Update-check policy: only when the Package Manager is open or "check now"; per-module policy manual (default), notify or pinned; no installs while the app runs; resume downloads; show a diff (installed, available, size, notes) before updating. | Light and predictable. | UX | V2-072 | yes (switches per module) | idea of ours prompted by the tool | managers s5.5 |

### 2.16 CLAP and VST3

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-132 | CLAP as the contract: MIT, C interface, stable 1.x, audio, parameters, notes, tempo and beat, state, and an embedded module screen on Windows. | The accepted choice. | TECH | V2-070 | yes | confirmed in validation | standards s3.1, s3.9 |
| IR-133 | CLAP has no written governance. Pin to a tagged release (1.2.10 at the time) and keep a copy of the headers in our tree. Draft extensions do move (one is marked "may be removed in 2026"). Track `undo`, `scratch-memory`, `project-location`, `flush-events`, `param-hovered`, `transport-control`, `triggers`, `tuning`, `webview`; depend on none of them. | Keeps modules built today working. | WoW | V2-070 | no | confirmed in validation | standards s3.1, V#3, V#16 |
| IR-134 | Rules for our private extensions: a unique id with a version suffix; a reverse-domain prefix (our choice; CLAP sets no rule); structs only ever grow at the end; one repository under MIT; a custom feature string such as `x-deck`. Third-party plugins simply ignore extensions they do not know, so they still load as plain effects or instruments. | The deck role and library access are "two additions of our own"; this makes them safe to evolve. | ARCH | V2-070 | partly | confirmed in validation (CLAP README; the prefix is ours) | standards s5.1, s5.4 |
| IR-135 | The core is the clock: it writes tempo, beat, bar, time signature and play flags into every module's transport event each block. Richer things (phase, quantise, Link peers) go through a private extension. | Modules never run their own clock. | ARCH | V2-070 | partly | confirmed in validation | standards s3.1, s5.3 |
| IR-136 | Parameter events carry a flag for hand input (`IS_LIVE`) and one for events that must not be recorded (`DONT_RECORD`); parameter ids are stable "and must never change"; value and modulation are separate events. Gesture begin and end events are optional, so hand detection must not rely on them. | Trellis and performance capture need exactly this. It is already in the design study, not in the backlog row. | ARCH | V2-076 (Kit additions), V2-065, V2-070 | partly | confirmed in validation | trellis study A16 |
| IR-137 | Module screens: CLAP offers an embedded window (the host gives a window handle and handles resize, scale and focus) and a floating window kept above the host. Try floating first as the safe route, then embedded. | A stage-5 risk is "a module's own screen inside our window". This gives a fallback. | ARCH | ROADMAP stage 5 check | partly (listed as "to check") | confirmed in validation | standards s4.1 |
| IR-138 | The host thread-pool extension lets the host share worker threads with plugins. | Fits "scheduled across processor cores" (backbone decision 3). | ARCH | ROADMAP stage 5 | no | confirmed in validation | standards s3.1 |
| IR-139 | Hosting crates: `clack-host` 0.2.0 (published 2026-09-12, MIT or Apache-2.0) and `clap-sys` 0.5.0 (January 2025, not obviously updated for the 2025-2026 tags). Breaking changes are possible. Pin versions and expect a thin layer of our own. | E1 tests exactly this. | TECH | E1 | yes (E1) | confirmed in validation | standards s7, V#33 |
| IR-140 | `clap-wrapper` (MIT) wraps a CLAP plugin as VST3, AU or a standalone program. It is a cheap way to get a standalone dev host for the Kit, and a way to ship our blocks to other hosts. | The Kit's "dev host that runs one block by itself" may be mostly free. | TECH | V2-070 (dev host), candidate V2-081 | no | confirmed in validation | standards s3.1 |
| IR-141 | Surge XT and Dexed (both GPL-3.0) ship CLAP builds, confirmed on their own sites. No confirmed CLAP drum machine exists, so ours stays ours. Use Surge XT as the first outside instrument to prove the deck contract early (it is free, and fine in a private build). Vital's CLAP build is unconfirmed. | A real instrument to test the contract before a licensed Massive X. | WoW | V2-070, V2-073 | no | confirmed in validation | standards s3.1 |
| IR-142 | VST3: the SDK is MIT since 3.8 (October 2025). Steinberg also publishes a C API header repository (BSD-3-Clause), so a C-level host is possible. The `vst3` crate (coupler-rs) needs libclang. `nih-plug` is in maintenance mode and its VST3 bindings are GPLv3; do not use it for hosting. | Lowers the cost of the stage-8 adapter. | TECH | V2-073 | partly (MIT noted) | confirmed in validation | standards s3.2, V#23 |
| IR-143 | Plugin crash isolation as Bitwig does it: one process per plugin, or grouped. Ardour's developers warn that out-of-process costs a context switch and some latency. Make the choice per plugin, and measure it in E2. | Balances safety and delay. | ARCH | V2-073, E2 | partly (a hidden worker is chosen) | secondary source (vendor pages) | sync survey s10 |
| IR-144 | Ableton, Native Instruments, rekordbox, Serato and Traktor do not host CLAP, and the DJ apps do not host plugins at all (only forum posts say so for the DJ apps). Sync with them is Link or MIDI clock. | Shapes the bridge. | ARCH | V3-007 | yes | secondary source (forum and competitor pages; no vendor page states it) | standards s6.2, V#22 |

### 2.17 rekordcrate, pyrekordbox and FreeDJ-3000 (rekordbox file readers)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-145 | rekordcrate (MPL-2.0): release 0.3.0 reads the USB export, grids, cues with colours and comments, phrases (including the encrypted form) and the XML exchange file. The 3-band waveforms and the extended export database are only on its unreleased main branch. Some table fields are private, so a small patch is needed. It cannot read newer encrypted exports ("Device Library Plus") or the desktop database. Its write support does not recalculate header sizes, so it is not a safe full exporter. | Sets the real limits for V2-019 and for V2-069's USB writing. | TECH | V2-019, V2-069 | yes (V2-019 validated note); the "not a safe exporter" point partly | confirmed in validation | FreeDJ s3, V# (rekordcrate rows) |
| IR-146 | pyrekordbox (MIT, Python) reads the desktop database and the newer encrypted export. Use it as a second opinion: run it on the owner's own library and compare with our importer's output. | A free check on our importer. | WoW | V2-019 | no | idea of ours prompted by the tool | FreeDJ s3.5, V# |
| IR-147 | Test fixtures: the only real analysis sample with extended files is rekordcrate's `demo_tracks`. For phrase tests we need a file analysed in rekordbox 6 or 7 from the owner's own library. | Plans the test data early. | WoW | V2-019 | no | confirmed in validation | FreeDJ s4 item 9 |
| IR-148 | Use other apps' grids as an oracle for our grid analyser. FreeDJ has an example that compares its BPM and grid analysis with rekordbox grids read from a real stick. | A cheap, objective check for V2-036's research step. | WoW | V2-036 | no | secondary source (the example exists; not re-read in validation) | FreeDJ s3.4 |

### 2.18 Time-stretch engines (Rubber Band, Bungee, Signalsmith) and the FreeDJ test method

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-149 | One stretch-stage interface: process, set speed, set pitch, report latency, reset; a push model; engines chosen at run time. Candidates: Rubber Band R3 (GPL v2 or later; v4.0.0; usable in private builds), Bungee Basic (MPL-2.0; fine for anything public; about one sixth of R3's CPU by the author's numbers), Signalsmith (MIT; best between 0.75 and 1.5 times; already used). | Lets us A/B engines and measure on the Yoga. | ARCH | V2-037, TECH-STRATEGY M1 | yes (V2-037) | confirmed in validation (CPU and latency numbers are the author's and unmeasured) | FreeDJ s2.1, V# |
| IR-150 | Blind A/B listening: a small tool renders each engine at each speed to WAV with hash-renamed file names. Add two regression tests: a processor-cost ceiling normalised to an FFT calibration so it works on any machine, and a cue-transient test (attack peak and onset within 2 ms). | Quality and cost judged the same way every time. | WoW | TECH-STRATEGY M1, Kit test bench | partly (V2-037 mentions A/B and measuring) | secondary source (FreeDJ's own tests; not re-read in validation) | FreeDJ s2.6, s2.7 |
| IR-151 | A cue on a kick must keep its first milliseconds. Use the stretcher's start delay and preferred start pad (Rubber Band's `getStartDelay` and `getPreferredStartPad`; `getLatency` is deprecated), and pre-roll silence equal to the reported latency. | Cue start feel is a DJ's daily test. | TECH | V2-037, ROADMAP stage 1 (engine) | no | confirmed in validation | FreeDJ s2.1, V# (Rubber Band) |
| IR-152 | Offline render of a warp map: set the speed per block from the map, flush the tail, compensate the start latency, map source time to output time. Bungee's grain interface suits maps that jump. Upstream Bungee now ships a forward-only push adapter: read it before writing our own. | Already the V2-037 plan. | TECH | V2-037 | yes | confirmed in validation | FreeDJ s2.8, V# (Bungee) |
| IR-153 | Stem mutes are heard late if the stems are mixed before a single stretcher (FreeDJ measured about 70 to 120 ms with R3, output buffer included; Bungee's 186 ms is an unmeasured estimate). The alternative is one stretcher per stem at about three times the cost. Add "stem mute to sound" to measurement M1, on both orders. | Trellis stem mutes and live stem play depend on it. | TECH | TECH-STRATEGY M1 | no | secondary source (FreeDJ's own figures) | FreeDJ s2.4 |
| IR-154 | The performance check picks the stretch engine per laptop: R3 where it fits, Bungee or Signalsmith where it does not. WSOLA (low quality; 3.6 percent of a Pi Zero core by the author) only for very weak machines. | The low-spec target (HV-086) needs a ladder, not one engine. | ARCH | V2-071 (performance check), HV-086, M1 | no | idea of ours prompted by the tool | FreeDJ s2.5, s2.2 |

### 2.19 AES67, PTP and wired audio

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-155 | Measured clock quality (L-Acoustics lab test, advance manuscript, not peer reviewed): AES67 under 1 microsecond when configured right; Milan under about 0.5; Dante 10 to 20 microseconds nominal and over 100 under heavy load. A wrong PTP domain caused drift until audio was lost. | Shows how good PTP is, and that misconfiguration is the risk. | TECH | V2-063 (v3 part: "AES67 later") | yes | confirmed in validation (single lab study) | sync survey s3, V#12 |
| IR-156 | PTP-aware switches are not required on small and medium networks. What matters is correct QoS, energy-saving Ethernet off, and IGMP snooping for multicast. | Fits "no new hardware". | TECH | V3-004 (session check) | no | confirmed in validation | sync survey s3 |
| IR-157 | First guesses for Combine Link audio: a 1 ms packet (48 samples at 48 kHz; the AES67 mandatory packet time), a receive delay near 3 ms (144 samples, the AES67 guide's starting point), then measure in E3. Real minimum latency is about twice the packet time. | A starting budget with a source. | TECH | E3, V2-064 (v3 part) | no | confirmed in validation (these are configured bounds, not end-to-end measurements) | sync survey V#14 |
| IR-158 | A wired switch adds only tens of microseconds (7.7 to 51 microseconds at the 90th percentile in one engineer's test). The computer and the audio buffer dominate. | Supports "wired is enough". | TECH | V2-064 | yes | secondary source (one engineering write-up) | sync survey V#21 |

### 2.20 Snapcast and multi-room sync

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-159 | Server-stamped chunks played at the stamped time; clients keep their clock synced to the server; drift is fixed by adding or dropping single samples; a play-late buffer of 80 to 100 ms by default; control over JSON-RPC (WebSocket). The "under 0.2 ms" figure is self-reported. | The design to follow for V3-006. | ARCH | V3-006 | yes ("Snapcast's method") | confirmed in validation (accuracy self-reported) | sync survey s2, V#10b |
| IR-160 | In the stream-input block, test both drift fixes: fine adaptive resampling (as NDI follows the sender) and Snapcast's single-sample add or drop. Pick by clicks and CPU. | Backbone decision 5 names resampling only. | TECH | ROADMAP stage 10 | no | idea of ours prompted by the tool | sync survey s2; bridging Q4 |

### 2.21 JackTrip, SonoBus, Jamulus, NINJAM (networked music)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-161 | Define what happens on a buffer underrun before it happens: JackTrip keeps latency constant and plays silence or a repeated packet; SonoBus gives the user a safety-buffer dial. For Combine Link: never a click (fade or hold), log it in the flight recorder, and one safety-buffer dial per link. | A defined behaviour is easier to test than a surprise. | ARCH | V3-004, ROADMAP stage 11 | no | secondary source (design paper and project pages) | sync survey s5 |
| IR-162 | Wi-Fi measured: unicast 5 to 13 ms typical with tails of 20 to 60 ms; multicast with power save adds up to about 100 ms of jitter (not a fixed minimum). Tails break sync. Keep the audio network wired and separate from the control network; phones and tablets use Wi-Fi for control only. | Matches the owner's rule (all live audio wired). | ARCH | V3-004 (check flags Wi-Fi), V3-005 | partly (decision taken; no check) | confirmed in validation | sync survey Q2, V#18, V#19 |

### 2.22 OSC, RTP-MIDI and phone control

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-163 | OSC bundles carry NTP-format time tags (OSC has no clock sync of its own). Use OSC with time tags for the fast control stream. | The accepted design. | TECH | V2-063 | yes | confirmed in validation | sync survey s6 |
| IR-164 | RTP-MIDI repairs lost packets with a recovery journal and no retransmission. For the fast stream: continuous controls are "latest value wins"; state changes repeat until acknowledged. | Fits the two-connection design. | ARCH | V2-063 (v3 part) | partly (two connections chosen) | confirmed in validation (RFC) | sync survey s6 |
| IR-165 | Phone or tablet surface: plain WebSocket, small messages, latest-value-wins, never queued; the control shows its own change at once; test WebTransport later. Open Stage Control (GPLv3, a libre OSC and MIDI controller) is a ready surface to try first. | A fast start for V3-005. | UX | V3-005 | partly | secondary source (no LAN benchmark exists; licence confirmed) | sync survey s9, V#37, V#42 |

### 2.23 Pro DJ Link, StageLinQ, Art-Net and sACN

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-166 | Read-only beat and position from CDJs and Engine hardware: Pro DJ Link uses UDP ports 50000 to 50002 (Absolute Position on 50001); StageLinQ uses UDP 51337 and a BeatInfo service. Both are documented only by outside analysis. Beat Link Trigger (EPL-2.0) is a reference. | The plan's Pro DJ Link item. | TECH | V2-069 (v3 part) | yes | confirmed in validation | sync survey s7, V#22, V#27 |
| IR-167 | Publish our own small beat stream (beat index, phase 0 to 1, BPM, track id) as the lighting and visuals feed. | Same shape other tools use. | TECH | V2-061 | yes (data feed) | confirmed in validation | sync survey s7 |
| IR-168 | Art-Net (UDP 6454) and sACN E1.31 (UDP 5568, multicast) for lighting; unmanaged switches flood multicast. | Open standards. | TECH | V2-063 | yes | confirmed in validation | sync survey s8 |

### 2.24 Bridging closed apps (WDM2VST, FlexASIO, Scream, VBAN, NDI, BlackHole, ReWire)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-169 | Bridge plan for Live: a plugin on the master output writes audio to shared memory with host-time tags, plus Link for tempo. WDM2VST (archived) and VoidLinkAudio show the pattern (named shared memory, lock-free ring, adaptive jitter); reuse the pattern, not the code. | The plan's Live bridge. | ARCH | V3-007 | yes | confirmed in validation | bridging Q1, Q5 |
| IR-170 | For DJ apps that host no plugins: a user-mode virtual ASIO driver clocked by the core (FlexASIO is an MIT-source example; the ASIO SDK has a GPLv3 option since October 2025). Step zero: test each app with an existing virtual ASIO driver first, because rekordbox and Serato may refuse third-party drivers. "No signing needed" is reasoning only. | The plan's bridge, with the honest caveats. | TECH | V3-007 | yes (validated note) | confirmed in validation (a hypothesis until tested) | bridging summary 4, V#23, V#25 |
| IR-171 | Calibrate the bridge with a click: store a per-channel offset in the core and delay the core's own channels to match. Do not rely on an app reading the driver's reported latency. | App-independent. | WoW | V3-007 | yes | confirmed in validation | bridging Q3 |
| IR-172 | Test per-process loopback against an app playing through ASIO before ruling it out. The "loopback cannot see ASIO" statement is reasoning only. | Closes the one rejected route that has no test. | WoW | V3-007 | no | confirmed in validation | bridging V#32 |
| IR-173 | LAN audio needs only a tiny header (rate, width, channels) plus a sequence number and a sender time. Scream shows a 5-byte header and a receive buffer of about four packets. VBAN has a 32-bit frame counter and no clock; NDI's receiver follows the sender's clock by resampling. | Guides the Combine Link packet design. | TECH | V2-063 (v3 part), ROADMAP stage 11 | partly | confirmed in validation | bridging Q4, V#43 |
| IR-174 | BlackHole's lesson: free-running clocks drift. Always tell the user which device is the clock master and which follow. | A common source of silent trouble. | UX | V3-004, V3-003 | partly | confirmed in validation (README) | bridging Q4 |
| IR-175 | A fixed delay is calibrated out; jitter and glitches are what a DJ hears. Set budgets from the tail of the measurement, not from the average. | Where to spend effort. | WoW | V2-064 | partly | idea of ours prompted by the tool | bridging latency section |

### 2.25 Measurement method (papers cited by the sync survey)

| ID | The idea | Why it is better, or what gap it fills | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-176 | Measure like the NIME 2016 authors: a hardware pulse triggers a click, the pulse and the audio are recorded on one recorder, over 1000 trials, and the result reports mean, 99th percentile and maximum. The same method with two machines and one stereo recorder for E3. | Makes M2 and E3 repeatable and honest about tails. | WoW | TECH-STRATEGY M2, E3 | partly (M2 is a "loopback recording") | confirmed in validation | sync survey Q2, V#54, V#58 |
| IR-177 | Published anchors to check our numbers against: USB-MIDI to sound 5 to 9 ms on macOS with small buffers (2016, measured); Windows 11 ASIO round trip 2.5 to 4 ms at 32 to 64 samples on good hardware (user-reported); driver quality varies three-fold. | A sanity range before the first measurement. | WoW | TECH-STRATEGY M2 | no | confirmed in validation for the 2016 study; secondary for the Windows figures | sync survey Q2, V#54, V#55 |

---

## 3. Refinements to items already chosen

Each bullet is a sentence (or two) to add to the item named. The tag in brackets is the idea it comes from. Where an item is only parked or a candidate, the sentence is still written into it, so it is there when the item is picked up.

### V2-001 Crate (the prep app and library)
- Add: "The analysis queue pauses while any deck is playing, or runs at lowest priority on one thread, shows progress, and never touches the audio thread." (IR-028)
- Add: "Analysis can be switched on for import, chosen per data type (grid, key, phrase, vocal), and never overwrites what the user has edited." (IR-010, IR-026)
- Add: "Library sources the user does not use can be hidden." (IR-013)
- Add: "The browser panel has two layouts: a wide prep layout with many columns, and a gig layout with few columns and big rows." (IR-012)
- Add: "Cover art is read in this order and never written: the image inside the tags, a single image in the folder, a JPG named after the track, then album, cover, front and folder names. It is cached in Crate's own folder." (IR-054)
- Add: "Many tracks can be edited at once (genre, comment, rating, colour). A controller button can step a track's colour while browsing." (IR-055)
- Add: "The gig can run on a frozen read-only copy of the library, so a prep change on another laptop cannot reach it (see V2-085)." (IR-052)

### V2-010 Search grammar
- Add: "The grammar also offers filters for locked and constant grids, and `duration:`, `added:` and `crate:`. Fuzzy tempo search uses the pitch range (default 8 percent) and a search range (default 75 percent) and counts half and double time." (IR-036)
- Add: "The same search text works in tracks, crates, playlists and the Crate browser panel. The grammar is shown as clickable chips built by the same parser, and any search can be saved as a smart playlist." (IR-037)

### V2-011 Smart playlists
- Add: "The first operator set is: equals, not equal, greater, less, contains, does not contain, starts with, ends with, is in the range, is in the last, is not in the last. Groups can nest; rekordbox's rule playlists cannot." (IR-005)
- Add: "A smart playlist has a Live Update switch; with it off, a refresh button updates it. A smart playlist can sit inside an ordinary folder." (IR-022)
- Add: "The rule text is the same text as the search grammar, so a saved search and a smart playlist are one thing." (IR-037)

### V2-013 Related Tracks (un-parked 16 Nov)
- Replace the description with: "Conditions the user builds (tempo, key, genre, rating, MyTag, era, label, 'matching' two loaded tracks), a search target (folder or playlist), a base (selected row, master deck or a chosen deck), a Rank column, and conditions kept in folders." (IR-001, IR-002)

### V2-014 Palette playlists and "to play" list (parked)
- Add: "Played tracks are coloured in the list, with a reset. The 'drops each track once played' behaviour is our own option, not confirmed rekordbox behaviour." (IR-006)
- Add: "Up to eight shortcuts to folders or playlists can sit above the tree." (IR-007)

### V2-015 Missing-file manager
- Add: "Relocate lists ambiguous matches for the user to choose instead of taking the first, re-points many tracks at once, matches by filename plus duration plus fingerprint, shows a percentage while it works, and lists files found on disk that are not in the library." (IR-014)
- Add: "A notice at start tells the user when many files are missing. Missing tracks show in a colour and in a Location column." (IR-014, IR-038)

### V2-017 Track identity
- Add: "Identity has two levels: an exact one (hash of the decoded audio plus duration) and a fuzzy one (an acoustic fingerprint) that finds a re-encoded or remastered copy and works out the time offset, so cues and a Trellis follow it. Lookup order: hash, path, then ask the user to relink." (IR-075)

### V2-018 Library comforts (parked)
- Add: "The Prepare list persists. Prepare, History and Files can be docked above or beside the track list, with one button to flip the layout." (IR-023)
- Add: "Crates have sort modes (custom, alphabetical, date), an info footer (track count, total time, size), and 'Show Track in Crates' filters the tree to the crates that hold the selected track." (IR-025)
- Add: "A music drive can be safely ejected from inside the library." (IR-035)

### V2-019 Read-only importers
- Add: "Every outside library is treated as untrusted. Parsers have size limits and catch panics. A bad track is skipped and reported, and the import carries on." (IR-040)
- Add: "Traktor first: make a calibration export (one hot cue, one 4-beat loop, one fade-in, one load marker) and read collection.nml before writing the importer, to settle the cue type values, units and hot cue numbering." (IR-065)
- Add: "Run pyrekordbox (MIT) on the owner's own rekordbox library and compare its output with ours." (IR-146)
- Add: "Keep one track analysed in rekordbox 6 or 7 from the owner's own library as the phrase-test fixture." (IR-147)

### V2-021 Automatic DB backup
- Add: "A migration always makes a backup first. Because a rolled-back version may not read a newer database, the Package Manager's 'go back' restores the matching backup, or refuses with a plain message." (IR-129)

### V2-022 Gig history (un-parked 16 Nov)
- Add: "A session has date, start, end and notes. Each row shows start, end, played time and deck. Tracks played from vinyl can be inserted by hand, and tracks can be marked played or unplayed. Export as TXT, CSV or M3U with timestamps, and drag a session to make a crate." (IR-024)
- Add: "A session can be renamed, locked, split and joined, so an accidental 6-hour session can be split at the break." (IR-024)

### V2-030 Phrase labels, manual (parked)
- Add: "Editing tools: drag a boundary to move it (dragging past another joins them), cut a phrase in two, change a phrase's type from a list, and clear all while keeping the Intro." (IR-008)

### V2-033 Mix-in and mix-out points
- Add: "The analyser pre-fills intro start (first sound) and outro end (last sound above minus 60 dBFS). The user sets intro end and outro start. A track with no markers uses a fixed time." (IR-041)
- Add: "A 'cue the next deck to intro start' button sits beside the countdown of bars to mix-out." (IR-041)

### V2-036 Grid management overhaul
- Add: "The research step compares our grid analysis with grids read from other apps' libraries as an objective check." (IR-148)
- Add: "Locks: a per-track BPM-range lock, a grid lock and a key lock. Re-analysis skips any locked item. A global BPM range is the default." (IR-010, IR-026)

### V2-037 Beat normalisation and the stretch engine
- Add: "The start of a cue uses the stretcher's start delay and preferred start pad, with silence pre-rolled equal to the reported latency, so a cue on a kick keeps its first milliseconds." (IR-151)
- Add: "Engine comparison uses a blind A/B tool (each engine at each speed, files renamed by hash) and two regression tests: a processor-cost ceiling normalised to an FFT calibration, and a cue-transient test." (IR-150)
- Add: "Measurement M1 also records the delay from a stem mute to the sound, with the stems mixed before one stretcher and with one stretcher per stem." (IR-153)
- Add: "The performance check picks the engine per laptop: Rubber Band R3 where it fits, Bungee or Signalsmith where it does not." (IR-154)

### V2-050 and V2-054 Controller mapping and set-up
- Add: "A mapping is one self-describing file with an info header, a schema version and typed options (true or false, a number with a range, a list); the settings page is drawn from the options." (IR-042, IR-045)
- Add: "Changing layer re-reads state so LEDs refresh. Push buttons reset when shift changes, so no input is stuck. LEDs follow engine state and are never written by an input handler." (IR-043, IR-044)
- Add: "Mapping files can be reloaded while the app runs." (IR-045)

### V2-053 Overload indicator
- Add: "The indicator shows a latency-overload flag that clears after 500 ms, an overload count and a usage figure, and the log notes any slow event loop." (IR-048)

### V2-055 Track enrichment layer
- Add: "A 'get this playlist ready' batch runs every pass for a playlist and shows ready or not ready per track (see V2-078)." (IR-027)
- Add: "Stem caches live in Combine's own folder and can be built in advance." (IR-027)
- Add: "Passes never overwrite user edits. A pass for vocal regions can be read from the vocal stem (see V2-084)." (IR-010, IR-015)
- Add: "Before any change to key detection, test libKeyFinder against ours on a small ground-truth set." (IR-058)

### V2-060 Platform direction (seam 4, the command list)
- Add: "Command ids are typed and stable. A renamed command keeps an alias and a removed one is listed as retired." (IR-047)
- Add: "The engine clock's leader can be any deck and changes hands automatically, with a 'steady tempo' option that stops a transition from shifting the master." (IR-061)

### V2-063 Data streams and timing
- Add (v2 part): "The clock uses the `rusty_link` crate (GPL-2.0-or-later) for Link; Link Audio is not wrapped and needs a small shim of ours." (IR-090)
- Add (v3 part): "A stream is announced by name and audio flows only while someone subscribes. Each stream is 16-bit interleaved, mono or stereo, and the receiver adapts to the sender's rate and buffer size." (IR-092)
- Add (v3 part): "Continuous controls on the fast stream are latest-value-wins. State changes repeat until acknowledged." (IR-164)
- Add (v3 part): "The audio packet header carries a format, a sequence number and a sender time. First guesses: 1 ms packets and a receive delay near 3 ms, then measure." (IR-157, IR-173)

### V2-064 Latency budgets
- Add: "Budgets are set from the 99th percentile and the maximum, not the average. A fixed delay is calibrated out; jitter and glitches are what the DJ hears." (IR-175, IR-176)
- Add: "Measurement method: a hardware pulse triggers a click, pulse and audio are recorded on one recorder, over 1000 trials, reporting mean, 99th percentile and maximum." (IR-176)
- Add: "The clock passes Ableton's own alignment test: peers' clicks within 3 ms, and still within 3 ms when the output latency changes." (IR-089)

### V2-065 Performance capture
- Add: "Events carry a flag for hand input and one for events not to be recorded, as CLAP's `IS_LIVE` and `DONT_RECORD`. Parameter ids are stable. Gesture begin and end events are optional, so hand detection must not rely on them." (IR-136)

### V2-068 Deck types
- Add (sampler): "Slots have three modes: Trigger (plays to the end; a press restarts it), Hold (plays while held), On/Off." (IR-030)
- Add (sampler): "A keyboard mode plays one sample or cue at semitone steps. It depends on the stretch engine's quality." (IR-031)

### V2-070 The Kit
- Add: "Pin the CLAP headers to a tagged release and keep a copy in the tree. Do not depend on draft extensions (`undo`, `scratch-memory`, `project-location`, `flush-events`, `param-hovered`, `transport-control`, `triggers`, `tuning`, `webview`); track them." (IR-133)
- Add: "Private extension ids carry a version suffix and a reverse-domain prefix. Their structs only grow at the end. They live in one repository under MIT. A custom feature string such as `x-deck` marks a deck." (IR-134)
- Add: "The core writes tempo, beat, bar, time signature and play flags into every module's transport event each block." (IR-135)
- Add: "Try the module screen as a floating window first, then embedded." (IR-137)
- Add: "The dev host starts from `clap-wrapper`'s standalone build before we write our own." (IR-140)
- Add: "The deck contract is first tested with Surge XT (GPL-3.0, ships CLAP) before a licensed instrument." (IR-141)

### V2-071 Module lifecycle and setups
- Add: "A package label states `requires_core` as a range and names the interface versions it needs and provides, not other modules' versions." (IR-128)
- Add: "A pin can be exact (decided) or a patch-only range such as 1.2.*." (IR-127)
- Add: "A module has a channel (stable or beta), so a new block can be tried without touching a locked gig setup." (IR-102)

### V2-072 The Package Manager
- Add: "An install is built beside the old version, checked (file hashes, entry file loads for the right architecture), and only then does a `current` pointer file flip, written atomically. Any failure changes nothing." (IR-104, IR-126)
- Add: "Files are stored by hash and shared between versions. Updates are delta at file level first; large files may use chunks. Modules are stored as many files, not one pack." (IR-105, IR-126)
- Add: "One state file is the single truth, checked after every install, so the Package Manager never says 'update available' for an update that already failed." (IR-103)
- Add: "User data (settings, libraries, presets) lives outside the package store. Rollback and uninstall never touch it." (IR-129)
- Add: "The Package Manager carries two public keys from the first release, so a lost or stolen key can be replaced without a trust gap." (IR-112)
- Add: "The catalogue falls back to the last verified cache, then to the bundled list. It has size limits." (IR-110)
- Add: "Signing uses the minisign format, with `minisign-verify` in the Package Manager." (IR-125)
- Add: "Each module shows disk use, a 'keep N versions' setting, a cache-clear button and a Repair action." (IR-100, IR-109)
- Add: "The Package Manager installs per user with no administrator rights, in a short path, and the store can be moved to another drive. It checks the path (length, network drive) before installing." (IR-101, IR-121)
- Add: "An offline bundle states plainly what it does not contain. An update pack holds only changed files against a stated catalogue number." (IR-106)
- Add: "Gig lock mechanics: a lock file holds a hash of the installed set; the app checks it at start; a named mutex stops the Package Manager starting while the app runs; the store can be read-only while locked; a gig-ready check runs before locking." (IR-130)
- Add: "Command-line mode: apply a bundle, lock, roll back, export a setup." (IR-117)
- Add: "Self-update swaps files when the old Package Manager exits. There is no resident helper, and no Package Manager update during a gig lock." (IR-116)
- Add: "Every release is installed on a clean Windows 11 with Defender and Smart App Control on, and the unsigned Package Manager is run from a USB bundle under the gig laptop's real Defender rules." (IR-097, IR-114)

### V2-073 Plugin slots
- Add: "A C-level VST3 host is possible through Steinberg's C API headers (BSD-3-Clause). Do not use `nih-plug` for hosting." (IR-142)
- Add: "Workers are one per plugin or grouped, chosen per plugin by measured delay (experiment E2)." (IR-143)

### V2-074 Crate as the one audio file manager
- Add: "For loudness, `libebur128` (MIT; EBU R128 against minus 18 LUFS) is the first candidate." (IR-063)

### V2-075 Crate: any library in, any library out
- Add: "Each MP3 is classified (no info frame; valid LAME tag; info frame without a valid LAME tag) and the class, the decoder and the offset are stored. A test set holds one MP3 of each class, checked in each app. The offset shown to the user comes from the import profile." (IR-078)
- Add: "Export limits per target and overflow rules: extra hot cues become memory cues or are dropped, long names are cut, a variable grid is flattened to one anchor with a warning. Each change is reported." (IR-077)
- Add: "Playlist formats also include M3U8, PLS, TXT and CSV." (IR-057)
- Add: "Engine DJ export waits until one real exported drive has been inspected." (IR-070)
- Add: "Read rekordcrate's limits: no encrypted newer exports, no desktop database, and its writer does not recalculate header sizes." (IR-145)

### V2-076 Controller cues (Trellis)
- Add: "The record button flashes while armed and goes solid at the first move. One key arms and stops." (IR-019)
- Add: "Parameter events use stable ids and carry a hand flag and a do-not-record flag; the hand flag, not the optional gesture events, drives hand detection." (IR-136)
- Add: "Optional export hint: a memory cue named 'Trellis: <move>' at each cluster of moves (see V2-079)." (IR-178)

### V2-077 The track standard
- Add: "Positions are stored in sample frames at a declared rate and decoder origin. Each imported value keeps its source unit and rounding, its slot numbering, and a raw copy of the source data, so an export can put values back exactly." (IR-076)
- Add: "A versioned JSON Schema is published with the standard." (IR-087)

### V3-003 and V3-004 Master controls and session set-up
- Add: "The session check tests that UDP port 20808 and multicast reach the other laptop, flags a firewall or a VPN, flags a managed switch that blocks multicast, asks for energy-saving Ethernet to be off, and flags any live-audio link that goes over Wi-Fi." (IR-091, IR-156, IR-162)
- Add: "Each link shows its delay, buffer fill and drift live, with one safety-buffer dial, and shows which device is the clock master and which follow." (IR-093, IR-174)
- Add: "On a buffer underrun the sound fades or holds, never clicks, and the flight recorder logs it." (IR-161)

### V3-005 Phone or tablet surface
- Add: "Plain WebSocket with small latest-value-wins messages; the control shows its own change at once. Open Stage Control (GPLv3) is the first surface to try over OSC." (IR-165)

### V3-006 Multi-room playback
- Add: "The drift fix is tested two ways: fine adaptive resampling, and Snapcast's single-sample add or drop." (IR-160)

### V3-007 The bridge
- Add: "The Live bridge plugin can be one of our own blocks wrapped as VST3 with `clap-wrapper`." (IR-096)
- Add: "A first Live-to-core audio test can use VoidLinkAudio (GPL-2.0-or-later, alpha)." (IR-095)
- Add: "Before rejecting loopback capture, test per-process loopback against an app playing through ASIO." (IR-172)

### ROADMAP and TECH-STRATEGY
- ROADMAP stage 1 and 2 gate: add "the clock passes Ableton's 3 ms alignment test, including a change of output latency." (IR-089)
- ROADMAP stage 5 "to check": add "module screen as a floating window first, then embedded; the host thread-pool extension for scheduling across cores." (IR-137, IR-138)
- TECH-STRATEGY section 8, M2 and E3: add the measurement method of IR-176 and the sanity anchors of IR-177.
- TECH-STRATEGY section 8, M1: add the stem-mute delay of IR-153.

---

## 4. New candidates for the owner

**Applied 13 Nov:** these are now rows V2-078, V2-079, V2-080, V2-081, V2-082, V2-083, V2-084, V2-085, V2-086 in BACKLOG-v2.md (status candidate). The refinements in section 3 have been written into their items.

Nothing here is chosen. IDs are placeholders. Effort: S days, M 1 to 2 weeks, L several weeks, XL a month or more. A visual addition has its own on/off setting (standing rule).

| ID | Item | Source | What / why | Fit | Tranche | Effort | Depends | Status |
|---|---|---|---|---|---|---|---|---|
| V2-078 | **Set check: is this playlist gig-ready?** | IR-027, IR-130, IR-014 (Serato stems crate; the Package Manager's gig-ready check; rekordbox's missing-file notice) | One page for a playlist or a gig. It says, per track: file present on this laptop, analysed, grid checked or locked, cues present, stems ready, Trellis blocks present, loudness known. A "get it ready" button runs the missing passes in the background (never while a deck plays). Ends with one line: ready, or what is not. Goes beyond the Package Manager's laptop check: it checks the music. | good | v2 | S to M | V2-015, V2-017, V2-055, V2-036 | candidate |
| V2-079 | **Trellis hint markers in export packs** | IR-178 | Optional per export: a memory cue named like "Trellis: filter sweep" at each cluster of moves, so the other app shows where moves happen. The full data stays in our file; the report says it was not carried. | partial | v2 | S | V2-076, V2-077 | candidate |
| V2-080 | **Export a trellis or a captured performance as a DAW project** | IR-074 | Write DAWproject (open, MIT, Bitwig and PreSonus) with the track, its parameter curves in beats and the effect settings, for opening in a production tool. Serves the owner's aim to bridge DJing and production. Round-trip import is a later step. | good | v2 | M to L | V2-076 (second wave), V2-065, V2-077 | candidate |
| V2-081 | **Our blocks as plug-ins for other hosts** | IR-140, IR-096 | Use `clap-wrapper` (MIT) to build a block as a VST3 or a standalone program. Gives the Kit a standalone dev host, lets a Harvesta filter or the drum machine run in a DAW, and could be the Live bridge plugin. | good | v2 | M | V2-070 (Kit 1.0) | candidate |
| V2-082 | **Cue offset tool** | IR-079, IR-078 | Shift all of a track's cues and grid by plus or minus 1 or 10 ms with a preview, and one "apply this offset to this import" button. For the case where an imported MP3 sounds late. | good | v2 | S | V2-017, V2-075 | candidate |
| V2-083 | **Track list: mini overview waveform and key colour** | IR-056 | A tiny cached waveform in each row and a colour for the key column, to see structure and key fit while browsing. Needs a cached overview in the database. | good | v2 | M | V2-001, V2-055 | candidate |
| V2-084 | **Vocal regions from the vocal stem** | IR-015 | An enrichment pass that marks where the vocal stem is active, shown as a strip on the waveform, to avoid vocal clashes when choosing a mix point. No extra model. | partial | v2 | M | HV-084, V2-055 | candidate |
| V2-085 | **Gig library copy** | IR-052 | Before a gig, make a frozen read-only copy of the library for the gig session. Prep edits go to a working copy and can be merged afterwards. Keeps a prep experiment on another laptop away from the gig. | good | v2 | S to M | V2-021, V2-001, V2-072 | candidate |
| V2-086 | **Copy cues, loops and grid between two tracks** | IR-083, IR-075 | Copy a cue set from one track to another (two edits or a remaster of one song), with the time offset found by audio match. The Trellis "copy to another track" idea for ordinary cues. | partial | v2 | S to M | V2-017 (fuzzy identity), V2-001 | candidate |

No new v3 candidates: every v3 idea in the reports refines an existing v3 item (section 3).

---

## 5. Top fifteen: the most value for the least effort

In order. Each is small and most are rules rather than features.

1. **IR-028 The analysis queue never starves the audio.** Pause while a deck plays. The commonest cause of a gig-day glitch, one rule to write.
2. **IR-010 Re-analysis never overwrites the user's edits.** Protects hours of grid and phrase work; a rule plus per-type analysis buttons.
3. **IR-129 Backup before a migration, and keep user data outside the package store.** Without it a "go back" can leave a library the old version cannot open.
4. **IR-104 and IR-126 Install beside, check, then flip a pointer.** A failed update changes nothing. One design decision, no extra feature.
5. **IR-065 Calibration export before the Traktor importer.** Ten minutes settles units and numbering that community sources disagree on.
6. **IR-040 Importers survive bad files.** One damaged USB stick must never stop an import.
7. **IR-176 Measure by tails with a hardware pulse.** Makes M2 and E3 honest; budgets come from the 99th percentile.
8. **IR-089 Ableton's 3 ms alignment test as the clock's gate.** A ready, objective test for stage 1 and 2.
9. **IR-133 Pin the CLAP headers and use no draft extension.** Keeps every module built today working.
10. **IR-141 Prove the deck contract on Surge XT.** A real, free instrument that ships CLAP, long before a licensed one.
11. **IR-112 A second public key from the first release.** Removes the trust gap if the signing key is ever lost.
12. **IR-037 One grammar for search and smart playlists, shown as chips.** Two features from one parser.
13. **IR-014 Relocate that lists ambiguous matches and finds unimported files.** The everyday library repair, done properly.
14. **IR-041 Mix points pre-filled from first and last sound.** Half the marking is done for the DJ.
15. **IR-091 The session check's list (multicast, UDP 20808, firewall, energy-saving Ethernet, Wi-Fi flagged).** Gives the "automatic check" its content.

Near misses: IR-019 (the Trellis record button feel), IR-136 (hand and do-not-record flags), IR-075 (fuzzy track identity), V2-078 (set check).

---

## 6. Things to avoid: rules for us

1. **No always-on helper service.** It fails to start, uses CPU, and needs administrator rights (Native Access). (IR-119)
2. **No web view for the manager's screen.** Idle memory and many helper processes (Adobe, Epic). (IR-122)
3. **No hidden, elevated, scripted installs.** One visible prompt per action, per-user installs, tested with real antivirus on. (IR-113, IR-097)
4. **No update prompt that blocks starting the app**, and no update policy stored where the updater can rewrite it. (IR-123)
5. **No "update available" loop.** One state file, checked after every install. (IR-103)
6. **No online-only install, activation or sign-in.** No offline mode that covers licences only. (IR-120, IR-107, IR-032)
7. **No folder collisions, long paths or network drives for the package store.** Check before installing. (IR-121)
8. **No removal of the previous version by default.** Rollback must be one step and need no network. (IR-099, IR-123)
9. **No hash file beside the download as the only trust.** Sign the catalogue, and give it a freshness number. (IR-110, IR-111)
10. **No re-analysis that overwrites user edits.** (IR-010)
11. **No analysis that competes with the audio thread.** (IR-028)
12. **No data written into music files or tags.** Not My Tag into comments, not the key into a tag, not cues into Serato tags (except inside an export-pack copy). (IR-004, IR-021, IR-082)
13. **No identity by path alone, and no identity by PCM hash alone.** Use both, plus a fuzzy match. (IR-075)
14. **No mood-locked or hidden label sets.** One uniform, editable set. (IR-009)
15. **No first-match relocate.** Show the ambiguous matches. (IR-014)
16. **No unrecoverable deletes of a user's creation.** A deleted Flip cannot be recovered; Trellis keeps history and undo. (IR-020)
17. **No stringly-typed commands that break when renamed.** Typed ids with an alias table. (IR-047)
18. **No two UI systems and no user-built layout language.** One toolkit, a theme file. (IR-051)
19. **No manual loading of a controller mapping before the device works.** Auto-detect. (IR-046)
20. **No feature tiers and no paid expansions.** Everything in. (IR-018, IR-033)
21. **No cloud-only features and no creeping online ties.** (IR-017, IR-032)
22. **No library write from outside tools.** Crate is the only writer of its database; other apps' libraries are touched only through files. (IR-069)
23. **No live audio over Wi-Fi.** Tails of 20 to 60 ms (and about 100 ms of multicast jitter) break sync. (IR-162)
24. **No copying of Link's weak point.** Phase can drift after stop and resume; re-align on resume. (IR-066)
25. **No dependence on a draft CLAP extension** or on optional gesture events. (IR-133, IR-136)
26. **No Engine DJ library written from the old documentation.** (IR-070)
27. **No sidecar that is orphaned when a file moves.** Attach by fingerprint and keep orphans. (IR-080)

---

## 7. Not brought home, and why

### 7.1 The owner has already decided against it
- **Auto DJ fallback, intro/outro-driven auto mix (Mixxx), Mix Point Link as live auto-start (rekordbox).** V2-043 is rejected; the owner hand-mixes on the DB2. The prep metadata part is V2-033 (kept).
- **Flip as a separate feature (Serato), Instant Doubles, Pitch Play as a DJ-deck feature, Practice mode.** V2-040, V2-041, V2-044, V2-045 are rejected. Flip is covered by Trellis and performance capture; Instant Doubles by Traktor's Duplicate Deck; Practice mode by the internal mixer. (Pitch Play survives only as a sampler keyboard mode, IR-031.)
- **Scripting for mappings (Mixxx JavaScript).** V2-051 stays rejected until the owner says otherwise.
- **A workaround for apps that lock themselves to their own hardware (Serato, Pioneer).** The owner's decision on V3-007.

### 7.2 It rests on a claim the validation corrected or found wrong
- **"Phrase-aware beat jump or sync" as something rekordbox adds.** Wrong: rekordbox jumps by beats only. Phrase Sync is a djay Pro 6 feature (vendor claim, TrackSense page, 2 Dec 2026; IR-258), so it is not our original idea.
- **Mix Point Link is a Professional-plan feature; vocal detection is Professional-only.** Wrong in both cases. No design depends on them.
- **"Since 6.7.3 rekordbox edits cue, grid and playlists in Export mode."** Wrong (Beatport Streaming only). The lesson (a prep screen usable with no deck) stands on the 7.2.18 manual (IR-012).
- **Serato "cannot nest smart crates".** Wrong. Our edge is nested rule groups, not nested crates (IR-005, V2-011).
- **Serato Practice mode has a laptop mixer and a headphone cue.** Wrong: that is the paid Serato Play.
- **"Smart Fades" as a Serato feature.** No such feature; probably Serato Fade FX.
- **Serato stems are computed live from ordinary files.** Corrected: analysed once and cached on disk. Only the cache idea (IR-027) is brought home.
- **Mixxx key accuracy of 36 percent (2019, 12 apps).** No source found; do not quote it. Only the opt-in KeyFinder point is kept (IR-058).
- **Mixxx LV2 plugins in 2.5.** Wrong attribution; LV2 is not on Windows in Mixxx. No plugin lesson.
- **Mixxx "libKeyFinder not in official builds".** Wrong; it is opt-in since 2.3.
- **Mixxx Macros as a shipped feature.** Never shipped; used only as a design precedent (IR-062).
- **Mixxx "Analyze view is a work queue with progress".** Not in the manual. The queue rule is our own (IR-028).
- **Mixxx EffectUnit with 4 knobs and 4 buttons.** Three of each; irrelevant detail.
- **The 100 to 200 ms Link Audio latency as a fact.** One hobby blog on Wi-Fi. A planning guess only.
- **"Link Audio is UDP".** Not stated in anything read.
- **"AES67 needs only 2 ms packet time".** Wrong: the mandatory packet time is 1 ms (IR-157 uses the right figure).
- **"Wi-Fi multicast has a 100 ms minimum delay".** Wrong: up to about 100 ms of jitter.
- **"Loopback cannot see ASIO audio" as a vendor statement.** No vendor says it. It is reasoning, so IR-172 tests it.
- **Velopack as the Package Manager's base.** Checked and ruled out (one `current` folder, Authenticode only). Only its delta idea is kept.
- **"Authenticode is low value on a personal laptop".** Wrong; Defender rules can block unsigned programs from USB. Handled by IR-114.
- **"ArtCraft's launcher uses SHA-256 only and has no catalogue".** Wrong; it has a signed catalogue (IR-110).
- **FreeDJ's "Bungee latency about 186 ms".** Unmeasured. Used only as a thing to measure (IR-153).

### 7.3 It could not be verified
- Related Tracks "freeze to a playlist", cog options (rekordbox); Collection Radar needing the internet; MyTag "four groups"; palette "three banks"; "38 columns"; TAG-list auto-remove; phrase names per mood; "grid change forces re-analysis"; Serato smart-crate operators "starts with" and "BPM greater"; the "20 rule" limit; a Serato grid lock and double/halve BPM; Slicer; the `_Serato_` folder database role; Mixxx's X1 MK1 mapping being HID; HID API names; DDJ-REV1 setting example; the `~key:` compatibility rule; Traktor LEN unit and hot cue numbering (settled by IR-065); Traktor Pro 4 Link and start/stop in NI's pages; Serato and Traktor Link start/stop; rekordbox Link version; Link Audio in every Live edition; JetBrains' auto-update default and three-day cleanup; Steam client footprint and user-side pin; Splice's mechanism; UA Connect's macOS helper; a CLAP drum machine; Vital's CLAP build; Rubber Band R3 and Bungee latency figures; FreeDJ's CPU and Pi numbers (author's, ARM); Sonos and AirPlay 2 timing; ShowKontrol; VirtualDJ's OS2L lighting integration. None of these supports an idea above; each is listed so nobody builds on it by mistake.

### 7.4 It does not fit the owner's setup or rules
- **Collection Radar, Streaming Radar, Cloud Library Sync, streaming services.** Offline gigs.
- **Pad modes, Pitch Play pads, Slicer and Loop Roll pads.** The X1 MK1 has no pads; parity covers the rest.
- **rekordbox mood-gated phrase labels.** Hidden and fixed.
- **Per-drive databases (VirtualDJ) and tag-embedded data (Serato).** Our data is in Crate; the export pack carries copies.
- **Dante, RAVENNA virtual sound cards, NDI SDK, VB-Cable and Voicemeeter as products.** Paid, proprietary or bundling-restricted; no new hardware or licences. (Voicemeeter's virtual ASIO is only a stand-in for the step-zero test, IR-170.)
- **A kernel audio driver; ReWire; ReaStream; ASIO Link Pro.** Signing burden, discontinued or wrong shape.
- **ARA 2, NKS, LV2, Audio Units, AAX, Web Audio Modules.** Not fit for a Windows engine contract (ARA 2 may help a later sample-editing module).
- **Ableton Max for Live, Live Object Model, remote scripts and OSC add-ons.** Community-documented and fragile.
- **Tauri updater, WinSparkle, Squirrel, MSIX and App Installer as the Package Manager's base.** Web view, no delta, dormant or heavy. Only their manifest, signing and block-hash ideas are used.
- **WSOLA as a main engine; FreeDJ's GPL code in any public build.** Low quality; private builds only.
- **VR streaming ideas (timewarp, space warp, prediction of control values).** The transfer to controls is reasoning only and was not re-checked.
- **NINJAM's "play one interval late" trick.** Low value for a wired, same-room setup.
- **Optional file-tag writing (Mixxx), tags in Comments (rekordbox), Serato-style tag storage.** The hard rule.

### 7.5 Held until a check is done
- **Serato 5.0 "Protect Library".** Read it before the sidecar idea (IR-021) is specified.
- **Traktor Pro 4 Link and MIDI clock.** Look at the LINK button on the real install (IR-066).
- **A third-party virtual ASIO driver in rekordbox, Serato and Traktor.** Test with Voicemeeter's driver before any bridge work (IR-170).
- **Per-process loopback against an ASIO app** (IR-172).
- **Unsigned Package Manager from a USB bundle under the gig laptop's Defender rules** (IR-114).
- **Mixxx per-file licence headers** (GPL 2 only or later) before Mixxx code and GPL 3 code are built into one program (TECH-STRATEGY section 8).

## Added 15 Nov: Native Instruments Massive XL (user shared the product page)

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-179 | Make a synth patch from a piece of audio (Massive XL's preset generator) | Turns a sample, a clip or a stem into a playable starting sound | user experience | V2-096 | no | secondary source | magneticmag.com, Oct 2026 |
| IR-180 | One-click variations of a sound (Massive XL's Mutator) | Fast exploration without menu diving | user experience | V2-096 | no | secondary source | magneticmag.com, Oct 2026 |
| IR-181 | Stem separation inside the instrument | Stems as sound sources; Combine Pro already has stems (HV-081) and Crate clips | way of working | V2-096, V2-074 | partly | secondary source | magneticmag.com, Oct 2026 |

| IR-182 | Pad groups with choke groups and per-pad swing, as in Maschine | Live beats feel; choke stops open hats ringing over closed hats | MOD | V2-097 | yes | user via research chat, 16 Nov | Maschine (NI) |
| IR-183 | Patterns, scenes and arranger, with quantised scene launching | Build and perform a beat live without stopping the mix | MOD | V2-097 | yes | user via research chat, 16 Nov | Maschine (NI), Ableton session view |
| IR-184 | Note repeat, plus scale and chord modes taking the key from the playing track's Open Key | Pads are always in key with the track being mixed | UX | V2-097 | yes | user via research chat, 16 Nov | Maschine (NI) |
| IR-185 | Sample from a deck, stem or master straight to pads, then auto-slice | Turns any playing track into a playable kit | MOD | V2-097, V2-074 | yes | user via research chat, 16 Nov | Maschine (NI) |

## Added 17 Nov: stems best of breed (research note reference/research/v2/stems-best-of-breed.md)

Nothing here is chosen. The user vets each row.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-186 | One-press acapella and instrumental on a Stem Deck (vocal stem only, or all but vocal) | Fast mashups and clean intros; no such shortcut in Harvesta today | UX | Stem Deck, HV-081 follow-up | no | documented | stems best-of-breed 2026-11-17 (VirtualDJ manual, Serato and Engine DJ support pages) |
| IR-187 | Stem EQ modes on the mixer EQ (remove or isolate vocal, instrument, beat with one knob) | Uses the mixer knobs DJs already reach for | UX | Stem Deck, X1 mapping | no | documented | stems best-of-breed 2026-11-17 (VirtualDJ EZRemix / ModernEQ / Stems) |
| IR-188 | Stem-specific effect presets (vocal echo, vocal reverb, instrument echo, beat-grid slice) on pads | One touch instead of routing FX send by hand | MOD | Stem Deck, deck FX | partly (FX send per stem exists) | documented | stems best-of-breed 2026-11-17 (VirtualDJ Stems FX pad, Serato Stems Echo, rekordbox STEM FX) |
| IR-189 | ACTIVE STEM solo mode as well as mute | Solo one stem with one press | UX | Stem Deck | not checked | documented | stems best-of-breed 2026-11-17 (rekordbox FAQ) |
| IR-190 | Optional 3-stem mode (vocal, instrumental, drums) | Lighter job where the bass split is not wanted | way of working | HV-145 settings | no | documented | stems best-of-breed 2026-11-17 (rekordbox) |
| IR-191 | "Sample over the track mutes the matching stem" (vocal swap, re-drum) | Live remix without hand-muting | MOD | sampler, V2-097 | no | secondary source | stems best-of-breed 2026-11-17 (VirtualDJ 2025 StemSwap, Digital DJ Tips) |
| IR-192 | Sum-to-input check after any new device or model run (parts must add back to the mix, else redo on the CPU path and remember the device) | Catches a bad iGPU or fp16 result before it reaches the stem cache | way of working | HV-142 item 1 | no | documented (own REA) | stems best-of-breed 2026-11-17 (The DJ Toolbox stems worker) |
| IR-193 | Vocals-only "best quality" upgrade pass with a vocal specialist model, run when idle and stored beside the four stems | The largest published vocal gain is in specialist models (Multisong vocals 11 to 12.3 against 8.2 for htdemucs) | quality | HV-173, HV-145 Experimental line | partly (vocal model exists, upgrade later planned) | secondary source (leaderboards) plus papers | stems best-of-breed 2026-11-17 (MVSep, SCNet and Mel-Band RoFormer papers) |


## Added 19 Nov: CrateBridge (research note reference/research/v2/cratebridge.md)

From the product's public page only (no REA, not a covered vendor). Nothing here is chosen. The user vets each row.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-194 | A library health dashboard: counts of missing files, duplicates, messy tags, and tracks with no key or BPM, each one click from a fix list | One screen tells the DJ what to tidy before a gig | UX | Crate, V2-074, HV-138 audit | partly (HV-138) | documented (public page) | CrateBridge home page 2026-11-19 |
| IR-195 | An Import List: a staging area where new songs wait until the user adds them to the library | Nothing touches the library by accident | UX | Crate | partly (import preview) | documented | CrateBridge 2026-11-19 |
| IR-196 | Request list to playlist: paste or forward a client's song list (a wedding, a club night), match it to the library, make a playlist and flag the songs we lack | A real working-DJ chore done in one step | MOD | Crate, with HV-170 phone requests | no | documented | CrateBridge 2026-11-19 |
| IR-197 | An assistant that proposes library clean-ups and playlists and waits for approval before changing anything | Fits our rule: propose first, change only on a yes | UX | Combine Assist (read-only first) | partly (Assist) | documented (how it works is not stated) | CrateBridge 2026-11-19 |
| IR-198 | Relocate missing tracks in bulk, including streaming-service entries | Recovers a library after a drive or folder change | UX | Crate | partly (Missing tracks) | documented | CrateBridge 2026-11-19 |
| IR-199 | Cloud sync of one library across computers and several DJ apps | Their main product; for us the part that fits is Crate-to-Crate hand-over, not cloud, and never writing into another app's library or tags | AVOID (cloud and write-back) | V2-077, V3-010 | yes (V2-077, v3) | documented | CrateBridge 2026-11-19; IR-004 rule |


## Added 19 Nov: Warp Me (research note reference/research/v2/warp-me.md)

From the product's public page only (no REA, not a covered vendor). Nothing here is chosen. The user vets each row.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-200 | Check the grid bar by bar and flag only the doubtful stretches, with Next and Check buttons that jump between them | The DJ listens to a few bars, not the whole song | UX | HV-135 (grid suspect queue), HV-123 later | partly (HV-135) | documented (public page) | Warp Me page 2026-11-19 |
| IR-201 | An "original tempo" view: draw how far one fixed tempo drifts from the real beats | Shows at a glance why a song needs a moving grid, and when Constant is enough | UX | HV-123 later, the "~" drift mark | partly (drift mark) | documented | Warp Me 2026-11-19 |
| IR-202 | Play a metronome on the new grid before accepting it | A quick ear check with no waveform reading | UX | HV-123, HV-169 | no | documented | Warp Me 2026-11-19 |
| IR-203 | Nudge the downbeat one beat at a time with two arrows | The commonest grid fix, in one press | UX | HV-169 | partly (grid edit) | documented | Warp Me 2026-11-19 |
| IR-204 | Choose how fine the moving grid is: a marker per beat, per bar or every 8 bars | A coarser grid is steadier on a tight drummer; a finer one follows a loose one | MOD | HV-123 later, specs/dynamic-grid-1.2.md | partly | documented | Warp Me 2026-11-19 |
| IR-205 | Be honest on free-tempo or beatless material: say it needs manual work instead of drawing a confident grid | Matches HV-123's finding that Follow can land worse than Constant on ramping songs | way of working | HV-123 later | partly | documented | Warp Me 2026-11-19 |


## Added 20 Nov: iZotope Photon (research note reference/research/v2/izotope-photon.md)

From public coverage and a read-only look at the installed folder (no REA yet; coverage of Photon by the NI agreement is unclear and flagged). Nothing here is chosen. The user vets each row.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-206 | Drum stems split into kick, hi-hat, snare, toms and cymbals as a second pass | Lets a DJ drop only the kick or hats; fits Forage and the sampler | MOD | Stem Deck, Forage, V2-122 | no (VirtualDJ's earlier engine had 5 stems; none planned here) | documented (launch coverage) | iZotope Photon 2026-11-20 |
| IR-207 | GPU stem separation through DirectML (Windows, any vendor) as an optional path, falling back to the CPU | A shipping product uses it; same question as the iGPU bench | quality / speed | HV-142 iGPU bench | partly (bench switch exists) | documented | Photon install folder, coverage |
| IR-208 | Purpose-trained models per job (music, drums, dialogue) instead of one network | Better results per job, at the cost of more downloads | quality | stems programme, later 1.x | partly (vocal model) | documented | Photon coverage |
| IR-209 | Fetch the models on first use rather than in the installer | Same as ours (the "models" release); keeps the installer small | way of working | HV-145 | yes (already how we do it) | documented | Photon install folder (no model files on disk) |


## Added 28 Nov: Taktix (public promo video of an unreleased passion project, seen as 7 screenshots)

Ideas only: no copying of its look, no specs taken from it. The user, 28 Nov: "most of the things that have been produced can go into the IDs register, if not every single one of them." Marked user-chosen for the register below, not yet rows; Strategy will propose an order.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-210 | Per-track Enhance: genre preset, loudness target, Glue/Tape/Tone/Push controls, hold-to-compare | A one-stop mastering-style pass per track, set up in Crate not the DJ tool (user: "part of an enhanced setup in Crate, not in the DJ tool") | MOD | Crate, V2-074 (editor) | no | documented (promo video, unreleased) | Taktix promo video, 7 screenshots, 2026-11-28 | *(workstream: WS5, 28 Nov)*
| IR-211 | Named auto hot cues: Intro, Drop, Outro, first beat, first drop, first breakdown | Cues the DJ actually wants, named and placed automatically rather than generic numbered slots | UX | V2-074 (Cue points tab), analysis | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS1, 28 Nov)*
| IR-212 | Key Sync as its own dedicated button | A one-press action distinct from tempo SYNC | UX | deck controls | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-213 | A Prepare button on a deck that opens Crate's editor directly | Removes the "find the song in the library, then edit it" detour | UX | deck controls, V2-074 editor | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-214 | Enhance rebalancing the stems per preset | Mastering-style enhancement applied per stem, not just the mix | MOD | V2-074 editor, stems | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS5, 28 Nov)*
| IR-215 | A hide-mixer toggle for bigger decks | More waveform/deck space when the mixer isn't needed on screen | UX | deck layout | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS4, 28 Nov)*
| IR-216 | Waveforms arranged across the top of the screen as a layout choice | An alternative deck layout to the usual side-by-side | UX | deck layout | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-217 | A Stems column in the library table with a status badge | Shows at a glance which tracks have stems made, without opening each one | UX | V2-074 (Tracks shelf table) | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-218 | Best-quality stems swapped in automatically once ready (an option, off by default) | Start with a quick pass, upgrade silently when the better one finishes | UX | stems programme | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-219 | Quick-then-best stems: a fast pass immediately, a better pass in the background (off by default; needs a Yoga heat check) | Same idea as IR-218 from the processing side; ties to the Photon/HT-Demucs bench-off | quality / speed | stems programme, [[stems-photon-two-engines]] | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-220 | Acapella / Instrumental / Drums / All one-press buttons | Extends IR-186's acapella/instrumental shortcut with Drums and an explicit All | UX | Stem Deck, IR-186 | partly (IR-186) | documented | Taktix promo video 2026-11-28 | *(workstream: WS4, 28 Nov)*
| IR-221 | 3-band EQ plus a filter per stem | Finer control than one EQ/filter on the whole mix | MOD | stems, deck controls | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS4, 28 Nov)*
| IR-222 | Effects aimed at one target: Deck / Drums / Bass / Vocals / Other | Lets an effect act on a single stem instead of always the whole deck | MOD | effects, stems | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS4, 28 Nov)*
| IR-223 | FX tails ring out naturally when an effect is switched off | Avoids an abrupt cut; a small but noticeable mix-quality detail | quality | effects engine | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS4, 28 Nov)*
| IR-224 | "Make it mixable": builds a DJ intro or outro from the song's own stems | Turns a track with a hard start/end into one that mixes cleanly, without a separate edit tool | MOD | V2-074 editor, stems | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS2, 28 Nov)*
| IR-225 | Saved edit versions, with a version picker on the deck (user wants this in Harvesta) | Lets the DJ switch between edits of the same song live, not just in Crate | UX | V2-074 (stem versions), deck controls | no | documented | Taktix promo video 2026-11-28; user wants it in Harvesta specifically | *(workstream: WS2/WS3, 28 Nov)*
| IR-226 | Arranging on stem lanes: slice, erase, fade, add a crash | A lightweight per-stem arrangement editor, short of a full DAW | MOD | V2-074 editor, stems | no | documented | Taktix promo video 2026-11-28 | *(workstream: WS2, 28 Nov)*
| IR-227 | Effect recipes: named presets such as "Echo out", "Washout" | One-press combinations instead of setting several effect parameters each time | UX | effects | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-228 | "(varies: type to set all)" placeholder text in multi-edit fields | Clear multi-edit convention when selected tracks don't share a value | UX | V2-074 (Track info tab, multi-select edit) | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-229 | Quick filter buttons (one-press common filters) | Faster than opening a filter panel for a common case | UX | search/filter UI | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-230 | Filing rules by release type, with a live preview | Lets the folder template branch by release type (single, EP, album, etc.) and shows the result as it's set up | MOD | V2-127 (setup guide's folder template) | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-231 | A Featuring field (separate from the main artist field) | Credits a featured artist distinctly rather than folding it into the artist or title text | MOD | V2-074 (Track info tab fields) | no | documented | Taktix promo video 2026-11-28 | *(workstream: not in the six workstreams, 28 Nov)*
| IR-232 | **User's own addition, 28 Nov:** Stem ARRANGEMENT — start and stop individual stems live to build a curated arrangement, with the original song and its stems kept; includes FX/filter/isolator automation. The path to whole-mix performance capture | Goes beyond stem muting into a performed arrangement, captured; ties into V2-110 and V2-080's performance-capture work | MOD | V2-074 editor/stems, V2-110, V2-080 | partly (V2-110, V2-080 exist) | user's own idea, not from Taktix | user, 28 Nov | *(workstream: WS2, 28 Nov)*
| IR-233 | **User's own addition, 28 Nov:** a two-deck "vinyl" skin — platters, plus a classic large-dial analogue-style mixer under the decks, as an optional skin (user still thinking about the look) | An alternative visual skin for users who want a turntable/analogue look | UX / skin | deck layout, skins | no | user's own idea, not from Taktix; look not yet decided | user, 28 Nov | *(workstream: WS6, 28 Nov)*
| IR-234 | **User's own addition, 28 Nov:** a big-pads mode for touch screens and pad setups | A layout aimed at touch/pad hardware rather than mouse-and-keyboard-sized controls | UX | deck layout, controller support | no | user's own idea, not from Taktix | user, 28 Nov | *(workstream: WS4, 28 Nov)*
| IR-235 | **User's own addition, 28 Nov:** deep stem FX reachable by keyboard and mouse only; the controller keeps the core DJ controls. A custom controller is a far-later thought | Keeps the hardware controller simple while still giving full stem-FX depth on screen | UX | controller mapping, stems | no | user's own idea, not from Taktix; custom controller explicitly far-later | user, 28 Nov | *(workstream: WS4 (edge), 28 Nov)*
| IR-236 | **User's own addition, 28 Nov:** keep Harvesta's grey, clean, professional look; colour only as discreet accents | A standing visual-direction note, prompted by seeing Taktix's own (differently coloured) look | way of working | visual design, all screens | yes (current look) | user's own idea, not from Taktix | user, 28 Nov | *(workstream: not in the six workstreams, 28 Nov)*


## Added 29 Nov: Aural Beat Studio, DropLab, Mixed In Key 12 Pro, Djoid (public pages only)

Ideas only: no downloads, trials or installs; no art, code or assets. All claims are the vendors' own marketing text, not verified. Fit: H = Harvesta 1.x, C = Crate, L = later. Not yet chosen; the user vets.

**What each does.** *Aural Beat Studio* (github.com/djpinousa/Aural-Beat-Studio): free Windows early alpha, no detail beyond three workspaces: beat grid with warp markers and warped audio/video export; key/tempo/energy/cue analysis and tagging across a library; two decks with EQ, stems and mashup ideas. *DropLab* (droplab.app): "no auto-mix, no AI" timeline mixing tool for mixes, edits and live-set prep; Win/Mac; $89 one-time; 14-day trial without export. *Mixed In Key 12 Pro* (mixedinkey.com/pro): prep tool played alongside Serato/rekordbox/Traktor/VDJ etc.; Standard (key, energy, cues, tags) plus Pro (mashup, DJ Mix, Dynamic Playlist, chords, cover art key); no price shown. *Djoid* (djoid.io): library-curation app, EUR 99/year, imports/exports Rekordbox, Serato, Traktor, VirtualDJ; Graph Playlist, Chapter Builder, Scatter Map, plus Magic Sorting, Auto Group, Matching Tracks, Beatport Discovery.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-237 | Warped audio/video export: render a track with its beat grid evened out (warp markers applied) as a new file | Fixes drifting tracks for use elsewhere; ties to grid work | MOD | C (V2-036/V2-037) | partly (grid overhaul, stretch engine) | documented (README, alpha, no detail) | Aural Beat Studio README |
| IR-238 | Library-wide analyse-and-tag pass: key, tempo, energy, cues in one batch | Same job as our analysis; shows how a single "prep everything" pass is pitched | WoW | C | partly (analysis exists; heavy jobs off by default) | documented | Aural Beat Studio, Mixed In Key Standard |
| IR-239 | Two-deck mashup audition with per-stem levels (vocals/melody/bass/drums), loop a phrase to test, save to a Favorite Mashups list | Tries a pairing before committing; Crate-side, offline once analysed | MOD | C (with V2-074 stems), later H | no | documented (vendor page) | Mixed In Key Pro, Aural Beat Studio |
| IR-240 | Mashup partner suggestions: pick a track, get ranked Deck-B candidates | Extends Related Tracks (IR-001/002) with a stems-aware use | UX | C (V2-013) | partly (V2-013) | documented | Mixed In Key Pro |
| IR-241 | Dynamic Playlist: loading a track lists library tracks fitting its key and energy; updates as another is loaded | A live "what next" list; close to Related Tracks following the master deck | UX | H deck/browser, C | partly (V2-013, IR-001) | documented | Mixed In Key Pro, Djoid Matching Tracks |
| IR-242 | Transition audition: hear the join of two tracks at the tempo you will play, before saving the playlist | Checks a pair without a full set run | UX | C | no | documented (page does not say "handoff preview") | Mixed In Key Pro DJ Mix, DropLab |
| IR-243 | Chord-progression view: compare two tracks' chord pace, list common progressions with counts, export as MIDI | A harmonic read beyond the Camelot key | MOD | L | no | documented | Mixed In Key Pro |
| IR-244 | Camelot key (optionally with energy) printed on the cover art, original kept, so it shows on a CDJ-style screen | Key shown where no key column exists; touches file art, so a Crate export option only | UX | C export | no (writes art; our no-tag-write rule applies, see IR-004) | documented | Mixed In Key Pro |
| IR-245 | Timeline mix view: tracks on a beat-synced timeline, auto-alternating lanes with crossfades, try different mix-in/out points | A planning view for a set, separate from live decks | MOD | L (set prep) | no | documented | DropLab |
| IR-246 | Transition presets plus drawn multi-point curves for volume, EQ and effects | Reusable, editable transition shapes | UX | L, with IR-245 | no | documented | DropLab |
| IR-247 | Downstream-preserving edits: insert, move or remove a track and later transitions stay as built; reorder a setlist the same way | Stops one change breaking the rest of a planned set | UX | L, with IR-245 | no | documented | DropLab |
| IR-248 | Adaptable grid for very long files and tempo drift (mixes up to 6 h) | Matches our long-file and moving-tempo grid concerns (see Warp Me, 19 Nov) | TECH | C (V2-036), H grid | partly | documented | DropLab, Aural Beat Studio |
| IR-249 | LUFS auto-gain with peak metering ("Normalize levels") across a mix | Even level across tracks; ties to Enhance (IR-210) and our autogain tool | MOD | H gain, C | partly (autogain tool) | documented | DropLab |
| IR-250 | Notes pinned to points on a timeline or track | Gig and prep reminders at the exact moment | UX | C, L | no | documented | DropLab |
| IR-251 | Stem sample library plus slice/loop/group that keeps FX and curves with the slice | Reuse of stem pieces across mixes | MOD | L | no | documented | DropLab |
| IR-252 | Graph Playlist: library as a graph, tracks linked by harmony, energy and mood; hover to pre-listen suggestions; record-grid view with cover art | A visual way to pick the next track | UX | C | no | documented | Djoid |
| IR-253 | Chapter Builder: split a set into named chapters (opening, build, peak) of 3-20 tracks by energy; suggest tracks per chapter; export each as a crate | Plans a set by shape; export step is only on the homepage, not the feature page | UX | C | partly (gig history, palette playlists V2-014) | documented (range and export on homepage only) | Djoid |
| IR-254 | Scatter Map: every track a point, distance = difference, "vibe islands"; select a zone to make a playlist | Whole-library overview; axes not stated by the vendor | UX | C | no | documented | Djoid |
| IR-255 | Magic Sorting (order a playlist to flow), Auto Group (self-organising crates) | Automatic ordering and grouping | UX | C | partly (smart playlists V2-011) | documented (names only, detail pages not read) | Djoid |

## Added 2 Dec: Algoriddim TrackSense (djay Pro 6, public page only)

Ideas only: no verdicts. Every claim below is the vendor's and unverified; nothing was installed. Source: https://www.algoriddim.com/tracksense, read 2 Dec 2026 by the V2.0 REQ chat for Strategy.

| ID | The idea | Why it is better / gap filled | Kind | Where it lands | Already in the plan? | Confidence | Source |
|---|---|---|---|---|---|---|---|
| IR-256 | Song-structure waveform: sections colour-coded and labelled, from one cross-genre label set of 14: Intro, Outro, Break, Trim, Verse, Pre-Chorus, Chorus, Post-Chorus, Bridge, Instrumental, Breakdown, Buildup, Drop, Groove | Shows the song's shape at a glance while mixing | UX | V2-030, V2-031 | partly (V2-030 manual labels, parked; the 14-label set is not in it) | vendor claim, unverified | TrackSense page |
| IR-257 | Magic Cue Points: a cue at every section, custom rules, and learning from the user's existing playlists | Cues for the whole track without hand work | UX | V2-032, IR-011 | partly (IR-011 covers learning from a training playlist; per-section cues and custom rules are new) | vendor claim, unverified | TrackSense page |
| IR-258 | Phrase Sync: aligns phrases between two decks | Phrase-level alignment, not beat-only | ARCH | V2-060, V2-030 | no | vendor claim, unverified | TrackSense page |
| IR-259 | Pre-Trigger: queue an action (loop, vocal mute, jump to the drop) that lands on the next phrase | Timed actions without waiting for the hand | UX | V2-030, V2-060 | no | vendor claim, unverified | TrackSense page |
| IR-260 | Live Edits / Track Slicer: rearrange a track's sections live | Live re-arrangement from the same section data | UX | V2-068 (sampler), IR-030 | no | vendor claim, unverified | TrackSense page |
| IR-261 | Preview the chorus or drop before loading; a "mixes well together" finder | Quick check of a track and of a pairing | UX | V2-013 (Related Tracks) | partly (Related Tracks exists; the section preview and the finder's wording are not in it) | vendor claim, unverified | TrackSense page |
| IR-262 | Automix 2.0: phrase-aligned transitions, ordering by compatibility, and a takeover mid-set | Automatic transitions with phrase alignment | UX | V2-013, V2-030 | no | vendor claim, unverified | TrackSense page |
| IR-263 | Tempo and key change detection ("Fluid Key", "True Beatgrids") | Grids and keys that follow changes inside a track | TECH | V2-036, V2-055; Warp Me research; IR-029, IR-058 | partly (grid and key passes exist; change tracking is not stated) | vendor claim, unverified | TrackSense page |
| IR-264 | On-device analysis | Analysis stays on the machine, as our offline rule requires | ARCH | V2-055 | no | vendor claim, unverified | TrackSense page |
