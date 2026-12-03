# Combine Pro: the one roadmap

V2 planning, 13 Nov 2026. This is the single order of work. It replaces the three earlier ones: the steps in ARCHITECTURE-platform.md section 5, the releases R1 to R4 in MODULES-v2.md, and the slice table in TECH-STRATEGY.md (whose slices are built into the stages below). Names as in [NAMES-v2.md](NAMES-v2.md). Every chosen or candidate item in [BACKLOG-v2.md](BACKLOG-v2.md) and [BACKLOG-v3.md](BACKLOG-v3.md) has a place here.

**Not in this document:** dates. Sizes are the planning session's rough guesses (S days, M 1 to 2 weeks, L several weeks, XL a month or more); Dev has not reviewed or sized anything yet. That review is the next step after this document.

## How to read it

- A **stage** ends in something the user can play or use, and has a **gate**: a test that must pass before the next stage starts.
- Stages marked **backbone** build the five accepted decisions (TECH-STRATEGY.md section 2) and carry most of the risk.
- One stage at a time. New ideas go to the parking list at the end and are looked at when a gate is passed.

## Before stage 1: three experiments (agreed 13 Nov)

Small throw-away tests in their own folder; no change to Harvesta 1.

| # | Experiment | Answers |
|---|---|---|
| E1 | Host one CLAP block from our code | Is CLAP hosting from Rust solid enough to be the Kit's contract? |
| E2 | Put the engine behind a message boundary and measure the added delay | Can backbone decision 4 be had for free? |
| E3 | Two laptops on a cable: measure delay and drift | Is Combine Link realistic, and what budget does it get? |

## Tranche v1: Harvesta 1

| Stage | What | You end up with | Gate |
|---|---|---|---|
| 0 | Finish Traktor parity (BACKLOG.md) | Harvesta 1 | The 3-hour gig, no gaps |

## Tranche v2: Combine Pro 2 (one laptop, one user)

| Stage | What is built | Items | You end up with | Gate | Size |
|---|---|---|---|---|---|
| 1 **backbone** | The Combine Pro repository (a copy of Harvesta 1). Combine Engine split out. One state changed only by commands; one timeline; parts talk by messages. Harvesta runs on it unchanged. | V2-060 (seams 1 and 4a), V2-063 and V2-064 (v2 parts) | The same app on a separate engine | All existing tests pass; no added delay; same processor load | L |
| 2 **backbone** | A second screen that only watches: the first Combine Console window. An overload meter and a flight recorder (the last minute of commands and timings kept on any glitch). | V2-066 (start), V2-053 | The engine visible on a second monitor | Both screens agree for an hour | M |
| 3 | The song record and Trellis, first version. Track identity by fingerprint; the record model of the Combine Pro track standard; automatic backups. Trellis (controller cues) with the five confirmed elements: filter, effect amount, effect on/off, effect settings, stem mutes; record button, clean/overlay switch, gentle flashing indicator, hand takeover, return after one still bar. | V2-017, V2-077 (record model), V2-021, V2-076 (first version) | Songs that remember your filter and effect moves | A recorded move plays back to the beat after a restart and after the file is moved; clean/overlay switch is click-free | L |
| 4 | Crate, first version. Its own window on the shared library: Tracks shelf, search grammar, smart playlists, MyTag, missing-file manager, inbox for new arrivals, the browser panel Harvesta uses. Import from Traktor first, then rekordbox and Serato. Mix-in/out points. Grid research and the tempo-stability scan. | V2-001, V2-074 (Tracks shelf, browser), V2-010, V2-011, V2-012, V2-015, V2-058 step 1, V2-075 (import), V2-019, V2-033, V2-036 (research), V2-037 (step 0) | One library tool, with your other libraries brought in | Import, then export, then import again gives the same library; 100,000 tracks stay fast | L to XL |
| 5 **backbone** | Blocks. The fixed sound path becomes a graph with delay compensation, spread over processor cores. The Combine Kit's contract (CLAP-compatible if E1 passes), dev host, test bench, template. Panels drawn from a block's control list. The first new block: the drum machine deck. Decks 5 to 8. Focus mapping. | V2-060 (seams 2 and 3), V2-070, V2-068 (drum machine, decks E to H), V2-062 (v2 part) | A drum machine as a deck, built with the Kit | Paths line up to the sample; the block stays inside its time budget on the Yoga | XL |
| 6 | More blocks, and Crate's other shelves. Sampler, sequencer, synthesizer. Kit 1.0 frozen. Crate's Sounds and Recordings shelves and the small audio editor. The drum fill tool. Trellis second wave: EQ, volume, stem levels, effects over a section, layered sounds, drawing on the waveform, named versions. The grid editor. | V2-068 (rest), V2-070 (1.0), V2-074 (rest), V2-056, V2-076 (second wave), V2-036 (build), V2-055 | Instruments in the decks; samples from any track | Each block passes the test bench; a sampler plays a region of a track in time and in key | XL |
| 7 | The finished mix. Mastering chain. Offline rendering. The Console as a full mixing desk. Beat normalisation, if the scan in stage 4 shows it is needed. | HV-090, V2-060 (seam 4b), V2-065, V2-066 (rest), V2-037 (full) | A recorded set you can replay, fix and master | A captured set replays identically twice | L to XL |
| 8 | Outside plugins. The VST3 adapter: a plugin the user owns as an effect or as a deck, in a hidden worker. | V2-073 | Your own plugins in Harvesta | Killing the worker never interrupts the sound | L |
| 9 | Going out and shipping. Export packs for Traktor, rekordbox, Serato, then the Pioneer USB stick and CDJ control mode. Modules loaded at run time, setups, and Combine Package Manager. The controller set-up rework. | V2-075 (export), V2-077 (packs), V2-069 (v2 part), V2-071, V2-072, V2-054 | A playlist packed for any other platform; a clean laptop set up from the Package Manager | A 25-song pack opens correctly in each destination; a clean laptop reaches a working setup offline from a bundle | XL |

## Tranche v3: Combine Pro 3 (several users, several laptops, wired)

| Stage | What is built | Items | You end up with | Gate | Size |
|---|---|---|---|---|---|
| 10 **backbone** | The stream-input block (sound arriving on another clock), with a second sound card. Users, each owning decks, controllers and screens. Two people on one laptop. The master controls window, locally. | V3-001, V2-062 (v3 part), V3-003 (local) | Two DJs on one laptop | One hour, two cue outputs, no clicks | L |
| 11 **backbone** | Combine Link between two laptops: clock, commands and state, one stream each way. The engine as a network service. Session set-up: host or join, PA mode, the automatic check, saved rigs. | V2-061, V2-063 and V2-064 (v3 parts), V3-004 | Two laptops in one mix | Measured delay and drift inside the budget from E3, on a wired switch | XL |
| 12 | Sessions. Roles, master controls across laptops, three DJs, the PA through the host's mixer channel, recording, broadcast. | V3-002, V3-003 | The three-DJ party | The three-DJ rehearsal | L to XL |
| later | A phone or tablet as a control surface; multi-room playback | V3-005, V3-006 | | | |
| last | Applications we don't control: the bridge, other vendors' apps on the stage, Pro DJ Link | V3-007, V2-067, V2-069 (v3 part) | | | |

## Placed 13 Nov: the nine chosen ideas (V2-078 to V2-086)

| Item | Stage | Why there |
|---|---|---|
| V2-082 Cue offset tool | 4 | Needed as soon as other libraries are imported |
| V2-083 Mini waveform and key colour in the track list | 4 | Part of Crate's browser |
| V2-085 Gig library copy | 4 | Protects the gig library once Crate can edit it |
| V2-086 Copy cues between songs | 4 | Uses Crate's record model and fingerprints |
| V2-084 Vocal regions from the vocal stem | 6 | An enrichment pass, alongside the other analysis work |
| V2-078 Set check | 9 | Checks everything a gig needs, including modules and Trellis blocks; also useful earlier for tracks only |
| V2-079 Trellis markers on export | 9 | Part of the export packs |
| V2-080 Export to music-production tools | 9 | With the other exports (Trellis only; captured performances are v3) |
| V2-081 Our blocks as plugins for other apps | 5 | Gives the Kit its stand-alone dev host |

## Placed 13 Nov: the Combine API and Combine Assist

| Item | Stage |
|---|---|
| V2-088 API contract, V2-089 API manifest | 1 |
| V2-090 local doors, V2-091 permissions and audit log (the Console is the first client) | 2 |
| V2-093 Combine Assist, read-only | after 4 |
| V2-092 loopback OSC and generated script bindings | 5 |
| V2-094 Assist drafts | 6 to 9 |
| V2-095 Assist playbooks and packaging | 9 |
| V3-008 the API over the network | 11 |

## Parked (not scheduled; reviewed at each gate)

V2-013 Related Tracks · V2-014 palette playlists · V2-016 duplicate finder · V2-018 library comforts · V2-020 import from file tags · V2-022 gig history · V2-030 phrase labels · V2-032 rule-based auto cues · V2-042 stacked waveforms · V2-050 declarative X1 mapping · V2-052 HID replay tests · V2-057 3-band waveforms · V2-058 step 2 (Soulseek search) · V2-059 want lists.

## What this order is betting on

1. **Trellis comes early (stage 3)** because its first version needs only the backbone core and the effects Harvesta already has, and it is the first thing no other DJ tool does.
2. **Crate comes before blocks** because every later block reads its sounds and tracks through Crate.
3. **The Package Manager comes late (stage 9)** because it is only worth having once there are several modules and blocks to manage. Until then a normal installer is enough.
4. **v3's backbone pieces are proven early** by stages 1 and 2 and experiment E3, long before v3 is built.

## To check before a stage is promised

| Check | Affects stage |
|---|---|
| CLAP hosting from Rust (E1); a module's own screen inside our window | 5 |
| ~~Whether Harvesta's external-mixer mode can apply its own filter and effects before the DB2 channel~~ **Checked 13 Nov (code read, rc37-integration):** yes. The effects units, stems and a limiter stay in the path in external mode; the deck's own EQ, gain and mixer filter only if two options are switched on. | 3 |
| ~~Which X1 controls are free for stem mutes~~ **Checked 13 Nov:** the mapping is user-editable; free by default are the eight SHIFT-layer knobs and both SHIFT + FX ON buttons. | 3 |
| Found by the same check, to design in stage 3: an effects unit is shared by every deck assigned to it, not owned by one deck; control changes are timed to about one audio block plus one screen frame until stage 1's time stamps exist; stem mutes and filter jumps click today and need short ramps; only the plain Filter effects replay identically (LFO and noise effects do not); the loop recorder does not run in external mode, so clean loops with an overlay need a new tap | 3 |
| Processor budget on the Yoga for eight decks, instruments and stems. **First result (M3, 13 Nov):** four key-locked stem decks already overload one audio thread (42 % average, 16 ms worst callback, 38 late); spreading work across cores is a stage 5 must | 5, 6 |
| Two sound cards on one laptop | 10 |
| The DB2 carrying guests on channel 4 with its master returned over USB | 12 |
| Everything on the to-remedy list (TECH-STRATEGY.md section 7) | Before anything public |

## Refinements from the ideas register (13 Nov)

From IDEAS-REGISTER.md section 3; to be confirmed when each stage is specified.

- ROADMAP stage 1 and 2 gate: add "the clock passes Ableton's 3 ms alignment test, including a change of output latency." (IR-089)
- ROADMAP stage 5 "to check": add "module screen as a floating window first, then embedded; the host thread-pool extension for scheduling across cores." (IR-137, IR-138)
- TECH-STRATEGY section 8, M2 and E3: add the measurement method of IR-176 and the sanity anchors of IR-177.
- TECH-STRATEGY section 8, M1: add the stem-mute delay of IR-153.

**Moved 13 Nov (user):** performance capture (V2-065) at every scope, and all its editing, is v3, after the network stages; research for it starts after v2 is published. Trellis, with its own lane editing, stays at stages 3 and 6.

**Stage 1 re-sized (14 Nov, build spec specs/stage1-engine-and-api.md, not yet reviewed by Dev):** about 13 weeks on the critical path and about 22 weeks of effort with a second worker on the parallel tasks, not the single "L" above. The code review found 17 places where engine code depends on screen or app code (not about 8), three separate command vocabularies to merge, and that the decompiled DSP covers more than first thought (Classic EQ, Z filter, dry/wet law, Classic limiter, gain table). Before any run of the copy: rename it so it cannot remove or share Harvesta 1's install, settings folder, single-instance lock or DB2 reset task (task T1). The M3 baseline must be re-run on the copy, since HV-094's multi-core workers changed it.

**Stage 1 after the independent review (14 Nov, specs/stage1-review.md: "sound with changes").**
- Split into **stage 1a** (6 to 9 weeks, one writer): the same app in four crates, with the old mirror and command paths kept, so no behaviour change; cut only the dependencies that cross a crate boundary, plus the ones the spec missed; gate: tests census, pixel-identical screens, side-by-side safety, one-hour soak. Then **stage 1b**: the one command list as a vertical slice (transport and loops first, after experiment E2), with a fallback of running commands host-side if moving them onto the audio thread goes badly; then the remaining command families, the timeline, the manifest, ask and watch.
- **Replacing orig_dsp.rs is taken out of stage 1.** The user's later decision (13 Nov, TECH-STRATEGY section 6, "dont change the code, i will remedy all issues as we progress to public in 2 years") puts it on the to-remedy list, not in current work. This supersedes the earlier V2-060 note that step 1 replaces it.
- Re-sized: about 16 to 22 weeks on the critical path, 20 to 26 weeks of effort (reviewer's estimate; Dev has not sized anything). The biggest risk is moving 60 to 80 stateful handlers onto the audio thread; offline golden renders can't see the difference, so an injected-lag test is added.

**Repository route decided (15 Nov, the user via V3.0 planning).** One Harvesta, no second copy. The user: "I recommend leaving Harvester in its own GitHub repository. I'm more than happy to take your recommendation on how the suite's copy of Harvester should be integrated", and on publishing: "Yes, 2.x private".
- No restructuring of the harvesta repository until v1.0 is tagged. After that, gig and public builds come from a 1.x release branch; stage 1a lands on main.
- Stage 1b runs on a branch with 1.x merged forward. Then combine-api, combine-engine and combine-io move to a platform repository (created only with the user's OK at the time) and Harvesta uses them as versioned parts: that is Harvesta 2.0.
- **Harvesta 2.x is private** until the to-remedy list is done (around 2028). 1.x stays the public line through harvesta-releases and keeps gaining features. Nothing GPL or private (stem weights, decompiled DSP) ever goes out through harvesta-releases.
- So release.ps1's refusal keys on the version or branch (2.x, or any build that links the platform crates), not on the repository.
- Stage 1 task T1 ("create the Combine Pro repository as a copy") changes to: cut the 1.x release branch, add the 2.x refusal to release.ps1, mark the 2.x line private. The side-by-side hazards found in the review become a version rule (a 2.x build and a 1.x build must not install over or delete each other).
