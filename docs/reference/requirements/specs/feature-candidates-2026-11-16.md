# Feature candidates: practising, gig preparation, performing (16 Nov 2026)

From the "Feature review" chat, at the user's request. The user, verbatim: "what are we missing from this project. ... what are some ideas for better performance as a DJ, preparation for the gig and practicing." and "make feature candidates for this project and then identify what we can pass to the planning chats for considering, design and delivery ? and when... make a feature list."

**Decided 16 Nov.** The user, verbatim: "decisions. 1., 2. and 3. agree with recommendations". Chosen: A1 to A5 for 1.1; A6, A7, the sampled session log (B1) and a first mix report (B2) for 1.2; B1 to B8 at their stages (V2-103 to V2-108, V2-013, V2-022, V2-078). Q1 yes, Q2 yes. B9 is a check for stage 1a. B10 (standby laptop) is a v3 candidate and B11 (macOS) is not decided. Prior art: reference/research/v2/practice-prep-performance-prior-art.md (rows resting on forum posts are marked weak there). Sizes are the Feature review chat's guesses.

## A. Harvesta 1.x

| # | Candidate | What it does | Size | When | State |
|---|---|---|---|---|---|
| A1 | Recording tracklist and markers | With each recording: a timestamped tracklist, a .cue sheet, and cue markers at every track start. Optional auto-record from the first play. | S | 1.1 | ready to build |
| A2 | Set timer | Set the set's start and end; the header shows the time left. | S | 1.1 | ready |
| A3 | "Mixed with" lists | For a track: what was played before and after it, from History, past sessions included. | S | 1.1 | ready |
| A4 | Key match button | One press shifts the incoming deck's key to fit the playing deck. | S | 1.1 | ready |
| A5 | Crash comeback | A deck snapshot every few seconds. After an unexpected exit, the next start offers to reload each deck with its track, position, tempo, key and loops. | S to M | 1.1 | ready |
| A6 | Beatmatch drill | BPM, waveforms and phase meter hidden, Sync off. "Check" shows the tempo error and beat offset, with a score history. A second drill scores starting on a phrase. Not available in Gig mode. | M | 1.2 | needs design |
| A7 | Retry transition | One command puts both decks back to N bars before the incoming deck started, with tempo, key, loops and sync restored. Not available in Gig mode. | S to M | 1.2 | needs design; needs B1 |

## B. Crate, version 2 and version 3

| # | Candidate | What it does | Size | Where |
|---|---|---|---|---|
| B1 | Session log | A read-only, time-stamped log of deck states during a session (track, position, tempo, key, sync, phase, loops). No replay, no editing. B2 and A7 need it. | S to M | 1.2 as a sampled log, or stage 2 |
| B2 | Mix report | Per transition: overlap length, beat offset in ms, tempo gap, key relation, phrase start, loudness step, and trends across sessions. | L | first version 1.2; full in Crate, stage 6 |
| B3 | Energy rating | 1 to 10 per track: by hand first, then an analysis pass that never overwrites a hand value. | S + M | stage 4, then stage 6 |
| B4 | Set arc planner | A playlist as a timeline of tempo, key and energy, with running time against the set length and flags for big jumps. | M | Crate, stage 4 |
| B5 | Transition marks | Mark a pair of tracks "worked" or "didn't", with a note, shown when either is loaded. | S to M | stage 3 to 4 |
| B6 | "What next" (V2-013, un-parked 16 Nov) | Suggestions from the lists, marks and energy above. Q2 was answered yes. | — | after stage 4 slice 2 |
| B7 | Transition rehearsal on a spare deck | One press copies the playing track to a free deck at its mix-out point, to rehearse the next blend in headphones. | S to M | after V2-033, stage 4 |
| B8 | Set check additions (V2-078) | Running time against set length, a track listed twice, tracks never played before. | S | with V2-078 |
| B9 | Sound survives a screen crash | ANSWERED 16 Nov. The user, verbatim: "keep it simple. this doesnt happen all that often. only introduce the reccomendation IF there is reasonable crash data to support the need and not before." No gate; revisit if HV-080 crash reports show screen crashes (ROADMAP question 35). | — | none now |
| B10 | Standby laptop | A second laptop follows the first's decks and takes over when the mixer's USB cable is moved. Already V3-011 in BACKLOG-v3.md. | L | version 3 (V3-011) |
| B11 | macOS | Named in the tech strategy but in no backlog or stage. Can't be tested on the user's machines today. | — | consider |

## C. Questions for the user (recommendation first)

- **Q1.** A read-only session log (B1) before version 3? Performance capture (V2-065) moved to v3 on 13 Nov. Recommended: yes; no replay and no editing. It unlocks A7 and B2.
- **Q2.** Un-park "what next" (V2-013) and gig history (V2-022)? Recommended: yes to both.
- **Q3.** Which candidates to choose.

Left out by the Feature review chat: audience requests (needs the internet at the gig), built-in lessons, an emergency loop.

## Corrections after the check (16 Nov)

- B6 is no longer parked: Q2 was answered yes and V2-013 is un-parked. B9 is answered (no gate). B10 is already V3-011.
- The Xone:DB2 sends MIDI. The A&H guide AP8640_2 (MIDI Control, pp. 34-36) says virtually all front-panel controls send MIDI on channel 16 by default; the exceptions are Mic/Line, Mic Gain and Headphone level. Harvesta opens every MIDI input (midi.rs) but decodes nothing from the DB2 yet. Not yet verified on the user's unit (a 10-minute MIDI capture is proposed).
- V2-103 is a session log writer in the engine host (about 10 Hz), not the flight recorder; its fields match HV-133.
- V2-104: grid offset (zero with SYNC on), audibility from DB2 MIDI, a loudness measure is part of the work, the recording half is research.
- V2-105 is a typed energy column, not a MyTag group. V2-106 builds running time once; V2-078 reuses it.
- V2-107 is an ordered pair on uids; HV-128 is a complement, not its automatic half.
- V2-108 is sized S: Duplicate Deck plus a seek does most of it. V2-022 and V2-013 are re-scoped as in BACKLOG-v2.md.
